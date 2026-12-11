//! Bryce's own interface fonts: the "OutlineFont" records in Data/system.dat ("helvetica",
//! "helvetica bold"), read from the user's install at runtime, and drawn the way Axiom draws
//! palette text (docs/re-notes/ui-blit.md section 6).
//!
//! Record layout (derived by the reverse-engineering notes from RasterizeGlyph 0x10089020 and
//! checked against the data): the header block ("outf0100", u32 point count, u32 glyph count,
//! 4 x f32 bounds) is the block after the data block, as for images. Data, big-endian: a
//! 256-byte character -> glyph map, u32 first point per glyph, f32 advance per glyph (em units),
//! one flag byte per point (bit 0 on-curve, bit 1 end of contour, bit 2 end of glyph), then
//! 2 x f32 per point in em units with y pointing down. Contours are TrueType-style quadratics.
//!
//! The coverage rasterizer here is a generic exact-area one; Axiom's own sampling
//! (ScanAGlyph / MultAGlyph) has not been read, so edges can differ by a level or two.

use crate::br3::Composite;

pub struct OutlineFont {
    cmap: [u8; 256],
    loca: Vec<u32>,
    adv: Vec<f32>,
    flags: Vec<u8>,
    pts: Vec<[f32; 2]>,
    /// The header's four f32 bounds (em units, y down), as stored.
    pub bounds: [f32; 4],
}

fn be32(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

impl OutlineFont {
    /// Load the named font from system.dat.
    pub fn load(system_dat: &std::path::Path, name: &str) -> Option<OutlineFont> {
        let c = Composite::parse(std::fs::read(system_dat).ok()?).ok()?;
        for (cl, _, list) in c.classes() {
            if cl != "OutlineFont" {
                continue;
            }
            for e in c.block(list).chunks_exact(60) {
                let n: String = e[12..44].iter().take_while(|&&b| b != 0).map(|&b| b as char).collect();
                if n != name {
                    continue;
                }
                let data_id = be32(e, 8);
                let (d, h) = (c.block(data_id), c.block(data_id + 1));
                if h.len() < 16 || &h[..8] != b"outf0100" {
                    return None;
                }
                let (np, ng) = (be32(h, 8) as usize, be32(h, 12) as usize);
                let fo = 256 + 8 * ng;
                if d.len() < fo + 9 * np {
                    return None;
                }
                let mut cmap = [0u8; 256];
                cmap.copy_from_slice(&d[..256]);
                let loca = (0..ng).map(|g| be32(d, 256 + 4 * g)).collect();
                let adv = (0..ng).map(|g| f32::from_bits(be32(d, 256 + 4 * ng + 4 * g))).collect();
                let flags = d[fo..fo + np].to_vec();
                let pts = (0..np).map(|k| [f32::from_bits(be32(d, fo + np + 8 * k)), f32::from_bits(be32(d, fo + np + 8 * k + 4))]).collect();
                let bounds = if h.len() >= 32 { [0, 1, 2, 3].map(|k| f32::from_bits(be32(h, 16 + 4 * k))) } else { [0.0; 4] };
                return Some(OutlineFont { cmap, loca, adv, flags, pts, bounds });
            }
        }
        None
    }

    fn glyph(&self, ch: char) -> usize {
        self.cmap[(ch as u32).min(255) as usize] as usize
    }

    /// Advance of a string in pixels at `size` px per em.
    pub fn width(&self, s: &str, size: f32) -> f32 {
        s.chars().map(|c| self.adv.get(self.glyph(c)).copied().unwrap_or(0.0) * size).sum()
    }

    /// Left and right ink edges of a string in pixels from its pen start, at `size` px per em
    /// (control points included, so a hair generous on curves).
    pub fn ink(&self, s: &str, size: f32) -> (f32, f32) {
        let (mut lo, mut hi, mut pen) = (f32::MAX, f32::MIN, 0.0);
        for c in s.chars() {
            let g = self.glyph(c);
            for cont in self.contours(g) {
                for (p, _) in cont {
                    lo = lo.min(pen + p[0] * size);
                    hi = hi.max(pen + p[0] * size);
                }
            }
            pen += self.adv.get(g).copied().unwrap_or(0.0) * size;
        }
        (lo, hi)
    }

    /// Ink box of a string in pixels from its pen start and baseline at `size` px per em:
    /// (left, top, right, bottom), control points included, as Axiom's string box (0x10087f00
    /// unions the glyph boxes of 0x10087540; real "32 polygons" at 14 px: left 0.02637 em, top
    /// -0.71973, right 5.79639, bottom 0.21777 by gdb, the same as these).
    pub fn ink_box(&self, s: &str, size: f32) -> (f32, f32, f32, f32) {
        let (mut l, mut t, mut r, mut b, mut pen) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN, 0.0);
        for c in s.chars() {
            let g = self.glyph(c);
            for cont in self.contours(g) {
                for (p, _) in cont {
                    l = l.min(pen + p[0] * size);
                    r = r.max(pen + p[0] * size);
                    t = t.min(p[1] * size);
                    b = b.max(p[1] * size);
                }
            }
            pen += self.adv.get(g).copied().unwrap_or(0.0) * size;
        }
        if l > r {
            (0.0, 0.0, 0.0, 0.0)
        } else {
            (l, t, r, b)
        }
    }

    /// The glyph's contours as point lists with on-curve flags.
    fn contours(&self, g: usize) -> Vec<Vec<([f32; 2], bool)>> {
        let a = self.loca.get(g).copied().unwrap_or(0) as usize;
        let e = self.loca.get(g + 1).map_or(self.pts.len(), |&v| v as usize).min(self.pts.len());
        let mut out = Vec::new();
        let mut cur = Vec::new();
        for k in a..e {
            cur.push((self.pts[k], self.flags[k] & 1 != 0));
            if self.flags[k] & 2 != 0 {
                out.push(std::mem::take(&mut cur));
            }
            if self.flags[k] & 4 != 0 {
                break;
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        out
    }

    /// Draw `s` with its pen starting at (x, baseline) at `size` px per em in ARGB colour,
    /// blending as Axiom's BlastColor (0x10087330): mask m (255 = no ink), weight
    /// w = ((65535 - 258 m) (A + 1)) >> 8, each channel d + ((c - d) w >> 16).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, dst: &mut [[u8; 4]], dw: usize, dh: usize, x: f32, baseline: f32, s: &str, size: f32, argb: u32) {
        let width = self.width(s, size);
        let (ox, oy) = (x.floor() as i32 - 2, (baseline - size * 1.2).floor() as i32);
        let (cw, ch) = ((width + 6.0).ceil() as usize + 2, (size * 1.6).ceil() as usize + 4);
        let mut r = Raster::new(cw, ch);
        let mut pen = x - ox as f32;
        let by = baseline - oy as f32;
        for c in s.chars() {
            let g = self.glyph(c);
            for cont in self.contours(g) {
                let pts: Vec<([f32; 2], bool)> = cont.iter().map(|&(p, on)| ([pen + p[0] * size, by + p[1] * size], on)).collect();
                r.contour(&pts);
            }
            pen += self.adv.get(g).copied().unwrap_or(0.0) * size;
        }
        let cov = r.coverage();
        let (a, cr, cg, cb) = ((argb >> 24) as i64, (argb >> 16 & 255) as i32, (argb >> 8 & 255) as i32, (argb & 255) as i32);
        for yy in 0..ch {
            for xx in 0..cw {
                let m = 255 - (cov[yy * cw + xx] * 255.0).round().clamp(0.0, 255.0) as i64;
                if m == 255 {
                    continue;
                }
                let (px, py) = (ox + xx as i32, oy + yy as i32);
                if px < 0 || py < 0 || px as usize >= dw || py as usize >= dh {
                    continue;
                }
                let w = ((65535 - 258 * m) * (a + 1)) >> 8;
                let d = &mut dst[py as usize * dw + px as usize];
                for (k, c) in [cr, cg, cb].into_iter().enumerate() {
                    d[k] = (d[k] as i64 + (((c - d[k] as i32) as i64 * w) >> 16)) as u8;
                }
            }
        }
    }
}

/// Exact-area coverage accumulation (signed area per cell, summed along each row).
struct Raster {
    w: usize,
    h: usize,
    acc: Vec<f32>,
}

impl Raster {
    fn new(w: usize, h: usize) -> Raster {
        Raster { w, h, acc: vec![0.0; w * h + 4] }
    }

    fn contour(&mut self, pts: &[([f32; 2], bool)]) {
        let n = pts.len();
        if n < 2 {
            return;
        }
        // Start on an on-curve point (or the midpoint of two off-curve ones).
        let s = pts.iter().position(|p| p.1);
        let start = match s {
            Some(i) => pts[i].0,
            None => mid(pts[0].0, pts[1].0),
        };
        let first = s.unwrap_or(0);
        let mut cur = start;
        let mut ctrl: Option<[f32; 2]> = None;
        for k in 1..=n {
            let (p, on) = pts[(first + k) % n];
            match (on, ctrl) {
                (true, None) => {
                    self.line(cur, p);
                    cur = p;
                }
                (true, Some(c)) => {
                    self.quad(cur, c, p);
                    cur = p;
                    ctrl = None;
                }
                (false, None) => ctrl = Some(p),
                (false, Some(c)) => {
                    let m = mid(c, p);
                    self.quad(cur, c, m);
                    cur = m;
                    ctrl = Some(p);
                }
            }
        }
        match ctrl {
            Some(c) => self.quad(cur, c, start),
            None => self.line(cur, start),
        }
    }

    fn quad(&mut self, a: [f32; 2], c: [f32; 2], b: [f32; 2]) {
        let dd = ((a[0] - 2.0 * c[0] + b[0]).hypot(a[1] - 2.0 * c[1] + b[1])).max(0.0);
        let n = (1.0 + (dd * 3.0).sqrt()).ceil().min(32.0) as usize;
        let mut p = a;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let q = [u * u * a[0] + 2.0 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2.0 * u * t * c[1] + t * t * b[1]];
            self.line(p, q);
            p = q;
        }
    }

    fn line(&mut self, p0: [f32; 2], p1: [f32; 2]) {
        if (p0[1] - p1[1]).abs() <= f32::EPSILON {
            return;
        }
        let (dir, p0, p1) = if p0[1] < p1[1] { (1.0, p0, p1) } else { (-1.0, p1, p0) };
        let dxdy = (p1[0] - p0[0]) / (p1[1] - p0[1]);
        let mut x = p0[0];
        let y0 = p0[1].max(0.0) as usize;
        if p0[1] < 0.0 {
            x -= p0[1] * dxdy;
        }
        let w = self.w;
        let y1 = (p1[1].ceil() as usize).min(self.h);
        for y in y0..y1 {
            let ls = y * w;
            let dy = ((y + 1) as f32).min(p1[1]) - (y as f32).max(p0[1]);
            let xnext = x + dxdy * dy;
            let d = dy * dir;
            let (x0, x1) = if x < xnext { (x, xnext) } else { (xnext, x) };
            let x0f = x0.floor();
            let x0i = x0f.max(0.0) as usize;
            let x1c = x1.ceil();
            let x1i = (x1c.max(0.0) as usize).min(w);
            let idx = |i: usize| (ls + i).min(ls + w);
            if x1i <= x0i + 1 {
                let xmf = 0.5 * (x + xnext) - x0f;
                self.acc[idx(x0i)] += d - d * xmf;
                self.acc[idx(x0i + 1)] += d * xmf;
            } else {
                let s = (x1 - x0).recip();
                let x0r = x0 - x0f;
                let a0 = 0.5 * s * (1.0 - x0r) * (1.0 - x0r);
                let x1r = x1 - x1c + 1.0;
                let am = 0.5 * s * x1r * x1r;
                self.acc[idx(x0i)] += d * a0;
                if x1i == x0i + 2 {
                    self.acc[idx(x0i + 1)] += d * (1.0 - a0 - am);
                } else {
                    let a1 = s * (1.5 - x0r);
                    self.acc[idx(x0i + 1)] += d * (a1 - a0);
                    for xi in x0i + 2..x1i - 1 {
                        self.acc[idx(xi)] += d * s;
                    }
                    let a2 = a1 + (x1i - x0i - 3) as f32 * s;
                    self.acc[idx(x1i - 1)] += d * (1.0 - a2 - am);
                }
                self.acc[idx(x1i)] += d * am;
            }
            x = xnext;
        }
    }

    fn coverage(&self) -> Vec<f32> {
        let mut out = vec![0.0; self.w * self.h];
        for y in 0..self.h {
            let mut a = 0.0;
            for x in 0..self.w {
                a += self.acc[y * self.w + x];
                out[y * self.w + x] = a.abs().min(1.0);
            }
        }
        out
    }
}

fn mid(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]
}
