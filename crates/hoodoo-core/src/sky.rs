//! Sky & Fog: the dome gradient, sun, cloud layer, haze and ground fog.

use crate::noise::Noise;
use glam::Vec3;

#[derive(Clone)]
pub struct Sky {
    pub zenith: Vec3,
    pub horizon: Vec3,
    /// Direction *towards* the sun.
    pub sun_dir: Vec3,
    pub sun_color: Vec3,
    pub sun_size: f32,
    pub ambient: Vec3,
    /// 0..1, how much of the sky the cloud layer covers.
    pub cloud_cover: f32,
    pub cloud_height: f32,
    pub cloud_scale: f32,
    pub haze_density: f32,
    pub haze_color: Vec3,
    pub fog_density: f32,
    pub fog_height: f32,
    pub fog_color: Vec3,
    /// 0..1, Bryce's "Shadows" slider.
    pub shadow_intensity: f32,
    pub noise: Noise,
    /// Sky dome parameters read from a Bryce scene; when set, the dome uses Bryce's model.
    pub bryce: Option<BryceDome>,
}

/// Bryce 3D sky dome parameters (C3dBaseSky record).
#[derive(Clone, Copy, Debug)]
pub struct BryceDome {
    pub sky_color: Vec3,
    pub horizon_color: Vec3,
    pub haze_amount: f32,
    pub cloud_color: Vec3,
}

impl Default for Sky {
    fn default() -> Self {
        Sky {
            zenith: Vec3::new(0.10, 0.25, 0.62),
            horizon: Vec3::new(0.70, 0.80, 0.92),
            sun_dir: Vec3::new(-0.6, 0.45, -0.55).normalize(),
            sun_color: Vec3::new(1.0, 0.95, 0.85) * 1.15,
            sun_size: 0.9995,
            ambient: Vec3::new(0.45, 0.52, 0.65),
            cloud_cover: 0.45,
            cloud_height: 400.0,
            cloud_scale: 900.0,
            haze_density: 0.0012,
            haze_color: Vec3::new(0.72, 0.80, 0.90),
            fog_density: 0.0,
            fog_height: 5.0,
            fog_color: Vec3::new(0.85, 0.87, 0.9),
            shadow_intensity: 0.85,
            noise: Noise::new(1999),
            bryce: None,
        }
    }
}

impl Sky {
    /// Colour seen looking along `dir` with nothing in the way.
    pub fn background(&self, origin: Vec3, dir: Vec3) -> Vec3 {
        let up = dir.y.max(0.0);
        let t = up.powf(0.45);
        let mut c = self.horizon.lerp(self.zenith, t);
        if dir.y < 0.0 {
            // Below the horizon with no ground: fade to a darker haze.
            c = self.horizon * 0.8;
        }
        if let Some(b) = &self.bryce {
            // Sky colour, warmed toward the horizon colour near the horizon, then hazed.
            // Haze optical depth: 0.58 * amount at the zenith, growing with the path length.
            let s = dir.y.max(0.02);
            let g = (1.0 - s).powi(8) * 0.55;
            c = b.sky_color.lerp(b.horizon_color, g);
            let tau = b.haze_amount * 0.58 / s.powf(0.6);
            c = c.lerp(self.haze_color, 1.0 - (-tau).exp());
        }

        // Sun disk and glow.
        let cos_sun = dir.dot(self.sun_dir);
        if cos_sun > self.sun_size {
            c = self.sun_color * 4.0;
        } else {
            let glow = cos_sun.max(0.0).powf(300.0) * 0.8 + cos_sun.max(0.0).powf(12.0) * 0.18;
            c += self.sun_color * glow;
        }

        // Cloud layer: a horizontal plane sampled with fractal noise.
        if self.cloud_cover > 0.0 && dir.y > 0.01 {
            let t = (self.cloud_height - origin.y) / dir.y;
            if t > 0.0 {
                let p = origin + dir * t;
                let q = p / self.cloud_scale;
                let n = self.noise.fbm(Vec3::new(q.x, 0.0, q.z), 7, 2.1, 0.5) * 0.5 + 0.5;
                let threshold = 1.0 - self.cloud_cover;
                let density = ((n - threshold) / (1.0 - threshold + 1e-4)).clamp(0.0, 1.0);
                let density = density.powf(0.7);
                // Self-shadowing: sample towards the sun.
                let ps = q + Vec3::new(self.sun_dir.x, 0.0, self.sun_dir.z) * 0.04;
                let ns = self.noise.fbm(Vec3::new(ps.x, 0.0, ps.z), 7, 2.1, 0.5) * 0.5 + 0.5;
                let shade = 1.0 - ((ns - threshold) / (1.0 - threshold + 1e-4)).clamp(0.0, 1.0) * 0.45;
                let base = self.bryce.map_or(Vec3::ONE, |b| b.cloud_color);
                let cloud = base * shade * 1.05 + self.sun_color * 0.08;
                // Distant clouds melt into the horizon.
                let fade = (dir.y * 6.0).clamp(0.0, 1.0);
                c = c.lerp(cloud, density * fade);
            }
        }
        c
    }

    /// Apply aerial perspective (haze) and ground fog to a surface colour seen at distance `dist`.
    pub fn atmosphere(&self, color: Vec3, origin: Vec3, hit: Vec3, dist: f32) -> Vec3 {
        let mut c = color;
        if self.haze_density > 0.0 {
            let k = 1.0 - (-dist * self.haze_density).exp();
            c = c.lerp(self.haze_color, k);
        }
        if self.fog_density > 0.0 {
            // Fraction of the path below fog height (approximation).
            let lo = origin.y.min(hit.y);
            let hi = origin.y.max(hit.y);
            let frac = if hi <= self.fog_height {
                1.0
            } else if lo >= self.fog_height {
                0.0
            } else {
                (self.fog_height - lo) / (hi - lo)
            };
            let k = 1.0 - (-dist * frac * self.fog_density).exp();
            c = c.lerp(self.fog_color, k);
        }
        c
    }
}
