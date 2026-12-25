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
    Bryce { tex: Arc<crate::btexture::Texture>, perm: Arc<crate::bnoise::Perm>, fallback: Vec3, space: TexSpace },
    /// Picture texture (CPictTexture): image sampled at the placed (u, v).
    Picture { pict: Arc<crate::picture::PictTexture>, space: TexSpace },
}

/// Affine map from a world-space hit point into a texture's evaluation space.
#[derive(Clone, Copy, Debug)]
pub struct TexSpace {
    pub a: glam::DMat3,
    pub b: glam::DVec3,
    /// World Top style mappings flatten to (x, z, 1).
    pub flat: bool,
    /// Parametric mapping: surface (u, v) of this primitive, from the world point via `to_local`.
    pub param: Option<(ParamShape, glam::DMat3, glam::DVec3)>,
    /// Object Top (mode 9) and Object Front (mode 10): to_local, origin, local bounds,
    /// threshold, and whether it is the front variant.
    pub top: Option<(glam::DMat3, glam::DVec3, glam::DVec3, glam::DVec3, f64, bool)>,
    /// Modes 7 (sphere map of the hit normal) and 8 (noise of the object-local point): mode, world ->
    /// Bryce-local (our local × 2), object origin.
    pub special: Option<(u8, glam::DMat3, glam::DVec3)>,
}

thread_local! {
    /// The length of the ray whose hit is being bumped (ctx +0x58).
    pub static BUMP_DIST: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    /// The hit normal the mapping routine sees (hit+0x30), set by the tracer before a material is evaluated.
    pub static MAP_NORMAL: std::cell::Cell<Vec3> = const { std::cell::Cell::new(Vec3::Y) };
    /// The last exact bump's offset (the vector subtracted from the normal before normalising) in
    /// doubles, for rays in the precision lane (see render's reflected ray).
    pub static BUMP64: std::cell::Cell<Option<glam::DVec3>> = const { std::cell::Cell::new(None) };
    /// The hit point in doubles when the ray is in the precision lane; texture spaces map it in place of
    /// its f32 rounding (only while it rounds to the point asked for).
    pub static P64: std::cell::Cell<Option<glam::DVec3>> = const { std::cell::Cell::new(None) };
    /// The placement (to_local, origin) in doubles for the next `place_textures`, set by the importer.
    pub static PLACE64: std::cell::Cell<Option<(glam::DMat3, glam::DVec3)>> = const { std::cell::Cell::new(None) };
}

/// Primitive kinds for parametric (u, v). Local points are in Bryce's [-1, 1] cube.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParamShape {
    Sphere,
    Cube,
    Cylinder,
    /// Cones: u as the sphere's (gdb at the picture evaluator 0x5c77f0, arrangingobjectscompleted's
    /// umbrella: Bryce's u is atan2(z, x)/2π wrapped, v the height (y + 1)/2, three hits exact).
    Cone,
    Plane,
    /// The bottom of a cone light: the angle round its axis and the distance from it (0x539d8d..
    /// 0x539e0f).
    ConeLight,
    /// That of a square light, x and z across it (0x54359a..0x5435c4, 0x58a7c5..0x58a7ea).
    SquareLight,
    Other,
}

impl ParamShape {
    /// Local dP/du, dP/dv matching `uv` (cube: Bryce's −z face has (1,0,0), (0,1,0); the other faces
    /// follow our provisional axes). Zero for shapes not decoded yet.
    pub fn tangents(self, p: glam::DVec3) -> (glam::DVec3, glam::DVec3) {
        use glam::DVec3 as V;
        match self {
            ParamShape::Cube => {
                let a = p.abs();
                if a.x >= a.y && a.x >= a.z { (V::Z, V::Y) } else if a.y >= a.z { (V::X, V::Z) } else { (V::X, V::Y) }
            }
            // dP/du = (−z, 0, x) normalised, dP/dv = +y (gdb, earth).
            ParamShape::Sphere => (V::new(-p.z, 0.0, p.x).normalize_or_zero(), V::Y),
            _ => (V::ZERO, V::ZERO),
        }
    }

    /// Surface parameters. Conventions are provisional (checked against reference renders only).
    pub fn uv(self, p: glam::DVec3) -> (f64, f64) {
        use std::f64::consts::PI;
        let azim = || p.x.atan2(p.z) / (2.0 * PI) + 0.5;
        match self {
            ParamShape::ConeLight => ((p.z.atan2(p.x) / (2.0 * PI)).rem_euclid(1.0), p.x.hypot(p.z)),
            ParamShape::SquareLight => (p.x + 0.5, p.z + 0.5),
            // gdb, earth: u = atan2(z, x)/2π (wrapped), v = 1 − acos(y)/π on the unit local sphere.
            ParamShape::Sphere if !crate::envflag::flag("REBORN_OLDSPHEREUV") => {
                ((p.z.atan2(p.x) / (2.0 * PI)).rem_euclid(1.0), 1.0 - (p.y / p.length().max(1e-12)).clamp(-1.0, 1.0).acos() / PI)
            }
            ParamShape::Sphere => (azim(), (p.y / p.length().max(1e-12)).clamp(-1.0, 1.0).acos() / PI),
            // Its caps have no surface parameters either, (u, v) = (0, 0), as the cone's base. gdb texture
            // calls (workdata/disktex.sh citydesertdusklanding 244 276): Cylinder 14's end cap, hit at
            // (21.157227, 0.339921, 25.535685) with normal (1, 0, 0), is looked up at (0, 0) where ours had
            // (0.1204, 0) from the azimuth of a point near the axis, and its ambience channel there gave 1
            // instead of Bryce's 0 (that node 0.0737 0.2365 0.1827 in Bryce, ours one ambient colour more).
            // REBORN_CYLCAPUV keeps the azimuth on the caps.
            ParamShape::Cylinder if p.y.abs() >= 1.0 - 1e-5 && !crate::envflag::flag("REBORN_CYLCAPUV") => (0.0, 0.0),
            // The side's u is the cone's, atan2(z, x) / 2 pi wrapped (the same texture calls: Cylinder 14 at
            // (20.998562, 0.431144, 25.683636), normal (0, -0.450725, 0.892663), is looked up at (0.574417,
            // 0.039666); ours had (0.175583, 0.039665), 0.75 minus that). REBORN_OLDCYLUV keeps the old azimuth.
            ParamShape::Cylinder if !crate::envflag::flag("REBORN_OLDCYLUV") => ((p.z.atan2(p.x) / (2.0 * PI)).rem_euclid(1.0), (p.y + 1.0) * 0.5),
            ParamShape::Cylinder => (azim(), (p.y + 1.0) * 0.5),
            // The cone's base cap has no surface parameters: (u, v) = (0, 0). gdb at the picture lookup
            // (workdata/pictprobe.sh arrangingobjectscompleted "1.5395 1.7465 1.1898 0.02"): on the
            // umbrella's underside (the cap, normal (-0.1677, -0.9513, -0.2588)) the lookup's arguments are
            // (0, 0), on its side (1.95138, 0.05628); the cap is the picture's corner colour, red (disk-path
            // sample (0.1, 0, 0) in shadow), where ours carried the side's (u, 0) on and got white.
            // REBORN_CONECAPUV keeps that.
            ParamShape::Cone if p.y <= -1.0 + 1e-5 && !crate::envflag::flag("REBORN_OLDCONEUV") && !crate::envflag::flag("REBORN_CONECAPUV") => (0.0, 0.0),
            ParamShape::Cone if !crate::envflag::flag("REBORN_OLDCONEUV") => ((p.z.atan2(p.x) / (2.0 * PI)).rem_euclid(1.0), (p.y + 1.0) * 0.5),
            ParamShape::Cone => (azim(), (p.y + 1.0) * 0.5),
            ParamShape::Cube => {
                let a = p.abs();
                let (u, v) = if a.x >= a.y && a.x >= a.z { (p.z, p.y) } else if a.y >= a.z { (p.x, p.z) } else { (p.x, p.y) };
                ((u + 1.0) * 0.5, (v + 1.0) * 0.5)
            }
            ParamShape::Plane | ParamShape::Other => ((p.x + 1.0) * 0.5, (p.z + 1.0) * 0.5),
        }
    }
}

impl Default for TexSpace {
    fn default() -> Self {
        TexSpace { a: glam::DMat3::IDENTITY, b: glam::DVec3::ZERO, flat: false, param: None, top: None, special: None }
    }
}

impl TexSpace {
    /// p -> p (placed later with `Material::place_textures`).
    pub fn identity() -> Self {
        TexSpace { a: glam::DMat3::IDENTITY, b: glam::DVec3::ZERO, flat: false, param: None, top: None, special: None }
    }

    /// Build the placement the original renderer uses for this texture on an object
    /// with world = m * local + t and local bounds lo..hi.
    pub fn for_object(map: &crate::btexture::Mapping, m: glam::Mat3, t: Vec3, lo: Vec3, hi: Vec3, shape: ParamShape) -> Self {
        // The object's placement in doubles, when the importer kept the record's (see Xform::hi): Bryce
        // maps the hit point through its double matrices. gdb ray tree, discogateway pixel (149, 298)
        // (dtree_any.sh, bvec14.sh): Sphere 1's bump component point (-0.505381465, -0.632398902,
        // -1.881882866) for hit (-5.3771949345, 3.5099080901, -15.1586084111); ours through the f32
        // matrix was off by 7e-7, which moved the bumped normal by 5e-8 and the mirror ray by 8e-8, and
        // 550 units on, the water hit by 1e-2. REBORN_TEXPLACE32 keeps the f32 placement.
        let (inv64, t64) = PLACE64.with(|c| c.get()).filter(|_| !crate::envflag::flag("REBORN_TEXPLACE32")).unwrap_or_else(|| (m.as_dmat3().inverse(), t.as_dvec3()));
        let r = map.rotation();
        // Bryce turns the point with the row-vector product p·R(q) (0x5c9360 builds R by rows, 0x5c8c00
        // multiplies), i.e. R(q)ᵀ·p; `rotation()` returns R(q)ᵀ's rows, so they are this matrix's rows.
        // gdb at the evaluator 0x5b10c0 (workdata/texcalls.sh), asteroidcloud's cloud, first march sample at
        // the world point (−4.19906, 3.99459, 4.50552), scale 0.51, quaternion (0.703233, 0.073913,
        // 0.703233, 0.073913): the texture point is (1.33557, −0.75750, −1.07074) = 0.5·0.51·R(q)ᵀ·P
        // ((1.33558, −0.75749, −1.07076)); with R(q), as before, (1.149, −1.219, −0.836).
        // docs/re-notes/volume-texture-point.md. REBORN_TEXROTOLD keeps R(q).
        let rot = glam::DMat3::from_cols(r[0].into(), r[1].into(), r[2].into());
        let rot = if crate::envflag::flag("REBORN_TEXROTOLD") { rot } else { rot.transpose() };
        let f = glam::DVec3::from(map.freq());
        let off = glam::DVec3::from(map.offset);
        match map.mode {
            0 => {
                // Object space: local point normalised by the local bounding box.
                let ext = (hi - lo).as_dvec3();
                let inv = |e: f64| if e == 0.0 { 1.0 } else { 1.0 / e };
                let s = glam::DMat3::from_diagonal(f * glam::DVec3::new(inv(ext.x), inv(ext.y), inv(ext.z)));
                let to_local = inv64;
                let a = s * rot * to_local;
                TexSpace { a, b: off - a * t64, flat: false, param: None, top: None, special: None }
            }
            9 => {
                // Object Top (0x560a1e): above the threshold (bounding-box bottom; a sphere's middle)
                // the local (x, z) is placed, then normalised to the local box and clamped.
                let (lo, hi) = (lo.as_dvec3(), hi.as_dvec3());
                let thr = if shape == ParamShape::Sphere { 0.5 * (lo.y + hi.y) } else { lo.y };
                let to_local = inv64;
                TexSpace {
                    a: glam::DMat3::from_diagonal(f) * rot,
                    b: off,
                    flat: false,
                    param: None,
                    top: Some((to_local, t64, lo, hi, thr, false)),
                    special: None,
                }
            }
            10 if !crate::envflag::flag("REBORN_NOMODE10") => {
                // Object Front (0x560ce0, the same code as Object Top with z for y): where the local z
                // is at most the threshold (the bounding box's far z; a sphere's middle), the local
                // (x, y) is placed, then normalised to the local box's x and y and clamped; elsewhere
                // the point is the offset. Simple&Fast's "Terrain Editor" pictures use it (real/mpict:
                // the picture once over Mesh 2's height, yellow above, red below).
                // REBORN_NOMODE10: world space, as before.
                let (lo, hi) = (lo.as_dvec3(), hi.as_dvec3());
                let thr = if shape == ParamShape::Sphere { 0.5 * (lo.z + hi.z) } else { hi.z };
                let to_local = inv64;
                TexSpace {
                    a: glam::DMat3::from_diagonal(f) * rot,
                    b: off,
                    flat: false,
                    param: None,
                    top: Some((to_local, t64, lo, hi, thr, true)),
                    special: None,
                }
            }
            2 | 3 if !crate::envflag::flag("REBORN_NOPARAM") && (map.mode == 2 || !crate::envflag::flag("REBORN_MODE3WORLD")) => {
                // Mode 3, Parametric Scaled (0x55fba3..0x55fc5c): each frequency is first multiplied by the
                // signed sum of the matching row of the object's world matrix times 0.5 (0x629648), then
                // the mapping goes on as the parametric one. gdb at the picture lookup 0x5c789a
                // (workdata/pictprobe.sh) on calypsospacebase, pictures of frequency 3: the tower cone (rows
                // (−1.8794, 0, 0.6840), (0, 4, 0), ..) gets (u, v) = (−0.59767, 2.0000) × our parametric
                // (3u, 3v) at five points, and (−1.8794 + 0.6840)/2 = −0.5977, 4/2 = 2; the dome sphere (in a
                // slightly turned group) (−1.51089, 0.78442), its height row 1.56885/2. Our matrix columns
                // are twice the record's rows, hence the quarter. REBORN_MODE3WORLD maps it as world space
                // as before.
                let f = if map.mode == 3 {
                    let rs = |c: Vec3| ((c.x + c.y + c.z) * 0.25) as f64;
                    f * glam::DVec3::new(rs(m.x_axis), rs(m.y_axis), rs(m.z_axis))
                } else {
                    f
                };
                // Parametric: (u, v, 1) · R · diag(f) + offset; our primitives are half the size of
                // Bryce's [-1, 1] cube, hence the factor 2 on the local point.
                // Bryce's cube is half its siblings' size (±0.25 of the record rows), and its
                // parametric (u, v) is local + 0.5 on the ±0.5 memory cube (gdb, kairock): rescale the
                // local point by the box so the face spans [-1, 1].
                let k = if shape == ParamShape::Cube && !crate::envflag::flag("REBORN_CUBEPARAM2") {
                    glam::DVec3::new(2.0 / (hi.x - lo.x).max(1e-9) as f64, 2.0 / (hi.y - lo.y).max(1e-9) as f64, 2.0 / (hi.z - lo.z).max(1e-9) as f64)
                } else {
                    glam::DVec3::splat(2.0)
                };
                let to_local = glam::DMat3::from_diagonal(k) * inv64;
                TexSpace { a: glam::DMat3::from_diagonal(f) * rot, b: off, flat: false, param: Some((shape, to_local, t64)), top: None, special: None }
            }
            // Modes 7 and 8 (docs/re-notes/mapping-modes-478.md, static decode of 0x560593..0x560842 and
            // 0x560847..0x560a19): the point is (u, v, 1)·R·diag(f) + O with no half. Mode 7: u, v are the
            // sphere-map angles of the hit normal; mode 8: two values of noise type 9 at 10 × the object-local
            // point. storm's cones use both. REBORN_NOMODE78 maps them as world space as before.
            // Mode 6, cylindrical (0x5602f4..0x56058e): with P the object-local point and the local bounding
            // box's y range, u = (atan(-P.x / P.z), + pi when P.z < 0) / 2 pi (P.z == 0: 0 for P.x < 0, else
            // pi/2), v = (P.y - min.y) / (max.y - min.y) (1 / height, or 1 for a flat box), and the point is
            // (u, v, 1) R diag(f) + O like modes 7 and 8. gdb at the component builds (workdata/bumpcomp.sh
            // rendertut "1.4926 1.1836 -0.3922 0.01") on a log's "WavesBump" (scale 0.75, 0.51): noise points
            // (80.095354, 469, 211.721210) and (50.884107, 345, 155.743747) = (0.23558, 1, 0.45143) through
            // the components' matrices, and u 0.75 = 0.23558, v 0.51 = 0.45143 for our local point (-0.92,
            // 0.7703, -0.3919): u = 0.3141, v = 0.8852. It was mapped as world space. REBORN_NOMODE6 keeps that.
            6 if !map.picture && !crate::envflag::flag("REBORN_NOMODE6") && !crate::envflag::flag("REBORN_NOMODE78") => TexSpace {
                a: glam::DMat3::from_diagonal(f) * rot,
                b: off,
                flat: false,
                param: None,
                top: None,
                special: Some((6, glam::DMat3::from_diagonal(glam::DVec3::splat(2.0)) * inv64, t64)),
            },
            7 | 8 if !map.picture && !crate::envflag::flag("REBORN_NOMODE78") => TexSpace {
                a: glam::DMat3::from_diagonal(f) * rot,
                b: off,
                flat: false,
                param: None,
                top: None,
                special: Some((map.mode as u8, glam::DMat3::from_diagonal(glam::DVec3::splat(2.0)) * inv64, t64)),
            },
            mode => {
                // World space: scene units are 20.48 of the renderer's world units (empirical; unconfirmed).
                let k: f64 = std::env::var("REBORN_TEXK").ok().and_then(|v| v.parse().ok()).unwrap_or(if crate::envflag::flag("REBORN_OLDFREQ") { 1.0 / 20.48 } else { 1.0 });
                // Picture textures: the point Bryce's picture evaluator 0x5c77f0 receives is
                // (0.5·f·x, −0.5·f·y, 0.5·f·z) (gdb, arrangingobjectscompleted's blanket: (0.479, 1.283,
                // 1.456) -> (0.56523, −1.51427, 0.85199) with f = (2.36, 2.36, 1.17)), so the half and a
                // y flip, like procedural world textures but mirrored in y. Where the flip sits relative to
                // a texture rotation is unchecked (identity here). REBORN_PICTK=2 restores the old fit.
                let old = std::env::var("REBORN_PICTK").ok().and_then(|v| v.parse::<f64>().ok());
                let k = if map.picture { old.unwrap_or(1.0) } else { k };
                let flip = if map.picture && old.is_none() { glam::DVec3::new(1.0, -1.0, 1.0) } else { glam::DVec3::ONE };
                let s = glam::DMat3::from_diagonal(f * 0.5 * k * flip);
                TexSpace { a: s * rot, b: off, flat: mode == 4, param: None, top: None, special: None }
            }
        }
    }

    pub fn apply(&self, p: Vec3) -> [f64; 3] {
        let pd = P64.with(|c| c.get()).filter(|q| q.as_vec3() == p).unwrap_or(p.as_dvec3());
        if let Some((inv, t, lo, hi, thr, true)) = self.top {
            let l = inv * (pd - t);
            if l.z > thr {
                return [self.b.x, self.b.y, 1.0];
            }
            let q = self.a * glam::DVec3::new(l.x, l.y, 1.0) + self.b;
            let u = ((q.x - lo.x) / (hi.x - lo.x)).clamp(0.0, 1.0);
            let v = ((q.y - lo.y) / (hi.y - lo.y)).clamp(0.0, 1.0);
            return [u, v, 1.0];
        }
        if let Some((inv, t, lo, hi, thr, _)) = self.top {
            let l = inv * (pd - t);
            if l.y < thr {
                return [self.b.x, self.b.y, 1.0];
            }
            let q = self.a * glam::DVec3::new(l.x, l.z, 1.0) + self.b;
            let u = ((q.x - lo.x) / (hi.x - lo.x)).clamp(0.0, 1.0);
            let v = ((q.y - lo.z) / (hi.z - lo.z)).clamp(0.0, 1.0);
            return [u, v, 1.0];
        }
        if let Some((mode, inv, t)) = self.special {
            let (u, v) = if mode == 6 {
                use std::f64::consts::PI;
                let l = inv * (pd - t);
                let th = if l.z == 0.0 { if l.x < 0.0 { 0.0 } else { PI / 2.0 } } else { (-l.x / l.z).atan() + if l.z < 0.0 { PI } else { 0.0 } };
                (th / (2.0 * PI), (l.y + 1.0) * 0.5)
            } else if mode == 7 {
                let n = MAP_NORMAL.with(|c| c.get()).as_dvec3().normalize_or_zero();
                // Which normal hit+0x30 is here is the decode's open point; REBORN_MODE7N=local|flip|localflip
                // try the object-local and the reversed ones.
                let n = match std::env::var("REBORN_MODE7N").as_deref() {
                    Ok("local") => (inv.transpose().inverse() * n).normalize_or_zero(),
                    Ok("localdir") => (inv * n).normalize_or_zero(),
                    Ok("flip") => -n,
                    Ok("localflip") => -(inv.transpose().inverse() * n).normalize_or_zero(),
                    _ => n,
                };
                use std::f64::consts::PI;
                // 0x5605e0..0x5606f0: θ = atan(−nx/nz) (+π when nz < 0), φ = atan(√(1 − ny²)/ny) (+π when
                // ny < 0); exact zeros: nz == 0 gives 0 for nx < 0, else π/2; ny == 0 gives φ = 0.
                let th = if n.z == 0.0 { if n.x < 0.0 { 0.0 } else { PI / 2.0 } } else { (-n.x / n.z).atan() + if n.z < 0.0 { PI } else { 0.0 } };
                let ph = if n.y == 0.0 { 0.0 } else { ((1.0 - n.y * n.y).max(0.0).sqrt() / n.y).atan() + if n.y < 0.0 { PI } else { 0.0 } };
                (th / (2.0 * PI), (PI - ph) / PI)
            } else {
                let l = inv * (pd - t) * std::env::var("REBORN_MODE8K").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
                if crate::envflag::flag("REBORN_MODE8DEBUG") {
                    eprintln!("mode8 local {l:.5}");
                }
                match crate::bnoise::Perm::shared() {
                    Some(pm) => (crate::bnoise::noise(pm, 9, 10.0 * l.x, 10.0 * l.y, 10.0 * l.z, 2), crate::bnoise::noise(pm, 9, 10.0 * l.y, 10.0 * l.x, -10.0 * l.z, 2)),
                    None => (0.5, 0.5),
                }
            };
            let q = self.a * glam::DVec3::new(u, v, 1.0) + self.b;
            return [q.x, q.y, 1.0];
        }
        if let Some((shape, inv, t)) = self.param {
            let (u, v) = shape.uv(inv * (pd - t));
            let q = self.a * glam::DVec3::new(u, v, 1.0) + self.b;
            return [q.x, q.y, 1.0];
        }
        let q = self.a * pd + self.b;
        if self.flat { [q.x, q.z, 1.0] } else { q.to_array() }
    }
}

#[derive(Clone)]
pub struct Bump {
    pub amount: f32,
    pub scale: f32,
    /// Bryce texture driving the bump channel (gradient of its value; approximate for now).
    pub tex: Option<(Arc<crate::btexture::Texture>, Arc<crate::bnoise::Perm>, TexSpace)>,
    /// Bryce's bump (0x561540): normal − amount·(texture bump vector), amount = 20·bump height.
    pub exact: bool,
    /// Bump channel built from two slots (selector 4 by C's value, 2 by altitude), as 0x561540.
    pub mix: Option<ChanMix>,
    /// Cubes: world -> local. Bryce's cube normals are +axis on every face (gdb, technocity and
    /// kairock: hit+0x30 is (1,0,0) on both x faces), so the bump is applied to the inward normal on
    /// the negative faces before the normal is turned towards the viewer.
    pub cube_local: Option<glam::Mat3>,
    /// Mix slots A and B whose texture carries no bump vector (see the importer's bump_shared).
    pub mix_off: [bool; 2],
    /// Distance Blur (material flag 0x10): the bump times e^(-this * the ray's length), 0x561740:
    /// the first slot's texture's x scale times 0.00016, for a picture times 0.0004. 0: off.
    pub fade: f32,
}

impl Bump {
    fn amount_at(&self) -> f32 {
        if self.fade == 0.0 { self.amount } else { self.amount * (-(self.fade * BUMP_DIST.with(|c| c.get())).max(0.0)).exp() }
    }
}

#[derive(Clone)]
pub struct Material {
    pub texture: Texture,
    pub ambient: f32,
    pub diffuse: f32,
    pub specular: f32,
    pub shininess: f32,
    /// Specular exponent colour (record 468, S+0x48): Bryce's light loop raises R·V to 255·(1 − e) per channel.
    pub spec_exp: Option<Vec3>,
    pub specular_color: Vec3,
    pub reflection: f32,
    pub transparency: f32,
    pub ior: f32,
    /// Use Fresnel to vary reflection with angle (water, glass).
    pub fresnel: bool,
    /// Bryce material flag word (memory 0x324 = file 268); 0 for built-in materials.
    pub bflags: u32,
    /// Object flag 0x80 (word 0x110): as a negative boolean member, its cut faces show the positive member's
    /// material (0x5ee150: hit+0xe4 = the positive object).
    pub cut_owner_positive: bool,
    /// Floor for Fresnel reflectance (Bryce water reads as mirror-like even head-on).
    pub min_reflect: f32,
    pub bump: Option<Bump>,
    pub noise: Arc<Noise>,
    /// Bryce's separate Ambient Color; when unset the surface colour is used.
    pub ambient_color: Option<Vec3>,
    /// The record's Materials Lab values as stored (diffusion, ambience, specularity, metallicity,
    /// bump height, transparency, reflection: 1.0 = 100), when imported from a scene.
    pub lab: Option<[f32; 7]>,
    /// Bryce's Metallicity: tints reflections by the diffuse colour.
    pub metallic: f32,
    /// Texture driving the ambient (glow) colour channel.
    pub ambient_tex: Option<TexRef>,
    /// Texture driving the transparency value channel.
    pub trans_tex: Option<TexRef>,
    /// Texture driving the transparent colour channel (record 524's block at 496).
    pub trans_col_tex: Option<TexRef>,
    /// Texture / picture driving the specular colour channel (record 412's block at 384).
    pub spec_col_tex: Option<TexRef>,
    pub spec_col_pict: Option<(Arc<crate::picture::PictTexture>, TexSpace)>,
    /// The specular colour channel holds the diffuse channel's texture: S+0x30 = S+4.
    pub spec_col_is_diffuse: bool,
    /// The transparent colour channel holds the diffuse channel's texture: S+0x54 = S+4.
    pub trans_col_is_diffuse: bool,
    /// Textures driving value channels (texture value output, 0..1): diffusion, ambience,
    /// specularity, reflection.
    pub diff_val: Option<TexRef>,
    pub amb_val: Option<TexRef>,
    pub spec_val: Option<TexRef>,
    pub refl_val: Option<TexRef>,
    /// Texture driving the metallicity (channel 11, memory 0x2ec): its value goes to S+0xb0 as it is
    /// (0x5625fa..0x56260a). gdb on kairock: S+0xb0 = 0.4265, 0.4218, 0.4290 = that texture's value.
    pub metal_val: Option<TexRef>,
    /// Slots B and C of the value channels (diffusion, ambience, specularity, reflection, metallicity) whose
    /// selector is 4: the channel's value is A + clamp(C)·(B − A).
    pub val_mix: [Option<(TexRef, TexRef)>; 5],
    /// Bryce's transparent colour: filters light passing through the surface.
    pub trans_color: Vec3,
    /// Raw refraction value (record 884, memory 0x334) used for the transmitted ray's direction; it can be
    /// below 1.
    pub ior_raw: f32,
    /// Interior filter (memory 0x328 = record 872; white with material flag 8): colours light that
    /// travelled inside the object (Bryce's tracer copies it to [esp+0x8c] at 0x5e44e1).
    pub interior: Vec3,
    /// Volumetric material (flag 0x100): density and colour inside the object.
    pub volume: Option<Volume>,
    /// Picture driving the ambient (glow) colour channel.
    pub ambient_pict: Option<(Arc<crate::picture::PictTexture>, TexSpace)>,
    /// Picture driving the transparent colour channel.
    pub trans_col_pict: Option<(Arc<crate::picture::PictTexture>, TexSpace)>,
    /// Pictures driving the diffusion, ambience, specularity and reflection value channels (value = the
    /// picture's value byte).
    pub val_picts: [Option<(Arc<crate::picture::PictTexture>, TexSpace)>; 4],
    /// Picture driving the transparency channel (its alpha is the channel value).
    pub trans_pict: Option<(Arc<crate::picture::PictTexture>, TexSpace)>,
    /// Diffuse colour from several of the material's textures (channel selector 2 or 4): the
    /// colours of `a` and `b` mixed by the value of the third.
    pub colour_mix: Option<(MixSrc, MixSrc, MixSrc)>,
    /// Selector 2 (altitude mix): A, B and the object's world bounding-box top (set on placement).
    pub alt_mix: Option<(MixSrc, MixSrc, f32)>,
    /// Ambient colour channel mixed the same way (selector 4: by C's value; 2: by altitude).
    pub amb_mix: Option<ChanMix>,
    /// Specular colour channel (S+0x30) mixed the same way. gdb at the material call, technocity's pipe
    /// (workdata/chanspec.sh, FILT near (2.87, 0.099, 0.42)): diffuse (0.8980, 0.8157, 0.7255), specular
    /// colour (0.1961, 0.2667, 0.2784), value 0.4; its specular colour block has three texture slots with
    /// selector 4 whose first is the diffuse channel's texture, and the light loop's highlight
    /// (workdata/disklight.sh, pixel (396, 189)) is 0.059732 = 0.1961 x 0.4 x 0.77713 x 0.98 red.
    pub spec_mix: Option<ChanMix>,
    /// The record's own diffuse colour, under whatever texture the channel holds (memory 0x178).
    pub base_color: Option<Vec3>,
    /// The channels' next keys, while the time stands between two keys with different textures.
    pub later: Option<Box<Later>>,
    /// The original's own record of this material (what the Materials Lab shows and edits), when it
    /// came from a file or the lab.
    pub rec: Option<Arc<crate::matrec::MatRec>>,
}

/// A material on the way between two keys of its channel tracks. Where the keys hold different
/// textures Bryce keeps the next key's channel beside the material (+0x374, filled by 0x5675e0 when
/// the track's evaluator 0x56a530 says the textures differ), works out both at every hit and takes
/// A + w (B - A) with w = (t - t0) / (t1 - t0) (0x561b54.., the bump 0x5618a0).
#[derive(Clone)]
pub struct Later {
    pub m: Material,
    /// Per channel in the record's order: diffuse, ambient, specular colour, exponent, transparent
    /// colour; diffusion, ambience, specularity, transparency, reflection, bump, metallicity, density.
    pub w: [f32; 13],
}

/// A colour channel built by Bryce's mixer (0x561110) from two or three slots.
#[derive(Clone)]
pub enum ChanMix {
    /// Selector 4: A + clamp(value of C)·(B − A).
    Value(MixSrc, MixSrc, MixSrc),
    /// Selector 2: A + clamp((y / bbox top)²)·(B − A).
    Alt(MixSrc, MixSrc, f32),
}

impl ChanMix {
    /// Mixed bump vector (0x561540 mixes the slots' vectors with the colour mixer's weights).
    pub fn bump(&self, p: Vec3, n: Vec3) -> Vec3 {
        self.bump_off(p, n, [false; 2])
    }
    /// The mixed bump vector with slots A / B (`off`) contributing no vector.
    pub fn bump_off(&self, p: Vec3, n: Vec3, off: [bool; 2]) -> Vec3 {
        let sb = |s: &MixSrc, o: bool| if o { Vec3::ZERO } else { s.bump(p, n) };
        match self {
            ChanMix::Value(a, b, c) => {
                let (va, vb, cv) = (sb(a, off[0]), sb(b, off[1]), c.eval(p, n).0);
                if crate::envflag::flag("REBORN_BUMPDEBUG") {
                    let id = if let MixSrc::Proc((t, _, _)) = b { Some(t.raw.iter().enumerate().fold(0u64, |h, (i, &x)| h.wrapping_mul(1099511628211).wrapping_add(x as u64 ^ i as u64))) } else { None };
                    eprintln!("bump mix a {va:?} b {vb:?} c {cv} bid {id:?}");
                }
                va.lerp(vb, cv.clamp(0.0, 1.0))
            }
            ChanMix::Alt(a, b, top) => {
                let q = if *top != 0.0 { p.y / *top } else { 0.0 };
                sb(a, off[0]).lerp(sb(b, off[1]), (q * q).clamp(0.0, 1.0))
            }
        }
    }
    pub fn eval(&self, p: Vec3, n: Vec3) -> Vec3 {
        match self {
            ChanMix::Value(a, b, c) => a.eval(p, n).1.lerp(b.eval(p, n).1, c.eval(p, n).0.clamp(0.0, 1.0)),
            ChanMix::Alt(a, b, top) => {
                let q = if *top != 0.0 { p.y / *top } else { 0.0 };
                a.eval(p, n).1.lerp(b.eval(p, n).1, (q * q).clamp(0.0, 1.0))
            }
        }
    }
    fn place(&mut self, m: glam::Mat3, t: Vec3, lo: Vec3, hi: Vec3, shape: ParamShape) {
        match self {
            ChanMix::Value(a, b, c) => {
                for s in [a, b, c] {
                    s.place(m, t, lo, hi, shape);
                }
            }
            ChanMix::Alt(a, b, top) => {
                a.place(m, t, lo, hi, shape);
                b.place(m, t, lo, hi, shape);
                *top = bbox_top(m, t, lo, hi);
            }
        }
    }
}

/// World bounding-box top of a placed object (its local box through m, t).
fn bbox_top(m: glam::Mat3, t: Vec3, lo: Vec3, hi: Vec3) -> f32 {
    let mut y = f32::NEG_INFINITY;
    for cx in [lo.x, hi.x] {
        for cy in [lo.y, hi.y] {
            for cz in [lo.z, hi.z] {
                y = y.max((m * Vec3::new(cx, cy, cz) + t).y);
            }
        }
    }
    y
}

/// One texture slot of a mixed channel: procedural or picture.
#[derive(Clone)]
pub enum MixSrc {
    Proc(TexRef),
    Pict(Arc<crate::picture::PictTexture>, TexSpace),
}

impl MixSrc {
    /// (value, colour) at a world point. A picture's value is its fourth byte (0x5c7a69).
    pub fn eval(&self, p: Vec3, n: Vec3) -> (f32, Vec3) {
        match self {
            MixSrc::Proc((tex, perm, space)) => {
                let (v, c) = { let tp = space.apply(p); tex.eval(perm, tp, &globals(n, tp)) };
                (v as f32, Vec3::new(c[2] as f32, c[1] as f32, c[0] as f32) / 255.0)
            }
            MixSrc::Pict(pict, space) => {
                let [u, v, _] = space.apply(p);
                let c = if crate::envflag::flag("REBORN_OLDPICTSAMPLE") { pict.image.sample(u, v) } else { pict.image.sample_bryce(u, v) };
                (c[3], Vec3::new(c[0], c[1], c[2]))
            }
        }
    }
    /// Bump vector of this slot (pictures: not decoded yet, none).
    pub fn bump(&self, p: Vec3, n: Vec3) -> Vec3 {
        match self {
            MixSrc::Proc((tex, perm, space)) => {
                let g = { let tp = space.apply(p); tex.bump(perm, tp, &globals(n, tp)) };
                Vec3::new(g[0] as f32, g[1] as f32, g[2] as f32)
            }
            MixSrc::Pict(pict, space) => {
                if crate::envflag::flag("REBORN_NOPICTBUMP") {
                    return Vec3::ZERO;
                }
                let [u, v, _] = space.apply(p);
                let (du, dv) = pict.image.bump_bryce(u, v);
                match (pict.mapping.mode, space.param) {
                    // Object and world mappings pass (du, dv, 0) on unchanged (0x5c7b79).
                    (0 | 1, _) => Vec3::new(du as f32, dv as f32, 0.0),
                    // Parametric: du·U + dv·V with the surface's dP/du, dP/dv taken to world space and
                    // normalised (0x55fb23).
                    (_, Some((shape, to_local, t))) => {
                        let (lu, lv) = shape.tangents(to_local * (p.as_dvec3() - t));
                        let m = to_local.inverse();
                        let (wu, wv) = ((m * lu).normalize_or_zero(), (m * lv).normalize_or_zero());
                        (wu * du + wv * dv).as_vec3()
                    }
                    _ => Vec3::ZERO,
                }
            }
        }
    }
    fn place(&mut self, m: glam::Mat3, t: Vec3, lo: Vec3, hi: Vec3, shape: ParamShape) {
        match self {
            MixSrc::Proc((tex, _, space)) => *space = TexSpace::for_object(&tex.mapping, m, t, lo, hi, shape),
            MixSrc::Pict(pict, space) => *space = TexSpace::for_object(&pict.mapping, m, t, lo, hi, shape),
        }
    }
}

/// Bryce volume material. Density per unit length = base · (texture value when textured).
#[derive(Clone)]
pub struct Volume {
    pub base: f32,
    pub color: Vec3,
    pub density_tex: Option<TexRef>,
    pub color_tex: Option<TexRef>,
    /// Weight of `color_tex` over the plain `color` (1 = the texture alone): a texture that arrives with
    /// a later key of the colour track fades in with the key fraction. gdb, pendulum's bob at 1.4 s
    /// between keys at 0 (plain) and 1.53 s (texture), fraction 0.915 (workdata/volcol.sh): march sample
    /// at (-0.6792, 1.0320, -0.4194) has colour (0.2411, 0.2792, 0.3219) = 0.085 x the plain colour
    /// (0.0506, 0.1184, 0.7899) + 0.915 x the texture's (66, 75, 71) / 255; three more samples agree to
    /// 0.001. REBORN_KEYTEXFULL keeps the texture alone.
    pub color_fade: f32,
    /// The texture of the key before, faded out while `color_tex` fades in (see `Later`).
    pub color_before: Option<TexRef>,
    /// The next key's density texture and its weight.
    pub density_later: Option<(TexRef, f32)>,
    /// Bryce's own volume march (0x5e7ce0), when the inputs are known.
    pub exact: Option<VolExact>,
}

impl Volume {
    /// The density channel's value at `p` (1 without a texture).
    pub fn density_at(&self, p: Vec3) -> f32 {
        let a = Material::value_at(&self.density_tex, p, Vec3::Y).unwrap_or(1.0);
        match &self.density_later {
            Some((t, w)) => {
                let tp = t.2.apply(p);
                let b = (t.0.eval(&t.1, tp, &globals(Vec3::Y, tp)).0 as f32).clamp(0.0, 1.0);
                a + (b - a) * w
            }
            None => a,
        }
    }
}

/// Inputs of Bryce's volume march (material record offsets in br3.rs).
#[derive(Clone, Copy, Debug)]
pub struct VolExact {
    /// Density threshold: density = max(texture value − threshold, 0) (record 860).
    pub threshold: f32,
    /// Exponent applied to each sample's opacity (record 892).
    pub fuzz: f32,
    /// HTEdge (record 888, shading sample S+0x98): opacity d·(1 − exp(−(e^{6(1−edge)} + 5)·w)).
    pub edge: f32,
    /// Quality/speed (record 896): step = 0.001 + 0.999·s^(log10(2)·11.54).
    pub quality: f32,
    /// Material flag 0x2000: the volume adds to what lies behind instead of covering it.
    pub additive: bool,
    /// Material flag 0x400: light-scattering volume (march 0x5e9f20, visible light beams).
    pub beam: bool,
    /// Material flag 0x200, Full Shading (march 0x5e8610): each sample is lit like a surface.
    pub full: bool,
    /// Scale from our object-local frame to Bryce's memory-local march units beyond the usual ×2
    /// (1 for ordinary objects; cone lights' extended beam cones are built scaled up).
    pub unit: f32,
}

/// A Bryce procedural texture bound to an object placement.
pub type TexRef = (Arc<crate::btexture::Texture>, Arc<crate::bnoise::Perm>, TexSpace);

/// Per-hit globals that texture filters and blends read, as Bryce's texture call 0x5b10c0 sets them
/// (gdb at 0x5b1161 in arrangingobjectscompleted): g358 (0x637358) = 1 − |n.y|, g388 (0x637388) =
/// clamp(2·n.x, 0, 1) and g500 (0x637500) = the texture-space point's y, with n the hit normal
/// (hit+0x30) and the point after the material's mapping (0x55f440). REBORN_OLDGLOBALS keeps the
/// old g500 = 0, g388 = |n.y|.
pub fn globals(n: Vec3, tp: [f64; 3]) -> crate::btexture::Globals {
    // Debug: REBORN_GLOBALS="g358,g388,g500" fixes the three values (to compare with tools' emulation).
    if let Some(v) = std::env::var("REBORN_GLOBALS").ok().map(|v| v.split(',').filter_map(|x| x.parse::<f64>().ok()).collect::<Vec<_>>()).filter(|v| v.len() == 3) {
        return crate::btexture::Globals { g358: v[0], g388: v[1], g500: v[2] };
    }
    if crate::envflag::flag("REBORN_OLDGLOBALS") {
        return crate::btexture::Globals { g358: (1.0 - n.y.abs() as f64).clamp(0.0, 1.0), g500: 0.0, g388: n.y.abs() as f64 };
    }
    crate::btexture::Globals { g358: (1.0 - n.y.abs() as f64).clamp(0.0, 1.0), g500: tp[1], g388: (2.0 * n.x as f64).clamp(0.0, 1.0) }
}

impl Material {
    /// The material of a Full Shading volume as its light loop sees it: nothing of what lies behind,
    /// no bump (0x5e9baf..0x5e9bfc clear transparency, reflection and bump, and set the index to 1).
    pub fn lit_only(&self) -> Material {
        let mut m = self.clone();
        (m.transparency, m.reflection, m.min_reflect, m.ior, m.ior_raw) = (0.0, 0.0, 0.0, 1.0, 1.0);
        (m.trans_tex, m.trans_pict, m.refl_val, m.bump, m.volume, m.later) = (None, None, None, None, None, None);
        m.val_picts[3] = None;
        m.fresnel = false;
        m.interior = Vec3::ONE;
        m.bflags &= !0x270f;
        m
    }

    /// The next key's material and its weight for channel `ch`, when that one is on the way.
    fn next(&self, ch: usize) -> Option<(&Material, f32)> {
        self.later.as_deref().filter(|l| l.w[ch] > 0.0).map(|l| (&l.m, l.w[ch]))
    }

    /// The selector-2 mixes divide the hit's height by the top of the scene's bounding box.
    pub fn set_scene_top(&mut self, top: f32) {
        if let Some(l) = &mut self.later {
            l.m.set_scene_top(top);
        }
        if let Some((_, _, t)) = &mut self.alt_mix {
            *t = top;
        }
        if let Some(ChanMix::Alt(_, _, t)) = &mut self.amb_mix {
            *t = top;
        }
        if let Some(ChanMix::Alt(_, _, t)) = &mut self.spec_mix {
            *t = top;
        }
        if let Some(Bump { mix: Some(ChanMix::Alt(_, _, t)), .. }) = &mut self.bump {
            *t = top;
        }
    }

    /// Place this material's Bryce textures on an object (see `TexSpace::for_object`).
    pub fn place_textures(&mut self, m: glam::Mat3, t: Vec3, lo: Vec3, hi: Vec3, shape: ParamShape) {
        if let Some(l) = &mut self.later {
            l.m.place_textures(m, t, lo, hi, shape);
        }
        if let Texture::Bryce { tex, space, .. } = &mut self.texture {
            *space = TexSpace::for_object(&tex.mapping, m, t, lo, hi, shape);
        }
        if let Texture::Picture { pict, space } = &mut self.texture {
            *space = TexSpace::for_object(&pict.mapping, m, t, lo, hi, shape);
        }
        if let Some(Bump { tex: Some((tex, _, space)), .. }) = &mut self.bump {
            *space = TexSpace::for_object(&tex.mapping, m, t, lo, hi, shape);
        }
        if let Some(Bump { mix: Some(mx), .. }) = &mut self.bump {
            mx.place(m, t, lo, hi, shape);
        }
        if let Some(b) = &mut self.bump {
            b.cube_local = (shape == ParamShape::Cube && !crate::envflag::flag("REBORN_CUBESIGNEDN")).then(|| m.inverse());
        }
        if let Some(v) = &mut self.volume {
            for (tex, _, space) in v.density_tex.iter_mut().chain(v.color_tex.iter_mut()).chain(v.color_before.iter_mut()).chain(v.density_later.iter_mut().map(|d| &mut d.0)) {
                *space = TexSpace::for_object(&tex.mapping, m, t, lo, hi, shape);
                // Bryce's volume march (0x5e7ce0) samples in the object's local frame (its inverse
                // matrix, 0x5c8a60) before the texture mapping: world-space modes see local points
                // (Bryce's [-1, 1] cube, twice ours).
                if let Ok(k) = std::env::var("REBORN_VOLLOCAL").map(|v| v.parse::<f64>().unwrap_or(1.0)) {
                    if !matches!(tex.mapping.mode, 0 | 2 | 9) {
                        let r = tex.mapping.rotation();
                        let rot = glam::DMat3::from_cols(r[0].into(), r[1].into(), r[2].into());
                        let f = glam::DVec3::from(tex.mapping.freq());
                        let a = glam::DMat3::from_diagonal(f * 0.5 * 2.0 * k) * rot * m.as_dmat3().inverse();
                        *space = TexSpace { a, b: glam::DVec3::from(tex.mapping.offset) - a * t.as_dvec3(), flat: false, param: None, top: None, special: None };
                    }
                }
            }
        }
        if let Some((pict, space)) = &mut self.ambient_pict {
            *space = TexSpace::for_object(&pict.mapping, m, t, lo, hi, shape);
        }
        if let Some((pict, space)) = &mut self.trans_col_pict {
            *space = TexSpace::for_object(&pict.mapping, m, t, lo, hi, shape);
        }
        if let Some((pict, space)) = &mut self.trans_pict {
            *space = TexSpace::for_object(&pict.mapping, m, t, lo, hi, shape);
        }
        for (pict, space) in self.val_picts.iter_mut().flatten() {
            *space = TexSpace::for_object(&pict.mapping, m, t, lo, hi, shape);
        }
        if let Some((pict, space)) = &mut self.spec_col_pict {
            *space = TexSpace::for_object(&pict.mapping, m, t, lo, hi, shape);
        }
        if let Some((a, b, w)) = &mut self.colour_mix {
            for src in [a, b, w] {
                src.place(m, t, lo, hi, shape);
            }
        }
        if let Some(mx) = &mut self.amb_mix {
            mx.place(m, t, lo, hi, shape);
        }
        if let Some(mx) = &mut self.spec_mix {
            mx.place(m, t, lo, hi, shape);
        }
        if let Some((a, b, top)) = &mut self.alt_mix {
            a.place(m, t, lo, hi, shape);
            b.place(m, t, lo, hi, shape);
            // World bounding-box top of the placed object.
            let mut y = f32::NEG_INFINITY;
            for cx in [lo.x, hi.x] {
                for cy in [lo.y, hi.y] {
                    for cz in [lo.z, hi.z] {
                        y = y.max((m * Vec3::new(cx, cy, cz) + t).y);
                    }
                }
            }
            *top = y;
        }
        for (tex, _, space) in self
            .ambient_tex
            .iter_mut()
            .chain(self.trans_tex.iter_mut())
            .chain(self.trans_col_tex.iter_mut())
            .chain(self.spec_col_tex.iter_mut())
            .chain(self.diff_val.iter_mut())
            .chain(self.amb_val.iter_mut())
            .chain(self.spec_val.iter_mut())
            .chain(self.refl_val.iter_mut())
            .chain(self.metal_val.iter_mut())
        {
            *space = TexSpace::for_object(&tex.mapping, m, t, lo, hi, shape);
        }
        for (b, c) in self.val_mix.iter_mut().flatten() {
            b.2 = TexSpace::for_object(&b.0.mapping, m, t, lo, hi, shape);
            c.2 = TexSpace::for_object(&c.0.mapping, m, t, lo, hi, shape);
        }
    }

    /// The ambient colour at `p` when the channel has a texture, mixed with the next key's.
    pub fn ambient_at(&self, p: Vec3, n: Vec3) -> Option<Vec3> {
        let a = self.ambient_at_own(p, n);
        let Some((b, w)) = self.next(1) else { return a };
        let c = |m: &Material, v: Option<Vec3>| v.or(m.ambient_color).unwrap_or_else(|| m.color_at(p, n));
        Some(c(self, a).lerp(c(b, b.ambient_at_own(p, n)), w))
    }

    /// Texture-driven ambient colour, when that channel has a texture.
    fn ambient_at_own(&self, p: Vec3, n: Vec3) -> Option<Vec3> {
        if let Some(mx) = &self.amb_mix {
            return Some(mx.eval(p, n));
        }
        if let Some((pict, space)) = &self.ambient_pict {
            let [u, v, _] = space.apply(p);
            let c = if crate::envflag::flag("REBORN_OLDPICTSAMPLE") { pict.image.sample(u, v) } else { pict.image.sample_bryce(u, v) };
            return Some(Vec3::new(c[0], c[1], c[2]));
        }
        let (tex, perm, space) = self.ambient_tex.as_ref()?;
        let (_, c) = { let tp = space.apply(p); tex.eval(perm, tp, &globals(n, tp)) };
        Some(Vec3::new(c[2] as f32, c[1] as f32, c[0] as f32) / 255.0)
    }

    /// The specular colour at `p`, mixed with the next key's.
    pub fn spec_color_at(&self, p: Vec3, n: Vec3) -> Vec3 {
        let a = self.spec_color_at_own(p, n);
        self.next(2).map_or(a, |(b, w)| a.lerp(b.spec_color_at_own(p, n), w))
    }

    /// Specular colour at p (S+0x30): the channel's texture or picture colour, else the constant.
    fn spec_color_at_own(&self, p: Vec3, n: Vec3) -> Vec3 {
        if let Some(mx) = &self.spec_mix {
            return mx.eval(p, n);
        }
        if let Some((pict, space)) = &self.spec_col_pict {
            let [u, v, _] = space.apply(p);
            let c = pict.image.sample_bryce(u, v);
            return Vec3::new(c[0], c[1], c[2]);
        }
        let Some((tex, perm, space)) = self.spec_col_tex.as_ref() else { return self.specular_color };
        let (_, c) = { let tp = space.apply(p); tex.eval(perm, tp, &globals(n, tp)) };
        Vec3::new(c[2] as f32, c[1] as f32, c[0] as f32) / 255.0
    }

    /// The transparent colour at `p`, mixed with the next key's.
    pub fn trans_color_at(&self, p: Vec3, n: Vec3) -> Vec3 {
        let a = self.trans_color_at_own(p, n);
        self.next(4).map_or(a, |(b, w)| a.lerp(b.trans_color_at_own(p, n), w))
    }

    /// Transparent colour at p: the channel's texture colour when it has one, else the constant.
    fn trans_color_at_own(&self, p: Vec3, n: Vec3) -> Vec3 {
        if let Some((pict, space)) = &self.trans_col_pict {
            let [u, v, _] = space.apply(p);
            let c = if crate::envflag::flag("REBORN_OLDPICTSAMPLE") { pict.image.sample(u, v) } else { pict.image.sample_bryce(u, v) };
            return Vec3::new(c[0], c[1], c[2]);
        }
        let Some((tex, perm, space)) = self.trans_col_tex.as_ref() else { return self.trans_color };
        let (_, c) = { let tp = space.apply(p); tex.eval(perm, tp, &globals(n, tp)) };
        Vec3::new(c[2] as f32, c[1] as f32, c[0] as f32) / 255.0
    }

    /// Value of a picture-driven value channel (0 diffusion, 1 ambience, 2 specularity, 3 reflection) at p.
    pub fn pict_value(&self, k: usize, p: Vec3) -> Option<f32> {
        let (pict, space) = self.val_picts[k].as_ref()?;
        let [u, v, _] = space.apply(p);
        Some(pict.image.sample_bryce(u, v)[3].clamp(0.0, 1.0))
    }

    /// Value of value channel `k` at `p`, mixed with the next key's.
    pub fn value_ch(&self, k: usize, p: Vec3, n: Vec3) -> Option<f32> {
        let Some((b, w)) = self.next([5, 6, 7, 9, 11][k]) else { return self.value_ch_own(k, p, n) };
        let v = |m: &Material| {
            m.value_ch_own(k, p, n)
                .or_else(|| (k < 4).then(|| m.pict_value(k, p)).flatten())
                .unwrap_or([m.diffuse, m.ambient, m.specular, m.reflection, m.metallic][k])
        };
        let a = v(self);
        Some(a + (v(b) - a) * w)
    }

    /// Value of value channel `k` (0 diffusion, 1 ambience, 2 specularity, 3 reflection, 4 metallicity) at p,
    /// when it has a texture: slot A's value, mixed toward slot B by slot C for selector-4 channels.
    fn value_ch_own(&self, k: usize, p: Vec3, n: Vec3) -> Option<f32> {
        let a = Self::value_at([&self.diff_val, &self.amb_val, &self.spec_val, &self.refl_val, &self.metal_val][k], p, n)?;
        match &self.val_mix[k] {
            Some((b, c)) => {
                let ev = |t: &TexRef| { let tp = t.2.apply(p); (t.0.eval(&t.1, tp, &globals(n, tp)).0 as f32).clamp(0.0, 1.0) };
                Some(a + ev(c) * (ev(b) - a))
            }
            None => Some(a),
        }
    }

    /// Value of a texture-driven value channel at p.
    pub fn value_at(t: &Option<TexRef>, p: Vec3, n: Vec3) -> Option<f32> {
        let (tex, perm, space) = t.as_ref()?;
        let (v, _) = { let tp = space.apply(p); tex.eval(perm, tp, &globals(n, tp)) };
        Some((v as f32).clamp(0.0, 1.0))
    }

    /// The transparency channel's own texture or picture value.
    fn trans_raw(&self, p: Vec3, n: Vec3) -> Option<f32> {
        Some(if let Some((tex, perm, space)) = self.trans_tex.as_ref() {
            let (v, _) = { let tp = space.apply(p); tex.eval(perm, tp, &globals(n, tp)) };
            (v as f32).clamp(0.0, 1.0)
        } else {
            let (pict, space) = self.trans_pict.as_ref()?;
            let [u, v, _] = space.apply(p);
            pict.image.sample_bryce(u, v)[3].clamp(0.0, 1.0)
        })
    }

    /// Texture-driven transparency at `p`, mixed with the next key's: the channel's raw values are
    /// mixed first (0x562678), a key without a texture there giving its constant.
    pub fn trans_at(&self, p: Vec3, n: Vec3) -> Option<f32> {
        let Some((b, w)) = self.next(8) else { return self.trans_at_own(p, n) };
        let raw = |m: &Material| m.trans_raw(p, n).unwrap_or(m.transparency);
        let a = raw(self);
        Some((1.0 - (a + (raw(b) - a) * w) + self.transparency).min(1.0))
    }

    /// Texture-driven transparency, when that channel has a texture (texture value, 0..1).
    fn trans_at_own(&self, p: Vec3, n: Vec3) -> Option<f32> {
        let v = self.trans_raw(p, n)?;
        // The texture scales the material's transparency value (b3dboxanim's cloud spheres,
        // thelight's glass, discogateway); the plain texture value left them nearly opaque.
        Some(match std::env::var("REBORN_TRANSMODE").as_deref() {
            Ok("inv") => 1.0 - v,
            Ok("plain") => v,
            Ok("invmul") => 1.0 - (1.0 - v) * (1.0 - self.transparency),
            Ok("bryce") => (1.0 - v + self.transparency).min(1.0),
            // Bryce (0x5624e0): min(1, 1 − v + transparency), the material value being both the
            // channel constant (+0x10) and memory 0x2a8 (gdb, discogateway, randomspheres). It goes
            // with Bryce's lerp composition (REBORN_TRANSLERP), which is still experimental.
            _ if !crate::envflag::flag("REBORN_NOTRANSLERP") => (1.0 - v + self.transparency).min(1.0),
            _ => v * self.transparency,
        })
    }

    fn base(texture: Texture) -> Self {
        Material {
            texture,
            ambient: 0.35,
            diffuse: 0.85,
            specular: 0.0,
            shininess: 20.0,
            spec_exp: None,
            specular_color: Vec3::ONE,
            reflection: 0.0,
            transparency: 0.0,
            ior: 1.0,
            fresnel: false,
            bflags: 0,
            cut_owner_positive: false,
            min_reflect: 0.0,
            bump: None,
            base_color: None,
            noise: Arc::new(Noise::new(7)),
            ambient_color: None,
            lab: None,
            ambient_tex: None,
            trans_tex: None,
            trans_col_tex: None,
            spec_col_tex: None,
            spec_col_pict: None,
            spec_col_is_diffuse: false,
            trans_col_is_diffuse: false,
            ambient_pict: None,
            trans_col_pict: None,
            val_picts: [None, None, None, None],
            trans_pict: None,
            colour_mix: None,
            alt_mix: None,
            amb_mix: None,
            spec_mix: None,
            later: None,
            rec: None,
            volume: None,
            trans_color: Vec3::ONE,
            ior_raw: 1.0,
            interior: Vec3::ONE,
            diff_val: None,
            amb_val: None,
            spec_val: None,
            val_mix: [None, None, None, None, None],
            refl_val: None,
            metal_val: None,
            metallic: 0.0,
        }
    }

    /// The material with Textures off: the document's render flag 0x200 clear, the tracer never
    /// evaluates the channels (0x5e493a, 0x5e8a7a, 0x5ea389 before 0x561a30) and each keeps its
    /// record's own value (copied by 0x5678a0). The bumps, being channels, go too.
    pub fn untextured(&self) -> Self {
        let mut m = self.clone();
        let base = match &m.texture {
            Texture::Bryce { fallback, .. } => m.base_color.unwrap_or(*fallback),
            Texture::Picture { .. } => m.base_color.unwrap_or(Vec3::ONE),
            _ => m.base_color.filter(|_| m.colour_mix.is_some() || m.alt_mix.is_some()).unwrap_or(Vec3::ONE),
        };
        if matches!(m.texture, Texture::Bryce { .. } | Texture::Picture { .. }) || m.colour_mix.is_some() || m.alt_mix.is_some() {
            m.texture = Texture::Solid(base);
        }
        if let Some(v) = &mut m.volume {
            (v.color_tex, v.color_before) = (None, None);
        }
        (m.colour_mix, m.alt_mix, m.amb_mix, m.spec_mix, m.later, m.bump) = (None, None, None, None, None, None);
        (m.ambient_tex, m.ambient_pict, m.trans_tex, m.trans_pict, m.trans_col_tex, m.trans_col_pict) = (None, None, None, None, None, None);
        (m.spec_col_tex, m.spec_col_pict, m.spec_col_is_diffuse, m.trans_col_is_diffuse) = (None, None, false, false);
        (m.diff_val, m.amb_val, m.spec_val, m.refl_val, m.metal_val) = (None, None, None, None, None);
        (m.val_mix, m.val_picts) = ([None, None, None, None, None], [None, None, None, None]);
        m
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
            spec_exp: None,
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
            bump: Some(Bump { amount: 0.05, scale: 6.0, tex: None, exact: false, mix: None, cube_local: None, mix_off: [false; 2], fade: 0.0 }),
            min_reflect: 0.35,
            ..Self::base(Texture::Solid(Vec3::new(0.02, 0.10, 0.16)))
        }
    }

    pub fn checker(a: Vec3, b: Vec3, scale: f32) -> Self {
        Self::base(Texture::Checker { a, b, scale })
    }

    pub fn mountain(min_y: f32, max_y: f32) -> Self {
        Material {
            bump: Some(Bump { amount: 0.25, scale: 3.0, tex: None, exact: false, mix: None, cube_local: None, mix_off: [false; 2], fade: 0.0 }),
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

    /// Is the diffuse colour one colour, without a texture?
    pub fn plain_colour(&self) -> bool {
        self.colour_mix.is_none() && self.alt_mix.is_none() && matches!(self.texture, Texture::Solid(_))
    }

    /// The diffuse colour at `p`, mixed with the next key's.
    pub fn color_at(&self, p: Vec3, n: Vec3) -> Vec3 {
        let a = self.color_at_own(p, n);
        self.next(0).map_or(a, |(b, w)| a.lerp(b.color_at_own(p, n), w))
    }

    fn color_at_own(&self, p: Vec3, n: Vec3) -> Vec3 {
        if let Some((a, b, w)) = &self.colour_mix {
            // Bryce's channel mixer (0x561110), selector 4: A + clamp(value of C)·(B − A).
            let (_, ca) = a.eval(p, n);
            let (_, cb) = b.eval(p, n);
            let (wv, cw) = w.eval(p, n);
            if crate::envflag::flag("REBORN_MIXDEBUG") {
                eprintln!("colourmix A {ca:.4} B {cb:.4} C value {wv:.5} colour {cw:.4} values A {:.5} B {:.5}", a.eval(p, n).0, b.eval(p, n).0);
            }
            return ca.lerp(cb, wv.clamp(0.0, 1.0));
        }
        if let Some((a, b, top)) = &self.alt_mix {
            // Selector 2 (0x561110 with 0x561a4f): A + clamp((y / bbox top)², 0, 1)·(B − A).
            let (_, ca) = a.eval(p, n);
            let (_, cb) = b.eval(p, n);
            let q = if *top != 0.0 { p.y / *top } else { 0.0 };
            if crate::envflag::flag("REBORN_MIXDEBUG") {
                eprintln!("altmix A {ca:.4} B {cb:.4} y {:.4} top {top:.4} q {q:.4}", p.y);
            }
            return ca.lerp(cb, (q * q).clamp(0.0, 1.0));
        }
        match &self.texture {
            Texture::Solid(c) => *c,
            Texture::Bryce { tex, perm, fallback, space } => {
                let tp = space.apply(p);
                let (_, col) = tex.eval(perm, tp, &globals(n, tp));
                if tex.colour_known() {
                    Vec3::new(col[2] as f32, col[1] as f32, col[0] as f32) / 255.0
                } else {
                    *fallback
                }
            }
            Texture::Picture { pict, space } => {
                let [u, v, _] = space.apply(p);
                let c = if crate::envflag::flag("REBORN_OLDPICTSAMPLE") { pict.image.sample(u, v) } else { pict.image.sample_bryce(u, v) };
                Vec3::new(c[0], c[1], c[2])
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

    /// The bumped normal at `p`, mixed with the next key's (0x5618a0).
    pub fn bumped_normal(&self, p: Vec3, n: Vec3) -> Vec3 {
        let a = self.bumped_normal_own(p, n);
        let Some((b, w)) = self.next(10) else { return a };
        let da = BUMP64.with(|c| c.take());
        let nb = b.bumped_normal_own(p, n);
        let db = BUMP64.with(|c| c.take());
        if da.is_some() || db.is_some() {
            let (da, db) = (da.unwrap_or_default(), db.unwrap_or_default());
            BUMP64.with(|c| c.set(Some(da.lerp(db, w as f64))));
        }
        a.lerp(nb, w).normalize_or_zero()
    }

    /// Perturb the shading normal with noise, like the Bump channel.
    fn bumped_normal_own(&self, p: Vec3, n: Vec3) -> Vec3 {
        let Some(b) = &self.bump else { return n };
        // Negative cube faces: Bryce bumps the +axis normal, i.e. the inward one.
        let sgn = match b.cube_local {
            Some(inv) => {
                let l = inv * n;
                let a = l.abs();
                let c = if a.x >= a.y && a.x >= a.z { l.x } else if a.y >= a.z { l.y } else { l.z };
                if c < 0.0 { -1.0 } else { 1.0 }
            }
            None => 1.0,
        };
        if let (true, Some(mx)) = (b.exact, &b.mix) {
            let r = (n - mx.bump_off(p, n, b.mix_off) * b.amount_at() * sgn).normalize_or_zero();
            if crate::envflag::flag("REBORN_BUMPDEBUG") {
                eprintln!("bump mixed p {p:?} n {n:?} sgn {sgn} -> {r:?}");
            }
            return r;
        }
        if let (true, Some((tex, perm, space))) = (b.exact, &b.tex) {
            // The texture's bump vector (verified against Bryce's evaluator, tools/re/bumpcheck.py)
            // is used as it is for object and world mappings (0x5b12d8).
            let g = { let tp = space.apply(p); tex.bump(perm, tp, &globals(n, tp)) };
            let g64 = glam::DVec3::new(g[0], g[1], g[2]);
            let g = Vec3::new(g[0] as f32, g[1] as f32, g[2] as f32);
            let plain = !crate::envflag::flag("REBORN_FLATBUMPRAW") && !space.flat && !matches!(space.special, Some((6 | 7 | 8, ..)));
            // The flattened modes turn the texture's (x, y) slope into a vector with the mode's tangents
            // U, V (0x5b12e7: U·g.x + V·g.y; docs/re-notes/mapping-modes-478.md): mode 4 leaves a procedural
            // texture's U = V = 0, so no bump at all; mode 7 has U = (−nz, 0, nx), V = (−nx, −1, −nz) of the
            // hit normal; mode 8 U = +x, V = +z. REBORN_FLATBUMPRAW uses the raw vector as before.
            let g = if crate::envflag::flag("REBORN_FLATBUMPRAW") {
                g
            } else if space.flat {
                return n;
            } else {
                match space.special {
                    Some((7, ..)) => {
                        let m = MAP_NORMAL.with(|c| c.get()).normalize_or_zero();
                        Vec3::new(-m.z, 0.0, m.x) * g.x + Vec3::new(-m.x, -1.0, -m.z) * g.y
                    }
                    Some((8, ..)) => Vec3::X * g.x + Vec3::Z * g.y,
                    // Mode 6 (0x560489..0x56058e): U = the local vector (-P.z, P.x, 0) and V = the local y
                    // axis, each multiplied by the object's matrix as a row vector (so its transpose) and
                    // normalised. gdb on rendertut's log 3 at (1.492610, 1.183577, -0.392202) (workdata/
                    // bumpcomp.sh): component vector (0.141780, -0.025826, 0.242142), material vector
                    // (0.013732, 0.155513, 0.059451) = U g.x + V g.y to 5e-7 with our matrix.
                    Some((6, inv, t)) => {
                        let l = inv * (p.as_dvec3() - t);
                        let wt = inv.inverse().transpose();
                        let u = (wt * glam::DVec3::new(-l.z, l.x, 0.0)).normalize_or_zero().as_vec3();
                        let v = (wt * glam::DVec3::Y).normalize_or_zero().as_vec3();
                        u * g.x + v * g.y
                    }
                    _ => g,
                }
            };
            if crate::envflag::flag("REBORN_BUMPDEBUG") {
                eprintln!("bump vec {g:.6} tp {:?} p {:?} P64 {:?}", space.apply(p), p, P64.with(|c| c.get()));
            }
            BUMP64.with(|c| c.set(Some(if plain { g64 } else { g.as_dvec3() } * (b.amount_at() * sgn) as f64)));
            return (n - g * b.amount_at() * sgn).normalize_or_zero();
        }
        if let Some((tex, perm, space)) = &b.tex {
            let g0 = crate::btexture::Globals::default();
            let v = |q: Vec3| tex.eval(perm, space.apply(q), &g0).0 as f32;
            let e = 0.002;
            let base = v(p);
            let g = Vec3::new(v(p + Vec3::X * e) - base, v(p + Vec3::Y * e) - base, v(p + Vec3::Z * e) - base) / e;
            let g_t = g - n * g.dot(n);
            return (n - g_t * b.amount_at()).normalize_or_zero();
        }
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
        (n - g_t * b.amount_at()).normalize()
    }
}
