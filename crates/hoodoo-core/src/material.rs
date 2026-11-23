//! Materials, modelled on the channels of Bryce's Materials Lab:
//! diffuse colour, ambience, specularity, reflection, transparency, refraction and bump.

use crate::noise::Noise;
use glam::Vec3;
use std::sync::Arc;

#[derive(Clone)]
pub enum Texture {
    Solid(Vec3),
    /// Colour by world altitude (the classic snow-capped-mountain look), with noise jitter.
    Altitude { stops: Vec<(f32, Vec3)>, min_y: f32, max_y: f32, jitter: f32, slope_rock: Option<Vec3> },
    /// The infamous checkerboard ground.
    Checker { a: Vec3, b: Vec3, scale: f32 },
    /// Mottled 3D noise between two colours (stone, granite).
    Mottle { a: Vec3, b: Vec3, scale: f32 },
    /// A Bryce procedural texture evaluated exactly as the original does.
    Bryce { tex: Arc<crate::btexture::Texture>, perm: Arc<crate::bnoise::Perm>, fallback: Vec3 },
}

#[derive(Clone)]
pub struct Bump {
    pub amount: f32,
    pub scale: f32,
}

#[derive(Clone)]
pub struct Material {
    pub texture: Texture,
    pub ambient: f32,
    pub diffuse: f32,
    pub specular: f32,
    pub shininess: f32,
    pub specular_color: Vec3,
    pub reflection: f32,
    pub transparency: f32,
    pub ior: f32,
    /// Use Fresnel to vary reflection with angle (water, glass).
    pub fresnel: bool,
    /// Floor for Fresnel reflectance (Bryce water reads as mirror-like even head-on).
    pub min_reflect: f32,
    pub bump: Option<Bump>,
    pub noise: Arc<Noise>,
    /// Bryce's separate Ambient Color; when unset the surface colour is used.
    pub ambient_color: Option<Vec3>,
    /// Bryce's Metallicity: tints reflections by the diffuse colour.
    pub metallic: f32,
}

impl Material {
    fn base(texture: Texture) -> Self {
        Material {
            texture,
            ambient: 0.35,
            diffuse: 0.85,
            specular: 0.0,
            shininess: 20.0,
            specular_color: Vec3::ONE,
            reflection: 0.0,
            transparency: 0.0,
            ior: 1.0,
            fresnel: false,
            min_reflect: 0.0,
            bump: None,
            noise: Arc::new(Noise::new(7)),
            ambient_color: None,
            metallic: 0.0,
        }
    }

    pub fn matte(color: Vec3) -> Self {
        Self::base(Texture::Solid(color))
    }

    pub fn chrome() -> Self {
        Material {
            diffuse: 0.05,
            ambient: 0.05,
            specular: 1.0,
            shininess: 120.0,
            reflection: 0.92,
            ..Self::base(Texture::Solid(Vec3::splat(0.8)))
        }
    }

    pub fn glass() -> Self {
        Material {
            diffuse: 0.0,
            ambient: 0.0,
            specular: 1.0,
            shininess: 200.0,
            reflection: 0.1,
            transparency: 0.92,
            ior: 1.5,
            fresnel: true,
            ..Self::base(Texture::Solid(Vec3::new(0.9, 0.95, 1.0)))
        }
    }

    pub fn water() -> Self {
        Material {
            diffuse: 0.15,
            ambient: 0.1,
            specular: 0.9,
            shininess: 300.0,
            reflection: 1.0,
            transparency: 0.0,
            ior: 1.33,
            fresnel: true,
            bump: Some(Bump { amount: 0.05, scale: 6.0 }),
            min_reflect: 0.35,
            ..Self::base(Texture::Solid(Vec3::new(0.02, 0.10, 0.16)))
        }
    }

    pub fn checker(a: Vec3, b: Vec3, scale: f32) -> Self {
        Self::base(Texture::Checker { a, b, scale })
    }

    pub fn mountain(min_y: f32, max_y: f32) -> Self {
        Material {
            bump: Some(Bump { amount: 0.25, scale: 3.0 }),
            ..Self::base(Texture::Altitude {
                stops: vec![
                    (0.00, Vec3::new(0.62, 0.55, 0.40)),
                    (0.10, Vec3::new(0.30, 0.42, 0.16)),
                    (0.40, Vec3::new(0.52, 0.44, 0.34)),
                    (0.62, Vec3::new(0.62, 0.58, 0.54)),
                    (0.70, Vec3::new(0.97, 0.97, 1.0)),
                    (1.00, Vec3::new(1.0, 1.0, 1.0)),
                ],
                min_y,
                max_y,
                jitter: 0.08,
                slope_rock: Some(Vec3::new(0.40, 0.36, 0.32)),
            })
        }
    }

    pub fn color_at(&self, p: Vec3, n: Vec3) -> Vec3 {
        match &self.texture {
            Texture::Solid(c) => *c,
            Texture::Bryce { tex, perm, fallback } => {
                let g = crate::btexture::Globals { g358: (1.0 - n.y.abs() as f64).clamp(0.0, 1.0), g500: 0.0, g388: n.y.abs() as f64 };
                let (_, col) = tex.eval(perm, [p.x as f64, p.y as f64, p.z as f64], &g);
                if tex.colour_known() {
                    Vec3::new(col[2] as f32, col[1] as f32, col[0] as f32) / 255.0
                } else {
                    *fallback
                }
            }
            Texture::Checker { a, b, scale } => {
                let q = (p / *scale).floor();
                if ((q.x as i64 + q.z as i64) & 1) == 0 { *a } else { *b }
            }
            Texture::Mottle { a, b, scale } => {
                let t = self.noise.fbm(p / *scale, 5, 2.0, 0.5) * 0.5 + 0.5;
                a.lerp(*b, t.clamp(0.0, 1.0))
            }
            Texture::Altitude { stops, min_y, max_y, jitter, slope_rock } => {
                let j = self.noise.fbm(p * 0.35, 4, 2.0, 0.5) * jitter;
                let t = ((p.y - min_y) / (max_y - min_y) + j).clamp(0.0, 1.0);
                let mut c = stops[0].1;
                for w in stops.windows(2) {
                    let (t0, c0) = w[0];
                    let (t1, c1) = w[1];
                    if t >= t0 && t <= t1 {
                        c = c0.lerp(c1, (t - t0) / (t1 - t0).max(1e-6));
                        break;
                    }
                    if t > t1 {
                        c = c1;
                    }
                }
                // Steep faces shed snow and grass and show bare rock.
                if let Some(rock) = slope_rock {
                    let steep = ((0.75 - n.y) / 0.2).clamp(0.0, 1.0);
                    c = c.lerp(*rock, steep);
                }
                c
            }
        }
    }

    /// Perturb the shading normal with noise, like the Bump channel.
    pub fn bumped_normal(&self, p: Vec3, n: Vec3) -> Vec3 {
        let Some(b) = &self.bump else { return n };
        let e = 0.01 * b.scale;
        let q = p / b.scale;
        let f = |v: Vec3| self.noise.fbm(v, 4, 2.0, 0.5);
        let base = f(q);
        let g = Vec3::new(
            f(q + Vec3::X * e / b.scale) - base,
            f(q + Vec3::Y * e / b.scale) - base,
            f(q + Vec3::Z * e / b.scale) - base,
        ) / e;
        let g_t = g - n * g.dot(n);
        (n - g_t * b.amount).normalize()
    }
}
