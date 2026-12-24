//! The Terrain Editor's 3D view, as the original draws it (docs/re-notes/terrain-preview.md):
//! every column of the picture climbs the heights in front of it, nothing is hidden by depth but
//! by a line of what is drawn already.

use reborn_core::picture::Image;

/// From where the terrain is seen ([editor+0x4b8], +0x4c0, +0x4c8, +0x4d0).
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub yaw: f64,
    pub tilt: f64,
    pub height: f64,
    pub size: f64,
    /// The picture's width and height: the window's, or Rip To Screen's.
    pub wide: usize,
    pub tall: usize,
}

impl Default for View {
    /// Where the opening turn ends (0x4dd890).
    fn default() -> View {
        View { yaw: 7.01622, tilt: std::f64::consts::FRAC_PI_6, height: 1.5, size: 0.5, wide: 256, tall: 192 }
    }
}

type Corner = (i32, i32, f64, f64);

impl View {
    /// The plate's corners in the picture, 16.16, with where they are on the map (0x509ec0,
    /// 0x50a400): a square turned and tilted, four times its side away, 640 / distance.
    fn plate(&self, n: usize) -> [Corner; 4] {
        let (w, h) = (self.wide as f64, self.tall as f64);
        let (s, far) = (w * self.size, 1.0 - 1.0 / n as f64);
        let ((ys, yc), (ts, tc)) = (self.yaw.sin_cos(), self.tilt.sin_cos());
        [(-s, -s, 0.005, 0.005), (s, -s, far, 0.005), (s, s, far, far), (-s, s, 0.005, far)].map(|(x, z, u, v)| {
            let (x, z) = (x * yc - z * ys, z * yc + x * ys);
            let (y, z) = (-z * ts, z * tc + 4.0 * w);
            let k = w / 2.0 * 5.0 / z;
            (((x * k + w / 2.0) * 65536.0) as i32, ((y * k + h / 2.0) * 65536.0) as i32, u, v)
        })
    }

    /// Rows a height of 65535 rises, times 65536 / 128 (0x634b8c).
    fn rise(&self) -> i32 {
        (65536.0 * self.height * self.size * self.tilt.cos()) as i32
    }
}

/// Bryce's polygon filler 0x5f58a0 for the plate: spans at 16.16 rows from the lowest corner up
/// by `step`. Each edge starts at its lower corner on the first row in it, wherever that is, and
/// goes on by whole 65536ths a row, so its errors add up as the original's do (0x5f5bda,
/// 0x5f5e5f). Calls `span(x0, x1, y, u0, v0, u1, v1)`.
fn fill(quad: &[Corner; 4], step: f64, n: f64, mut span: impl FnMut(i32, i32, i32, f64, f64, f64, f64)) {
    let (ymin, ymax) = extent(quad);
    let mut edges = [0, 1, 2, 3].map(|k| {
        let (p, c) = (quad[(k + 3) % 4], quad[k]);
        let from = if c.1 >= p.1 { c } else { p };
        let by = if c.1 == p.1 { 0.0 } else { -step / ((c.1 - p.1) as f64 / 65536.0) };
        let way = (((c.0 - p.0) as f64 * by) as i32, (c.2 - p.2) * n * by, (c.3 - p.3) * n * by);
        ((p.1.min(c.1), p.1.max(c.1)), (from.0, from.2 * n, from.3 * n), way)
    });
    let down = ((step * 65536.0) as i32).max(1);
    let mut y = ymax;
    while y >= ymin.max(0) {
        let mut on = (0..4).filter(|&k| edges[k].0 .0 <= y && y <= edges[k].0 .1);
        if let Some(a) = on.next() {
            let b = on.next().unwrap_or(a);
            let (l, r) = if edges[a].1 .0 > edges[b].1 .0 { (b, a) } else { (a, b) };
            let (p, q) = (edges[l].1, edges[r].1);
            span(p.0, q.0, y, p.1, p.2, q.1, q.2);
            for k in if l == r { vec![l] } else { vec![l, r] } {
                let (_, at, way) = &mut edges[k];
                *at = (at.0 + way.0, at.1 + way.1, at.2 + way.2);
            }
        }
        y -= down;
    }
}

fn extent(quad: &[Corner; 4]) -> (i32, i32) {
    (quad.iter().map(|q| q.1).min().unwrap(), quad.iter().map(|q| q.1).max().unwrap())
}

/// Rows from span to span, for `rows` of them on the plate (0x5f5a8e).
fn step_of(quad: &[Corner; 4], rows: f64) -> f64 {
    let (ymin, ymax) = extent(quad);
    let high = ymax - ymin;
    if ((high >> 16) as f64) < rows { if high < 0x10000 { 1.0 / rows } else { high as f64 / rows / 65536.0 } } else { 1.0 }
}

/// What is shown: `n` by `n` heights, the bracket and the colours of the heights' high bytes.
pub struct Ground<'a> {
    pub n: usize,
    pub map: &'a [u16],
    pub lo: i32,
    pub hi: i32,
    pub palette: &'a [[u8; 3]; 256],
}

fn unsigned_cap(c: i32, m: i32) -> i32 {
    c.clamp(0, m)
}

/// The terrain (alpha 255 where drawn). `full`: with cast shadows and nearly two spans a row of
/// heights (0x5f52d0); else as while it is turned (0x5f4e30). What is left at 0 in the program
/// ([0x639b78]) makes the light's slope four times 16 and the shadows' reach once.
/// * h = bilinear (0xffff - map) >> 8, at least what the bracket's top leaves; H = 255 - h; the
///   column rises to row - (k H >> 17). Below the bracket nothing is drawn.
/// * light: s = 255 - clamp((h - h left of it) << 4, -64, 192).
/// * cast shadow: columns x - 5 down to x - h, the first with H there - H - (x - column) = d > 0
///   takes s times 180, 165, 160, 155, 150, 145, 140, 135 (d = 1..8) or 125 of 256.
pub fn terrain(view: &View, g: &Ground, full: bool) -> Image {
    let (wide, tall) = (view.wide, view.tall);
    let mut img = Image { w: wide, h: tall, px: vec![[0; 4]; wide * tall] };
    let quad = view.plate(g.n);
    let k = view.rise();
    let mut line = vec![30000i32; wide];
    let mut left = vec![0i32; wide + 1];
    let (thr, min) = (0x100 - (g.lo >> 8), 0x100 - (g.hi >> 8));
    let base = ((255 - thr) * k) >> 17;
    let lowest = tall as i32 + ((k * 255) >> 17);
    let last = g.n as i32 - 1;
    let step = step_of(&quad, if full { 1.75 * g.n as f64 } else { (1.5 * g.n as f64).min(192.0) });
    fill(&quad, step, g.n as f64, |x0, x1, y, u0, v0, u1, v1| {
        let row = (y + 0x8000) >> 16;
        let (xs, mut xe) = (x0 >> 16, (x1 + 0xffff) >> 16);
        if row >= lowest || row < 0 || xs >= wide as i32 || xe < 0 || xs >= xe {
            return;
        }
        let part = |a: f64, b: f64| ((b - a) / (xe - xs) as f64 * 65536.0 * 0.99999999) as i32;
        let (du, dv) = (part(u0, u1), part(v0, v1));
        let (mut u, mut v) = ((u0 * 65536.0) as i32, (v0 * 65536.0) as i32);
        xe = xe.min(wide as i32 - 1);
        let start = xs.max(0);
        for x in xs..=xe {
            let (uu, vv) = (u, v);
            u = u.wrapping_add(du);
            v = v.wrapping_add(dv);
            if x < 0 || line[x as usize] <= 0 {
                continue;
            }
            let xi = x as usize;
            let (iu, iv) = (unsigned_cap(uu >> 16, last), unsigned_cap(vv >> 16, last));
            let at = |u: i32, v: i32| (0xffff - g.map[v as usize * g.n + u as usize] as i32) >> 8;
            let (ju, jv) = ((iu + 1).min(last), (iv + 1).min(last));
            let (fu, fv) = (uu & 0xffff, vv & 0xffff);
            let a = at(iu, iv) + (((at(ju, iv) - at(iu, iv)) * fu) >> 16);
            let b = at(iu, jv) + (((at(ju, jv) - at(iu, jv)) * fu) >> 16);
            let h = (a + (((b - a) * fv) >> 16)).max(min);
            let up = 255 - h;
            let top = (row - ((k * up) >> 17)).max(0);
            if h > thr {
                let c = (row - base).max(0);
                if line[xi] != 30000 && line[xi] > c {
                    line[xi] = c.min(tall as i32 - 1);
                }
                continue;
            }
            if line[xi] == 30000 {
                line[xi] = (row - base).min(tall as i32 - 1);
            }
            if line[xi] > top {
                let d = ((h << 4) - ((255 - left[xi]) << 4)).clamp(-0x40, 0xc0);
                let mut s = 255 - d;
                if full {
                    let stop = (x - h).max(start);
                    let mut c = x - 5;
                    while x - 5 > stop && c >= stop {
                        let d = c - up - x + left[c as usize + 1];
                        if d > 0 {
                            const T: [i32; 8] = [180, 165, 160, 155, 150, 145, 140, 135];
                            s = (s * T.get(d as usize - 1).unwrap_or(&125)) >> 8;
                            break;
                        }
                        c -= 1;
                    }
                }
                let p = g.palette[unsigned_cap(up, 255) as usize].map(|b| unsigned_cap((((b as i32 * s) >> 8) * 255) >> 8, 255) as u8);
                for r in top..=line[xi] {
                    if (r as usize) < tall {
                        img.px[r as usize * wide + xi] = [p[0], p[1], p[2], 255];
                    }
                }
                line[xi] = top;
            }
            left[xi + 1] = up;
        }
    });
    img
}

/// The plate's shadow under it, twice (0x50a356 .. 0x50a3aa, 0x5f4a70): 15 rows down, then 5
/// right and 10 down, each taking 50 of 256 off what is there. Ground under the bracket throws
/// none.
pub fn shadow(px: &mut [[u8; 4]], w: usize, h: usize, at: (i32, i32), view: &View, g: &Ground) {
    let (wide, tall) = (view.wide, view.tall);
    let plate = view.plate(g.n);
    let (thr, last) = (0x100 - (g.lo >> 8), g.n as i32 - 1);
    for (dx, dy) in [(0, 15), (5, 10)] {
        let q = plate.map(|c| (c.0 + (dx << 16), c.1 + (dy << 16), c.2, c.3));
        fill(&q, 1.0, g.n as f64, |x0, x1, y, u0, v0, u1, v1| {
            let row = (y + 0x8000) >> 16;
            let (xs, xe) = (x0 >> 16, (x1 + 0xffff) >> 16);
            if row < 0 || row >= tall as i32 || xs >= xe {
                return;
            }
            let part = |a: f64, b: f64| (b - a) / (xe - xs) as f64;
            for x in xs.max(0)..xe.min(wide as i32 - 1) {
                let i = (x - xs) as f64;
                let (u, v) = ((u0 + part(u0, u1) * i) as i32, (v0 + part(v0, v1) * i) as i32);
                let map = g.map[unsigned_cap(v, last) as usize * g.n + unsigned_cap(u, last) as usize];
                let (sx, sy) = (at.0 + x, at.1 + row);
                if (0xffff - map as i32) >> 8 <= thr && sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                    for c in &mut px[sy as usize * w + sx as usize][..3] {
                        *c = (*c as i32 + ((-(50 * *c as i32)) >> 8)) as u8;
                    }
                }
            }
        });
    }
}
