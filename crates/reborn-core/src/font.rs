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

impl OutlineFont {
    /// Draw `s` the way Axiom's RasterizeGlyph 0x10089020 does, each glyph on its own and blended
    /// with BlastColor's arithmetic. Coordinates have pixel centres on whole numbers; the pen
    /// starts at (`x`, `baseline`). Per glyph (docs/re-notes/ui-blit.md section 6): every point
    /// coordinate within 1/256 of a whole number moves 1/64 up (AddLine 0x10086e30 / AddQuad
    /// 0x10087050, constants 0x1009d604-0x1009d60c); each segment's crossings of the whole-number
    /// rows and columns (strictly inside the segment; quadratics solved, not flattened) are listed
    /// per row and per column and sorted (0x10086330); ScanAGlyphH 0x100863f0 and ScanAGlyphV
    /// 0x10086800 turn each row's and each column's crossing pairs into 8.8 fixed-point spans and
    /// write 1-D box coverage into an 8-bit mask (255 = no ink), each pixel keeping the most ink.
    pub fn draw_axiom(&self, dst: &mut [[u8; 4]], dw: usize, dh: usize, x: f32, baseline: f32, s: &str, size: f32, argb: u32, clip: [i32; 4]) {
        let mut pen = x;
        for c in s.chars() {
            let g = self.glyph(c);
            let conts: Vec<Vec<([f32; 2], bool)>> = self.contours(g).into_iter().map(|cont| cont.into_iter().map(|(p, on)| ([pen + p[0] * size, baseline + p[1] * size], on)).collect()).collect();
            pen += self.adv.get(g).copied().unwrap_or(0.0) * size;
            let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
            for cont in &conts {
                for (p, _) in cont {
                    for k in 0..2 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
            }
            if lo[0] > hi[0] {
                continue;
            }
            let (ox, oy) = (lo[0].floor() as i32 - 2, lo[1].floor() as i32 - 2);
            let (w, h) = ((hi[0].ceil() as i32 - ox + 3) as usize, (hi[1].ceil() as i32 - oy + 3) as usize);
            let nudge = |v: f32| if (v + 1.0 / 256.0).floor() != (v - 1.0 / 256.0).floor() { v + 1.0 / 64.0 } else { v };
            let mut rows: Vec<Vec<f32>> = vec![Vec::new(); h];
            let mut cols: Vec<Vec<f32>> = vec![Vec::new(); w];
            for cont in &conts {
                // AddQuad 0x10087050 nudges only its two end points (stack arguments a and b, not
                // the control point c), and a curve whose second difference a - 2c + b is under
                // 0.01 on either axis (0x1009d610) goes to AddLine 0x10086cc0 as the straight line
                // a-b. AddLine nudges both ends. On the wireframe captures the pixels this changes
                // go from 1 to 52 of 69 exact (thelight; duck 0 -> 40 of 54, statue 0 -> 33 of
                // 45). REBORN_FONT_NUDGEALL: every point nudged and every curve solved, as before.
                let old = std::env::var_os("REBORN_FONT_NUDGEALL").is_some();
                let pts: Vec<([f32; 2], bool)> = if old {
                    cont.iter().map(|&(p, on)| ([nudge(p[0] - ox as f32), nudge(p[1] - oy as f32)], on)).collect()
                } else {
                    cont.iter().map(|&(p, on)| ([p[0] - ox as f32, p[1] - oy as f32], on)).collect()
                };
                let segs: Vec<Vec<[f32; 2]>> = if old {
                    segments(&pts)
                } else {
                    segments(&pts)
                        .into_iter()
                        .map(|seg| {
                            let n = seg.len();
                            let (a, b) = ([nudge(seg[0][0]), nudge(seg[0][1])], [nudge(seg[n - 1][0]), nudge(seg[n - 1][1])]);
                            if n == 3 {
                                let c = seg[1];
                                let flat = |k: usize| ((a[k] + b[k]) - 2.0 * c[k]).abs() < 0.01;
                                if flat(0) || flat(1) {
                                    vec![a, b]
                                } else {
                                    vec![a, c, b]
                                }
                            } else {
                                vec![a, b]
                            }
                        })
                        .collect()
                };
                let exact_quads = !old && std::env::var_os("REBORN_FONT_QUADF64").is_none();
                for seg in segs {
                    if exact_quads && seg.len() == 3 {
                        axiom_quad(&seg, 0, &mut cols);
                        axiom_quad(&seg, 1, &mut rows);
                        continue;
                    }
                    for k in 0..2 {
                        let (list, n) = if k == 0 { (&mut cols, w) } else { (&mut rows, h) };
                        let a: Vec<f32> = seg.iter().map(|p| p[k]).collect();
                        let lo = a.iter().cloned().fold(f32::MAX, f32::min).ceil().max(0.0) as usize;
                        let hi = (a.iter().cloned().fold(f32::MIN, f32::max).floor().max(-1.0) as i64).min(n as i64 - 1);
                        for sv in lo as i64..=hi {
                            for t in seg_roots(&a, sv as f32) {
                                list[sv as usize].push(seg_at(&seg, 1 - k, t));
                            }
                        }
                    }
                }
            }
            let mut mask = vec![255u8; w * h];
            // `at(pixel, value, keep_most_ink)`. ScanAGlyphV (vertical = true) writes the four end
            // pixels only, the inner two of them keeping the least ink (0x100869a6, 0x100869d9:
            // written when larger), and has no one-pixel case.
            let span = |line: &mut Vec<f32>, vertical: bool, at: &mut dyn FnMut(i32, u8, bool)| {
                line.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                for pr in line.chunks_exact(2) {
                    let (x0, x1) = ((pr[0] * 256.0) as i32, (pr[1] * 256.0) as i32);
                    let (f0, p0) = (x0 & 255, x0 >> 8);
                    let (a0, b0) = ((f0 + 128).min(255) as u8, (f0 - 128).max(0) as u8);
                    let g1 = 255 - (x1 & 255);
                    let p1 = x1 >> 8;
                    let (c1, d1) = ((g1 - 128).max(0) as u8, (g1 + 128).min(255) as u8);
                    if vertical {
                        at(p0, a0, true);
                        at(p0 + 1, b0, false);
                        at(p1, c1, false);
                        at(p1 + 1, d1, true);
                    } else if p1 == p0 {
                        at(p0, a0, true);
                        at(p0 + 1, d1, true);
                    } else if p1 > p0 {
                        at(p0, a0, true);
                        at(p0 + 1, b0, true);
                        for q in p0 + 2..p1 {
                            at(q, 0, true);
                        }
                        at(p1, c1, true);
                        at(p1 + 1, d1, true);
                    }
                }
            };
            let put = |v: &mut u8, m: u8, most: bool| *v = if most { (*v).min(m) } else { (*v).max(m) };
            for (j, line) in rows.iter_mut().enumerate() {
                span(line, false, &mut |i, m, most| {
                    if i >= 0 && (i as usize) < w {
                        put(&mut mask[j * w + i as usize], m, most);
                    }
                });
            }
            for (i, line) in cols.iter_mut().enumerate() {
                span(line, true, &mut |j, m, most| {
                    if j >= 0 && (j as usize) < h {
                        put(&mut mask[j as usize * w + i], m, most);
                    }
                });
            }
            let (a, cr, cg, cb) = ((argb >> 24) as i64, (argb >> 16 & 255) as i32, (argb >> 8 & 255) as i32, (argb & 255) as i32);
            for yy in 0..h {
                for xx in 0..w {
                    let m = mask[yy * w + xx] as i64;
                    if m == 255 {
                        continue;
                    }
                    let (px, py) = (ox + xx as i32, oy + yy as i32);
                    if px < 0 || py < 0 || px as usize >= dw || py as usize >= dh || px < clip[0] || py < clip[1] || px >= clip[2] || py >= clip[3] {
                        continue;
                    }
                    let wgt = ((65535 - 258 * m) * (a + 1)) >> 8;
                    let d = &mut dst[py as usize * dw + px as usize];
                    for (k, c) in [cr, cg, cb].into_iter().enumerate() {
                        d[k] = (d[k] as i64 + (((c - d[k] as i32) as i64 * wgt) >> 16)) as u8;
                    }
                }
            }
        }
    }
}

/// One quadratic's crossings of every whole-number line of axis `k` (columns for 0, rows for 1),
/// with Axiom's arithmetic (AddQuad 0x10087050 -> 0x10086030 / 0x100861c0): A = (a + b) - 2c and
/// B = 2(c - a) in f32; the equation normalised by k = 1/A (f32) to t^2 + B't + C' with C' = a k
/// for line 0, then stepped by -k per line in f32; roots only when B'^2 > 4C' (doubles), t =
/// (-B' -+ sqrt(B'^2 - 4C')) / 2 stored as f32, kept for 0 < t <= 1; the other coordinate is
/// (A' t + B'') t + a' with that axis' own A', B'' (f32 coefficients, evaluated in double, stored
/// as f32). REBORN_FONT_QUADF64: solved in doubles for 0 < t < 1, as before.
fn axiom_quad(seg: &[[f32; 2]], k: usize, list: &mut [Vec<f32>]) {
    let o = 1 - k;
    let (a, c, b) = (seg[0], seg[1], seg[2]);
    let big_a = (a[k] + b[k]) - 2.0 * c[k];
    let big_b = (c[k] - a[k]) * 2.0;
    let (oa, ob, oc) = ((a[o] + b[o]) - 2.0 * c[o], (c[o] - a[o]) * 2.0, a[o]);
    let kk = if big_a == 0.0 { 1.0f32 } else { 1.0 / big_a };
    let bn = big_b * kk;
    let mut cn = a[k] * kk;
    for line in list.iter_mut() {
        let bb = bn as f64 * bn as f64;
        let c4 = cn as f64 * 4.0;
        if bb > c4 {
            let r = (bb - c4).sqrt();
            let t1 = ((-(bn as f64) - r) * 0.5) as f32;
            let t2 = ((r - bn as f64) * 0.5) as f32;
            for t in [t1, t2] {
                if t > 0.0 && t <= 1.0 {
                    let t = t as f64;
                    line.push((((0.0 * t + oa as f64) * t + ob as f64) * t + oc as f64) as f32);
                }
            }
        }
        cn -= kk;
    }
}

/// A contour's segments, TrueType style: two points for a line, three for a quadratic.
fn segments(pts: &[([f32; 2], bool)]) -> Vec<Vec<[f32; 2]>> {
    let n = pts.len();
    let mut out = Vec::new();
    if n < 2 {
        return out;
    }
    // Axiom (RasterizeGlyph 0x10089020, AddQuad / AddLine calls logged by real/glyphquad.sh on
    // helvetica bold "o" and "C"): a contour whose first point is off-curve starts at the midpoint
    // of its last and first points, even when the last one is on-curve, and closes with a line
    // from the last point to that start. So the first curve runs start -> first point -> next
    // midpoint, not last point -> first point -> midpoint as TrueType has it. The walk then goes
    // from the first point. REBORN_FONT_TTSTART: start at the first on-curve point, as before.
    let axiom = std::env::var_os("REBORN_FONT_TTSTART").is_none();
    let s = if axiom { (pts[0].1).then_some(0) } else { pts.iter().position(|p| p.1) };
    let start = match s {
        Some(i) => pts[i].0,
        None if axiom => mid(pts[n - 1].0, pts[0].0),
        None => mid(pts[0].0, pts[1].0),
    };
    let first = s.unwrap_or(if axiom { n - 1 } else { 0 });
    let mut cur = start;
    let mut ctrl: Option<[f32; 2]> = None;
    for k in 1..=n {
        let (p, on) = pts[(first + k) % n];
        match (on, ctrl) {
            (true, None) => {
                out.push(vec![cur, p]);
                cur = p;
            }
            (true, Some(c)) => {
                out.push(vec![cur, c, p]);
                cur = p;
                ctrl = None;
            }
            (false, None) => ctrl = Some(p),
            (false, Some(c)) => {
                let m = mid(c, p);
                out.push(vec![cur, c, m]);
                cur = m;
                ctrl = Some(p);
            }
        }
    }
    match ctrl {
        Some(c) => out.push(vec![cur, c, start]),
        None => out.push(vec![cur, start]),
    }
    out
}

/// Parameters strictly inside (0, 1) where a segment's coordinate (`a`: 2 or 3 values) is `v`.
fn seg_roots(a: &[f32], v: f32) -> Vec<f32> {
    let ok = |t: f32| t > 0.0 && t < 1.0;
    if a.len() == 2 {
        if a[1] == a[0] {
            return Vec::new();
        }
        let t = (v - a[0]) / (a[1] - a[0]);
        return if ok(t) { vec![t] } else { Vec::new() };
    }
    let (qa, qb, qc) = ((a[0] - 2.0 * a[1] + a[2]) as f64, (2.0 * (a[1] - a[0])) as f64, (a[0] - v) as f64);
    let mut out = Vec::new();
    if qa.abs() < 1e-9 {
        if qb != 0.0 {
            out.push((-qc / qb) as f32);
        }
    } else {
        let d = qb * qb - 4.0 * qa * qc;
        if d >= 0.0 {
            let r = d.sqrt();
            out.push(((-qb - r) / (2.0 * qa)) as f32);
            if r > 0.0 {
                out.push(((-qb + r) / (2.0 * qa)) as f32);
            }
        }
    }
    out.retain(|&t| ok(t));
    out
}

/// Coordinate `k` of a segment at parameter `t`.
fn seg_at(seg: &[[f32; 2]], k: usize, t: f32) -> f32 {
    if seg.len() == 2 {
        seg[0][k] + (seg[1][k] - seg[0][k]) * t
    } else {
        let u = 1.0 - t;
        u * u * seg[0][k] + 2.0 * u * t * seg[1][k] + t * t * seg[2][k]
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
