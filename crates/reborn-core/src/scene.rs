//! Scene objects and ray intersection.

use crate::material::Material;
use crate::sky::Sky;
use crate::terrain::HeightField;
use glam::{Mat3, Vec3};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Ray {
    pub o: Vec3,
    pub d: Vec3,
}

#[derive(Clone, Copy)]
pub struct Hit {
    pub t: f32,
    pub n: Vec3,
    pub obj: usize,
    /// Terrains: whether the hit triangle's geometric normal faces the ray. Bryce decides front/back from
    /// the geometric normal (ctx+0x150) and keeps the smoothed one for shading, so a rim hit whose smoothed
    /// normal tilts away is still a front hit. None for other shapes (the returned normal decides).
    pub front: Option<bool>,
    /// Terrains: the hit triangle's geometric normal in world space (upper side). None for other shapes.
    pub geo: Option<Vec3>,
    /// Meshes: the hit triangle's flat normal as wound faces along the ray (the face is seen from behind).
    pub back: bool,
}

thread_local! {
    /// Set by TerrainShape::intersect for its returned hit: the triangle faces the ray.
    static TERRAIN_FRONT: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// The hit triangle's geometric normal in the terrain's local frame (upper side).
    static TERRAIN_GEO: std::cell::Cell<Option<Vec3>> = const { std::cell::Cell::new(None) };
    /// The nearest hit's triangle in the walk's lattice frame (not set for a mirrored hit).
    static TERRAIN_TRI: std::cell::Cell<Option<[Vec3; 3]>> = const { std::cell::Cell::new(None) };
    /// The triangles of `all_hits`' crossings, in order.
    static TERRAIN_TRIS: std::cell::RefCell<Vec<[Vec3; 3]>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Grid units per box width. Bryce's heightfield vertex i sits at local x = -128 + i of its
/// (-128..128) box, i.e. 1/N of the box per cell, and the last vertex is one cell short of the far
/// edge. Found by mapping Bryce's terrain hit points (gdb at the bump call 0x5617e2, hit+0 in
/// arrangingobjectscompleted) into the grid: they lie on the bilinear surface to 2e-4 of the box
/// height with spacing 1/N, against up to 1e-2 with 1/(N-1). REBORN_OLDGRID restores 1/(N-1).
fn grid_scale(n: usize) -> f32 {
    if old_grid() { (n - 1) as f32 } else { n as f32 }
}

/// Terrain zero-height clipping: 0 off, 1 triangles with all vertices at zero, 2 with any vertex at zero.
/// None: per terrain (TerrainShape::clip_zero).
fn holes_mode() -> Option<u8> {
    static V: std::sync::OnceLock<Option<u8>> = std::sync::OnceLock::new();
    *V.get_or_init(|| match std::env::var("REBORN_HOLES").as_deref() {
        Ok("off") => Some(0),
        Ok("all") => Some(1),
        Ok("any") => Some(2),
        _ => None,
    })
}

fn old_diag() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| crate::envflag::flag("REBORN_OLDDIAG"))
}

fn old_grid() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| crate::envflag::flag("REBORN_OLDGRID"))
}

#[derive(Clone)]
pub struct TerrainShape {
    pub field: Arc<HeightField>,
    /// Corner of the terrain's bounding box with the smallest coordinates.
    pub min: Vec3,
    /// Box extents; heights 0..1 map to min.y..min.y+size.y.
    pub size: Vec3,
    normals: Vec<Vec3>,
    /// Clip altitudes (0..1 of the box height): cells below the first or above the second are not rendered.
    /// Record doubles at 720 and 728 (the Terrain Editor's clipping bracket): -0.0001 / 1.0001 or -0.00001 /
    /// 1.00001 on ordinary terrains, 0.011673 on the "Blanket" terrains (whose zero cells Bryce's rays pass:
    /// gdb, camerascene), 0.027237 on the lighthouse base. gdb (workdata/chanprobe.sh with the material
    /// pointer) on animatecamera: Terrain 1 (-0.00001) is hit on its zero-height floor at y 0.00098 with its
    /// own sand material, the green plane at the same height only outside its footprint.
    pub clip: (f32, f32),
    /// A symmetrical lattice: the surface above the lower clip altitude and its mirror image
    /// below that altitude, heights h and 2 lo - h. The class is C3dHeightField with the word
    /// at record 0x2e4 (object +0xb38) set to 1 (Bryce 3D.exe 0x41a3dd, the Create palette's
    /// lattice icon); its wire routine 0x554970 draws each clipped line, then the same line
    /// with heights 2 lo 65535 - h (0x554d0e: lo x 131070 at [esp+0x50]).
    pub mirror: bool,
    /// The sides and lids that close it (record 0x304, object +0xb60, the Terrain Editor's "Solid" sets
    /// all six): 1 the bottom at the lower clip altitude, 2 the lid at the upper, 8 / 4 the walls at the
    /// low and high x, 0x10 / 0x20 at the low and high z (0x551960).
    pub faces: u8,
    /// Those a boolean makes for it, seen only where `faces` has them too (record 0x308, +0xb64,
    /// 0x5525e0; a new terrain has all six, 0x551790).
    pub made: u8,
    /// "Smooth" is off (record 0x30c not 0, +0xb68 0): each triangle keeps its own normal (0x553d9f).
    pub flat: bool,
    /// Its gradient kept by the Terrain Editor's "Keep Gradient" (HF_eGradient, memory 0xb48: 256
    /// colours from the lowest height up) and how far it is shifted (HF_eGradShift, 0xb3c).
    pub gradient: Option<Arc<([[u8; 3]; 256], i32)>>,
    /// The time it was made at in this document: the first key of its tracks (`terrsave`).
    pub born: Option<f64>,
}

impl TerrainShape {
    pub fn new(field: HeightField, min: Vec3, size: Vec3) -> Self {
        let n = field.res;
        let mut normals = Vec::with_capacity(n * n);
        // Bryce's grid spacing is 1/N of the box (vertex i at local -128 + i, see `grid_scale`), so
        // the slopes are N/(N-1) times local_normal's (which assumes 1/(N-1)).
        let k = if old_grid() { 1.0 } else { n as f32 / (n - 1) as f32 };
        // Bryce's vertex normals (0x5de8c0, docs/re-notes/terrain-normals.md): g = (-2 dHx, 4, -2 dHz) with H
        // the raw 16-bit heights and the neighbour indices clamped to the grid, made unit length in that raw
        // frame (x, z in cells, y in height units) before any blending. So a vertex on a cliff is an almost
        // horizontal unit vector that all but vanishes beside a flat one once the frame's y scale (65535 per
        // box height) is applied: the tilt of a cliff stays inside the cliff's own cell. REBORN_TERRNORMOLD
        // keeps the unnormalised gradients blended over the triangle.
        let raw = !crate::envflag::flag("REBORN_TERRNORMOLD");
        for z in 0..n {
            for x in 0..n {
                if raw {
                    let h = |x: usize, z: usize| field.get(x, z) as f64 * 65535.0;
                    let gx = -2.0 * (h((x + 1).min(n - 1), z) - h(x.saturating_sub(1), z));
                    let gz = -2.0 * (h(x, (z + 1).min(n - 1)) - h(x, z.saturating_sub(1)));
                    let inv = 1.0 / (gx * gx + 16.0 + gz * gz).sqrt();
                    normals.push(Vec3::new((gx * inv) as f32, (4.0 * inv) as f32, (gz * inv) as f32));
                } else {
                    let l = field.local_normal(x, z);
                    normals.push(Vec3::new(l.x * k, l.y, l.z * k));
                }
            }
        }
        TerrainShape { field: Arc::new(field), min, size, normals, clip: (-1.0, 2.0), mirror: false, faces: 0, made: 0, flat: false, gradient: None, born: None }
    }

    /// Its own gradient's colour at `y`, a height in its own frame (0x558600): with t the way up
    /// its box and i = 255 t cut off, colour i + shift (its low byte) towards the next one, 255ths
    /// of the way cut off and each byte's step >> 8.
    pub fn gradient_at(&self, y: f32) -> Option<Vec3> {
        let (g, shift) = &**self.gradient.as_ref()?;
        let (lo, tall) = if self.mirror { (self.min.y - self.size.y, 2.0 * self.size.y) } else { (self.min.y, self.size.y) };
        let t = ((y - lo) / tall) as f64 * 255.0;
        let i = t as i32;
        let k = (i.wrapping_add(*shift) & 0xff) as usize;
        let f = ((t - i as f64) * 255.0) as i32;
        let (a, b) = (g[k], g[(k + 1).min(255)]);
        let c = |j: usize| (a[j] as i32 + ((b[j] as i32 - a[j] as i32) * f >> 8)) as u8 as f32 / 255.0;
        Some(Vec3::new(c(0), c(1), c(2)))
    }

    /// Inside the terrain solid: within its footprint and below the (bilinear) surface.
    pub fn contains(&self, p: Vec3) -> bool {
        self.contains_dir(p, false)
    }

    /// `flipped`: the object's world up runs down its local y (a terrain with a negative y scale).
    /// Bryce's terrain solid lies below the surface in world terms, so a flipped terrain contains the
    /// points locally above its surface (eteggs' Terrain 2 carves its cracks into the ground that way:
    /// gdb shows Bryce's ray passing the ground into the crack where our local-below test said outside).
    pub fn contains_dir(&self, p: Vec3, flipped: bool) -> bool {
        let n = self.field.res;
        let s = (n - 1) as f32;
        let g = grid_scale(n);
        let q = (p - self.min) / self.size;
        let (fx, fz) = (q.x * g, q.z * g);
        if crate::envflag::flag("REBORN_TERRDEBUG") {
            eprintln!("terrain contains: q {q:.4} fx {fx:.2} fz {fz:.2} of {s} flipped {flipped} h {:?}", (0.0..=s).contains(&fx).then(|| self.field.get((fx as usize).min(n - 1), (fz.max(0.0) as usize).min(n - 1))));
        }
        if !(0.0..=s).contains(&fx) || !(0.0..=s).contains(&fz) || (q.y < 0.0 && !self.mirror) || (flipped && q.y > 1.0) {
            return false;
        }
        let (x0, z0) = ((fx as usize).min(n - 2), (fz as usize).min(n - 2));
        let (ax, az) = (fx - x0 as f32, fz - z0 as f32);
        let h = |x: usize, z: usize| self.field.get(x, z);
        let top = (h(x0, z0) * (1.0 - ax) + h(x0 + 1, z0) * ax) * (1.0 - az) + (h(x0, z0 + 1) * (1.0 - ax) + h(x0 + 1, z0 + 1) * ax) * az;
        if self.mirror {
            // Between the surface and its mirror image, where the surface is above the floor.
            return top >= self.clip.0 && q.y < top && q.y > 2.0 * self.clip.0 - top;
        }
        if flipped { q.y > top } else { q.y < top }
    }

    fn vnormal(&self, x: usize, z: usize) -> Vec3 {
        self.normals[z * self.field.res + x]
    }

    /// Intersect a world ray: walk the grid cells the ray crosses (2D DDA) and
    /// test the two triangles in each.
    fn intersect(&self, ray: &Ray, t_max: f32) -> Option<(f32, Vec3)> {
        let hit = self.intersect_surface(ray, t_max);
        let hit = match (hit, TERRAIN_GEO.with(|f| f.get())) {
            (Some((t, _)), Some(g)) if self.flat => Some((t, g)),
            (hit, _) => hit,
        };
        if self.faces & 0x3f == 0 {
            return hit;
        }
        // The sides and lids, the nearest of all (0x5539b0).
        let side = self.sides(ray.o.as_dvec3(), ray.d.as_dvec3(), self.faces).into_iter().filter(|s| s.0 > 1e-4 && (s.0 as f32) < hit.map_or(t_max, |h| h.0)).min_by(|a, b| a.0.total_cmp(&b.0));
        match side {
            Some((t, n, _)) => {
                TERRAIN_TRI.with(|c| c.set(None));
                TERRAIN_FRONT.with(|f| f.set(Some(n.dot(ray.d) < 0.0)));
                TERRAIN_GEO.with(|f| f.set(Some(n)));
                Some((t as f32, n))
            }
            None => hit,
        }
    }

    /// Where a local ray's line meets the sides and lids of `which` against which the terrain's body
    /// lies: distance, outward normal, the face's bit (0x551960, 0x5525e0).
    fn sides(&self, o: glam::DVec3, d: glam::DVec3, which: u8) -> Vec<(f64, Vec3, u8)> {
        let last = (self.field.res - 1) as f64;
        let g = grid_scale(self.field.res) as f64;
        let scale = glam::DVec3::new(g / self.size.x as f64, 1.0 / self.size.y as f64, g / self.size.z as f64);
        let (o, d) = ((o - self.min.as_dvec3()) * scale, d * scale);
        let (lo, hi) = ((self.clip.0 as f64).clamp(0.0, 1.0), (self.clip.1 as f64).clamp(0.0, 1.0));
        let e = 1e-7 / 65535.0;
        let low = if self.mirror { 2.0 * lo - hi } else { lo };
        [(2u8, 1usize, hi - e, 1.0f32), (1, 1, low + e, -1.0), (8, 0, 0.0, -1.0), (4, 0, last, 1.0), (0x10, 2, 0.0, -1.0), (0x20, 2, last, 1.0)]
            .into_iter()
            .filter(|&(bit, k, ..)| which & bit != 0 && d[k].abs() > 1e-12)
            .filter_map(|(bit, k, at, way)| {
                let t = (at - o[k]) / d[k];
                let mut p = o + d * t;
                p[k] = at;
                let mut n = Vec3::ZERO;
                n[k] = way;
                self.holds(p, lo, hi).then_some((t, n, bit))
            })
            .collect()
    }

    /// 0x5deed0: a point of the grid under the surface's triangle and between the clip altitudes.
    fn holds(&self, p: glam::DVec3, lo: f64, hi: f64) -> bool {
        let n = self.field.res;
        let last = (n - 1) as f64;
        let y = if self.mirror && p.y < lo { 2.0 * lo - p.y } else { p.y };
        if !(0.0..=last).contains(&p.x) || !(0.0..=last).contains(&p.z) || y - hi > 1e-10 || y - lo < -1e-10 {
            return false;
        }
        let (ix, iz) = ((p.x as usize).min(n - 2), (p.z as usize).min(n - 2));
        let (u, v) = (p.x - ix as f64, p.z - iz as f64);
        let h = |x: usize, z: usize| self.field.get(ix + x, iz + z) as f64;
        let top = if u + v <= 1.0 {
            h(0, 0) + (h(1, 0) - h(0, 0)) * u + (h(0, 1) - h(0, 0)) * v
        } else {
            h(1, 1) + (h(0, 1) - h(1, 1)) * (1.0 - u) + (h(1, 0) - h(1, 1)) * (1.0 - v)
        };
        y <= top
    }

    fn intersect_surface(&self, ray: &Ray, t_max: f32) -> Option<(f32, Vec3)> {
        TERRAIN_TRI.with(|c| c.set(None));
        TERRAIN_GEO.with(|f| f.set(None));
        let a = self.intersect_impl(ray, t_max, None);
        if !self.mirror {
            return a;
        }
        // The mirror image: the same surface met by the ray mirrored in the floor altitude.
        let kept = (TERRAIN_FRONT.with(|f| f.get()), TERRAIN_GEO.with(|f| f.get()));
        let b = self.intersect_impl(&self.mirrored(ray), a.map_or(t_max, |h| h.0.min(t_max)), None);
        match (a, b) {
            (Some(a), Some(b)) if a.0 <= b.0 => {
                TERRAIN_FRONT.with(|f| f.set(kept.0));
                TERRAIN_GEO.with(|f| f.set(kept.1));
                Some(a)
            }
            (_, Some(b)) => {
                TERRAIN_TRI.with(|c| c.set(None));
                TERRAIN_GEO.with(|f| f.set(f.get().map(|g| Vec3::new(g.x, -g.y, g.z))));
                Some((b.0, Vec3::new(b.1.x, -b.1.y, b.1.z)))
            }
            (a, None) => {
                if a.is_some() {
                    TERRAIN_FRONT.with(|f| f.set(kept.0));
                    TERRAIN_GEO.with(|f| f.set(kept.1));
                }
                a
            }
        }
    }

    /// The last hit's distance re-solved in doubles on the walk's triangle, for a local ray in doubles.
    /// Bryce walks the lattice in doubles: gdb ray tree, eteggs's Render to Disk pixel (232, 319)
    /// (real/dtree_any.sh): its camera ray meets Terrain 4 at (-1.3135155145, 0.3807976775, 7.5373180433);
    /// ours, solved in single precision on the same triangle (same normal), at z 7.537305, 1.3e-5 further,
    /// and its reflections and the antialiasing flag went another way. REBORN_TERRT32 keeps the f32 t.
    fn refine64(&self, o: glam::DVec3, d: glam::DVec3) -> Option<(f64, Vec3)> {
        self.refine64_on(TERRAIN_TRI.with(|f| f.get())?, o, d)
    }

    fn refine64_on(&self, tri: [Vec3; 3], o: glam::DVec3, d: glam::DVec3) -> Option<(f64, Vec3)> {
        if crate::envflag::flag("REBORN_TERRT32") {
            return None;
        }
        let [a, b, c] = tri;
        let g = grid_scale(self.field.res) as f64;
        let scale = glam::DVec3::new(g / self.size.x as f64, 1.0 / self.size.y as f64, g / self.size.z as f64);
        let (o, d) = ((o - self.min.as_dvec3()) * scale, d * scale);
        let (a, b, c) = (a.as_dvec3(), b.as_dvec3(), c.as_dvec3());
        let n = (b - a).cross(c - a);
        let dn = d.dot(n);
        if dn == 0.0 {
            return None;
        }
        let t = (a - o).dot(n) / dn;
        if !t.is_finite() {
            return None;
        }
        // The smoothed normal at the double hit point, as the walk blends it (0x5dec50..0x5ded46): near a
        // ridge single precision moves it by 3e-4 (eteggs (113, 319): Bryce's (-0.4445497, 0.8954250,
        // 0.0242809), ours from the f32 point (-0.4446134, 0.8954019, 0.0239695)).
        let q = o + d * t;
        let (ux, uz) = (a.x.min(b.x).min(c.x) as usize, a.z.min(b.z).min(c.z) as usize);
        let (fx, fz) = ((q.x - ux as f64).clamp(0.0, 1.0), (q.z - uz as f64).clamp(0.0, 1.0));
        let v = |x: usize, z: usize| self.vnormal(x, z).as_dvec3();
        let bl = ((v(ux, uz) * (1.0 - fx) + v(ux + 1, uz) * fx) * (1.0 - fz) + (v(ux, uz + 1) * (1.0 - fx) + v(ux + 1, uz + 1) * fx) * fz).normalize_or_zero();
        let nl = glam::DVec3::new(bl.x * g, bl.y * 65535.0, bl.z * g);
        let nw = glam::DVec3::new(nl.x / self.size.x as f64, nl.y / self.size.y as f64, nl.z / self.size.z as f64).normalize();
        let nw = if self.flat { (n * scale).normalize() * if n.y < 0.0 { -1.0 } else { 1.0 } } else { nw };
        Some((t, nw.as_vec3()))
    }

    /// The ray mirrored in the lattice's floor altitude (`mirror`).
    fn mirrored(&self, ray: &Ray) -> Ray {
        let ym = self.min.y + self.clip.0 * self.size.y;
        Ray { o: Vec3::new(ray.o.x, 2.0 * ym - ray.o.y, ray.o.z), d: Vec3::new(ray.d.x, -ray.d.y, ray.d.z) }
    }

    /// Every crossing of the ray's whole line with the surface, sorted by t (negative t included): Bryce's
    /// all-hits routine for a terrain as a boolean member (0x5543d0: the line clipped to the box, every
    /// triangle crossing collected, a hit whose t equals the previous one's skipped, sorted).
    pub fn all_hits(&self, ray: &Ray) -> Vec<(f32, Vec3, Vec3)> {
        self.all_hits64(ray, None)
    }

    /// `all_hits`, each crossing's distance re-solved in doubles on its triangle from the local ray in
    /// doubles `r64` (see `refine64`).
    pub fn all_hits64(&self, ray: &Ray, r64: Option<(glam::DVec3, glam::DVec3)>) -> Vec<(f32, Vec3, Vec3)> {
        let mut v = Vec::new();
        TERRAIN_TRIS.with(|f| f.borrow_mut().clear());
        self.intersect_impl(ray, f32::INFINITY, Some(&mut v));
        if let Some((o, d)) = r64 {
            let tris = TERRAIN_TRIS.with(|f| std::mem::take(&mut *f.borrow_mut()));
            if tris.len() == v.len() {
                for (h, tri) in v.iter_mut().zip(tris) {
                    if let Some((t, n)) = self.refine64_on(tri, o, d).filter(|r| (r.0 - h.0 as f64).abs() < 1e-3) {
                        h.0 = t as f32;
                        if !crate::envflag::flag("REBORN_TERRN32") && !crate::envflag::flag("REBORN_TERRNORMOLD") {
                            h.1 = n;
                        }
                    }
                }
            }
        }
        if self.mirror {
            let mut m = Vec::new();
            self.intersect_impl(&self.mirrored(ray), f32::INFINITY, Some(&mut m));
            v.extend(m.into_iter().map(|(t, n, g)| (t, Vec3::new(n.x, -n.y, n.z), Vec3::new(g.x, -g.y, g.z))));
        }
        if self.flat {
            v.iter_mut().for_each(|h| h.1 = h.2);
        }
        if self.made & 0x3f != 0 {
            let (o, d) = r64.unwrap_or((ray.o.as_dvec3(), ray.d.as_dvec3()));
            for (t, n, bit) in self.sides(o, d, self.made) {
                if self.faces & bit == 0 {
                    UNSEEN.with(|u| u.borrow_mut().push(t as f32));
                }
                v.push((t as f32, n, n));
            }
        }
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        // A crossing through an edge two triangles share is one crossing (equal t in Bryce's doubles); two
        // real crossings can lie 1.9e-5 apart (eteggs pixel (354, 279): 8.762957 and 8.762976, both listed).
        v.dedup_by(|b, a| (b.0 - a.0).abs() <= 5e-7 * (1.0 + a.0.abs()));
        v
    }

    fn intersect_impl(&self, ray: &Ray, t_max: f32, mut all: Option<&mut Vec<(f32, Vec3, Vec3)>>) -> Option<(f32, Vec3)> {
        let n = self.field.res;
        let s = (n - 1) as f32;
        let g = grid_scale(n);
        let scale = Vec3::new(g / self.size.x, 1.0 / self.size.y, g / self.size.z);
        let o = (ray.o - self.min) * scale;
        let d = ray.d * scale;

        // Clip to the box [0,s] x [0,1] x [0,s].
        let hi = Vec3::new(s, 1.0, s);
        let inv = d.recip();
        let t0 = (Vec3::ZERO - o) * inv;
        let t1 = (hi - o) * inv;
        let tmin = if all.is_some() { t0.min(t1).max_element() } else { t0.min(t1).max_element().max(1e-4) };
        let tmax = t0.max(t1).min_element().min(t_max);
        if tmin > tmax {
            return None;
        }

        let start = o + d * tmin;
        let mut cx = (start.x.floor() as i64).clamp(0, n as i64 - 2);
        let mut cz = (start.z.floor() as i64).clamp(0, n as i64 - 2);
        let step_x: i64 = if d.x >= 0.0 { 1 } else { -1 };
        let step_z: i64 = if d.z >= 0.0 { 1 } else { -1 };
        let dt_x = if d.x.abs() > 1e-12 { (1.0 / d.x).abs() } else { f32::INFINITY };
        let dt_z = if d.z.abs() > 1e-12 { (1.0 / d.z).abs() } else { f32::INFINITY };
        let next_bx = if step_x > 0 { cx as f32 + 1.0 } else { cx as f32 };
        let next_bz = if step_z > 0 { cz as f32 + 1.0 } else { cz as f32 };
        let mut tx = if d.x.abs() > 1e-12 { (next_bx - o.x) / d.x } else { f32::INFINITY };
        let mut tz = if d.z.abs() > 1e-12 { (next_bz - o.z) / d.z } else { f32::INFINITY };
        let mut t_enter = tmin;

        loop {
            let t_exit = tx.min(tz).min(tmax);
            let (ux, uz) = (cx as usize, cz as usize);
            let h00 = self.field.get(ux, uz);
            let h10 = self.field.get(ux + 1, uz);
            let h01 = self.field.get(ux, uz + 1);
            let h11 = self.field.get(ux + 1, uz + 1);
            let cell_max = h00.max(h10).max(h01).max(h11);
            let y_a = o.y + d.y * t_enter;
            let y_b = o.y + d.y * t_exit;
            if y_a.min(y_b) <= cell_max + 1e-4 {
                let (fx, fz) = (cx as f32, cz as f32);
                let p00 = Vec3::new(fx, h00, fz);
                let p10 = Vec3::new(fx + 1.0, h10, fz);
                let p01 = Vec3::new(fx, h01, fz + 1.0);
                let p11 = Vec3::new(fx + 1.0, h11, fz + 1.0);
                let mut best: Option<(f32, Vec3)> = None;
                // Bryce splits each cell along the (x+1, z)–(x, z+1) diagonal: its terrain hits in
                // arrangingobjectscompleted lie on that split exactly (examples/hfconv triB: 0.0000) and
                // up to 2e-4 off the other one. REBORN_OLDDIAG keeps the (x, z)–(x+1, z+1) split.
                let tris = if old_diag() {
                    [
                        (p00, p10, p11, (ux, uz), (ux + 1, uz), (ux + 1, uz + 1)),
                        (p00, p11, p01, (ux, uz), (ux + 1, uz + 1), (ux, uz + 1)),
                    ]
                } else {
                    [
                        (p00, p10, p01, (ux, uz), (ux + 1, uz), (ux, uz + 1)),
                        (p10, p11, p01, (ux + 1, uz), (ux + 1, uz + 1), (ux, uz + 1)),
                    ]
                };
                for (a, b, c, ia, ib, ic) in tris {
                    // Zero-height cells are clipped away (Bryce's terrain clipping at altitude 0):
                    // camerascene's "Blanket" terrain is 99.4% zero and Bryce's ray refracted through
                    // the water at pixel (40, 470) passes it and lands on the sand (gdb at 0x5e4bc0:
                    // p (3.261, 0.9258, −2.224), sand colour), where our blanket floor at y 0.93 was hit.
                    // Triangles with any zero vertex are dropped (the edge rule is chosen by the reference set, 7 scenes
                    // better than "all three zero", none worse; not yet read in the debugger).
                    // REBORN_HOLES=off keeps them; =all drops only triangles with all three at zero.
                    match holes_mode() {
                        Some(1) if a.y == 0.0 && b.y == 0.0 && c.y == 0.0 => continue,
                        Some(2) if a.y == 0.0 || b.y == 0.0 || c.y == 0.0 => continue,
                        _ => {}
                    }
                    if let Some((t, u, v)) = tri_hit(o, d, a, b, c) {
                        // The surface is cut at the clip altitudes (the hit's own height), so a rim triangle that
                        // runs down to a clipped vertex stays visible above the level: camerascenecompleted's
                        // blanket reaches about one cell further at its front edge in Bryce's render than with
                        // whole triangles dropped. REBORN_CLIPTRIS drops triangles with a vertex outside instead.
                        if holes_mode().is_none() {
                            let out = |h: f32| h < self.clip.0 || h > self.clip.1;
                            if crate::envflag::flag("REBORN_CLIPTRIS") {
                                if out(a.y) || out(b.y) || out(c.y) {
                                    continue;
                                }
                            } else if out(o.y + d.y * t) {
                                continue;
                            }
                        }
                        // The slack is for the box exit only: a hit beyond the caller's limit (a nearer
                        // surface already found) must not win. At animatecamera's shoreline the terrain,
                        // 0.0007 behind the water surface along the ray, replaced it (gdb ray tree,
                        // workdata/disktreep.sh animatecamera 373 208: Bryce meets the water at (-0.21952590,
                        // 0.08789062, -4.11266417) first and the terrain 0.0004 under it). REBORN_TERRSLACK
                        // keeps the old test.
                        let take = if all.is_some() { t >= tmin - 1e-3 && t <= tmax + 1e-3 } else { t > 1e-4 && t <= tmax + 1e-3 && (t <= t_max || crate::envflag::flag("REBORN_TERRSLACK")) && best.map_or(true, |(bt, _)| t < bt) };
                        if take {
                            let nl = if !crate::envflag::flag("REBORN_TERRNORMOLD") {
                                // The four corner normals of the cell, blended bilinearly at the hit's
                                // position in the cell and normalised (0x5dec50..0x5ded46), then from the raw
                                // frame to the local one: x, z cells -> box, y height units -> box.
                                let q = o + d * t;
                                let (fx, fz) = ((q.x - ux as f32).clamp(0.0, 1.0), (q.z - uz as f32).clamp(0.0, 1.0));
                                let b = (self.vnormal(ux, uz) * (1.0 - fx) + self.vnormal(ux + 1, uz) * fx) * (1.0 - fz)
                                    + (self.vnormal(ux, uz + 1) * (1.0 - fx) + self.vnormal(ux + 1, uz + 1) * fx) * fz;
                                let b = b.normalize_or_zero();
                                Vec3::new(b.x * g, b.y * 65535.0, b.z * g)
                            } else {
                                self.vnormal(ia.0, ia.1) * (1.0 - u - v) + self.vnormal(ib.0, ib.1) * u + self.vnormal(ic.0, ic.1) * v
                            };
                            // Local normal -> world (inverse-transpose of the box scale).
                            let nw = Vec3::new(nl.x / self.size.x, nl.y / self.size.y, nl.z / self.size.z)
                                .normalize();
                            let mut geo = (b - a).cross(c - a);
                            if geo.y < 0.0 {
                                geo = -geo;
                            }
                            if let Some(v) = all.as_deref_mut() {
                                TERRAIN_TRIS.with(|f| f.borrow_mut().push([a, b, c]));
                                v.push((t, nw, (geo * scale).normalize()));
                                continue;
                            }
                            best = Some((t, nw));
                            TERRAIN_TRI.with(|f| f.set(Some([a, b, c])));
                            TERRAIN_FRONT.with(|f| f.set(Some(geo.dot(d) < 0.0)));
                            TERRAIN_GEO.with(|f| f.set(Some((geo * scale).normalize())));
                        }
                    }
                }
                if best.is_some() {
                    return best;
                }
            }
            if t_exit >= tmax {
                return None;
            }
            if tx < tz {
                cx += step_x;
                t_enter = tx;
                tx += dt_x;
            } else {
                cz += step_z;
                t_enter = tz;
                tz += dt_z;
            }
            if cx < 0 || cz < 0 || cx > n as i64 - 2 || cz > n as i64 - 2 {
                return None;
            }
        }
    }
}

fn tri_hit(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<(f32, f32, f32)> {
    let e1 = b - a;
    let e2 = c - a;
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - a;
    let u = s.dot(p) * inv;
    if !(-1e-5..=1.0 + 1e-5).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < -1e-5 || u + v > 1.0 + 1e-5 {
        return None;
    }
    Some((e2.dot(q) * inv, u, v))
}

#[derive(Clone)]
pub enum Shape {
    Sphere { center: Vec3, radius: f32 },
    /// Infinite horizontal plane (water, ground, cloud planes).
    Plane { y: f32 },
    Cube { min: Vec3, max: Vec3 },
    /// Unit cylinder: radius 0.5 around Y, capped at y = ±0.5.
    Cylinder,
    /// Unit cone: base radius 0.5 at y = -0.5, apex at y = +0.5.
    Cone,
    /// Ring around Y in the XZ plane: ring radius `ring`, tube radius `tube` (local units).
    Torus { ring: f32, tube: f32 },
    Terrain(TerrainShape),
    Mesh(std::sync::Arc<crate::mesh::MeshShape>),
    /// Flat 2D disk: radius 0.5 in the local XZ plane (Bryce C3dDisk).
    Disk,
    /// Flat 2D square: ±0.5 in the local XZ plane (Bryce C3dSquare).
    Square,
}

/// Whether two placements are the same, doubles included.
pub fn xform_eq(a: &Option<Xform>, b: &Option<Xform>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.to_local == b.to_local && a.origin == b.origin && a.hi == b.hi,
        _ => false,
    }
}

/// Affine placement of a shape: local = to_local * (world - origin).
#[derive(Clone, Copy)]
pub struct Xform {
    pub to_local: Mat3,
    pub origin: Vec3,
    /// The same placement in doubles (to_local, origin), when the importer could keep the record's
    /// doubles: Bryce's tracer works in doubles and tells apart surfaces 1e-7 apart. gdb ray tree,
    /// lighttut's lantern, Render to Disk pixel (557, 129) (workdata/disknorm.sh): the ray inside the
    /// glass Cylinder 2 leaves through its top cap at y 3.40698230 and passes Cone 1's base, at
    /// y 3.40698241 in the shadow rays' hits, within the 1e-4 minimum; in single precision ours met the
    /// cone's base first and stopped there. REBORN_XFORM32 ignores it.
    pub hi: Option<(glam::DMat3, glam::DVec3)>,
}

/// The determinant under which a placement counts as squashed flat. A small object is not:
/// sulfurplanet's "Mesh 1" is 2048 units wide in its record and scaled by 0.00005, 1e-13 here, and
/// the original shows, counts and selects it (real/sg1 s0, s2: 13 objects where ours had 12).
/// REBORN_SMALL_GONE: 1e-12, as before.
pub fn tiny_det() -> f32 {
    if crate::envflag::flag("REBORN_SMALL_GONE") { 1e-12 } else { 1e-30 }
}

impl Xform {
    /// Build from Bryce's object-to-world form: world = m * local + t.
    pub fn from_world(m: Mat3, t: Vec3) -> Option<Self> {
        if m.determinant().abs() < crate::scene::tiny_det() {
            return None;
        }
        Some(Xform { to_local: m.inverse(), origin: t, hi: None })
    }
}

/// Bryce boolean role (object word 0x110: 0x08 positive, 0x10 negative, 0x20 intersect).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Positive,
    Negative,
    Intersect,
}

/// How far an infinite slab reaches in its own units. Bryce's has no end (vtable 0x62acd0): with 1e4 the sand
/// under lighttut's sea showed in the first rows under the horizon of the side views, 9500 units out
/// (real/op_lighttut s4). REBORN_SLABEND: 1e4, as before.
pub fn slab_extent() -> f32 {
    if crate::envflag::flag("REBORN_SLABEND") { 1.0e4 } else { 1.0e7 }
}

#[derive(Clone)]
pub struct Object {
    /// Boolean group (the enclosing group's id) and role; None for neutral objects.
    pub csg: Option<(u32, Role)>,
    pub name: String,
    pub shape: Shape,
    pub material: Material,
    pub xform: Option<Xform>,
    /// Wireframe colour: the object's family colour (record word 0x1e0, 0x00RRGGBB; family number at
    /// 0x1dc). None: the view's default colour.
    pub wire: Option<[u8; 3]>,
    /// A square light that the file makes a solid (see br3's `square_solids`): rendered as a box,
    /// drawn in the wireframe as the light it is.
    pub light_box: bool,
    /// Left out of renders by the file (br3's hidden rule), an object like any other elsewhere:
    /// calypso's Sphere 5 is drawn, selected by Select All and moved with the rest by the original
    /// (real/hg5). REBORN_HIDDEN_WIREONLY: kept apart, for the wireframe only (`wire_only`), as before.
    pub unrendered: bool,
}

impl Object {
    /// Place the material's textures for where the object is now, as the importer does.
    pub fn place_textures(&mut self) {
        use crate::material::ParamShape as P;
        let (m, t) = self.xform.map_or((Mat3::IDENTITY, Vec3::ZERO), |x| (x.to_local.inverse(), x.origin));
        // A cone light's lit volume is its cone continued `unit` times past the base from the apex
        // (br3); its textures lie on the light's own cone. REBORN_BEAMTEX_LONG: on the long one, as
        // before (calypso's dish lights moved: their beams 691 pixels off the same file opened).
        let unit = self.material.volume.as_ref().and_then(|v| v.exact.as_ref()).map_or(1.0, |v| v.unit);
        if unit != 1.0 && matches!(self.shape, Shape::Cone) && !crate::envflag::flag("REBORN_BEAMTEX_LONG") {
            let own = m * (1.0 / unit);
            let c = t + (m - own) * Vec3::new(0.0, 0.5, 0.0);
            self.material.place_textures(own, c, Vec3::splat(-0.5), Vec3::splat(0.5), P::Cone);
            return;
        }
        let (lo, hi) = crate::br3::texture_box(&self.shape);
        let ps = match self.shape {
            Shape::Sphere { .. } => P::Sphere,
            Shape::Cube { .. } => P::Cube,
            Shape::Cylinder => P::Cylinder,
            Shape::Cone => P::Cone,
            Shape::Plane { .. } => P::Plane,
            _ => P::Other,
        };
        crate::material::PLACE64.with(|c| c.set(self.xform.and_then(|x| x.hi)));
        self.material.place_textures(m, t, lo, hi, ps);
        crate::material::PLACE64.with(|c| c.set(None));
    }
}

impl Object {
    /// The world box Bryce's k-d tree keeps for the object: its own box placed, made axis-aligned
    /// and padded by 1% of its size on each side (real/kd_sph). None for planes, which have no
    /// bounds and are tested by every ray.
    pub fn world_box_padded(&self) -> Option<(Vec3, Vec3)> {
        let (wl, wh) = self.world_box()?;
        let pad = (wh - wl) * 0.01;
        Some((wl - pad, wh + pad))
    }

    /// The box round the object's own box in the world. None for a plane.
    pub fn world_box(&self) -> Option<(Vec3, Vec3)> {
        let (lo, hi) = match &self.shape {
            Shape::Plane { .. } => return None,
            Shape::Sphere { center, radius } => (*center - Vec3::splat(*radius), *center + Vec3::splat(*radius)),
            s => crate::br3::texture_box(s),
        };
        let (mut wl, mut wh) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        let from = self.xform.map(|x| (x.to_local.inverse(), x.origin));
        for c in 0..8 {
            let q = Vec3::new(if c & 1 != 0 { hi.x } else { lo.x }, if c & 2 != 0 { hi.y } else { lo.y }, if c & 4 != 0 { hi.z } else { lo.z });
            let w = from.map_or(q, |(m, o)| m * q + o);
            wl = wl.min(w);
            wh = wh.max(w);
        }
        Some((wl, wh))
    }

    /// Is the world point inside this object's solid? (Planes: below; terrains and meshes: never.)
    pub fn contains(&self, p: Vec3) -> bool {
        let l = match &self.xform {
            Some(x) => x.to_local * (p - x.origin),
            None => p,
        };
        match &self.shape {
            Shape::Sphere { center, radius } => (l - *center).length_squared() < radius * radius,
            Shape::Plane { y } => l.y < *y,
            Shape::Cube { min, max } => l.cmpgt(*min).all() && l.cmplt(*max).all(),
            Shape::Cylinder => l.y.abs() < 0.5 && l.x * l.x + l.z * l.z < 0.25,
            Shape::Cone => l.y.abs() < 0.5 && (l.x * l.x + l.z * l.z).sqrt() < 0.5 * (0.5 - l.y),
            Shape::Torus { ring, tube } => {
                let q = (l.x * l.x + l.z * l.z).sqrt() - ring;
                q * q + l.y * l.y < tube * tube
            }
            Shape::Terrain(t) => {
                let flipped = !crate::envflag::flag("REBORN_TERRLOCALIN") && self.xform.as_ref().is_some_and(|x| (x.to_local * Vec3::Y).y < 0.0);
                t.contains_dir(l, flipped)
            }
            Shape::Mesh(_) | Shape::Disk | Shape::Square => false,
        }
    }

    /// The ray's hit distance worked from the double-precision placement (Xform::hi), where there is one
    /// and the shape has a double solver: used to order two hits that single precision cannot tell apart.
    pub fn t64(&self, ray: &Ray) -> Option<f64> {
        let (tl, org) = self.xform.as_ref()?.hi.filter(|_| !xform32())?;
        let (ro, rd) = ray64_of(ray).unwrap_or((ray.o.as_dvec3(), ray.d.as_dvec3()));
        let (o, d) = (tl * (ro - org), tl * rd);
        self.intersect_local64(o, d, f64::INFINITY)?.map(|(t, _)| t)
    }

    pub fn intersect(&self, ray: &Ray, t_max: f32) -> Option<(f32, Vec3)> {
        match &self.xform {
            None => self.intersect_local(ray, t_max),
            Some(x) => {
                let r64 = ray64_of(ray).or_else(|| matches!(self.shape, Shape::Mesh(_)).then(|| (ray.o.as_dvec3(), ray.d.as_dvec3())));
                if let (Some((tl, org)), Some((ro, rd))) = (x.hi.filter(|_| !xform32()), r64) {
                    if let Some(r) = self.intersect_local64(tl * (ro - org), tl * rd, t_max as f64) {
                        let (t, n) = r?;
                        let nw = (tl.transpose() * n).normalize();
                        LAST64.with(|l| l.set(Some((t, nw))));
                        return Some((t as f32, nw.as_vec3()));
                    }
                }
                // Ray parameter t is preserved because the direction is not renormalised.
                let local = Ray { o: x.to_local * (ray.o - x.origin), d: x.to_local * ray.d };
                let (t, n) = self.intersect_local(&local, t_max)?;
                let nw = (x.to_local.transpose() * n).normalize();
                if let (Shape::Terrain(ts), Some((ro, rd))) = (&self.shape, r64) {
                    let tl = x.to_local.as_dmat3();
                    if let Some((t64, n64)) = ts.refine64(tl * (ro - x.origin.as_dvec3()), tl * rd).filter(|r| (r.0 - t as f64).abs() < 1e-3) {
                        let nw = if crate::envflag::flag("REBORN_TERRN32") || crate::envflag::flag("REBORN_TERRNORMOLD") { nw } else { (x.to_local.transpose() * n64).normalize() };
                        LAST64.with(|l| l.set(Some((t64, nw.as_dvec3()))));
                        return Some((t64 as f32, nw));
                    }
                }
                Some((t, nw))
            }
        }
    }

    /// The primitives solved from a local ray in doubles (see Xform::hi); None for the shapes that have
    /// no such solver here (torus, terrain, mesh).
    #[allow(clippy::option_option)]
    fn intersect_local64(&self, o: glam::DVec3, d: glam::DVec3, t_max: f64) -> Option<Option<(f64, glam::DVec3)>> {
        use glam::DVec3;
        Some(match &self.shape {
            Shape::Sphere { center, radius } => (|| {
                let oc = o - center.as_dvec3();
                let r = *radius as f64;
                let a = d.length_squared();
                let b = oc.dot(d);
                let c = oc.length_squared() - r * r;
                let disc = b * b - a * c;
                if disc < 0.0 {
                    return None;
                }
                let sq = disc.sqrt();
                let tmin = if SHADOW_T0.with(|c| c.get()) { 0.0 } else { 1e-4 };
                let mut t = (-b - sq) / a;
                if t <= tmin {
                    t = (-b + sq) / a;
                }
                if t <= tmin || t > t_max {
                    return None;
                }
                Some((t, (oc + d * t) / r))
            })(),
            Shape::Plane { y } => {
                let t = (*y as f64 - o.y) / d.y;
                if d.y.abs() < 1e-8 || t < 1e-4 || t > t_max { None } else { Some((t, DVec3::Y)) }
            }
            Shape::Cube { min, max } => (|| {
                let inv = d.recip();
                let t0 = (min.as_dvec3() - o) * inv;
                let t1 = (max.as_dvec3() - o) * inv;
                let tn = t0.min(t1);
                let tf = t0.max(t1);
                let t_near = tn.max_element();
                let t_far = tf.min_element();
                if t_near > t_far || t_far < 1e-4 {
                    return None;
                }
                let (t, tv) = if t_near > 1e-4 { (t_near, tn) } else { (t_far, tf) };
                if t > t_max {
                    return None;
                }
                let n = if tv.x == t {
                    DVec3::new(-d.x.signum(), 0.0, 0.0)
                } else if tv.y == t {
                    DVec3::new(0.0, -d.y.signum(), 0.0)
                } else {
                    DVec3::new(0.0, 0.0, -d.z.signum())
                };
                Some((t, n))
            })(),
            Shape::Cylinder => cyl_cone64(o, d, t_max, false),
            Shape::Cone => cyl_cone64(o, d, t_max, true),
            Shape::Disk | Shape::Square => (|| {
                if d.y.abs() < 1e-9 {
                    return None;
                }
                let t = -o.y / d.y;
                if t <= 1e-4 || t > t_max {
                    return None;
                }
                let q = o + d * t;
                let inside = if matches!(self.shape, Shape::Disk) { q.x * q.x + q.z * q.z <= 0.25 } else { q.x.abs() <= 0.5 && q.z.abs() <= 0.5 };
                inside.then(|| (t, DVec3::new(0.0, -d.y.signum(), 0.0)))
            })(),
            Shape::Mesh(m) if !m.verts64.is_empty() => m.intersect64(o, d, t_max).map(|(t, n)| (t, n.as_dvec3())),
            _ => return None,
        })
    }

    fn intersect_local(&self, ray: &Ray, t_max: f32) -> Option<(f32, Vec3)> {
        match &self.shape {
            Shape::Sphere { center, radius } => {
                // Solved in doubles like Bryce's tracer (its ray context holds f64 origins and directions):
                // in f32 the quadratic of a ray that starts tens of units from a small object lands ~1e-3
                // off the surface (channelmarker's struts, radius 0.03 seen from 46 away: t 45.98634 where
                // the containment test puts the surface at 45.985). REBORN_F32SHAPES keeps single precision.
                if f32_shapes() {
                    let oc = ray.o - *center;
                    let a = ray.d.length_squared();
                    let b = oc.dot(ray.d);
                    let c = oc.length_squared() - radius * radius;
                    let disc = b * b - a * c;
                    if disc < 0.0 {
                        return None;
                    }
                    let sq = disc.sqrt();
                    let mut t = (-b - sq) / a;
                    if t < 1e-4 {
                        t = (-b + sq) / a;
                    }
                    if t < 1e-4 || t > t_max {
                        return None;
                    }
                    return Some((t, (ray.o + ray.d * t - *center) / *radius));
                }
                let (o, d) = (ray.o.as_dvec3(), ray.d.as_dvec3());
                let oc = o - center.as_dvec3();
                let r = *radius as f64;
                let a = d.length_squared();
                let b = oc.dot(d);
                let c = oc.length_squared() - r * r;
                let disc = b * b - a * c;
                if disc < 0.0 {
                    return None;
                }
                let sq = disc.sqrt();
                let tmin = if SHADOW_T0.with(|c| c.get()) { 0.0 } else { 1e-4 };
                let mut t = (-b - sq) / a;
                if t <= tmin {
                    t = (-b + sq) / a;
                }
                if t <= tmin || t > t_max as f64 {
                    return None;
                }
                Some((t as f32, ((oc + d * t) / r).as_vec3()))
            }
            Shape::Plane { y } => {
                if ray.d.y.abs() < 1e-8 {
                    return None;
                }
                let t = (y - ray.o.y) / ray.d.y;
                if t < 1e-4 || t > t_max {
                    return None;
                }
                Some((t, Vec3::Y))
            }
            Shape::Cube { min, max } => {
                let inv = ray.d.recip();
                let t0 = (*min - ray.o) * inv;
                let t1 = (*max - ray.o) * inv;
                let tn = t0.min(t1);
                let tf = t0.max(t1);
                let t_near = tn.max_element();
                let t_far = tf.min_element();
                if t_near > t_far || t_far < 1e-4 {
                    return None;
                }
                let (t, tv) = if t_near > 1e-4 { (t_near, tn) } else { (t_far, tf) };
                if t > t_max {
                    return None;
                }
                // A ray through an edge meets two faces at the same distance. Real's Materials Lab cube
                // preview (real/labcube2) looks straight down a vertical edge from the cube's diagonal,
                // so x and z tie exactly, and the centre column shows the -z face (antialiased toward
                // the +x face: 125 between 50 and 151). The later axis wins.
                // REBORN_CUBETIE_X: x first, as before.
                let x_first = crate::envflag::flag("REBORN_CUBETIE_X");
                let n = if x_first && tv.x == t {
                    Vec3::new(-ray.d.x.signum(), 0.0, 0.0)
                } else if tv.z == t {
                    Vec3::new(0.0, 0.0, -ray.d.z.signum())
                } else if tv.y == t {
                    Vec3::new(0.0, -ray.d.y.signum(), 0.0)
                } else {
                    Vec3::new(-ray.d.x.signum(), 0.0, 0.0)
                };
                Some((t, n))
            }
            Shape::Cylinder => cyl_cone(ray, t_max, false),
            Shape::Cone => cyl_cone(ray, t_max, true),
            Shape::Torus { ring, tube } => torus(ray, t_max, *ring as f64, *tube as f64),
            Shape::Terrain(ts) => ts.intersect(ray, t_max),
            Shape::Mesh(m) => m.intersect(ray, t_max),
            Shape::Disk | Shape::Square => {
                // Two-sided face in the local y = 0 plane.
                if ray.d.y.abs() < 1e-9 {
                    return None;
                }
                let t = -ray.o.y / ray.d.y;
                if t <= 1e-4 || t > t_max {
                    return None;
                }
                let q = ray.o + ray.d * t;
                let inside = if matches!(self.shape, Shape::Disk) { q.x * q.x + q.z * q.z <= 0.25 } else { q.x.abs() <= 0.5 && q.z.abs() <= 0.5 };
                inside.then(|| (t, Vec3::new(0.0, -ray.d.y.signum(), 0.0)))
            }
        }
    }
}

/// Ray/torus by bracketing sign changes of the implicit function inside the bounding box,
/// refined by bisection (robust where the quartic's closed form loses precision).
fn torus(ray: &Ray, t_max: f32, rr: f64, r: f64) -> Option<(f32, Vec3)> {
    use glam::DVec3;
    let (o, d) = (ray.o.as_dvec3(), ray.d.as_dvec3());
    let ext = DVec3::new(rr + r, r, rr + r) * (1.0 + 1e-6);
    // Clip the ray to the bounding box.
    let inv = d.recip();
    let t0 = (-ext - o) * inv;
    let t1 = (ext - o) * inv;
    let (mut a, b) = (t0.min(t1).max_element().max(1e-4), t0.max(t1).min_element().min(t_max as f64));
    if a >= b {
        return None;
    }
    let f = |t: f64| {
        let p = o + d * t;
        let q = p.length_squared() + rr * rr - r * r;
        q * q - 4.0 * rr * rr * (p.x * p.x + p.z * p.z)
    };
    // f's slope along the ray.
    let slope = |t: f64| {
        let p = o + d * t;
        let q = p.length_squared() + rr * rr - r * r;
        2.0 * q * 2.0 * p.dot(d) - 8.0 * rr * rr * (p.x * d.x + p.z * d.z)
    };
    // Step no larger than a fraction of the tube so thin rings are not skipped.
    let len = d.length();
    let step = (r * 0.25 / len).max((b - a) / 4096.0);
    let mut fa = f(a);
    while a < b {
        let nb = (a + step).min(b);
        let fb = f(nb);
        if fa.signum() != fb.signum() {
            let (mut lo, mut hi) = (a, nb);
            for _ in 0..60 {
                let m = 0.5 * (lo + hi);
                if f(m).signum() == fa.signum() { lo = m } else { hi = m }
            }
            let t = 0.5 * (lo + hi);
            let p = o + d * t;
            let k = p.length_squared() - rr * rr - r * r;
            let n = DVec3::new(4.0 * p.x * k, 4.0 * p.y * (k + 2.0 * rr * rr), 4.0 * p.z * k).normalize();
            return Some((t as f32, n.as_vec3()));
        }
        // A chord shorter than the step (a ray grazing the tube) has the same sign at both ends: look for a
        // dip between them and, when it goes below zero, for the crossing before it. gdb, torusballet pixel
        // (399, 477) (workdata/disklight.sh, ALL=1): the lamp's shadow ray from the floor at (4.292304,
        // 0.001077, -2.872598) crosses Torus 1's rim at (2.318907, 4.134351, -1.481227) and (2.257467,
        // 4.263037, -1.437908), 0.149 apart, and comes back with T 0.009835; ours stepped over the chord and
        // lit the floor. REBORN_TORUSNOGRAZE keeps the plain walk.
        if fa > 0.0 && fb > 0.0 && !crate::envflag::flag("REBORN_TORUSNOGRAZE") {
            let fm = f(0.5 * (a + nb));
            // The dip can sit near either end of the step, its middle then above that end: real
            // eteggs' pixel (486, 252) (gdb ray tree, real/dtree_eg9.sh) meets Torus 41 at
            // (5.750467543488692, 1.558523066324664, 3.066866797748143), on its surface (f 0) with the
            // ray inside the tube by 2.5e-5 there; ours stepped past to the terrain. A falling slope at
            // the step's start and a rising one at its end bracket a minimum too.
            // REBORN_TORUSMIDDIP: the middle test alone, as before.
            let turns = !crate::envflag::flag("REBORN_TORUSMIDDIP") && slope(a) < 0.0 && slope(nb) > 0.0;
            if fm < fa.min(fb) || turns {
                // Ternary search for the minimum of f on [a, nb].
                let (mut lo, mut hi) = (a, nb);
                for _ in 0..48 {
                    let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                    if f(m1) < f(m2) { hi = m2 } else { lo = m1 }
                }
                let tm = 0.5 * (lo + hi);
                if f(tm) < 0.0 {
                    let (mut lo, mut hi) = (a, tm);
                    for _ in 0..60 {
                        let m = 0.5 * (lo + hi);
                        if f(m) > 0.0 { lo = m } else { hi = m }
                    }
                    let t = 0.5 * (lo + hi);
                    let p = o + d * t;
                    let k = p.length_squared() - rr * rr - r * r;
                    let n = DVec3::new(4.0 * p.x * k, 4.0 * p.y * (k + 2.0 * rr * rr), 4.0 * p.z * k).normalize();
                    return Some((t as f32, n.as_vec3()));
                }
            }
        }
        a = nb;
        fa = fb;
    }
    None
}

/// REBORN_F32SHAPES: solve spheres, cylinders and cones in single precision as before.
fn f32_shapes() -> bool {
    static F: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *F.get_or_init(|| crate::envflag::flag("REBORN_F32SHAPES"))
}

/// Capped cylinder or cone in the unit cube, solved in doubles (see the sphere).
fn cyl_cone(ray: &Ray, t_max: f32, cone: bool) -> Option<(f32, Vec3)> {
    if f32_shapes() {
        return cyl_cone_f32(ray, t_max, cone);
    }
    cyl_cone64(ray.o.as_dvec3(), ray.d.as_dvec3(), t_max as f64, cone).map(|(t, n)| (t as f32, n.as_vec3()))
}

/// REBORN_XFORM32: ignore the double-precision placements.
/// A mesh member of a boolean group takes part in the group's evaluation along the ray like any member, by
/// its face crossings of the whole line (Mesh::all_hits64; a member with fewer than two is left out, Bryce's
/// 0x54ed66). gdb, thelight's lightning group (real/glist.sh): at pixel (387, 189) the ray refracted into the
/// glass ball at (-31.738143, 40.298287, 58.169793) crosses the mesh once (0.66267318), the group lists
/// nothing and the ray goes on to the ball's far side; at pixel (247, 100) the ray lists 0.27727766 and
/// 0.27737558 and the group's hit is the first. REBORN_MESHCSGWALK keeps the surface rule (a mesh hit counts
/// inside the intersect members and outside the negative ones).
/// One crossing in a boolean group's evaluation (Scene::csg_eval).
#[derive(Clone, Copy)]
struct CsgE {
    t: f32,
    k: u32,
    removed: bool,
    n: Vec3,
    owner: usize,
    pos: usize,
    flag80: bool,
    role: u8,
    // The member whose crossing this is (pos is renamed to the positive member around it).
    src: usize,
}

/// REBORN_CSGNESTCONTAIN: groups holding a group with a role keep the point-containment routine.
fn nest_contain() -> bool {
    crate::envflag::flag("REBORN_CSGNESTCONTAIN")
}

fn mesh_walk() -> bool {
    crate::envflag::flag("REBORN_MESHCSGWALK")
}

fn xform32() -> bool {
    static F: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *F.get_or_init(|| crate::envflag::flag("REBORN_XFORM32"))
}

/// Every crossing of the line o + t d with the unit-cube cylinder or cone (side within -0.5..0.5, caps
/// within the radius), sorted along the line, with outward normals.
fn cyl_cone_all64(o: glam::DVec3, d: glam::DVec3, cone: bool) -> Vec<(f64, glam::DVec3)> {
    use glam::DVec3;
    let mut v: Vec<(f64, DVec3)> = Vec::new();
    let (a, b, c) = if cone {
        let k = 0.25f64;
        let oy = 0.5 - o.y;
        (d.x * d.x + d.z * d.z - k * d.y * d.y, o.x * d.x + o.z * d.z + k * oy * d.y, o.x * o.x + o.z * o.z - k * oy * oy)
    } else {
        (d.x * d.x + d.z * d.z, o.x * d.x + o.z * d.z, o.x * o.x + o.z * o.z - 0.25)
    };
    if a.abs() > 1e-12 {
        let disc = b * b - a * c;
        if disc >= 0.0 {
            let sq = disc.sqrt();
            for t in [(-b - sq) / a, (-b + sq) / a] {
                let p = o + d * t;
                if p.y >= -0.5 && p.y <= 0.5 {
                    let n = if cone {
                        let r = (p.x * p.x + p.z * p.z).sqrt().max(1e-6);
                        DVec3::new(p.x / r, 0.5, p.z / r)
                    } else {
                        DVec3::new(p.x, 0.0, p.z)
                    };
                    v.push((t, n.normalize()));
                }
            }
        }
    }
    if d.y.abs() > 1e-12 {
        let t = (-0.5 - o.y) / d.y;
        let p = o + d * t;
        if p.x * p.x + p.z * p.z <= 0.25 {
            v.push((t, -DVec3::Y));
        }
        if !cone {
            let t = (0.5 - o.y) / d.y;
            let p = o + d * t;
            if p.x * p.x + p.z * p.z <= 0.25 {
                v.push((t, DVec3::Y));
            }
        }
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

fn cyl_cone64(o: glam::DVec3, d: glam::DVec3, t_max: f64, cone: bool) -> Option<(f64, glam::DVec3)> {
    use glam::DVec3;
    let mut best: Option<(f64, DVec3)> = None;
    let mut consider = |t: f64, n: DVec3| {
        if t > 1e-4 && t < t_max && best.map_or(true, |(b, _)| t < b) {
            best = Some((t, n));
        }
    };
    // Side: x^2 + z^2 = r(y)^2, with r = 0.5 (cylinder) or r = 0.5 * (0.5 - y) (cone).
    let (a, b, c) = if cone {
        let k = 0.25f64;
        let oy = 0.5 - o.y;
        (d.x * d.x + d.z * d.z - k * d.y * d.y, o.x * d.x + o.z * d.z + k * oy * d.y, o.x * o.x + o.z * o.z - k * oy * oy)
    } else {
        (d.x * d.x + d.z * d.z, o.x * d.x + o.z * d.z, o.x * o.x + o.z * o.z - 0.25)
    };
    if a.abs() > 1e-12 {
        let disc = b * b - a * c;
        if disc >= 0.0 {
            let sq = disc.sqrt();
            for t in [(-b - sq) / a, (-b + sq) / a] {
                let p = o + d * t;
                if p.y >= -0.5 && p.y <= 0.5 {
                    let n = if cone {
                        let r = (p.x * p.x + p.z * p.z).sqrt().max(1e-6);
                        DVec3::new(p.x / r, 0.5, p.z / r)
                    } else {
                        DVec3::new(p.x, 0.0, p.z)
                    };
                    consider(t, n.normalize());
                }
            }
        }
    }
    // Caps.
    if d.y.abs() > 1e-12 {
        let t = (-0.5 - o.y) / d.y;
        let p = o + d * t;
        if p.x * p.x + p.z * p.z <= 0.25 {
            consider(t, -DVec3::Y);
        }
        if !cone {
            let t = (0.5 - o.y) / d.y;
            let p = o + d * t;
            if p.x * p.x + p.z * p.z <= 0.25 {
                consider(t, DVec3::Y);
            }
        }
    }
    best
}

/// Single-precision version of `cyl_cone` (REBORN_F32SHAPES).
fn cyl_cone_f32(ray: &Ray, t_max: f32, cone: bool) -> Option<(f32, Vec3)> {
    let (o, d) = (ray.o, ray.d);
    let mut best: Option<(f32, Vec3)> = None;
    let mut consider = |t: f32, n: Vec3| {
        if t > 1e-4 && t < t_max && best.map_or(true, |(b, _)| t < b) {
            best = Some((t, n));
        }
    };
    // Side: x^2 + z^2 = r(y)^2, with r = 0.5 (cylinder) or r = 0.5 * (0.5 - y) (cone).
    let (a, b, c) = if cone {
        let k = 0.25f32; // (0.5)^2 slope factor: r = 0.5*(0.5-y)
        let oy = 0.5 - o.y;
        (
            d.x * d.x + d.z * d.z - k * d.y * d.y,
            o.x * d.x + o.z * d.z + k * oy * d.y,
            o.x * o.x + o.z * o.z - k * oy * oy,
        )
    } else {
        (d.x * d.x + d.z * d.z, o.x * d.x + o.z * d.z, o.x * o.x + o.z * o.z - 0.25)
    };
    if a.abs() > 1e-12 {
        let disc = b * b - a * c;
        if disc >= 0.0 {
            let sq = disc.sqrt();
            for t in [(-b - sq) / a, (-b + sq) / a] {
                let p = o + d * t;
                if p.y >= -0.5 && p.y <= 0.5 {
                    let n = if cone {
                        let r = (p.x * p.x + p.z * p.z).sqrt().max(1e-6);
                        Vec3::new(p.x / r, 0.5, p.z / r)
                    } else {
                        Vec3::new(p.x, 0.0, p.z)
                    };
                    consider(t, n.normalize());
                }
            }
        }
    }
    // Caps.
    if d.y.abs() > 1e-12 {
        let t = (-0.5 - o.y) / d.y;
        let p = o + d * t;
        if p.x * p.x + p.z * p.z <= 0.25 {
            consider(t, -Vec3::Y);
        }
        if !cone {
            let t = (0.5 - o.y) / d.y;
            let p = o + d * t;
            if p.x * p.x + p.z * p.z <= 0.25 {
                consider(t, Vec3::Y);
            }
        }
    }
    best
}

pub fn pan_k() -> (f32, f32) {
    std::env::var("REBORN_PANK")
        .ok()
        .and_then(|v| {
            let mut it = v.split(',').map(|x| x.parse::<f32>().ok());
            Some((it.next()??, it.next()??))
        })
        .unwrap_or((-2.0, 2.0))
}

#[derive(Clone)]
pub struct Camera {
    /// The render menu's 360° Panoramic (the camera's flag 0x10000): see `ray64`.
    pub panorama: bool,
    pub position: Vec3,
    pub target: Vec3,
    pub fov_deg: f32,
    /// true: `fov_deg` spans the image width (Bryce); false: the image height.
    /// True: `fov_deg` spans the image diagonal (Bryce). False: it spans the image height.
    pub fov_horizontal: bool,
    /// Explicit up vector (camera bank); None = world up.
    pub up: Option<Vec3>,
    /// Bryce 2D zoom (x, y) and pan (x, y) applied on the image plane.
    pub zoom: (f32, f32),
    pub pan: (f32, f32),
    /// Orthographic view (Bryce's top/front/side views): half the image height in world units.
    pub ortho: Option<f32>,
    /// The camera in the record's doubles (position, forward, up, field of view in radians, zoom, pan),
    /// when the importer could keep them: see `ray64`.
    pub hi: Option<CameraHi>,
    /// The point the trackball turns the camera about (the record's second translation when the
    /// first is not zero); None: the camera's own place.
    pub pivot: Option<Vec3>,
}

/// The render menu's Perspective or 360° (`Lit`), Mask, Distance and Altitude renders.
#[derive(Clone, Debug, Default)]
pub enum RenderKind {
    #[default]
    Lit,
    /// White where one of these objects is met first.
    Mask(Vec<bool>),
    /// Black to white from the scene's nearest depth to its farthest along the camera's axis.
    Distance(f64, f64),
    /// Black to white from the scene's lowest height to its highest.
    Altitude(f64, f64),
}

impl Scene {
    /// Leaves only the objects `keep` says, for a render; the lights' bodies keep their mark.
    pub fn keep_objects(&mut self, keep: impl Fn(usize) -> bool) {
        let kept: Vec<usize> = (0..self.objects.len()).filter(|&i| keep(i)).collect();
        self.light_volumes = self.light_volumes.iter().filter_map(|v| kept.iter().position(|k| k == v)).collect();
        let mut i = 0;
        self.objects.retain(|_| {
            i += 1;
            keep(i - 1)
        });
    }

    /// Ask for the render menu's kind `k` (0 Perspective, 1 360°, 2 Mask, 3 Distance, 4 Altitude);
    /// `sel` the selected objects. The span is that of the objects' boxes and the origin, of the
    /// world for the altitude and of the camera for the distance, so the eye itself for it
    /// (0x5d9519..0x5d9886: both boxes start as zeros).
    pub fn set_kind(&mut self, k: usize, sel: &dyn Fn(usize) -> bool) {
        self.camera.panorama = k == 1;
        let boxes = || self.objects.iter().filter_map(|o| o.world_box());
        self.kind = match k {
            2 => RenderKind::Mask((0..self.objects.len()).map(sel).collect()),
            3 => {
                let (o, f) = self.camera.axis();
                let (lo, hi) = boxes().fold((0.0f64, 0.0f64), |s, (a, b)| {
                    (0..8).fold(s, |(l, h), c| {
                        let p = glam::DVec3::new(if c & 1 != 0 { b.x } else { a.x } as f64, if c & 2 != 0 { b.y } else { a.y } as f64, if c & 4 != 0 { b.z } else { a.z } as f64);
                        let z = (p - o).dot(f);
                        (l.min(z), h.max(z))
                    })
                });
                RenderKind::Distance(lo, hi)
            }
            4 => {
                let (lo, hi) = boxes().fold((0.0f64, 0.0f64), |(l, h), (a, b)| (l.min(a.y as f64), h.max(b.y as f64)));
                RenderKind::Altitude(lo, hi)
            }
            _ => RenderKind::Lit,
        };
    }

    /// The colour of a camera ray in a Mask, Distance or Altitude render (0x5e3f87..0x5e40db,
    /// before any shading). None: the ordinary render.
    pub fn plain_kind(&self, ray: &Ray) -> Option<Vec3> {
        if matches!(self.kind, RenderKind::Lit) {
            return None;
        }
        let hit = self.intersect(ray);
        let p = hit.as_ref().map(|h| ray.o + ray.d * h.t);
        let part = |v: f64, a: f64, b: f64| if b > a { ((v - a) / (b - a)) as f32 } else { 0.0 };
        Some(Vec3::splat(match (&self.kind, p) {
            (RenderKind::Mask(m), _) => hit.is_some_and(|h| m.get(h.obj) == Some(&true)) as u8 as f32,
            (RenderKind::Distance(a, b), Some(p)) => {
                let (o, f) = self.camera.axis();
                part((p.as_dvec3() - o).dot(f), *a, *b)
            }
            (RenderKind::Distance(..), None) => 1.0,
            (RenderKind::Altitude(a, b), Some(p)) => part(p.y as f64, *a, *b),
            _ => 0.0,
        }))
    }
}

/// A camera's pose in doubles.
#[derive(Clone, Copy, Debug)]
pub struct CameraHi {
    pub pos: glam::DVec3,
    pub fwd: glam::DVec3,
    pub up: glam::DVec3,
    pub fov: f64,
    pub zoom: (f64, f64),
    pub pan: (f64, f64),
    /// The size of its film (record 0x2dc): 1, and 5 for the view from above (all 88 scenes). It cancels out of the
    /// picture and only decides where the view's numbers are rounded (0x52e150).
    pub film: f64,
}

impl Camera {
    pub fn look(position: Vec3, target: Vec3, fov_deg: f32) -> Self {
        Camera { panorama: false, position, target, fov_deg, fov_horizontal: false, up: None, zoom: (1.0, 1.0), pan: (0.0, 0.0), ortho: None, hi: None, pivot: None }
    }

    /// The camera's place and the way it looks.
    pub fn axis(&self) -> (glam::DVec3, glam::DVec3) {
        self.hi.map_or_else(|| (self.position.as_dvec3(), (self.target - self.position).as_dvec3().normalize()), |h| (h.pos, h.fwd))
    }

    /// The origin of this camera's rays: the double-precision position rounded once, else `position`.
    pub fn eye(&self) -> Vec3 {
        LAST_EYE.with(|e| e.get()).unwrap_or(self.position)
    }

    /// Ray through normalised screen coords, worked in doubles and rounded once at the end. Bryce's rays
    /// are doubles; with single-precision arithmetic the small component of a near-level ray carries the
    /// rounding of the large ones (about 3e-8 absolute), which moves a hit 1400 units out by 0.005 - more
    /// than the grain of a fine noise texture. gdb ray tree, creatingobjectscompleted pixel (146, 241)
    /// (workdata/disktreep.sh): direction (-0.85328898, -0.00202873, 0.52143437) meets the water at
    /// (-1210.65081048, 0.09784955, 735.92466343); ours met it at (-1210.646, 0.098, 735.922).
    /// REBORN_RAYF32 keeps the single-precision ray.
    pub fn ray64(&self, sx: f64, sy: f64, aspect: f64) -> Ray {
        use glam::DVec3;
        if crate::envflag::flag("REBORN_RAYF32") {
            return self.ray(sx as f32, sy as f32, aspect as f32);
        }
        // The camera itself in the record's doubles where we have them: its position, axes and field of
        // view rounded to f32 move a ray by 1e-7, and a fine noise far away turns that into another colour.
        // gdb, discogateway's Render to Disk pixel (434, 320) (workdata/treecmp.sh, diskaa3.sh): Bryce's
        // centre ray is (0.16610403, -0.10993779, 0.97996078) from (-5.07574724, 3.61785846, -16.48794284)
        // and returns (0.077256, 0.350600, 0.348457); ours traced along exactly that ray agrees, (0.0773,
        // 0.3506, 0.3484), but our own centre ray was (0.166103929, -0.109937795, 0.979960799) and returned
        // (0.0317, 0.1236, 0.1484). REBORN_CAMF32 keeps the single-precision camera.
        let hi = self.hi.filter(|_| !crate::envflag::flag("REBORN_CAMF32"));
        let pos64 = hi.map_or(self.position.as_dvec3(), |h| h.pos);
        let fwd = hi.map_or_else(|| (self.target.as_dvec3() - self.position.as_dvec3()).normalize(), |h| h.fwd);
        let up0 = hi.map_or_else(|| self.up.map_or(DVec3::Y, |u| u.as_dvec3()), |h| h.up);
        let right = up0.cross(fwd).normalize();
        let up = fwd.cross(right);
        let fov = hi.map_or((self.fov_deg as f64).to_radians(), |h| h.fov);
        // 360° Panoramic (0x5d820f..0x5d82ef): across the picture a full turn about the camera's
        // up axis, up it a height of pi (Axiom's CMath::_2pi_ and pi_, times -0.5..0.5) at distance
        // 1, from the camera's own place. The field of view, zoom and pan take no part.
        if self.panorama {
            let a = sx * std::f64::consts::PI;
            let d = (right * a.sin() + up * (sy * std::f64::consts::FRAC_PI_2) + fwd * a.cos()).normalize();
            let ray = Ray { o: pos64.as_vec3(), d: d.as_vec3() };
            LAST_EYE.with(|e| e.set(Some(ray.o)));
            RAY64.with(|r| r.set(Some((ray.o, ray.d, pos64, d))));
            return ray;
        }
        let (zoom, pan) = hi.map_or(((self.zoom.0 as f64, self.zoom.1 as f64), (self.pan.0 as f64, self.pan.1 as f64)), |h| (h.zoom, h.pan));
        let t = (fov * 0.5).tan();
        let (mut hx, mut hy) = if self.fov_horizontal && !crate::envflag::flag("REBORN_FOVDIAG") {
            let hx = (fov * 0.4).tan();
            // Bryce keeps the image plane's extents in single precision: 0x52e15b..0x52e192 stores
            // f32(1e-5 * w / h) and f32(1e-5) (constant 1e-5 at 0x627b98, times the camera's +0xb38),
            // and 0x52e195..0x52e1b9 divides the half width by tan(0.4 fov) in doubles. So hx is
            // tan(0.4 fov) and hy is hx * f32(1e-5) / f32(1e-5 * aspect): at 4:3, 2.274e-8 of itself
            // short of hx / aspect. Bryce's camera rays projected on the camera's axes (real/dtree_any.sh)
            // agree: discogateway (470, 303) and (149, 298) vertical offsets 2.29e-8 and 2.26e-8 short,
            // sky_m9_e5 (257, 194) 2.28e-8, horizontal ones to 1e-11. At discogateway (470, 303) the
            // 2e-9 in the ray reached the water 231 units on, 1.6e-4 off. REBORN_HY64 keeps hx / aspect.
            let hy = if crate::envflag::flag("REBORN_HY64") {
                hx / aspect
            } else {
                hx * ((1e-5f64 as f32) as f64 / ((1e-5 * aspect) as f32) as f64)
            };
            (hx, hy)
        } else if self.fov_horizontal {
            let a = if crate::envflag::flag("REBORN_FOV43") { 4.0 / 3.0 } else { aspect };
            let diag = (1.0 + a * a).sqrt();
            (t * aspect / diag, t / diag)
        } else {
            (t * aspect, t)
        };
        if let Some(k) = std::env::var("REBORN_HXK").ok().and_then(|v| v.parse::<f64>().ok()) {
            hx *= k;
            hy *= k;
        }
        let (kx, ky) = pan_k();
        let px = (sx + pan.0 * kx as f64) * hx * zoom.0;
        let py = (sy + pan.1 * ky as f64) * hy * zoom.1;
        if let Some(hh) = self.ortho {
            let o = self.position.as_dvec3() + right * (sx * hh as f64 * aspect) + up * (sy * hh as f64);
            return Ray { o: o.as_vec3(), d: fwd.as_vec3() };
        }
        let d = (fwd + right * px + up * py).normalize();
        // Bryce's camera rays start 5e-6 / hy behind the camera's position along its axis (hy the image
        // plane's half height at distance 1). Ray origins from gdb ray trees against the records' positions
        // (REBORN_CAMDEBUG): discogateway (-5.07574724, 3.61785846, -16.48794284) for (-5.0757470946,
        // 3.6178584631, -16.4879278700), axis (0.0099236, 0, 0.9999508): 1.4971e-5 back; storm 1.4976e-5;
        // creatingobjectscompleted 1.4976e-5 (all 60 degrees at 4:3, hy 0.33392); thelight (fov 1.02387)
        // 1.536e-5 (hy 0.32570); technocity (640 x 384, hy 0.26714) 1.871e-5: each 5.000e-6 / hy.
        // REBORN_EYEATPOS starts the rays at the position itself.
        let o64 = if crate::envflag::flag("REBORN_EYEATPOS") { pos64 } else { pos64 - fwd * (5e-6 / hy) };
        let ray = Ray { o: o64.as_vec3(), d: d.as_vec3() };
        LAST_EYE.with(|e| e.set(Some(ray.o)));
        RAY64.with(|r| r.set(Some((ray.o, ray.d, o64, d))));
        ray
    }

    /// Ray through normalised screen coords (sx, sy in [-1,1], y up).
    pub fn ray(&self, sx: f32, sy: f32, aspect: f32) -> Ray {
        let fwd = (self.target - self.position).normalize();
        let up0 = self.up.unwrap_or(Vec3::Y);
        let right = up0.cross(fwd).normalize();
        let up = fwd.cross(right);
        let t = (self.fov_deg.to_radians() * 0.5).tan();
        // Bryce measures its field of view across the image diagonal (fitted against original
        // renders: a 60 degree camera spans 0.8 * tan(30 deg) horizontally at 4:3).
        let (mut hx, mut hy) = if self.fov_horizontal && !crate::envflag::flag("REBORN_FOVDIAG") {
            // Bryce's projection (0x52e150, checked against primary rays captured from Bryce under
            // a debugger in technocity): half-width tan(0.4·fov) whatever the proportions, and
            // square pixels.
            let hx = (self.fov_deg.to_radians() * 0.4).tan();
            (hx, hx / aspect)
        } else if self.fov_horizontal {
            // REBORN_FOV43: the vertical extent is that of a 4:3 frame whatever the document's
            // proportions (tested against square and wide documents).
            let a = if crate::envflag::flag("REBORN_FOV43") { 4.0 / 3.0 } else { aspect };
            let diag = (1.0 + a * a).sqrt();
            (t * aspect / diag, t / diag)
        } else {
            (t * aspect, t)
        };
        if let Some(k) = std::env::var("REBORN_HXK").ok().and_then(|v| v.parse::<f32>().ok()) {
            hx *= k;
            hy *= k;
        }
        // Bryce's 2D zoom scales the image plane (a zoom below 1 narrows the view). Pan is in
        // half-image units with X mirrored; both were fitted against original Bryce renders.
        let (kx, ky) = pan_k();
        // Pan is measured in half-image units.
        let px = (sx + self.pan.0 * kx) * hx * self.zoom.0;
        let py = (sy + self.pan.1 * ky) * hy * self.zoom.1;
        if let Some(hh) = self.ortho {
            let o = self.position + right * (sx * hh * aspect) + up * (sy * hh);
            return Ray { o, d: fwd };
        }
        let d = (fwd + right * px + up * py).normalize();
        Ray { o: self.position, d }
    }
}

/// Bryce light object (radial, spot, square spot): colour (record 644) times intensity (656).
#[derive(Clone)]
pub struct Light {
    /// Switched off in the file (no bit 0x100 in word 0x110): drawn and picked, never lit with (`dark`).
    pub off: bool,
    /// The record's name ("Spotlight 1"), shown in the status line while it is selected; empty for
    /// lights made in the app.
    pub name: String,
    pub position: Vec3,
    pub color: Vec3,
    pub intensity: f32,
    /// Spotlights: world-to-local matrix of the light object and whether the beam is square.
    /// The beam runs down the local −Y axis; None for radial lights.
    pub cone: Option<(Mat3, bool)>,
    /// Parallel lights: the (unit) direction the light travels; position is then only a marker.
    pub parallel: Option<Vec3>,
    /// Light Lab: edge softness of a spotlight's beam (0 hard .. 1 soft).
    pub softness: f32,
    /// Light Lab falloff: 0 none, 1 linear (Bryce's default, fitted on reference renders), 2 squared.
    pub falloff: u8,
    /// Flag word 0x110 bit 0x800: the light loop skips this light's shadow ray (0x5e2b25..0x5e2b3b).
    pub no_shadow: bool,
    /// Picture gel: the image a spotlight projects (tints the beam by it).
    pub gel: Option<std::sync::Arc<crate::picture::Image>>,
    /// Visible light (record word 0x110 bit 0x80000000): the radius of the light object, inside which
    /// the glow is flat; the air around the light scatters it (see Scene::light_glow).
    pub visible: Option<f32>,
    /// Cone lights: the beam's apex in world space (local y = 1). Bryce lights from the object's
    /// centre (0x56e600) but shapes the beam from the apex (0x539bc0).
    pub apex: Option<Vec3>,
    /// The light object's own textured material (flag 0x40): Bryce's light routine multiplies the light
    /// colour by its colour at the lit point.
    pub mat: Option<std::sync::Arc<Material>>,
    /// The light object's memory matrix and centre, for `mat_tint`.
    pub mat_frame: (Mat3, Vec3),
    /// Wireframe colour: the light record's family colour. None: the default yellow of a new light.
    pub wire: Option<[u8; 3]>,
    /// Not drawn in the wireframe view (see br3's light import).
    pub wire_hidden: bool,
    /// Which of Bryce's light objects this is, for its box and wireframe (see wire::light_record).
    pub kind: LightKind,
    /// Parallel light: the beam's edge exponents across local x and z (record 840 / 844, memory 0xb64 / 0xb68, f32; 0 a
    /// hard edge). See `column`.
    pub edge: [f32; 2],
    /// What the app's edits have done to the light since it was read or made: world point p is now
    /// at matrix * p + vector (`transform`). None: left where it was.
    pub moved: Option<(Mat3, Vec3)>,
    /// Its colour, brightness or beam were changed in the Light Lab.
    pub relit: bool,
}

/// Bryce's light objects as the Create palette makes them (real duck, each button then Fit in View
/// under gdb, $TEMP/ui/real/fitprobe8.sh): Radial Light C3dSphereLight (vtable 0x62b0d0),
/// Spotlight C3dConeLight (0x628330), Square Spotlight C3dPyramidLight (0x62a5a0), Parallel Light
/// C3dCubeLight (0x628728). The default names in docwindow.dat run Parallel, Radial, Spotlight,
/// Square Spotlight, Cylinder Light: the order of Cube, Sphere, Cone, Pyramid, Cylinder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LightKind {
    Radial,
    Spot,
    SquareSpot,
    Parallel,
}

impl LightKind {
    /// How a picture lies on the light (Parametric mapping). REBORN_LIGHTGEL_SPHERE: as on a sphere on
    /// every kind, as before.
    pub fn param_shape(self) -> crate::material::ParamShape {
        use crate::material::ParamShape as P;
        match self {
            _ if crate::envflag::flag("REBORN_LIGHTGEL_SPHERE") => P::Sphere,
            LightKind::Radial => P::Sphere,
            LightKind::Spot => P::ConeLight,
            LightKind::SquareSpot | LightKind::Parallel => P::SquareLight,
        }
    }
}

/// Whether parallel lights light a square column (`Light::column`). REBORN_OLDPARALLEL: an imported
/// C3dCubeLight as a square spotlight and a new parallel light everywhere, as before.
pub fn parallel_columns() -> bool {
    !crate::envflag::flag("REBORN_OLDPARALLEL")
}

impl Light {
    /// Turn, scale and move the light: `d` applied about its record's centre, which goes to `to`. The
    /// beam's frame, apex, direction and own texture go with it, as they are read from the record's
    /// matrix and centre when a file is opened (br3's light import).
    pub fn transform(&mut self, d: Mat3, to: Vec3) {
        let (mw, c) = crate::wire::light_record(self);
        if d.determinant().abs() < crate::scene::tiny_det() || !d.is_finite() || !to.is_finite() {
            return;
        }
        let (a, b) = self.moved.unwrap_or((Mat3::IDENTITY, Vec3::ZERO));
        self.moved = Some((d * a, d * b + to - d * c));
        self.position = to + d * (self.position - c);
        self.apex = self.apex.map(|a| to + d * (a - c));
        self.cone = self.cone.map(|(tl, sq)| (tl * d.inverse(), sq));
        self.parallel = self.parallel.map(|p| (d * p).normalize_or(p));
        self.visible = self.visible.map(|r| r * d.determinant().abs().cbrt());
        self.mat_frame = (d * mw, to);
        self.place_mat();
    }

    /// Its material's textures lie where its record is.
    pub fn place_mat(&mut self) {
        let (mw, c) = self.mat_frame;
        let shape = self.kind.param_shape();
        if let Some(m) = &mut self.mat {
            std::sync::Arc::make_mut(m).place_textures(mw * 2.0, c, Vec3::splat(-0.5), Vec3::splat(0.5), shape);
        }
    }

    /// A light switched off or at intensity 0 (kept for the wireframe, see br3): no part of a render.
    pub fn dark(&self) -> bool {
        self.off || self.intensity <= 0.0
    }

    /// A parallel light's beam at world point `p`. Bryce's cube light (0x543380): in the light's frame
    /// (its record cube, +-0.5) a point is lit when local y <= 0.5 (anywhere below the top face, the
    /// rays parallel) and |x|, |z| <= 0.5, by (1 - 4x^2)^a (1 - 4z^2)^b with the record's edge exponents
    /// (both 0: 1; both 1: the product; 0x5434af). Real duck, a new parallel light at (0, 3.25, 0):
    /// only a small square on the water under it changes (126 pixels of the render), where ours lit the
    /// whole scene. The frame is the record matrix about `position` (a new light: twice the identity).
    /// How far a parallel light's shadow ray from `p` (towards the light, `ld`) runs: to the light's top
    /// face, where its rays start, not to infinity (objects above the light do not shade its column).
    pub fn column_reach(&self, p: Vec3, ld: Vec3) -> f32 {
        let (mw, c) = self.mat_frame;
        let m = if (mw, c) != (Mat3::IDENTITY, Vec3::ZERO) && mw.determinant().abs() > crate::scene::tiny_det() { mw } else { Mat3::from_diagonal(Vec3::splat(2.0)) };
        let inv = m.inverse();
        let (q, d) = (inv * (p - self.position), inv * ld);
        if d.y <= 1e-9 {
            return f32::INFINITY;
        }
        ((0.5 - q.y) / d.y).max(0.0)
    }

    /// The one direction the light shines in, when it is as far as the sun.
    /// REBORN_PARALLEL_FIXED: a parallel light too, as before.
    pub fn far_dir(&self) -> Option<Vec3> {
        self.parallel.filter(|_| self.kind != LightKind::Parallel || !parallel_columns() || crate::envflag::flag("REBORN_PARALLEL_FIXED"))
    }

    pub fn column(&self, p: Vec3) -> f32 {
        let (mw, c) = self.mat_frame;
        let m = if (mw, c) != (Mat3::IDENTITY, Vec3::ZERO) && mw.determinant().abs() > crate::scene::tiny_det() { mw } else { Mat3::from_diagonal(Vec3::splat(2.0)) };
        let q = m.inverse() * (p - self.position);
        if !(q.y <= 0.5 && q.x.abs() <= 0.5 && q.z.abs() <= 0.5) {
            return 0.0;
        }
        let (tx, tz) = (1.0 - 4.0 * q.x * q.x, 1.0 - 4.0 * q.z * q.z);
        soft_edge(tx, tz, self.edge)
    }

    /// Beam factor at world point `p` (direction `d` light → point, for the older models).
    pub fn beam_at(&self, p: Vec3, d: Vec3) -> f32 {
        if self.kind == LightKind::Parallel && parallel_columns() {
            return self.column(p);
        }
        match (self.apex, self.cone) {
            (Some(a), Some((_, false))) if !crate::envflag::flag("REBORN_OLDBEAM") => self.beam(p - a),
            // A square spotlight's beam is its pyramid from the apex, half as wide as it is far
            // down the axis, with a hard edge: real duck with a new one (real/sq_s s1) has the
            // lit pixels of the small preview at full strength up to the edge (red +41 .. +59
            // on the outermost ones), where ours faded over the outer fifth (+7 .. +22 there).
            // REBORN_SQBEAM_SOFT: the faded edge.
            (Some(a), Some((to_local, true))) if !crate::envflag::flag("REBORN_OLDBEAM") && !crate::envflag::flag("REBORN_SQBEAM_SOFT") => {
                let l = to_local * (p - a);
                if !(-l.y > 1e-6 && l.x.abs().max(l.z.abs()) <= -0.5 * l.y) {
                    return 0.0;
                }
                // Its softness as a parallel light's, across the pyramid at that height (0x58a633).
                let (x, z) = (2.0 * l.x / l.y, 2.0 * l.z / l.y);
                soft_edge(1.0 - x * x, 1.0 - z * z, self.edge)
            }
            _ => self.beam(d),
        }
    }

    /// 0..1: how much of this light reaches a point in direction `d` (unit, light → point).
    pub fn beam(&self, d: Vec3) -> f32 {
        let Some((to_local, square)) = self.cone else { return 1.0 };
        let env = |k: &str, v: f32| std::env::var(k).ok().and_then(|s| s.parse().ok()).unwrap_or(v);
        let l = to_local * d;
        if !square && !crate::envflag::flag("REBORN_OLDBEAM") {
            // Bryce's cone light (0x539bc0): in the light's local frame, from the apex at y = 1,
            // cos = -normalize(p - apex).y; dark outside 26.57° (cos 0.8944); softness S scales the
            // intensity by t^S with t running 0..1 from the edge to the axis.
            let n = l.length();
            if n <= 1e-12 {
                return 0.0;
            }
            let c = -l.y / n;
            const EDGE: f32 = 0.894_427_2;
            // A point on the beam's own cone (a light volume's march ends on its surface, which is this
            // cone) counts as inside, as Bryce's doubles have it: gdb, lightcompleted's Render to Disk pixel
            // (143, 381) (real/dtree_vol.sh): the beam march's last sample, at the exit (-2.452, 0.4843,
            // -1.0278), takes the spotlight with L 0.0152728 like the sample before it (0.0152748); ours,
            // its cosine 0.894427061 in f32 (1.4e-7 under the edge), dropped it (L 0.00344, the pixel's blue
            // byte 80 against 81, which then set off the antialiasing). REBORN_EDGEF32 keeps the plain test.
            let edge = if crate::envflag::flag("REBORN_EDGEF32") { EDGE } else { EDGE - 4.0 * f32::EPSILON };
            if c < edge {
                return 0.0;
            }
            let s = self.softness;
            if s == 0.0 {
                return 1.0;
            }
            // (Not below 0: with the tolerance above a fractional softness gave no number at all, and the
            // light's glow white specks: real/na5 s13.)
            let t = ((c - EDGE) * 9.472_136).clamp(0.0, 1.0);
            return if s == 1.0 { t } else { t.powf(s) };
        }
        let a = -l.y * env("REBORN_SPOTDIR", 1.0);
        if a <= 1e-6 {
            return 0.0;
        }
        let r = if square { l.x.abs().max(l.z.abs()) } else { (l.x * l.x + l.z * l.z).sqrt() } / a;
        // The light sits at the apex of Bryce's cone object: base radius 1 at 2 units down.
        let k = env("REBORN_SPOTK", 0.5);
        // Light Lab softness widens the soft edge inward (Bryce's default edge when 0).
        let soft = env("REBORN_SPOTSOFT", 0.8) * (1.0 - self.softness.clamp(0.0, 1.0));
        1.0 - ((r - k * soft) / (k * (1.0 - soft)).max(1e-4)).clamp(0.0, 1.0)
    }

    /// Picture gel tint in direction `d` (white without a gel or outside a spotlight).
    /// The light material's colour at the lit world point (white without a textured material).
    /// Bryce's light routine (0x59cf60) evaluates the material on the light's unit sphere at the direction
    /// of the lit point: the point goes to light-local space (0x532d40 / 0x5c8c00), is normalised
    /// (0x4a6700, 1/sqrt), and mapped back with the object matrix (0x604cb0) as the texture point, with the
    /// transformed direction as the normal.
    pub fn mat_tint(&self, p: Vec3) -> Vec3 {
        let Some(m) = &self.mat else { return Vec3::ONE };
        let (mw, c) = self.mat_frame;
        if crate::envflag::flag("REBORN_LIGHTTEXWORLD") || mw.determinant().abs() < crate::scene::tiny_det() {
            return m.color_at(p, Vec3::Y);
        }
        let inv = mw.inverse();
        if let (Some(_), Some((_, false))) = (self.apex, self.cone) {
            // Cone light (0x539d6f..0x53a0bc): the local point is projected from the apex (0, 1, 0)
            // onto the base plane y = -1 (s = -2 / v.y, 0x6282d0), mapped back with the object
            // matrix (0x604cb0); the normal is the transformed (0, -1, 0).
            let v = (inv * (p - c) - Vec3::Y).normalize_or_zero();
            if v.y.abs() > 1e-12 && !crate::envflag::flag("REBORN_CONETEXSPHERE") {
                let s = -2.0 / v.y;
                let q = c + mw * Vec3::new(s * v.x, -1.0, s * v.z);
                let n = (inv.transpose() * Vec3::NEG_Y).normalize_or_zero();
                return m.color_at(q, n);
            }
        }
        // A square light's record is half a unit each way. The parallel one's point goes straight down
        // to its bottom, y = -0.5 (0x54350d..0x543600), the square spotlight's there from the apex
        // (0, 0.5, 0) (0x58a6d8..0x58a7a0); the normal is down in both (real/nb6 s9).
        // REBORN_SQGELSPHERE: the direction from the middle, as before.
        let square = matches!(self.kind, LightKind::Parallel | LightKind::SquareSpot) && !crate::envflag::flag("REBORN_SQGELSPHERE");
        if square {
            let v = inv * (p - c);
            let s = if self.kind == LightKind::Parallel { 1.0 } else { -1.0 / (v.y - 0.5) };
            let n = (inv.transpose() * Vec3::NEG_Y).normalize_or_zero();
            if s.is_finite() {
                return m.color_at(c + mw * Vec3::new(s * v.x, -0.5, s * v.z), n);
            }
        }
        let dir = (inv * (p - c)).normalize_or_zero();
        let q = c + mw * dir;
        let n = (inv.transpose() * dir).normalize_or_zero();
        m.color_at(q, n)
    }

    /// For a light without a material of its own, the picture straight across its beam. One with a
    /// material has it there (`mat_tint`): a spotlight's gel was laid on twice (real/ph7, ph8).
    pub fn gel_tint(&self, d: Vec3) -> Vec3 {
        let (Some(img), Some((to_local, _)), None) = (&self.gel, self.cone, &self.mat) else { return Vec3::ONE };
        let l = to_local * d;
        if l.y >= -1e-6 {
            return Vec3::ONE;
        }
        // Project across the beam: the cone's base (radius 1 at 2 units) spans the picture.
        let (u, v) = (l.x / -l.y, l.z / -l.y);
        let k = 0.5;
        let c = img.sample((u / k * 0.5 + 0.5) as f64, (v / k * 0.5 + 0.5) as f64);
        Vec3::new(c[0], c[1], c[2])
    }

    /// Distance falloff divisor for squared distance `d2`.
    pub fn falloff(&self, d2: f32) -> f32 {
        match self.falloff {
            0 => 1.0,
            1 => d2.sqrt().max(1e-2),
            // Bryce: distance plus one, linear or squared.
            3 => d2.sqrt() + 1.0,
            4 => (d2.sqrt() + 1.0).powi(2),
            _ => match std::env::var("REBORN_FALLP").ok().and_then(|v| v.parse::<f32>().ok()) {
                Some(p) => d2.powf(p),
                None => d2,
            },
        }
    }
}

/// A document opened on its last frame (br3 `import_at`) renders at its saved time: real
/// statue's view opens with the camera at 149/15 s, but its renders (Ctrl+R and Render to Disk;
/// gdb at the tracer 0x5e3f40, real/crays.sh and real/dtree_st.sh) start every camera ray at
/// (6.429194132633919, 10.651033338396159, -2.424354835656749): the path's last node at 10 s, 1.5e-5
/// behind it along the view as every camera ray is. The camera and lights at the saved time, kept
/// with the view's own so a render takes them only while the view is as it opened.
#[derive(Clone)]
pub struct SavedTime {
    pub view_camera: (Vec3, Vec3, f32),
    pub view_lights: Vec<Vec3>,
    pub camera: Camera,
    pub lights: Vec<Light>,
}

impl Light {
    /// Take what the Light Lab sets, all but the place, from `l`.
    pub fn relight(&mut self, l: &Light) {
        (self.color, self.intensity, self.softness, self.falloff, self.no_shadow, self.gel, self.visible, self.edge, self.off, self.relit) =
            (l.color, l.intensity, l.softness, l.falloff, l.no_shadow, l.gel.clone(), l.visible, l.edge, l.off, true);
    }
}

/// A square beam's softness: how near the middle, 1, a point is each way, by its exponents (0x5434af).
fn soft_edge(tx: f32, tz: f32, edge: [f32; 2]) -> f32 {
    match edge {
        [a, b] if a == 0.0 && b == 0.0 => 1.0,
        [a, b] if a == 1.0 && b == 1.0 => tx * tz,
        [a, b] => tx.max(0.0).powf(a) * tz.max(0.0).powf(b),
    }
}

impl Scene {
    /// Add an object as the last of the list, in the wireframe's draw order (`wire_order`) too.
    /// REBORN_WIRE_STALEORDER: the order is left, so index order is used from then on, as before.
    pub fn push_object(&mut self, o: Object) {
        let (k, n) = (self.objects.len(), self.objects.len() + self.wire_only.len());
        self.objects.push(o);
        if self.wire_order.len() == n && !crate::envflag::flag("REBORN_WIRE_STALEORDER") {
            self.wire_order.iter_mut().for_each(|i| if *i >= k { *i += 1 });
            self.wire_order.push(k);
        }
        // The lights there are come before it in the draw order, those of the file that stood last
        // too: thelight with everything duplicated drew its own light over the copies, and the
        // other way round once saved and opened (each light where its record is, as in
        // real/rascity9). REBORN_WIRE_FILELIGHTSLAST: after every item, as before.
        for (_, n) in self.light_made.iter_mut().filter(|m| m.1 != usize::MAX) {
            if *n >= k {
                *n += 1;
            }
        }
        let mut last: Vec<usize> = Vec::new();
        if !crate::envflag::flag("REBORN_WIRE_FILELIGHTSLAST") {
            last.extend((0..self.lights.len()).filter(|l| !self.light_slots.iter().chain(&self.light_made).any(|s| s.0 == *l)));
        }
        self.light_made.extend(last.into_iter().map(|l| (l, k)));
        self.light_made.iter_mut().filter(|m| m.1 == usize::MAX).for_each(|m| m.1 = k);
    }

    /// The origin of object `k` in the world: what its position keys move.
    pub fn origin_of(&self, k: usize) -> Option<Vec3> {
        let x = self.objects.get(k)?.xform?;
        Some(self.origin_lines.iter().find(|l| l.0 == k).map_or(x.origin, |l| x.to_local.inverse() * l.1 + x.origin))
    }

    /// Take item `k` (an object, or after them a `wire_only` one) out of the draw order; the
    /// caller removes the item itself.
    pub fn drop_item(&mut self, k: usize) {
        if !crate::envflag::flag("REBORN_WIRE_STALEORDER") {
            self.wire_order.retain(|&i| i != k);
            self.wire_order.iter_mut().for_each(|i| if *i > k { *i -= 1 });
        }
    }

    /// The objects whose tracks at the document's time place them elsewhere than their records,
    /// where they still stand as opened, with the place the tracks give.
    pub fn off_track(&self) -> Vec<(usize, Option<Xform>)> {
        // A pose that only re-derives the record keeps it (see `for_render`).
        let keep_rec = !crate::envflag::flag("REBORN_POSEROUND");
        self.render_poses.iter().filter(|(i, v, r)| self.objects.get(*i).is_some_and(|o| xform_eq(&o.xform, v)) && !xform_eq(v, r) && !(keep_rec && pose_rounding(v, r))).map(|(i, _, r)| (*i, *r)).collect()
    }

    /// Where its tracks have object `i` at the document's time, if its record, `rec`, has it elsewhere.
    pub fn track_pose(&self, i: usize, rec: &Xform) -> Option<Xform> {
        self.render_poses.iter().find(|(j, v, _)| *j == i && xform_eq(&Some(*rec), v)).and_then(|p| p.2)
    }

    /// Put them there, textures and all.
    pub fn to_tracks(&mut self) -> bool {
        let poses = self.off_track();
        for &(i, r) in &poses {
            self.objects[i].xform = r;
            self.objects[i].place_textures();
        }
        // The groups' boxes go along (real/tp4 s1: syncrovelo's turning group, picked at 13 s).
        // REBORN_WAKE_BOXSTAY: they stay where the records have them, as before.
        if !poses.is_empty() && !crate::envflag::flag("REBORN_WAKE_BOXSTAY") {
            let first = self.wire_only.len().saturating_sub(self.group_boxes);
            for b in &mut self.wire_only[first..] {
                if let Some((_, r)) = self.box_poses.iter().find(|(v, _)| xform_eq(&b.xform, v)) {
                    b.xform = *r;
                }
            }
        }
        // The lights too: statue's two spotlights, on its camera, stand 0.01 off in its records, and
        // Select All alone puts them where 10 s has them (the records of real/ld2). Beside a file read
        // at that time they looked moved by hand and got keys. REBORN_WAKE_LIGHTSTAY: they stay.
        let mut lit = false;
        if let Some(st) = self.saved_time.clone().filter(|s| s.lights.len() == self.lights.len() && s.view_lights.len() == self.lights.len() && !crate::envflag::flag("REBORN_WAKE_LIGHTSTAY")) {
            let mut new = (*st).clone();
            for (k, l) in self.lights.iter_mut().enumerate() {
                let r = &st.lights[k];
                if l.position != st.view_lights[k] || l.moved.is_some() || (r.position - l.position).length() <= 1e-4 * (1.0 + l.position.length()) {
                    continue;
                }
                let mut r = r.clone();
                if l.relit {
                    r.relight(l);
                }
                new.view_lights[k] = r.position;
                *l = r;
                lit = true;
            }
            if lit {
                self.saved_time = Some(std::sync::Arc::new(new));
            }
        }
        !poses.is_empty() || lit
    }

    /// The scene a render traces: with the saved time's camera and lights while the view's are as
    /// the document opened (`SavedTime`). REBORN_RENDER_LASTFRAME: the view's, as before.
    pub fn for_render(&self) -> std::borrow::Cow<'_, Scene> {
        // The view draws each object from its record, but a render places it by its tracks at the
        // document's time: real torusballet's tori sit between keys at the saved 10.04 s (fractions
        // 0.986 and 0.972) and real's render shows them there, not where their records hold them
        // (sample renders against real's: torusballet 71 581 -> 28 pixels off, syncrovelo 341 -> 1;
        // eteggs 103 -> 104, lightcompleted 79 -> 78, the other 82 unchanged). Statue's wireframe keeps
        // the record (its Sphere 1, gdb on the line adds). Only while the object is where it opened.
        // REBORN_RENDER_OBJREC: records, as before.
        let poses: Vec<_> = if crate::envflag::flag("REBORN_RENDER_OBJREC") {
            Vec::new()
        } else {
            // A pose that only re-derives the record (the track's value at the saved time, off by our f32
            // evaluation's rounding) keeps the record. gdb, lightcompleted's Render to Disk pixel (189, 316)
            // (real/dtree_any.sh): the ray enters Spotlight 0007's beam at (-0.7574754, 0.9233008, -0.7904407),
            // on the record's cone; our pose, 1.5e-5 off around a pivot 102 units away, entered 8e-6 later,
            // marched the beam to 0.548682 (byte 139 against Bryce's 140) and set off the antialiasing of
            // (188, 315) (160 against 139, more than 20 apart). REBORN_POSEROUND keeps such poses.
            let keep_rec = !crate::envflag::flag("REBORN_POSEROUND");
            self.render_poses.iter().filter(|(i, v, r)| self.objects.get(*i).is_some_and(|o| xform_eq(&o.xform, v)) && !(keep_rec && pose_rounding(v, r))).collect()
        };
        if !poses.is_empty() {
            let mut s = match self.with_saved_time() {
                std::borrow::Cow::Owned(s) => s,
                std::borrow::Cow::Borrowed(s) => s.clone(),
            };
            for (i, _, r) in poses {
                s.objects[*i].xform = *r;
                // Its textures go with it: the Beach Ball of animatetutorcompleted linked to Cone 1
                // (real/oa5), stretched by its keys and round in its record, has its picture
                // wrapped on the stretched shape in the original's render (2181 pixels off with the
                // record's). REBORN_POSE_TEXREC: placed for the record, as before.
                if !crate::envflag::flag("REBORN_POSE_TEXREC") {
                    s.objects[*i].place_textures();
                }
            }
            return std::borrow::Cow::Owned(s);
        }
        self.with_saved_time()
    }

    /// The scene without the objects no render shows, if it has any.
    pub(crate) fn without_unrendered(&self) -> Option<Scene> {
        self.objects.iter().any(|o| o.unrendered).then(|| {
            let mut s = self.clone();
            s.objects.retain(|o| !o.unrendered);
            s
        })
    }

    /// Each light by itself: one that stands where it did takes its place at the saved time and
    /// keeps what was set on it since (colour, brightness …); moved and new ones are as they are.
    /// Before, one light more or less, or one moved, put all of them at the view's time, and a
    /// light coloured anew was rendered in its old colour: calypso with a dish duplicated was
    /// rendered 691 pixels off the same scene saved and opened. REBORN_SAVEDTIME_ALL: so.
    fn with_saved_time(&self) -> std::borrow::Cow<'_, Scene> {
        if let (Some(st), false) = (self.saved_time.as_deref(), crate::envflag::flag("REBORN_SAVEDTIME_ALL") || crate::envflag::flag("REBORN_RENDER_LASTFRAME")) {
            if (self.camera.position, self.camera.target, self.camera.fov_deg) != st.view_camera {
                return std::borrow::Cow::Borrowed(self);
            }
            let mut s = self.clone();
            s.camera = st.camera.clone();
            for (l, (p, r)) in s.lights.iter_mut().zip(st.view_lights.iter().zip(&st.lights)) {
                if l.position != *p {
                    continue;
                }
                let mut r = r.clone();
                if l.relit {
                    r.relight(l);
                }
                *l = r;
            }
            return std::borrow::Cow::Owned(s);
        }
        match self.saved_time.as_deref() {
            Some(st) if !crate::envflag::flag("REBORN_RENDER_LASTFRAME")
                && (self.camera.position, self.camera.target, self.camera.fov_deg) == st.view_camera
                && self.lights.len() == st.view_lights.len()
                && self.lights.iter().zip(&st.view_lights).all(|(l, p)| l.position == *p)
                && st.lights.len() == self.lights.len() =>
            {
                let mut s = self.clone();
                s.camera = st.camera.clone();
                for (l, r) in s.lights.iter_mut().zip(&st.lights) {
                    *l = r.clone();
                }
                std::borrow::Cow::Owned(s)
            }
            _ => std::borrow::Cow::Borrowed(self),
        }
    }
}

#[derive(Clone)]
pub struct Scene {
    /// What a render shows of each point.
    pub kind: RenderKind,
    /// See `SavedTime`.
    pub saved_time: Option<std::sync::Arc<SavedTime>>,
    /// Objects whose animation tracks at the document's time place them elsewhere than their
    /// records do: (index, the view's placement, the render's). See `for_render`.
    pub render_poses: Vec<(usize, Option<Xform>, Option<Xform>)>,
    /// The same for the groups' boxes (`wire_only`'s last): the view's placement, the tracks'.
    pub box_poses: Vec<(Option<Xform>, Option<Xform>)>,
    pub objects: Vec<Object>,
    pub sky: Sky,
    pub camera: Camera,
    pub lights: Vec<Light>,
    /// The file's saved on-screen render: width, height and render flag word (document settings block,
    /// words 2, 3 and 14; 0x2000 antialiasing, 0x4000 the 4x4 adaptive renderer). Bryce renders the scene
    /// that way by itself right after loading it.
    pub screen_render: Option<(usize, usize, u32)>,
    /// The document renders its one sample per pixel through the pixel's corner (x, y) instead of the
    /// centre (Composite::sample_word 1: Bryce's sample mode 0).
    pub sample_corner: bool,
    /// Words 20, 21 and 22 of the document settings block: the render menu's antialiasing level
    /// (0 off, 1 normal, 2 fine art), spatial optimisation (0 off, 1 low, 2 high), and a word
    /// the original's start-up document has 1 in and File > New's 0 (not Report Render Time,
    /// which is the session's). None without a settings block.
    pub render_opts: Option<[u32; 3]>,
    /// The document's sample mode is 5 (Composite::sample_word 2): a 4 x 4 grid jittered by rand() (see
    /// render::Scene::render_pixel).
    pub jitter_grid: bool,
    /// Boolean groups that are themselves members of a boolean group: (sub-group, parent group, role).
    /// The sub-group's solid takes part in the parent's like a primitive (citydesertdusklanding: the
    /// building groups inside each dome group are swallowed by the dome's union).
    pub csg_sub: Vec<(u32, u32, Role)>,
    /// Hidden objects (see br3's hidden rule): not rendered, but the wireframe view still draws them in
    /// their family colour (real calypso: Spheres 1, 5 and 7, family 0xfc078d, are the pink balls).
    pub wire_only: Vec<Object>,
    /// How many of the last `wire_only` entries are group bounding boxes (drawn fainter, see wire).
    pub group_boxes: usize,
    /// For each of those group boxes, whether Bryce adds its corner triangles (see wire).
    pub group_ticks: Vec<bool>,
    /// Objects that are a light's lit volume (br3's beam objects): rendered, never drawn in the
    /// wireframe view, which shows the light itself.
    pub light_volumes: Vec<usize>,
    /// World points that Fit in View takes for light records that are not in `lights`: switched-off
    /// lights and square lights that render as solids (br3's light box points; Bryce's fit loop at
    /// 0x460eac counts every light object by its box function).
    pub light_fit: Vec<Vec3>,
    /// Wireframe draw order over `objects` then `wire_only` (file record order, see br3). Used
    /// only while it is a permutation of the current items; empty: index order.
    pub wire_order: Vec<usize>,
    /// (light, item): a light drawn in the wireframe where its lit-volume item (one of
    /// `light_volumes`) comes in the draw order, as real Bryce draws lights among the objects.
    pub light_slots: Vec<(usize, usize)>,
    /// (light, item): a light drawn in the wireframe before that item, that is after everything
    /// made before it; `usize::MAX`: after all there is (see wire.rs, `push_object`).
    pub light_made: Vec<(usize, usize)>,
    /// (object, its origin in its own space): objects whose origin is moved off their centre
    /// (record t1 at 0x164 not zero), drawn in the wireframe with a line from the centre to it.
    /// In the object's space, so it goes where the object goes.
    pub origin_lines: Vec<(usize, Vec3)>,
}

thread_local! {
    /// The object a transmitted ray entered through its surface: Bryce pushes it on the ray's inside
    /// list (0x5e68c1 → 0x5e23e0, counter at object +0x890) and the ray then meets that object's inner
    /// faces (gdb, animatetutor: rays leaving the beach-ball sphere inward hit Sphere 3 again on its far
    /// side). Rays that merely start inside a solid (a camera in a sphere) still skip its inner faces.
    pub static ENTERED: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// The infinite plane a secondary ray was spawned on, with the ray's origin: that ray cannot meet the
    /// plane again (a line crosses a plane once; Bryce's hit point is a double lying on the plane, so the
    /// second crossing falls below its 1e-4 minimum), but our single-precision hit point can lie 1e-7 off
    /// it and a grazing ray then crosses it 1e-3 further on. gdb ray tree, creatingobjectscompleted pixel
    /// (442, 265) (workdata/disktreep.sh): the ray reflected off the water at (-37.98219548, 0.09784955,
    /// 57.69874156) with direction y +0.00042202 leaves to the sky (object 0); ours met the water again
    /// 0.0004 on, from below. REBORN_PLANEREHIT keeps the old behaviour.
    /// The flat normals (world, upper side) of the terrain crossings csg_crossings listed for the group
    /// being evaluated: member, t, normal.
    static CSG_GEO: std::cell::RefCell<Vec<(usize, f32, Vec3)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// A terrain's sides that a boolean made but does not show: of the last list, and of the group's.
    static UNSEEN: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
    static CSG_UNSEEN: std::cell::RefCell<Vec<(usize, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
    pub static SPAWN_PLANE: std::cell::Cell<Option<(usize, Vec3)>> = const { std::cell::Cell::new(None) };
    /// The origin of the last camera ray built on this thread (see Camera::ray64 / eye).
    static LAST_EYE: std::cell::Cell<Option<Vec3>> = const { std::cell::Cell::new(None) };
    /// Double-precision lane: the doubles behind a traced ray, keyed by its f32 origin and direction.
    /// Bryce's ray contexts are doubles; ours are f32, and a mirror bounce off a small primitive turns an
    /// f32 hit point into a normal error of 1e-5 that the next bounces multiply. gdb, storm's Render to
    /// Disk pixel (330, 265) (workdata/disknorm.sh, diskmat.sh): cone 150's matrix and the first hit
    /// (4.53991852, 0.14758961, -10.59066582) agree with ours, its normal is (-0.860301, -0.484380,
    /// 0.158927) against our (-0.86031, -0.48437, 0.15893), and three bounces later the reflected ray is
    /// (-0.93507644, -0.35421470, -0.01280608) against our (-0.935136, -0.354051, -0.013002), enough to
    /// move the sky colour it returns by 0.3 %. The camera ray and the rays spawned from a hit found in
    /// this lane carry their doubles here; primitives with a double placement (Xform::hi) are then
    /// solved from them. REBORN_NOLANE64 switches the lane off. With the f32 camera the lane was noise
    /// (storm 94.43 % -> 94.55 % within 1 level); with the camera in doubles and its measured ray origin
    /// (Camera::ray64) storm goes 96.94 % -> 99.64 %, discogateway 98.11 -> 99.30, no scene worse.
    pub static RAY64: std::cell::Cell<Option<(Vec3, Vec3, glam::DVec3, glam::DVec3)>> = const { std::cell::Cell::new(None) };
    /// Set for the first segment of a shadow ray from a surface: Bryce builds it with the range {0, tmax}
    /// from hit + 1e-4·n (0x5e736e, docs/re-notes/shadow-inside.md 1.2), so a sphere met right away still
    /// counts; our spheres otherwise drop roots under 1e-4 (local units). gdb, drsaved's Render to Disk
    /// pixel (268, 378): its antialias sample (0.25, 0.75) meets the floor (y 0.0009765625) where Sphere 1
    /// dips below it; the shadow ray to the red lamp enters the sphere 1e-4 on (ours missed it and lit the
    /// spot, sample (1.1264, 0.3284, 0.1145); pixel 46 against Bryce's 29). REBORN_SHADOWTMIN keeps 1e-4.
    pub static SHADOW_T0: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set by Object::intersect when it solved in the lane: distance and world normal in doubles.
    static LAST64: std::cell::Cell<Option<(f64, glam::DVec3)>> = const { std::cell::Cell::new(None) };
    /// The last Scene::intersect's hit in the lane: object, f32 distance, hit point, normal, ray direction.
    pub static HIT64: std::cell::Cell<Option<(usize, f32, glam::DVec3, glam::DVec3, glam::DVec3)>> = const { std::cell::Cell::new(None) };
    /// Flag-2 (fuzzy) objects the current chain of straight continuations is inside. Their counters
    /// (+0x890) stay raised while the continuation is traced (0x5e5734 / 0x5e579e), so each one's far
    /// side is met even when another object was entered in between (discogateway's overlapping spheres:
    /// gdb ray tree at pixel (16, 128) has both exits). REBORN_FUZZYFIRSTHIT leaves it empty.
    pub static ENTERED_FUZZY: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The doubles behind `ray` when it is in the precision lane (see RAY64).
pub fn ray64_of(ray: &Ray) -> Option<(glam::DVec3, glam::DVec3)> {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *OFF.get_or_init(|| crate::envflag::flag("REBORN_NOLANE64")) {
        return None;
    }
    RAY64.with(|r| r.get()).filter(|(o, d, _, _)| *o == ray.o && *d == ray.d).map(|(_, _, o, d)| (o, d))
}

impl Scene {
    /// The object tests Bryce's tracer makes for `ray`, as (hits, misses), for the Render Report.
    /// Objects with no bounds (planes) are tested by every ray, first; the others sit in a k-d tree
    /// over their boxes, each padded by 1% of its size on every side, and are tested only when
    /// the ray enters that box before its nearest hit so far (docs/re-notes/render-report.md:
    /// real/kd_sph, the start-up ground with a sphere: one leaf, box (-1.02,-0.02,-1.02) ..
    /// (1.02,2.02,1.02); 19800 sphere tests, exactly the rays meeting that box before the ground).
    /// A test is a hit when the object is met nearer than the nearest hit so far.
    pub fn test_counts(&self, ray: &Ray) -> (u32, u32) {
        let (mut h, mut m) = (0u32, 0u32);
        let mut best = f32::INFINITY;
        let mut bounded: Vec<(f32, usize)> = Vec::new();
        for (i, o) in self.objects.iter().enumerate() {
            match o.world_box_padded() {
                None => {
                    match o.intersect(ray, best) {
                        Some((t, _)) if t < best => { best = t; h += 1; }
                        _ => m += 1,
                    }
                }
                Some((lo, hi)) => {
                    if let Some(t0) = slab_t(ray.o, ray.d, lo, hi) {
                        bounded.push((t0, i));
                    }
                }
            }
        }
        bounded.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (t0, i) in bounded {
            if t0 > best {
                break;
            }
            match self.objects[i].intersect(ray, best) {
                Some((t, _)) if t < best => { best = t; h += 1; }
                _ => m += 1,
            }
        }
        (h, m)
    }

    pub fn intersect(&self, ray: &Ray) -> Option<Hit> {
        if COUNT_TESTS.load(std::sync::atomic::Ordering::Relaxed) {
            let (h, m) = self.test_counts(ray);
            TESTC.with(|c| {
                let v = c.get();
                c.set([v[0].wrapping_add(h), v[1].wrapping_add(m)]);
            });
        }
        if boxcount_on() {
            boxcount(self, ray);
        }
        let mut best: Option<Hit> = None;
        let mut best64: Option<(usize, f64, glam::DVec3)> = None;
        let mut t_max = f32::INFINITY;
        let mut groups: Vec<u32> = Vec::new();
        let spawn = SPAWN_PLANE.with(|s| s.get()).filter(|(_, o)| *o == ray.o).map(|(i, _)| i);
        for (i, obj) in self.objects.iter().enumerate() {
            if spawn == Some(i) {
                continue;
            }
            // Group 0 = not grouped: the role is kept but does nothing (as in Bryce).
            if let Some((g, role)) = obj.csg.filter(|(g, _)| *g != 0) {
                if matches!(obj.shape, Shape::Mesh(_)) && (mesh_walk() || (nest_contain() && self.csg_sub.iter().any(|(c, p, _)| *c == g || *p == g))) {
                    // A mesh is a surface: it shows where the group's other members leave it (inside
                    // some intersect member when there are any, outside every negative one).
                    if role != Role::Negative {
                        let mut o = ray.o;
                        let mut travelled = 0.0f32;
                        for _ in 0..16 {
                            let Some((t, n)) = obj.intersect(&Ray { o, d: ray.d }, t_max - travelled) else { break };
                            let p = o + ray.d * t;
                            let (mut any_int, mut in_int, mut in_neg) = (false, false, false);
                            for m in &self.objects {
                                match m.csg {
                                    Some((gg, Role::Intersect)) if gg == g && !matches!(m.shape, Shape::Mesh(_)) => { any_int = true; in_int |= m.contains(p); }
                                    Some((gg, Role::Negative)) if gg == g => in_neg |= m.contains(p),
                                    _ => {}
                                }
                            }
                            if (!any_int || in_int) && !in_neg {
                                t_max = travelled + t;
                                best = Some(Hit { t: t_max, n, obj: i, front: None, geo: None, back: false });
                                break;
                            }
                            travelled += t + 1e-4;
                            o = p + ray.d * 1e-4;
                        }
                    }
                    continue;
                }
                let g = self.csg_top(g);
                if !groups.contains(&g) {
                    groups.push(g);
                }
                continue;
            }
            TERRAIN_FRONT.with(|f| f.set(None));
            // Two hits closer together than single precision can tell (4e-6 of the distance) are ordered by
            // their distances worked from the double placements (see Xform::hi): Bryce's doubles do tell
            // them apart. REBORN_XFORM32 keeps the single-precision order.
            let slack = if t_max.is_finite() && !xform32() { t_max * 4e-6 } else { 0.0 };
            LAST64.with(|l| l.set(None));
            if let Some((t, n)) = obj.intersect(ray, t_max + slack) {
                if let Some(b) = best.as_ref().filter(|b| slack > 0.0 && (t - b.t).abs() <= slack) {
                    let bo = &self.objects[b.obj];
                    let first = match (obj.t64(ray), bo.t64(ray).filter(|_| bo.csg.is_none_or(|(g, _)| g == 0))) {
                        (Some(a), Some(c)) => a < c,
                        _ => t < b.t,
                    };
                    if !first {
                        continue;
                    }
                } else if t > t_max {
                    continue;
                }
                // Meshes return the smoothed normal on the viewer's side of the hit triangle (Mesh::intersect),
                // which at a silhouette can tilt away from the ray: such a hit is still a front hit.
                let front = if matches!(obj.shape, Shape::Terrain(_)) && !crate::envflag::flag("REBORN_SMOOTHFACING") {
                    TERRAIN_FRONT.with(|f| f.get())
                } else if matches!(obj.shape, Shape::Mesh(_)) && !crate::envflag::flag("REBORN_MESHSMOOTHFACE") {
                    Some(true)
                } else {
                    None
                };
                let back = front.map_or(n.dot(ray.d) > 0.0, |f| !f);
                // A ray leaving an opaque solid from inside does not see its inner faces (sulfurplanet:
                // the camera sits inside a large sphere and Bryce shows the planet and clouds beyond it;
                // kairock: inside a cube). REBORN_SEEINNER restores the faces.
                // Only a ray from the camera: a secondary ray that finds itself inside an opaque solid meets
                // its inner faces. gdb ray tree, lighttut's lantern, Render to Disk pixel (557, 129)
                // (workdata/disknorm.sh): the depth-6 ray leaving the glass cylinder's top cap at
                // (-1.95663354, 3.40698230, 3.65354459), already above Cone 1's base, hits the cone at
                // (-1.95599924, 3.42948355, 3.67907497), geometric normal (0.092944, 0.916811, 0.388355)
                // along the ray, colour 0.0494. REBORN_CULLALL culls for every ray as before.
                if !crate::envflag::flag("REBORN_SEEINNER") && back && obj.material.volume.is_none() && obj.material.transparency < 0.5
                    && (ray.o == self.camera.eye() || crate::envflag::flag("REBORN_CULLALL"))
                    && ENTERED.with(|e| e.get()) != Some(i)
                    && !ENTERED_FUZZY.with(|e| e.borrow().contains(&i))
                    // A terrain is a surface, not a solid: its faces stop a ray from either side. gdb ray
                    // tree, sulfurplanet pixel (60, 380): the sun shadow ray from the terrain hit (−1.964,
                    // 0.134, −9.435) is stopped by the same terrain at (−1.948, 0.134, −9.444) (T 0), a
                    // face that points along the ray. REBORN_TERRCULL skips such faces as before.
                    && (!matches!(obj.shape, Shape::Terrain(_)) || crate::envflag::flag("REBORN_TERRCULL"))
                    && (!matches!(obj.shape, Shape::Plane { .. }) || crate::envflag::flag("REBORN_PLANECULL"))
                {
                    continue;
                }
                t_max = t;
                // The hit triangle's flat normal, for terrains (upper side): shadow rays start at hit + 1e-4 G
                // on the light's side of it. Meshes the same, with the triangle's flat normal: gdb, duck's
                // Render to Disk pixel (291, 176) (workdata/disktreep.sh, ALL=1): the sun's ray starts at
                // (2.57414176, 4.64145836, -3.64628258) = hit (2.57411490, 4.64144629, -3.64618702) + 1e-4
                // (0.268557, 0.120702, -0.955672), the flat normal as wound, and goes free. (Tried before
                // the back-face bump rule it made duck worse.) REBORN_NOMESHGEO keeps the smoothed side.
                let geo = match &obj.shape {
                    Shape::Terrain(_) => front.and(TERRAIN_GEO.with(|f| f.get())),
                    Shape::Mesh(_) if !crate::envflag::flag("REBORN_NOMESHGEO") => Some(crate::mesh::LAST_GEO.with(|c| c.get())).filter(|g| *g != Vec3::ZERO),
                    _ => None,
                }
                .map(|g| match &obj.xform {
                    Some(x) => (x.to_local.transpose() * g).normalize(),
                    None => g,
                });
                let back = matches!(obj.shape, Shape::Mesh(_)) && crate::mesh::LAST_GEO.with(|c| c.get()).dot(match &obj.xform { Some(x) => x.to_local * ray.d, None => ray.d }) > 0.0;
                best = Some(Hit { t, n, obj: i, front, geo, back });
                best64 = LAST64.with(|l| l.get()).map(|(t64, n64)| (i, t64, n64));
            }
        }
        if !crate::envflag::flag("REBORN_NOCSG") {
            for g in groups {
                let interval = std::env::var("REBORN_CSGINTERVAL").ok();
                let plain = !nest_contain() || !self.csg_sub.iter().any(|(c, p, _)| *c == g || *p == g);
                let use_interval = match interval.as_deref() {
                    Some("off") => false,
                    Some("all") => plain,
                    // Groups with a negative or an intersect member are evaluated along the ray like the
                    // terrain ones (Bryce's all-hits evaluation); with point containment a sliver thinner
                    // than the test step is lost. gdb ray tree with shadow rays on arrangingobjectscompleted
                    // (workdata/disknorm.sh arrangingobjectscompleted 574 273): the sun's ray from the sand
                    // is stopped by the umbrella at (1.78040626, 1.45736411, 2.09648726), where it enters
                    // Cone 1 through its cap 0.0011 from the rim and leaves at once; ours found no hit.
                    // Groups of positive members only keep the old routine (with the interval evaluation
                    // calypsospacebase, syncrovelo and torusballet got slightly worse).
                    // REBORN_CSGINTERVAL=terrain restores the terrain-only rule.
                    Some("terrain") => plain && self.objects.iter().any(|o| matches!(o.shape, Shape::Terrain(_)) && o.csg.is_some_and(|(gg, _)| gg == g)),
                    // Groups of positive members are evaluated along the ray as well, as Bryce's group hit routine
                    // does for every group whatever its members' roles (0x54dc40: the members' crossing lists,
                    // docs/re-notes/terrain-boolean.md §3.1), so a union's inner faces stay hidden; except groups
                    // with a mesh member, which that evaluation does not take yet (thelight's lightning groups
                    // lose their shapes). Against the reference renders (pixels more than 16 off): rendertut 27
                    // -> 10, animatemat 51 -> 10, animatematcompleted 46 -> 8, materialscompleted 50 -> 47;
                    // syncrovelo 1 -> 2. REBORN_CSGINTERVAL=nonpos keeps positive-only groups on the containment
                    // routine.
                    Some("nonpos") => plain && self.objects.iter().any(|o| o.csg.is_some_and(|(gg, r)| gg == g && (matches!(o.shape, Shape::Terrain(_)) || r != Role::Positive))),
                    _ => plain && (self.objects.iter().any(|o| o.csg.is_some_and(|(gg, r)| gg == g && (matches!(o.shape, Shape::Terrain(_)) || r != Role::Positive)))
                        || !mesh_walk()
                        || !self.objects.iter().any(|o| o.csg.is_some_and(|(gg, _)| gg == g) && matches!(o.shape, Shape::Mesh(_)))),
                };
                let h = if use_interval { self.intersect_csg_interval(ray, g, t_max) } else { self.intersect_csg(ray, g, t_max) };
                if let Some(h) = h {
                    t_max = h.t;
                    best = Some(h);
                }
            }
        } else {
            for (i, obj) in self.objects.iter().enumerate().filter(|(_, o)| o.csg.is_some_and(|(g, r)| g != 0 && r != Role::Negative)) {
                if let Some((t, n)) = obj.intersect(ray, t_max) {
                    t_max = t;
                    best = Some(Hit { t, n, obj: i, front: None, geo: None, back: false });
                }
            }
        }
        HIT64.with(|h| {
            h.set(match (&best, best64) {
                (Some(b), Some((i, t64, n64))) if b.obj == i && b.t == t64 as f32 => ray64_of(ray).map(|(o, d)| (i, b.t, o + d * t64, n64, d)),
                _ => None,
            })
        });
        best
    }

    /// The outermost boolean group that group `g` is a member of (itself when it is not nested).
    fn csg_top(&self, g: u32) -> u32 {
        let mut g = g;
        for _ in 0..16 {
            match self.csg_sub.iter().find(|(c, _, _)| *c == g) {
                Some(&(_, p, _)) => g = p,
                None => break,
            }
        }
        g
    }

    /// Whether group `og` is `g` or nested somewhere inside it, and whether an odd number of negative roles
    /// lies on the way up (the member's faces then cut the solid the other way round).
    fn csg_within(&self, og: u32, g: u32) -> Option<bool> {
        let (mut x, mut neg) = (og, false);
        for _ in 0..16 {
            if x == g {
                return Some(neg);
            }
            let &(_, p, r) = self.csg_sub.iter().find(|(c, _, _)| *c == x)?;
            neg ^= r == Role::Negative;
            x = p;
        }
        None
    }

    /// Inside the boolean solid of group `g`: in some positive, in no negative, and in every
    /// intersect object.
    fn csg_inside(&self, g: u32, p: Vec3) -> bool {
        // Intersect members combine as a union: (∪ positives) ∩ (∪ intersects) − (∪ negatives).
        // eteggs' Group 2 (Terrain 1 positive, seven disjoint spheres intersect): Bryce's camera rays hit
        // the group on the terrain inside each sphere (gdb at 0x5e4865), which an "inside every
        // intersect member" rule would leave empty. REBORN_CSGALLINTERSECT keeps the old rule.
        let all = crate::envflag::flag("REBORN_CSGALLINTERSECT");
        let (mut pos, mut any_int, mut in_int) = (false, false, false);
        for o in &self.objects {
            match o.csg {
                Some((gg, Role::Positive)) if gg == g => pos |= o.contains(p),
                Some((gg, Role::Negative)) if gg == g && o.contains(p) => return false,
                Some((gg, Role::Intersect)) if gg == g => {
                    let c = o.contains(p);
                    if all && !c {
                        return false;
                    }
                    any_int = true;
                    in_int |= c;
                }
                _ => {}
            }
        }
        // Nested boolean groups are members with their own role.
        for &(c, par, role) in &self.csg_sub {
            if par != g {
                continue;
            }
            let inside = self.csg_inside(c, p);
            match role {
                Role::Positive => pos |= inside,
                Role::Negative => {
                    if inside {
                        return false;
                    }
                }
                Role::Intersect => {
                    if all && !inside {
                        return false;
                    }
                    any_int = true;
                    in_int |= inside;
                }
            }
        }
        pos && (all || !any_int || in_int)
    }

    /// Walk the ray across the group's member surfaces until it crosses the boolean solid's
    /// boundary.
    /// Every crossing of the ray's whole line with one boolean member, in the member's list order (Bryce's
    /// all-hits slot +0x150): by t, behind the origin included; a plane lists its surface first and its far
    /// side at 1e6 below second (0x585379).
    fn csg_crossings(&self, i: usize, ray: &Ray) -> Vec<(f32, Vec3)> {
        let o = &self.objects[i];
        if let Shape::Plane { y } = &o.shape {
            let (lo, ld, n) = match &o.xform {
                Some(x) => (x.to_local * (ray.o - x.origin), x.to_local * ray.d, (x.to_local.transpose() * Vec3::Y).normalize()),
                None => (ray.o, ray.d, Vec3::Y),
            };
            if ld.y.abs() < 1e-12 {
                return Vec::new();
            }
            // In the order along the ray, so that the first is the entry: a ray going up from below the
            // plane (a shadow ray out of a crack) enters at the far side and leaves through the surface.
            // gdb ray tree on eteggs's Render to Disk (workdata/disknorm.sh eteggs 400 500): the sun's
            // shadow ray from the crack wall at (0.13997984, -0.66706653, -2.21699125) is stopped by the
            // terrain at (0.30156967, -0.47101674, -2.61990452) (T 0), our terrain crossing at 0.4763
            // along it; with the surface listed first whatever the direction the plane had no span there
            // and the ray went free, lighting the wall. REBORN_PLANECROSSORDER keeps the old order.
            let (a, b) = (((*y - lo.y) / ld.y, n), ((*y - 1.0e6 - lo.y) / ld.y, -n));
            // The far side is not seen (its visible byte is 0, 0x585762). Real duck grouped with its water
            // (real/rgrpos, rgt3): the water is as dark as without the group; ours met the far side.
            // REBORN_CSGPLANEFAR: seen, as before.
            if !crate::envflag::flag("REBORN_CSGPLANEFAR") {
                CSG_UNSEEN.with(|c| c.borrow_mut().push((i, b.0)));
            }
            return if a.0 <= b.0 || crate::envflag::flag("REBORN_PLANECROSSORDER") { vec![a, b] } else { vec![b, a] };
        }
        // A terrain lists all its crossings in one pass: the stepping walk below needs 2e-4 between two
        // crossings and lost one of a close pair. gdb, eteggs' Render to Disk pixel (232, 334)
        // (workdata/diskcsg.sh: the terrain's hit list after 0x5543d0): the sun's ray from the sand under
        // the glass terrain, from (0.300710, 0.001077, 4.157199) along (0.339243, 0.411588, -0.845878),
        // crosses Terrain 1 nine times: 1.393502 1.658769 1.923322 1.982028 1.982118 2.040297 2.090177
        // 2.096615 2.154330, so it is inside from 2.154 on and is stopped by the group's sphere face at
        // (1.13338798, 1.01132799, 2.08097318), t 2.4545 (T 0, sand (0.5449, 0.4922, 0.3838)). Ours listed
        // eight (1.9820285 once), had the ray outside there and let it pass: (0.6772, 0.6117, 0.4367).
        // REBORN_CSGTERRWALK keeps the stepping walk.
        if let (Shape::Terrain(t), true) = (&o.shape, !crate::envflag::flag("REBORN_CSGTERRWALK")) {
            UNSEEN.with(|u| u.borrow_mut().clear());
            let hits: Vec<(f32, Vec3, Vec3)> = match &o.xform {
                Some(x) => {
                    let tt = x.to_local.transpose();
                    let tl64 = x.to_local.as_dmat3();
                    let r64 = ray64_of(ray).map(|(ro, rd)| (tl64 * (ro - x.origin.as_dvec3()), tl64 * rd));
                    t.all_hits64(&Ray { o: x.to_local * (ray.o - x.origin), d: x.to_local * ray.d }, r64).into_iter().map(|(t, n, g)| (t, (tt * n).normalize(), (tt * g).normalize())).collect()
                }
                None => t.all_hits(ray),
            };
            CSG_GEO.with(|c| c.borrow_mut().extend(hits.iter().map(|h| (i, h.0, h.2))));
            CSG_UNSEEN.with(|c| c.borrow_mut().extend(UNSEEN.with(|u| std::mem::take(&mut *u.borrow_mut())).into_iter().map(|t| (i, t))));
            if crate::envflag::flag("REBORN_CSGDEBUG") { eprintln!("  terr hits {:?}", hits); }
            return hits.into_iter().map(|(t, n, _)| (t, n)).collect();
        }
        // Cylinders and cones list all their crossings in one pass too: the walk below re-intersects 1e-4
        // past each crossing and steps over a second one closer than that. gdb ray tree, arsaved's Render
        // to Disk pixel (553, 285) (real/dtree_any.sh): the sun's ray from the sand at (1.5104984263038816,
        // 1.291840688355551, 1.9039350559102166) clips the rim of the umbrella's Cone 1 (Cone 2 cut from
        // it), entering its base at t 0.396397 and leaving its side at 0.396469, and is stopped at the
        // base, (1.8528534220232626, 1.4899647925644697, 1.9297178766231395) (T 0); ours listed the entry
        // alone, left the cone out of the group and lit the sand. REBORN_CSGPRIMWALK keeps the walk.
        if let (Shape::Cylinder | Shape::Cone, Some(x), false) = (&o.shape, &o.xform, crate::envflag::flag("REBORN_CSGPRIMWALK")) {
            let cone = matches!(o.shape, Shape::Cone);
            let (lo, ld, tl) = match x.hi.filter(|_| !xform32()) {
                Some((tl, org)) => {
                    let (ro, rd) = ray64_of(ray).unwrap_or((ray.o.as_dvec3(), ray.d.as_dvec3()));
                    (tl * (ro - org), tl * rd, tl)
                }
                None => {
                    let tl = x.to_local.as_dmat3();
                    (tl * (ray.o - x.origin).as_dvec3(), tl * ray.d.as_dvec3(), tl)
                }
            };
            let tt = tl.transpose();
            return cyl_cone_all64(lo, ld, cone).into_iter().map(|(t, n)| (t as f32, (tt * n).normalize().as_vec3())).collect();
        }
        if let (Shape::Mesh(m), false) = (&o.shape, mesh_walk()) {
            if !m.verts64.is_empty() {
                let (lo, ld, tl) = match &o.xform {
                    Some(x) => match x.hi.filter(|_| !xform32()) {
                        Some((tl, org)) => {
                            let (ro, rd) = ray64_of(ray).unwrap_or((ray.o.as_dvec3(), ray.d.as_dvec3()));
                            (tl * (ro - org), tl * rd, tl)
                        }
                        None => {
                            let tl = x.to_local.as_dmat3();
                            (tl * (ray.o - x.origin).as_dvec3(), tl * ray.d.as_dvec3(), tl)
                        }
                    },
                    None => (ray.o.as_dvec3(), ray.d.as_dvec3(), glam::DMat3::IDENTITY),
                };
                let tt = tl.transpose();
                let world = |n: Vec3| (tt * n.as_dvec3()).normalize().as_vec3();
                let hits = m.all_hits64(lo, ld);
                CSG_GEO.with(|c| c.borrow_mut().extend(hits.iter().filter(|h| h.2 != Vec3::ZERO).map(|h| (i, h.0 as f32, world(h.2)))));
                // A mesh that is not solid: 1e-5 past each crossing an unseen one (0x5bc80f, its visible
                // byte 0, its normal 0), so that a surface crossed once is a thin sheet of the group.
                // Real duck, all of it Positive in one group (real/rgrpos, gt1-gt3, gi1, gi3): the whole
                // skull; without, the skull went wherever a ray crosses it once. thelight's lightning is
                // solid (0x12000048). REBORN_CSGNOSHEET: without.
                if m.sheet && !crate::envflag::flag("REBORN_CSGNOSHEET") {
                    let mut out = Vec::new();
                    for (t, n, _) in hits {
                        let a = t as f32;
                        // At least the next number, or the unseen one would hide the seen one.
                        let b = ((t + 1e-5) as f32).max(a.next_up());
                        out.push((a, world(n)));
                        out.push((b, Vec3::ZERO));
                        CSG_UNSEEN.with(|c| c.borrow_mut().push((i, b)));
                    }
                    out.sort_by(|a, b| a.0.total_cmp(&b.0));
                    return out;
                }
                return hits.into_iter().map(|(t, n, _)| (t as f32, world(n))).collect();
            }
        }
        let step = 1e-4 / ray.d.length().max(1e-9);
        // Both walks start a little beyond the origin on the other side, so that a crossing within the
        // intersection routine's own minimum distance of the origin (a shadow ray starts 1e-4 off the
        // surface it left) is always listed, on its proper side. REBORN_CSGWALK0 starts both at the origin.
        let lead = if crate::envflag::flag("REBORN_CSGWALK0") { 0.0 } else { 4.0 * step };
        let walk = |dir: Vec3| {
            let mut out: Vec<(f32, Vec3)> = Vec::new();
            let start = ray.o - dir * lead;
            let mut acc = 0.0f32;
            for _ in 0..64 {
                match o.intersect(&Ray { o: start + dir * acc, d: dir }, f32::INFINITY) {
                    Some((t, n)) => {
                        // A crossing at the origin itself (a ray that starts on the member's surface) is
                        // taken by both walks within a small band and merged below, so that rounding can
                        // neither drop nor double it.
                        if acc + t - lead > -0.25 * step || lead == 0.0 {
                            out.push((acc + t - lead, n));
                        }
                        acc += t + step;
                    }
                    None => break,
                }
            }
            out
        };
        let mut all: Vec<(f32, Vec3)> = walk(-ray.d).into_iter().rev().map(|(t, n)| (-t, n)).collect();
        all.extend(walk(ray.d));
        all.dedup_by(|b, a| (b.0 - a.0).abs() < step * 0.5);
        all
    }

    /// Bryce's boolean evaluation for one group (0x54eb80, 0x5ee390, 0x5ee150; docs/re-notes/terrain-boolean.md):
    /// each member lists its crossings of the line, the k-th being an entry (k even) or an exit (k odd); a
    /// member with fewer than two is left out; each role's entries are unioned with a depth count; the
    /// positive spans are cut to the intersect members' and then by the negative members', whose crossings
    /// inside become the new faces (normals as the member has them; the material of the positive member
    /// when the negative has object flag 0x80). There is no point-containment test, so a terrain, a sheet
    /// with an open base, carves only between its first and second (third and fourth, ..) crossing. gdb on
    /// eteggs: the ray over a plateau cell crosses the flipped Terrain 2 once and meets the plane; the ray of
    /// grid pixel (157, 187) crosses it three times and its first hit is the crack wall (0.510, -0.814,
    /// -2.048), reported with the plane as material owner. Used for groups with a terrain member;
    /// REBORN_CSGINTERVAL=all|off widens or disables it.
    fn intersect_csg_interval(&self, ray: &Ray, g: u32, t_max: f32) -> Option<Hit> {
        CSG_GEO.with(|c| c.borrow_mut().clear());
        CSG_UNSEEN.with(|c| c.borrow_mut().clear());
        let pos = self.csg_eval(ray, g)?;
        let tmin = 1e-4 / ray.d.length().max(1e-9);
        if crate::envflag::flag("REBORN_CSGDEBUG") {
            for e in &pos {
                eprintln!("  csg {g:#x}: t {:.5} k {} owner {} n {:?}", e.t, e.k, self.objects[e.owner].name, e.n);
            }
        }
        // A crossing without the visible byte (hit+0xe0, 0x54df24) is passed by.
        let seen = |e: &CsgE| CSG_UNSEEN.with(|c| !c.borrow().iter().any(|u| u.0 == e.src && u.1 == e.t));
        pos.iter().find(|e| e.t > tmin && e.t < t_max && seen(e)).map(|e| self.csg_hit(ray, e))
    }

    /// One group's evaluated crossing list (all of the line, by t). A group inside it with a role takes part
    /// as one member whose crossings are its own evaluated list (Bryce's group all-hits slot +0x150 =
    /// 0x54eb80 called on the member like any other; list position = entry/exit parity). gdb ray tree,
    /// citydesertdusklanding pixel (261, 219) (real/dtree_any.sh): the ray refracted into a dome at
    /// (21.417168, 2.968104, 24.017768) goes on to the ground at (27.240534, 0.03125, 18.888907), passing
    /// the switched-off Square Light 5 (a pad inside the dome, in the building group within the dome group).
    /// Ours took nested groups by point containment, found the point behind the origin outside the dome and
    /// met the pad 0.0003 on. REBORN_CSGNESTCONTAIN keeps the containment routine for them.
    fn csg_eval(&self, ray: &Ray, g: u32) -> Option<Vec<CsgE>> {
        type E = CsgE;
        let mut w: [Vec<E>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        // A member's crossings join its role's list by t; then the union by depth count: an entry inside
        // another member of the role and an exit that leaves only one of them are dropped.
        let add = |v: &mut Vec<E>, es: Vec<E>| {
            for e in es {
                let at = v.iter().position(|x| x.t >= e.t).unwrap_or(v.len());
                v.insert(at, e);
            }
            let mut depth: u32 = 0;
            for e in v.iter_mut() {
                if e.k & 1 == 1 {
                    if depth > 1 {
                        e.removed = true;
                    }
                    depth = depth.wrapping_sub(1);
                } else {
                    if depth > 0 {
                        e.removed = true;
                    }
                    depth = depth.wrapping_add(1);
                }
            }
            v.retain(|e| !e.removed);
        };
        let mut present = [false; 3];
        let mut any_pos = false;
        for (i, o) in self.objects.iter().enumerate() {
            let Some((gg, role)) = o.csg else { continue };
            if gg != g || (matches!(o.shape, Shape::Mesh(_)) && mesh_walk()) {
                continue;
            }
            let r = match role {
                Role::Positive => 0usize,
                Role::Negative => 1,
                Role::Intersect => 2,
            };
            present[r] = true;
            let hits = self.csg_crossings(i, ray);
            if crate::envflag::flag("REBORN_CSGDEBUG") {
                eprintln!("csg member {i} {} role {r} crossings {:?}", o.name, hits.iter().map(|h| h.0).collect::<Vec<_>>());
            }
            any_pos |= r == 0 && !hits.is_empty();
            if hits.len() <= 1 {
                continue;
            }
            let es: Vec<E> = hits.into_iter().enumerate().map(|(k, (t, n))| E { t, k: k as u32, removed: false, n, owner: i, pos: i, flag80: o.material.cut_owner_positive, role: r as u8, src: i }).collect();
            add(&mut w[r], es);
        }
        if !nest_contain() {
            for &(c, _, role) in self.csg_sub.iter().filter(|(_, p, _)| *p == g) {
                let r = match role {
                    Role::Positive => 0usize,
                    Role::Negative => 1,
                    Role::Intersect => 2,
                };
                present[r] = true;
                let Some(sub) = self.csg_eval(ray, c) else { continue };
                any_pos |= r == 0 && !sub.is_empty();
                if sub.len() <= 1 {
                    continue;
                }
                let es: Vec<E> = sub.into_iter().enumerate().map(|(k, e)| E { k: k as u32, removed: false, role: r as u8, ..e }).collect();
                add(&mut w[r], es);
            }
        }
        if !any_pos || w[0].is_empty() {
            return None;
        }
        let merge = |pos: &[E], other: &[E]| {
            let mut v: Vec<E> = pos.to_vec();
            for e in other {
                let at = v.iter().position(|x| x.t >= e.t).unwrap_or(v.len());
                v.insert(at, *e);
            }
            v
        };
        let mut pos = std::mem::take(&mut w[0]);
        if !w[2].is_empty() || present[2] {
            let mut v = merge(&pos, &w[2]);
            let (mut in_int, mut in_pos, mut pos_obj) = (false, false, 0usize);
            for e in v.iter_mut() {
                let exit = e.k & 1 == 1;
                if e.role == 2 {
                    if in_pos {
                        e.role = 0;
                        e.pos = pos_obj;
                    } else {
                        e.removed = true;
                    }
                    in_int = !exit;
                } else {
                    if !in_int {
                        e.removed = true;
                    }
                    if !exit {
                        pos_obj = e.pos;
                    }
                    in_pos = !exit;
                }
            }
            v.retain(|e| !e.removed);
            pos = v;
        }
        if !w[1].is_empty() || present[1] {
            let mut v = merge(&pos, &w[1]);
            let (mut in_neg, mut in_pos, mut pos_obj) = (false, false, 0usize);
            for e in v.iter_mut() {
                let exit = e.k & 1 == 1;
                if e.role == 1 {
                    if in_pos {
                        e.k = if exit { 0 } else { 1 };
                        e.role = 0;
                        e.pos = pos_obj;
                        if e.flag80 {
                            e.owner = pos_obj;
                        }
                    } else {
                        e.removed = true;
                    }
                    in_neg = !exit;
                } else {
                    if in_neg {
                        e.removed = true;
                    }
                    if !exit {
                        pos_obj = e.pos;
                    }
                    in_pos = !exit;
                }
            }
            v.retain(|e| !e.removed);
            pos = v;
        }
        Some(pos)
    }

    fn csg_hit(&self, ray: &Ray, e: &CsgE) -> Hit {
        {
            // A face that is a terrain's surface carries the hit triangle's flat normal, like a plain
            // terrain hit, so that shadow rays start on its side (hit + 1e-4 G toward the light). gdb ray
            // tree on eteggs (workdata/disknorm.sh eteggs 258 310): the green shard (Terrain 1 cut by
            // spheres), geometric normal (0.371542, 0.352769, -0.858784), shading (-0.014104, 0.368260,
            // -0.929616); its sun ray starts at (-0.50054087, 1.27186547, 0.16417546), hit + 1e-4 G, and is
            // stopped by the group's own sphere face at (-0.23303282, 1.59642115, -0.50283768). Started
            // along the shading normal ours began on the other side of the sheet and went free.
            // REBORN_CSGNOGEO leaves the flat normal out.
            let mut geo = None;
            // The crossing's own triangle, where the terrain listed its crossings in one pass, and with it
            // the face's side: Bryce's tracer takes front or back from the geometric normal (ctx+0x150).
            // gdb, eteggs' Render to Disk pixel (530, 621) (workdata/disknorm.sh): the crack wall (Terrain
            // 2, negative) at (-0.78380760, -0.12858997, -5.19677157), ray (0.57850875, -0.54196226,
            // 0.60959374): geometric normal (-0.818827, -0.289966, 0.495421), facing the ray (-0.0145), the
            // shading normal at return (-0.904027, -0.250651, 0.346278); no shadow ray is cast (the sun is
            // behind it) and the pixel is (0.0353, 0.0249, 0.0239). Ours took the side from the smoothed
            // normal (-0.786, -0.295, 0.544), 0.037 away from the ray, turned it, bumped it to (0.904,
            // 0.251, -0.347) and lit the wall: (0.1096, 0.0862, 0.0673). REBORN_CSGNOFRONT: side from the
            // smoothed normal.
            // Looked up under the member that made the crossing: a negative terrain's face inside a
            // positive member is renamed to that member (pos), and the lookup by pos missed it. gdb ray
            // tree, eteggs' Render to Disk pixel (432, 348) (real/dtree_egn.sh): the crack wall (Terrain 2
            // cut from the ground plane) at (3.72352226075129, -0.11485453109377541, 2.2117591308761018),
            // geometric normal (-0.11659326, -0.53508848, -0.83671162) facing the ray, comes back dark
            // (0.0943, 0.0640, 0.0508); ours took the side from the smoothed normal (0.261, -0.683, 0.682),
            // facing away, turned it up and lit the wall (0.376, 0.312, 0.222). REBORN_CSGGEOBYPOS: by pos.
            let src = if crate::envflag::flag("REBORN_CSGGEOBYPOS") { e.pos } else { e.src };
            let exact = CSG_GEO.with(|c| c.borrow().iter().find(|g| g.0 == src && g.1 == e.t).map(|g| g.2));
            // A mesh's face as the same mesh has it without a group: its normal is on the viewer's side.
            // Real duck in a group (real/rgt2): the faces seen nearly edge-on are lit. REBORN_CSGNOMESHGEO:
            // the side by the smoothed normal, as before.
            if let (Shape::Mesh(_), Some(g), false) = (&self.objects[src].shape, exact, crate::envflag::flag("REBORN_CSGNOMESHGEO")) {
                return Hit { t: e.t, n: e.n, obj: e.owner, front: Some(true), geo: Some(g), back: g.dot(ray.d) > 0.0 };
            }
            if crate::envflag::flag("REBORN_CSGDEBUG") { eprintln!("  csg geo src {src} t {} exact {exact:?} have {:?}", e.t, CSG_GEO.with(|c| c.borrow().clone())); }
            let front = exact.filter(|_| !crate::envflag::flag("REBORN_CSGNOFRONT") && !crate::envflag::flag("REBORN_CSGNOGEO")).map(|g| g.dot(ray.d) < 0.0);
            if exact.is_some() && !crate::envflag::flag("REBORN_CSGNOGEO") {
                geo = exact;
            } else if matches!(self.objects[e.pos].shape, Shape::Terrain(_)) && !crate::envflag::flag("REBORN_CSGNOGEO") {
                let o = &self.objects[e.pos];
                TERRAIN_GEO.with(|f| f.set(None));
                if o.intersect(&Ray { o: ray.o + ray.d * (e.t - 1e-3), d: ray.d }, 4e-3).is_some() {
                    geo = TERRAIN_GEO.with(|f| f.get()).map(|g| match &o.xform {
                        Some(x) => (x.to_local.transpose() * g).normalize(),
                        None => g,
                    });
                }
            }
            // A closed negative member's face is seen from inside that member: its outward normal points
            // away from the viewer, and the hit is a front face of what remains, so the normal is turned
            // (terrains, open sheets, keep theirs). REBORN_CSGMEMBERN keeps the member's normal.
            let n = if self.objects[e.pos].csg.is_some_and(|(_, r)| r == Role::Negative) && !matches!(self.objects[e.pos].shape, Shape::Terrain(_) | Shape::Plane { .. }) && !crate::envflag::flag("REBORN_CSGMEMBERN") { -e.n } else { e.n };
            Hit { t: e.t, n, obj: e.owner, front, geo, back: false }
        }
    }

    fn intersect_csg(&self, ray: &Ray, g: u32, t_max: f32) -> Option<Hit> {
        let len = ray.d.length().max(1e-9);
        let eps = 1e-3 / len;
        let mut t0 = 0.0f32;
        for _ in 0..48 {
            let start = Ray { o: ray.o + ray.d * t0, d: ray.d };
            let mut near: Option<(f32, Vec3, usize)> = None;
            for (i, o) in self.objects.iter().enumerate() {
                if o.csg.is_some_and(|(gg, _)| gg == g || self.csg_within(gg, g).is_some()) {
                    if let Some((t, n)) = o.intersect(&start, near.map_or(t_max - t0, |h| h.0)) {
                        near = Some((t, n, i));
                    }
                }
            }
            let (t, n, i) = near?;
            let th = t0 + t;
            if th >= t_max {
                return None;
            }
            let p_in = self.csg_inside(g, ray.o + ray.d * (th - eps));
            let p_out = self.csg_inside(g, ray.o + ray.d * (th + eps));
            if crate::envflag::flag("REBORN_CSGDEBUG") {
                eprintln!("  csg {g:#x}: member {i} {} t {th:.5} n {n:.3} before {p_in} after {p_out}", self.objects[i].name);
            }
            if p_in != p_out {
                // Cut faces of negative objects face the other way.
                let n = if self.objects[i].csg.is_some_and(|(gg, r)| (r == Role::Negative) ^ self.csg_within(gg, g).unwrap_or(false)) { -n } else { n };
                return Some(Hit { t: th, n, obj: i, front: None, geo: None, back: false });
            }
            t0 = th + eps;
        }
        None
    }
}

/// Set while a render keeps its counts for the Render Report: `Scene::intersect` then adds the
/// object tests Bryce would make (`Scene::test_counts`) to this thread's `TESTC`.
pub static COUNT_TESTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

thread_local! {
    /// Object tests of the pixel being traced on this thread: hits, misses.
    pub static TESTC: std::cell::Cell<[u32; 2]> = const { std::cell::Cell::new([0; 2]) };
}

/// REBORN_BOXCOUNT (measuring tool): per sphere, the rays that meet its own (oriented) box and
/// its world-aligned box, summed over a render and printed by `render`.
pub static BOXCOUNT: [std::sync::atomic::AtomicU64; 5] = [const { std::sync::atomic::AtomicU64::new(0) }; 5];

fn boxcount_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::envflag::flag("REBORN_BOXCOUNT"))
}

fn slab(o: Vec3, d: Vec3, lo: Vec3, hi: Vec3) -> bool {
    let (mut t0, mut t1) = (0.0f32, f32::INFINITY);
    for k in 0..3 {
        if d[k].abs() < 1e-12 {
            if o[k] < lo[k] || o[k] > hi[k] {
                return false;
            }
            continue;
        }
        let (a, b) = ((lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    t0 <= t1
}

fn slab_t(o: Vec3, d: Vec3, lo: Vec3, hi: Vec3) -> Option<f32> {
    let (mut t0, mut t1) = (0.0f32, f32::INFINITY);
    for k in 0..3 {
        if d[k].abs() < 1e-12 {
            if o[k] < lo[k] || o[k] > hi[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    (t0 <= t1).then_some(t0)
}

fn boxcount(scene: &Scene, ray: &Ray) {
    use std::sync::atomic::Ordering::Relaxed;
    BOXCOUNT[0].fetch_add(1, Relaxed);
    let (h, m) = scene.test_counts(ray);
    BOXCOUNT[3].fetch_add(h as u64, Relaxed);
    BOXCOUNT[4].fetch_add(m as u64, Relaxed);
    for obj in &scene.objects {
        let Shape::Sphere { center, radius } = obj.shape else { continue };
        let Some(x) = &obj.xform else { continue };
        let pad: f32 = std::env::var("REBORN_BOXPAD").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
        let (lo, hi) = (center - Vec3::splat(radius * pad), center + Vec3::splat(radius * pad));
        let lr = (x.to_local * (ray.o - x.origin), x.to_local * ray.d);
        if slab(lr.0, lr.1, lo, hi) {
            BOXCOUNT[1].fetch_add(1, Relaxed);
        }
        let from = x.to_local.inverse();
        let mut wl = Vec3::splat(f32::INFINITY);
        let mut wh = Vec3::splat(f32::NEG_INFINITY);
        for c in 0..8 {
            let q = Vec3::new(if c & 1 != 0 { hi.x } else { lo.x }, if c & 2 != 0 { hi.y } else { lo.y }, if c & 4 != 0 { hi.z } else { lo.z });
            let w = from * q + x.origin;
            wl = wl.min(w);
            wh = wh.max(w);
        }
        let g = scene.objects.iter().filter(|o| !matches!(o.shape, Shape::Sphere { .. })).filter_map(|o| o.intersect(ray, f32::INFINITY)).map(|h| h.0).fold(f32::INFINITY, f32::min);
        if slab_t(ray.o, ray.d, wl, wh).is_some_and(|t0| t0 <= g) {
            BOXCOUNT[2].fetch_add(1, Relaxed);
        }
    }
}

/// Whether a render pose differs from the record only by rounding: each axis within 1e-5 of its own
/// length, the origin within 1e-6 of its distance from the world origin (at least 1).
fn pose_rounding(v: &Option<Xform>, r: &Option<Xform>) -> bool {
    let (Some(v), Some(r)) = (v, r) else { return false };
    let cols_close = (0..3).all(|k| (r.to_local.col(k) - v.to_local.col(k)).length() <= 1e-5 * v.to_local.col(k).length());
    cols_close && (r.origin - v.origin).length() <= 1e-6 * v.origin.length().max(1.0)
}

#[cfg(test)]
mod terrain_side_tests {
    use super::*;

    fn slab(faces: u8) -> TerrainShape {
        let field = HeightField { res: 16, h: vec![0.5; 256] };
        let mut t = TerrainShape::new(field, Vec3::splat(-0.5), Vec3::ONE);
        t.faces = faces;
        t.clip = (-1e-5, 1.00001);
        t
    }

    fn ray(o: Vec3, d: Vec3) -> Ray {
        Ray { o, d }
    }

    #[test]
    fn solid_has_walls_and_a_floor() {
        // From the side, under the surface: nothing to meet but the wall.
        let side = ray(Vec3::new(-2.0, -0.25, 0.01), Vec3::X);
        assert!(slab(0).intersect(&side, 1e9).is_none());
        let (t, n) = slab(0x3f).intersect(&side, 1e9).unwrap();
        assert!((t - 1.5).abs() < 0.05 && n == -Vec3::X, "{t} {n}");
        // Over it: past.
        assert!(slab(0x3f).intersect(&ray(Vec3::new(-2.0, 0.25, 0.01), Vec3::X), 1e9).is_none());
        // From below the floor, not the surface's underside.
        let (t, n) = slab(0x3f).intersect(&ray(Vec3::new(0.01, -2.0, 0.02), Vec3::Y), 1e9).unwrap();
        assert!((t - 1.5).abs() < 1e-3 && n == -Vec3::Y, "{t} {n}");
        // From above the surface is first.
        let (t, _) = slab(0x3f).intersect(&ray(Vec3::new(0.01, 2.0, 0.02), -Vec3::Y), 1e9).unwrap();
        assert!((t - 2.0).abs() < 1e-3, "{t}");
    }

    #[test]
    fn a_boolean_s_sides_are_listed() {
        let mut t = slab(0);
        t.made = 0x3f;
        let r = ray(Vec3::new(-2.0, -0.25, 0.01), Vec3::X);
        assert_eq!(t.all_hits64(&r, None).len(), 2);
        assert!(t.intersect(&r, 1e9).is_none());
    }
}
