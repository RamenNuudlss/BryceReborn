//! The raytracer: shading, shadows, reflection, refraction and antialiasing.

use crate::scene::{Ray, Scene};
use crate::material::Material;
use glam::Vec3;
use rayon::prelude::*;

pub struct RenderSettings {
    pub width: usize,
    pub height: usize,
    /// Antialiasing samples per side (n×n per pixel). 1 = Bryce's normal render, 3+ = "Fine Art".
    pub aa: usize,
    pub max_depth: u32,
}

fn reflect(d: Vec3, n: Vec3) -> Vec3 {
    d - n * 2.0 * d.dot(n)
}

fn refract(d: Vec3, n: Vec3, eta: f32) -> Option<Vec3> {
    let cos_i = -d.dot(n);
    let k = 1.0 - eta * eta * (1.0 - cos_i * cos_i);
    if k < 0.0 { None } else { Some(d * eta + n * (eta * cos_i - k.sqrt())) }
}

fn schlick(cos: f32, ior: f32) -> f32 {
    let r0 = ((1.0 - ior) / (1.0 + ior)).powi(2);
    r0 + (1.0 - r0) * (1.0 - cos).powi(5)
}

impl Scene {
    /// Fraction of sunlight reaching point `p` (transparent blockers let some through).
    fn sun_visibility(&self, p: Vec3, n: Vec3) -> f32 {
        let mut ray = Ray { o: p + n * 1e-3, d: self.sky.sun_dir };
        let mut vis = 1.0;
        for _ in 0..4 {
            match self.intersect(&ray) {
                None => return vis,
                Some(h) => {
                    let m = &self.objects[h.obj].material;
                    vis *= m.transparency;
                    if vis < 0.01 {
                        return 0.0;
                    }
                    ray.o = ray.o + ray.d * (h.t + 1e-3);
                }
            }
        }
        vis
    }

    pub fn trace(&self, ray: &Ray, depth: u32, max_depth: u32) -> Vec3 {
        let Some(hit) = self.intersect(ray) else {
            return self.sky.background(ray.o, ray.d);
        };
        let obj = &self.objects[hit.obj];
        let m = &obj.material;
        let p = ray.o + ray.d * hit.t;
        let mut n = hit.n;
        let inside = n.dot(ray.d) > 0.0;
        if inside {
            n = -n;
        }
        let ns = m.bumped_normal(p, n);
        let base = m.color_at(p, ns);

        // Local illumination.
        let l = self.sky.sun_dir;
        let ndotl = ns.dot(l).max(0.0);
        let vis = if ndotl > 0.0 { self.sun_visibility(p, n) } else { 0.0 };
        let shadow = 1.0 - self.sky.shadow_intensity * (1.0 - vis);
        let amb_k = Material::value_at(&m.amb_val, p, ns).unwrap_or(m.ambient);
        let diff_k = Material::value_at(&m.diff_val, p, ns).unwrap_or(m.diffuse);
        let spec_k = Material::value_at(&m.spec_val, p, ns).unwrap_or(m.specular);
        let ambient = self.sky.ambient * amb_k * m.ambient_at(p, ns).or(m.ambient_color).unwrap_or(base);
        let diffuse = base * diff_k * ndotl * self.sky.sun_color * shadow;
        let h = (l - ray.d).normalize();
        let spec = if spec_k > 0.0 && ndotl > 0.0 {
            m.specular_color * spec_k * ns.dot(h).max(0.0).powf(m.shininess) * vis * self.sky.sun_color
        } else {
            Vec3::ZERO
        };
        let envk = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        let local = ambient * envk("HOODOO_AMBK", 1.0) + diffuse * envk("HOODOO_DIFFK", 1.0);

        let mut kr = Material::value_at(&m.refl_val, p, ns).unwrap_or(m.reflection);
        let mut kt = m.trans_at(p, ns).unwrap_or(m.transparency);
        if m.fresnel {
            let f = schlick((-ray.d).dot(ns).clamp(0.0, 1.0), m.ior);
            let f = m.min_reflect + (1.0 - m.min_reflect) * f;
            kr *= f;
            kt *= 1.0 - f;
        }
        let kl = (1.0 - kr - kt).max(0.0);

        let mut color = local * kl + spec;
        if depth < max_depth {
            if kr > 0.005 {
                let rd = reflect(ray.d, ns).normalize();
                let r = self.trace(&Ray { o: p + n * 1e-3, d: rd }, depth + 1, max_depth);
                let tint = if m.fresnel { Vec3::ONE } else { Vec3::ONE.lerp(base, m.metallic) };
                color += r * kr * tint;
            }
            if kt > 0.005 {
                let eta = if inside { m.ior } else { 1.0 / m.ior };
                if let Some(td) = refract(ray.d, ns, eta) {
                    let t = self.trace(&Ray { o: p - n * 1e-3, d: td.normalize() }, depth + 1, max_depth);
                    color += t * kt * base;
                }
            }
        }
        self.sky.atmosphere(color, ray.o, p, hit.t)
    }

    /// Render to 8-bit RGB.
    pub fn render(&self, s: &RenderSettings) -> Vec<u8> {
        let aspect = s.width as f32 / s.height as f32;
        let aa = s.aa.max(1);
        let mut out = vec![0u8; s.width * s.height * 3];
        out.par_chunks_mut(s.width * 3).enumerate().for_each(|(y, row)| {
            for x in 0..s.width {
                let mut acc = Vec3::ZERO;
                for sy in 0..aa {
                    for sx in 0..aa {
                        let fx = x as f32 + (sx as f32 + 0.5) / aa as f32;
                        let fy = y as f32 + (sy as f32 + 0.5) / aa as f32;
                        let u = fx / s.width as f32 * 2.0 - 1.0;
                        let v = 1.0 - fy / s.height as f32 * 2.0;
                        let ray = self.camera.ray(u, v, aspect);
                        acc += self.trace(&ray, 0, s.max_depth);
                    }
                }
                let c = acc / (aa * aa) as f32;
                // Soft shoulder instead of a hard clip so the sun and highlights don't band.
                let c = Vec3::new(soft(c.x), soft(c.y), soft(c.z));
                row[x * 3] = (c.x * 255.0 + 0.5) as u8;
                row[x * 3 + 1] = (c.y * 255.0 + 0.5) as u8;
                row[x * 3 + 2] = (c.z * 255.0 + 0.5) as u8;
            }
        });
        out
    }
}

fn soft(v: f32) -> f32 {
    let v = v.max(0.0);
    if v < 0.8 { v } else { (0.8 + 0.2 * (1.0 - (-(v - 0.8) / 0.2).exp())).min(1.0) }
}
