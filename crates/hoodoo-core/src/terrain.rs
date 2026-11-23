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
