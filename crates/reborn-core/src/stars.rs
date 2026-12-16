//! Bryce's star field (docs/re-notes/stars.md): generated once from the sky record's seed, star count and
//! comet count (record 0x360 / 0x364 / 0x368, memory sky +0x318 / +0x31c / +0x320) by 0x58e250, indexed in
//! a 90 × 45 grid of 4° cells (0x58e510, CellRect 0x58e7c0) and drawn by the dome 0x5913c0 at
//! 0x59379e..0x59402a.

use glam::{DVec3, Vec3};
use std::f64::consts::PI;

thread_local! {
    /// The double direction of the sky ray being shaded (the precision lane, scene::RAY64), set by the
    /// tracer's miss path. Bryce tests the star discs with the ray context's doubles (0x59387b..0x593897);
    /// a core disc's edge is within 1e-8 of cosInner over a few pixels, and our f32 direction moves the
    /// dot product by about that much. gdb, calib4's Render to Disk pixel (306, 475): Bryce's first ray
    /// (-0.8381501187429072, -0.5436639322595038, 0.043976211880790685), our f32 one (-0.838150144,
    /// -0.543663919, 0.043976210). Our samples (0.25, 0.25) and (0, 0.5) of that pixel fell inside
    /// star 613's core by 1.4e-9 and 2.1e-8 and made it (84, 87, 81) against Bryce's (28, 29, 27).
    /// REBORN_STARF32 tests with the f32 direction.
    pub static DIR64: std::cell::Cell<Option<DVec3>> = const { std::cell::Cell::new(None) };
}

#[derive(Clone, Debug)]
pub struct Star {
    /// 4 = star, 2 = comet.
    pub kind: u32,
    pub d: DVec3,
    pub rgb: [f32; 3],
    pub intensity: f64,
    pub cos_outer: f64,
    pub cos_inner: f64,
}

#[derive(Clone, Debug)]
pub struct StarField {
    pub stars: Vec<Star>,
    cols: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
}

/// MSVCRT rand: state = state·214013 + 2531011, rand = (state >> 16) & 0x7fff; srand sets the state.
struct Msvcrt(u32);
impl Msvcrt {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.0 >> 16) & 0x7fff) as f64 * 3.051_850_947_599_719e-5
    }
}

/// x87 FISTP-free truncation as _ftol (0x61fba0): toward zero.
fn ftol(x: f64) -> i64 {
    x.trunc() as i64
}

/// CellRect 0x58e7c0: (col0, row0, col1, row1); cos_r = 0 is the renderer's point lookup.
fn cell_rect(d: DVec3, cos_r: f64, cols: usize, rows: usize) -> (i64, i64, i64, i64) {
    let theta = (-d.y).clamp(-1.0, 1.0).acos();
    let v = theta / PI;
    let u = if v == 0.0 || v == 1.0 {
        0.0
    } else {
        let u = (d.x / theta.sin()).clamp(-1.0, 1.0).acos() / (2.0 * PI);
        if d.z <= 0.0 { 1.0 - u } else { u }
    };
    let (cf, rf) = (cols as f64, rows as f64);
    if cos_r == 0.0 {
        let c = ftol(cf * u);
        let r = ftol(rf * v);
        return (c, r, c, r);
    }
    let r = cos_r.acos();
    let row1 = ftol(rf * (v + r / PI).min(1.0));
    let row0 = ftol(rf * (v - r / PI).max(0.0));
    // Literally an angle subtracted from a cosine (0x58e9a9..0x58e9b3).
    let den = d.y.clamp(-1.0, 1.0).asin().cos() - r;
    let du = if den <= 1e-7 { 0.25 } else { ((r.tan() / den).atan() / (2.0 * PI)).min(0.25) };
    let mut hi = u + du;
    if hi > 1.0 {
        hi -= 1.0;
    }
    let col1 = ftol(cf * hi);
    let mut lo = u - du;
    if lo < 0.0 {
        lo += 1.0;
    }
    let mut col0 = ftol(cf * lo);
    if col0 > col1 {
        col0 -= cols as i64;
    }
    (col0, row0, col1, row1)
}

impl StarField {
    /// The generator 0x58e250(seed, count, comets) and the grid 0x58e510(4, 4).
    pub fn generate(seed: u32, count: u32, comets: u32) -> Self {
        let count = count.max(comets) as usize;
        let mut rng = Msvcrt(seed);
        let mut left = comets;
        let mut stars = Vec::with_capacity(count);
        while stars.len() < count {
            // Eight rand() calls per attempt, in this order (0x58e2fa..0x58e40b).
            let x = 1.0 - 2.0 * rng.next();
            let y = 1.0 - 2.0 * rng.next();
            let z = 1.0 - 2.0 * rng.next();
            let mut d = DVec3::new(x, y, z);
            d *= 1.0 / d.length_squared().sqrt();
            let mut rgb = [(1.0 - 0.1 * rng.next()) as f32, (1.0 - 0.1 * rng.next()) as f32, (1.0 - 0.1 * rng.next()) as f32];
            let mut intensity = 1.2 - 0.7 * rng.next();
            let v = 0.999_999_5 - 1e-6 * rng.next();
            let mut cos_inner = v;
            let mut cos_outer = (v.acos() - 0.026_179_938_779_91).cos();
            let mut kind = 4;
            if left != 0 {
                left -= 1;
                kind = 2;
                rgb[0] = (rgb[0] as f64 * 0.8) as f32;
                rgb[1] = (rgb[1] as f64 * 0.9) as f32;
                intensity *= 0.32;
                cos_outer = 0.122_173_047_639_58f64.cos();
                cos_inner = 0.017_453_292_519_94f64.cos();
            }
            // Stars near the poles are regenerated in the same slot (0x58e496..0x58e4c0).
            if d.y.abs() >= cos_outer {
                continue;
            }
            stars.push(Star { kind, d, rgb, intensity, cos_outer, cos_inner });
        }
        let (cols, rows) = (90usize, 45usize);
        let mut cells = vec![Vec::new(); cols * rows];
        for (i, s) in stars.iter().enumerate() {
            let (c0, r0, c1, r1) = cell_rect(s.d, s.cos_outer, cols, rows);
            for col in c0..=c1 {
                for row in r0..=r1 {
                    let mut c = col;
                    if c < 0 {
                        c += cols as i64;
                    }
                    if col >= cols as i64 {
                        c -= cols as i64;
                    }
                    let mut r = row;
                    if r < 0 {
                        r += rows as i64;
                    }
                    if row >= rows as i64 {
                        r -= rows as i64;
                    }
                    if let Some(cell) = cells.get_mut(r as usize * cols + c as usize) {
                        cell.push(i as u32);
                    }
                }
            }
        }
        StarField { stars, cols, rows, cells }
    }

    /// The dome's star loop (0x593802..0x594024) on the dome colour `col` with visibility f.
    /// `sun` is the sun direction (sky+0x348), `haze` the haze amount (sky+0x238), `c574` / `c568`
    /// the haze extinction and colour.
    pub fn apply(&self, mut col: Vec3, d: Vec3, f: f32, sun: Vec3, haze: f32, c574: Vec3, c568: Vec3) -> Vec3 {
        let dd3 = DIR64
            .with(|c| c.get())
            .filter(|v| (v.as_vec3() - d).abs().max_element() < 1e-6 && !crate::envflag::flag("REBORN_STARF32"))
            .unwrap_or(d.as_dvec3());
        let (c, r, _, _) = cell_rect(dd3, 0.0, self.cols, self.rows);
        // A ray straight up indexes one past the grid in Bryce; clamp.
        let idx = (r.clamp(0, self.rows as i64 - 1) as usize) * self.cols + c.clamp(0, self.cols as i64 - 1) as usize;
        let f = f.clamp(0.0, 1.0) as f64;
        let lerp = |a: Vec3, b: Vec3, t: f64| a + (b - a) * t as f32;
        let l = sun.as_dvec3();
        for &i in &self.cells[idx] {
            let s = &self.stars[i as usize];
            let (co, ci) = (s.cos_outer, s.cos_inner);
            let dd = dd3.dot(s.d);
            if dd < co {
                continue;
            }
            let cc = Vec3::from(s.rgb) * s.intensity as f32;
            if s.kind & 2 != 0 {
                let p = if dd.abs() < 1e-7 { dd3 } else { (dd3 / dd - s.d).normalize_or_zero() };
                let ls = l.dot(s.d);
                let t = if ls.abs() < 1e-7 { -l } else { (s.d - l / ls).normalize_or_zero() * ls.signum() };
                let cth = t.dot(p);
                if cth > -1.0 {
                    let rr = (1.0 - dd) / (1.0 - co);
                    let a = ((1.0 + 150.0 * (0.2 * rr).max(0.0).powf(0.75)) * (1.0 - cth) * 0.5).min(1.0);
                    let b = (a + (1.0 - a) * rr.max(0.0).sqrt()).min(1.0);
                    col = lerp(col, cc * 0.75, f * (1.0 - b));
                }
            }
            if dd > ci {
                if s.kind & 2 != 0 {
                    let q = (1.0 - dd) / (1.0 - ci);
                    col = lerp(col, cc, f * (-4.0 * q).exp());
                } else {
                    col = lerp(col, cc, f);
                }
            } else if s.kind & 4 != 0 {
                let t = (ci - dd) / (ci - co);
                let h = cc * c574 * c568 * f as f32;
                let hz = 0.2 * haze as f64;
                let g = if hz.abs() < 1e-10 { 0.0 } else { hz.max(0.0).powf(0.781_730_067_425_85) };
                col = lerp(col, h, (1.0 - t.max(0.0).powf(0.05)) * g * f);
            }
        }
        col
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn msvcrt_rand() {
        // srand(1): the first rand() values of MSVCRT are 41, 18467, 6334.
        let mut r = super::Msvcrt(1);
        let v: Vec<u32> = (0..3).map(|_| (r.next() / 3.051_850_947_599_719e-5).round() as u32).collect();
        assert_eq!(v, vec![41, 18467, 6334]);
    }
}
