//! Terrain heightfields: the grid behind Bryce's Terrain Editor.
//! Heights are stored normalised to [0, 1]; the object's box scales them into the world.

use crate::noise::{Noise, Rng};
use glam::Vec3;

#[derive(Clone)]
pub struct HeightField {
    pub res: usize,
    pub h: Vec<f32>,
}

impl HeightField {
    pub fn flat(res: usize) -> Self {
        HeightField { res, h: vec![0.0; res * res] }
    }

    #[inline]
    pub fn get(&self, x: usize, z: usize) -> f32 {
        self.h[z * self.res + x]
    }

    #[inline]
    fn set(&mut self, x: usize, z: usize, v: f32) {
        self.h[z * self.res + x] = v;
    }

    /// The terrain Bryce 3D makes for the Create palette's terrain icon, 128 x 128 heights of
    /// 0..65535, from the C library's rand() (`rand` returns its next value, 0..32767).
    ///
    /// Bryce 3D.exe 0x555800 and 0x555b70 with their helpers, read from the disassembly:
    /// an 8 x 8 grid of rand() / 32767 * 65535 rounded; resized to 16 (0x555c00: bilinear,
    /// truncated); then, at each size up to 128: at 32 the falloff; noise (0x555f70: each
    /// height moved by a rand() in +-d, d half of (height * amp / 65535 + amp - amp / 2), at
    /// least 1, amp 0x7fff halved each round); the border set to 0 (0x556170); the next size.
    /// Last the falloff again (0x556060: each height times exp(-6.4 d2 / n^2), d2 the squared
    /// distance in cells from (n / 2, n / 2), as Axiom's exp2_ of that over ln 2) and the
    /// stretch of lowest..highest to 0..65535 (0x5561e0).
    ///
    /// Checked against the terrain record of the duck saved by the original right after the
    /// first click on the icon (real/ns_ter): all 16,384 heights are the same, rand() starting
    /// from seed 1 as a fresh session does.
    pub fn bryce_new(rand: &mut dyn FnMut() -> u32) -> Vec<u16> {
        const K: f64 = 3.051850947599719e-05;
        let mut n = 8usize;
        let mut h: Vec<u16> = (0..n * n).map(|_| (rand() as f64 * K * 65535.0 + 0.5) as i64 as u16).collect();
        let resize = |h: &Vec<u16>, n: usize, m: usize| -> (Vec<u16>, usize) {
            let m = (m >> 4).max(1) << 4;
            if m == n {
                return (h.clone(), n);
            }
            let m1 = (m - 1) as f64;
            let mut out = vec![0u16; m * m];
            for r in 0..m {
                let (fy, iy) = ((r * (n - 1)) as f64 / m1, r * (n - 1) / (m - 1));
                let ty = fy - iy as f64;
                for c in 0..m {
                    let (fx, ix) = ((c * (n - 1)) as f64 / m1, c * (n - 1) / (m - 1));
                    let tx = fx - ix as f64;
                    let i = iy * n + ix;
                    let h00 = h[i] as i32;
                    let h10 = if iy < n - 1 { h[i + n] as i32 } else { h00 };
                    let h01 = if ix < n - 1 { h[i + 1] as i32 } else { h00 };
                    let h11 = if iy < n - 1 && ix < n - 1 { h[i + n + 1] as i32 } else { h00 };
                    let a = (h01 - h00) as f64 * tx + h00 as f64;
                    let b = (h11 - h10) as f64 * tx + h10 as f64;
                    out[r * m + c] = ((b - a) * ty + a) as i64 as u16;
                }
            }
            (out, m)
        };
        let falloff = |h: &mut Vec<u16>, n: usize| {
            let (half, k) = ((n >> 1) as f64, 6.4 / (n * n) as f64);
            for r in 0..n {
                let ry = (r as f64 - half) * (r as f64 - half);
                for c in 0..n {
                    let d2 = (c as f64 - half) * (c as f64 - half) + ry;
                    let v = &mut h[r * n + c];
                    *v = (2f64.powf(k * d2 * -1.442_695_040_888_963_4) * *v as f64) as i64 as u16;
                }
            }
        };
        let (mut amp, mut want) = (0x7fffi32, 16usize);
        (h, n) = resize(&h, n, want);
        loop {
            if n == 0x20 {
                falloff(&mut h, n);
            }
            let d0 = amp / 2;
            for v in h.iter_mut() {
                let x = *v as i32;
                let d = ((x * amp / 65535 + amp - d0) >> 1).max(1);
                let moved = (rand() as f64 * K * (2 * d) as f64 + 0.5) as i32 - d + x - 0x8000;
                *v = (moved.clamp(-0x8000, 0x7fff) + 0x8000) as u16;
            }
            for c in 0..n {
                h[c] = 0;
                h[(n - 1) * n + c] = 0;
                h[c * n] = 0;
                h[c * n + n - 1] = 0;
            }
            amp >>= 1;
            want *= 2;
            if n >= 128 {
                break;
            }
            (h, n) = resize(&h, n, want);
        }
        falloff(&mut h, n);
        let (lo, hi) = (*h.iter().min().unwrap() as i32, *h.iter().max().unwrap() as i32);
        for v in h.iter_mut() {
            *v = (((*v as f64 - 32768.0) + (0x7fff - lo) as f64) * 65535.0 / (hi - lo) as f64).clamp(0.0, 65535.0) as u16;
        }
        h
    }

    /// Bryce-style "Fractal" button: ridged multifractal blended with fBm.
    pub fn fractal(res: usize, seed: u64, ridge_mix: f32, frequency: f32) -> Self {
        let noise = Noise::new(seed);
        let mut rng = Rng::new(seed ^ 0xB4C3);
        let off = Vec3::new(rng.next_f32() * 100.0, rng.next_f32() * 100.0, rng.next_f32() * 100.0);
        let mut f = HeightField::flat(res);
        for z in 0..res {
            for x in 0..res {
                let p = Vec3::new(x as f32 / res as f32, 0.0, z as f32 / res as f32) * frequency + off;
                let r = noise.ridged(p, 8, 2.0, 0.5);
                let b = noise.fbm(p, 8, 2.0, 0.5) * 0.5 + 0.5;
                f.set(x, z, r * ridge_mix + b * (1.0 - ridge_mix));
            }
        }
        f.normalize();
        f
    }

    /// Rescale heights to [0, 1].
    pub fn normalize(&mut self) {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for &v in &self.h {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let span = (hi - lo).max(1e-6);
        for v in &mut self.h {
            *v = (*v - lo) / span;
        }
    }

    /// Fade the edges down to zero so the terrain sits on the ground plane,
    /// like the default Bryce terrain with its border lowered.
    pub fn edge_falloff(&mut self, width: f32) {
        let n = self.res as f32 - 1.0;
        for z in 0..self.res {
            for x in 0..self.res {
                let u = x as f32 / n;
                let v = z as f32 / n;
                let d = u.min(1.0 - u).min(v).min(1.0 - v);
                let t = (d / width).clamp(0.0, 1.0);
                let s = t * t * (3.0 - 2.0 * t);
                let i = z * self.res + x;
                self.h[i] *= s;
            }
        }
    }

    /// Simple hydraulic-style erosion: water drops carve channels and deposit sediment.
    pub fn erode(&mut self, drops: usize, seed: u64) {
        let mut rng = Rng::new(seed);
        let n = self.res;
        for _ in 0..drops {
            let mut x = rng.next_f32() * (n - 2) as f32;
            let mut z = rng.next_f32() * (n - 2) as f32;
            let mut sediment = 0.0f32;
            let mut water = 1.0f32;
            for _ in 0..64 {
                let (ix, iz) = (x as usize, z as usize);
                if ix < 1 || iz < 1 || ix >= n - 2 || iz >= n - 2 {
                    break;
                }
                let gx = self.get(ix + 1, iz) - self.get(ix - 1, iz);
                let gz = self.get(ix, iz + 1) - self.get(ix, iz - 1);
                let len = (gx * gx + gz * gz).sqrt();
                if len < 1e-6 {
                    break;
                }
                let h0 = self.get(ix, iz);
                x -= gx / len;
                z -= gz / len;
                let (nx, nz) = (x as usize, z as usize);
                if nx < 1 || nz < 1 || nx >= n - 2 || nz >= n - 2 {
                    break;
                }
                let dh = self.get(nx, nz) - h0;
                let capacity = (-dh).max(0.0) * water * 4.0;
                if sediment > capacity || dh > 0.0 {
                    let dep = if dh > 0.0 { sediment.min(dh) } else { (sediment - capacity) * 0.3 };
                    sediment -= dep;
                    self.h[iz * n + ix] += dep;
                } else {
                    let ero = ((capacity - sediment) * 0.3).min(-dh);
                    sediment += ero;
                    self.h[iz * n + ix] -= ero;
                }
                water *= 0.98;
            }
        }
    }

    /// Box blur, the Terrain Editor's "Smoothing".
    pub fn smooth(&mut self, passes: usize) {
        let n = self.res;
        for _ in 0..passes {
            let src = self.h.clone();
            for z in 1..n - 1 {
                for x in 1..n - 1 {
                    let mut s = 0.0;
                    for dz in 0..3 {
                        for dx in 0..3 {
                            s += src[(z + dz - 1) * n + (x + dx - 1)];
                        }
                    }
                    self.h[z * n + x] = s / 9.0;
                }
            }
        }
    }

    /// Normal in grid-local space (x, z spanning [0,1], y in [0,1]), central differences.
    pub fn local_normal(&self, x: usize, z: usize) -> Vec3 {
        let n = self.res;
        let s = (n - 1) as f32;
        let hl = self.get(x.saturating_sub(1), z);
        let hr = self.get((x + 1).min(n - 1), z);
        let hd = self.get(x, z.saturating_sub(1));
        let hu = self.get(x, (z + 1).min(n - 1));
        let dx = (x.min(n - 1) + 1).min(n - 1) as f32 - x.saturating_sub(1) as f32;
        let dz = (z.min(n - 1) + 1).min(n - 1) as f32 - z.saturating_sub(1) as f32;
        // gradient in local units: dh / (cells / s)
        Vec3::new(-(hr - hl) / (dx / s), 1.0, -(hu - hd) / (dz / s))
    }
}

/// Terrain Editor operations (Elevation panel and brush).
impl HeightField {
    /// "Invert": flip the heights.
    pub fn invert(&mut self) {
        for v in &mut self.h {
            *v = 1.0 - *v;
        }
    }

    /// "Raise/Lower": shift every height, clamped to [0, 1].
    pub fn raise(&mut self, d: f32) {
        for v in &mut self.h {
            *v = (*v + d).clamp(0.0, 1.0);
        }
    }

    /// "Sharpening": unsharp mask against a one-pass smooth.
    pub fn sharpen(&mut self, amount: f32) {
        let mut s = self.clone();
        s.smooth(1);
        for (v, b) in self.h.iter_mut().zip(&s.h) {
            *v = (*v + (*v - b) * amount).clamp(0.0, 1.0);
        }
    }

    /// Edge shaping: 0 gaussian, 1 square, 2 round. Lowers heights towards the border.
    pub fn edges(&mut self, kind: u32) {
        let n = self.res;
        for z in 0..n {
            for x in 0..n {
                let (u, v) = (x as f32 / (n - 1) as f32 * 2.0 - 1.0, z as f32 / (n - 1) as f32 * 2.0 - 1.0);
                let d = match kind {
                    1 => u.abs().max(v.abs()),
                    2 => (u * u + v * v).sqrt(),
                    _ => (u * u + v * v).sqrt() * 0.9,
                };
                let k = match kind {
                    0 => (-(d * d) * 2.5).exp(),
                    _ => (1.0 - ((d - 0.75) / 0.25).clamp(0.0, 1.0)).powf(0.5),
                };
                let i = z * n + x;
                self.h[i] *= k;
            }
        }
    }

    /// Noise: 0 basic (everywhere), 1 slope (where steep), 2 height (on high ground).
    pub fn add_noise(&mut self, kind: u32, amount: f32, seed: u64) {
        let noise = Noise::new(seed);
        let n = self.res;
        let src = self.clone();
        for z in 0..n {
            for x in 0..n {
                let p = Vec3::new(x as f32 / n as f32 * 24.0, 0.0, z as f32 / n as f32 * 24.0);
                let r = noise.fbm(p, 3, 2.0, 0.5) * amount;
                let w = match kind {
                    1 => {
                        let nn = src.local_normal(x, z);
                        (1.0 - nn.y).clamp(0.0, 1.0) * 4.0
                    }
                    2 => src.get(x, z),
                    _ => 1.0,
                };
                self.h[z * n + x] = (src.get(x, z) + r * w).clamp(0.0, 1.0);
            }
        }
    }

    /// Brush stroke at (u, v) in [0, 1]²: radius in grid fractions, hardness 0..1 (edge falloff),
    /// flow = height change at the centre. Negative flow lowers.
    pub fn brush(&mut self, u: f32, v: f32, radius: f32, hardness: f32, flow: f32) {
        let n = self.res;
        let r = (radius * n as f32).max(1.0);
        let (cx, cz) = (u * (n - 1) as f32, v * (n - 1) as f32);
        let (x0, x1) = (((cx - r).floor().max(0.0)) as usize, ((cx + r).ceil() as usize).min(n - 1));
        let (z0, z1) = (((cz - r).floor().max(0.0)) as usize, ((cz + r).ceil() as usize).min(n - 1));
        for z in z0..=z1 {
            for x in x0..=x1 {
                let d = (((x as f32 - cx).powi(2) + (z as f32 - cz).powi(2)).sqrt() / r).min(1.0);
                if d >= 1.0 {
                    continue;
                }
                let k = if d < hardness { 1.0 } else { 0.5 + 0.5 * (std::f32::consts::PI * (d - hardness) / (1.0 - hardness).max(1e-3)).cos() };
                let i = z * n + x;
                self.h[i] = (self.h[i] + flow * k).clamp(0.0, 1.0);
            }
        }
    }

    /// Resample to a new grid side (Bryce's resolution popup).
    pub fn resample(&self, n: usize) -> HeightField {
        let mut out = HeightField::flat(n);
        let s = (self.res - 1) as f32 / (n - 1).max(1) as f32;
        for z in 0..n {
            for x in 0..n {
                let (fx, fz) = (x as f32 * s, z as f32 * s);
                let (ix, iz) = (fx as usize, fz as usize);
                let (ax, az) = (fx - ix as f32, fz - iz as f32);
                let g = |x: usize, z: usize| self.get(x.min(self.res - 1), z.min(self.res - 1));
                let a = g(ix, iz) * (1.0 - ax) + g(ix + 1, iz) * ax;
                let b = g(ix, iz + 1) * (1.0 - ax) + g(ix + 1, iz + 1) * ax;
                out.h[z * n + x] = a * (1.0 - az) + b * az;
            }
        }
        out
    }
}

#[cfg(test)]
mod bryce_new_tests {
    /// The first terrain of a session (rand() from seed 1), against what the original saved
    /// (real/ns_ter): the heights' sum, the highest, and eight of the middle row.
    #[test]
    fn first_terrain_of_a_session() {
        let mut seed = 1u32;
        let mut rand = move || {
            seed = seed.wrapping_mul(214013).wrapping_add(2531011);
            (seed >> 16) & 0x7fff
        };
        let h = super::HeightField::bryce_new(&mut rand);
        assert_eq!(h.len(), 128 * 128);
        assert_eq!(h.iter().map(|&v| v as u64).sum::<u64>(), 168_253_012);
        assert_eq!(*h.iter().max().unwrap(), 65533);
        assert_eq!(&h[64 * 128 + 60..64 * 128 + 68], &[39711, 45295, 46686, 47324, 54668, 58978, 56349, 56272]);
    }
}
