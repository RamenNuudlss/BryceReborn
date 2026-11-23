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
                if (ia == 0 && ib == 0) || ia >= self.table_len || ib >= self.table_len {
                    continue;
                }
                let raw: Vec<u8> = e[12..44].iter().take_while(|&&c| c != 0).copied().collect();
                if raw.is_empty() || raw.iter().any(|&c| !(32..127).contains(&c)) {
                    continue;
                }
                out.push(RawObject {
                    class: class.clone(),
                    name: String::from_utf8_lossy(&raw).into_owned(),
                    data: self.block(ib).to_vec(),
                });
            }
        }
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

fn grey() -> Material {
    Material::matte(Vec3::splat(0.75))
}

/// Build a renderable scene from a .br3 file. Geometry, transforms, camera and sun are read
/// from the file; materials and sky colours are not decoded yet and use stand-ins.
pub fn import(bytes: Vec<u8>) -> Result<Import, String> {
    let comp = Composite::parse(bytes)?;
    let raw = comp.objects();
    let le = raw.iter().find_map(|o| record_endian(&o.data)).unwrap_or(true);
    let mut notes = vec![format!("{} byte order", if le { "PC (little-endian)" } else { "Mac (big-endian)" })];
    let mut objects = Vec::new();
    let mut camera = None;
    let mut sun = None;
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    let mut skipped: HashMap<String, usize> = HashMap::new();

    for o in &raw {
        let r = Rec { d: &o.data, le };
        let placed = o.data.len() >= 0x1dc && record_endian(&o.data).is_some();
        match o.class.as_str() {
            "C3dBaseCamera" if o.name == "perspective" && o.data.len() >= 0x2dc => {
                let (m, t) = r.placement();
                let fwd = m.z_axis.normalize();
                let fov = if o.data.len() > 0x2dc { r.f64(0x2d4) as f32 } else { 1.0472 };
                camera = Some((t, fwd, fov));
            }
            "C3dSunLight" if o.data.len() >= 0x374 => {
                let v = r.vec3(0x35c);
                if v.length() > 0.1 {
                    sun = Some(v.normalize());
                }
            }
            "C3dSphere" | "C3dCube" | "C3dSlab" | "C3dCylinder" | "C3dCone" | "C3dPlane" | "C3dHeightField"
                if placed =>
            {
                let (m, t) = r.placement();
                let shape = match o.class.as_str() {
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
                        // The grid's own M1 maps samples into the unit cube; fold it into the box.
                        Shape::Terrain(TerrainShape::new(field, Vec3::splat(-0.5), Vec3::ONE))
                    }
                };
                let (m, t) = if o.class == "C3dHeightField" {
                    // M1 for terrains is the grid-to-unit scale handled above; keep only M2 + t2.
                    (r.mat3(0x17c), r.vec3(0x1c4))
                } else {
                    (m, t)
                };
                let Some(x) = Xform::from_world(m, t) else { continue };
                if o.class != "C3dPlane" {
                    for c in [-0.5f32, 0.5] {
                        for d in [-0.5f32, 0.5] {
                            for e in [-0.5f32, 0.5] {
                                let p = m * Vec3::new(c, d, e) + t;
                                lo = lo.min(p);
                                hi = hi.max(p);
                            }
                        }
                    }
                }
                let lname = o.name.to_lowercase();
                let material = if o.class == "C3dHeightField" {
                    let y0 = t.y - m.y_axis.length() * 0.5;
                    let y1 = t.y + m.y_axis.length() * 0.5;
                    Material::mountain(y0, y1)
                } else if lname.contains("water") || lname.contains("ocean") || lname.contains("sea") {
                    Material::water()
                } else {
                    grey()
                };
                objects.push(Object { name: o.name.clone(), shape, material, xform: Some(x) });
            }
            "C3dBaseCamera" | "C3dSunLight" | "C3dTexture" | "C3dBaseMaterial" | "C3dBaseSky" | "C3dObjList"
            | "C3dRootObjList" | "brycedocset" => {}
            other => *skipped.entry(other.to_string()).or_default() += 1,
        }
    }

    let mut sky = Sky::default();
    if let Some(s) = sun {
        sky.sun_dir = s;
    }
    let extent = if lo.x < hi.x { (hi - lo).length().max(1.0) } else { 50.0 };
    sky.haze_density = 0.15 / extent;
    sky.cloud_height = extent * 3.0;
    sky.cloud_scale = extent * 6.0;

    let camera = match camera {
        Some((pos, fwd, fov_h)) => {
            notes.push(format!("camera at {pos:.2}, looking {fwd:.2}, fov {:.0}°", fov_h.to_degrees()));
            // Bryce's field of view is horizontal; the renderer's is vertical at 4:3.
            let fov_v = 2.0 * ((fov_h * 0.5).tan() / (4.0 / 3.0)).atan();
            Camera { position: pos, target: pos + fwd, fov_deg: fov_v.to_degrees() }
        }
        None => {
            notes.push("no perspective camera found; framing the scene".into());
            let c = (lo + hi) * 0.5;
            Camera { position: c + Vec3::new(0.0, extent * 0.3, -extent), target: c, fov_deg: 45.0 }
        }
    };
    notes.push(format!("{} objects imported", objects.len()));
    let mut sk: Vec<_> = skipped.into_iter().collect();
    sk.sort();
    for (k, n) in sk {
        notes.push(format!("not yet supported: {k} ×{n}"));
    }
    notes.push("materials and sky colours are stand-ins until those records are decoded".into());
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
