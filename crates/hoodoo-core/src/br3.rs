//! Reader for original Bryce 3D scene files (.br3).
//!
//! Format notes (worked out from the sample scenes on the Bryce 3D CD; see docs/br3-format.md):
//! * The file is a MetaTools "CCmF" composite file: a tiny block filesystem.
//!   The container itself is always big-endian.
//! * A class registry block lists C++ class names (C3dSphere, C3dBaseSky, ...) and, for each,
//!   a block holding 60-byte slots: (ptr, meta id, data id, name[32], ...).
//! * Object records are raw structs in the byte order of the machine that saved the scene:
//!   Mac scenes are big-endian, PC scenes little-endian. The 4CC "base" at 0x114 tells which.
//! * Every placed object stores two affine transforms as doubles:
//!   M1 (3x3, 0x11c) + t1 (0x164), then M2 (3x3, 0x17c) + t2 (0x1c4), row-major with
//!   row vectors: world = (local * M1 + t1) * M2 + t2. Primitives live in the unit cube [-0.5, 0.5]^3.

use crate::material::Material;
use crate::scene::{Camera, Object, Scene, Shape, TerrainShape, Xform};
use crate::sky::Sky;
use crate::terrain::HeightField;
use glam::{Mat3, Vec3};
use std::collections::HashMap;

#[derive(Debug)]
pub struct RawObject {
    pub class: String,
    pub name: String,
    /// Block id of the record; ids follow creation order (an object's material comes right after it).
    pub id: u32,
    pub data: Vec<u8>,
}

pub struct Composite {
    data: Vec<u8>,
    blocks: HashMap<u32, (usize, usize)>,
    table_len: u32,
}

fn be32(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

const FIRST_TABLE: usize = 0x290;
const REGISTRY_BLOCK: u32 = 17;

impl Composite {
    pub fn parse(data: Vec<u8>) -> Result<Self, String> {
        if data.len() < 0x1000 || &data[..4] != b"CCmF" {
            return Err("not a MetaTools composite file (missing CCmF header)".into());
        }
        let mut c = Composite { data, blocks: HashMap::new(), table_len: 0 };
        // Block tables form a linked list starting at 0x290. Each table is a block whose header is
        // (alloc, size, next-table offset) followed by size/12 entries of (flag, size, offset).
        // Table n, entry j describes block id 128*n + j + 1.
        let mut table = FIRST_TABLE;
        let mut next = 1u32;
        let mut guard = 0;
        while table != 0 && table + 12 <= c.data.len() && guard < 4096 {
            let size = be32(&c.data, table + 4) as usize;
            let link = be32(&c.data, table + 8) as usize;
            let base = table + 12;
            if base + size > c.data.len() {
                break;
            }
            for j in 0..size / 12 {
                let o = base + 12 * j;
                let (sz, of) = (be32(&c.data, o + 4) as usize, be32(&c.data, o + 8) as usize);
                c.add(next + j as u32, sz, of);
            }
            next += (size / 12) as u32;
            table = link;
            guard += 1;
        }
        c.table_len = next;
        Ok(c)
    }

    fn add(&mut self, id: u32, size: usize, off: usize) {
        if size > 0 && off + 12 + size <= self.data.len() {
            self.blocks.insert(id, (off, size));
        }
    }

    pub fn block(&self, id: u32) -> &[u8] {
        match self.blocks.get(&id) {
            Some(&(off, size)) => &self.data[off + 12..off + 12 + size],
            None => &[],
        }
    }

    /// (class name, meta block id, list block id)
    pub fn classes(&self) -> Vec<(String, u32, u32)> {
        let b = self.block(REGISTRY_BLOCK);
        let mut out = Vec::new();
        for e in b.chunks_exact(32) {
            let name: Vec<u8> = e[..16].iter().take_while(|&&c| c != 0).copied().collect();
            if name.is_empty() {
                continue;
            }
            out.push((String::from_utf8_lossy(&name).into_owned(), be32(e, 16), be32(e, 20)));
        }
        out
    }

    pub fn objects(&self) -> Vec<RawObject> {
        let mut out = Vec::new();
        for (class, _, list) in self.classes() {
            let lb = self.block(list);
            for e in lb.chunks_exact(60) {
                let (ia, ib) = (be32(e, 4), be32(e, 8));
                if ib == 0 || ib >= self.table_len || ia >= self.table_len || be32(e, 0) == 0 {
                    continue;
                }
                let data = self.block(ib);
                if data.is_empty() {
                    continue;
                }
                // Prefer the name stored in the record itself (offset 8); slot names can be stale.
                let pick = |b: &[u8]| -> Option<String> {
                    let raw: Vec<u8> = b.iter().take_while(|&&c| c != 0).copied().collect();
                    (!raw.is_empty() && raw.iter().all(|c| (32..127).contains(c)))
                        .then(|| String::from_utf8_lossy(&raw).into_owned())
                };
                let name = (data.len() > 40).then(|| pick(&data[8..40])).flatten().or_else(|| pick(&e[12..44]));
                out.push(RawObject { class: class.clone(), name: name.unwrap_or_default(), id: ib, data: data.to_vec() });
            }
        }
        out.sort_by_key(|o| o.id);
        out
    }
}

/// Endian-aware view of one object record.
pub struct Rec<'a> {
    pub d: &'a [u8],
    pub le: bool,
}

impl<'a> Rec<'a> {
    pub fn f64(&self, o: usize) -> f64 {
        let mut b = [0u8; 8];
        b.copy_from_slice(&self.d[o..o + 8]);
        if self.le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
    }
    pub fn u16(&self, o: usize) -> u16 {
        let b = [self.d[o], self.d[o + 1]];
        if self.le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) }
    }
    pub fn vec3(&self, o: usize) -> Vec3 {
        Vec3::new(self.f64(o) as f32, self.f64(o + 8) as f32, self.f64(o + 16) as f32)
    }
    /// Row-major 3x3 with row vectors, returned as a column-vector glam matrix (rows become columns).
    pub fn mat3(&self, o: usize) -> Mat3 {
        Mat3::from_cols(self.vec3(o), self.vec3(o + 24), self.vec3(o + 48))
    }
    /// Object-to-world: world = A * local + t.
    pub fn placement(&self) -> (Mat3, Vec3) {
        let (m1, t1, m2, t2) = (self.mat3(0x11c), self.vec3(0x164), self.mat3(0x17c), self.vec3(0x1c4));
        (m2 * m1, m2 * t1 + t2)
    }
}

/// Byte order of a record, from the "base" family tag.
pub fn record_endian(d: &[u8]) -> Option<bool> {
    if d.len() < 0x118 {
        return None;
    }
    match &d[0x114..0x118] {
        b"esab" => Some(true),
        b"base" => Some(false),
        _ => None,
    }
}

pub struct Import {
    pub scene: Scene,
    pub notes: Vec<String>,
}

impl<'a> Rec<'a> {
    pub fn f32(&self, o: usize) -> f32 {
        let b = [self.d[o], self.d[o + 1], self.d[o + 2], self.d[o + 3]];
        if self.le { f32::from_le_bytes(b) } else { f32::from_be_bytes(b) }
    }
    pub fn col(&self, o: usize) -> Vec3 {
        Vec3::new(self.f32(o), self.f32(o + 4), self.f32(o + 8))
    }
}

/// Pick the byte order under which a record's known fields look most plausible.
/// Needed because Mac scenes re-saved on a PC can mix byte orders between records.
fn best_endian(d: &[u8], score: impl Fn(&Rec) -> i32) -> bool {
    let le = Rec { d, le: true };
    let be = Rec { d, le: false };
    score(&le) >= score(&be)
}

fn unit(c: Vec3) -> bool {
    c.is_finite() && c.min_element() >= -1e-4 && c.max_element() <= 1.0001
}
fn within(v: f64, lo: f64, hi: f64) -> bool {
    v.is_finite() && v >= lo && v <= hi
}

// --- C3dBaseSky field offsets (see docs/br3-format.md) ---
const SKY_LEVEL: usize = 272;
const SKY_COLOR: usize = 280;
const SKY_CIRRUS: usize = 292;
const SKY_COVER: usize = 320;
const SKY_AMPLITUDE: usize = 328;
const SKY_FREQUENCY: usize = 336;
const SKY_HORIZON: usize = 380;
const SKY_SHADOW: usize = 416;
const SKY_AMBIENT: usize = 424;
const SKY_AMBIENT_INT: usize = 436;
const SKY_HAZE_COLOR: usize = 444;
const SKY_HAZE: usize = 456;
const SKY_FOG_COLOR: usize = 464;
const SKY_FOG_HEIGHT: usize = 476;
const SKY_FOG: usize = 484;

// --- C3dSunLight ---
const SUN_COLOR: usize = 644;
const SUN_HALO: usize = 848;
const SUN_VECTOR: usize = 860;

// --- C3dBaseMaterial ---
const MAT_DIFFUSE_C: usize = 300;
const MAT_AMBIENT_C: usize = 356;
const MAT_SPECULAR_C: usize = 412;
const MAT_TRANS_C: usize = 524;
const MAT_VALUES: usize = 580; // 8 channels, 40 bytes apart
const MAT_REFRACT: usize = 884;

fn sky_score(r: &Rec) -> i32 {
    let mut s = 0;
    for o in [SKY_COLOR, SKY_CIRRUS, SKY_HORIZON, SKY_AMBIENT, SKY_HAZE_COLOR, SKY_FOG_COLOR] {
        s += unit(r.col(o)) as i32;
    }
    for o in [SKY_LEVEL, SKY_COVER, SKY_AMPLITUDE, SKY_FREQUENCY, SKY_SHADOW, SKY_HAZE, SKY_FOG_HEIGHT, SKY_FOG] {
        s += within(r.f64(o), -10.0, 1000.0) as i32;
    }
    s
}

fn camera_score(r: &Rec) -> i32 {
    let m = r.mat3(0x17c);
    let ok = |v: Vec3| v.is_finite() && (v.length() - 1.0).abs() < 0.05;
    ok(m.x_axis) as i32 + ok(m.y_axis) as i32 + ok(m.z_axis) as i32 + within(r.f64(0x2d4), 0.01, 3.2) as i32
}

fn material_score(r: &Rec) -> i32 {
    let mut s = 0;
    for k in 0..5 {
        s += unit(r.col(MAT_DIFFUSE_C + 56 * k)) as i32;
    }
    for k in 0..8 {
        let v = r.f32(MAT_VALUES + 40 * k) as f64;
        s += within(v, -5.0, 10.0) as i32;
    }
    s + within(r.f32(MAT_REFRACT) as f64, 0.0, 10.0) as i32
}

struct BrMaterial {
    diffuse_c: Vec3,
    ambient_c: Vec3,
    specular_c: Vec3,
    trans_c: Vec3,
    diffusion: f32,
    ambience: f32,
    specularity: f32,
    transparency: f32,
    reflection: f32,
    bump: f32,
    metallicity: f32,
    refraction: f32,
}

fn read_material(d: &[u8]) -> Option<BrMaterial> {
    if d.len() < 900 {
        return None;
    }
    let le = best_endian(d, material_score);
    let r = Rec { d, le };
    if material_score(&r) < 10 {
        return None;
    }
    let v = |k: usize| r.f32(MAT_VALUES + 40 * k).clamp(0.0, 4.0);
    Some(BrMaterial {
        diffuse_c: r.col(MAT_DIFFUSE_C),
        ambient_c: r.col(MAT_AMBIENT_C),
        specular_c: r.col(MAT_SPECULAR_C),
        trans_c: r.col(MAT_TRANS_C),
        diffusion: v(0),
        ambience: v(1),
        specularity: v(2),
        transparency: v(3),
        reflection: v(4),
        bump: v(5),
        metallicity: v(6),
        refraction: r.f32(MAT_REFRACT),
    })
}

impl BrMaterial {
    fn to_material(&self) -> Material {
        let mut m = Material::matte(self.diffuse_c);
        m.diffuse = self.diffusion;
        m.ambient = self.ambience;
        m.ambient_color = Some(self.ambient_c * self.diffuse_c.max(Vec3::splat(0.0)).lerp(Vec3::ONE, 0.5));
        m.specular = self.specularity;
        m.specular_color = self.specular_c;
        m.shininess = 40.0;
        m.reflection = self.reflection.min(1.0);
        m.transparency = self.transparency.min(1.0);
        m.metallic = self.metallicity.min(1.0);
        if self.transparency > 0.0 {
            m.ior = if self.refraction >= 1.0 && self.refraction < 3.0 { self.refraction } else { 1.0 };
            // Transparent light is filtered by the transparent colour.
            m.texture = crate::material::Texture::Solid(self.trans_c.lerp(self.diffuse_c, 1.0 - self.transparency));
        }
        if self.bump > 0.01 {
            m.bump = Some(crate::material::Bump { amount: (self.bump * 0.15).min(0.6), scale: 1.0 });
        }
        m
    }
}

struct BrCamera {
    pos: Vec3,
    fwd: Vec3,
    up: Vec3,
    fov: f32,
    zoom: (f32, f32),
    pan: (f32, f32),
}

/// Value of an animation track's first keyframe (time 0): `n` doubles.
/// Track layout: 156-byte header (key count at +8), then keys of
/// [f64 time (absent on key 0)][u32 kind][32 bytes interpolation][value].
fn track_key0(d: &[u8], n: usize) -> Option<Vec<f64>> {
    if d.len() < 156 + 36 + 8 * n {
        return None;
    }
    let le = {
        let be = u32::from_be_bytes([d[8], d[9], d[10], d[11]]);
        !(1..100_000).contains(&be)
    };
    let r = Rec { d, le };
    let v: Vec<f64> = (0..n).map(|i| r.f64(156 + 36 + 8 * i)).collect();
    v.iter().all(|x| x.is_finite()).then_some(v)
}

/// Rotation matrix (row-vector convention rows) from a quaternion (x, y, z, w).
fn quat_rows(q: [f32; 4]) -> Mat3 {
    let [x, y, z, w] = q;
    let r0 = Vec3::new(1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w));
    let r1 = Vec3::new(2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w));
    let r2 = Vec3::new(2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y));
    // As a column-vector glam matrix, the record's row i becomes column i.
    Mat3::from_cols(r0, r1, r2)
}

const PLACED: &[&str] = &["C3dSphere", "C3dCube", "C3dSlab", "C3dCylinder", "C3dCone", "C3dPlane", "C3dHeightField"];

/// Build a renderable scene from a .br3 file.
pub fn import(bytes: Vec<u8>) -> Result<Import, String> {
    let comp = Composite::parse(bytes)?;
    let raw = comp.objects();
    let mut notes = Vec::new();
    let mut objects = Vec::new();
    let mut cams: Vec<BrCamera> = Vec::new();
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    let mut skipped: HashMap<String, usize> = HashMap::new();
    let mut sky = Sky::default();
    let mut have_sky = false;

    // Materials, by block id: an object's material is the next material record after it.
    let materials: Vec<(u32, &RawObject)> =
        raw.iter().filter(|o| o.class == "C3dBaseMaterial").map(|o| (o.id, o)).collect();
    let placed_ids: Vec<u32> = raw.iter().filter(|o| PLACED.contains(&o.class.as_str()) || o.class.starts_with("C3d") && o.class.ends_with("Type")).map(|o| o.id).collect();
    let material_for = |id: u32| -> Option<BrMaterial> {
        let next_obj = placed_ids.iter().copied().filter(|&p| p > id).min().unwrap_or(u32::MAX);
        materials.iter().find(|(mid, _)| *mid > id && *mid < next_obj).and_then(|(_, o)| read_material(&o.data))
    };
    let mut matched = 0;

    // Object tracks (Obj_e*) are written just before the record they animate.
    let mut pending: HashMap<String, Vec<u8>> = HashMap::new();
    let mut animated = 0;
    for o in &raw {
        if o.class.starts_with("Obj_e") {
            pending.insert(o.class.clone(), o.data.clone());
            continue;
        }
        let tracks = std::mem::take(&mut pending);
        match o.class.as_str() {
            "C3dBaseCamera" if o.data.len() >= 0x30c && std::env::var("HOODOO_CAMNAME").map_or(o.name == "perspective", |n| n == "*" || o.name == n) => {
                let r = Rec { d: &o.data, le: best_endian(&o.data, camera_score) };
                let (m, t) = r.placement();
                let cam = BrCamera {
                    pos: t,
                    fwd: m.z_axis.normalize(),
                    up: m.y_axis.normalize(),
                    fov: r.f64(0x2d4) as f32,
                    zoom: (r.f64(0x2fc) as f32, r.f64(0x304) as f32),
                    pan: (r.f64(0x2ec) as f32, r.f64(0x2f4) as f32),
                };
                cams.push(cam);
            }
            "C3dSunLight" if o.data.len() >= SUN_VECTOR + 24 => {
                let le = best_endian(&o.data, |r| {
                    let v = r.vec3(SUN_VECTOR);
                    (v.is_finite() && (v.length() - 1.0).abs() < 0.05) as i32 * 2 + unit(r.col(SUN_COLOR)) as i32
                });
                let r = Rec { d: &o.data, le };
                let v = r.vec3(SUN_VECTOR);
                if v.is_finite() && v.length() > 0.1 {
                    sky.sun_dir = v.normalize();
                }
                let c = r.col(SUN_COLOR);
                if unit(c) {
                    sky.sun_color = c * 1.1;
                }
                let _halo = r.col(SUN_HALO);
            }
            "C3dBaseSky" if o.data.len() >= SKY_FOG + 8 => {
                let r = Rec { d: &o.data, le: best_endian(&o.data, sky_score) };
                if sky_score(&r) >= 10 {
                    have_sky = true;
                    sky.haze_color = r.col(SKY_HAZE_COLOR);
                    sky.fog_color = r.col(SKY_FOG_COLOR);
                    sky.fog_height = r.f64(SKY_FOG_HEIGHT) as f32;
                    sky.fog_density = r.f64(SKY_FOG) as f32 * 4.0;
                    let amb_int = r.f64(SKY_AMBIENT_INT) as f32;
                    sky.ambient = r.col(SKY_AMBIENT) * if within(amb_int as f64, 0.0, 4.0) { amb_int } else { 1.0 } * 0.35;
                    sky.cloud_cover = (r.f64(SKY_COVER) as f32 * 0.6).clamp(0.0, 0.95);
                    let haze = r.f64(SKY_HAZE) as f32;
                    sky.haze_density = haze; // scaled by scene size below
                    sky.bryce = Some(crate::sky::BryceDome {
                        sky_color: r.col(SKY_COLOR),
                        horizon_color: r.col(SKY_HORIZON),
                        haze_amount: haze,
                        cloud_color: r.col(SKY_CIRRUS),
                    });
                    notes.push(format!(
                        "sky: colour {:.2} horizon {:.2} haze {:.2} {:.2} fog {:.3}@{:.2}",
                        r.col(SKY_COLOR), r.col(SKY_HORIZON), haze, sky.haze_color, r.f64(SKY_FOG), sky.fog_height
                    ));
                }
            }
            c if PLACED.contains(&c) => {
                let Some(le) = record_endian(&o.data) else { continue };
                if o.data.len() < 0x1dc {
                    continue;
                }
                let r = Rec { d: &o.data, le };
                // World part (M2, t2): from the time-0 keyframes when the object is animated.
                let (mut m2, mut t2) = (r.mat3(0x17c), r.vec3(0x1c4));
                if let Some(p) = tracks.get("Obj_ePosition").and_then(|d| track_key0(d, 3)) {
                    let q = tracks.get("Obj_eOrient").and_then(|d| track_key0(d, 4)).unwrap_or(vec![0.0, 0.0, 0.0, 1.0]);
                    let sc = tracks.get("Obj_eScale").and_then(|d| track_key0(d, 3));
                    if let Some(sc) = sc {
                        let rot = quat_rows([q[0] as f32, q[1] as f32, q[2] as f32, q[3] as f32]);
                        // rows = diag(S) * R  ->  columns scaled
                        m2 = Mat3::from_cols(rot.x_axis * sc[0] as f32, rot.y_axis * sc[1] as f32, rot.z_axis * sc[2] as f32);
                        t2 = Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
                        animated += 1;
                    }
                }
                let (m, t) = if c == "C3dHeightField" {
                    (m2, t2)
                } else {
                    let (m1, t1) = (r.mat3(0x11c), r.vec3(0x164));
                    // Primitives are defined in a 2-unit cube [-1, 1]^3 (our shapes use [-0.5, 0.5]).
                    let k = std::env::var("HOODOO_PRIMK").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
                    (m2 * m1 * k, m2 * t1 + t2)
                };
                let shape = match c {
                    "C3dSphere" => Shape::Sphere { center: Vec3::ZERO, radius: 0.5 },
                    "C3dCube" | "C3dSlab" => Shape::Cube { min: Vec3::splat(-0.5), max: Vec3::splat(0.5) },
                    "C3dCylinder" => Shape::Cylinder,
                    "C3dCone" => Shape::Cone,
                    "C3dPlane" => Shape::Plane { y: 0.0 },
                    _ => {
                        let Some(field) = heightfield(&r) else {
                            *skipped.entry("C3dHeightField (unknown grid)".into()).or_default() += 1;
                            continue;
                        };
                        Shape::Terrain(TerrainShape::new(field, Vec3::splat(-0.5), Vec3::ONE))
                    }
                };
                let Some(x) = Xform::from_world(m, t) else { continue };
                if c != "C3dPlane" {
                    for a in [-0.5f32, 0.5] {
                        for b in [-0.5f32, 0.5] {
                            for e in [-0.5f32, 0.5] {
                                let p = m * Vec3::new(a, b, e) + t;
                                lo = lo.min(p);
                                hi = hi.max(p);
                            }
                        }
                    }
                }
                let material = match material_for(o.id) {
                    Some(bm) => {
                        matched += 1;
                        let mut mat = bm.to_material();
                        // Terrains are almost always texture-driven; until procedural textures are
                        // decoded, keep altitude colouring but tint it with the material colour.
                        if c == "C3dHeightField" {
                            let y0 = t.y - m.y_axis.length() * 0.5;
                            let y1 = t.y + m.y_axis.length() * 0.5;
                            let mut mm = Material::mountain(y0, y1);
                            mm.ambient = mat.ambient.max(0.2);
                            mat = mm;
                        }
                        mat
                    }
                    None => {
                        if c == "C3dHeightField" {
                            let y0 = t.y - m.y_axis.length() * 0.5;
                            let y1 = t.y + m.y_axis.length() * 0.5;
                            Material::mountain(y0, y1)
                        } else {
                            // Bryce's default material: flat mid grey.
                            Material::matte(Vec3::splat(0.5))
                        }
                    }
                };
                objects.push(Object { name: o.name.clone(), shape, material, xform: Some(x) });
            }
            "C3dBaseCamera" | "C3dSunLight" | "C3dTexture" | "C3dBaseMaterial" | "C3dBaseSky" | "C3dObjList"
            | "C3dRootObjList" | "brycedocset" => {}
            other if other.contains("_e") || other.starts_with("Light_") => {}
            other => *skipped.entry(other.to_string()).or_default() += 1,
        }
    }

    let extent = if lo.x < hi.x { (hi - lo).length().max(1.0) } else { 50.0 };
    if have_sky {
        // Haze reaches about 1 - e^-1 of the haze colour across ~a third of the scene at amount 1.
        sky.haze_density = sky.haze_density * 3.0 / extent;
        sky.fog_density /= extent.max(1.0) * 0.05;
    } else {
        sky.haze_density = 0.15 / extent;
    }
    sky.cloud_height = extent * 3.0;
    sky.cloud_scale = extent * 6.0;

    // Several "perspective" records exist (live view + stored views). HOODOO_CAM picks one for testing.
    let pick: usize = std::env::var("HOODOO_CAM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    // The rendered camera is the first "director" record; "perspective" is a fallback.
    let camera = match cams.get(pick).or(cams.first()) {
        Some(c) if c.pos.is_finite() && c.fwd.is_finite() => {
            let ok = |v: f32| v.is_finite() && v.abs() > 1e-3 && v.abs() < 100.0;
            let zoom = if ok(c.zoom.0) && ok(c.zoom.1) { c.zoom } else { (1.0, 1.0) };
            let pan = if c.pan.0.is_finite() && c.pan.1.is_finite() && c.pan.0.abs() < 10.0 && c.pan.1.abs() < 10.0 { c.pan } else { (0.0, 0.0) };
            let mode = std::env::var("HOODOO_PANZOOM").unwrap_or_else(|_| "1".into());
            let (zoom, pan) = if mode == "0" { ((1.0, 1.0), (0.0, 0.0)) } else { (zoom, pan) };
            notes.push(format!(
                "camera {}/{} at {:.2}, looking {:.2}, fov {:.1}°, zoom {:.3?}, pan {:.3?}",
                pick, cams.len(), c.pos, c.fwd, c.fov.to_degrees(), zoom, pan
            ));
            Camera {
                position: c.pos,
                target: c.pos + c.fwd,
                fov_deg: c.fov.to_degrees(),
                fov_horizontal: std::env::var("HOODOO_FOVV").is_err(),
                up: c.up.is_finite().then_some(c.up),
                zoom,
                pan,
            }
        }
        _ => {
            notes.push("no usable perspective camera; framing the scene".into());
            let c = (lo + hi) * 0.5;
            Camera::look(c + Vec3::new(0.0, extent * 0.3, -extent), c, 60.0)
        }
    };
    notes.push(format!("{} objects imported, {} with their own material, {} posed from keyframes", objects.len(), matched, animated));
    let mut sk: Vec<_> = skipped.into_iter().collect();
    sk.sort();
    for (k, n) in sk {
        notes.push(format!("not yet supported: {k} ×{n}"));
    }
    Ok(Import { scene: Scene { objects, sky, camera }, notes })
}

/// Terrain record: 900-byte header then an N×N grid of 16-bit heights.
fn heightfield(r: &Rec) -> Option<HeightField> {
    let n2 = (r.d.len().checked_sub(900)?) / 2;
    let n = (n2 as f64).sqrt() as usize;
    if n < 2 || n * n != n2 || (r.d.len() - 900) % 2 != 0 {
        return None;
    }
    let mut f = HeightField::flat(n);
    for i in 0..n * n {
        f.h[i] = r.u16(900 + 2 * i) as f32 / 65535.0;
    }
    Some(f)
}
