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
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct RawObject {
    pub class: String,
    pub name: String,
    /// Block id of the record; ids follow creation order (an object's material comes right after it).
    pub id: u32,
    /// Runtime pointer from the instance slot; object lists refer to records by it.
    pub ptr: u32,
    pub data: Vec<u8>,
}

pub struct Composite {
    data: Vec<u8>,
    blocks: HashMap<u32, (usize, usize)>,
    /// Blocks stored in pieces, joined (see parse).
    chained: HashMap<u32, Vec<u8>>,
    table_len: u32,
}

fn be32(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

/// How many of the file's blocks lie past its end: 0 for every whole scene, more for one that was
/// cut short (a broken copy or download), of which `Composite::parse` reads what is there.
pub fn missing_blocks(d: &[u8]) -> usize {
    let (mut table, mut missing, mut guard) = (FIRST_TABLE, 0, 0);
    while table != 0 && guard < 4096 {
        let size = if table + 12 <= d.len() { be32(d, table + 4) as usize } else { usize::MAX };
        if size == usize::MAX || table + 12 + size > d.len() {
            return missing + 1;
        }
        missing += (0..size / 12)
            .filter(|j| {
                let o = table + 12 + 12 * j;
                let (n, at) = (be32(d, o + 4) as usize, be32(d, o + 8) as usize);
                n > 0 && at + 12 + n > d.len()
            })
            .count();
        table = be32(d, table + 8) as usize;
        guard += 1;
    }
    missing
}

const FIRST_TABLE: usize = 0x290;
const REGISTRY_BLOCK: u32 = 17;

impl Composite {
    pub fn parse(data: Vec<u8>) -> Result<Self, String> {
        if data.len() < 0x1000 || &data[..4] != b"CCmF" {
            return Err("not a MetaTools composite file (missing CCmF header)".into());
        }
        let mut c = Composite { data, blocks: HashMap::new(), chained: HashMap::new(), table_len: 0 };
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
        // A block can be stored in pieces: its header (alloc, size, next) gives the size of the
        // piece that follows and the file offset of the next piece's header, while the table
        // entry gives the whole size. Sky Presets.bsk stores the previews of "The Big Sky" and
        // "A Midsummer Afternoon" so (headers at 64029: size 0x184a, next 0x113ec of 17620; 113017:
        // 0x38b0, next 0x20981 of 24546); read flat, a preset record sits in the middle of the
        // picture. REBORN_BLOCKCHAIN=0 reads every block flat.
        if std::env::var("REBORN_BLOCKCHAIN").as_deref() != Ok("0") {
            let ids: Vec<u32> = c.blocks.keys().copied().collect();
            for id in ids {
                let (off, size) = c.blocks[&id];
                let (piece, mut link) = (be32(&c.data, off + 4) as usize, be32(&c.data, off + 8) as usize);
                if piece >= size || link == 0 {
                    continue;
                }
                let mut out = c.data[off + 12..off + 12 + piece].to_vec();
                let mut guard = 0;
                while out.len() < size && link != 0 && link + 12 <= c.data.len() && guard < 64 {
                    let n = (be32(&c.data, link + 4) as usize).min(size - out.len());
                    if link + 12 + n > c.data.len() {
                        break;
                    }
                    out.extend_from_slice(&c.data[link + 12..link + 12 + n]);
                    link = be32(&c.data, link + 8) as usize;
                    guard += 1;
                }
                if out.len() == size {
                    c.chained.insert(id, out);
                }
            }
        }
        Ok(c)
    }

    fn add(&mut self, id: u32, size: usize, off: usize) {
        if size > 0 && off + 12 + size <= self.data.len() {
            self.blocks.insert(id, (off, size));
        }
    }

    /// File offset and size of a block's payload.
    pub fn block_range(&self, id: u32) -> Option<(usize, usize)> {
        self.blocks.get(&id).map(|&(off, size)| (off + 12, size))
    }

    /// The file with every scene-object record (shapes, groups, object lists: "C3d" classes other
    /// than materials, textures, sky and sun) outside block ids lo..=hi dropped from its class
    /// list, so `import` reads only those. A preset file keeps each preset's records together,
    /// ending at its descriptor (Boolean Objects.obp: 161..213 for "Boolean Lesson #1"); the
    /// tracks, textures and materials they use may sit earlier and are kept.
    pub fn keep_objects(&self, lo: u32, hi: u32) -> Vec<u8> {
        let out = self.only_objects(&|_, ib| (lo..=hi).contains(&ib));
        // The original reads the preset's own list and what hangs on it (0x4c2310), wherever that
        // stands. Not all in the range belongs: "Tutorial Terrain 1" has the parts of an umbrella
        // among its blocks, Boolean Objects' Picture Frame, Column Base and Surfboard a whole second
        // copy; and the umbrella's two outermost groups are among the terrain's blocks: without
        // them it stood upright in the middle (real/ph1, ph2). REBORN_PRESET_LOOSE: the range, as before.
        if crate::envflag::flag("REBORN_PRESET_LOOSE") {
            return out;
        }
        let Some(w) = crate::br3write::Writer::new(self.data.clone()) else { return out };
        let on = crate::br3write::blocks_of_list(&w, lo, hi);
        if on.is_empty() {
            return out;
        }
        self.only_objects(&|class, ib| on.contains(&ib) || class == "C3dBaseCamera" && (lo..=hi).contains(&ib))
    }

    fn only_objects(&self, wanted: &dyn Fn(&str, u32) -> bool) -> Vec<u8> {
        let mut out = self.data.clone();
        // Pictures (C3dCImage) are shared the same way: in Rocks&Trees.obp the tree "Square 1"
        // (blocks 4600..4623) shows an image saved with an earlier preset, and dropping it left
        // the tree flat black (the asset test). REBORN_PRESET_DROPIMAGES: dropped, as before.
        let keep: &[&str] = if crate::envflag::flag("REBORN_PRESET_DROPIMAGES") {
            &["C3dBaseMaterial", "C3dTexture", "C3dBaseSky", "C3dSunLight"]
        } else {
            &["C3dBaseMaterial", "C3dTexture", "C3dBaseSky", "C3dSunLight", "C3dCImage"]
        };
        for (class, _, list) in self.classes() {
            if !class.starts_with("C3d") || keep.contains(&class.as_str()) {
                continue;
            }
            let Some(&(off, size)) = self.blocks.get(&list) else { continue };
            // File offset of each payload byte, following the pieces of a chained list.
            let mut at: Vec<usize> = Vec::with_capacity(size);
            let (mut o, mut n) = (off, (be32(&self.data, off + 4) as usize).min(size));
            let mut guard = 0;
            loop {
                at.extend(o + 12..o + 12 + n);
                let link = be32(&self.data, o + 8) as usize;
                if at.len() >= size || link == 0 || link + 12 > self.data.len() || guard > 64 {
                    break;
                }
                o = link;
                n = (be32(&self.data, o + 4) as usize).min(size - at.len());
                guard += 1;
            }
            if at.len() < size {
                at = (off + 12..off + 12 + size).collect();
            }
            let block = self.block(list);
            for k in 0..size / 60 {
                let ib = be32(block, 60 * k + 8);
                if ib != 0 && !wanted(&class, ib) {
                    for j in 0..4 {
                        out[at[60 * k + j]] = 0;
                    }
                }
            }
        }
        out
    }

    /// Whether the block is stored in pieces (its block_range is only the first piece).
    pub fn is_chained(&self, id: u32) -> bool {
        self.chained.contains_key(&id)
    }

    pub fn block(&self, id: u32) -> &[u8] {
        if let Some(v) = self.chained.get(&id) {
            return v;
        }
        match self.blocks.get(&id) {
            Some(&(off, size)) => &self.data[off + 12..off + 12 + size],
            None => &[],
        }
    }

    /// Animation settings: the document block that starts 0x1e0, 0x168, 0xf0, 0xb4 (416 bytes).
    /// f32 fields at 0x3c: duration, frames per second, current time, range start, range end.
    pub fn anim_settings(&self) -> Option<[f32; 5]> {
        let (d, le) = self.doc_block()?;
        // Bryce opens a document at its saved current time and renders there (its time display
        // after opening: dockworld4 00:00:05.03, i.e. 5 s + 3 frames at 12 fps; eteggs 4.00).
        // REBORN_ANIMSIZE restores the older rule (time 0 unless the document is 480x360).
        if crate::envflag::flag("REBORN_ANIMSIZE") && self.doc_size() != Some((480, 360)) {
            return None;
        }
        let w = |o: usize| {
            let b = [d[o], d[o + 1], d[o + 2], d[o + 3]];
            if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
        };
        Some(std::array::from_fn(|i| f32::from_bits(w(0x3c + 4 * i))))
    }

    /// The document settings block (416 bytes) and whether it is little-endian. It starts with
    /// the document resolution (width, height) and has 0x23bf at word 14.
    pub fn doc_block(&self) -> Option<(&[u8], bool)> {
        for &(off, size) in self.blocks.values() {
            // 416 bytes in most files; older files (statue) carry a shorter block with 0x3bf at word 14.
            if !(64..=416).contains(&size) {
                continue;
            }
            let d = &self.data[off + 12..off + 12 + size];
            for le in [false, true] {
                let w = |o: usize| {
                    let b = [d[o], d[o + 1], d[o + 2], d[o + 3]];
                    if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
                };
                // Word 14 is the render flag word: 0x3bf plus 0x2000 (antialiasing) and / or 0x4000 (adaptive
                // on-screen renderer). Files with 0x63bf were not recognised before, which lost their saved
                // current time (animatematcompleted: 2.04 s).
                if w(56) & !DOC_FLAGS == 0x1bf && (16..=8192).contains(&w(0)) && (16..=8192).contains(&w(4)) {
                    return Some((d, le));
                }
            }
        }
        None
    }

    /// Word 8 of the document settings block, the one after the repeated height and width. With
    /// the scene's companion .bmp beside it, the original renders the scene by itself after
    /// opening it when this is not zero and shows the .bmp when it is zero; it then writes 0x10
    /// here (the only byte of the file that changes) and a .bmp of the picture shown. 0x10 in 46
    /// of the sample scenes, 2 in b3dboxanim, 0 in 36. Real duck with a .bmp present: the word
    /// at 1, 4, 8, 0x10, 0x20 or 0x100 is rendered, at 0 the .bmp shows (real/ow_*, real/e1..e4).
    pub fn open_render_word(&self) -> Option<u32> {
        let (d, le) = self.doc_block()?;
        let b = [*d.get(32)?, *d.get(33)?, *d.get(34)?, *d.get(35)?];
        Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
    }

    /// The saved on-screen render: (width, height, flag word) from the document settings block (words 2, 3
    /// and 14). gdb (workdata/renderflags.sh, 0x42e172): the flag word in memory is 0x23bf for b3dboxanim
    /// and 0x63bf for animatecamera / camerascene, the same word as in their files.
    pub fn screen_render(&self) -> Option<(usize, usize, u32)> {
        for &(off, size) in self.blocks.values() {
            if !(64..=416).contains(&size) {
                continue;
            }
            let d = &self.data[off + 12..off + 12 + size];
            for le in [false, true] {
                let w = |o: usize| {
                    let b = [d[o], d[o + 1], d[o + 2], d[o + 3]];
                    if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
                };
                if w(56) & !DOC_FLAGS == 0x1bf && (16..=8192).contains(&w(0)) && (16..=8192).contains(&w(4)) && (1..=8192).contains(&w(8)) && (1..=8192).contains(&w(12)) {
                    return Some((w(8) as usize, w(12) as usize, w(56)));
                }
            }
        }
        None
    }

    /// The document's render sample setting: word 20 of the settings block (0 when the block is shorter).
    /// gdb on Render to Disk (workdata/diskmode.sh, rc+0x84 at 0x5d8c59; the offsets per mode are the
    /// table of 0x5d8c50, docs/re-notes/final-stage.md 3.3): word 0 gives sample mode 1, the pixel centre
    /// (bouncingbal, storm); word 1 gives mode 0, the pixel's corner (watertest, skeletondream, earth);
    /// word 2 gives mode 5 with a 4x4 jittered grid (statue).
    pub fn sample_word(&self) -> u32 {
        let Some((d, le)) = self.doc_block() else { return 0 };
        if d.len() < 84 {
            return 0;
        }
        let b = [d[80], d[81], d[82], d[83]];
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    }

    /// Words 20, 21 and 22 of the settings block (see `Scene::render_opts`).
    pub fn render_opts(&self) -> Option<[u32; 3]> {
        let (d, le) = self.doc_block()?;
        if d.len() < 92 {
            return None;
        }
        let w = |o: usize| {
            let b = [d[o], d[o + 1], d[o + 2], d[o + 3]];
            if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
        };
        Some([w(80), w(84), w(88)])
    }

    /// Document resolution (Document Setup), from the settings block.
    pub fn doc_size(&self) -> Option<(u32, u32)> {
        let (d, le) = self.doc_block()?;
        let w = |o: usize| {
            let b = [d[o], d[o + 1], d[o + 2], d[o + 3]];
            if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
        };
        Some((w(0), w(4)))
    }

    /// The whole file.
    pub fn raw(&self) -> &[u8] {
        &self.data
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
        let mut out = self.objects_by_slot();
        out.sort_by_key(|o| o.id);
        out
    }

    /// The records class by class, each class's in the order of its instance list's slots,
    /// which is the order Bryce holds them in once loaded (a preset library's materials:
    /// see reborn-app's `objlib::mat_file_preset`).
    pub fn objects_by_slot(&self) -> Vec<RawObject> {
        let mut out = Vec::new();
        for (class, _, list) in self.classes() {
            // A square spotlight's class is in the file's registry as "C3dPyrLightType": real
            // duck saved with a new one (real/sq_s, and real/spot_s beside a C3dConeLight) has
            // that entry with the one record "Square Spotlight 1". Read under the name the rest
            // of this file knows the class by. Before, such a light was not read at all.
            // REBORN_NOPYRLIGHT: left unread, as before.
            let class = if class == "C3dPyrLightType" && !crate::envflag::flag("REBORN_NOPYRLIGHT") { "C3dPyramidLight".to_string() } else { class };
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
                out.push(RawObject { class: class.clone(), name: name.unwrap_or_default(), id: ib, ptr: be32(e, 0), data: data.to_vec() });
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
    pub fn u32(&self, o: usize) -> u32 {
        let b = [self.d[o], self.d[o + 1], self.d[o + 2], self.d[o + 3]];
        if self.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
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
    pub fn dvec3(&self, o: usize) -> glam::DVec3 {
        glam::DVec3::new(self.f64(o), self.f64(o + 8), self.f64(o + 16))
    }
    pub fn dmat3(&self, o: usize) -> glam::DMat3 {
        glam::DMat3::from_cols(self.dvec3(o), self.dvec3(o + 24), self.dvec3(o + 48))
    }
    /// Object-to-world: world = A * local + t.
    pub fn placement(&self) -> (Mat3, Vec3) {
        let (m1, t1, m2, t2) = (self.mat3(0x11c), self.vec3(0x164), self.mat3(0x17c), self.vec3(0x1c4));
        (m2 * m1, m2 * t1 + t2)
    }
}

/// An object's family colour, used for its wireframe: record word 0x1e0 as 0x00RRGGBB (the family number
/// is at 0x1dc). oldcanyon: family 1 0x000000 (black terrain lines in the real wireframe view), family 2
/// 0x0000ff (the blue dome); calypso: 0x005fde blue dishes, 0x640080 purple ground terrain.
/// REBORN_WIRE_NOFAMILY: every object in the view's default colour.
pub fn family_colour(d: &[u8], le: bool) -> Option<[u8; 3]> {
    if d.len() < 0x1e4 || crate::envflag::flag("REBORN_WIRE_NOFAMILY") {
        return None;
    }
    let b = [d[0x1e0], d[0x1e1], d[0x1e2], d[0x1e3]];
    let v = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// Fold a removed group's placement into a member group's record (ungroup on save): the child's
/// M2 / t2 become Mo·M2 and Mo·t2 + To, (Mo, To) the parent's combined placement, so the child
/// stays where it was (real/ugrp2: Group 3's record rewritten at 0x17c..0x1db when Group 4 goes).
pub fn fold_group_placement(child: &mut [u8], parent: &[u8]) -> bool {
    if child.len() < 0x1dc || parent.len() < 0x1dc {
        return false;
    }
    let p = Rec { d: parent, le: record_le("C3dGroupType", parent) };
    let (mo, to) = (p.dmat3(0x17c) * p.dmat3(0x11c), p.dmat3(0x17c) * p.dvec3(0x164) + p.dvec3(0x1c4));
    let le = record_le("C3dGroupType", child);
    let c = Rec { d: child, le };
    let (m2, t2) = (mo * c.dmat3(0x17c), mo * c.dvec3(0x1c4) + to);
    if !m2.is_finite() || !t2.is_finite() {
        return false;
    }
    for i in 0..3 {
        for j in 0..3 {
            put_f64(child, 0x17c + 24 * i + 8 * j, m2.col(i)[j], le);
        }
        put_f64(child, 0x1c4 + 8 * i, t2[i], le);
    }
    true
}

/// Whether Bryce draws corner triangles on a group's box: the group wire (0x54f1e0) adds them when
/// 0x54d210 counts a direct member whose flags (runtime +0x87c; record word 0x110) have bit 0x8
/// set, bit 0x4 clear, and that passes its own check: a group recursively, any other object its
/// vtable +0x174 (0x5b8fa0, true for primitives, terrains and meshes). Real
/// arrangingobjectscompleted (segprobe.sh): the two groups holding Cone 1 and Cone 3 (0x110 =
/// 0x10000048) have 36 segments, the others 12. REBORN_WIRE_NOTICKS: never.
fn group_has_ticks(g: u32, raw: &[RawObject], parent: &HashMap<u32, u32>, depth: usize) -> bool {
    if depth > 32 || crate::envflag::flag("REBORN_WIRE_NOTICKS") {
        return false;
    }
    raw.iter().filter(|m| parent.get(&m.ptr) == Some(&g) && m.data.len() >= 0x114).any(|m| {
        let le = record_endian(&m.data).unwrap_or(false);
        let b: [u8; 4] = m.data[0x110..0x114].try_into().unwrap();
        let f = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
        let ok = f & 0x4 == 0 && f & 0x38 != 0 && (m.class != "C3dGroupType" || group_has_ticks(m.ptr, raw, parent, depth + 1));
        ok && f & 0x8 != 0
    })
}

/// Whether a placed record was saved selected: bit 0 of word 0x10c in the record's byte order
/// (real/famsave: the selected new sphere 0x08000041, the others 0x08000040; real/ugrp2: Cone 3
/// 0x40 -> 0x41 when saved selected). None: not a placed record.
pub fn selected_bit(d: &[u8]) -> Option<bool> {
    let le = record_endian(d)?;
    let b: [u8; 4] = d.get(0x10c..0x110)?.try_into().ok()?;
    Some((if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) & 1 != 0)
}

/// Whether a placed record is Locked (Object Attributes): bit 1 of word 0x110. real/lock1: a new
/// ellipsoid in the duck scene, Locked ticked and saved, goes from 0x00000000 to 0x00000002 there
/// (and 0x10c gains 0x02); lighttut's Terrain 1, light house base, Cylinder 1 and Torus 1 carry it.
pub fn locked_bit(d: &[u8]) -> Option<bool> {
    let le = record_endian(d)?;
    let b: [u8; 4] = d.get(0x110..0x114)?.try_into().ok()?;
    Some((if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) & 2 != 0)
}

/// The word at `at` of a placed record.
fn placed_word(d: &[u8], at: usize) -> Option<u32> {
    let le = record_endian(d)?;
    let b: [u8; 4] = d.get(at..at + 4)?.try_into().ok()?;
    Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
}

/// A group record's saved-selection bit, bit 0 of its word 0x10c as for objects. Groups carry no
/// "base" tag, so the byte order comes from the placement (real/gsel, arrangingobjectscompleted:
/// the umbrella's Group 4 selected and saved, 0x40 -> 0x41; its members' own bits stay clear).
pub fn group_selected_bit(d: &[u8]) -> Option<bool> {
    if d.len() < 0x1dc {
        return None;
    }
    let le = record_le("C3dGroupType", d);
    let b: [u8; 4] = d[0x10c..0x110].try_into().ok()?;
    Some((if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) & 1 != 0)
}

/// Set or clear a group record's saved-selection bit (see `group_selected_bit`).
pub fn put_group_selected_bit(d: &mut [u8], on: bool) {
    if d.len() >= 0x1dc {
        let le = record_le("C3dGroupType", d);
        put_selected_bit(d, 0, le, on);
    }
}

/// Make the record at `r` (`len` bytes: a copy of another light of its class, from
/// `br3write::add_object_from`) a light made in the app, as the original saves a new one. Real
/// duck saved with a new radial light, spotlight, square spotlight and parallel light
/// (real/rad_s, spot_s, sq_s, par_s) holds, in each: word 0x108 = 1; 0x10c = 0x08000040 (radial)
/// or 0x14000040 (the others) with bit 0 while selected; 0x110 = 0x1100; the matrix at 0x11c
/// the identity (radial, spot) or twice it (square spot, parallel), zero at 0x164, the identity
/// at 0x17c and the light's centre at 0x1c4; family 3 at 0x1dc and its yellow (252, 239, 7) at
/// 0x1e0; zeros from 0x200; 1 at 0x280, the colour as three floats, the intensity (5.0) and 1.0
/// as doubles at 0x290 and 0x298; zeros to 0x340, the end of a radial light's record; the
/// others have 1 at 0x340 and zeros after it.
pub fn save_new_light(out: &mut [u8], r: usize, len: usize, l: &crate::scene::Light, selected: bool) {
    let Some(le) = out.get(r..r + len).and_then(record_endian) else { return };
    if len < 0x340 {
        return;
    }
    let put = |out: &mut [u8], o: usize, v: u32| out[r + o..r + o + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    put(out, 0x108, 1);
    put(out, 0x10c, if l.kind == crate::scene::LightKind::Radial { 0x0800_0040 } else { 0x1400_0040 } | selected as u32);
    put(out, 0x110, 0x1100);
    let (mw, c) = crate::wire::light_record(l);
    for (i, col) in [mw.x_axis, mw.y_axis, mw.z_axis].iter().enumerate() {
        for j in 0..3 {
            put_f64(out, r + 0x11c + 24 * i + 8 * j, col[j] as f64, le);
            put_f64(out, r + 0x17c + 24 * i + 8 * j, if i == j { 1.0 } else { 0.0 }, le);
        }
    }
    for j in 0..3 {
        put_f64(out, r + 0x164 + 8 * j, 0.0, le);
        put_f64(out, r + 0x1c4 + 8 * j, c[j] as f64, le);
    }
    let w = l.wire.unwrap_or([252, 239, 7]);
    put(out, 0x1dc, 3);
    put(out, 0x1e0, (w[0] as u32) << 16 | (w[1] as u32) << 8 | w[2] as u32);
    out[r + 0x200..r + 0x280].fill(0);
    put(out, 0x280, 1);
    for j in 0..3 {
        put_f32(out, r + 0x284 + 4 * j, l.color[j], le);
    }
    put_f64(out, r + 0x290, l.intensity as f64, le);
    put_f64(out, r + 0x298, 1.0, le);
    out[r + 0x2a0..r + len].fill(0);
    if len >= 0x344 {
        put(out, 0x340, 1);
    }
}

/// Write a file light's new place into its record at `r`: world point p has gone to `e`.0 * p + `e`.1
/// since the file was read, when the light's world matrix and centre were `world`. The light's second
/// matrix and translation and the keys of its tracks change, as `save_edits` changes an object's; the
/// frame of the groups it is in comes from `world` against the record's own placement.
pub fn save_light_place(out: &mut [u8], r: usize, len: usize, tracks: &[Option<(Vec<usize>, bool)>; 3], world: (Mat3, Vec3), e: (Mat3, Vec3)) {
    let Some(le) = out.get(r..r + len).and_then(record_endian) else { return };
    if len < 0x1dc {
        return;
    }
    let v3 = |out: &[u8], o: usize| Vec3::new(f64_at(out, r + o, le) as f32, f64_at(out, r + o + 8, le) as f32, f64_at(out, r + o + 16, le) as f32);
    let m3 = |out: &[u8], o: usize| Mat3::from_cols(v3(out, o), v3(out, o + 24), v3(out, o + 48));
    let (m1, t1, m2, t2) = (m3(out, 0x11c), v3(out, 0x164), m3(out, 0x17c), v3(out, 0x1c4));
    let own = m2 * m1;
    if own.determinant().abs() < crate::scene::tiny_det() {
        return;
    }
    let g = world.0 * own.inverse();
    let gt = world.1 - g * (m2 * t1 + t2);
    if g.determinant().abs() < crate::scene::tiny_det() {
        return;
    }
    let gi = g.inverse();
    let n2 = gi * e.0 * g * m2;
    let nt = gi * (e.0 * (g * t2 + gt) + e.1 - gt);
    let cols = [n2.x_axis, n2.y_axis, n2.z_axis];
    for (i, c) in cols.iter().enumerate() {
        for j in 0..3 {
            put_f64(out, r + 0x17c + 24 * i + 8 * j, c[j] as f64, le);
        }
    }
    for j in 0..3 {
        put_f64(out, r + 0x1c4 + 8 * j, nt[j] as f64, le);
    }
    let sc = cols.map(|c| c.length());
    let q = sc.iter().all(|v| *v > 1e-9).then(|| rows_quat(Mat3::from_cols(cols[0] / sc[0], cols[1] / sc[1], cols[2] / sc[2])));
    for (k, t) in tracks.iter().enumerate() {
        for (off, le) in t.iter().flat_map(|(v, le)| v.iter().map(move |o| (*o, *le))) {
            match k {
                0 => (0..3).for_each(|j| put_f64(out, off + 8 * j, nt[j] as f64, le)),
                1 => q.iter().for_each(|q| (0..4).for_each(|j| put_f64(out, off + 8 * j, q[j] as f64, le))),
                _ => (0..3).for_each(|j| put_f64(out, off + 8 * j, sc[j] as f64, le)),
            }
        }
    }
}

/// Write a light's Light Lab settings into its record at `r`: `was` is the light as that record reads
/// now, `l` as it is in the app. Colour at 0x284 (its material's tint, which the import multiplies in,
/// stays apart), intensity at 0x290, the falloff bits of word 0x110 (0x400 none, 0x80000000 squared)
/// and a cone light's softness at 0x344: the fields the light import reads them from.
pub fn save_light_lab(out: &mut [u8], r: usize, len: usize, was: &crate::scene::Light, l: &crate::scene::Light) {
    let Some(le) = out.get(r..r + len).and_then(record_endian) else { return };
    if len < 0x298 {
        return;
    }
    for j in 0..3 {
        if (was.color[j] - l.color[j]).abs() > 1e-6 {
            let b: [u8; 4] = out[r + 0x284 + 4 * j..r + 0x288 + 4 * j].try_into().unwrap();
            let rec = if le { f32::from_le_bytes(b) } else { f32::from_be_bytes(b) };
            let tint = if rec.abs() > 1e-6 { was.color[j] / rec } else { 1.0 };
            put_f32(out, r + 0x284 + 4 * j, if tint.abs() > 1e-6 { l.color[j] / tint } else { l.color[j] }, le);
        }
    }
    if was.intensity != l.intensity {
        put_f64(out, r + 0x290, l.intensity as f64, le);
    }
    if was.falloff != l.falloff {
        let b: [u8; 4] = out[r + 0x110..r + 0x114].try_into().unwrap();
        let v = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } & !0x8000_0400;
        let v = v | match l.falloff { 0 => 0x400, 2 | 4 => 0x8000_0000, _ => 0 };
        out[r + 0x110..r + 0x114].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
    if was.softness != l.softness && l.kind == crate::scene::LightKind::Spot && len >= 0x34c {
        put_f64(out, r + 0x344, l.softness as f64, le);
    }
}

/// The copied tracks of a light written by `save_new_light`: every key of its position track
/// the light's centre, of its scale track 1 and of its orientation track no turn, as
/// `save_edits` writes an object's.
pub fn save_light_keys(out: &mut [u8], tracks: &[Option<(Vec<usize>, bool)>; 3], centre: Vec3) {
    let q = rows_quat(Mat3::IDENTITY);
    for (k, t) in tracks.iter().enumerate() {
        for (off, le) in t.iter().flat_map(|(v, le)| v.iter().map(move |o| (*o, *le))) {
            match k {
                0 => (0..3).for_each(|j| put_f64(out, off + 8 * j, centre[j] as f64, le)),
                1 => (0..4).for_each(|j| put_f64(out, off + 8 * j, q[j] as f64, le)),
                _ => (0..3).for_each(|j| put_f64(out, off + 8 * j, 1.0, le)),
            }
        }
    }
}

/// Set or clear the saved-selection bit of the record at `r` in a file (see `selected_bit`).
pub fn put_selected_bit(out: &mut [u8], r: usize, le: bool, on: bool) {
    let Some(b) = out.get(r + 0x10c..r + 0x110) else { return };
    let b: [u8; 4] = b.try_into().unwrap();
    let v = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
    let v = (v & !1) | on as u32;
    out[r + 0x10c..r + 0x110].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
}

/// Lock or unlock the record at `r` in a file as real Bryce saves it: bit 1 of words 0x10c and
/// 0x110 (real/lock1: 0x08000040 / 0 -> 0x08000043 / 2 with the selection bit). Left alone when the
/// record already says so.
pub fn put_locked_bits(out: &mut [u8], r: usize, le: bool, on: bool) {
    if out.get(r..).and_then(locked_bit) == Some(on) {
        return;
    }
    for o in [r + 0x10c, r + 0x110] {
        let Some(b) = out.get(o..o + 4) else { return };
        let b: [u8; 4] = b.try_into().unwrap();
        let v = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
        let v = if on { v | 2 } else { v & !2 };
        out[o..o + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
}

/// The boolean role in a record's word 0x110.
pub fn role_bits(v: u32) -> Option<crate::scene::Role> {
    use crate::scene::Role::*;
    if v & 0x10 != 0 {
        Some(Negative)
    } else if v & 0x20 != 0 {
        Some(Intersect)
    } else if v & 0x08 != 0 {
        Some(Positive)
    } else {
        None
    }
}

/// Word 0x110 with this role in it.
pub fn with_role(v: u32, role: Option<crate::scene::Role>) -> u32 {
    use crate::scene::Role::*;
    v & !0x38 | match role {
        Some(Positive) => 0x8,
        Some(Negative) => 0x10,
        Some(Intersect) => 0x20,
        None => 0,
    }
}

/// Put a boolean role into the record at `r`: bits 0x8 positive, 0x10 negative, 0x20 intersect of
/// word 0x110, none of them neutral (real/ud1: duck's skull after the N key has 0x10, ud2 after P 0x8).
pub fn put_role_bits(out: &mut [u8], r: usize, le: bool, role: Option<crate::scene::Role>) {
    let o = r + 0x110;
    let Some(b) = out.get(o..o + 4) else { return };
    let b: [u8; 4] = b.try_into().unwrap();
    let v = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
    let v = with_role(v, role);
    out[o..o + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
}

/// Put the ticks Hidden, Show As Box and Show Origin Handle of Object Attributes into the record at
/// `r` as real Bryce saves them: bit 0 of word 0x110, bits 3 and 12 of word 0x10c (duck's Mesh 2
/// from 0x08000040 / 0: real/au1 0x41 / 1, au2 0x49 / 0, au3 0x1041 / 0, au4, all with Locked and
/// selected, 0x104b / 3).
pub fn put_display_bits(out: &mut [u8], r: usize, le: bool, hidden: bool, boxed: bool, origin: bool) {
    for (o, bits) in [(r + 0x10c, &[(8u32, boxed), (0x1000, origin)][..]), (r + 0x110, &[(1, hidden)][..])] {
        let Some(b) = out.get(o..o + 4) else { return };
        let b: [u8; 4] = b.try_into().unwrap();
        let v = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
        let v = bits.iter().fold(v, |v, (b, on)| if *on { v | b } else { v & !b });
        out[o..o + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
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
    /// The file's pictures in its own order, by name: the document's list of them.
    pub pictures: Vec<(String, Arc<crate::picture::Image>)>,
    pub scene: Scene,
    pub notes: Vec<String>,
    /// Where each scene object came from in the file, for saving edits back (same order as
    /// scene.objects; None for objects that cannot be written back yet, e.g. grouped ones).
    pub sources: Vec<Option<SaveInfo>>,
    /// Sky record (offset, little-endian), for writing Sky & Fog edits back.
    pub sky_save: Option<(usize, bool)>,
    /// The rendered camera is not the director and tracks an object (Linking > Track): Bryce
    /// greys its camera controls (Bryce 3D.exe 0x409410).
    pub camera_tracks: bool,
    /// The camera's field of view (degrees) by its track at the time the file opens at. The view
    /// opens with the record's; the track's comes when the camera is next put anywhere (statue, 59.94
    /// in the record and 60 by the track: real/rd4 s2, saved as 60).
    pub camera_fov: Option<f32>,
    /// The document was opened in Director's view (the director record renders).
    pub in_director: bool,
    /// Saved in an orthographic view: 0 top, 1 right, 2 front, 3 left, 4 back, 5 bottom.
    pub saved_side: Option<usize>,
    /// The camera is saved selected.
    pub camera_selected: bool,
    /// The dialog ticks of the camera and the director.
    pub camera_checks: [crate::camsave::Checks; 2],
    /// Those six cameras' pointers.
    pub side_ptrs: [Option<u32>; 6],
    /// The camera object is hidden: its flag word (record 0x10c, the object's +0x878 in memory)
    /// has bit 0x4 or 0x10, which Bryce 3D.exe 0x575e70 (each object's vtable +0xb0, the draw
    /// loop's first test at 0x5d3cba) reads as "not drawn". gdb, real duck: the camera's word
    /// 0x28010044 returns 0 and its frame is never drawn; oldcanyon's 0x20010040 returns 1 and its
    /// frame's shadow shows in camera view (real/camduck, camoc). REBORN_CAMSHOWN: never hidden.
    pub camera_hidden: bool,
    /// The perspective camera's flag word (record 0x10c). Its trackball mode bits, set by
    /// Bryce 3D.exe 0x418160: 0x2000 Trackball, 0x4000 Center to Selection, 0x8000 Tripod,
    /// 0x10000 Free.
    pub camera_flags: Option<u32>,
    /// The director's word, with a trackball mode of its own.
    pub director_flags: Option<u32>,
    /// What the renders show, by the menu: 0 Perspective, 1 360° Panorama, 2 Mask, 3 Distance, 4
    /// Altitude (`render_kind`).
    pub render_kind: usize,
    /// The perspective camera's family number (record word 0x1dc, as an object's): real duck's
    /// Families menu lists "Family 17" beside the families of its four objects (real/sp3 s6),
    /// and the camera's word is 16.
    pub camera_family: Option<u32>,
    /// The family's colour (record word 0x1e0), which its body is drawn in.
    pub camera_colour: Option<[u8; 3]>,
    /// Every C3dPath's line, sampled at 20 even steps per node segment (`path_steps`; node units,
    /// 0 to nodes - 1; see `path_eval`), with its node count and family colour. Real statue's
    /// camera path (3 nodes; gdb, real/ltstat) is drawn through 41 such points as a ribbon (see
    /// wire::path_ribbon).
    pub path_lines: Vec<crate::wire::PathLine>,
    /// The other view's camera: the director when opened in camera view, else the camera.
    pub other_camera: Option<Camera>,
    /// The six orthographic views' own cameras, in the view control's order: top, right, front, left,
    /// back, bottom (the records of those names; duck's sit 500 units out along their axis with a
    /// 10 degree field of view and their own pan and zoom). None where the file has no usable record.
    pub view_cameras: Vec<Option<Camera>>,
    /// The control palette's eight camera memories.
    pub view_dots: Vec<Option<ViewDot>>,
    /// Sky & Fog palette colour chips: picker element name -> colours (0..1) filling it in equal
    /// parts. Mapped by matching a real-Bryce capture of oldcanyon (every colour distinct) and
    /// earth's st-tab-sky.png: shadow = ambient (424), fog (464), haze (444), cloud height (392),
    /// cloud cover = sky colour (280), sun = the sun light's colour (644); in custom sky mode the
    /// sky mode chip is the sun light's 848, then 368, then the horizon (380).
    pub sky_chips: Vec<(&'static str, Vec<[f32; 3]>)>,
    /// Animation settings: duration, frames per second, current time, range start, range end.
    pub anim: Option<[f32; 5]>,
    /// Document resolution (width, height) from Document Setup.
    pub doc_size: Option<(u32, u32)>,
    /// Object and polygon counts as Bryce's status text shows them at rest ("11 objects",
    /// "4358144 polygons"); None with REBORN_NOINFO.
    pub info: Option<(u32, u64)>,
    /// Inputs of the Sky & Fog palette's cloud graph and sun ball (crate::skywidgets); None
    /// without a sky record or with REBORN_NOSKYWIDGETS.
    pub sky_widgets: Option<crate::skywidgets::SkyWidgetInputs>,
    /// The Sky & Fog palette's numbers, from the records as the tracks leave them at this time.
    pub sky_pal: Option<crate::skyrec::Pal>,
    /// Each scene object's outermost group in the file (same order as scene.objects; 0 = none):
    /// clicking a member selects the whole group in Bryce.
    pub object_groups: Vec<u32>,
    /// The same group number for each group bounding box (the last `group_boxes` of wire_only).
    pub box_groups: Vec<u32>,
    /// Per object: the runtime pointers of the groups holding it, outermost first (ungrouping a
    /// file group removes one level, real/ugrp2).
    pub object_chains: Vec<Vec<u32>>,
    /// The same for each path, by its pointer.
    pub path_chains: HashMap<u32, Vec<u32>>,
    /// The same for each light, by its record's number (light_blocks).
    pub light_chains: HashMap<u32, Vec<u32>>,
    /// Per group box: the same chain ending with the box's own group.
    pub box_chains: Vec<Vec<u32>>,
    /// Group records' names by runtime pointer ("Group 4": the status line of a selected group).
    pub group_names: HashMap<u32, String>,
    /// The groups that hang on an object (linked to it), not in another group.
    pub group_hung: std::collections::HashSet<u32>,
    /// Those that hang on an object: its record's block and the group's options word (0x10c).
    pub group_on: HashMap<u32, (u32, u32)>,
    /// The record block of every group.
    pub group_blocks: HashMap<u32, u32>,
    /// The words 0x10c and 0x110 of every group record (its ticks).
    pub group_words: HashMap<u32, [u32; 2]>,
    /// Objects saved selected (record word 0x10c bit 0, `selected_bit`): real Bryce 3D opens
    /// animatetutorcompleted with Beach Ball selected, torusballet with Torus 2.
    pub selected: Vec<usize>,
    /// Those of `selected` that are marked themselves though they are in a group: the original opens
    /// with them selected by themselves (wetdune2's sphere without its light, real/op_wetdune2 s6).
    pub selected_alone: Vec<usize>,
    /// The members of groups that can be selected by themselves (bit 2 of the word at 0x110): each is
    /// a stop of its own for Tab (0x601960).
    pub own_way: Vec<usize>,
    /// The outermost group the document's camera is in.
    pub camera_group: Option<u32>,
    /// Lights saved selected (the same bit, `selected_bit`), by index into `scene.lights`: real
    /// Bryce 3D opens statue with Spotlight 1 selected (status line "Spotlight 1", its chiclets).
    pub selected_lights: Vec<usize>,
    /// For each light of `scene.lights`: how many objects were read before it (its place among
    /// the objects in the file's order, where Tab finds it), and its record's block.
    pub light_order: Vec<usize>,
    pub light_blocks: Vec<u32>,
    /// Each light's own material, as its record.
    pub light_mats: Vec<Option<crate::matrec::MatRec>>,
    /// Each light's position, orientation and scale tracks' key offsets, where every key holds
    /// the same value (as `SaveInfo` has them for objects).
    pub light_tracks: Vec<[Option<(Vec<usize>, bool)>; 3]>,
    /// Objects saved Locked (`locked_bit`).
    pub locked: Vec<usize>,
    /// Objects saved with Show As Box and Show Origin Handle ticked (`display_bits`).
    pub boxed: Vec<usize>,
    pub origin_shown: Vec<usize>,
    /// Key times of each object's placement tracks by block id (SaveInfo::block); the animated
    /// camera's under u32::MAX.
    pub key_times: HashMap<u32, Vec<f64>>,
    /// The same per track: (track class such as "Obj_eOrient", key times), in file order.
    pub track_times: HashMap<u32, Vec<(String, Vec<f64>)>>,
    /// The scene object each object is linked to (its member list is owned by that object, as
    /// duck's Sphere 1 under Mesh 1), by scene index; None at the top level or under a group.
    pub link_parent: Vec<Option<usize>>,
    /// Each object's Linking and Animation options (`links`), the lights' and the camera's, and
    /// the names of what `Link::File` stands for.
    pub links: Vec<crate::links::ObjLink>,
    pub light_links: Vec<crate::links::ObjLink>,
    pub camera_link: crate::links::ObjLink,
    /// The camera record's pointer in the file.
    pub camera_ptr: Option<u32>,
    /// The records of the camera and of the director's, whichever of them is shown.
    pub view_ptrs: [Option<u32>; 2],
    pub link_names: HashMap<u32, String>,
    /// Lights linked to a camera (indices into scene.lights), carried with it at the last frame.
    pub camera_lights: Vec<usize>,
    /// The objects that ride a path.
    pub on_path: Vec<usize>,
    /// The camera is linked to a path and has its place there.
    pub camera_on_path: bool,
}

/// File locations of one object's placement: record M1/t1 (kept), M2 at 0x17c and t2 at 0x1c4,
/// and the key-0 values of its single-key Obj_ePosition / Obj_eOrient / Obj_eScale tracks.
#[derive(Clone, Debug)]
pub struct SaveInfo {
    pub record: usize,
    /// Block id of the record (for structural edits, br3write).
    pub block: u32,
    pub le: bool,
    pub m1: Mat3,
    pub t1: Vec3,
    /// Unit-cube factor applied after M2·M1 (2 for primitives, 1 for meshes and terrains).
    pub k: f32,
    /// Value offsets of every key (all keys equal: the object is not animated) and byte order.
    pub position: Option<(Vec<usize>, bool)>,
    pub orient: Option<(Vec<usize>, bool)>,
    pub scale: Option<(Vec<usize>, bool)>,
    pub shear: Option<(Vec<usize>, bool)>,
    /// The object's material record, for writing Materials Lab edits back.
    pub material: Option<MatSave>,
    /// Grouped objects: the enclosing groups' combined placement (records are group-relative).
    pub group: Option<(Mat3, Vec3)>,
    /// World placement the object had when imported (after keyframe posing): an object still
    /// there is left byte-identical on save.
    pub loaded: Option<(Mat3, Vec3)>,
}

/// File location of a C3dBaseMaterial record and of its static (all keys equal) Mat_e tracks:
/// (record field offset the key value mirrors, absolute offsets of every key value, value length).
#[derive(Clone, Debug)]
pub struct MatSave {
    pub record: usize,
    pub le: bool,
    pub tracks: Vec<(usize, Vec<usize>, usize)>,
    /// The diffuse slot's C3dTexture record, for writing Deep Texture Editor edits back.
    pub texture: Option<usize>,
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
// u32: low nibble = mode (3 soft, 5 darker, 9 custom, 0 off); 0x10 clouds (the renderer's switch);
// Environmental Attributes checks (real oldcanyon, watertest, thelight, torusballet, duck):
// 0x20 Stratus, 0x40 Cumulus, 0x200 Link Sun to View, 0x10000 Rings, 0x20000 Use Moon Image,
// 0x40000 Moon Phase, 0x100000 Horizon Illusion, 0x2000000 Secondary Ring (shown with Rings on).
const SKY_FLAGS: usize = 268;
const SKY_DEFAULT_COLOR: usize = 404;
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
    /// Flag word at 268; bit 0x100 marks a volume material.
    flags: u32,
    /// Volume parameters: density texture (HTDensity block 832), base density (860), volume colour (872).
    density_tex: Option<u32>,
    base_density: f32,
    vol_fuzz: f32,
    vol_edge: f32,
    vol_quality: f32,
    vol_c: Vec3,
    /// Runtime pointer of a procedural texture driving the diffuse colour ("brtx" block).
    diffuse_tex: Option<u32>,
    /// Key fraction with which a diffuse texture set by a later track key has faded in (see Volume::color_fade).
    diffuse_fade: Option<f32>,
    /// The channels' next keys and their weights (material::Later).
    later: Option<(Box<BrMaterial>, [f32; 13])>,
    /// Diffuse channel: its three texture slots and selector word.
    diffuse_slots: ([Option<u32>; 3], u32),
    ambient_slots: ([Option<u32>; 3], u32),
    /// Specular colour channel: its three texture slots and selector word.
    spec_slots: ([Option<u32>; 3], u32),
    bump_slots: ([Option<u32>; 3], u32),
    /// Texture pointers of the channels before the bump channel. Bryce's material keeps one texture
    /// list for all channels (+0x378) and prepares its entries with their bump words cleared (0x568100
    /// calls 0x5a5600 with 0, which zeroes comp+4 at 0x5a566c); only the bump channel's own A and B
    /// objects (+0x2d0, +0x2d4) are prepared with 1. The mixer reads each slot's vector from the list
    /// entry, so a bump slot B whose texture equals another channel's (a different record with the same
    /// texture block, bump words and last word aside) mixes in that entry's vector, none. gdb
    /// (ui/real/bmix2.sh): b3dboxanim's Terrain 10, pixel (614, 290): bump slots (list 3, 1, 2), entry
    /// 3 = +0x2d0 with bump words (4, 4, 4), entry 1 (0x2535f68) is not +0x2d4 (0x25371b0) and has
    /// (0, 0, 0), so B's vector is 0 and the mixed vector 0 at w 1; the bump channel's B record differs
    /// from the colour channel's only in the bump words and the last word. At (369, 402) another terrain's
    /// B also differs at block +0x384.. and has its own entry 4 with bump words (4, 0, 4). kairock (86,
    /// 277): the bump and colour channels share the records, entries 0 and 1 are +0x2d0 and +0x2d4.
    /// Slot A always had its own entry (b3dboxanim's equals the colour channel's record and is entry
    /// 3). REBORN_BUMPSHARED keeps every slot's vector.
    bump_earlier: Vec<u32>,
    /// Texture driving the bump channel.
    bump_tex: Option<u32>,
    ambient_tex: Option<u32>,
    trans_tex: Option<u32>,
    trans_col_tex: Option<u32>,
    spec_col_tex: Option<u32>,
    spec_col_pict: Option<u32>,
    diff_val_tex: Option<u32>,
    amb_val_tex: Option<u32>,
    spec_val_tex: Option<u32>,
    refl_val_tex: Option<u32>,
    metal_val_tex: Option<u32>,
    /// The three slots and selector of the value channels diffusion, ambience, specularity, reflection, metallicity.
    val_slots: [([Option<u32>; 3], u32); 5],
    /// Picture textures ("pctx" slot) driving the diffuse and ambient colours.
    diffuse_pict: Option<u32>,
    ambient_pict: Option<u32>,
    trans_col_pict: Option<u32>,
    val_picts: [Option<u32>; 4],
    /// A picture in the transparency value block (Rocks&Trees' picture trees).
    trans_pict: Option<u32>,
    diffuse_c: Vec3,
    ambient_c: Vec3,
    specular_c: Vec3,
    /// Specular exponent channel (the colour slot at 468, Mat_eSpecExp): the highlight's spread.
    spec_exp: Vec3,
    trans_c: Vec3,
    diffusion: f32,
    ambience: f32,
    specularity: f32,
    transparency: f32,
    reflection: f32,
    bump: f32,
    metallicity: f32,
    refraction: f32,
    /// The record as it stands, for the Materials Lab and the saver (matrec::MatRec).
    whole: WholeMat,
}

/// The thirteen channels of a material record: per slot whether it is a picture and its runtime
/// pointer, the selector, and the colour or value.
#[derive(Clone)]
struct WholeMat {
    ch: [([Option<(bool, u32)>; 3], u32, Vec3, f32); 13],
}

fn read_material(d: &[u8]) -> Option<BrMaterial> {
    read_material_at(d, false)
}

fn read_material_at(d: &[u8], in_next: bool) -> Option<BrMaterial> {
    let next = if in_next { None } else { NEXT_KEYS.with(|m| m.borrow().get(d).cloned()) };
    let next = next.and_then(|(b, w)| Some((Box::new(read_material_at(&b, true)?), w)));
    if d.len() < 900 {
        return None;
    }
    let le = best_endian(d, material_score);
    let r = Rec { d, le };
    if material_score(&r) < 10 {
        return None;
    }
    let v = |k: usize| r.f32(MAT_VALUES + 40 * k).clamp(0.0, 4.0);
    if crate::envflag::flag("REBORN_MATDEBUG") {
        let raw: Vec<f32> = (0..8).map(|k| r.f32(MAT_VALUES + 40 * k)).collect();
        let cols: Vec<Vec3> = (0..6).map(|k| r.col(300 + 56 * k)).collect();
        eprintln!("material values {raw:.3?} colours {cols:.3?} flags {:08x}", r.u32(268));
        for blk in [272usize, 328, 384, 440, 496, 552, 592, 632, 672, 712] {
            eprintln!("   block {blk}: {:02x?}", &d[blk..blk + 28]);
        }
    }
    // Channel block: three (tag, texture pointer) slots at +0/+8/+16 and a slot selector at +24
    // (bit 0 or bit 28 = first slot, bit 1 = second, bit 2 = third).
    let tex_ptr = |blk: usize| {
        let rd = |o: usize, le: bool| {
            let v = [d[o], d[o + 1], d[o + 2], d[o + 3]];
            if le { u32::from_le_bytes(v) } else { u32::from_be_bytes(v) }
        };
        let tag = &d[blk..blk + 4];
        if tag != b"brtx" && tag != b"xtrb" {
            return None;
        }
        let le = tag == b"xtrb";
        let sel = rd(blk + 24, le);
        // Selector 2 picks slot B. Selector 4 (seen only with all three slots filled) renders as
        // slot A: eteggs' sand is DesertBump3D's colour exactly at a probed point (Bryce's
        // evaluator in a memory snapshot), and A beats C on the 27 scenes that use it
        // (colour error 16.9 -> 15.4). REBORN_SLOTRULE=old keeps C.
        let slot = match std::env::var("REBORN_SLOTRULE").as_deref() {
            Ok("old") => if sel & 4 != 0 { 2 } else if sel & 2 != 0 { 1 } else { 0 },
            _ => if sel & 2 != 0 { 1 } else { 0 },
        };
        if crate::envflag::flag("REBORN_SLOTDEBUG") {
            eprintln!("channel {blk}: sel {sel:#x} slots {:?}", (0..3).map(|k| (String::from_utf8_lossy(&d[blk + 8 * k..blk + 8 * k + 4]).to_string(), rd(blk + 8 * k + 4, le))).collect::<Vec<_>>());
        }
        let st = &d[blk + 8 * slot..blk + 8 * slot + 4];
        (st == b"brtx" || st == b"xtrb").then(|| rd(blk + 8 * slot + 4, le))
    };
    let slots = |blk: usize| -> ([Option<u32>; 3], u32) {
        let rd = |o: usize, le: bool| {
            let v = [d[o], d[o + 1], d[o + 2], d[o + 3]];
            if le { u32::from_le_bytes(v) } else { u32::from_be_bytes(v) }
        };
        let tag = &d[blk..blk + 4];
        if tag != b"brtx" && tag != b"xtrb" {
            return ([None; 3], 0);
        }
        let le = tag == b"xtrb";
        let sl = [0, 1, 2].map(|k| {
            let st = &d[blk + 8 * k..blk + 8 * k + 4];
            (st == b"brtx" || st == b"xtrb" || st == b"pctx" || st == b"xtcp").then(|| rd(blk + 8 * k + 4, le))
        });
        (sl, rd(blk + 24, le))
    };
    // Same slot layout, but for "pctx" (picture texture) tags.
    let pict_ptr = |blk: usize| {
        let rd = |o: usize, le: bool| {
            let v = [d[o], d[o + 1], d[o + 2], d[o + 3]];
            if le { u32::from_le_bytes(v) } else { u32::from_be_bytes(v) }
        };
        let tag = &d[blk..blk + 4];
        if tag != b"pctx" && tag != b"xtcp" {
            return None;
        }
        Some(rd(blk + 4, tag == b"xtcp"))
    };
    Some(BrMaterial {
        // A material between two keys with different textures has its texture bit on (0x567eb5).
        flags: {
            let v = [d[268], d[269], d[270], d[271]];
            if le { u32::from_le_bytes(v) } else { u32::from_be_bytes(v) }
        } | if next.is_some() || in_next { 0x40 } else { 0 },
        later: next,
        density_tex: tex_ptr(832),
        base_density: r.f32(860),
        vol_fuzz: r.f32(892),
        vol_edge: r.f32(888),
        vol_quality: r.f32(896),
        vol_c: r.col(872),
        diffuse_pict: pict_ptr(MAT_DIFFUSE_C - 28),
        ambient_pict: pict_ptr(MAT_AMBIENT_C - 28),
        trans_col_pict: pict_ptr(MAT_TRANS_C - 28),
        trans_pict: pict_ptr(MAT_VALUES + 40 * 3 - 28),
        val_picts: [pict_ptr(MAT_VALUES - 28), pict_ptr(MAT_VALUES + 40 - 28), pict_ptr(MAT_VALUES + 80 - 28), pict_ptr(MAT_VALUES + 160 - 28)],
        diffuse_tex: tex_ptr(MAT_DIFFUSE_C - 28),
        diffuse_fade: d.get(MAT_DIFFUSE_C - 28..MAT_DIFFUSE_C + 28).and_then(|b| KEYTEX_FADE.with(|m| m.borrow().get(b).copied())),
        diffuse_slots: slots(MAT_DIFFUSE_C - 28),
        ambient_slots: slots(MAT_AMBIENT_C - 28),
        spec_slots: slots(MAT_SPECULAR_C - 28),
        bump_slots: slots(MAT_VALUES + 40 * 5 - 28),
        bump_earlier: [MAT_DIFFUSE_C, MAT_AMBIENT_C, MAT_SPECULAR_C, MAT_SPECULAR_C + 56, MAT_TRANS_C]
            .into_iter()
            .chain((0..5).map(|j| MAT_VALUES + 40 * j))
            .flat_map(|b| slots(b - 28).0)
            .flatten()
            .collect(),
        bump_tex: tex_ptr(MAT_VALUES + 40 * 5 - 28),
        ambient_tex: tex_ptr(MAT_AMBIENT_C - 28),
        trans_tex: tex_ptr(MAT_VALUES + 40 * 3 - 28),
        trans_col_tex: tex_ptr(MAT_TRANS_C - 28),
        spec_col_tex: tex_ptr(MAT_SPECULAR_C - 28),
        spec_col_pict: pict_ptr(MAT_SPECULAR_C - 28),
        diff_val_tex: tex_ptr(MAT_VALUES - 28),
        amb_val_tex: tex_ptr(MAT_VALUES + 40 - 28),
        spec_val_tex: tex_ptr(MAT_VALUES + 40 * 2 - 28),
        refl_val_tex: tex_ptr(MAT_VALUES + 40 * 4 - 28),
        metal_val_tex: tex_ptr(MAT_VALUES + 40 * 6 - 28),
        val_slots: [0usize, 1, 2, 4, 6].map(|k| slots(MAT_VALUES + 40 * k - 28)),
        diffuse_c: r.col(MAT_DIFFUSE_C),
        ambient_c: r.col(MAT_AMBIENT_C),
        specular_c: r.col(MAT_SPECULAR_C),
        spec_exp: r.col(MAT_SPECULAR_C + 56),
        trans_c: r.col(MAT_TRANS_C),
        diffusion: v(0),
        ambience: v(1),
        specularity: v(2),
        transparency: v(3),
        reflection: v(4),
        // The bump height keeps its sign (-1..1 in the Materials Lab); see the negative-bump note at its use.
        bump: if std::env::var("REBORN_BUMPNEG").is_ok_and(|v| v == "0") { v(5) } else { r.f32(MAT_VALUES + 40 * 5).clamp(-4.0, 4.0) },
        metallicity: v(6),
        refraction: r.f32(MAT_REFRACT),
        whole: WholeMat {
            ch: std::array::from_fn(|c| {
                let (blk, at) = crate::matrec::block_of(c);
                let rd = |o: usize, le: bool| {
                    let v = [d[o], d[o + 1], d[o + 2], d[o + 3]];
                    if le { u32::from_le_bytes(v) } else { u32::from_be_bytes(v) }
                };
                let slots: [Option<(bool, u32, bool)>; 3] = std::array::from_fn(|k| {
                    let o = blk + 8 * k;
                    match &d[o..o + 4] {
                        b"xtrb" => Some((false, rd(o + 4, true), true)),
                        b"brtx" => Some((false, rd(o + 4, false), false)),
                        b"xtcp" => Some((true, rd(o + 4, true), true)),
                        b"pctx" => Some((true, rd(o + 4, false), false)),
                        _ => None,
                    }
                });
                let sle = slots.iter().flatten().next().map_or(le, |s| s.2);
                (slots.map(|s| s.map(|s| (s.0, s.1))), rd(blk + 24, sle), if c < 5 { r.col(at) } else { Vec3::ONE }, if c < 5 { 0.0 } else { r.f32(at) })
            }),
        },
    })
}

impl BrMaterial {
    fn to_material(&self, textures: &HashMap<u32, Arc<crate::btexture::Texture>>, perm: Option<&Arc<crate::bnoise::Perm>>, picts: &HashMap<u32, Arc<crate::picture::PictTexture>>) -> Material {
        let mut m = self.to_material_one(textures, perm, picts);
        if let Some((b, w)) = &self.later {
            let mut n = b.to_material_one(textures, perm, picts);
            if let (Some(v), Some(nv)) = (&mut m.volume, n.volume.take()) {
                if w[0] > 0.0 {
                    match (v.color_tex.take(), nv.color_tex) {
                        (None, Some(t)) => (v.color_tex, v.color_fade) = (Some(t), w[0]),
                        (Some(a), Some(t)) => (v.color_before, v.color_tex, v.color_fade) = (Some(a), Some(t), w[0]),
                        (Some(a), None) => (v.color, v.color_tex, v.color_fade) = (nv.color, Some(a), 1.0 - w[0]),
                        _ => {}
                    }
                }
                if w[12] > 0.0 {
                    v.density_later = nv.density_tex.map(|t| (t, w[12]));
                }
            }
            m.later = Some(Box::new(crate::material::Later { m: n, w: *w }));
        }
        m.rec = Some(Arc::new(self.matrec(textures, picts)));
        m
    }

    fn matrec(&self, textures: &HashMap<u32, Arc<crate::btexture::Texture>>, picts: &HashMap<u32, Arc<crate::picture::PictTexture>>) -> crate::matrec::MatRec {
        use crate::matrec::{Channel, Tex};
        crate::matrec::MatRec {
            flags: self.flags,
            ch: std::array::from_fn(|c| {
                let (slots, sel, colour, value) = self.whole.ch[c];
                Channel { tex: slots.map(|s| s.and_then(|(pict, p)| if pict { picts.get(&p).cloned().map(Tex::Pict) } else { textures.get(&p).cloned().map(Tex::Proc) })), sel, colour, value }
            }),
            volume_colour: self.vol_c,
            refraction: self.refraction,
            edge: self.vol_edge,
            fuzz: self.vol_fuzz,
            quality: self.vol_quality,
        }
    }

    fn to_material_one(&self, textures: &HashMap<u32, Arc<crate::btexture::Texture>>, perm: Option<&Arc<crate::bnoise::Perm>>, picts: &HashMap<u32, Arc<crate::picture::PictTexture>>) -> Material {
        // Bryce evaluates a material's texture channels (0x561a30) only when its flag word has 0x40
        // (tracer 0x5e4958); otherwise every channel keeps its constant, whatever slots it holds
        // (thelight's beam cones carry a jupiter4 transparency slot with flags 0x1000b).
        // Volumes (0x100) keep their density textures.
        let (no_tex, no_pict) = (HashMap::new(), HashMap::new());
        let (textures, picts) = if self.flags & 0x140 == 0 && !crate::envflag::flag("REBORN_TEXFLAGOFF") {
            (&no_tex, &no_pict)
        } else {
            (textures, picts)
        };
        let mut m = Material::matte(self.diffuse_c);
        m.base_color = Some(self.diffuse_c);
        if let Some(pict) = self.diffuse_pict.and_then(|p| picts.get(&p)) {
            if !crate::envflag::flag("REBORN_NOPICT") {
                m.texture = crate::material::Texture::Picture { pict: pict.clone(), space: Default::default() };
            }
        }
        if let (Some(ptr), Some(perm)) = (self.diffuse_tex, perm) {
            if crate::envflag::flag("REBORN_TEXDEBUG") {
                eprintln!("material diffuse texture {ptr:#x}: found={} supported={} colour={}", textures.contains_key(&ptr),
                    textures.get(&ptr).is_some_and(|t| t.supported()), textures.get(&ptr).is_some_and(|t| t.colour_known()));
                if let Some(t) = textures.get(&ptr) {
                    let comps: Vec<String> = t.comps.iter().take(t.ncomp).map(|c| format!("n{} acc{} tt{} tacc{} turb{:.2} cm{}", c.ntype, c.acc, c.t_type, c.t_acc, c.turb, c.colour.mode)).collect();
                    eprintln!("   blend {:?} colour mode {} comps {comps:?} mapping {:?}", t.blend, t.colour.mode, t.mapping);
                }
            }
            if let Some(tex) = textures.get(&ptr) {
                if tex.supported() && !crate::envflag::flag("REBORN_NOTEX") {
                    m.texture = crate::material::Texture::Bryce { tex: tex.clone(), perm: perm.clone(), fallback: self.diffuse_c, space: Default::default() };
                } else if !crate::envflag::flag("REBORN_NOAPPROX") && !crate::envflag::flag("REBORN_NOTEX") {
                    // Not exactly reproducible yet: an approximation keeps its colours and grain.
                    let a = tex.approximated();
                    if a.supported() {
                        m.texture = crate::material::Texture::Bryce { tex: std::sync::Arc::new(a), perm: perm.clone(), fallback: self.diffuse_c, space: Default::default() };
                    }
                }
            }
        }
        // Bryce's channel mixer (0x561110): selector 4 gives A + clamp(value of C)·(B − A) (pictures
        // too: their value is the fourth byte). Selector 2 mixes A and B by a hit quantity squared
        // (not decoded yet: B stands in).
        if let Some(perm) = perm.filter(|_| std::env::var("REBORN_MIXRULE").map_or(true, |v| v != "off")) {
            let (sl, sel) = self.diffuse_slots;
            let src = |k: usize| -> Option<crate::material::MixSrc> {
                let p = sl[k]?;
                if let Some(t) = textures.get(&p).filter(|t| t.supported()) {
                    return Some(crate::material::MixSrc::Proc((t.clone(), perm.clone(), crate::material::TexSpace::default())));
                }
                picts.get(&p).map(|pc| crate::material::MixSrc::Pict(pc.clone(), crate::material::TexSpace::default()))
            };
            if sel & 0xf == 4 {
                if let (Some(a), Some(b), Some(c)) = (src(0), src(1), src(2)) {
                    m.colour_mix = Some((a, b, c));
                }
            } else if sel & 0xf == 2 && !crate::envflag::flag("REBORN_SEL2B") {
                if let (Some(a), Some(b)) = (src(0), src(1)) {
                    m.alt_mix = Some((a, b, 0.0));
                }
            }
            // The ambient colour channel, mixed the same way.
            let (asl, asel) = self.ambient_slots;
            let asrc = |k: usize| -> Option<crate::material::MixSrc> {
                let p = asl[k]?;
                if let Some(t) = textures.get(&p).filter(|t| t.supported()) {
                    return Some(crate::material::MixSrc::Proc((t.clone(), perm.clone(), crate::material::TexSpace::default())));
                }
                picts.get(&p).map(|pc| crate::material::MixSrc::Pict(pc.clone(), crate::material::TexSpace::default()))
            };
            if !crate::envflag::flag("REBORN_NOAMBMIX") {
                m.amb_mix = match asel & 0xf {
                    4 => match (asrc(0), asrc(1), asrc(2)) {
                        (Some(a), Some(b), Some(c)) => Some(crate::material::ChanMix::Value(a, b, c)),
                        _ => None,
                    },
                    2 if !crate::envflag::flag("REBORN_SEL2B") => asrc(0).zip(asrc(1)).map(|(a, b)| crate::material::ChanMix::Alt(a, b, 0.0)),
                    _ => None,
                };
            }
        }
        m.diffuse = self.diffusion;
        m.lab = Some([self.diffusion, self.ambience, self.specularity, self.metallicity, self.bump, self.transparency, self.reflection]);
        m.ambient = self.ambience;
        // Ambient light is the ambient colour itself, not tinted by the diffuse colour
        // (calibration render: ambience 0.25 adds a flat 0.249 to every channel).
        m.ambient_color = Some(if crate::envflag::flag("REBORN_OLDAMB") { self.ambient_c * self.diffuse_c.max(Vec3::splat(0.0)).lerp(Vec3::ONE, 0.5) } else { self.ambient_c });
        m.specular = self.specularity;
        m.specular_color = self.specular_c;
        // Highlight spread, measured on calibration spheres rendered by Bryce (calib10..14: spec
        // exponent 0.2, 0.5, 0.8, 0.988): the highlight falls off as exp(-0.13·(1-e)·θ²), θ the
        // half-vector angle in degrees, i.e. a Blinn exponent of 853·(1-e).
        let e = (self.spec_exp.x + self.spec_exp.y + self.spec_exp.z) / 3.0;
        m.shininess = std::env::var("REBORN_SHINE").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| {
            if crate::envflag::flag("REBORN_OLDSHINE") { 130.0 } else { (853.0 * (1.0 - e.clamp(0.0, 1.0))).max(1.0) }
        });
        m.spec_exp = self.spec_exp.is_finite().then_some(self.spec_exp);
        m.reflection = self.reflection.min(1.0);
        m.transparency = self.transparency.min(1.0);
        m.metallic = self.metallicity.min(1.0);
        if !crate::envflag::flag("REBORN_NOPICT") {
            m.ambient_pict = self.ambient_pict.and_then(|p| picts.get(&p)).map(|p| (p.clone(), Default::default()));
            if !crate::envflag::flag("REBORN_NOTRANSCOLTEX") {
                m.trans_col_pict = self.trans_col_pict.and_then(|p| picts.get(&p)).map(|p| (p.clone(), Default::default()));
            }
        }
        m.trans_color = self.trans_c;
        // Interior filter: record 872 (memory 0x328), white with flag 8 (0x5e41a6 / 0x5e41db). gdb on
        // renderanimate's water: memory 0x328 = (0, 0.5216, 0.6431) = record 872.
        m.interior = if self.flags & 8 != 0 || !self.vol_c.is_finite() { Vec3::ONE } else { self.vol_c.clamp(Vec3::ZERO, Vec3::ONE) };
        // Bryce's in-memory flag word has 0x10000 set on every loaded material (gdb: S flags 0x10000 for
        // camerascene's tube, whose file word is 0). Setting it here also marks the material as imported,
        // so a file word of 0 still takes Bryce's transparency rule (no flag 8 -> weighted, additive)
        // instead of the lerp kept for built-in presets. REBORN_RAWFLAGS keeps the file word.
        m.bflags = if crate::envflag::flag("REBORN_RAWFLAGS") { self.flags } else { self.flags | 0x10000 };
        m.ior_raw = if self.flags & 4 != 0 { 1.0 } else if self.refraction.is_finite() && (0.0..10.0).contains(&self.refraction) { self.refraction } else { 1.0 };
        if self.transparency > 0.0 {
            m.ior = if self.refraction >= 1.0 && self.refraction < 3.0 { self.refraction } else { 1.0 };
            // Refracting transparent surfaces reflect by Fresnel (water reads as a mirror at grazing
            // angles even with reflection near 0).
            if m.ior > 1.0 && !crate::envflag::flag("REBORN_NOFRESNEL") {
                m.fresnel = true;
                m.min_reflect = self.reflection.min(1.0);
                m.reflection = 1.0;
            }
            // Transparent light is filtered by the transparent colour (untextured surfaces only).
            if matches!(m.texture, crate::material::Texture::Solid(_)) && crate::envflag::flag("REBORN_OLDTRANS") {
                m.texture = crate::material::Texture::Solid(self.trans_c.lerp(self.diffuse_c, 1.0 - self.transparency));
            }
        }
        let bind = |p: Option<u32>| {
            p.and_then(|p| textures.get(&p)).filter(|t| t.supported() && !crate::envflag::flag("REBORN_NOTEX"))
                .zip(perm).map(|(t, p)| (t.clone(), p.clone(), Default::default()))
        };
        // The transparent colour channel follows its texture like the diffuse colour: gdb at the tracer's
        // material call (0x5e4bc0 -> S+0x54) on materials1's beach ball reads S+0x54 = S+4 = the
        // picture colour (1, 1, 0.502 / 1, 0.498, 0.4 at two hits): its record block 496 holds the same
        // "pctx" slot as the diffuse block 272. The channel routine fills S+0x54 through the mixer
        // (0x562416: lea edx,[edi+0x54]; push 4; channel struct memory 0x218; call 0x561110).
        // REBORN_NOTRANSCOLTEX keeps the constant.
        m.trans_col_is_diffuse = !crate::envflag::flag("REBORN_NOTRANSCOLTEX")
            && ((self.trans_col_tex.is_some() && self.trans_col_tex == self.diffuse_tex) || (self.trans_col_pict.is_some() && self.trans_col_pict == self.diffuse_pict));
        m.trans_col_tex = bind(self.trans_col_tex).filter(|t: &crate::material::TexRef| t.0.colour_known() && !crate::envflag::flag("REBORN_NOTRANSCOLTEX"));
        // The specular colour channel (S+0x30) follows its texture too: gdb on discogateway's textured
        // floor (flags 0x10048) at the material call reads S+0x30 = S+4 = (0.2275, 0.2902, 0.0549) and
        // (0.0706, 0.1255, 0.0471) at two hits. REBORN_NOSPECCOLTEX keeps the constant.
        if !crate::envflag::flag("REBORN_NOSPECCOLTEX") {
            m.spec_col_is_diffuse = (self.spec_col_tex.is_some() && self.spec_col_tex == self.diffuse_tex)
                || (self.spec_col_pict.is_some() && self.spec_col_pict == self.diffuse_pict);
            m.spec_col_tex = bind(self.spec_col_tex).filter(|t: &crate::material::TexRef| t.0.colour_known());
            if !crate::envflag::flag("REBORN_NOPICT") {
                m.spec_col_pict = self.spec_col_pict.and_then(|p| picts.get(&p)).map(|p| (p.clone(), Default::default()));
            }
            // Three slots with a mixing selector: the channel is mixed like the diffuse and ambient ones
            // (see Material::spec_mix). REBORN_NOSPECMIX keeps the first slot alone.
            let (ssl, ssel) = self.spec_slots;
            let ssrc = |k: usize| -> Option<crate::material::MixSrc> {
                let p = ssl[k]?;
                let perm = perm?;
                if let Some(t) = textures.get(&p).filter(|t| t.supported()) {
                    return Some(crate::material::MixSrc::Proc((t.clone(), perm.clone(), crate::material::TexSpace::default())));
                }
                picts.get(&p).map(|pc| crate::material::MixSrc::Pict(pc.clone(), crate::material::TexSpace::default()))
            };
            if !crate::envflag::flag("REBORN_NOSPECMIX") {
                m.spec_mix = match ssel & 0xf {
                    4 => match (ssrc(0), ssrc(1), ssrc(2)) {
                        (Some(a), Some(b), Some(c)) => Some(crate::material::ChanMix::Value(a, b, c)),
                        _ => None,
                    },
                    2 if !crate::envflag::flag("REBORN_SEL2B") => ssrc(0).zip(ssrc(1)).map(|(a, b)| crate::material::ChanMix::Alt(a, b, 0.0)),
                    _ => None,
                };
                if m.spec_mix.is_some() {
                    m.spec_col_is_diffuse = false;
                }
            }
        }
        m.ambient_tex = bind(self.ambient_tex).filter(|t: &crate::material::TexRef| t.0.colour_known() && !crate::envflag::flag("REBORN_NOAMBTEX"));
        // The ambient colour slot holding the diffuse slot's texture gives the surface colour itself: gdb
        // (workdata/chanprobe.sh) on calypsospacebase's ground at (2.692, 0, 39.859): S+4 and S+0x18 are both
        // (0.7294, 0.6118, 0.5294). Where that texture's colour is only approximated the ambient term fell
        // back to the record's ambient colour (white there). REBORN_AMBRECORD keeps the record colour.
        if m.ambient_tex.is_none() && self.ambient_tex.is_some() && self.ambient_tex == self.diffuse_tex && !crate::envflag::flag("REBORN_AMBRECORD") {
            m.ambient_color = None;
        }
        // Ambient-colour textures: on, now that the ambient term uses the ambient colour untinted
        // (calibrated); together they give the lowest reference colour error.
        // Picture-driven value channels: renderanimate's blanket holds its picture in the diffusion (552)
        // and ambience (592) value blocks; gdb ray tree at a white stripe: Bryce (1.328, 1.314, 1.236) =
        // ambience 1 + the sun's diffuse, at a blue stripe (0.013, 0.251, 0.378) = 0.38 × (ambient +
        // diffuse). REBORN_NOVALPICT keeps the constants.
        if !crate::envflag::flag("REBORN_NOVALPICT") && !crate::envflag::flag("REBORN_NOPICT") {
            for k in 0..4 {
                m.val_picts[k] = self.val_picts[k].and_then(|p| picts.get(&p)).map(|p| (p.clone(), Default::default()));
            }
        }
        if !crate::envflag::flag("REBORN_NOVALTEX") {
            m.diff_val = bind(self.diff_val_tex);
            m.amb_val = bind(self.amb_val_tex);
            m.spec_val = bind(self.spec_val_tex);
            m.refl_val = bind(self.refl_val_tex);
            m.metal_val = bind(self.metal_val_tex);
            // A value channel with selector 4 mixes its slots like a colour channel: A + clamp(C)·(B − A).
            // gdb at the tracer's material call (workdata/chanspec.sh eteggs, FILT at a cliff point): the
            // terrain's specularity S+0x40 is 0.8012 / 0.8694 / 0.8719 where the mixer's slot values are
            // vA 0.58775 / 0.44311 / 0.20210, vB 0.80121 / 0.86935 / 0.87192 and vC 1 (workdata/mixnear.sh);
            // ours used slot A alone. REBORN_NOVALMIX keeps slot A.
            if !crate::envflag::flag("REBORN_NOVALMIX") {
                for (k, (sl, sel)) in self.val_slots.iter().enumerate() {
                    if sel & 0xf == 4 {
                        if let (Some(b), Some(c)) = (bind(sl[1]), bind(sl[2])) {
                            m.val_mix[k] = Some((b, c));
                        }
                    }
                }
            }
        }
        // A textured transparency channel is evaluated even when the material's own value is 0:
        // T = min(1, 1 − v) (sulfurplanet's cloud plane: transparency 0, flags 0x10048).
        if self.transparency > 0.0 || (self.flags & 8 != 0 && !crate::envflag::flag("REBORN_NOTRANSLERP")) {
            m.trans_tex = bind(self.trans_tex).filter(|_| !crate::envflag::flag("REBORN_NOTRANSTEX"));
            // A picture there drives the channel like a texture, its value being the picture's fourth
            // byte (the mixer rule above): the picture trees of Rocks&Trees.obp are squares whose
            // shape is the picture's alpha. REBORN_NOTRANSPICT: the constant, as before.
            if !crate::envflag::flag("REBORN_NOTRANSPICT") && !crate::envflag::flag("REBORN_NOPICT") {
                m.trans_pict = self.trans_pict.and_then(|p| picts.get(&p)).map(|p| (p.clone(), Default::default()));
            }
        }
        let full = self.flags & 0x600 == 0x200 && !crate::envflag::flag("REBORN_NOFULLVOL");
        if (self.flags & 0x100 != 0 || full || (self.flags & 0x400 != 0 && !crate::envflag::flag("REBORN_NOBEAMVOL"))) && !crate::envflag::flag("REBORN_NOVOLUME") {
            let base = if self.base_density.is_finite() && self.base_density > 0.0 { self.base_density } else { 0.5 };
            if crate::envflag::flag("REBORN_TEXDEBUG") {
                if let Some(t) = self.density_tex.and_then(|p| textures.get(&p)) {
                    let comps: Vec<String> = t.comps.iter().take(t.ncomp).map(|c| format!("n{} acc{} tt{} tacc{} turb{:.2} cm{}", c.ntype, c.acc, c.t_type, c.t_acc, c.turb, c.colour.mode)).collect();
                    eprintln!("volume density texture: supported={} base {base} vol_c {:?} blend {:?} comps {comps:?} mapping {:?}", t.supported(), self.vol_c, t.blend, t.mapping);
                } else { eprintln!("volume density texture {:?} missing", self.density_tex); }
            }
            m.volume = Some(crate::material::Volume {
                base,
                // The march's colour is the shading sample's diffuse colour S+4 (file 300 or the
                // diffuse texture; 0x5e7ce0 / 0x5e8610 read [S+4]). File 872 is only the interior
                // filter on light leaving the volume. REBORN_VOLCOL872 restores the old choice.
                color: if crate::envflag::flag("REBORN_VOLCOL872") && self.vol_c.length() > 0.01 { self.vol_c } else { self.diffuse_c },
                density_tex: bind(self.density_tex),
                color_tex: bind(self.diffuse_tex).filter(|t: &crate::material::TexRef| t.0.colour_known()),
                color_before: None,
                density_later: None,
                color_fade: self.diffuse_fade.filter(|_| !crate::envflag::flag("REBORN_KEYTEXFULL")).unwrap_or(1.0),
                exact: (self.base_density.is_finite() && self.vol_fuzz.is_finite() && self.vol_quality.is_finite() && !crate::envflag::flag("REBORN_OLDVOL")).then(|| crate::material::VolExact {
                    threshold: self.base_density,
                    fuzz: self.vol_fuzz,
                    edge: if self.vol_edge.is_finite() { self.vol_edge } else { 1.0 },
                    quality: self.vol_quality,
                    additive: self.flags & 0x2000 != 0,
                    full,
                    beam: self.flags & 0x100 == 0 && self.flags & 0x400 != 0,
                    unit: 1.0,
                }),
            });
        }
        // A bump height with nothing in the bump channel's slots bumps nothing: Bryce never reaches its bump
        // step (0x5617e2, workdata/bumpnear.sh over the whole picture) in skeletondream, whose ground has
        // height 0.0014 and an empty bump slot, and its reflected and refracted rays at (0.078, 0.001, −4.239)
        // are those of the flat normal ((−0.6917, 0.5338, 0.4865) for (−0.6917, −0.5338, 0.4865) in). Ours
        // wobbled the normal there to (0.012, 0.999, 0.040). REBORN_BUMPNOSLOT keeps that fallback.
        let bump_slot = self.bump_tex.is_some() || self.bump_slots.0.iter().any(|p| p.is_some()) || crate::envflag::flag("REBORN_BUMPNOSLOT");
        // Small amounts count too: discogateway's mirror ball (Sphere 1, bump 0.0078 with a texture) reflects
        // the camera ray of pixel (374, 154) along (0.1015, 0.6992, −0.7077) from (−4.965, 3.772, −15.196),
        // i.e. off the normal (0.009, 0.324, −0.946), not the sphere's own (0.012, 0.304, −0.953).
        // REBORN_BUMPMIN=0.01 restores the old cut-off.
        // A negative bump height counts too (the bumps point in): gdb at the bump step (workdata/bumpnear.sh
        // materials1 "2.6130 0.4010 0.3800 0.03") on the logs, bump value -1: amount -20.000000 with vectors
        // such as (0.050640, -0.008004, -0.038774). Ours left them unbumped. REBORN_BUMPNEG=0 drops them.
        let neg_ok = std::env::var("REBORN_BUMPNEG").map_or(true, |v| v != "0");
        let bump_min: f32 = std::env::var("REBORN_BUMPMIN").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        if (self.bump > bump_min || (neg_ok && self.bump < 0.0)) && bump_slot {
            let tex = self.bump_tex.and_then(|p| textures.get(&p)).filter(|t| t.supported()).zip(perm).map(|(t, p)| (t.clone(), p.clone(), Default::default()));
            let k: f32 = std::env::var("REBORN_BUMPK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.3);
            let exact = tex.is_some() && !crate::envflag::flag("REBORN_OLDBUMP");
            let amount = if exact { self.bump * 20.0 } else if tex.is_some() { self.bump * k } else { (self.bump * 0.15).min(0.6) };
            // Two- or three-slot bump channels mix the slots' vectors like the colour mixer.
            let mix_off = [0, 1].map(|k| {
                if k == 0 {
                    return false;
                }
                let Some(t) = self.bump_slots.0[k].and_then(|p| textures.get(&p)) else { return false };
                let by_name = std::env::var("REBORN_SHARERULE").as_deref() == Ok("name");
                let same = |e: &crate::btexture::Texture| {
                    if by_name {
                        return e.name == t.name;
                    }
                    // From the texture block on, the components' bump words (c+4) aside.
                    let skip = |i: usize| [0x50usize, 0x160, 0x270].iter().any(|&c| (0x1f8 + c + 4..0x1f8 + c + 8).contains(&i));
                    let end = if std::env::var("REBORN_SHARERULE").as_deref() == Ok("comps") { (0x1f8 + 0x380).min(t.raw.len()) } else { (0x1f8 + 0x41c).min(t.raw.len()) };
                    e.raw.len() == t.raw.len() && (0x1f8..end).all(|i| skip(i) || e.raw[i] == t.raw[i])
                };
                let own = self.bump_slots.0[k];
                let hit = !self.bump_earlier.iter().any(|p| Some(*p) == own) && self.bump_earlier.iter().filter_map(|p| textures.get(p)).any(|e| same(e));
                if crate::envflag::flag("REBORN_SHAREDEBUG") {
                    let best = self.bump_earlier.iter().filter_map(|p| textures.get(p)).map(|e| (0..e.raw.len().min(t.raw.len())).filter(|&i| e.raw[i] != t.raw[i]).collect::<Vec<_>>()).min_by_key(|d| d.len());
                    eprintln!("bump slot {k} shared {hit} earlier {} tex {} id {:?} best {:?}", self.bump_earlier.len(), t.name, t.raw.iter().enumerate().fold(0u64, |h, (i, &x)| h.wrapping_mul(1099511628211).wrapping_add(x as u64 ^ i as u64)), best.map(|d| d.into_iter().take(16).collect::<Vec<_>>()));
                }
                hit && !crate::envflag::flag("REBORN_BUMPSHARED")
            });
            let mix = perm.filter(|_| exact && !crate::envflag::flag("REBORN_NOBUMPMIX")).and_then(|perm| {
                let (sl, sel) = self.bump_slots;
                let src = |k: usize| -> Option<crate::material::MixSrc> {
                    let p = sl[k]?;
                    if let Some(t) = textures.get(&p).filter(|t| t.supported()) {
                        return Some(crate::material::MixSrc::Proc((t.clone(), perm.clone(), crate::material::TexSpace::default())));
                    }
                    picts.get(&p).map(|pc| crate::material::MixSrc::Pict(pc.clone(), crate::material::TexSpace::default()))
                };
                match sel & 0xf {
                    4 => match (src(0), src(1), src(2)) {
                        (Some(a), Some(b), Some(c)) => Some(crate::material::ChanMix::Value(a, b, c)),
                        _ => None,
                    },
                    2 => src(0).zip(src(1)).map(|(a, b)| crate::material::ChanMix::Alt(a, b, 0.0)),
                    _ => None,
                }
            });
            // Distance Blur. REBORN_NODISTBLUR leaves the bump as it is.
            let first = self.bump_slots.0[0].or(self.bump_tex);
            let fade = if self.flags & 0x10 == 0 || crate::envflag::flag("REBORN_NODISTBLUR") {
                0.0
            } else if let Some(t) = first.and_then(|p| textures.get(&p)) {
                t.mapping.scale[0] as f32 * 0.00016
            } else {
                first.and_then(|p| picts.get(&p)).map_or(0.0, |p| p.mapping.scale[0] as f32 * 0.0004)
            };
            m.bump = Some(crate::material::Bump { amount, scale: 1.0, tex, exact, mix, cube_local: None, mix_off, fade });
        }
        m
    }
}

/// A camera memory: the camera as it stood, and the view it was seen in (0 the camera's, 1 to 6
/// the side ones in the view control's order, 7 the director's). The file does not keep the view:
/// a memory read from it goes to the camera (the C3dBaseCamera's word 0xb88 is not in the record).
#[derive(Clone)]
pub struct ViewDot {
    pub kind: usize,
    pub cam: Camera,
    /// Record word 0x10c: the trackball's mode is in it.
    pub flags: u32,
    pub checks: crate::camsave::Checks,
}

struct BrCamera {
    /// Runtime pointer of the camera record (tracking links name it).
    ptr: u32,
    /// The record's placement (children linked to the camera are stored relative to it).
    rec: (Mat3, Vec3),
    pos: Vec3,
    fwd: Vec3,
    up: Vec3,
    fov: f32,
    zoom: (f32, f32),
    pan: (f32, f32),
    /// The same in the record's doubles (see scene::CameraHi).
    hi: Option<crate::scene::CameraHi>,
    /// From the camera's place to its pivot (record t2, when t1 is not zero).
    to_pivot: Option<Vec3>,
}

/// A camera record's pose.
fn br_camera(ptr: u32, r: &Rec) -> BrCamera {
    let (m, t) = r.placement();
    // The camera's orientation is M2 (0x17c) alone, with the Cam_eBank track entering as
    // Rz(−bank): gdb, Bryce's first 20 camera rays in oldcanyon (bank track −0.02, M1 =
    // Rz(+0.02)) fit a pinhole (residual 7e-7) that lands on an axis-aligned 640/15-pixel
    // grid of ours only with M2 alone and the bank negated; M2·M1 left a 1.146° roll.
    // REBORN_CAMM1 keeps M2·M1, REBORN_BANKSIGN=1 the old bank sign.
    let m = if crate::envflag::flag("REBORN_CAMM1") { m } else { r.mat3(0x17c) };
    BrCamera {
        ptr,
        rec: (m, t),
        pos: t,
        fwd: m.z_axis.normalize(),
        up: m.y_axis.normalize(),
        fov: r.f64(0x2d4) as f32,
        zoom: (r.f64(0x2fc) as f32, r.f64(0x304) as f32),
        pan: (r.f64(0x2ec) as f32, r.f64(0x2f4) as f32),
        hi: (!crate::envflag::flag("REBORN_CAMM1")).then(|| {
            let (m1, t1, m2, t2) = (r.dmat3(0x11c), r.dvec3(0x164), r.dmat3(0x17c), r.dvec3(0x1c4));
            let _ = m1;
            crate::scene::CameraHi { pos: m2 * t1 + t2, fwd: m2.z_axis.normalize(), up: m2.y_axis.normalize(), fov: r.f64(0x2d4), zoom: (r.f64(0x2fc), r.f64(0x304)), pan: (r.f64(0x2ec), r.f64(0x2f4)), film: r.f64(0x2dc) }
        }),
        to_pivot: Some((r.dmat3(0x17c) * -r.dvec3(0x164)).as_vec3()).filter(|p| p.is_finite() && p.length() > 1e-6),
    }
}

/// Rotation matrix (row-vector convention rows) from a quaternion (x, y, z, w).
/// Orientation track (Obj_eOrient, keys of 4 f64 + an f32 spin count): Bryce's 0x514c90 slerps
/// key k to key k+1 over the linear time fraction, the shortest way plus `spin` half-turns
/// (spin from key k+1): phi = acos|q0.q1| + spin*pi, out = sin(theta - phi*t)/sin(theta)*q0
/// ± sin(phi*t)/sin(theta)*q1. Matched pendulum's cylinder in Bryce's memory exactly.
fn orient_slerp(d: &[u8]) -> Option<[f64; 4]> {
    let (keys, k, f, _) = track_bracket_tcb(d)?;
    let q = |i: usize| -> Option<[f64; 4]> {
        let (v, le) = *keys.get(i)?;
        (v.len() >= 32).then(|| [0, 1, 2, 3].map(|j| get_f64(v, 8 * j, le)))
    };
    let a = q(k)?;
    if crate::envflag::flag("REBORN_ORIENTDEBUG") {
        eprintln!("orient: {} keys k {k} f {f:.5} len {}", keys.len(), d.len());
        if crate::envflag::flag("REBORN_ORIENTHEX") {
            for (i, c) in d.chunks(4).enumerate() {
                let w = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                eprintln!("    +{:3}: {w:08x} f32 {:<14e} f64here {:e}", i * 4, f32::from_bits(w), if i * 4 + 8 <= d.len() { f64::from_le_bytes(d[i * 4..i * 4 + 8].try_into().unwrap()) } else { 0.0 });
            }
        }
        for i in 0..keys.len() {
            let (v, le) = keys[i];
            eprintln!("   key {i}: {:?} spin {:?}", q(i), (v.len() >= 36).then(|| get_f32(v, 32, le)));
        }
    }
    if f <= 0.0 || k + 1 >= keys.len() {
        return Some(a);
    }
    let b = q(k + 1)?;
    let (v1, l1) = keys[k + 1];
    let spin = if v1.len() >= 36 { get_f32(v1, 32, l1) as f64 } else { 0.0 };
    let spin = if spin.is_finite() && spin.abs() < 1000.0 { spin } else { 0.0 };
    let mut dot: f64 = (0..4).map(|i| a[i] * b[i]).sum();
    let flip = dot < 0.0;
    if flip {
        dot = -dot;
    }
    let (wa, mut wb) = if 1.0 - dot < 1e-10 {
        (1.0 - f, f)
    } else {
        let th = dot.min(1.0).acos();
        let ph = th + spin * std::f64::consts::PI;
        let s = 1.0 / th.sin();
        ((th - ph * f).sin() * s, (ph * f).sin() * s)
    };
    if flip {
        wb = -wb;
    }
    Some([0, 1, 2, 3].map(|i| wa * a[i] + wb * b[i]))
}

pub(crate) fn quat_rows(q: [f32; 4]) -> Mat3 {
    // Interpolated keys are not unit length: normalise so the rotation stays a rotation.
    let len = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    let [x, y, z, w] = if len > 1e-6 { q.map(|v| v / len) } else { [0.0, 0.0, 0.0, 1.0] };
    let r0 = Vec3::new(1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w));
    let r1 = Vec3::new(2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w));
    let r2 = Vec3::new(2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y));
    // As a column-vector glam matrix, the record's row i becomes column i.
    Mat3::from_cols(r0, r1, r2)
}


// ---------------------------------------------------------------------------
// Time-0 materialisation: every animatable property has a track record written just before
// its owner, and on load Bryce evaluates the tracks at time 0, overriding the record's own
// fields. We do the same by writing each track's first key into a copy of the owner record.
// ---------------------------------------------------------------------------

fn is_track(class: &str) -> bool {
    class.contains("_e") || class.starts_with("Light_")
}

/// Whether a record of class `owner` can name one of class `part` by its address at byte `at`. An
/// address alone does not tell: preset files are put together from many runs of the program, and in
/// Rocks&Trees.obp the texture of "Rock" has the address of another preset's diffuse colour track,
/// which gave the rock that one's picture; the track of one property can have the address another
/// preset's material has for another property. (Within one class every address is its own.)
/// REBORN_ADDRESS_ALONE: true for everything, as before.
pub fn belongs(owner: &str, at: usize, part: &str) -> bool {
    if crate::envflag::flag("REBORN_ADDRESS_ALONE") {
        return true;
    }
    let texture = matches!(part, "C3dTexture" | "CPictTexture");
    match owner {
        "C3dBaseMaterial" => texture && at < 900 || crate::matsave::PROPS.iter().any(|p| p.0 == at && p.1 == part),
        "C3dTexture" | "CPictTexture" if part.starts_with("Btx_") => crate::matsave::TEXTURE_PROPS.iter().any(|p| p.0 == at && p.1 == part),
        "C3dTexture" => false,
        "CPictTexture" => part == "C3dCImage" && at == 0x1f8,
        "C3dBaseSky" => part.starts_with("Sky_") || texture || part.starts_with("Obj_"),
        "C3dCImage" => false,
        o if o.starts_with("Mat_") => texture,
        o if is_track(o) => false,
        _ => match at {
            488 | 492 | 496 | 500 | 504 | 508 if is_track(part) => part == ["Obj_ePathT", "Obj_ePosition", "Obj_eOrient", "Obj_eScale", "Obj_eShear", "Obj_eOrigin"][(at - 488) / 4],
            _ => part == "C3dBaseMaterial" && at == 0x118 || is_track(part) && !["Obj_", "Mat_", "Btx_", "Sky_"].iter().any(|p| part.starts_with(p)),
        },
    }
}

/// Scene time the tracks are evaluated at on load (the document's saved current time).
static EVAL_TIME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Set when the import was asked for an explicit time (not the document's saved current time).
static EXPLICIT_TIME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Value bytes of a track's key in effect at the document's current time.
/// Keys after the first are laid out at a stride of value + 44 bytes; the time of key k (k >= 1)
/// is the f64 right after key k-1's value, followed by an interpolation word (2 in every sample).
/// The held key is used (no interpolation yet): saved scenes sit at time 0 or at the end.
/// How a track's value bytes interpolate between keys.
#[derive(Clone, Copy)]
enum Lerp {
    /// `n` f64s from the start (positions, angles, scales, quaternions).
    F64(usize),
    /// `n` f32s from byte `at` (colours, values in channel blocks).
    F32(usize, usize),
}

/// The keys of a track around the evaluation time: every key's (value, le), the key at or before
/// the time, and the fraction (0..1) towards the next key.
/// A keyed track at the evaluation time: its keys, the bracketing key and fraction (see track_bracket_fle).
/// A track record's play mode (the Animation tab's): 0 one-shot, 3 repeat, 2 pendulum, 1 circular
/// (real/pm1, pm2, pm3: the dialog writes it to the object's Obj_ePosition track alone).
/// Of the sample scenes only pendulum has another than 0, 2 in 11 tracks.
pub const PLAY_MODE: usize = 0x14;

/// A track record's play mode.
pub fn track_play(d: &[u8]) -> Option<u32> {
    let (_, _, le) = track_key_offsets(d)?;
    let b: [u8; 4] = d[PLAY_MODE..PLAY_MODE + 4].try_into().ok()?;
    Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
}

/// The time in a track with keys from `a` to `b` that is played at `t` past them (0x51d0e0, the
/// mode at the track's +0x28): repeat and circular start again at `a`, pendulum goes back and
/// forth, anything else stands still at the last key.
pub fn play_time(mode: u32, t: f64, a: f64, b: f64) -> f64 {
    let len = b - a;
    if t <= b || len <= 1e-9 || !(1..=3).contains(&mode) {
        return t;
    }
    let u = (t - b) / len;
    let (k, f) = (u.trunc(), u.fract() * len);
    if mode == 2 && k as i64 % 2 == 0 { b - f } else { a + f }
}

/// When a track's first key is: at 148, where every later key has its time 44 bytes before the value
/// too. It is not always 0: pendulum's Radial Light 1 has one key, at 1.53 s, and real Bryce 3D
/// nudging it at 1.4 s puts a key before that one (real/hg4); etw's rings start at 0.11 s.
/// `second`: the next key's time, which bounds it. REBORN_FIRSTKEY0: always 0, as before.
pub(crate) fn first_key_time(d: &[u8], second: Option<f64>, le: bool) -> f64 {
    if d.len() < 156 || crate::envflag::flag("REBORN_FIRSTKEY0") {
        return 0.0;
    }
    let t = get_f64(d, 148, le);
    if t.is_finite() && (0.0..1e6).contains(&t) && second.is_none_or(|s| t <= s) { t } else { 0.0 }
}

fn track_bracket_tcb(d: &[u8]) -> Option<(Vec<(&[u8], bool)>, usize, f64, Vec<[f64; 3]>)> {
    match track_bracket_fle(d, false)? {
        Some(r) => Some(r),
        None => Some((vec![track_key0(d)?], 0, 0.0, vec![[0.0; 3]])),
    }
}

fn track_bracket_fle(d: &[u8], fle_flip: bool) -> Option<Option<(Vec<(&[u8], bool)>, usize, f64, Vec<[f64; 3]>)>> {
    let t = f64::from_bits(EVAL_TIME.load(std::sync::atomic::Ordering::Relaxed));
    let first = track_key0(d)?;
    if d.len() < 240 || track_nkeys(d) < 2 {
        return Some(Some((vec![first], 0, 0.0, vec![[0.0; 3]])));
    }
    let le = first.1;
    let u32at = |o: usize| {
        let b = [d[o], d[o + 1], d[o + 2], d[o + 3]];
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    };
    let n = u32at(8) as usize;
    let fle = le != fle_flip;
    let f64at = |o: usize| get_f64(d, o, fle);
    // The value length: the first spacing at which every later key carries its interpolation word
    // (2) after a non-decreasing time. Searching only for a later key with time > 0
    // (REBORN_TRACKMARK) misread tracks whose second key also sits at time 0 (watertest's sun).
    let n_all = u32at(8) as usize;
    let valid_w = |vlen: usize, words: &[u32]| {
        let stride = vlen + 44;
        let mut prev = 0.0;
        (1..n_all).all(|k| {
            let at = 192 + k * stride;
            if at + vlen > d.len() || !words.contains(&u32at(at - 36)) {
                return false;
            }
            let t = f64at(at - 44);
            let ok = t.is_finite() && t >= prev;
            prev = t;
            ok
        })
    };
    let valid = |vlen: usize| valid_w(vlen, &[2]);
    let vlen = if let Some((v, _)) = height_key(d, fle).filter(|v| 192 + n_all * v.0 + (n_all - 1) * 44 <= d.len()) {
        v
    } else if crate::envflag::flag("REBORN_TRACKMARK") {
        let Some(mark) = (196..d.len().saturating_sub(4)).step_by(4).find(|&p| u32at(p) == 2 && f64at(p - 8) > 0.0) else {
            return None;
        };
        mark - 8 - 192
    } else {
        // Keys all at time 0 carry no interpolation word (asteroidcloud's material channels): fall
        // back to the length implied by the key count when that layout holds.
        match (196..d.len().saturating_sub(4)).step_by(4).find(|&p| u32at(p) == 2 && f64at(p - 8) >= 0.0 && valid(p - 8 - 192)) {
            Some(mark) => mark - 8 - 192,
            None if valid_w(first.0.len(), &[0, 2]) => first.0.len(),
            None => return None,
        }
    };
    let stride = vlen + 44;
    let mut keys = Vec::new();
    let mut times = Vec::new();
    let mut tcb = Vec::new();
    for k in 0..n {
        let at = 192 + k * stride;
        if at + vlen > d.len() {
            break;
        }
        keys.push((&d[at..at + vlen], fle));
        tcb.push([0.0; 3]);
        times.push(if k == 0 { 0.0 } else { f64at(at - 44) });
    }
    if times.len() > 1 {
        times[0] = first_key_time(d, Some(times[1]), fle);
    }
    // Past its last key a track goes on as its play mode says (REBORN_NOPLAYMODE: it stays there).
    let t = match (times.first(), times.last()) {
        (Some(&a), Some(&b)) if times.len() == n && !crate::envflag::flag("REBORN_NOPLAYMODE") => play_time(u32at(PLAY_MODE), t, a, b),
        _ => t,
    };
    // After the last key's value comes the track's time map (the same block as an Obj_ePathT track's, read
    // by 0x5cefc0: count at +8, 28-byte (x, y, word) points from +44): t' = map((t - t0) / length) x length
    // + t0, and the keys are bracketed at t'. gdb, syncrovelo (workdata/diskmat.sh syncrovelo 300 30: the
    // hit group's matrix, object +0x388): rows (0.4476453, 0.8941538, 0.0101290) (-0.8941488, 0.4474514,
    // 0.0168870) (0.0105674, -0.0166162, 0.9998061). Its Obj_eOrient track has keys at 0 and 13.090825
    // (spin 2) and the map (0, 0) (0.208455, 0.076028) (0.763200, 0.873671) (1, 1); the document's time
    // is 13. The slerp at the linear fraction 0.993062 is 0.045 off those rows; the fraction that
    // reproduces them to 3e-6 is 0.997548, and the map gives 0.9975476 at 0.993062.
    // REBORN_NOTIMEMAP brackets at t itself.
    let t = (|| {
        if crate::envflag::flag("REBORN_NOTIMEMAP") || times.len() < 2 || times.len() != n {
            return None;
        }
        let m = 192 + (n - 1) * stride + vlen;
        if m + 44 > d.len() {
            return None;
        }
        let cnt = u32at(m + 8) as usize;
        if !(2..=1024).contains(&cnt) || m + 44 + 28 * cnt > d.len() {
            return None;
        }
        let f32at = |o: usize| f32::from_bits(u32at(o)) as f64;
        let pts: Vec<(f64, f64, u32)> = (0..cnt).map(|j| (f32at(m + 44 + 28 * j), f32at(m + 48 + 28 * j), u32at(m + 52 + 28 * j))).collect();
        let sane = pts.iter().all(|p| p.0.is_finite() && p.1.is_finite() && (-1e-6..=1.0 + 1e-6).contains(&p.0) && p.2 <= 0xff) && pts.windows(2).all(|w| w[1].0 >= w[0].0) && pts[0].0 == 0.0 && pts[cnt - 1].0 == 1.0;
        // The default map, the diagonal, is the identity.
        if !sane || (cnt == 2 && pts[0].1 == 0.0 && pts[1].1 == 1.0) {
            return None;
        }
        let (t0, t1) = (times[0], times[n - 1]);
        (t1 > t0 && t > t0 && t < t1).then(|| time_map(&pts, (t - t0) / (t1 - t0)) * (t1 - t0) + t0)
    })()
    .unwrap_or(t);
    // A key a hair after `t` is not there yet: real duck's skull moved on the last frame has a key
    // at 20.049999237 (the document's time, a float) beside its old one at 20.049999552, and stands
    // at the new one (real/kk4). The search is 0x51ce60, with 1e-10 (0x6270b0).
    // REBORN_KEY_SLACK: within a millionth of a second, as before.
    let slack = if crate::envflag::flag("REBORN_KEY_SLACK") { 1e-6 } else { 1e-10 };
    let k = times.iter().rposition(|&kt| kt <= t + slack).unwrap_or(0);
    // Several blocks that all sit at time 0 are not a time sequence: the first one holds the value. gdb at
    // the bump step 0x5617e2 on channelmarker's water (Mat_eBump with four 40-byte blocks, all at time 0:
    // 0.2712, 0.3729, 0.1356, 0.3729): amount 5.423728 = 20 × 0.27119, the first block; taking the last
    // gave 7.4576 and waves 1.37 times too steep. REBORN_LASTEQKEY keeps the last.
    let k = if times.len() > 1 && times.iter().all(|&kt| kt == 0.0) && !crate::envflag::flag("REBORN_LASTEQKEY") { 0 } else { k };
    if crate::envflag::flag("REBORN_TRACKDEBUG") {
        let vals: Vec<String> = keys.iter().map(|(kd, kle)| (0..(kd.len() / 8).min(3)).map(|i| format!("{:.6}", get_f64(kd, 8 * i, *kle))).collect::<Vec<_>>().join(",")).collect();
        eprintln!("track: t {t:.3} vlen {vlen} times {times:?} -> key {k} vals {vals:?}");
    }
    let f = match times.get(k + 1) {
        Some(&t1) if t1 > times[k] + 1e-9 && t > times[k] => ((t - times[k]) / (t1 - times[k])).clamp(0.0, 1.0),
        _ => 0.0,
    };
    NEAR_KEY.with(|c| {
        c.set(match times.get(k + 1) {
            Some(_) if (t - times[k]).abs() < 1e-4 => Some(k),
            Some(&t1) if (t - t1).abs() < 1e-4 => Some(k + 1),
            _ => None,
        })
    });
    Some(Some((keys, k, f, tcb)))
}

thread_local! {
    /// The key less than a ten-thousandth of a second from the time the last bracket was made for.
    static NEAR_KEY: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// The first `n` doubles of a track's value at `t`: an orientation track's by its own slerp.
pub(crate) fn track_doubles_at(d: &[u8], orient: bool, n: usize, t: f64) -> Option<[f64; 4]> {
    use std::sync::atomic::Ordering::Relaxed;
    let keep = EVAL_TIME.swap(t.to_bits(), Relaxed);
    let r = if orient {
        orient_slerp(d)
    } else {
        track_value(d, Lerp::F64(n)).filter(|(v, _)| v.len() >= 8 * n).map(|(v, le)| std::array::from_fn(|j| if j < n { get_f64(&v, 8 * j, le) } else { 0.0 }))
    };
    EVAL_TIME.store(keep, Relaxed);
    r
}

/// A track's value at `t` as the bytes of a key's own numbers, by the same rules `materialize`
/// goes by, and their byte order.
pub(crate) fn track_now(class: &str, d: &[u8], t: f64) -> Option<(Vec<u8>, bool)> {
    use std::sync::atomic::Ordering::Relaxed;
    let keep = EVAL_TIME.swap(t.to_bits(), Relaxed);
    let le = track_key_offsets(d).map(|o| o.2);
    let put = |v: &[f64], le: bool| v.iter().flat_map(|v| if le { v.to_le_bytes() } else { v.to_be_bytes() }).collect::<Vec<u8>>();
    let r = if class == "Obj_eOrient" || class == "Btx_eTrnRot" {
        orient_slerp(d).zip(le).map(|(q, le)| (put(&q, le), le))
    } else {
        let (kind, n, line) = match class {
            "Obj_ePosition" | "Obj_eOrigin" | "Cam_eCraOrient" => (Lerp::F64(3), 24, false),
            "Obj_eScale" | "Obj_eShear" | "SunL_eSunVctr" => (Lerp::F64(3), 24, true),
            "Obj_ePathT" => (Lerp::F64(1), 8, false),
            "Light_C" | "SunL_eDiscClr" | "SunL_eHaloClr" => (Lerp::F32(0, 3), 12, true),
            c if c.starts_with("Sky_e") && c.ends_with('C') => (Lerp::F32(0, 3), 12, true),
            c if c.starts_with("CubeL_") || c.starts_with("PyrL_") => (Lerp::F32(0, 1), 4, true),
            _ => (Lerp::F64(1), 8, true),
        };
        track_value_mode(d, kind, line.then_some("linear")).filter(|(v, _)| v.len() >= n).map(|(v, le)| {
            let v = v[..n].to_vec();
            if class != "SunL_eSunVctr" {
                return (v, le);
            }
            let p = [0, 1, 2].map(|i| get_f64(&v, 8 * i, le));
            let l = p.iter().map(|x| x * x).sum::<f64>().sqrt();
            (if l > 1e-9 { put(&p.map(|x| x / l), le) } else { v }, le)
        })
    };
    EVAL_TIME.store(keep, Relaxed);
    r
}

/// A track's value at the evaluation time. Between keys Bryce moves smoothly through them: a
/// Catmull-Rom spline over the neighbouring keys (REBORN_TRACKLERP=step|linear for comparison).
fn track_value(d: &[u8], kind: Lerp) -> Option<(std::borrow::Cow<'_, [u8]>, bool)> {
    track_value_mode(d, kind, None)
}

/// `track_value` with the interpolation forced (`Some("linear")` for the sun direction, which
/// Bryce interpolates linearly between keys and then normalises: watertest's sun in memory).
fn track_value_mode<'a>(d: &'a [u8], kind: Lerp, force: Option<&str>) -> Option<(std::borrow::Cow<'a, [u8]>, bool)> {
    let (keys, k, f, tcb) = track_bracket_tcb(d)?;
    let (v1, le) = keys[k];
    let env_mode = std::env::var("REBORN_TRACKLERP").unwrap_or_default();
    let mode = match force {
        Some(m) if env_mode.is_empty() && !crate::envflag::flag("REBORN_SUNVKB") => m.to_string(),
        _ => env_mode,
    };
    // Only the keys of a position and an origin carry handles, and only their class goes along the
    // curve (0x5171e0 has no other caller among the tracks' evaluators, 0x5191e0); scale, shear, the
    // camera's turn, bank and the rest run evenly. Real watertest scrubbed to 1.8 s of 5.4667
    // (real/wt1, saved): pitch 0.13683 and yaw 2.32278 between (0.15, 2.31619) and (0.11, 2.33619),
    // 0.329 of the way at 0.329 of the time. REBORN_PLAINEASE: the curve for all, as before.
    let mode = match kind {
        Lerp::F64(n) if mode.is_empty() && v1.len() < 8 * n + 12 && !crate::envflag::flag("REBORN_PLAINEASE") => "linear".to_string(),
        _ => mode,
    };
    let n_keys = keys.len();
    // Tension / continuity / bias: three f32s right after the key's doubles, when present.
    let tcb: Vec<[f64; 3]> = match kind {
        Lerp::F64(n) => keys.iter().map(|(v, kle)| if v.len() >= 8 * n + 12 { [0, 1, 2].map(|i| get_f32(v, 8 * n + 4 * i, *kle) as f64) } else { [0.0; 3] }).collect(),
        _ => tcb,
    };
    let tcb: Vec<[f64; 3]> = tcb.into_iter().map(|a| if a.iter().all(|x| x.is_finite() && x.abs() <= 1.0) { a } else { [0.0; 3] }).collect();
    // Bryce's track segments (0x5171e0, verified against it in an emulator): a cubic Bézier in the
    // segment's time fraction. At an inner key the handles are the key ± a Kochanek–Bartels
    // tangent scaled by 0.19:
    //   out = 0.19·(1−T)·[(1+C)(1+B)·(p − prev) + (1−C)(1−B)·(next − p)]
    //   in  = 0.19·(1−T)·[(1−C)(1+B)·(p − prev) + (1+C)(1−B)·(next − p)]
    // At an end key the handle is p + a·(q − p) + a·(1+C)·(h − q), with a = 0.19 + T, q the
    // neighbouring key and h that key's handle on this segment (B unused). With two keys both
    // handles sit at the midpoint. Times do not scale the tangents.
    let kb = |p: [f64; 4], k1: usize| -> f64 {
        // p = values of keys k1-1, k1, k1+1, k1+2 (missing ones unused).
        let tan = |i: usize, pm: f64, p0: f64, pp: f64, out: bool| {
            let [t, c, b] = tcb.get(i).copied().unwrap_or([0.0; 3]);
            let (a1, a2) = if out { ((1.0 + c) * (1.0 + b), (1.0 - c) * (1.0 - b)) } else { ((1.0 - c) * (1.0 + b), (1.0 + c) * (1.0 - b)) };
            0.19 * (1.0 - t) * (a1 * (p0 - pm) + a2 * (pp - p0))
        };
        let (p1, p2) = (p[1], p[2]);
        let (h1, h2);
        if n_keys == 2 {
            h1 = 0.5 * (p1 + p2);
            h2 = h1;
        } else {
            let first = k1 == 0;
            let last = k1 + 2 >= n_keys;
            let out1 = if first { None } else { Some(p1 + tan(k1, p[0], p1, p2, true)) };
            let in2 = if last { None } else { Some(p2 - tan(k1 + 1, p1, p2, p[3], false)) };
            let end = |pe: f64, q: f64, h: f64, i: usize| {
                let [t, c, _] = tcb.get(i).copied().unwrap_or([0.0; 3]);
                let a = 0.19 + t;
                pe + a * (q - pe) + a * (1.0 + c) * (h - q)
            };
            h1 = out1.unwrap_or_else(|| end(p1, p2, in2.unwrap_or(p1), k1));
            h2 = in2.unwrap_or_else(|| end(p2, p1, out1.unwrap_or(p2), k1 + 1));
        }
        let u = f;
        let v = 1.0 - u;
        v * v * v * p1 + 3.0 * u * v * v * h1 + 3.0 * u * u * v * h2 + u * u * u * p2
    };
    // A material channel within 0.0001 s of a key is that key's, its textures too (0x56a530, 0x56cc..,
    // constant 0x6296e0): watertest is saved at 3.2633330822 s with its last key at 3.2633331958, and
    // renders with the last key's textures. REBORN_CHANNEL_NOSNAP: between the keys all the same.
    if matches!(kind, Lerp::F32(28, _)) && !crate::envflag::flag("REBORN_CHANNEL_NOSNAP") {
        if let Some(&(v, l)) = NEAR_KEY.with(|c| c.get()).and_then(|i| keys.get(i)) {
            return Some((std::borrow::Cow::Borrowed(v), l));
        }
    }
    if f <= 0.0 || k + 1 >= keys.len() || mode == "step" {
        return Some((std::borrow::Cow::Borrowed(v1), le));
    }
    let v0 = keys[k.saturating_sub(1)].0;
    let v2 = keys[k + 1].0;
    let v3 = keys[(k + 2).min(keys.len() - 1)].0;
    let (first, last) = (k == 0, k + 2 >= keys.len());
    let spline = |p0: f64, p1: f64, p2: f64, p3: f64| {
        if mode == "linear" {
            return p1 + (p2 - p1) * f;
        }
        if mode.is_empty() || mode == "kb" {
            return kb([p0, p1, p2, p3], k);
        }
        if mode != "catmull" {
            // Earlier fit (REBORN_TRACKLERP=hermite): (channelmarker's camera sampled in memory at u = 0.25 / 0.5 / 0.75 / 0.86 between
            // its two keys: 0.297 / 0.500 / 0.703 / 0.819): Hermite with tangents 0.75·(next − previous),
            // the missing neighbour at either end reflected (2·p1 − p2), as on motion paths.
            let p0 = if first { 2.0 * p1 - p2 } else { p0 };
            let p3 = if last { 2.0 * p2 - p1 } else { p3 };
            let (m1, m2) = (0.75 * (p2 - p0), 0.75 * (p3 - p1));
            let (f2, f3) = (f * f, f * f * f);
            return (2.0 * f3 - 3.0 * f2 + 1.0) * p1 + (f3 - 2.0 * f2 + f) * m1 + (-2.0 * f3 + 3.0 * f2) * p2 + (f3 - f2) * m2;
        }
        let (f2, f3) = (f * f, f * f * f);
        0.5 * (2.0 * p1 + (p2 - p0) * f + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * f2 + (3.0 * p1 - p0 - 3.0 * p2 + p3) * f3)
    };
    let mut out = v1.to_vec();
    match kind {
        Lerp::F64(n) => {
            // Quaternions (4 values): q and −q are the same turn; take neighbours on v1's side.
            let sign = |v: &[u8]| {
                if n == 4 && out.len() >= 32 && (0..4).map(|i| get_f64(v, 8 * i, le) * get_f64(v1, 8 * i, le)).sum::<f64>() < 0.0 { -1.0 } else { 1.0 }
            };
            let (s0, s2, s3) = (sign(v0), sign(v2), sign(v3));
            for i in 0..n {
                let o = 8 * i;
                if o + 8 > out.len() {
                    break;
                }
                let g = |v: &[u8]| get_f64(v, o, le);
                put_f64(&mut out, o, spline(s0 * g(v0), g(v1), s2 * g(v2), s3 * g(v3)), le);
            }
        }
        Lerp::F32(at, n) => {
            for i in 0..n {
                let o = at + 4 * i;
                if o + 4 > out.len() {
                    break;
                }
                let g = |v: &[u8]| get_f32(v, o, le) as f64;
                put_f32(&mut out, o, spline(g(v0), g(v1), g(v2), g(v3)) as f32, le);
            }
            // A channel block's texture slot (the 28 bytes before the values): on the way from a key
            // without a texture to one with it, the texture is already there. pendulum's bob, a volume
            // (flags 0x10148) whose material record names no texture: its Mat_eDiffuseC track has key 0
            // plain (0.596, 0, 0.596) and key 1 at 1.53 s with `brtx` -> Starflowers; at 1.4 s Bryce
            // draws the bob banded grey-blue, not flat. REBORN_KEYTEXHOLD keeps key k's slot.
            let tagged = |v: &[u8]| v.len() >= 28 && (&v[..4] == b"brtx" || &v[..4] == b"xtrb");
            // Otherwise two keys with different slots are both worked out and mixed (material::Later).
            // REBORN_CHANNEL_NOBLEND: only the texture that arrives is carried over, as before.
            let blend = at == 28 && !crate::envflag::flag("REBORN_CHANNEL_NOBLEND");
            if blend && v1.len() >= 28 && v2.len() >= 28 && v1[..28] != v2[..28] && !crate::envflag::flag("REBORN_KEYTEXHOLD") {
                let tag = |v: &[u8]| [0, 8, 16].iter().any(|&o| matches!(&v[o..o + 4], b"brtx" | b"xtrb" | b"pctx" | b"xtcp"));
                if tag(v1) || tag(v2) {
                    NEXT_BLOCK.with(|c| c.set(Some((v2.to_vec(), f as f32))));
                }
            } else if at == 28 && !blend && !tagged(v1) && tagged(v2) && out.len() >= 28 && !crate::envflag::flag("REBORN_KEYTEXHOLD") {
                out[..28].copy_from_slice(&v2[..28]);
                KEYTEX_F.with(|c| c.set(Some(f as f32)));
            }
        }
    }
    Some((std::borrow::Cow::Owned(out), le))
}

thread_local! {
    /// The next key's channel block and the way there, when track_value_mode met different textures.
    static NEXT_BLOCK: std::cell::Cell<Option<(Vec<u8>, f32)>> = const { std::cell::Cell::new(None) };
    /// Material records on the way between such keys: the record with the next keys' blocks and the
    /// channels' weights.
    static NEXT_KEYS: std::cell::RefCell<HashMap<Vec<u8>, (Vec<u8>, [f32; 13])>> = std::cell::RefCell::new(HashMap::new());
    /// Set by track_value_mode when it carried a later key's texture slot over: the key fraction.
    static KEYTEX_F: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    /// Channel blocks (56 bytes, as written into a material record) whose texture slot came from a later
    /// key, with the key fraction.
    static KEYTEX_FADE: std::cell::RefCell<HashMap<Vec<u8>, f32>> = std::cell::RefCell::new(HashMap::new());
    /// Key times of each object's Obj_e / Cam_e tracks, by the object's block id (the camera that
    /// owns Cam_e tracks also under u32::MAX), collected by `materialize` for Import::key_times.
    static PLAY_MODES: std::cell::RefCell<HashMap<u32, u32>> = std::cell::RefCell::new(HashMap::new());
    /// The live camera's field of view by its track, when its record's own was kept (`cam_saved`).
    static CAM_FOV: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
    /// The terrains' own gradients and their shifts at the evaluation time, by block id. They are
    /// in no record, only in the tracks HF_eGradient and HF_eGradShift.
    static GRADIENTS: std::cell::RefCell<HashMap<u32, (Option<[[u8; 3]; 256]>, i32)>> = std::cell::RefCell::new(HashMap::new());
    static KEY_TIMES: std::cell::RefCell<HashMap<u32, Vec<f64>>> = std::cell::RefCell::new(HashMap::new());
    /// The same per track: (track class, key times), in file order.
    static TRACK_TIMES: std::cell::RefCell<HashMap<u32, Vec<(String, Vec<f64>)>>> = std::cell::RefCell::new(HashMap::new());
}

/// Key-0 value bytes of a track and the track's byte order (true = little-endian).
/// Number of keys in a track record.
pub(crate) fn track_nkeys(d: &[u8]) -> usize {
    if d.len() < 12 {
        return 0;
    }
    let b = [d[8], d[9], d[10], d[11]];
    let (l, bnum) = (u32::from_le_bytes(b) as usize, u32::from_be_bytes(b) as usize);
    if (1..100_000).contains(&l) { l } else if (1..100_000).contains(&bnum) { bnum } else { 0 }
}

/// Offsets of every key's value in a track record (key 0 at 192, then value + 44 apart), with the
/// value length, or None when the layout is not recognised.
pub fn track_key_offsets(d: &[u8]) -> Option<(Vec<usize>, usize, bool)> {
    // The record says how long the curve at its end is, and a value's length follows from that
    // (`tracks::layout`): materials' and the sky's tracks have a 2 among their values, which was
    // taken for a key's. REBORN_TRACKLEN_SCAN: looked for, as before.
    if !crate::envflag::flag("REBORN_TRACKLEN_SCAN") {
        if let Some((n, v, _, le)) = crate::tracks::layout(d) {
            return Some(((0..n).map(|k| 192 + k * (v + 44)).collect(), v, le));
        }
    }
    let (first, le) = track_key0(d)?;
    let n = track_nkeys(d);
    if n <= 1 {
        return Some((vec![192], first.len(), le));
    }
    let u32at = |o: usize| {
        let b = [d[o], d[o + 1], d[o + 2], d[o + 3]];
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    };
    let mark = (196..d.len().saturating_sub(4)).step_by(4).find(|&p| u32at(p) == 2 && get_f64(d, p - 8, le) > 0.0)?;
    let vlen = mark - 8 - 192;
    let offs: Vec<usize> = (0..n).map(|k| 192 + k * (vlen + 44)).filter(|&o| o + vlen <= d.len()).collect();
    (offs.len() == n).then_some((offs, vlen, le))
}

fn track_key0(d: &[u8]) -> Option<(&[u8], bool)> {
    if d.len() < 200 {
        return None;
    }
    for le in [true, false] {
        let b = [d[8], d[9], d[10], d[11]];
        let n = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as usize;
        if !(1..100_000).contains(&n) {
            continue;
        }
        let body = d.len() as i64 - 156 - (n as i64 - 1) * 8 - n as i64 * 36;
        if body <= 0 || body % n as i64 != 0 {
            continue;
        }
        let vlen = (body / n as i64) as usize;
        return d.get(192..192 + vlen).map(|v| (v, le));
    }
    // Tracks whose length does not split into equal keys because a time map follows the last key
    // (statue's camera Cam_eFOV: 3 keys 52 apart, 600 bytes): key 0's first double, the key layout being
    // found by track_bracket_fle.
    // REBORN_NOTRACKTAIL keeps them unread.
    if !crate::envflag::flag("REBORN_NOTRACKTAIL") && d.len() >= 200 {
        let b = [d[8], d[9], d[10], d[11]];
        for le in [true, false] {
            if (2..100_000).contains(&if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) {
                return Some((&d[192..200], le));
            }
        }
    }
    None
}

/// Each sky and sun track holding a single key gets its key's value from the sky or sun
/// record (in `bytes`, rewritten in place). Real Bryce does this when a Sky & Fog preset is
/// applied: File > New, "Simple Black Background", Save (real/skynew3/probe_sky.br3) differs
/// from the new document saved at once (real/nd_save/newdoc.br3) in the key values (bytes
/// 192..) of the tracks whose fields changed, and nowhere else in its tracks. Tracks with more
/// keys, chained blocks and channel blocks are left alone. Returns the number of tracks set.
pub fn set_single_keys_from_records(bytes: &mut [u8]) -> usize {
    let Ok(c) = Composite::parse(bytes.to_vec()) else { return 0 };
    let objs = c.objects();
    let mut n_set = 0;
    for t in &objs {
        let owner = if t.class.starts_with("Sky_e") {
            "C3dBaseSky"
        } else if t.class.starts_with("SunL_e") {
            "C3dSunLight"
        } else {
            continue;
        };
        let Some((off, kind)) = track_target(owner, &t.class) else { continue };
        let size = match kind {
            Kind::D => 8,
            Kind::C3 => 12,
            Kind::V3 => 24,
            Kind::F => 4,
            Kind::Blk(..) => continue,
        };
        let Some(rec) = objs.iter().find(|o| o.class == owner) else { continue };
        let Some((v, tle)) = track_key0(&t.data) else { continue };
        let keys = {
            let b = [t.data[8], t.data[9], t.data[10], t.data[11]];
            if tle { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
        };
        if keys != 1 || v.len() < size || rec.data.len() < off + size || c.is_chained(t.id) {
            continue;
        }
        let rle = record_le(owner, &rec.data);
        let elem = if matches!(kind, Kind::D | Kind::V3) { 8 } else { 4 };
        let mut val = rec.data[off..off + size].to_vec();
        if rle != tle {
            for e in val.chunks_mut(elem) {
                e.reverse();
            }
        }
        let Some((toff, _)) = c.block_range(t.id) else { continue };
        bytes[toff + 192..toff + 192 + size].copy_from_slice(&val);
        n_set += 1;
    }
    n_set
}

#[derive(Clone, Copy)]
enum Kind {
    D,       // one f64
    C3,      // three f32
    V3,      // three f64
    F,       // one f32
    Blk(usize, usize), // channel block (length, number of f32 values at +28)
}

/// The length of a height key's value: the grid's bytes, 0, 0, its side, then the grid.
fn height_key(d: &[u8], le: bool) -> Option<(usize, usize)> {
    let at = |o: usize| d.get(o..o + 4).map(|b| if le { u32::from_le_bytes(b.try_into().unwrap()) } else { u32::from_be_bytes(b.try_into().unwrap()) } as usize);
    let (len, side) = (at(192)?, at(204)?);
    ((16..=4096).contains(&side) && len == 2 * side * side && d.len() >= 192 + 16 + len).then_some((16 + len, side))
}

/// A terrain's gradient or its shift at the evaluation time, out of its track. A gradient's value
/// is 16 bytes, the first word its length 0x400, then 256 colours of 4 bytes (0, r, g, b with the
/// first unused), mixed by 256ths of the way between two keys (0x5163d0).
fn gradient_track(id: u32, class: &str, t: &[u8]) -> Option<()> {
    let (keys, k, f, _) = track_bracket_tcb(t)?;
    if class == "HF_eGradShift" {
        let at = |k: usize| keys.get(k).filter(|v| v.0.len() >= 4).map(|(v, le)| { let b = v[..4].try_into().unwrap(); if *le { i32::from_le_bytes(b) } else { i32::from_be_bytes(b) } });
        let a = at(k)?;
        let v = at(k + 1).filter(|_| f > 0.0).map_or(a, |b| a + ((b - a) as f64 * f) as i32);
        GRADIENTS.with(|m| m.borrow_mut().entry(id).or_default().1 = v);
        return Some(());
    }
    let at = |k: usize| keys.get(k).filter(|v| v.0.len() >= 16 + 1024).map(|(v, _)| std::array::from_fn::<[u8; 3], 256, _>(|i| [v[17 + 4 * i], v[18 + 4 * i], v[19 + 4 * i]]));
    let a = at(k)?;
    let w = (f * 256.0) as i32;
    let v = at(k + 1).filter(|_| w > 0).map_or(a, |b| std::array::from_fn(|i| std::array::from_fn(|j| (a[i][j] as i32 + ((b[i][j] as i32 - a[i][j] as i32) * w >> 8)) as u8)));
    GRADIENTS.with(|m| m.borrow_mut().entry(id).or_default().0 = Some(v));
    Some(())
}

/// A terrain's heights at the evaluation time, out of its HF_eHFMem track into its record as a plain
/// grid (0x515b40): with f the way from one key to the next in 65536ths, a + ((b - a) f >> 16),
/// taken at the greater side of the two by nearest rows and columns. No easing: its keys carry no
/// handles.
fn heights_track(d: &mut Vec<u8>, t: &[u8]) -> Option<()> {
    if d.len() < 900 {
        return None;
    }
    let tr = crate::tracks::Track::parse(t)?;
    let grid = |v: &[u8], le: bool| crate::terrsave::heights(v, le);
    let one = tr.keys.iter().all(|k| k.2.len() == tr.keys[0].2.len());
    let h = match track_bracket_tcb(t).filter(|_| one) {
        Some((keys, k, f, _)) => {
            let a = keys.get(k).and_then(|v| grid(v.0, v.1))?;
            match keys.get(k + 1).filter(|_| f > 0.0).and_then(|v| grid(v.0, v.1)) {
                Some(b) => crate::terrsave::between(&a, &b, f),
                None => a,
            }
        }
        // Grids of several sizes.
        None => {
            let (k, f) = crate::terrsave::way(&tr, f64::from_bits(EVAL_TIME.load(std::sync::atomic::Ordering::Relaxed)));
            let a = grid(&tr.keys[k].2, tr.le())?;
            match tr.keys.get(k + 1).filter(|_| f > 0.0).and_then(|v| grid(&v.2, tr.le())) {
                Some(b) => crate::terrsave::between(&a, &b, f),
                None => a,
            }
        }
    };
    let (h, n) = (h.v, h.n);
    let le = record_le("C3dHeightField", d);
    let tagged = match &d[0x2e8..0x2ec] {
        b"_elr" => Some(true),
        b"rle_" => Some(false),
        _ => None,
    };
    let was = {
        let b: [u8; 4] = d[0x2e0..0x2e4].try_into().unwrap();
        (if tagged.unwrap_or(le) { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) as usize
    };
    d[0x2e0..0x2e4].copy_from_slice(&if le { (n as u32).to_le_bytes() } else { (n as u32).to_be_bytes() });
    d[0x2e8..0x2f0].fill(0);
    if (2..=4096).contains(&was) && was != n {
        // The box stays the unit it is for its side (0x558ef0).
        for o in [0x11c, 0x15c] {
            let v = get_f64(d, o, le);
            put_f64(d, o, v * was as f64 / n as f64, le);
        }
    }
    d.truncate(900);
    d.extend(h.iter().flat_map(|v| if le { v.to_le_bytes() } else { v.to_be_bytes() }));
    Some(())
}

fn track_target(owner: &str, track: &str) -> Option<(usize, Kind)> {
    use Kind::*;
    Some(match (owner, track) {
        ("C3dBaseSky", t) => match t {
            "Sky_eSkyLevel" => (272, D),
            "Sky_eCumulusC" => (280, C3),
            "Sky_eCirrusC" => (292, C3),
            "Sky_eCover" => (320, D),
            "Sky_eAmplitude" => (328, D),
            "Sky_eFrequency" => (336, D),
            "Sky_eBaseC" => (368, C3),
            "Sky_eHorizontC" => (380, C3),
            "Sky_eDomeC" => (392, C3),
            "Sky_eDefaultC" => (404, C3),
            "Sky_eShadowInt" => (416, D),
            "Sky_eAmbientC" => (424, C3),
            "Sky_eAmbientInt" => (436, D),
            "Sky_eHazeC" => (444, C3),
            "Sky_eHazeAmount" => (456, D),
            "Sky_eFogC" => (464, C3),
            "Sky_eFogThick" => (476, D),
            "Sky_eFogAmount" => (484, D),
            _ => return None,
        },
        ("C3dSunLight", t) => match t {
            "SunL_eSunVctr" => (860, V3),
            "SunL_eDiscClr" => (644, C3),
            "SunL_eHaloClr" => (848, C3),
            _ => return None,
        },
        ("C3dSphereLight" | "C3dConeLight" | "C3dCubeLight" | "C3dPyramidLight" | "C3dParallelLight", t) => match t {
            "Light_C" => (644, C3),
            "Light_Int" => (656, D),
            // The softness (memory 0xb60 and on). REBORN_NOSOFTTRACK: as the record has it.
            "ConL_eFallOff" if !crate::envflag::flag("REBORN_NOSOFTTRACK") => (836, D),
            "CubeL_eFalloffX" | "PyrL_eFallOffX" if !crate::envflag::flag("REBORN_NOSOFTTRACK") => (836, Kind::F),
            "CubeL_eFalloffY" | "PyrL_eFallOffY" if !crate::envflag::flag("REBORN_NOSOFTTRACK") => (840, Kind::F),
            _ => return None,
        },
        // A terrain's clip altitudes and a torus's radii (their tracks made at 0x558970, 0x5b8700).
        // REBORN_TERR_STILL: terrains and tori as their records are, as before.
        ("C3dHeightField" | "C3dTorusType", _) if crate::envflag::flag("REBORN_TERR_STILL") => return None,
        ("C3dHeightField", "HF_eClipMin") => (0x2d0, D),
        ("C3dHeightField", "HF_eClipMax") => (0x2d8, D),
        ("C3dTorusType", "Tor_eMinorRad") => (0x284, D),
        ("C3dTorusType", "Tor_eMajorRad") => (0x28c, D),
        ("C3dBaseCamera", t) => match t {
            "Cam_eFOV" => (0x2d4, D),
            "Cam_ePanX" => (0x2ec, D),
            "Cam_ePanY" => (0x2f4, D),
            "Cam_eZoomX" => (0x2fc, D),
            "Cam_eZoomY" => (0x304, D),
            "Cam_eCraOrient" => (0x284, V3),
            "Cam_eBank" => (0x294, D),
            _ => return None,
        },
        ("C3dBaseMaterial", t) => match t {
            "Mat_eDiffuseC" => (272, Blk(56, 3)),
            "Mat_eAmbientC" => (328, Blk(56, 3)),
            "Mat_eSpecularC" => (384, Blk(56, 3)),
            "Mat_eSpecExp" => (440, Blk(56, 3)),
            "Mat_eTransC" => (496, Blk(56, 3)),
            "Mat_eDiffuse" => (552, Blk(40, 1)),
            "Mat_eAmbient" => (592, Blk(40, 1)),
            "Mat_eSpecular" => (632, Blk(40, 1)),
            "Mat_eTrans" => (672, Blk(40, 1)),
            "Mat_eReflect" => (712, Blk(40, 1)),
            "Mat_eBump" => (752, Blk(40, 1)),
            "Mat_eMetallic" => (792, Blk(40, 1)),
            "Mat_eHTDensity" => (832, Blk(40, 1)),
            "Mat_eVolC" => (872, C3),
            "Mat_eRefract" => (884, F),
            "Mat_eHTEdge" => (888, F),
            "Mat_eHTSharp" => (892, F),
            "Mat_eHTQuality" => (896, F),
            _ => return None,
        },
        _ => return None,
    })
}

fn get_f64(b: &[u8], o: usize, le: bool) -> f64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[o..o + 8]);
    if le { f64::from_le_bytes(a) } else { f64::from_be_bytes(a) }
}
fn get_f32(b: &[u8], o: usize, le: bool) -> f32 {
    let a = [b[o], b[o + 1], b[o + 2], b[o + 3]];
    if le { f32::from_le_bytes(a) } else { f32::from_be_bytes(a) }
}
fn put_f64(b: &mut [u8], o: usize, v: f64, le: bool) {
    if o + 8 <= b.len() {
        b[o..o + 8].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
}
fn put_f32(b: &mut [u8], o: usize, v: f32, le: bool) {
    if o + 4 <= b.len() {
        b[o..o + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
}

/// Byte order of a non-track record, using the best evidence for its class.
pub fn record_le(class: &str, d: &[u8]) -> bool {
    match class {
        "C3dBaseSky" => best_endian(d, sky_score),
        "C3dBaseCamera" => best_endian(d, camera_score),
        "C3dBaseMaterial" => best_endian(d, material_score),
        "C3dGroupType" => best_endian(d, |r| {
            if r.d.len() < 0x1dc {
                return 0;
            }
            let m = r.mat3(0x11c);
            let det = m.determinant() as f64;
            (m.is_finite() && within(det.abs(), 1e-9, 1e9)) as i32 * 2 + r.vec3(0x1c4).is_finite() as i32
        }),
        "C3dSunLight" => best_endian(d, |r| {
            let v = r.vec3(SUN_VECTOR);
            (v.is_finite() && (v.length() - 1.0).abs() < 0.05) as i32 * 2 + unit(r.col(SUN_COLOR)) as i32
        }),
        _ => record_endian(d).unwrap_or(true),
    }
}

/// Row-vector rotation rows for Bryce camera angles: rows = Rz(bank) * Rx(pitch) * Ry(yaw).
fn camera_rows(pitch: f64, yaw: f64, bank: f64) -> [[f64; 3]; 3] {
    let mul = |a: [[f64; 3]; 3], b: [[f64; 3]; 3]| {
        let mut r = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                r[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
            }
        }
        r
    };
    let (cx, sx) = (pitch.cos(), pitch.sin());
    let (cy, sy) = (yaw.cos(), yaw.sin());
    let (cz, sz) = (bank.cos(), bank.sin());
    let rx = [[1.0, 0.0, 0.0], [0.0, cx, sx], [0.0, -sx, cx]];
    let ry = [[cy, 0.0, -sy], [0.0, 1.0, 0.0], [sy, 0.0, cy]];
    let rz = [[cz, sz, 0.0], [-sz, cz, 0.0], [0.0, 0.0, 1.0]];
    mul(mul(rz, rx), ry)
}

/// Apply all tracks to their owners and drop the track records.
fn materialize(raw: Vec<RawObject>) -> (Vec<RawObject>, usize) {
    // Objects that track a target (Linking > Track): their pointers.
    let trackers: std::collections::HashSet<u32> = raw.iter().filter(|o| o.class == "C3dObjTrackList").flat_map(|o| track_list(&o.data)).map(|l| l.0).collect();
    let mut out = Vec::new();
    let mut pending: Vec<RawObject> = Vec::new();
    let mut applied = 0;
    // A track belongs to the record that points at it, wherever it stands: in the 87 example scenes
    // each of the 11401 has exactly one such record, and for 65 (lights' colours and intensities, a
    // camera's and a sun's) it is not the one that follows, which got them before; and a file saved
    // here has new ones at its end. REBORN_TRACKS_BYPLACE: the record that follows, as before.
    let by_ptr = !crate::envflag::flag("REBORN_TRACKS_BYPLACE");
    let mut owned: HashMap<u32, Vec<RawObject>> = HashMap::new();
    let raw: Vec<RawObject> = if by_ptr {
        let (tracks, rest): (Vec<_>, Vec<_>) = raw.into_iter().partition(|o| is_track(&o.class));
        let mut ptrs: HashMap<u32, Vec<&str>> = HashMap::new();
        for t in &tracks {
            ptrs.entry(t.ptr).or_default().push(&t.class);
        }
        let mut owner: HashMap<(u32, String), u32> = HashMap::new();
        for o in &rest {
            for p in (356..o.data.len().min(1100).saturating_sub(3)).step_by(4) {
                let b: [u8; 4] = o.data[p..p + 4].try_into().unwrap();
                for v in [u32::from_le_bytes(b), u32::from_be_bytes(b)] {
                    for c in ptrs.get(&v).into_iter().flatten().filter(|c| belongs(&o.class, p, c)) {
                        owner.entry((v, c.to_string())).or_insert(o.id);
                    }
                }
            }
        }
        for t in tracks {
            if let Some(o) = owner.get(&(t.ptr, t.class.clone())) {
                owned.entry(*o).or_default().push(t);
            }
        }
        rest
    } else {
        raw
    };
    for mut o in raw {
        if is_track(&o.class) {
            pending.push(o);
            continue;
        }
        let mut tracks = if by_ptr { owned.remove(&o.id).unwrap_or_default() } else { std::mem::take(&mut pending) };
        // Key times for the Advanced Motion Lab: every key of the object's placement tracks (each
        // track has at least one key, at 0; later keys carry their time 44 bytes before the value).
        {
            let mut times: Vec<f64> = Vec::new();
            let mut per: Vec<(String, Vec<f64>)> = Vec::new();
            for t in tracks.iter().filter(|t| t.class.starts_with("Obj_e") || t.class.starts_with("Cam_e")) {
                if let Some((offs, _, le)) = track_key_offsets(&t.data) {
                    let ts: Vec<f64> = offs.iter().enumerate().map(|(k, &o)| if k == 0 { first_key_time(&t.data, offs.get(1).map(|o| get_f64(&t.data, o - 44, le)), le) } else { get_f64(&t.data, o - 44, le) }).filter(|t| t.is_finite() && *t >= 0.0).collect();
                    times.extend(ts.iter().copied());
                    per.push((t.class.clone(), ts));
                }
            }
            // The sky's and the sun's own tracks (Sky_e, SunL_e), for the Keyframe Indicator: real
            // checks them when nothing is selected (0x452190, doc +0x76c sky, +0x770 sun). Kept
            // under u32::MAX - 1 and u32::MAX - 2.
            if o.class == "C3dBaseSky" || o.class == "C3dSunLight" {
                let mut st: Vec<f64> = Vec::new();
                let mut per: Vec<(String, Vec<f64>)> = Vec::new();
                for t in tracks.iter().filter(|t| t.class.starts_with("Sky_e") || t.class.starts_with("SunL_e")) {
                    if let Some((offs, _, le)) = track_key_offsets(&t.data) {
                        let ts: Vec<f64> = offs.iter().enumerate().map(|(k, &o)| if k == 0 { first_key_time(&t.data, offs.get(1).map(|o| get_f64(&t.data, o - 44, le)), le) } else { get_f64(&t.data, o - 44, le) }).filter(|t| t.is_finite() && *t >= 0.0).collect();
                        st.extend(ts.iter().copied());
                        per.push((t.class.clone(), ts));
                    }
                }
                if !st.is_empty() {
                    st.sort_by(|a, b| a.total_cmp(b));
                    st.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
                    let k = if o.class == "C3dBaseSky" { u32::MAX - 1 } else { u32::MAX - 2 };
                    KEY_TIMES.with(|m| m.borrow_mut().insert(k, st));
                    TRACK_TIMES.with(|m| m.borrow_mut().insert(k, per));
                }
            }
            if !crate::envflag::flag("REBORN_NOPLAYMODE") {
                if let Some(mode) = tracks.iter().filter(|t| t.class == "Obj_ePosition").filter_map(|t| track_play(&t.data)).max().filter(|m| (1..=3).contains(m)) {
                    PLAY_MODES.with(|m| m.borrow_mut().insert(o.id, mode));
                }
            }
            if !times.is_empty() {
                times.sort_by(|a, b| a.total_cmp(b));
                times.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
                KEY_TIMES.with(|m| {
                    let mut m = m.borrow_mut();
                    if o.class == "C3dBaseCamera" && tracks.iter().any(|t| t.class.starts_with("Cam_e")) {
                        m.insert(u32::MAX, times.clone());
                        TRACK_TIMES.with(|m| m.borrow_mut().insert(u32::MAX, per.clone()));
                    }
                    m.insert(o.id, times);
                });
                TRACK_TIMES.with(|m| m.borrow_mut().insert(o.id, per));
            }
        }
        // Camera tracks with a single key are stale: moving the camera without animating it updates
        // the record only (earth, lighttut, spacestation). Animated camera tracks are evaluated.
        if o.class == "C3dBaseCamera" && crate::envflag::flag("REBORN_CAMDEBUG") {
            for t in &tracks {
                eprintln!("camtrack {} {} keys {} len {}", o.name, t.class, track_nkeys(&t.data), t.data.len());
                if std::env::var("REBORN_CAMTRACKHEX").ok().as_deref() == Some(t.class.as_str()) {
                    for (i, c) in t.data.chunks(8).enumerate() {
                        let w = |k: usize| c.get(k * 4..k * 4 + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
                        eprintln!("    +{:3}: {:08x?} {:08x?} f64 {:e}", i * 8, w(0), w(1), if c.len() == 8 { f64::from_le_bytes(c.try_into().unwrap()) } else { 0.0 });
                    }
                }
            }
        }
        // Exception: files whose camera carries a Cam_eBank track keep their single keys in step
        // with the live camera (syncrovelo); older ones (lighttut) don't.
        let has_bank = tracks.iter().any(|t| t.class == "Cam_eBank");
        // A camera whose tracks are only Obj_e ones (no Cam_e tracks) was moved without being
        // animated: its record is the live pose (spacestation).
        if o.class == "C3dBaseCamera" && !tracks.iter().any(|t| t.class.starts_with("Cam_e")) && !crate::envflag::flag("REBORN_OLDCAMOBJ") {
            tracks.clear();
        }
        if o.class == "C3dBaseCamera" && !has_bank && std::env::var("REBORN_CAMRULE").map_or(true, |v| v != "all") {
            tracks.retain(|t| track_nkeys(&t.data) >= 2);
        }
        // A bank with no track of its own (a file older than those, saved here) is in the record.
        if o.class == "C3dBaseCamera" && !has_bank && o.data.len() >= 0x30c && !crate::envflag::flag("REBORN_NOCAMSAVE") {
            let le = record_le(&o.class, &o.data);
            let bank = get_f64(&o.data, 0x2cc, le);
            if bank.is_finite() && bank.abs() > 1e-7 && bank.abs() < 1e3 {
                let rz = camera_rows(0.0, 0.0, -bank);
                let m: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| get_f64(&o.data, 0x17c + 24 * i + 8 * j, le)));
                for i in 0..3 {
                    for j in 0..3 {
                        put_f64(&mut o.data, 0x17c + 24 * i + 8 * j, (0..3).map(|k| rz[i][k] * m[k][j]).sum(), le);
                    }
                }
                if crate::envflag::flag("REBORN_CAMDEBUG") {
                    eprintln!("record bank {} {bank}", o.name);
                }
            }
        }
        if tracks.is_empty() {
            out.push(o);
            continue;
        }
        // The live camera is the camera record that owns Cam_e tracks (saved views copy its name).
        if o.class == "C3dBaseCamera" && tracks.iter().any(|t| t.class.starts_with("Cam_e")) {
            o.name = format!("*{}", o.name);
        }
        // At the document's saved time the camera record already holds the live pose, and Bryce's own
        // interpolation of the camera's orientation between keys is not what our per-angle curves give: gdb
        // (workdata/camrays.sh) on dockworld4 (saved time 5.25 s, between keys): Bryce's first row of camera rays
        // lies 8 px to the right of ours with a 0.33 degree roll; with the record's pose the render matches
        // (full-resolution error 1.99 -> 0.84; channelmarker 3.52 -> 1.26, watertest 11.79 -> 11.54). Camera
        // tracks are evaluated only for an explicitly requested time (REBORN_CAMTRACK=1: always).
        let cam_saved = o.class == "C3dBaseCamera" && !EXPLICIT_TIME.load(std::sync::atomic::Ordering::Relaxed) && !crate::envflag::flag("REBORN_CAMTRACK");
        let sky_rec = SKY_RECORD_ONLY.load(std::sync::atomic::Ordering::Relaxed) && (o.class == "C3dBaseSky" || o.class == "C3dSunLight");
        if sky_rec || crate::envflag::flag("REBORN_NOTRACK") || (o.class == "C3dBaseCamera" && crate::envflag::flag("REBORN_NOCAMTRACK")) {
            out.push(o);
            continue;
        }
        let le = record_le(&o.class, &o.data);
        // A tracking object's orientation is the aim at its target, not its orientation track; at the saved
        // time the record holds it. gdb on storm's Render to Disk (workdata/diskmat.sh storm 405 380): Cone
        // 147's world matrix and origin (2.5679479, 0.2716788, -10.0655468) equal its record's to every
        // printed digit, with the first axis level (y = 0.0000000); the interpolated orientation keys give
        // an axis 0.2 degrees off and an origin 0.001 away. Its position track's Bezier value equals the
        // record's position to 1e-12 and the scale is the linear blend (below), so the record's pose is
        // kept as a whole. REBORN_TRACKERKEYS evaluates the tracks as before; REBORN_OBJREC=1 keeps every
        // object's record. Every object keeps its record at the saved time, like the camera: real statue's
        // wireframe draws Sphere 1 with the record's matrix (0.28, centre (-0.4971771, 2.9765034,
        // -0.3669174)) on the line-add's matrix stack (0x5d30a0, wstprobe.sh), where its position track
        // at fraction 0.998 gave (-0.5000, 2.9827, -0.3667), 0.25 px off (statue wireframe: 326 pixels off
        // by more than 3 -> 38). REBORN_OBJTRACK: evaluate non-tracking objects' tracks as before.
        let obj_saved = o.class != "C3dBaseCamera"
            && !EXPLICIT_TIME.load(std::sync::atomic::Ordering::Relaxed)
            && (!OBJ_TRACKS.load(std::sync::atomic::Ordering::Relaxed) || (trackers.contains(&o.ptr) && !crate::envflag::flag("REBORN_TRACKERKEYS")))
            && (!crate::envflag::flag("REBORN_OBJTRACK") || crate::envflag::flag("REBORN_OBJREC") || (trackers.contains(&o.ptr) && !crate::envflag::flag("REBORN_TRACKERKEYS")));
        // Scale tracks run linearly between keys. gdb on storm's Render to Disk (workdata/diskmat.sh storm
        // 405 380): Cone 147's world matrix rows have lengths 0.0992170 and 0.396868 at 6.708333 s, between
        // keys (0.205, 0.82) at 5.694167 s and (0.0984, 0.3936) at 6.716167 s: the straight blend at fraction
        // 0.992335 gives 0.0992170 and 0.396868; the Bézier segment gave 0.0987. REBORN_SCALEEASE keeps it.
        let lin_scale = !crate::envflag::flag("REBORN_SCALEEASE");
        let get = |name: &str, n: usize| {
            tracks.iter().rev().filter(|_| !(obj_saved && name.starts_with("Obj_e"))).find(|t| t.class == name).and_then(|t| if name == "Obj_eScale" && lin_scale { track_value_mode(&t.data, Lerp::F64(n), Some("linear")) } else { track_value(&t.data, Lerp::F64(n)) }).map(|(v, l)| (v.into_owned(), l))
        };
        // REBORN_TRACKOBJ=<object name>: print that object's tracks (class, bracket, key times and values).
        if std::env::var("REBORN_TRACKOBJ").is_ok_and(|n| n == o.name) {
            if o.data.len() >= 0x1dc {
                let rl = record_le(&o.class, &o.data);
                eprintln!("trackobj {} record position {:?} matrix {:?}", o.name, (0..3).map(|i| get_f64(&o.data, 0x1c4 + 8 * i, rl)).collect::<Vec<_>>(), (0..9).map(|i| get_f64(&o.data, 0x17c + 8 * i, rl)).collect::<Vec<_>>());
            }
            for t in &tracks {
                if let Some((keys, k, f, tcb)) = track_bracket_tcb(&t.data) {
                    eprintln!("trackobj {} {} len {} key {k} f {f:.6}", o.name, t.class, t.data.len());
                    for (i, (v, l)) in keys.iter().enumerate() {
                        eprintln!("   key {i} {:?} tcb {:?} tail {:?}", (0..(v.len() / 8).min(6)).map(|j| get_f64(v, 8 * j, *l)).collect::<Vec<_>>(), tcb.get(i), (0..3).filter(|j| v.len() >= v.len() / 8 * 8 && 8 * (v.len() / 8) >= 12 * 0 && v.len() >= 12 + 4 * j).map(|j| get_f32(v, v.len() - 12 + 4 * j, *l)).collect::<Vec<_>>());
                    }
                }
            }
        }
        let d = &mut o.data;
        let mut next: Vec<(usize, Vec<u8>, f32)> = Vec::new();
        for t in &tracks {
            // At the saved time the camera record's own field of view, pan and zoom are the live ones too.
            // gdb on statue (workdata fprobe.sh / camfprobe.sh: the view's focal field +0x1e4 is written
            // from 0x52e150 with camera +0xb30): the drawn view's field of view is 1.0461523482 rad
            // (59.94012 degrees), the record's value; its Cam_eFOV track (keys 60, 35.9, 60 degrees at 0, 4.4,
            // 10 s) gives 60 at the saved 10 s. Statue's grid lines sat up to 0.6 px off at the top right.
            // REBORN_CAMSCALARTRACK evaluates these tracks as before.
            if cam_saved && t.class.starts_with("Cam_e") && !crate::envflag::flag("REBORN_CAMSCALARTRACK") {
                if t.class == "Cam_eFOV" {
                    let v = track_value_mode(&t.data, Lerp::F64(1), Some("linear")).filter(|(v, _)| v.len() >= 8).map(|(v, l)| get_f64(&v, 0, l));
                    CAM_FOV.with(|c| c.set(v.or(c.get())));
                }
                continue;
            }
            if t.class == "HF_eHFMem" && !crate::envflag::flag("REBORN_TERR_STILL") {
                heights_track(d, &t.data);
                continue;
            }
            if t.class == "HF_eGradient" || t.class == "HF_eGradShift" {
                gradient_track(o.id, &t.class, &t.data);
                continue;
            }
            let Some((off, kind)) = track_target(&o.class, &t.class) else { continue };
            let lerp = match kind {
                Kind::D => Lerp::F64(1),
                Kind::V3 => Lerp::F64(3),
                Kind::C3 => Lerp::F32(0, 3),
                Kind::F => Lerp::F32(0, 1),
                Kind::Blk(_, n) => Lerp::F32(28, n),
            };
            // Scalar and colour tracks run linearly between keys; the Bézier segments belong to the vector
            // tracks. pendulum at 1.4 s between keys at 0 and 1.53 s (fraction 0.915), sky memory at the
            // dome's cloud call (workdata/domestages3.sh): cover 0.3399 (keys 0.5, 0.325), amplitude 1.3660
            // (1, 1.4), level 64.7276; the eased curve gave 0.3455, 1.3531, 63.7192.
            // REBORN_SCALAREASE keeps the eased curve for them.
            let scalar = !matches!(kind, Kind::V3) && !crate::envflag::flag("REBORN_SCALAREASE");
            let force = (t.class == "SunL_eSunVctr" || scalar).then_some("linear");
            KEYTEX_F.with(|c| c.set(None));
            NEXT_BLOCK.with(|c| c.set(None));
            let Some((v, tle)) = track_value_mode(&t.data, lerp, force) else { continue };
            let v: &[u8] = &v;
            let keytex = KEYTEX_F.with(|c| c.take());
            match kind {
                Kind::D if v.len() >= 8 => put_f64(d, off, get_f64(v, 0, tle), le),
                Kind::V3 if v.len() >= 24 => {
                    // The sun's direction is made a unit again (real/wt1 saved: 0.9704403 where the
                    // straight blend has 0.9698933). REBORN_SUNNOUNIT: left as blended.
                    let p = [0, 1, 2].map(|i| get_f64(v, 8 * i, tle));
                    let n = p.iter().map(|x| x * x).sum::<f64>().sqrt();
                    let k = if t.class == "SunL_eSunVctr" && n > 1e-9 && !crate::envflag::flag("REBORN_SUNNOUNIT") { 1.0 / n } else { 1.0 };
                    (0..3).for_each(|i| put_f64(d, off + 8 * i, p[i] * k, le))
                }
                Kind::C3 if v.len() >= 12 => (0..3).for_each(|i| put_f32(d, off + 4 * i, get_f32(v, 4 * i, tle), le)),
                Kind::F if v.len() >= 4 => put_f32(d, off, get_f32(v, 0, tle), le),
                Kind::Blk(len, n) if v.len() >= len => {
                    if let Some((b, f)) = NEXT_BLOCK.with(|c| c.take()).filter(|b| tle == le && b.0.len() >= len) {
                        next.push((off, b[..len].to_vec(), f));
                    }
                    if tle == le && off + len <= d.len() {
                        d[off..off + len].copy_from_slice(&v[..len]);
                        if let (Some(f), 56) = (keytex, len) {
                            KEYTEX_FADE.with(|m| m.borrow_mut().insert(d[off..off + len].to_vec(), f));
                        }
                    } else {
                        (0..n).for_each(|i| put_f32(d, off + 28 + 4 * i, get_f32(v, 28 + 4 * i, tle), le));
                    }
                }
                _ => continue,
            }
            applied += 1;
        }
        if !next.is_empty() {
            let (mut b, mut w) = (d.clone(), [0.0; 13]);
            for (off, v, f) in next {
                b[off..off + v.len()].copy_from_slice(&v);
                w[if off < 552 { (off - 272) / 56 } else { 5 + (off - 552) / 40 }] = f;
            }
            NEXT_KEYS.with(|m| m.borrow_mut().insert(d.clone(), (b, w)));
        }
        // A texture's placement (record 0x114 scale, 0x12c offset, 0x144 turn) by its Btx_eTrnScale,
        // Btx_eTrnOffset and Btx_eTrnRot tracks (names 0x62c354..0x62c35c, read back at 0x5c50c1):
        // real kairock scrubbed to 2.2 s (real/an8 s5), whose textures shrink from 0.51 to 0.44 and
        // drift until 10 s. REBORN_NOBTXTRACKS: they stand as the file has them, as before.
        if matches!(o.class.as_str(), "C3dTexture" | "CPictTexture") && d.len() >= 0x164 && !crate::envflag::flag("REBORN_NOBTXTRACKS") {
            let le = d[0] == 1;
            for (name, at) in [("Btx_eTrnScale", 0x114), ("Btx_eTrnOffset", 0x12c)] {
                if let Some((v, l)) = get(name, 3).filter(|(v, _)| v.len() >= 24) {
                    (0..3).for_each(|i| put_f64(d, at + 8 * i, get_f64(&v, 8 * i, l), le));
                    applied += 1;
                }
            }
            if let Some(q) = tracks.iter().rev().find(|t| t.class == "Btx_eTrnRot").and_then(|t| orient_slerp(&t.data)) {
                (0..4).for_each(|i| put_f64(d, 0x144 + 8 * i, q[i], le));
                applied += 1;
            }
        }
        // Transforms: object pose and camera orientation from Obj_e / Cam_e tracks.
        if d.len() >= 0x1dc {
            if let Some((p, ple)) = get("Obj_ePosition", 3).filter(|_| !(o.class == "C3dBaseCamera" && crate::envflag::flag("REBORN_NOCAMPOS"))) {
                if p.len() >= 24 {
                    (0..3).for_each(|i| put_f64(d, 0x1c4 + 8 * i, get_f64(&p, 8 * i, ple), le));
                    applied += 1;
                }
            }
            if o.class == "C3dBaseCamera" && crate::envflag::flag("REBORN_CAMDEBUG") {
                for n in ["Cam_eCorpOrient", "Cam_eCraOrient", "Obj_eOrigin", "Obj_ePosition", "Cam_eBank", "Obj_ePathT"] {
                    if let Some((v, l)) = get(n, if n == "Obj_ePathT" || n == "Cam_eBank" { 1 } else { 3 }) {
                        let k = (v.len() / 8).min(3);
                        eprintln!("camval {} {n} {:?}", o.name, (0..k).map(|i| (get_f64(&v, 8 * i, l) * 100.0).round() / 100.0).collect::<Vec<_>>());
                    }
                }
            }
            // The origin offset (record 0x164) follows its own track, Obj_eOrigin. gdb, torusballet's Render
            // to Disk (workdata/diskmat.sh, pixel (273, 102)): Torus 2's matrix in memory has the origin
            // (-2.8989570, 4.8278793, 2.0795568); with the offset of the track's key in force, (5.203584796,
            // 0.449386466, 6.903093192), parent · (L · offset + position) gives (-2.8989536, 4.8278760,
            // 2.0795656); with the record's stale (5.187661034, 0.445919441, 6.889195153) ours was 0.011
            // away, (-2.8977294, 4.8189378, 2.0735872), and every ray through the small torus with it.
            // REBORN_NOORIGINTRACK keeps the record's offset.
            if o.class != "C3dBaseCamera" && !crate::envflag::flag("REBORN_NOORIGINTRACK") {
                if let Some((p, ple)) = get("Obj_eOrigin", 3) {
                    if p.len() >= 24 {
                        (0..3).for_each(|i| put_f64(d, 0x164 + 8 * i, get_f64(&p, 8 * i, ple), le));
                        applied += 1;
                    }
                }
            }
            if o.class == "C3dBaseCamera" && !crate::envflag::flag("REBORN_NOCAMORIENT") {
                if let Some((a, ale)) = get("Cam_eCraOrient", 3) {
                    if a.len() >= 24 {
                        let bank = get("Cam_eBank", 1).map(|(b, bl)| get_f64(&b, 0, bl)).unwrap_or(get_f64(&a, 16, ale));
                        let bank_s = bank * std::env::var("REBORN_BANKSIGN").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(-1.0);
                        let rows = if cam_saved {
                            // The record's own pitch / yaw matrix, with the bank on top (the record carries the
                            // roll apart: oldcanyon).
                            let rec: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| get_f64(d, 0x17c + 24 * i + 8 * j, le)));
                            let rz = camera_rows(0.0, 0.0, bank_s);
                            std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| rz[i][k] * rec[k][j]).sum()))
                        } else {
                            camera_rows(get_f64(&a, 0, ale), get_f64(&a, 8, ale), bank_s)
                        };
                        if crate::envflag::flag("REBORN_CAMDEBUG") {
                            eprintln!("camrows {} pitch {} yaw {} bank {} rows {:?}", o.name, get_f64(&a, 0, ale), get_f64(&a, 8, ale), bank, rows);
                        }
                        for (i, row) in rows.iter().enumerate() {
                            for (j, v) in row.iter().enumerate() {
                                put_f64(d, 0x17c + 24 * i + 8 * j, *v, le);
                            }
                        }
                    }
                }
            } else if let (Some((q, qle)), Some((sc, sle))) = (
                get("Obj_eOrient", 4).map(|(q, qle)| {
                    let exact = (!crate::envflag::flag("REBORN_QUATKB")).then(|| tracks.iter().rev().find(|t| t.class == "Obj_eOrient").and_then(|t| orient_slerp(&t.data))).flatten();
                    match exact {
                        Some(e) => {
                            let mut b = vec![0u8; 32];
                            (0..4).for_each(|i| put_f64(&mut b, 8 * i, e[i], qle));
                            (b, qle)
                        }
                        None => (q, qle),
                    }
                }),
                // An orientation track alone turns the record's own size (the same switch).
                get("Obj_eScale", 3).or_else(|| {
                    if o.class == "C3dBaseCamera" || crate::envflag::flag("REBORN_SCALE_UPRIGHT") || !tracks.iter().any(|t| t.class == "Obj_eOrient") {
                        return None;
                    }
                    let rec: [[f32; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| get_f64(d, 0x17c + 24 * i + 8 * j, le) as f32));
                    let s = crate::objkeys::split(glam::Mat3::from_cols_array_2d(&rec)).1;
                    let mut b = vec![0u8; 24];
                    (0..3).for_each(|i| put_f64(&mut b, 8 * i, s[i], le));
                    Some((b, le))
                }),
            ) {
                if crate::envflag::flag("REBORN_OBJTRACKDEBUG") && q.len() >= 32 && sc.len() >= 24 {
                    if let Some(t) = tracks.iter().rev().find(|t| t.class == "Obj_eOrient") {
                        if let Some((keys, k, f, _)) = track_bracket_tcb(&t.data) {
                            for (i, (v, l)) in keys.iter().enumerate() {
                                eprintln!("  orient key {i}{}: {:?} tcb {:?}", if i == k { format!(" (k, f {f:.3})") } else { String::new() }, (0..4).map(|j| get_f64(v, 8 * j, *l)).collect::<Vec<_>>(), (0..1).filter(|_| v.len() >= 36).map(|_| get_f32(v, 32, *l)).collect::<Vec<_>>());
                            }
                        }
                    }
                    eprintln!("objtrack {} orient {:?} scale {:?}", o.name, (0..4).map(|i| get_f64(&q, 8 * i, qle)).collect::<Vec<_>>(), (0..3).map(|i| get_f64(&sc, 8 * i, sle)).collect::<Vec<_>>());
                    if let Some((sh, shl)) = get("Obj_eShear", 3) {
                        eprintln!("objtrack {} shear {:?} record rows {:?}", o.name, (0..(sh.len() / 8).min(6)).map(|i| get_f64(&sh, 8 * i, shl)).collect::<Vec<_>>(), (0..9).map(|i| get_f64(d, 0x17c + 8 * i, le)).collect::<Vec<_>>());
                    }
                }
                if q.len() >= 32 && sc.len() >= 24 {
                    let rot = quat_rows([0, 1, 2, 3].map(|i| get_f64(&q, 8 * i, qle) as f32));
                    let s = [0, 1, 2].map(|i| get_f64(&sc, 8 * i, sle));
                    let mut cols = [rot.x_axis, rot.y_axis, rot.z_axis];
                    // Shear (Obj_eShear, 3 doubles): component 1 adds that much of the unit x row to the
                    // unit z row before scaling. beautdesert2's Terrain 1 (shear (0, −0.02114, 0)):
                    // Bryce's render-time matrix (object+0x388, gdb at 0x5e4865) and the record both have
                    // z row = S_z·(ẑ + shear₁·x̂) to 1e-5; without it the terrain sits 1.75 grid cells off.
                    // All three: rows = diag(S) · [[1, 0, 0], [sh0, 1, 0], [sh1, sh2, 1]] · R. discogateway's
                    // Sphere 14 and Sphere 15 (shear (−0.018987, −0.071339, 0.071025)): the record rows,
                    // which equal Bryce's render-time matrix (workdata/objmatpx.sh: 22.34185 −0.65396
                    // −6.24824 / −1.03283 22.76305 −4.43861 / 3.81296 5.13228 18.17693), divided by S and
                    // expressed in R's rows give exactly that triangle (6 digits, both spheres).
                    // REBORN_SHEAR1 applies component 1 only, as before.
                    if !crate::envflag::flag("REBORN_NOSHEAR") {
                        if let Some((sh, shl)) = get("Obj_eShear", 3).filter(|(v, _)| v.len() >= 24) {
                            let k = [0, 1, 2].map(|i| get_f64(&sh, 8 * i, shl) as f32).map(|v| if v.is_finite() { v } else { 0.0 });
                            if crate::envflag::flag("REBORN_SHEAR1") {
                                cols[2] += cols[0] * k[1];
                            } else {
                                let (x, y) = (cols[0], cols[1]);
                                cols[1] += x * k[0];
                                cols[2] += x * k[1] + y * k[2];
                            }
                        }
                    }
                    // record rows = diag(S) * R ; glam column i = record row i
                    for i in 0..3 {
                        let row = cols[i] * s[i] as f32;
                        for j in 0..3 {
                            put_f64(d, 0x17c + 24 * i + 8 * j, row[j] as f64, le);
                        }
                    }
                }
            } else if let Some((sc, sle)) = get("Obj_eScale", 3) {
                // Without an orientation track the record's own turn and shear stay, and only its rows'
                // lengths follow the track: a tilted group resized here (real/gr3) stood upright when
                // the file was read again. REBORN_SCALE_UPRIGHT: the turn dropped, as before.
                let rec: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| get_f64(d, 0x17c + 24 * i + 8 * j, le)));
                let rows = glam::Mat3::from_cols_array_2d(&rec.map(|r| r.map(|v| v as f32)));
                let (q, was) = crate::objkeys::split(rows);
                if sc.len() >= 24 && o.class != "C3dBaseCamera" && was[..3].iter().all(|v| v.abs() > 1e-9) && q.iter().all(|v| v.is_finite()) && !crate::envflag::flag("REBORN_SCALE_UPRIGHT") {
                    for i in 0..3 {
                        let k = get_f64(&sc, 8 * i, sle) / was[i];
                        (0..3).for_each(|j| put_f64(d, 0x17c + 24 * i + 8 * j, rec[i][j] * k, le));
                    }
                } else if sc.len() >= 24 {
                    let s = [0, 1, 2].map(|i| get_f64(&sc, 8 * i, sle));
                    for i in 0..3 {
                        for j in 0..3 {
                            put_f64(d, 0x17c + 24 * i + 8 * j, if i == j { s[i] } else { 0.0 }, le);
                        }
                    }
                }
            }
        }
        out.push(o);
    }
    (out, applied)
}

const PLACED: &[&str] = &["C3dTorusType", "C3dSphere", "C3dCube", "C3dSlab", "C3dCylinder", "C3dCone", "C3dPlane", "C3dHeightField", "C3dTriMeshType2", "C3dSquare", "C3dDisk", "C3dCircle", "C3dPyramid"];

/// Build a renderable scene from a .br3 file.
/// A group's box in its own frame, Bryce's way (0x54fb70): its direct children's boxes (an object
/// as its unit cube, a cube or mesh as its own extent; a child group as its own box) taken in the
/// group's frame, grown by 1% of the size on every side.
/// The points Bryce's cone light box (0x53bd10) merges, in world space: the light's matrix times a
/// ring (sin a, -1, cos a) for a = 0, 15 .. 345 degrees (0x6282b0, step 0x628328, end 0x6282c8)
/// and (0, 1, 0), (0, 0, 0), (0, -2, 0). Real calypso (gdb at 0x460eac, fitprobe6.sh): all six
/// cone lights' boxes from the record matrix and centre to 0.02.
pub fn cone_light_points(mw: Mat3, centre: Vec3) -> Vec<Vec3> {
    let mut v: Vec<Vec3> = (0..24).map(|k| (k as f32 * 15.0).to_radians()).map(|a| mw * Vec3::new(a.sin(), -1.0, a.cos()) + centre).collect();
    v.extend([1.0, 0.0, -2.0].map(|y| mw * Vec3::new(0.0, y, 0.0) + centre));
    v
}

/// The points Bryce's radial light box (0x59e630) merges: the light's matrix times
/// (sin t sin p, cos p, cos t sin p) for p = k pi / 24, k = 0 .. 24 (end 0x62b0c8) and
/// t = j 2 pi / 24, j = 0 .. 23 (count 0x62b0c0, factor 0x62b0b8). Real citydesertdusklanding
/// (gdb at 0x460eac, fitprobe7.sh): Sphere Light 3's box x 3.151 .. 18.397, ours the same.
pub fn sphere_light_points(mw: Mat3, centre: Vec3) -> Vec<Vec3> {
    let mut v = Vec::with_capacity(25 * 24);
    for k in 0..25 {
        let p = k as f32 * std::f32::consts::PI / 24.0;
        for j in 0..24 {
            let t = j as f32 * std::f32::consts::TAU / 24.0;
            v.push(mw * Vec3::new(t.sin() * p.sin(), p.cos(), t.cos() * p.sin()) + centre);
        }
    }
    v
}

/// The points Bryce's square spotlight box (C3dPyramidLight, 0x58dab0) merges: the record matrix
/// times the pyramid's base corners (+-0.5, -0.5, +-0.5) and apex (0, 0.5, 0) (globals 0x637160 ..
/// 0x63718c, set at 0x5896da) and (0, 0, 0), (0, -1, 0). Real duck, a new square spotlight at
/// (0, 3.25, 0): box (-1, 1.25, -1) .. (1, 4.25, 1) (fitprobe8.sh), matrix twice the identity.
pub fn pyramid_light_points(mw: Mat3, centre: Vec3) -> Vec<Vec3> {
    let mut v: Vec<Vec3> = [(-0.5, 0.5), (0.5, 0.5), (0.5, -0.5), (-0.5, -0.5)].iter().map(|&(x, z)| mw * Vec3::new(x, -0.5, z) + centre).collect();
    v.extend([0.5, 0.0, -1.0].map(|y| mw * Vec3::new(0.0, y, 0.0) + centre));
    v
}

/// The points Bryce's square light box (0x5464c0) merges: the record matrix times the cube's eight
/// corners (+-0.5 from 0x636fa8 .. 0x636fd4, set at 0x5420a0) and (0, 0, 0), (0, -1, 0). Real
/// citydesertdusklanding (fitprobe7.sh), its matrix the record's: Square Light 4 (rows 12.74 x
/// 0.2675 x 12.74) y 2.759 .. 3.161, Square Light 6 (rows 64, at y 13) y -51 .. 45.
pub fn square_light_points(mw: Mat3, centre: Vec3) -> Vec<Vec3> {
    let mut v: Vec<Vec3> = (0..8).map(|c| mw * Vec3::new(if c & 1 == 0 { -0.5 } else { 0.5 }, if c & 2 == 0 { -0.5 } else { 0.5 }, if c & 4 == 0 { -0.5 } else { 0.5 }) + centre).collect();
    v.extend([0.0, -1.0].map(|y| mw * Vec3::new(0.0, y, 0.0) + centre));
    v
}

/// The local points (our half-unit frame) Bryce's box function merges for a primitive, where it is
/// not the unit cube: a sphere's (0x59c480) the 25 x 24 grid of `sphere_light_points`, a cone's
/// (0x538f20) the ring (sin a, -1, cos a) for a = 0, 15 .. 345 degrees (to 360 at 0x628090, adding 15:
/// fsub of -15 at 0x6280d8) and its apex (0, 1, 0), both in Bryce's two-unit frame. These differ from
/// the cube's corners only in a turned group (calypso's Group 6). REBORN_GROUPBOX_CUBEPTS: the
/// unit cube for every primitive, as before.
pub(crate) fn primitive_box_points(shape: &Shape) -> Option<Vec<Vec3>> {
    if crate::envflag::flag("REBORN_GROUPBOX_CUBEPTS") {
        return None;
    }
    match shape {
        Shape::Sphere { center, radius } if *center == Vec3::ZERO && *radius == 0.5 => Some(sphere_light_points(Mat3::from_diagonal(Vec3::splat(0.5)), Vec3::ZERO)),
        Shape::Cone => {
            let mut v: Vec<Vec3> = (0..24).map(|k| (k as f32 * 15.0).to_radians()).map(|a| Vec3::new(a.sin(), -1.0, a.cos()) * 0.5).collect();
            v.push(Vec3::new(0.0, 0.5, 0.0));
            Some(v)
        }
        // A cylinder's (0x549800): the rings (sin a, +-1, cos a) for the same angles. Real
        // pendulum's tilted Cylinder 1 picked at (723, 593) (real/pn5 s1): the frame closes on the
        // ring, where the cube's corners put it 7 pixels above and below. REBORN_GROUPBOX_CYLCUBE:
        // the unit cube, as before.
        Shape::Cylinder if !crate::envflag::flag("REBORN_GROUPBOX_CYLCUBE") => {
            Some((0..24).map(|k| (k as f32 * 15.0).to_radians()).flat_map(|a| [1.0, -1.0].map(|y| Vec3::new(a.sin(), y, a.cos()) * 0.5)).collect())
        }
        // A 2D disk's (0x536080): its ring, the same angles. Real duck's skull made a disk, turned
        // 68 degrees (real/cs3 s11): the handles are those of the ring's box.
        // REBORN_GROUPBOX_DISKCUBE: its square, as before.
        Shape::Disk if !crate::envflag::flag("REBORN_GROUPBOX_DISKCUBE") => Some((0..24).map(|k| (k as f32 * 15.0).to_radians()).map(|a| Vec3::new(a.sin(), 0.0, a.cos()) * 0.5).collect()),
        // A pyramid's (0x589470): its four base corners and its tip (0x637120 .. 0x63714c, set at
        // 0x585a90). REBORN_GROUPBOX_PYRCUBE: the unit cube, as before.
        Shape::Mesh(m) if m.primitive == Some("C3dPyramid") && m.verts.len() == 5 && !crate::envflag::flag("REBORN_GROUPBOX_PYRCUBE") => Some(m.verts.clone()),
        // A torus's (0x5b8560): the points round the tube and the ring, 15 degrees apart (0x62be20)
        // from 0 to 360, r = tube sin a + ring (0xb30, 0xb38). Real booleanwaist's box round a
        // sphere and a torus is the torus's width (real/tm3 s0). REBORN_GROUPBOX_TORUSCUBE: the
        // unit cube, as before.
        Shape::Torus { ring, tube } if !crate::envflag::flag("REBORN_GROUPBOX_TORUSCUBE") => {
            let at = |k: i32| (k as f32 * 15.0).to_radians().sin_cos();
            Some((0..24).flat_map(|i| (0..24).map(move |j| (at(i), at(j)))).map(|((s, c), (sa, ca))| Vec3::new((tube * sa + ring) * s, tube * ca, (tube * sa + ring) * c)).collect())
        }
        _ => None,
    }
}

/// A triangle mesh record's own box: six doubles at 0x294 (min x, y, z, max x, y, z) in the
/// record's byte order. Real thelight's Group 7 (gdb, grpprobe.sh) is x −33.042..−28.958,
/// y 38.785..41.415, z 55.5615..59.4385: exactly Mesh 1's saved box (−2, −1.6316, −1.7523) ..
/// (2, 1.6316, 1.7523) placed and padded by 1%, where its vertices only reach ±1.79 / 1.60 / 1.68.
/// REBORN_GROUPBOX_MESHVERTS: the vertex extent, as before.
fn mesh_record_box(o: &RawObject) -> Option<(Vec3, Vec3)> {
    if !o.class.starts_with("C3dTriMesh") || o.data.len() < 0x2c4 {
        return None;
    }
    let le = record_le(&o.class, &o.data);
    let v: Vec<f32> = (0..6).map(|k| {
        let b: [u8; 8] = o.data[0x294 + 8 * k..0x29c + 8 * k].try_into().unwrap();
        (if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }) as f32
    }).collect();
    let (a, b) = (Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5]));
    (a.is_finite() && b.is_finite() && a.cmplt(b).all() && (b - a).max_element() < 1e6).then_some((a, b))
}

fn nested_box(origins: &std::collections::HashSet<u32>, lights: &[(u32, Vec<Vec3>)], mesh_boxes: &HashMap<u32, (Vec3, Vec3)>, g: u32, frames: &HashMap<u32, (Mat3, Vec3)>, objects: &[Object], ptrs: &[u32], parent: &HashMap<u32, u32>, depth: usize) -> Option<(Vec3, Vec3)> {
    let &(gm, gt) = frames.get(&g)?;
    if depth > 32 {
        return None;
    }
    let inv = gm.inverse();
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let mut add = |m: Mat3, t: Vec3, a: Vec3, b: Vec3| {
        for c in 0..8 {
            let l = Vec3::new(if c & 1 == 0 { a.x } else { b.x }, if c & 2 == 0 { a.y } else { b.y }, if c & 4 == 0 { a.z } else { b.z });
            let q = inv * (m * l + t - gt);
            lo = lo.min(q);
            hi = hi.max(q);
        }
    };
    for (ob, &ptr) in objects.iter().zip(ptrs) {
        // A cone light counts by its own box points (below), not its lit volume's cube. Groups with
        // cone lights in real calypso (gdb, 0x5500d0): Group 7 y -10.523 .. 11.585, the lights' ring
        // and points padded by 1%. REBORN_GROUPBOX_LIGHTVOL: the volume's cube, as before.
        if parent.get(&ptr) != Some(&g) || lights.iter().any(|(p, _)| *p == ptr) {
            continue;
        }
        // A plane counts by the four corners it is drawn with (0x585890, 0x584000: 10 each way; real/lf7 s3, whose ground is
        // the lowest thing in the group; mk6). REBORN_GROUPBOX_NOPLANES: not at all, as before.
        let plane = match &ob.shape {
            Shape::Plane { y } if !crate::envflag::flag("REBORN_GROUPBOX_NOPLANES") => Some((Vec3::new(-5.0, *y, -5.0), Vec3::new(5.0, *y, 5.0))),
            _ => None,
        };
        if let (Some(x), Some((a, b))) = (&ob.xform, plane) {
            add(x.to_local.inverse(), x.origin, a, b);
            continue;
        }
        let (Some(x), Some((mut a, mut b))) = (&ob.xform, crate::wire::local_bounds(&ob.shape)) else { continue };
        if let Some(pts) = primitive_box_points(&ob.shape) {
            for q in pts {
                add(x.to_local.inverse(), x.origin, q, q);
            }
            continue;
        }
        if !matches!(ob.shape, Shape::Cube { .. } | Shape::Mesh(_)) {
            (a, b) = (Vec3::splat(-0.5), Vec3::splat(0.5));
        }
        // A mesh counts by the box its record keeps (see `mesh_record_box`), not its vertices.
        if let (Shape::Mesh(_), Some(&(ma, mb))) = (&ob.shape, mesh_boxes.get(&ptr)) {
            (a, b) = (ma, mb);
        }
        add(x.to_local.inverse(), x.origin, a, b);
    }
    for (p, pts) in lights {
        if parent.get(p) == Some(&g) {
            for q in pts {
                add(Mat3::IDENTITY, *q, Vec3::ZERO, Vec3::ZERO);
            }
        }
    }
    let mut kids: Vec<u32> = frames.keys().copied().filter(|c| parent.get(c) == Some(&g)).collect();
    kids.sort_unstable();
    for c in kids {
        if let (Some((a, b)), Some(&(cm, ct))) = (nested_box(origins, lights, mesh_boxes, c, frames, objects, ptrs, parent, depth + 1), frames.get(&c)) {
            add(cm, ct, a, b);
        }
    }
    // One that shows its origin handle has that in its box too (0x54fdf2..0x54fe2d).
    if origins.contains(&g) && lo.x <= hi.x {
        (lo, hi) = (lo.min(Vec3::ZERO), hi.max(Vec3::ZERO));
    }
    if lo.x > hi.x {
        return None;
    }
    let pad = (hi - lo) * 0.01;
    Some((lo - pad, hi + pad))
}


/// Set while a Sky & Fog preset is read into a document (skylib::apply_bytes): the sky and sun
/// take their records alone, without the document's tracks for them. A new document's sky has
/// 35 tracks keyed at time 0 (newdoc_table), and laid over the preset's record they put the
/// new document's sky back: every preset left the sky as it was (the asset test; against
/// Bryce's own previews 57..150 levels off, then 0..24 as on duck).
pub static SKY_RECORD_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn import(bytes: Vec<u8>) -> Result<Import, String> {
    import_at(bytes, None)
}

/// Import with the animation evaluated at time `at` (seconds) instead of the document's current
/// time.
/// The local box an object's textures are normalised by (object space, Object Top / Front).
pub fn texture_box(shape: &Shape) -> (Vec3, Vec3) {
    match shape {
        // Bryce normalises object-space textures by the record's box, not the vertices' (gdb texture
        // calls, workdata/disktex.sh thelight 411 179: the lightning's CityLitsC22 point (0.047179326,
        // 0.035701253, -0.007015245) is ours / 1.0200, the record box being (-2, -1.6316, -1.7523) ..
        // (2, 1.6316, 1.7523) against the vertices' smaller one). REBORN_MESHVERTBOX keeps the
        // vertices' box.
        Shape::Mesh(ms) => ms.rec_bounds.filter(|_| !crate::envflag::flag("REBORN_MESHVERTBOX")).unwrap_or_else(|| ms.bounds()),
        Shape::Torus { ring, tube } => (Vec3::new(-ring - tube, -tube, -ring - tube), Vec3::new(ring + tube, *tube, ring + tube)),
        Shape::Cube { min, max } if !crate::envflag::flag("REBORN_CUBEBOX5") => (*min, *max),
        // Bryce's plane maps object-space textures as if its box spanned ±10 of its memory
        // matrix, ±5 of ours (gdb at 0x561aae, sulfurplanet: texture point = local·s/20).
        Shape::Plane { .. } if !crate::envflag::flag("REBORN_PLANEBOX1") => (Vec3::splat(-5.0), Vec3::splat(5.0)),
        _ => (Vec3::splat(-0.5), Vec3::splat(0.5)),
    }
}

/// The file's images (C3dCImage, by runtime pointer) and the picture textures (CPictTexture)
/// that use them.
#[allow(clippy::type_complexity)]
fn picture_textures(comp: &Composite, raw: &[RawObject]) -> (HashMap<u32, Arc<crate::picture::Image>>, HashMap<u32, Arc<crate::picture::PictTexture>>) {
    let headers = crate::picture::image_headers(comp.raw());
    let mut used = vec![false; headers.len()];
    let mut images: HashMap<u32, Arc<crate::picture::Image>> = HashMap::new();
    for o in raw.iter().filter(|o| o.class == "C3dCImage") {
        let Some(n) = crate::picture::rle2_pixels(&o.data) else { continue };
        // Its size stands in the block after its own. REBORN_PICT_BYCOUNT: by its number of pixels alone.
        let own = (!crate::envflag::flag("REBORN_PICT_BYCOUNT")).then(|| crate::picture::image_headers(comp.block(o.id + 1)).first().copied()).flatten().filter(|(w, h)| w * h == n);
        let pick = own.map(|wh| (usize::MAX, wh)).or_else(|| headers.iter().enumerate().find(|(i, (w, h))| !used[*i] && w * h == n).map(|(i, &wh)| (i, wh)));
        let (w, h) = match pick {
            Some((i, wh)) => {
                if let Some(u) = used.get_mut(i) {
                    *u = true;
                }
                wh
            }
            None => {
                let s = (n as f64).sqrt() as usize;
                if s * s != n {
                    continue;
                }
                (s, s)
            }
        };
        if let Some(img) = crate::picture::decode_rle2(&o.data, w, h) {
            if let Ok(dir) = std::env::var("REBORN_DUMPIMG") {
                // Debug: the decoded image as a PPM (channels 0..2 as stored).
                let mut f = format!("P6 {} {} 255\n", img.w, img.h).into_bytes();
                for p in &img.px {
                    f.extend_from_slice(&p[..3]);
                }
                let _ = std::fs::write(format!("{dir}/img_{:x}.ppm", o.ptr), f);
                let mut a = format!("P5 {} {} 255\n", img.w, img.h).into_bytes();
                a.extend(img.px.iter().map(|p| p[3]));
                let _ = std::fs::write(format!("{dir}/img_{:x}_a.pgm", o.ptr), a);
            }
            images.insert(o.ptr, Arc::new(img));
        }
    }
    let mut picts: HashMap<u32, Arc<crate::picture::PictTexture>> = HashMap::new();
    for o in raw.iter().filter(|o| o.class == "CPictTexture" && o.data.len() >= 0x200) {
        let le = o.data[4] == 1;
        let ip = {
            let b = [o.data[0x1f8], o.data[0x1f9], o.data[0x1fa], o.data[0x1fb]];
            if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
        };
        if crate::envflag::flag("REBORN_TEXDEBUG") {
            eprintln!("pict {:#x} -> image {ip:#x} found={} (images {:x?})", o.ptr, images.contains_key(&ip), images.keys().collect::<Vec<_>>());
        }
        if let Some(img) = images.get(&ip) {
            let mapping = crate::btexture::Mapping::parse(&o.data, le, true);
            if crate::envflag::flag("REBORN_TEXDEBUG") {
                eprintln!("   mapping {mapping:?} freq {:?}", mapping.freq());
            }
            if crate::envflag::flag("REBORN_SLOTDEBUG") { eprintln!("pict {:#x} {:?}", o.ptr, mapping); }
            picts.insert(o.ptr, Arc::new(crate::picture::PictTexture { mapping, image: img.clone(), name: o.name.clone(), raw: o.data.clone(), home: crate::btexture::Home(o.ptr) }));
        }
    }
    (images, picts)
}

fn named_pictures(raw: &[RawObject], images: &HashMap<u32, Arc<crate::picture::Image>>) -> Vec<(String, Arc<crate::picture::Image>)> {
    let mut seen = std::collections::HashSet::new();
    raw.iter().filter(|o| o.class == "C3dCImage" && seen.insert(o.ptr)).filter_map(|o| Some((o.name.clone(), images.get(&o.ptr)?.clone()))).collect()
}

/// The pictures of a picture list file (Pictures window, Save List: a "Bry3" composite of C3dCImage
/// records, Bryce 3D.exe 0x4cf2e0) or of a scene.
pub fn pictures_in(bytes: &[u8]) -> Option<Vec<(String, Arc<crate::picture::Image>)>> {
    let comp = Composite::parse(bytes.to_vec()).ok()?;
    let raw = comp.objects();
    let images = picture_textures(&comp, &raw).0;
    Some(named_pictures(&raw, &images))
}

/// The renderer's material of a record edited in the Materials Lab: the record is written out as a
/// file has it and read as an imported one, so its selectors, blends, flags and volume settings
/// mean what they mean in a file.
pub fn material_of(rec: &crate::matrec::MatRec) -> Material {
    use crate::matrec::Tex;
    static PERM: std::sync::OnceLock<Option<Arc<crate::bnoise::Perm>>> = std::sync::OnceLock::new();
    let perm = PERM.get_or_init(|| crate::bnoise::Perm::locate().map(Arc::new));
    let at = |t: &Tex| match t {
        Tex::Proc(t) => Arc::as_ptr(t) as usize,
        Tex::Pict(p) => Arc::as_ptr(p) as usize,
    };
    let list = rec.textures();
    let ptr = |t: &Tex| 0x1000 + list.iter().position(|x| at(x) == at(t)).unwrap_or(0xffff) as u32;
    let (mut textures, mut picts) = (HashMap::new(), HashMap::new());
    for t in &list {
        match t {
            Tex::Proc(x) => drop(textures.insert(ptr(t), x.clone())),
            Tex::Pict(x) => drop(picts.insert(ptr(t), x.clone())),
        }
    }
    let mut m = match read_material_at(&rec.record(&ptr), true) {
        Some(b) => {
            // `true` only keeps it from looking for next keys; the texture bit is the record's own.
            let b = BrMaterial { flags: rec.flags, ..b };
            b.to_material(&textures, perm.as_ref(), &picts)
        }
        None => Material::matte(rec.ch[0].colour),
    };
    m.rec = Some(Arc::new(rec.clone()));
    m
}

/// The material of a preset file's C3dBaseMaterial record `id` (a .mat preset: the Materials
/// library), with the file's procedural and picture textures.
pub fn preset_material(bytes: Vec<u8>, id: u32) -> Option<Material> {
    let comp = Composite::parse(bytes).ok()?;
    let raw = comp.objects();
    let perm = crate::bnoise::Perm::locate().map(Arc::new);
    let mut textures: HashMap<u32, Arc<crate::btexture::Texture>> = HashMap::new();
    for o in raw.iter().filter(|o| o.class == "C3dTexture" && o.data.len() >= 4) {
        if let Some(mut t) = crate::btexture::Texture::parse(&o.data, o.data[0] == 1) {
            t.name = o.name.clone();
            t.raw = o.data.clone();
            textures.insert(o.ptr, Arc::new(t));
        }
    }
    let rec = raw.iter().find(|o| o.id == id && o.class == "C3dBaseMaterial")?;
    // Picture textures as a scene's (Simple&Fast, Complex fx and Miscellaneous use them).
    // REBORN_PRESET_NOPICT: left out, as before.
    let picts = if crate::envflag::flag("REBORN_PRESET_NOPICT") { HashMap::new() } else { picture_textures(&comp, &raw).1 };
    Some(read_material(&rec.data)?.to_material(&textures, perm.as_ref(), &picts))
}

pub fn import_at(bytes: Vec<u8>, at: Option<f64>) -> Result<Import, String> {
    let keep = (at.is_none() && !crate::envflag::flag("REBORN_RENDER_OBJREC")).then(|| bytes.clone());
    let mut imp = import_at_inner(bytes, at, true)?;
    // Each object's placement by its tracks at the document's time, for renders (Scene::for_render).
    if let Some(b) = keep {
        OBJ_TRACKS.store(true, std::sync::atomic::Ordering::Relaxed);
        let r = import_at_inner(b, None, false);
        OBJ_TRACKS.store(false, std::sync::atomic::Ordering::Relaxed);
        if let Some(r) = r.ok().filter(|r| r.scene.objects.len() == imp.scene.objects.len()) {
            imp.scene.render_poses = imp.scene.objects.iter().zip(&r.scene.objects).enumerate()
                .filter(|(_, (a, b))| !crate::scene::xform_eq(&a.xform, &b.xform))
                .map(|(i, (a, b))| (i, a.xform, b.xform))
                .collect();
            if r.scene.wire_only.len() == imp.scene.wire_only.len() {
                let first = imp.scene.wire_only.len().saturating_sub(imp.scene.group_boxes);
                imp.scene.box_poses = imp.scene.wire_only[first..].iter().zip(&r.scene.wire_only[first..]).filter(|(a, b)| !crate::scene::xform_eq(&a.xform, &b.xform)).map(|(a, b)| (a.xform, b.xform)).collect();
            }
        }
    }
    Ok(imp)
}

/// The file with its records as its tracks have them at `at` seconds, for the classes `take` says.
pub fn pose_records(bytes: Vec<u8>, at: f64, take: impl Fn(&RawObject, &RawObject) -> bool) -> Vec<u8> {
    let Ok(comp) = Composite::parse(bytes.clone()) else { return bytes };
    EVAL_TIME.store(at.to_bits(), std::sync::atomic::Ordering::Relaxed);
    EXPLICIT_TIME.store(true, std::sync::atomic::Ordering::Relaxed);
    let was = comp.objects();
    let now = materialize(was.clone()).0;
    let mut out = bytes;
    let old: HashMap<u32, &RawObject> = was.iter().map(|o| (o.id, o)).collect();
    for o in now.iter().filter(|o| o.class.starts_with("C3d") && old.get(&o.id).is_some_and(|w| take(w, o))) {
        let (Some(w), Some((off, len))) = (old.get(&o.id), comp.block_range(o.id)) else { continue };
        if w.data != o.data && w.data.len() == o.data.len() && len >= o.data.len() && out.get(off..off + w.data.len()) == Some(&w.data[..]) {
            out[off..off + o.data.len()].copy_from_slice(&o.data);
        }
    }
    out
}

/// The file with `t` for the document's current time (`Composite::anim_settings`).
pub fn put_time(mut bytes: Vec<u8>, t: f32) -> Vec<u8> {
    let at = Composite::parse(bytes.clone()).ok().and_then(|c| {
        let (d, le) = c.doc_block()?;
        let at = c.blocks.values().find(|&&(off, size)| std::ptr::eq(c.data[off + 12..off + 12 + size].as_ptr(), d.as_ptr()))?.0;
        (d.len() >= 0x48).then_some((at + 12 + 0x44, le))
    });
    if let Some((at, le)) = at {
        bytes[at..at + 4].copy_from_slice(&if le { t.to_le_bytes() } else { t.to_be_bytes() });
    }
    bytes
}

/// Whether two versions of a record have the same second matrix and offset.
pub fn stands_same(a: &RawObject, b: &RawObject) -> bool {
    let le = record_le(&a.class, &a.data);
    let at = |o: &RawObject, p: usize| f64_at(&o.data, p, le);
    a.data.len() == b.data.len() && a.data.len() >= 0x1dc && (0..12).all(|k| {
        let (x, y) = (at(a, 0x17c + 8 * k), at(b, 0x17c + 8 * k));
        (x - y).abs() <= 1e-4 * x.abs().max(1.0)
    })
}

/// Set while `import_at` evaluates the objects' tracks for renders.
static OBJ_TRACKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

thread_local! {
    static ONLY_LIGHT: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

/// A file as if the light at record block `block` were all there is in it.
pub fn import_light(bytes: Vec<u8>, block: u32, at: Option<f64>) -> Option<Import> {
    ONLY_LIGHT.with(|c| c.set(Some(block)));
    let r = import_at_inner(bytes, at, false);
    ONLY_LIGHT.with(|c| c.set(None));
    r.ok()
}

thread_local! {
    /// What rides a path is wanted where its record has it (see `import_at_inner`).
    static RIDERS_BY_RECORD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the file has a path and something with a place along one.
fn rides_a_path(comp: &Composite) -> bool {
    let all = comp.objects();
    all.iter().any(|o| o.class == "C3dPath") && all.iter().any(|o| o.class == "Obj_ePathT")
}

fn import_at_inner(bytes: Vec<u8>, at: Option<f64>, allow_last: bool) -> Result<Import, String> {
    let keep = if allow_last && at.is_none() { Some(bytes.clone()) } else { None };
    let comp = Composite::parse(bytes)?;
    let anim = comp.anim_settings();
    let now = at.unwrap_or_else(|| anim.map_or(0.0, |a| a[2] as f64));
    // A document saved at the end of its animation opens on its last frame: duration x fps frames
    // numbered from 0, so the last is one frame before the end, and the tracks are evaluated there
    // (the camera record holds the end's pose). gdb on statue (saved at 10 s = its duration, 15 fps;
    // workdata projprobe.sh / camfprobe.sh): the opened view's camera is at (6.427417, 10.653380,
    // -2.428382) with right axis (0.285327, 0, 0.958430) and field of view 59.94012 degrees, our tracks
    // at 149/15 s to every printed digit, where the record and the tracks at 10 s give (6.429184, 10.651022,
    // -2.424353) and (0.284663, 0, 0.958628). dockworld4, saved mid-animation (5.25 s of 10.57),
    // opens with its record's camera. REBORN_LASTFRAME_OFF keeps the saved time.
    let last_frame = (|| {
        let a = anim?;
        let (dur, fps, cur) = (a[0] as f64, a[1] as f64, a[2] as f64);
        let frames = (dur * fps).round();
        let last = (frames - 1.0) / fps;
        (keep.is_some() && fps > 0.0 && frames >= 2.0 && cur > 0.0 && cur >= last + 1e-6 && !crate::envflag::flag("REBORN_LASTFRAME_OFF")).then_some(last)
    })();
    // Only the camera: statue's spotlights, linked to the camera, stay where the saved time puts them
    // (real Spotlight 1 at (6.6136, 6.8898, -2.2003), tlstatue3; with the last frame's camera they
    // moved into view).
    // What rides a path opens where its record has it, at any time: statue's camera record holds the
    // last frame's pose (7.4519, 2.5898, 1.6040 from its path, field of view 1.0462), and so the
    // original shows it; the same scene nudged and saved in the original (real/tq5) or by us (gz5)
    // holds the pose at 10 s (7.4537, 2.5875, 1.6080 and 1.0472) and opens there, not on the last
    // frame (real/fx13: 1243 px over 16 levels -> 19; gz5: 2795 -> 978). So does the ball of
    // bouncingbal, moved off its path and saved (real/xa_bouncingbal_0). REBORN_LASTFRAME_TRACKS: on
    // the last frame, as before.
    let by_record = !crate::envflag::flag("REBORN_LASTFRAME_TRACKS") && !crate::envflag::flag("REBORN_LASTFRAME_OFF");
    let riders = by_record && keep.is_some() && rides_a_path(&comp);
    if let (true, Some(b)) = (last_frame.is_some() || riders, keep) {
        let last = if by_record {
            RIDERS_BY_RECORD.with(|c| c.set(true));
            let r = import_at_inner(b.clone(), None, false);
            RIDERS_BY_RECORD.with(|c| c.set(false));
            r.ok().map(|i| i.scene)
        } else {
            import_at_inner(b.clone(), last_frame, false).ok().map(|i| i.scene)
        };
        let mut imp = import_at_inner(b.clone(), None, false)?;
        let at_saved = if last_frame.is_some() { import_at_inner(b, Some(now), false).ok().map(|i| i.scene) } else { Some(imp.scene.clone()) };
        // Statue's camera rides a path. One with keys only opens as its record has it: sulfurplanet put
        // at its end (4 s) and saved, opened in the original (real/fx3: 22,143 px over 16 levels with
        // the last frame's camera, 0 with this). REBORN_LASTFRAME_ANYCAM: every camera, as before.
        let cam = last.as_ref().map(|s| s.camera.clone()).filter(|_| imp.camera_on_path || crate::envflag::flag("REBORN_LASTFRAME_ANYCAM"));
        // An object riding a path opens on the last frame too: real bouncingbal, saved at its end
        // (5 s, 15 fps), draws its ball at 74/15 s along the path, 5 px above where 5 s has it
        // (real/ot2, sc1 s0). REBORN_LASTFRAME_OBJSTAY: at the saved time, as before.
        if let Some(l) = last.filter(|l| l.objects.len() == imp.scene.objects.len() && !crate::envflag::flag("REBORN_LASTFRAME_OBJSTAY")) {
            for &i in &imp.on_path {
                imp.scene.objects[i].xform = l.objects[i].xform;
                imp.scene.objects[i].place_textures();
                if let (Some(Some(s)), Some(x)) = (imp.sources.get_mut(i), l.objects[i].xform) {
                    s.loaded = Some((x.to_local, x.origin));
                }
            }
        }
        if let Some(c) = cam {
            // Lights linked to the camera keep their saved place but their frame moves with the
            // camera's step to the last frame, translation only: real statue's Spotlight 1 matrix
            // (gdb, matrix stack during its line adds, lmat.sh) has origin (6.614782, 6.892208,
            // -2.205331), the record's centre plus exactly the camera's (-0.001767, 0.002358,
            // -0.004029), and the record's axes. REBORN_LASTFRAME_LIGHTSTAY: frames stay.
            if !crate::envflag::flag("REBORN_LASTFRAME_LIGHTSTAY") {
                let d = c.position - imp.scene.camera.position;
                for &k in &imp.camera_lights {
                    if let Some(l) = imp.scene.lights.get_mut(k) {
                        if l.mat_frame != (Mat3::IDENTITY, Vec3::ZERO) {
                            l.mat_frame.1 += d;
                        }
                    }
                }
            }
            // One that tracks something looks at it where it opens, not where its tracks have it on the
            // last frame: real statue, everything moved at 10 s, saved and opened again, shows its
            // sphere on the same spot as before the save (real/ro1 s0), although the sphere's track
            // is at the old place until 10 s. REBORN_LASTFRAME_AIM: at the last frame's, as before.
            let aim = match imp.camera_link.track {
                crate::links::Link::Obj(i) if !imp.in_director && !crate::envflag::flag("REBORN_LASTFRAME_AIM") => imp.scene.objects.get(i).and_then(|o| o.xform).map(|x| x.origin),
                _ => None,
            };
            let mut c = c;
            if let Some(f) = aim.and_then(|t| (t - c.position).try_normalize()).filter(|f| !f.abs_diff_eq((c.target - c.position).normalize_or_zero(), 1e-6)) {
                (c.target, c.hi) = (c.position + f, None);
            }
            imp.scene.camera = c;
        }
        if let Some(r) = at_saved {
            let c = &imp.scene.camera;
            imp.scene.saved_time = Some(std::sync::Arc::new(crate::scene::SavedTime {
                view_camera: (c.position, c.target, c.fov_deg),
                view_lights: imp.scene.lights.iter().map(|l| l.position).collect(),
                camera: r.camera,
                lights: r.lights,
            }));
        }
        return Ok(imp);
    }
    EVAL_TIME.store(if crate::envflag::flag("REBORN_TIME0") { 0f64 } else { now }.to_bits(), std::sync::atomic::Ordering::Relaxed);
    EXPLICIT_TIME.store(at.is_some(), std::sync::atomic::Ordering::Relaxed);
    // Single-key Obj_e tracks right before each record (for saving edits back).
    let mut obj_tracks: HashMap<u32, [Option<(Vec<usize>, bool)>; 3]> = HashMap::new();
    let mut mat_saves: HashMap<u32, MatSave> = HashMap::new();
    let mut shear_tracks: HashMap<u32, (Vec<usize>, bool)> = HashMap::new();
    {
        let mut skew: Option<(Vec<usize>, bool)> = None;
        let all = comp.objects();
        let mut pending: [Option<(Vec<usize>, bool)>; 3] = [None, None, None];
        // Static Mat_e tracks seen since the last record: (track field offset, key offsets, length).
        let mut mat_pending: Vec<(usize, Vec<usize>, usize, Vec<u8>)> = Vec::new();
        for o in &all {
            if o.class.starts_with("Mat_e") {
                if let (Some((field, _)), Some((off, _)), Some((keys, vlen, _))) = (track_target("C3dBaseMaterial", &o.class), comp.block_range(o.id), track_key_offsets(&o.data)) {
                    let v0 = o.data[keys[0]..keys[0] + vlen].to_vec();
                    if keys.iter().all(|&kk| o.data[kk..kk + vlen] == v0[..]) {
                        mat_pending.push((field, keys.iter().map(|kk| off + kk).collect(), vlen, v0));
                    }
                }
                continue;
            }
            if o.class == "C3dBaseMaterial" {
                if let Some((off, _)) = comp.block_range(o.id) {
                    let le = record_le("C3dBaseMaterial", &o.data);
                    // A key value mirrors the record bytes at the track offset (+28 for the channel
                    // blocks); keep only tracks whose value matches the record, so the mapping is known.
                    let tracks = std::mem::take(&mut mat_pending)
                        .into_iter()
                        .filter_map(|(field, keys, vlen, v0)| {
                            [field, field + 28].into_iter().find(|&f| o.data.get(f..f + vlen) == Some(&v0[..])).map(|f| (f, keys, vlen))
                        })
                        .collect();
                    let texture = read_material(&o.data)
                        .and_then(|m| m.diffuse_tex)
                        .and_then(|p| all.iter().find(|t| t.class == "C3dTexture" && t.ptr == p))
                        .and_then(|t| comp.block_range(t.id))
                        .map(|(off, _)| off);
                    mat_saves.insert(o.id, MatSave { record: off, le, tracks, texture });
                }
            }
            let slot = match o.class.as_str() {
                "Obj_ePosition" => Some(0),
                "Obj_eOrient" => Some(1),
                "Obj_eScale" => Some(2),
                "Obj_eShear" => {
                    skew = comp.block_range(o.id).zip(track_key_offsets(&o.data)).and_then(|((off, _), (keys, vlen, le))| {
                        let v = |kk: usize| o.data.get(kk..kk + 24);
                        (vlen >= 24 && keys.iter().all(|&kk| v(kk) == v(keys[0]))).then(|| (keys.iter().map(|kk| off + kk).collect(), le))
                    });
                    None
                }
                c if c.contains("_e") || c.starts_with("Light_") => None,
                _ => {
                    if let Some(s) = skew.take() {
                        shear_tracks.insert(o.id, s);
                    }
                    obj_tracks.insert(o.id, std::mem::take(&mut pending));
                    continue;
                }
            };
            if let Some(k) = slot {
                // Writable when every key holds the same value (not really animated).
                if let (Some((off, _)), Some((keys, vlen, le))) = (comp.block_range(o.id), track_key_offsets(&o.data)) {
                    let v0 = &o.data[keys[0]..keys[0] + vlen.min(24)];
                    if keys.iter().all(|&kk| &o.data[kk..kk + vlen.min(24)] == v0) {
                        pending[k] = Some((keys.iter().map(|kk| off + kk).collect(), le));
                    }
                }
            }
        }
    }
    let mut sources: Vec<Option<SaveInfo>> = Vec::new();
    KEY_TIMES.with(|m| m.borrow_mut().clear());
    CAM_FOV.with(|c| c.set(None));
    GRADIENTS.with(|m| m.borrow_mut().clear());
    PLAY_MODES.with(|m| m.borrow_mut().clear());
    TRACK_TIMES.with(|m| m.borrow_mut().clear());
    let (mut raw, applied) = materialize(comp.objects());
    // One light alone, with its material (`import_light`).
    if let Some(only) = ONLY_LIGHT.with(|c| c.get()) {
        let mat = raw.iter().find(|o| o.id == only).and_then(|o| record_endian(&o.data).map(|le| Rec { d: &o.data, le }.u32(0x118)));
        raw.retain(|o| match o.class.as_str() {
            "C3dBaseMaterial" => Some(o.ptr) == mat,
            "C3dGroupType" | "C3dTexture" | "CPictTexture" | "C3dCImage" => true,
            _ => o.id == only,
        });
    }
    // A square light that is a member of a boolean group and switched off (word 0x110: 0x10000000 set, the
    // "on" bit 0x100 clear) is a solid in the scene: citydesertdusklanding's Square Light 4 / 5 (0x10000048,
    // rows 12.74 × 0.27 × 12.74) are the flat pads under its domes. gdb ray tree at pixel (20, 200): the ray
    // enters the group's object at (33.614, 2.946, 31.584), the pad's z face (centre z 25.22 + 6.37), and
    // leaves at (33.775, 2.893, 31.521) through its underside (centre y 3.02 − 0.135): a box of the record's
    // rows, like C3dCube. REBORN_NOLIGHTBODY drops them as before.
    let mut body_ptrs = std::collections::HashSet::new();
    // Square lights made solids here: still lights to Bryce's Fit in View (see `square_light_points`).
    let mut square_solids = std::collections::HashSet::new();
    if !crate::envflag::flag("REBORN_NOLIGHTBODY") {
        for o in raw.iter_mut().filter(|o| o.class == "C3dCubeLight" && o.data.len() >= 0x1dc) {
            if let Some(le) = record_endian(&o.data) {
                let f = Rec { d: &o.data, le }.u32(0x110);
                if f & 0x1000_0000 != 0 && f & 0x100 == 0 {
                    square_solids.insert(o.ptr);
                    o.class = "C3dCube".to_string();
                }
            }
        }
        // Bit 0x200 of a light's flag word: the light's body is a surface in the scene as well, with the
        // light's own material. calypsospacebase's six cone lights (0x10000348; material T 0.502, yellow
        // (0.949, 0.992, 0.122), ambience 1) show in Bryce's render as translucent yellow cones from each
        // lamp to the ground: over the dark sky at (620, 140) the reference has (90, 108, 63) where the
        // scene without them has (4, 32, 59), over the lit ground at (600, 170) (157, 133, 67) against
        // (161, 112, 97). vlx's Radial Light 1 (0x80001300, rows 0.46) is met by camera rays 0.457 from its
        // centre (workdata/raytree2.sh), the radius of a C3dSphere with those rows. The body is a second
        // record of the matching primitive class; which classes get one is REBORN_LIGHTBODIES (default
        // "cone"; "cone,sphere" adds sphere lights, "none" drops them).
        let which = std::env::var("REBORN_LIGHTBODIES").unwrap_or_else(|_| "cone,sphere,cube,pyramid".to_string());
        let mut bodies = Vec::new();
        for o in raw.iter().filter(|o| o.data.len() >= 0x1dc) {
            let class = match o.class.as_str() {
                "C3dConeLight" if which.contains("cone") => "C3dCone",
                "C3dSphereLight" if which.contains("sphere") => "C3dSphere",
                // Real na6 and na7: square spotlights and parallel lights show like the others.
                "C3dCubeLight" if which.contains("cube") => "C3dCube",
                "C3dPyramidLight" if which.contains("pyramid") => "C3dPyramid",
                _ => continue,
            };
            if let Some(le) = record_endian(&o.data) {
                if (Rec { d: &o.data, le }).u32(0x110) & 0x200 != 0 {
                    body_ptrs.insert(o.ptr);
                    bodies.push(RawObject { class: class.to_string(), name: o.name.clone(), id: o.id, ptr: o.ptr, data: o.data.clone() });
                }
            }
        }
        raw.extend(bodies);
    }
    let mut notes = vec![format!("{applied} track values applied at time {now:.2}")];
    let mut objects = Vec::new();
    let mut wire_only: Vec<Object> = Vec::new();
    let mut light_volumes: Vec<usize> = Vec::new();
    let mut light_slots: Vec<(usize, usize)> = Vec::new();
    // A light body's item by its light's pointer (the body is a copy of the light record).
    let mut body_item: HashMap<u32, usize> = HashMap::new();
    // Each light's record pointer, to find its body once every object is in.
    let mut light_ptrs: Vec<u32> = Vec::new();
    // Objects with a moved origin and that origin in the world (see Scene::origin_lines).
    let mut origin_lines: Vec<(usize, Vec3)> = Vec::new();
    // Lights' box points by record pointer (see `cone_light_points`, `sphere_light_points`,
    // `square_light_points`), for their groups' boxes. REBORN_LIGHTPTS_CONEONLY: cone lights only,
    // as before (other lights by their cube, solids by their corners).
    let mut cone_pts: Vec<(u32, Vec<Vec3>)> = Vec::new();
    let all_light_pts = !crate::envflag::flag("REBORN_LIGHTPTS_CONEONLY");
    // Fit in View's points for lights not in `lights` (Scene::light_fit).
    let mut light_fit: Vec<Vec3> = Vec::new();
    let mut csg_sub: Vec<(u32, u32, crate::scene::Role)> = Vec::new();
    let mut lights: Vec<crate::scene::Light> = Vec::new();
    let mut selected_lights: Vec<usize> = Vec::new();
    let mut light_order: Vec<usize> = Vec::new();
    let mut light_blocks: Vec<u32> = Vec::new();
    let mut light_mats: Vec<Option<crate::matrec::MatRec>> = Vec::new();
    let mut light_tracks: Vec<[Option<(Vec<usize>, bool)>; 3]> = Vec::new();
    let mut cams: Vec<BrCamera> = Vec::new();
    // World centre of every placed object, by runtime pointer (targets of tracking links).
    let mut centres: HashMap<u32, Vec3> = HashMap::new();
    // The same centres in the records' doubles where the placement keeps them (Xform::hi), for aiming
    // a tracking camera in doubles.
    let mut centres64: HashMap<u32, glam::DVec3> = HashMap::new();
    // Runtime pointer of each imported object (same order as `objects`).
    let mut object_ptrs: Vec<u32> = Vec::new();
    // Record pointers of the `wire_only` entries (hidden objects, then group boxes), for the
    // wireframe's draw order (Scene::wire_order).
    let mut wire_only_ptrs: Vec<u32> = Vec::new();
    // Spotlights: (index in lights, pointer, centre, world matrix, apex) for tracking links.
    let mut spot_frames: Vec<(usize, u32, Vec3, Mat3, f32)> = Vec::new();
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    let mut skipped: HashMap<String, usize> = HashMap::new();
    let mut groups = group_parents(&raw);
    // Motion paths (C3dPath): world nodes with their tension/continuity/bias, and each object's
    // path parameter s (node units) from the Obj_ePathT track just before its record.
    let path_nodes = path_nodes(&raw, &groups);
    let path_s: HashMap<u32, f64> = if crate::envflag::flag("REBORN_OLDPATH") { HashMap::new() } else { path_params(&comp.objects(), f64::from_bits(EVAL_TIME.load(std::sync::atomic::Ordering::Relaxed))) };
    // A link parent that rides a path passes on its place on the path, not its record's stale
    // position: real statue's spotlights are children of the path camera, and gdb at 0x5d322b
    // (segprobe.sh) puts each cone's centre at (6.616, 6.894, -2.200) and (-8.489, 4.955,
    // -3.512); camera-on-path + light position x camera matrix (record 0x17c) gives (6.616, 6.890,
    // -2.203) and (-8.485, 4.944, -3.502), where the record's camera position put them 7 units
    // lower. REBORN_LINKPATHREC: the record's position.
    if !crate::envflag::flag("REBORN_LINKPATHREC") {
        let on: Vec<(u32, Vec3)> = groups
            .xform
            .keys()
            .filter(|g| groups.parent.values().any(|p| p == *g))
            .filter_map(|g| Some((*g, path_eval(path_nodes.get(groups.parent.get(g)?)?, *path_s.get(g)?))))
            .collect();
        groups.on_path.extend(on);
    }
    // What the scene holds is what its object lists hold: a deleted object keeps its record and
    // class-list slot but leaves the lists (Bryce's own deletes, and ours).
    let listed: Option<std::collections::HashSet<u32>> = raw.iter().any(|o| o.class == "C3dRootObjList").then(|| {
        raw.iter().filter(|o| o.class == "C3dRootObjList" || o.class == "C3dObjList").flat_map(|o| object_list(&o.data)).collect()
    });
    // A path goes the same way: real Bryce, its own new document with a plane and a path, the
    // path clicked, Delete and Save, writes the file without the path's root-list entry (0x12
    // entries to 0x11, real/ownpdel saved.br3) and reads "2 objects" / "1 polygons".
    // REBORN_PATHUNLISTED: unlisted paths are still drawn.
    let unlisted = |o: &crate::br3::RawObject| listed.as_ref().is_some_and(|l| !l.contains(&o.ptr)) && !crate::envflag::flag("REBORN_ALLOBJS");
    // Procedural textures by runtime pointer; Bryce's lattice table comes from the user's install.
    let perm = crate::bnoise::Perm::locate().map(Arc::new);
    let mut textures: HashMap<u32, Arc<crate::btexture::Texture>> = HashMap::new();
    for o in &raw {
        if o.class == "C3dTexture" && o.data.len() >= 4 {
            let le = o.data[0] == 1;
            if let Some(mut t) = crate::btexture::Texture::parse(&o.data, le) {
                t.name = o.name.clone();
                t.home = crate::btexture::Home(o.ptr);
                t.raw = o.data.clone();
                if crate::envflag::flag("REBORN_SLOTDEBUG") {
                    eprintln!("texture {:#x} {} mapping {:?}", o.ptr, o.name, t.mapping);
                }
                textures.insert(o.ptr, Arc::new(t));
            }
        }
    }
    // Picture textures: rle2 images (sized by the file's "imge" headers) and their placements.
    let (images, picts) = picture_textures(&comp, &raw);
    let pictures = named_pictures(&raw, &images);
    if !images.is_empty() {
        notes.push(format!("{} images, {} picture textures", images.len(), picts.len()));
    }
    if perm.is_none() {
        notes.push("Bryce 3D.exe not found (set REBORN_BRYCE): procedural textures use flat colours".into());
    }
    let mut sky = Sky::default();
    let mut have_sky = false;
    // Sky record location, for saving Sky & Fog edits.
    let mut sky_save: Option<(usize, bool)> = None;
    let mut link_sun = false;
    let mut sun_vec: Option<Vec3> = None;
    // The sun's object flags (record 0x110 = memory +0x87c): the light loop 0x5e2780.. uses a light
    // only when they have 0x100.
    let mut sun_on: Option<bool> = None;
    // Sky & Fog palette colour chips (see Import::sky_chips): sky record colours, sky mode, and
    // the sun light's colour (644) and second colour (848).
    let mut chips: Vec<(&'static str, Vec<[f32; 3]>)> = Vec::new();
    let mut chip_custom: Option<([f32; 3], [f32; 3])> = None;
    let mut chip_sun: Option<([f32; 3], [f32; 3])> = None;
    // Sky & Fog widgets (crate::skywidgets): sky record 272/328/336 and the sun's 860 vector / 836 colour.
    let mut widget_sky: Option<(f64, f64, f64)> = None;
    let mut widget_sun: Option<([f64; 3], [f32; 3])> = None;

    // Materials, by block id: an object's material is the next material record after it.
    let materials: Vec<(u32, &RawObject)> =
        raw.iter().filter(|o| o.class == "C3dBaseMaterial").map(|o| (o.id, o)).collect();
    let placed_ids: Vec<u32> = raw.iter().filter(|o| PLACED.contains(&o.class.as_str()) || o.class.starts_with("C3d") && o.class.ends_with("Type")).map(|o| o.id).collect();
    // An object names its material by its address, at 0x118. It is mostly written just before it
    // too (2268 of 2268 in the sample scenes), but not in preset files: Boolean Lesson #1 has a
    // leftover material there, and an exported file has all its materials first.
    // REBORN_MAT_BYPLACE: the one just before it, after the previous object, as before.
    let material_id = |id: u32| -> Option<u32> {
        let named = || {
            let o = raw.iter().find(|o| o.id == id)?;
            let b: [u8; 4] = o.data.get(0x118..0x11c)?.try_into().ok()?;
            let at = |p: u32| materials.iter().filter(|(_, m)| p != 0 && m.ptr == p).max_by_key(|(mid, _)| (*mid < id, *mid)).map(|m| m.0);
            at(u32::from_le_bytes(b)).or_else(|| at(u32::from_be_bytes(b)))
        };
        let placed = || {
            let prev_obj = placed_ids.iter().copied().filter(|&p| p < id).max().unwrap_or(0);
            materials.iter().rev().find(|(mid, _)| *mid < id && *mid > prev_obj).map(|m| m.0)
        };
        if crate::envflag::flag("REBORN_MAT_BYPLACE") { placed() } else { named().or_else(placed) }
    };
    let material_for = |id: u32| -> Option<BrMaterial> {
        let m = material_id(id)?;
        materials.iter().find(|(mid, _)| *mid == m).and_then(|(_, o)| read_material(&o.data))
    };
    let mut matched = 0;

    // Object tracks (Obj_e*) are written just before the record they animate.
    let animated = 0;
    let mut directors: Vec<BrCamera> = Vec::new();
    let mut own_cams = 0;
    let mut persp_flags: Option<u32> = None;
    let mut director_flags: Option<u32> = None;
    let mut panorama = false;
    let mut persp_family: Option<u32> = None;
    let mut persp_colour: Option<[u8; 3]> = None;
    for o in &raw {
        match o.class.as_str() {
            "C3dBaseCamera" if o.data.len() >= 0x30c && std::env::var("REBORN_CAMNAME").map_or(o.name.starts_with('*') || o.name == "perspective" || o.name == "director", |n| n == "*" || o.name == n) => {
                let r = Rec { d: &o.data, le: best_endian(&o.data, camera_score) };
                let cam = br_camera(o.ptr, &r);
                // The live perspective camera's flag word (0x10c) bit 29 is set when the document
                // was saved in camera view and clear in Director's view (decoded against the view
                // icon Bryce shows on opening each sample scene).
                if crate::envflag::flag("REBORN_CAMDEBUG") {
                    eprintln!("camrec64 {} t1 {:?} t2 {:?} m1 {:?} m2 {:?} f2d4 {} extra {:?}", o.name, r.dvec3(0x164).to_array(), r.dvec3(0x1c4).to_array(), r.dmat3(0x11c).to_cols_array(), r.dmat3(0x17c).to_cols_array(), r.f64(0x2d4), (0..12).map(|i| r.f64(0x1dc + 8 * i)).collect::<Vec<_>>());
                    let b = [o.data[0x10c], o.data[0x10d], o.data[0x10e], o.data[0x10f]];
                    eprintln!("camrec {} flags {:08x} at {:.2} up {:.4} fwd {:.4} m1 {:.4?} m2 {:.4?}", o.name, if r.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }, cam.pos, cam.up, cam.fwd, r.mat3(0x11c), r.mat3(0x17c));
                }
                if (o.name == "perspective" || o.name == "*perspective") && persp_flags.is_none() {
                    let b = [o.data[0x10c], o.data[0x10d], o.data[0x10e], o.data[0x10f]];
                    persp_flags = Some(if r.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) });
                    let b = [o.data[0x110], o.data[0x111], o.data[0x112], o.data[0x113]];
                    panorama = (if r.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) & crate::camsave::PANORAMA != 0;
                    if let Some(b) = o.data.get(0x1dc..0x1e0) {
                        let b: [u8; 4] = b.try_into().unwrap();
                        persp_family = Some(if r.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) });
                        persp_colour = family_colour(&o.data, r.le);
                    }
                }
                if o.name == "director" {
                    let b = [o.data[0x10c], o.data[0x10d], o.data[0x10e], o.data[0x10f]];
                    director_flags.get_or_insert(if r.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) });
                    directors.push(cam);
                } else if o.name.starts_with('*') {
                    // The first one is the document's: duplicating the path that carries the camera
                    // copies the camera too (real/tq6 saved; opened again in real/gz5).
                    // A view memory with keys has the star too (kairock's "*dot1" and "*dot2",
                    // thelight's "*dot3", all before "*perspective") and is not it (real/an3).
                    // REBORN_CAM_LAST: the last one, as before.
                    let at = if crate::envflag::flag("REBORN_CAM_LAST") { 0 } else { own_cams };
                    cams.insert(at, cam);
                    own_cams += (o.name == "*perspective") as usize;
                } else {
                    cams.push(cam);
                }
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
                    sun_vec = Some(v.normalize());
                    sky.sun_record = Some(v);
                    if crate::envflag::flag("REBORN_CAMDEBUG") { eprintln!("sun record vector {:.3?} colour {:.3?}", v, r.col(SUN_COLOR)); }
                }
                sun_on = Some(r.u32(0x110) & 0x100 != 0);
                // Environmental Attributes' Starfield and Comets (see Sky::sun_word).
                sky.sun_word = Some(r.u32(0x10c));
                chip_sun = Some((r.col(SUN_COLOR).to_array(), r.col(SUN_HALO).to_array()));
                widget_sun = Some((r.dvec3(SUN_VECTOR).to_array(), r.col(836).to_array()));
                let c = r.col(SUN_COLOR);
                if unit(c) {
                    // Sun intensity (sun object +0xbc0) = 287/255 (0x62a9f0, set at 0x5901e0 in the sky
                    // set-up; gdb: 1.12550 in beautdesert2, arrangingobjectscompleted, earth, wetdune2).
                    // REBORN_SUN11 restores the old fitted 1.1.
                    sky.sun_color = c * if crate::envflag::flag("REBORN_SUN11") { 1.1 } else { 287.0 / 255.0 };
                }
                let _halo = r.col(SUN_HALO);
                let (ca, cb) = (r.col(836), r.col(848));
                if ca.is_finite() && cb.is_finite() && ca.max_element() <= 4.0 && cb.max_element() <= 4.0 && ca.min_element() >= 0.0 && cb.min_element() >= 0.0 {
                    sky.sun_rec_a = ca;
                    sky.sun_rec_b = cb;
                }
            }
            "C3dBaseSky" if o.data.len() >= SKY_FOG + 8 => {
                let r = Rec { d: &o.data, le: best_endian(&o.data, sky_score) };
                if sky_score(&r) >= 10 {
                    have_sky = true;
                    widget_sky = Some((r.f64(SKY_LEVEL), r.f64(SKY_AMPLITUDE), r.f64(SKY_FREQUENCY)));
                    let c = |o: usize| r.col(o).to_array();
                    chips = vec![("shadow intensity picker", vec![c(SKY_AMBIENT)]), ("fog height & intensity picker", vec![c(SKY_FOG_COLOR)]), ("haze intensity picker", vec![c(SKY_HAZE_COLOR)]), ("cloud height picker", vec![c(392)]), ("cloud cover picker", vec![c(SKY_COLOR)])];
                    if r.u32(SKY_FLAGS) & 0xf == 9 {
                        chip_custom = Some((c(368), c(SKY_HORIZON)));
                    }
                    sky.flags = r.u32(SKY_FLAGS);
                    if o.data.len() >= 864 {
                        sky.cloud_motion = Some([r.f64(SKY_AMPLITUDE), r.f64(SKY_FREQUENCY), r.f64(848), r.f64(856)]);
                        sky.sun_moon = Some([r.f64(688), r.f64(704), r.f64(720), r.f64(744), r.f64(752)]);
                        sky.moon_angles = Some([r.f64(680), r.f64(696)]);
                    }
                    sky.haze_color = r.col(SKY_HAZE_COLOR);
                    sky.fog_color = r.col(SKY_FOG_COLOR);
                    sky.fog_height = r.f64(SKY_FOG_HEIGHT) as f32;
                    sky.fog_density_raw = r.f64(SKY_FOG) as f32;
                    if o.data.len() >= 840 {
                        sky.air_density = Some(r.f64(832) as f32).filter(|v| (0.0..=10.0).contains(v)).unwrap_or(0.5);
                    }
                    sky.fog_density = r.f64(SKY_FOG) as f32 * std::env::var("REBORN_FOGK").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(4.0);
                    let amb_int = r.f64(SKY_AMBIENT_INT) as f32;
                    // Ambient colour times intensity, unscaled: the earlier 0.35 factor left every scene too dark
                    // (reference sweep: 1.0 cuts the mean colour error from 48.2 to 44.3).
                    sky.ambient = r.col(SKY_AMBIENT) * if within(amb_int as f64, 0.0, 4.0) { amb_int } else { 1.0 };
                    let floor = r.f64(SKY_SHADOW) as f32;
                    sky.diffuse_floor = if (0.0..=1.0).contains(&floor) { floor } else { 0.1 };
                    if !crate::envflag::flag("REBORN_OLDFILL") {
                        let fl = r.u32(SKY_FLAGS);
                        sky.exact_fill = fl & 0x100 == 0 || fl & 8 != 0;
                    }
                    sky.cloud_cover = (r.f64(SKY_COVER) as f32 * 0.6).clamp(0.0, 0.95);
                    let haze = r.f64(SKY_HAZE) as f32;
                    sky.haze_density = haze; // scaled by scene size below
                    sky.raw = Some(crate::sky::SkyRaw {
                        haze: r.f64(SKY_HAZE),
                        fog: r.f64(SKY_FOG),
                        fog_height: r.f64(SKY_FOG_HEIGHT),
                        cover: r.f64(SKY_COVER),
                        level: r.f64(SKY_LEVEL),
                        extent: 50.0,
                    });
                    sky_save = comp.block_range(o.id).map(|(off, _)| (off, r.le));
                    let flags = {
                        let b = [o.data[SKY_FLAGS], o.data[SKY_FLAGS + 1], o.data[SKY_FLAGS + 2], o.data[SKY_FLAGS + 3]];
                        if r.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
                    };
                    use crate::sky::SkyMode;
                    let mode = match flags & 0xf {
                        3 => SkyMode::Soft,
                        5 => SkyMode::Darker,
                        9 => SkyMode::Custom,
                        _ => SkyMode::AtmosphereOff,
                    };
                    link_sun = flags & 0x200 != 0;
                    // Sky fill light (flag 0x100, set up at 0x590073): with flag 8 it is the colour at
                    // 392 itself (eteggs: zeroing that colour in Bryce removes the term). Otherwise it is
                    // ((2·c + B + D + A)·0.2 + colour)·0.5 with runtime colours not decoded yet, so it is
                    // left out unless REBORN_FILLNON8 is set.
                    let c = r.col(SKY_COLOR);
                    if c.is_finite() {
                        sky.cloud_c280 = c;
                    }
                    let c = r.col(SKY_DEFAULT_COLOR);
                    if c.is_finite() {
                        sky.plain = c;
                    }
                    if flags & 0x100 != 0 && !crate::envflag::flag("REBORN_NOFILL") {
                        let c = r.col(392);
                        if c.is_finite() {
                            sky.fill_c392 = c;
                        }
                        if c.is_finite() && c.max_element() <= 4.0 {
                            sky.fill = if flags & 8 != 0 {
                                c
                            } else if crate::envflag::flag("REBORN_FILLNON8") {
                                // Only the colour's half is known; the rest comes from runtime colours.
                                (Vec3::splat(std::env::var("REBORN_FILLREST").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0)) + c) * 0.5
                            } else {
                                Vec3::ZERO
                            };
                        }
                    }
                    if flags & 0x50 == 0 {
                        sky.cloud_cover = 0.0;
                    }
                    if flags & 0x10 != 0 && mode != SkyMode::AtmosphereOff && !crate::envflag::flag("REBORN_NOCLOUDS") && !crate::envflag::flag("REBORN_OLDCLOUDS") {
                        let find = |name: &str| raw.iter().find(|t| t.class == "C3dTexture" && t.name == name).and_then(|t| textures.get(&t.ptr)).cloned();
                        // The cloud offset (memory +0x188, copied to +0x4e8 and, halved, +0x4f8) and the octave
                        // phase (+0x1b8 -> +0x518) advance with time: wind speed × (1 + the time in 1/200 s
                        // steps). gdb at the low layer's texture call 0x5930e6 (workdata/domestages3.sh) on
                        // watertest (Sky_eWindSpeed 0.5, time 3.2633 s = step 653): c4e8 = c518 = 327.0000,
                        // c4f0 = 0; its record 304 holds 307.5 (the value when it was saved, step 614) and
                        // pendulum's 140.5 = 0.5 × 281 at its time 1.4 s. Scenes without the track have 0 in
                        // memory (syncrovelo, beautdesert2, oldcanyon). Only wind direction 0 is seen.
                        // Only a track that holds a key (252-byte record, the value again at 0xf4) advances:
                        // wetdune2 (speed 0.13, time 10.02 s) and torusballet (0.5) have key-less 200-byte
                        // tracks, and wetdune2's clouds match its reference with the offset at 0 (1.0000) and not
                        // with 260.65 (0.926).
                        // REBORN_NOWINDTIME keeps the offset at 0.
                        // What turns the wind on is sky flag 0x200, and it blows along the wind direction
                        // (record 840, degrees): workdata/skymem.sh on torusballet (flags 0x3c1312b9, speed 0.5,
                        // direction 317, 10.04 s): +0x188 / +0x190 = 734.6448, −685.0674 = 1004.5 × (cos, sin) 317°
                        // and +0x1b8 = 1004.5 = 0.5 × 2009; watertest (0x3e1103d3) 327, 0; pendulum (0x2f5) 140.5;
                        // wetdune2 (0x340000d9, speed 0.13, 10.02 s) 0, 0 like syncrovelo, beautdesert2 and
                        // oldcanyon, none of which has the bit. The file must also carry a Sky_eWindSpeed track:
                        // bouncingbal (0x3c0002d3, record speed 0.5, four sky tracks, none of them the wind's)
                        // matches its reference with no offset (1.0000) and not with one (0.954).
                        // REBORN_WINDKEYED restores the keyed-track test.
                        let wind_off = if crate::envflag::flag("REBORN_WINDKEYED") {
                            comp.objects()
                                .iter()
                                .find(|t| t.class == "Sky_eWindSpeed" && t.data.len() >= 0xfc)
                                .map(|t| f64::from_be_bytes(t.data[0xc0..0xc8].try_into().unwrap()))
                                .filter(|v| v.is_finite() && v.abs() < 1e4 && !crate::envflag::flag("REBORN_NOWINDTIME"))
                                .map_or(0.0, |speed| speed * (1.0 + (200.0 * now).round()))
                        } else {
                            let speed = r.f64(848);
                            // A wind track that holds a key (252-byte record) blows the clouds without the bit:
                            // the sky_m3 / sky_m9 tests (watertest with flag 0x200 cleared, its keyed track
                            // kept) render with watertest's wind in real (refs; 214 129 / 207 400 pixels off
                            // without it, 3 / 1 with), while wetdune2, calib1..14 and earth (key-less tracks, no
                            // bit) have none. The sun is not it: gdb at 0x5e7091 (real/sunp.sh) gives sky_m3's
                            // sun as ours, (-0.0194, 0.2510, 0.9678). REBORN_WINDBITONLY: the bit alone, as before.
                            let keyed = !crate::envflag::flag("REBORN_WINDBITONLY") && comp.objects().iter().any(|t| t.class == "Sky_eWindSpeed" && t.data.len() >= 0xfc);
                            if (r.u32(SKY_FLAGS) & 0x200 != 0 || keyed) && comp.objects().iter().any(|t| t.class == "Sky_eWindSpeed") && speed.is_finite() && speed.abs() < 1e4 && !crate::envflag::flag("REBORN_NOWINDTIME") {
                                speed * (1.0 + (200.0 * now).round())
                            } else {
                                0.0
                            }
                        };
                        let wind_dir = if crate::envflag::flag("REBORN_WINDKEYED") { 0.0 } else { r.f64(840).to_radians() };
                        if let Some(perm) = perm.as_ref() {
                            sky.exact_clouds = Some(crate::sky::ExactClouds {
                                high: find("high cloud texture"),
                                low: find("low cloud texture"),
                                perm: perm.clone(),
                                level: r.f64(SKY_LEVEL),
                                freq: r.f64(SKY_FREQUENCY),
                                // Bryce's in-memory wind (+0x188/+0x190, which the cloud layers add) is 0 in every
                                // scene probed (syncrovelo, beautdesert2, oldcanyon: gdb at 0x5913c0) although
                                // record 304 holds 1294 / 0.5 in the first two; where Bryce takes it from is not
                                // found yet. REBORN_RECORDWIND keeps reading 304/312.
                                // A file without any Sky_e track keeps the record's wind: citydesertdusklanding
                                // (workdata/skymem.sh) has +0x188 = 0.1953, +0x190 = 0.0488 = record 304 / 312.
                                // REBORN_NORECORDWIND leaves it at 0 there.
                                wind: if crate::envflag::flag("REBORN_RECORDWIND")
                                    || (!comp.objects().iter().any(|t| t.class.starts_with("Sky_e")) && !crate::envflag::flag("REBORN_NORECORDWIND"))
                                {
                                    (r.f64(304), r.f64(312))
                                } else {
                                    (wind_off * wind_dir.cos(), wind_off * wind_dir.sin())
                                },
                                cover: r.f64(SKY_COVER),
                                amp: r.f64(SKY_AMPLITUDE),
                                cloud_color: r.col(SKY_COLOR),
                                ambient: r.col(SKY_AMBIENT),
                                // Memory +0x510 (the cloud octave mix) equals record 856 in the probed scenes (0.8 in
                                // syncrovelo and beautdesert2, 0 in oldcanyon); +0x518 is 0 where that matters.
                                // Files without any Sky_e track have 0 there although record 856 holds 0.2 or 0.8
                                // (workdata/skymem.sh at the dome's entry: discogateway, duck (record 0.2),
                                // sulfurplanet, citydesertdusklanding (record 0.8): +0x1b0 = +0x510 = 0). Files
                                // with some sky tracks but no Sky_eWindTurb keep the record's value (syncrovelo,
                                // beautdesert2: 0.8 in memory). REBORN_OCT856 reads the record regardless.
                                eye: (0.0, 0.0),
                                oct: (if crate::envflag::flag("REBORN_OCT344") {
                                    r.f64(344)
                                } else if comp.objects().iter().any(|t| t.class.starts_with("Sky_e")) || crate::envflag::flag("REBORN_OCT856") {
                                    r.f64(856)
                                } else {
                                    0.0
                                }, if wind_off != 0.0 { wind_off } else { r.f64(352) }),
                            });
                        }
                    }
                    // Exact cloud layer (flag 0x10): level + 24.414 high, frequency · 0.00256, wind · 0.5.
                    if flags & 0x10 != 0 && mode != SkyMode::AtmosphereOff && !crate::envflag::flag("REBORN_NOCLOUDS") {
                        let name = std::env::var("REBORN_CLOUDTEX").unwrap_or_else(|_| "high cloud texture".into());
                        let tex = raw.iter().find(|t| t.class == "C3dTexture" && t.name == name).and_then(|t| textures.get(&t.ptr));
                        if let (Some(tex), Some(perm)) = (tex, perm.as_ref()) {
                            sky.bryce_clouds = Some(crate::sky::BryceClouds {
                                tex: tex.clone(),
                                perm: perm.clone(),
                                height: r.f64(SKY_LEVEL) + 24.4140625,
                                scale: r.f64(SKY_FREQUENCY) * 0.00256 * std::env::var("REBORN_CLOUDK").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0),
                                wind: (r.f64(304) * 0.5, r.f64(312) * 0.5),
                                cover: r.f64(SKY_COVER),
                                amp: r.f64(SKY_AMPLITUDE),
                                color: r.col(SKY_COLOR),
                            });
                            sky.cloud_cover = 0.0;
                        }
                    }
                    // Sky dome colour: the "base colour" at 368 (randomspheres' lavender, earth's black).
                    // With the atmosphere off Bryce draws the 404 colour (black in every sample).
                    let sky_color = if crate::envflag::flag("REBORN_SKYOLD") {
                        if mode == SkyMode::Custom { r.col(SKY_COLOR) } else { r.col(SKY_DEFAULT_COLOR) }
                    } else if mode == SkyMode::AtmosphereOff {
                        r.col(SKY_DEFAULT_COLOR)
                    } else {
                        r.col(368)
                    };
                    notes.push(format!("sky mode {mode:?}, flags {flags:#x}, link sun {link_sun}"));
                    sky.bryce = Some(crate::sky::BryceDome {
                        mode,
                        sky_color,
                        horizon_color: r.col(SKY_HORIZON),
                        haze_amount: haze,
                        cloud_color: r.col(SKY_CIRRUS),
                        flags,
                        scale: { let v = r.f64(0x110) as f32; if v.is_finite() && v > 0.0 && v < 1e6 { v } else { 9.765_625 } },
                        sizes: {
                            let g = |o: usize, d: f32| { let v = r.f64(o) as f32; if v.is_finite() && v.abs() < 1e4 { v } else { d } };
                            [g(0x2c8, 1.0), g(0x2d0, 4.0), g(0x2e8, 1.0), g(0x2f0, 5.0), g(0x2f8, 2.5)]
                        },
                        // Star field: seed, star count, comet count (memory sky +0x318/+0x31c/+0x320,
                        // read by the set-up 0x590598..0x5905b3 into the generator 0x58e250).
                        // Haze/fog sun-tint weights (memory +0x428 / +0x430; beautdesert2 0.61 / 0.42).
                        tint_k: { let g = |o: usize| { let v = r.f64(o) as f32; if v.is_finite() && v.abs() < 10.0 { v } else { 0.0 } }; (g(0x2d8), g(0x2e0)) },
                        phase: [680, 688, 696, 704].map(|p| { let v = r.f64(p) as f32; if v.is_finite() { v } else { 0.0 } }),
                        bow: [768, 776, 784, 792, 800, 808, 824].map(|p| { let v = r.f64(p) as f32; if v.is_finite() { v } else { 0.0 } }),
                        stars: if o.data.len() >= 0x36c { (r.u32(0x360), r.u32(0x364), r.u32(0x368)) } else { (0, 0, 0) },
                    });
                    notes.push(format!(
                        "sky: colour {:.2} horizon {:.2} haze {:.2} {:.2} fog {:.3}@{:.2}",
                        r.col(SKY_COLOR), r.col(SKY_HORIZON), haze, sky.haze_color, r.f64(SKY_FOG), sky.fog_height
                    ));
                }
            }
            // Hidden objects: word 0x110 = 0x00000001 (no boolean role); every such object also has 0x20 in
            // word 0x10c. technocity's sphere in front of the camera is absent from Bryce's render, and so
            // is animatecameracompleted's blanket (0x10c = 0x60, 0x110 = 1: its reference shows bare sand
            // where the blanket of animatecamera, 0x40 / 0, lies); the other such spheres are out of view.
            c if PLACED.contains(&c)
                && o.data.len() >= 0x114
                && record_endian(&o.data).is_some_and(|le| {
                    let r = Rec { d: &o.data, le };
                    r.u32(0x110) & 0x19 == 0x01 && r.u32(0x10c) & 0x20 != 0 && r.u32(0x10c) & 0xf7ff_ff00 == 0
                })
                && !crate::envflag::flag("REBORN_SHOWHIDDEN")
                && crate::envflag::flag("REBORN_WIRE_NOHIDDEN") =>
            {
                // Hidden spheres are usually tracking targets: keep their centres.
                if let Some(le) = record_endian(&o.data).filter(|_| o.data.len() >= 0x1dc) {
                    let r = Rec { d: &o.data, le };
                    let (m, t) = r.placement();
                    centres.insert(o.ptr, groups.to_world(o.ptr, m, t).1);
                }
                *skipped.entry(format!("{c} (hidden)")).or_default() += 1;
            }
            c if PLACED.contains(&c) && unlisted(o) => {
                *skipped.entry(format!("{c} (deleted, not in the scene's lists)")).or_default() += 1;
            }
            c if PLACED.contains(&c) => {
                let Some(le) = record_endian(&o.data) else { continue };
                if o.data.len() < 0x1dc {
                    continue;
                }
                let r = Rec { d: &o.data, le };
                let (m2, t2) = (r.mat3(0x17c), r.vec3(0x1c4));
                // A symmetrical lattice: a height field with the word at 0x2e4 set (the original
                // sets object +0xb38 = 1 for the Create palette's lattice, 0x41a3dd, and saves it
                // there: real/ns_sym, "Lattice 1"). Its first matrix is diag(1 / 64.01, 1 / 65535,
                // 1 / 64.01) for a 128 grid and its box +-64.01, +-65535.01: columns -64..64 give
                // -1..1 and heights 0..65535 give 0..1 (the wire routine 0x554970 takes 32767.5
                // off a terrain's heights and nothing off a lattice's, 0x554a23), so the shape is
                // twice a terrain's box, as the 2-unit primitives are. Before, it was read as a
                // plain terrain. REBORN_NOLATTICE: so again.
                let lattice = c == "C3dHeightField" && o.data.len() >= 900 && matches!(o.data[0x2e4..0x2e8], [1, 0, 0, 0] | [0, 0, 0, 1]) && !crate::envflag::flag("REBORN_NOLATTICE");
                let (m, t) = if lattice {
                    (m2 * 2.0, t2)
                } else if c == "C3dHeightField" {
                    if crate::envflag::flag("REBORN_HFMIRROR") && m2.determinant() < 0.0 {
                        (Mat3::from_cols(m2.x_axis, -m2.y_axis, m2.z_axis), t2)
                    } else {
                        (m2, t2)
                    }
                } else if c == "C3dTriMeshType2" {
                    // Mesh vertices are stored in object space directly.
                    let (m1, t1) = (r.mat3(0x11c), r.vec3(0x164));
                    (m2 * m1, m2 * t1 + t2)
                } else {
                    let (m1, t1) = (r.mat3(0x11c), r.vec3(0x164));
                    // Primitives are defined in a 2-unit cube [-1, 1]^3 (our shapes use [-0.5, 0.5]).
                    // k = 2 confirmed: discorock's sphere (scale 3.08 at y 3.08) rests on the floor in
                    // Bryce, and the reference-similarity total over 54 scenes rises from 6.4 to 8.35.
                    let k = std::env::var("REBORN_PRIMK").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(2.0);
                    (m2 * m1 * k, m2 * t1 + t2)
                };
                if crate::envflag::flag("REBORN_DUMPREC") {
                    eprintln!("rec {} {c} ptr {:#x} parent {:?}
   m1 {:?}
   t1 {:?}
   m2 {:?}
   t2 {:?}", o.name, o.ptr, groups.parent.get(&o.ptr), r.dmat3(0x11c).to_cols_array(), r.dvec3(0x164).to_array(), r.dmat3(0x17c).to_cols_array(), r.dvec3(0x1c4).to_array());
                }
                // Grouped objects are stored relative to their enclosing groups.
                let (mg, mut tg) = groups.to_world(o.ptr, m, t);
                // A square light made a solid keeps its light box (the record matrix: half the primitive's).
                if all_light_pts && square_solids.contains(&o.ptr) {
                    let p = square_light_points(mg * 0.5, tg);
                    light_fit.extend(p.iter().copied());
                    cone_pts.push((o.ptr, p));
                }
                // An object linked to a path sits on the path at its PathT parameter: Bryce's
                // render-time sphere in bouncingbal is the path point to 4e-5 (its own t2 does not
                // enter; whether the path also turns it is untested).
                if let (Some(nodes), Some(&s), false) = (groups.parent.get(&o.ptr).and_then(|p| path_nodes.get(p)), path_s.get(&o.ptr), RIDERS_BY_RECORD.with(|c| c.get())) {
                    tg = path_eval(nodes, s);
                    notes.push(format!("{} on a path at {:.3} (s {s:.4})", o.name, tg));
                }
                let grouped = (mg - m).abs_diff_eq(Mat3::ZERO, 1e-6) == false || (tg - t).length() > 1e-6;
                let group = grouped.then(|| groups.to_world(o.ptr, Mat3::IDENTITY, Vec3::ZERO)).filter(|(g, _)| g.determinant().abs() > crate::scene::tiny_det());
                let save = (!grouped || group.is_some()).then(|| {
                    let tr = obj_tracks.get(&o.id).cloned().unwrap_or([None, None, None]);
                    let (m1, t1, k) = match c {
                        "C3dHeightField" => (Mat3::IDENTITY, Vec3::ZERO, if lattice { 2.0 } else { 1.0 }),
                        "C3dTriMeshType2" => (r.mat3(0x11c), r.vec3(0x164), 1.0),
                        _ => (r.mat3(0x11c), r.vec3(0x164), std::env::var("REBORN_PRIMK").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(2.0)),
                    };
                    {
                        let [p, q, sc] = tr;
                        let material = material_id(o.id).and_then(|mid| mat_saves.get(&mid).cloned());
                        SaveInfo { record: comp.block_range(o.id).map_or(0, |r| r.0), block: o.id, le, m1, t1, k, position: p, orient: q, scale: sc, shear: shear_tracks.get(&o.id).cloned(), material, group, loaded: None }
                    }
                });
                let (m, t) = (mg, tg);
                if std::env::var("REBORN_SKIPOBJ").is_ok_and(|v| v.split(',').any(|n| n == o.name || n == c)) {
                    continue;
                }
                if crate::envflag::flag("REBORN_DUMP") {
                    eprintln!("{:<20} {:<16} {:#x} t {:>7.2?} rows {:>6.2?}", o.name, c, o.ptr, t.to_array(), [m.x_axis.to_array(), m.y_axis.to_array(), m.z_axis.to_array()]);
                }
                let shape = match c {
                    "C3dSphere" => Shape::Sphere { center: Vec3::ZERO, radius: 0.5 },
                    "C3dCube" | "C3dSlab" => {
                        // Bryce's cube spans ±0.5 of its in-memory matrix, which is half the record's
                        // rows: ±0.25 of the record rows (technocity's centre ray, caught at the
                        // tracer under gdb, meets cube 68 at local x = +0.5 of its memory matrix).
                        let d = if c == "C3dCube" { 0.25 } else { 0.5 };
                        let h = std::env::var("REBORN_CUBEH").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(d);
                        if c == "C3dSlab" && !crate::envflag::flag("REBORN_FINITESLAB") {
                            // Bryce's slab is infinite across x/z (its "infinite slab"): renderanimate's
                            // Water Slab 3 (memory matrix diag(0.4, 0.0879, 0.4) at the origin) is hit at
                            // x = −1.95, z = −6.23 on its top face y = 0.0879 (gdb at 0x5e4865).
                            { let e = crate::scene::slab_extent(); Shape::Cube { min: Vec3::new(-e, -h, -e), max: Vec3::new(e, h, e) } }
                        } else {
                            Shape::Cube { min: Vec3::splat(-h), max: Vec3::splat(h) }
                        }
                    }
                    "C3dCylinder" => Shape::Cylinder,
                    "C3dCone" => Shape::Cone,
                    // A pyramid spans what a cube does, +-0.25 of its record rows: the original's
                    // new one has the first matrix 2 x identity and is 2 x 2 x 2 with its centre
                    // at y = 1 (real/ns_pyr; base corners at +-1, apex at 2: real/pyr_segA).
                    // Before, pyramids in files were left out. REBORN_NOPYRAMID: left out.
                    "C3dPyramid" if crate::envflag::flag("REBORN_NOPYRAMID") => continue,
                    "C3dPyramid" => Shape::Mesh(std::sync::Arc::new(crate::mesh::pyramid(0.25))),
                    "C3dTorusType" => {
                        // Tube and ring radii at 0x284/0x28c (they sum to 4 in every sample). Times 0.5
                        // so that, with the 2-unit cube scale above, the outer radius is 4 object units.
                        let (a, b) = (r.f64(0x284) as f32, r.f64(0x28c) as f32);
                        let k = std::env::var("REBORN_TORUSK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5f32);
                        Shape::Torus { ring: b * k, tube: a * k }
                    }
                    "C3dPlane" => Shape::Plane { y: 0.0 },
                    // 2D faces: a square / disc in the local y = 0 plane (size not yet checked in Bryce).
                    "C3dSquare" if !crate::envflag::flag("REBORN_NOSQUARE") => Shape::Square,
                    // The original's 2D disk is class "C3dCircle" (its save of the duck with a new
                    // one, real/ns_hdk, ns_vdk; root-list tag 'circ'). Ours looked for a
                    // "C3dDisk", which no file has, so the original's disks were left out.
                    // REBORN_NOCIRCLE: left out, as before.
                    "C3dCircle" if crate::envflag::flag("REBORN_NOCIRCLE") => continue,
                    "C3dDisk" | "C3dCircle" if !crate::envflag::flag("REBORN_NOSQUARE") => Shape::Disk,
                    "C3dSquare" | "C3dDisk" | "C3dCircle" => continue,
                    "C3dTriMeshType2" => {
                        let Some(mut mesh) = trimesh(&r) else {
                            *skipped.entry("C3dTriMeshType2 (bad layout)".into()).or_default() += 1;
                            continue;
                        };
                        mesh.sheet = r.u32(0x110) & 0x200_0000 == 0;
                        Shape::Mesh(std::sync::Arc::new(mesh))
                    }
                    _ => {
                        let Some(field) = heightfield(&r) else {
                            *skipped.entry("C3dHeightField (unknown grid)".into()).or_default() += 1;
                            continue;
                        };
                        {
                            let mut ts = if lattice {
                                // Half the first matrix's reach: x, z columns 0..side at M1 x
                                // (side / 2) about the middle, heights 0..65535 at M1 y x 65535 up
                                // from the middle, in the +-0.5 box that the factor 2 above doubles.
                                let side = field.res as f32;
                                let m1 = r.mat3(0x11c);
                                let ok = |v: f32| if v.is_finite() && v > 1e-6 { v } else { 1.0 };
                                let (kx, ky, kz) = (ok(m1.x_axis.x * side * 0.5), ok(m1.y_axis.y * 65535.0), ok(m1.z_axis.z * side * 0.5));
                                let mut ts = TerrainShape::new(field, Vec3::new(-0.5 * kx, 0.0, -0.5 * kz), Vec3::new(kx, 0.5 * ky, kz));
                                ts.mirror = true;
                                ts
                            } else {
                                TerrainShape::new(field, Vec3::splat(-0.5), Vec3::ONE)
                            };
                            let (lo, hi) = (r.f64(720), r.f64(728));
                            if lo.is_finite() && hi.is_finite() && lo < hi && (-0.01..=1.0).contains(&lo) && (0.0..=1.01).contains(&hi) {
                                ts.clip = (lo as f32, hi as f32);
                            }
                            // Closed sides and "Smooth" (0x559130, sub-record words 0x84 to 0x8c).
                            if !crate::envflag::flag("REBORN_TERR_OPEN") {
                                (ts.faces, ts.made, ts.flat) = ((r.u32(0x304) & 0x3f) as u8, (r.u32(0x308) & 0x3f) as u8, r.u32(0x30c) != 0);
                            }
                            // The gradient "Keep Gradient" left it (real/ufa).
                            if let Some((Some(g), s)) = GRADIENTS.with(|m| m.borrow().get(&o.id).copied()) {
                                ts.gradient = Some(std::sync::Arc::new((g, s)));
                            }
                            Shape::Terrain(ts)
                        }
                    }
                };
                let Some(mut x) = Xform::from_world(m, t) else { continue };
                // The record's doubles, where the placement above is just their rounding (a primitive
                // outside any group, off any path): see Xform::hi.
                if c != "C3dHeightField" && (c != "C3dTriMeshType2" || !crate::envflag::flag("REBORN_MESH32")) {
                    // Meshes are placed without the factor 2 (their vertices are in the record's own units).
                    let k = if c == "C3dTriMeshType2" { 1.0 } else { std::env::var("REBORN_PRIMK").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(2.0) };
                    let (m1, t1, m2, t2) = (r.dmat3(0x11c), r.dvec3(0x164), r.dmat3(0x17c), r.dvec3(0x1c4));
                    let (md, td) = groups.to_world64(o.ptr, m2 * m1 * k, m2 * t1 + t2);
                    if md.as_mat3().abs_diff_eq(m, 1e-5) && td.as_vec3().abs_diff_eq(t, 1e-5) && md.determinant().abs() > crate::scene::tiny_det() as f64 {
                        x.hi = Some((md.inverse(), td));
                    }
                }
                let (blo, bhi) = texture_box(&shape);
                if c != "C3dPlane" {
                    for a in [blo.x, bhi.x] {
                        for b in [blo.y, bhi.y] {
                            for e in [blo.z, bhi.z] {
                                let p = m * Vec3::new(a, b, e) + t;
                                lo = lo.min(p);
                                hi = hi.max(p);
                            }
                        }
                    }
                }
                // A light whose material is a beam (0x400 without 0x100) has its lit volume built with the
                // light itself, below (for a cone light the cone continued past its base); its body is that
                // one volume, not a second one inside it. gdb, lightcompleted's Render to Disk pixel (430, 97)
                // (workdata/disktreep.sh, diskvol.sh): the camera ray enters the spotlight's cone at
                // (-0.64875370, 2.96758292, 1.27326318), leaves at (-2.63471010, 3.95409867, 2.23127513),
                // and one depth-1 march covers it, 29 samples 0.0833 apart, result (0.1102, 0.1198, 0.2158).
                // With the body as a second object ours marched 1.75 of it, stopped at the body's base and
                // marched the rest one ray level deeper at twice the step: (0.1071, 0.1154, 0.2036).
                // REBORN_BEAMBODY keeps the second object.
                if PLACED.contains(&c) && body_ptrs.contains(&o.ptr) && !crate::envflag::flag("REBORN_BEAMBODY") && !crate::envflag::flag("REBORN_NOLIGHTBEAMS") {
                    if material_for(o.id).is_some_and(|bm| bm.flags & 0x400 != 0 && bm.flags & 0x100 == 0) {
                        continue;
                    }
                }
                let material = match material_for(o.id) {
                    Some(bm) => {
                        matched += 1;
                        let mut mat = bm.to_material(&textures, perm.as_ref(), &picts);
                        use crate::material::ParamShape as P;
                        let ps = match c {
                            "C3dSphere" => P::Sphere,
                            "C3dCube" => P::Cube,
                            "C3dCylinder" => P::Cylinder,
                            "C3dCone" => P::Cone,
                            "C3dPlane" | "C3dDisc" => P::Plane,
                            _ => P::Other,
                        };
                        crate::material::PLACE64.with(|c| c.set(x.hi));
                        mat.place_textures(m, t, blo, bhi, ps);
                        crate::material::PLACE64.with(|c| c.set(None));
                        if crate::envflag::flag("REBORN_MATDEBUG") {
                            let md = |p: Option<u32>| p.and_then(|p| textures.get(&p)).map(|t| (t.mapping.mode, t.supported(), t.colour_known()));
                            eprintln!("{} ({c}): diff {:?} amb {:?} trans {:?} bump {:?} t={} a={} d={} refl={}", o.name, md(bm.diffuse_tex), md(bm.ambient_tex), md(bm.trans_tex), md(bm.bump_tex), bm.transparency, bm.ambience, bm.diffusion, bm.reflection);
                        }
                        if crate::envflag::flag("REBORN_TEXDEBUG") {
                            eprintln!("material of {}: flags {:#x} transparency {} trans pict {:?} diffuse pict {:?} vals {:?}", o.name, bm.flags, bm.transparency, bm.trans_pict, bm.diffuse_pict, bm.val_picts);
                        }
                        if crate::envflag::flag("REBORN_TEXDEBUG") && (bm.diffuse_pict.is_some() || bm.ambient_pict.is_some()) {
                            eprintln!("picture material on {} ({c}): diffuse {:?} ambient {:?} trans {}", o.name, bm.diffuse_pict, bm.ambient_pict, bm.transparency);
                        }
                        // Terrains without a decoded texture fall back to altitude colouring.
                        let textured = matches!(mat.texture, crate::material::Texture::Bryce { .. } | crate::material::Texture::Picture { .. });
                        // An untextured terrain renders with its own plain material in Bryce: in terrain1
                        // (material flags 0) the tracer never reaches the material call 0x5e4bc0 (gdb, no
                        // hits) and the reference terrain is the flat grey of its colour. The invented
                        // altitude colouring is kept only behind REBORN_MOUNTAIN.
                        if c == "C3dHeightField" && !textured && crate::envflag::flag("REBORN_MOUNTAIN") {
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
                // Boolean role (word 0x110) within the enclosing group.
                let role = {
                    let b = [o.data[0x110], o.data[0x111], o.data[0x112], o.data[0x113]];
                    let f = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
                    use crate::scene::Role::*;
                    if f & 0x10 != 0 { Some(Negative) } else if f & 0x20 != 0 { Some(Intersect) } else if f & 0x08 != 0 { Some(Positive) } else { None }
                };
                let csg = role.map(|r| (groups.parent.get(&o.ptr).copied().unwrap_or(0), r));
                let mut material = material;
                material.cut_owner_positive = {
                    let b = [o.data[0x110], o.data[0x111], o.data[0x112], o.data[0x113]];
                    (if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) & 0x80 != 0
                };
                centres.insert(o.ptr, x.origin);
                centres64.insert(o.ptr, x.hi.map_or(x.origin.as_dvec3(), |h| h.1));
                let mut ob = Object { csg, name: o.name.clone(), shape, material, xform: Some(x), light_box: square_solids.contains(&o.ptr), unrendered: false, wire: family_colour(&o.data, le) };
                // Hidden (the rule above): kept for the wireframe only, which still draws it.
                // REBORN_WIRE_NOHIDDEN drops it altogether, as before.
                let hidden = {
                    let r = Rec { d: &o.data, le };
                    // The tick sets that bit alone: real duck's Mesh 2 saved Hidden has 0x10c = 0x41 and
                    // 0x110 = 1, 3 with Locked (real/au1, au4). REBORN_HIDDEN_BIT20: with 0x20, as before.
                    r.u32(0x110) & 0x19 == 0x01 && (!crate::envflag::flag("REBORN_HIDDEN_BIT20") || (r.u32(0x10c) & 0x20 != 0 && r.u32(0x10c) & 0xf7ff_ff00 == 0))
                } && !crate::envflag::flag("REBORN_SHOWHIDDEN");
                ob.unrendered = hidden;
                if hidden && crate::envflag::flag("REBORN_HIDDEN_WIREONLY") {
                    *skipped.entry(format!("{c} (hidden)")).or_default() += 1;
                    wire_only_ptrs.push(o.ptr);
                    wire_only.push(ob);
                    continue;
                }
                // A light's body (see the 0x200 rule above) renders, but the wireframe shows the light.
                if body_ptrs.contains(&o.ptr) && matches!(o.class.as_str(), "C3dCone" | "C3dSphere" | "C3dCube" | "C3dPyramid") {
                    body_item.insert(o.ptr, objects.len());
                    light_volumes.push(objects.len());
                }
                // A moved origin (t1 at 0x164 not zero): real draws a line from the object's centre to
                // its origin, the record's position t2 (0x1c4) in the parents' frame, as the first
                // segment of its wire (arrangingobjectscompleted's Beach Ball, t1 (1.63, -1.54, 4.91):
                // 2081 segments where Sphere 1 has 2080, the first local (0, 0, 0) .. t1; on screen
                // from the ball's centre to (239.8, 280.0) of the view, t2's place).
                // REBORN_WIRE_NOORIGINLINE: none.
                if o.data.len() >= 0x1dc && !crate::envflag::flag("REBORN_WIRE_NOORIGINLINE") {
                    let r = Rec { d: &o.data, le: record_le(&o.class, &o.data) };
                    let t1 = r.vec3(0x164);
                    if t1.is_finite() && t1.length() > 1e-4 {
                        let (_, p) = groups.to_world(o.ptr, Mat3::IDENTITY, r.vec3(0x1c4));
                        if p.is_finite() {
                            origin_lines.push((objects.len(), p));
                        }
                    }
                }
                object_ptrs.push(o.ptr);
                objects.push(ob);
                sources.push(save);
            }
            "C3dSphereLight" | "C3dConeLight" | "C3dCubeLight" | "C3dPyramidLight" | "C3dParallelLight" if o.data.len() >= 664 && !unlisted(o) => {
                if let Some(le) = record_endian(&o.data) {
                    let r = Rec { d: &o.data, le };
                    let (m2, t2) = (r.mat3(0x17c), r.vec3(0x1c4));
                    let t1 = r.vec3(0x164);
                    let (mw, centre) = groups.to_world(o.ptr, m2 * r.mat3(0x11c), m2 * t1 + t2);
                    // Spotlights shine from the apex of their cone (local +Y end) down the axis.
                    // Bryce's parallel light is C3dCubeLight (see scene::LightKind): parallel rays down its
                    // local -Y, in a square column (Light::column).
                    let par = o.class == "C3dParallelLight" || (o.class == "C3dCubeLight" && crate::scene::parallel_columns());
                    let spot = !par && o.class != "C3dSphereLight" && mw.determinant().abs() > 1e-9;
                    // A square spotlight's apex is (0, 0.5, 0) in its record frame, the top of its
                    // pyramid (see `pyramid_light_points`), where a cone light's is (0, 1, 0) in a
                    // frame half the size. Real duck saved with a new square spotlight (real/sq_s:
                    // twice the identity at (0, 3.25, 0)) and opened in ours: the small preview 56
                    // pixels off the original's with the light a whole unit up the matrix, at
                    // y 5.25. REBORN_PYRAPEX1: (0, 1, 0), as before.
                    let apex0 = if o.class == "C3dPyramidLight" && !crate::envflag::flag("REBORN_PYRAPEX1") { 0.5 } else { 1.0 };
                    let apex: f32 = std::env::var("REBORN_SPOTAPEX").ok().and_then(|v| v.parse().ok()).unwrap_or(apex0);
                    let pos = if spot { centre + mw * Vec3::new(0.0, apex, 0.0) } else { centre };
                    centres.insert(o.ptr, centre);
                    let cone = spot.then(|| (mw.inverse(), o.class == "C3dCubeLight" || o.class == "C3dPyramidLight"));
                    let box_pts = match o.class.as_str() {
                        "C3dConeLight" => Some(cone_light_points(mw, centre)),
                        "C3dSphereLight" if all_light_pts => Some(sphere_light_points(mw, centre)),
                        "C3dCubeLight" if all_light_pts => Some(square_light_points(mw, centre)),
                        "C3dPyramidLight" if all_light_pts => Some(pyramid_light_points(mw, centre)),
                        _ => None,
                    };
                    if let Some(p) = &box_pts {
                        cone_pts.push((o.ptr, p.clone()));
                    }
                    let mut color = r.col(644);
                    // The light's own material tints it when that material has flag 0x40 (Bryce's
                    // light routine 0x59cf60 multiplies by the material's colour at the point).
                    // With a texture on that material the colour varies over the lit points: gdb in the beam
                    // march's light call (0x5ea777, workdata/beamlight.sh) on lightcompleted's spotlight:
                    // lc (0.357, 0.439, 0.714), (0.671, 0.808, 0.937), (0.776, 0.867, 0.957) at three
                    // samples. REBORN_NOLIGHTTEX keeps the constant.
                    let mut light_mat = None;
                    if !crate::envflag::flag("REBORN_NOLIGHTMAT") {
                        // Without flag 0x40 the light colour is simply multiplied by the material's diffuse colour
                        // (mem +0x178: 0x59d32a for sphere lights, 0x53a0f3.. for cone lights). gdb
                        // (workdata/lightprobe.sh) on technocity's street lamps (flags 0x108, light and material
                        // colour both (1, 0.706, 0.329)): lc (1.0000, 0.4983, 0.1085), the square.
                        // REBORN_LIGHTMAT40 keeps the old rule (flag 0x40 only).
                        if let Some(m) = material_for(o.id).filter(|m| m.flags & 0x40 != 0 || !crate::envflag::flag("REBORN_LIGHTMAT40")) {
                            let mut mat = m.to_material(&textures, perm.as_ref(), &picts);
                            let textured = m.flags & 0x40 != 0 && (!matches!(mat.texture, crate::material::Texture::Solid(_)) || mat.colour_mix.is_some());
                            if textured && !crate::envflag::flag("REBORN_NOLIGHTTEX") {
                                let mwk = mw * 2.0;
                                let kind = match o.class.as_str() {
                                    "C3dSphereLight" => crate::scene::LightKind::Radial,
                                    "C3dConeLight" => crate::scene::LightKind::Spot,
                                    _ => crate::scene::LightKind::Parallel,
                                };
                                mat.place_textures(mwk, centre, Vec3::splat(-0.5), Vec3::splat(0.5), kind.param_shape());
                                light_mat = Some(std::sync::Arc::new(mat));
                            } else {
                                color *= m.diffuse_c;
                            }
                        }
                    }
                    let intensity = r.f64(656) as f32;
                    // A light at intensity 0 is still drawn in the wireframe and picked as an object: real
                    // citydesertdusklanding's Square Light 6 (intensity 0, word 0x110 = 8) hands the line
                    // drawer 0x5e1490 its three visible edges between the boolean pads and the sphere lights
                    // (real/rascity, segments 65788..65790). It adds nothing to a render (`Light::dark`).
                    // REBORN_NODARKLIGHT: left out, as before.
                    let dark_ok = !crate::envflag::flag("REBORN_NODARKLIGHT");
                    if pos.is_finite() && intensity.is_finite() && (intensity > 0.0 || (dark_ok && intensity == 0.0)) && intensity < 1000.0 {
                        // Parallel lights shine down their local −Y axis everywhere, with no falloff.
                        let parallel = par.then(|| (mw * Vec3::NEG_Y).normalize_or_zero()).filter(|d| *d != Vec3::ZERO);
                        let flags = r.u32(0x110);
                        if crate::envflag::flag("REBORN_LIGHTDEBUG") { eprintln!("light words 10c {:#x} 110 {:#x} family {:?}", r.u32(0x10c), r.u32(0x110), family_colour(&o.data, le)); eprintln!("light record flags {flags:#x} class {} len {} f64@656.. {:?}", o.class, o.data.len(), (0..8).filter(|k| 656 + 8 * k + 8 <= o.data.len()).map(|k| r.f64(656 + 8 * k)).collect::<Vec<_>>()); }
                        let vismask: u32 = std::env::var("REBORN_VISMASK").ok().and_then(|v| u32::from_str_radix(&v, 16).ok()).unwrap_or(0x8000_0000);
                        // Bit 0x80000000 is the squared-falloff flag (light loop 0x5e2680), not a visibility
                        // flag; the fitted glow keyed to it is now opt-in (REBORN_GLOW). Bryce draws light
                        // beams as the 0x400 volume march (vlx 0.809/20.5 -> 0.995/0.5 without the glow).
                        let visible = (flags & vismask != 0 && crate::envflag::flag("REBORN_GLOW"))
                            .then(|| (mw * Vec3::X).length().max((mw * Vec3::Y).length()).max((mw * Vec3::Z).length()));
                        // Bryce lights fall off linearly with distance (fitted on 16 scenes with light objects:
                        // discorock's lights 6.8 units up still pool on the floor).
                        // Falloff from the object flags (Bryce's light loop 0x5e2680, memory 0x87c = record
                        // 0x110): 0x400 none, 0x80000000 1/(d+1)², otherwise 1/(d+1).
                        let falloff = std::env::var("REBORN_FALLOFF").ok().and_then(|v| v.parse().ok()).unwrap_or(
                            if crate::envflag::flag("REBORN_OLDFALL") { 1u8 } else if flags & 0x400 != 0 { 0 } else if flags & 0x8000_0000 != 0 { 4 } else { 3 });
                        if spot {
                            spot_frames.push((lights.len(), o.ptr, centre, mw, apex));
                        }
                        // Cone softness exponent (memory 0xb60 = record 836, the cone light's own tail).
                        let softness = if o.class == "C3dConeLight" && o.data.len() >= 844 && !crate::envflag::flag("REBORN_OLDBEAM") {
                            let v = r.f64(836) as f32;
                            if v.is_finite() && (0.0..100.0).contains(&v) { v } else { 0.0 }
                        } else { 0.0 };
                        // Bryce lights a cone from the object's centre and shapes the beam from the apex.
                        // A square spotlight likewise: real duck with a new one (real/sq_s s1) lights
                        // the same 28 pixels of the small preview as ours with the beam from the apex,
                        // each about a fifth brighter than ours lit from the apex and as bright as
                        // ours lit from the centre (1 / (d + 1) at 3.25 and 4.25 units: 0.81).
                        // REBORN_PYR_APEXPOS: lit from the apex, as before.
                        let pyr_centre = o.class == "C3dPyramidLight" && !crate::envflag::flag("REBORN_PYR_APEXPOS");
                        let centre_pos = spot && (o.class == "C3dConeLight" || pyr_centre) && !crate::envflag::flag("REBORN_SPOTAPEXPOS") && !crate::envflag::flag("REBORN_OLDBEAM");
                        let (position, apex_w) = if centre_pos { (centre, Some(pos)) } else { (pos, None) };
                        // Light objects whose material has flag 0x400 are light-scattering volumes the tracer
                        // marches (0x5e9f20, >2000 calls in movingsmoker and pendulum). movingsmoker shows no
                        // beam because its sun (flag 0x100, colour black) zeroes the colour product (gdb,
                        // workdata/beamlight.sh). REBORN_NOLIGHTBEAMS skips them.
                        // Square ones too (real/na6 s13, na7 s13). REBORN_NOSQUAREBEAM: none, as before.
                        let square_beam = (o.class == "C3dPyramidLight" || o.class == "C3dCubeLight") && !crate::envflag::flag("REBORN_NOSQUAREBEAM");
                        let beam_obj = (o.class == "C3dSphereLight" || o.class == "C3dConeLight" || square_beam)
                            .then(|| material_for(o.id)).flatten()
                            .filter(|bm| bm.flags & 0x400 != 0 && bm.flags & 0x100 == 0 && !crate::envflag::flag("REBORN_NOLIGHTBEAMS"))
                            // Only while the light shows itself: its material keeps the flags when the look
                            // is switched off again (real/nb6 s17, na3's save). REBORN_BEAMS_UNSHOWN: always, as before.
                            .filter(|_| flags & 0x200 != 0 || crate::envflag::flag("REBORN_BEAMS_UNSHOWN"))
                            .and_then(|bm| {
                                // A square light's record is its whole cube, a round one's half its size.
                                let mwk = if square_beam { mw } else { mw * 2.0 };
                                if crate::envflag::flag("REBORN_LIGHTDEBUG") {
                                    eprintln!("beam volume {} centre {centre:.3} axes {:.3} {:.3} {:.3}", o.name, (mwk * Vec3::X).length(), (mwk * Vec3::Y).length(), (mwk * Vec3::Z).length());
                                }
                                let x = crate::scene::Xform::from_world(mwk, centre)?;
                                // It ends with the light's own shape unless that is Infinite (0x53bc62,
                                // 0x546450, 0x58d9f8; real/na5 to na7 s13). REBORN_BEAMS_ENDLESS: never, as before.
                                let endless = flags & 0x2000 != 0 || crate::envflag::flag("REBORN_BEAMS_ENDLESS");
                                let mut mat = bm.to_material(&textures, perm.as_ref(), &picts);
                                let (shape, ps) = if o.class == "C3dCubeLight" {
                                    (Shape::Cube { min: Vec3::new(-0.5, if endless { -200.0 } else { -0.5 }, -0.5), max: Vec3::splat(0.5) }, crate::material::ParamShape::Cube)
                                } else if o.class == "C3dPyramidLight" {
                                    (Shape::Mesh(std::sync::Arc::new(crate::mesh::pyramid(0.25))), crate::material::ParamShape::Other)
                                } else if o.class == "C3dSphereLight" {
                                    (Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, crate::material::ParamShape::Sphere)
                                } else {
                                    (Shape::Cone, crate::material::ParamShape::Cone)
                                };
                                mat.place_textures(mwk, centre, Vec3::splat(-0.5), Vec3::splat(0.5), ps);
                                // A cone light's lit volume is its cone continued past the base: gdb ray tree in
                                // lightcompleted, the camera ray enters the volume at (0.065, 2.441, −0.137) =
                                // light-local (2.08, −3.53, 0.90), radius 2.27 = (1 − y)/2. Built as the same cone
                                // scaled 64× about its apex; `unit` keeps the march in Bryce's local units.
                                // REBORN_SHORTBEAM keeps the object's own cone.
                                let x = if (o.class == "C3dConeLight" || o.class == "C3dPyramidLight") && endless && !crate::envflag::flag("REBORN_SHORTBEAM") {
                                    // Long enough for the march's own limit of 200 local units from the ray's
                                    // start (0x62ca88; opacity fades from 100 on): gdb, lightcompleted pixel
                                    // (549, 134) (workdata/diskvol.sh, vsamples.sh): the ray reflected off the
                                    // lantern glass down the beam takes 511 samples, to 74.8 from its start.
                                    // At 64x the cone ended 128 units from the apex and ours stopped at 133.
                                    // REBORN_BEAMLEN=<factor> (64 was the old one).
                                    let sc = std::env::var("REBORN_BEAMLEN").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(128.0);
                                    let apex_w = centre + mwk * Vec3::new(0.0, 0.5, 0.0);
                                    let big = mwk * sc;
                                    if let Some(v) = mat.volume.as_mut().and_then(|v| v.exact.as_mut()) {
                                        v.unit = sc;
                                    }
                                    crate::scene::Xform::from_world(big, apex_w - big * Vec3::new(0.0, 0.5, 0.0))?
                                } else {
                                    x
                                };
                                Some(Object { csg: None, name: o.name.clone(), shape, material: mat, xform: Some(x), light_box: false, unrendered: false, wire: None })
                            });
                        let visible = if beam_obj.is_some() { None } else { visible };
                        let beam_item = beam_obj.is_some().then_some(objects.len());
                        if let Some(ob) = beam_obj {
                            light_volumes.push(objects.len());
                            object_ptrs.push(o.ptr);
                            objects.push(ob);
                            sources.push(None);
                        }
                        // The light loop takes a light only with bit 0x100 of its flag word (0x5e2874..0x5e288a: `and ecx,
                        // 0x100; je next`) and skips its shadow ray with bit 0x800 (0x5e2b25). citydesertdusklanding's
                        // dome lights (0x908) light the buildings under the domes: Bryce's pixel (416, 352) is
                        // (51, 112, 34) where ours, shadowed, was (36, 14, 7). REBORN_LIGHTOFFLIT / REBORN_LIGHT800SHADOW
                        // keep the old behaviour.
                        // A switched-off light is still drawn and picked (see `dark_ok` above): it stays a
                        // light, `off`, and adds nothing to a render. REBORN_NODARKLIGHT: left out, as before.
                        let off = flags & 0x100 == 0 && !crate::envflag::flag("REBORN_LIGHTOFFLIT");
                        if off {
                            notes.push(format!("light {} is switched off (flags {flags:#x})", o.name));
                        }
                        if (off || intensity == 0.0) && !dark_ok {
                            // Still a light object to Fit in View: real citydesertdusklanding's fit loop
                            // takes Square Light 6 (flags 0x8, rows 64) with box y -51 .. 45 (fitprobe7.sh).
                            light_fit.extend(box_pts.into_iter().flatten());
                            continue;
                        }
                        if selected_bit(&o.data) == Some(true) {
                            selected_lights.push(lights.len());
                        }
                        // At 836 and 840 (memory 0xb64, 0xb68; real/na7's save). REBORN_EDGE840: four
                        // bytes on, as before.
                        let edge_at = if crate::envflag::flag("REBORN_EDGE840") { [840, 844] } else { [836, 840] };
                        let no_shadow = flags & 0x800 != 0 && !crate::envflag::flag("REBORN_LIGHT800SHADOW");
                        if let Some(v) = beam_item {
                            light_slots.push((lights.len(), v));
                        }
                        light_ptrs.push(o.ptr);
                        light_order.push(objects.len());
                        light_blocks.push(o.id);
                        light_mats.push(material_for(o.id).and_then(|bm| bm.to_material(&textures, perm.as_ref(), &picts).rec.map(|r| (*r).clone())));
                        light_tracks.push(obj_tracks.get(&o.id).cloned().unwrap_or([None, None, None]));
                        lights.push(crate::scene::Light { moved: None, relit: false, name: o.name.clone(), off, no_shadow, position, color, intensity, cone, parallel, softness, falloff, gel: None, visible, apex: apex_w, mat: light_mat, mat_frame: (mw, centre), wire: family_colour(&o.data, le),
                            // Every light is drawn: gdb at 0x5d322b on real statue (segprobe.sh) has both of
                            // its cone lights (words 0x110 0x1104) add their 13 segments in the visible pass.
                            // They had looked hidden because they were placed at the path camera's stale
                            // record position, off the view (see `Groups::on_path`). REBORN_WIRE_LIGHTHIDE4
                            // hides lights with bit 4 of word 0x110, the old rule.
                            wire_hidden: r.u32(0x110) & 0x4 != 0 && crate::envflag::flag("REBORN_WIRE_LIGHTHIDE4"),
                            kind: match o.class.as_str() { "C3dSphereLight" => crate::scene::LightKind::Radial, "C3dCubeLight" => crate::scene::LightKind::Parallel, "C3dPyramidLight" => crate::scene::LightKind::SquareSpot, _ => crate::scene::LightKind::Spot },
                            edge: if (o.class == "C3dCubeLight" || o.class == "C3dPyramidLight" && !crate::envflag::flag("REBORN_SQBEAM_HARD")) && o.data.len() >= 848 { edge_at.map(|o| r.f32(o)).map(|v| if v.is_finite() && (0.0..100.0).contains(&v) { v } else { 0.0 }) } else { [0.0; 2] } });
                    } else {
                        // A light without a usable intensity is still a light object to Fit in View
                        // (citydesertdusklanding's Square Light 6, intensity 0; real fitprobe7.sh counts its box).
                        light_fit.extend(box_pts.into_iter().flatten());
                    }
                }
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
        if let Some(r) = &mut sky.raw {
            r.extent = extent;
        }
    } else {
        sky.haze_density = 0.15 / extent;
    }
    sky.cloud_height = extent * 3.0;
    sky.cloud_scale = extent * 6.0;

    // Several "perspective" records exist (live view + stored views). REBORN_CAM picks one for testing.
    // A live perspective camera still at Bryce's factory pose means the document was saved in
    // Director's view: the first director record is what renders.
    // Heuristic (the stored view mode is not decoded yet): a live camera below the ground plane
    // means the document was saved in Director's view (camerascenecompleted).
    let factory = |c: &BrCamera| (c.pos - Vec3::new(-10.0, 3.0, 10.0)).length() < 1e-3 || c.pos.y < 0.0;
    // The same bit is on the "top" camera of a file saved in the Top view (real/cmtv, cmtp), with
    // the camera's off. REBORN_NOSIDEVIEW: that opens as Director's View, as before.
    let side_ptrs: [Option<u32>; 6] = ["top", "right", "front", "left", "back", "bottom"].map(|n| raw.iter().find(|o| o.class == "C3dBaseCamera" && o.data.len() >= 0x30c && o.name == n).map(|o| o.ptr));
    let saved_side = side_ptrs.iter().position(|p| {
        let Some(o) = p.and_then(|p| raw.iter().find(|o| o.ptr == p && o.class == "C3dBaseCamera")) else { return false };
        let b: [u8; 4] = o.data[0x10c..0x110].try_into().unwrap();
        (if best_endian(&o.data, camera_score) { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) & 0x2000_0000 != 0
    }).filter(|_| persp_flags.is_some_and(|f| f & 0x2000_0000 == 0) && !crate::envflag::flag("REBORN_NOSIDEVIEW"));
    let director_view = saved_side.is_none() && persp_flags.is_some_and(|f| f & 0x2000_0000 == 0) && !crate::envflag::flag("REBORN_NOVIEWFLAG");
    if director_view && !directors.is_empty() {
        notes.push("document saved in Director's view".into());
    }
    // The view flag decides when the live perspective record has one; the factory-pose
    // heuristic is only a fallback.
    let by_heuristic = persp_flags.is_none() && cams.first().map_or(true, factory);
    let in_director = (director_view || by_heuristic) && !directors.is_empty() || std::env::var("REBORN_CAMNAME").is_ok_and(|n| n == "director");
    // The other view's camera (View ▸ Director's View / Camera View switch between them).
    let ndir = directors.len();
    let other_idx = if in_director { Some(ndir) } else { (ndir > 0).then_some(cams.len()) };
    if in_director {
        cams.splice(0..0, directors.drain(..));
    } else if let Some(d) = directors.drain(..).next() {
        cams.push(d);
    }
    let pick: usize = std::env::var("REBORN_CAM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    // The rendered camera is the first "director" record; "perspective" is a fallback.
    // Tracking links (Linking ▸ Track): C3dObjTrackList holds (tracker, target) pairs; a tracking
    // camera's stored orientation is ignored and it looks at the target's centre with world up.
    // Found by loading discorock in Bryce under a debugger: moving the camera turned its in-memory
    // view basis to keep Sphere 1 centred, and edits to its orientation fields changed nothing.
    let track_links: Vec<(u32, u32)> = raw.iter().filter(|o| o.class == "C3dObjTrackList").flat_map(|o| track_list(&o.data)).collect();
    let mut cams = cams;
    if !crate::envflag::flag("REBORN_NOTRACKLINK") {
        // Tracking objects: Bryce keeps their saved orientation on load (a moved cone in storm kept
        // its matrix in memory), so they are left as saved; REBORN_TRACKAXIS=±x/±y/±z re-aims them.
        let axis = std::env::var("REBORN_TRACKAXIS").unwrap_or_else(|_| "off".into());
        if axis != "off" {
            for (k, ptr) in object_ptrs.iter().enumerate() {
                let Some(t) = track_links.iter().find(|(a, _)| a == ptr).and_then(|(_, b)| centres.get(b)) else { continue };
                let Some(o) = objects.get_mut(k) else { continue };
                let Some(x) = o.xform else { continue };
                let mw = x.to_local.inverse();
                let d = (*t - x.origin).normalize_or_zero();
                if d == Vec3::ZERO {
                    continue;
                }
                let cols = [mw.x_axis, mw.y_axis, mw.z_axis];
                let lens = cols.map(|c| c.length());
                let (ai, sign) = match axis.as_str() {
                    "-y" => (1, -1.0),
                    "+z" => (2, 1.0),
                    "-z" => (2, -1.0),
                    "+x" => (0, 1.0),
                    _ => (1, 1.0),
                };
                // Rotate the whole frame by the shortest rotation taking the chosen axis onto d.
                let from = cols[ai].normalize_or_zero() * sign;
                let rot = glam::Quat::from_rotation_arc(from, d);
                let m = Mat3::from_quat(rot) * mw;
                let _ = lens;
                if let Some(nx) = crate::scene::Xform::from_world(m, x.origin) {
                    o.xform = Some(nx);
                }
            }
        }
        // A tracking spotlight turns its beam (local -Y) toward the target, keeping its size.
        // (Tracking spotlights are aimed below, once lights linked to cameras have moved.)
        // Motion paths: a camera attached to a C3dPath sits on the path at the current time
        // (statue: at time 0 Bryce's camera is exactly on the first node, at its 10 s current time
        // exactly on the last).
        let paths: HashMap<u32, Vec<Vec3>> = raw.iter().filter(|o| o.class == "C3dPath").filter_map(|o| {
            let le = record_le(&o.class, &o.data);
            let r = Rec { d: &o.data, le };
            let n = (o.data.len() >= 0x28c).then(|| r.u32(0x288) as usize)?;
            if !(2..=256).contains(&n) || 0x2bc + 0x64 * (n - 1) + 24 > o.data.len() {
                return None;
            }
            let (pm, pt) = r.placement();
            let (m, t) = groups.to_world(o.ptr, pm, pt);
            Some((o.ptr, (0..n).map(|k| m * r.vec3(0x2bc + 0x64 * k) + t).collect()))
        }).collect();
        let now = f64::from_bits(EVAL_TIME.load(std::sync::atomic::Ordering::Relaxed)) as f32;
        let duration = anim.map_or(0.0, |a| a[0]);
        // A camera linked to an object (eteggs: to a sphere) is placed by the parent's frame: Bryce's
        // memory after rendering holds parent position + parent basis * camera record, for both the
        // position and the axes.
        if !crate::envflag::flag("REBORN_NOCAMPARENT") {
            for c in &mut cams {
                if groups.parent.get(&c.ptr).is_some_and(|p| !paths.contains_key(p)) {
                    let (m, t) = groups.to_world(c.ptr, Mat3::IDENTITY, c.pos);
                    if m.determinant().abs() > 1e-9 && m != Mat3::IDENTITY || t != c.pos {
                        c.pos = t;
                        c.fwd = (m * c.fwd).normalize_or_zero();
                        c.up = (m * c.up).normalize_or_zero();
                        // The same in doubles: the parent's double frame on the record's double camera.
                        // gdb ray tree, eteggs's Render to Disk pixel (232, 284) (real/dtree_any.sh):
                        // Bryce's ray from (-3.5330198901, 2.4469446280, -8.0937071767) along
                        // (0.3093130377, -0.0916300636, 0.9465354595) misses Sphere 4 (an intersect
                        // member) and meets the egg at t 16.09; ours, through the f32 frame, started
                        // 1.8e-7 off, grazed the sphere and shaded it bright. REBORN_CAMPARENT32 keeps it.
                        if let Some(h) = c.hi.as_mut().filter(|_| !crate::envflag::flag("REBORN_CAMPARENT32")) {
                            let (m64, t64) = groups.to_world64(c.ptr, glam::DMat3::IDENTITY, h.pos);
                            h.pos = t64;
                            h.fwd = (m64 * h.fwd).normalize_or_zero();
                            h.up = (m64 * h.up).normalize_or_zero();
                        }
                        notes.push(format!("camera linked to an object, at {:.2} (parent frame {:.3?})", c.pos, m));
                    }
                }
            }
        }
        for c in &mut cams {
            if let (Some(nodes), Some(&s)) = (groups.parent.get(&c.ptr).and_then(|p| path_nodes.get(p)), path_s.get(&c.ptr)) {
                c.pos = path_eval(nodes, s);
                if RIDERS_BY_RECORD.with(|c| c.get()) {
                    let (m, t) = groups.to_world(c.ptr, c.rec.0, c.rec.1);
                    (c.pos, c.fwd, c.up, c.hi) = (t, m.z_axis.normalize_or_zero(), m.y_axis.normalize_or_zero(), None);
                }
                notes.push(format!("camera on a path at {:.2} (s {s:.4})", c.pos));
            } else if let Some(nodes) = groups.parent.get(&c.ptr).and_then(|p| paths.get(p)) {
                let u = if duration > 0.0 { (now / duration).clamp(0.0, 1.0) } else { 0.0 };
                c.pos = path_point(nodes, u);
                notes.push(format!("camera on a path at {:.2} (u {u:.2})", c.pos));
            }
        }
        for c in &mut cams {
            if let Some(t) = track_links.iter().find(|(a, _)| *a == c.ptr).and_then(|(_, b)| centres.get(b)) {
                let f = (*t - c.pos).normalize_or_zero();
                if f != Vec3::ZERO {
                    c.fwd = f;
                    c.up = Vec3::Y;
                    // The camera's doubles aimed the same way: from its double position at the target's
                    // double centre. gdb, drsaved's Render to Disk pixel (453, 256) (real/dtree_any.sh): Bryce's
                    // ray (0.21235931914720196, -0.37203390943300574, -0.9036007358359837) from
                    // (-11.32493489009361, 10.161413627495763, 14.495466885076208), the record's double
                    // position less 5e-6 / hy along the axis; ours, from the f32 aim, was 1e-7 off, and on
                    // Sphere 1 the two bump components' values (0.2954391 / 0.2954378 in Bryce) swapped
                    // order: a bright spike where Bryce is dark. REBORN_CAMTRACK32 drops the doubles as before.
                    let t64 = track_links.iter().find(|(a, _)| *a == c.ptr).and_then(|(_, b)| centres64.get(b)).copied();
                    if let (Some(h), Some(t64)) = (c.hi.as_mut(), t64.filter(|_| !crate::envflag::flag("REBORN_CAMTRACK32"))) {
                        let f64d = (t64 - h.pos).normalize_or_zero();
                        if f64d != glam::DVec3::ZERO {
                            h.fwd = f64d;
                            h.up = glam::DVec3::Y;
                        }
                    }
                    notes.push(format!("camera tracks an object at {:.2}", t));
                }
            }
        }
    }
    // Lights linked to a camera follow the camera as evaluated (path, tracking): carry each by the
    // change from the camera's saved frame to its evaluated frame.
    let frames_go = at.is_some() && !crate::envflag::flag("REBORN_CAMLIGHT_FRAMESTAY");
    for c in &cams {
        let (rm, rt) = c.rec;
        let rx = rm.x_axis.normalize_or_zero();
        let ry = rm.y_axis.normalize_or_zero();
        let rz = rm.z_axis.normalize_or_zero();
        let saved = Mat3::from_cols(rx, ry, rz);
        // Bryce's camera basis in memory: right = up x forward, then up = forward x right (statue).
        let ez = c.fwd.normalize_or_zero();
        let ex = c.up.cross(ez).normalize_or_zero();
        let ey = ez.cross(ex).normalize_or_zero();
        let eval = Mat3::from_cols(ex, ey, ez);
        if saved.determinant().abs() < 1e-6 || eval.determinant().abs() < 1e-6 || (c.pos - rt).length() < 1e-6 && (eval - saved).abs_diff_eq(Mat3::ZERO, 1e-6) {
            continue;
        }
        let delta = eval * saved.inverse();
        // A child's own placement is relative to the camera's evaluated frame (statue, read from
        // Bryce's memory after rendering at t=10: world = position + basis * child translation).
        let local = |ptr: u32| {
            raw.iter().find(|o| o.ptr == ptr && o.data.len() >= 0x1dc).and_then(|o| record_endian(&o.data).map(|le| Rec { d: &o.data, le }.placement()))
        };
        for &(k, ptr, centre, _mw, _apex) in &spot_frames {
            if groups.parent.get(&ptr) == Some(&c.ptr) {
                if let Some(l) = lights.get_mut(k) {
                    let nc = match local(ptr) {
                        Some((_, t)) if !crate::envflag::flag("REBORN_CAMCHILDDELTA") => c.pos + eval * t,
                        _ => c.pos + delta * (centre - rt),
                    };
                    l.position += nc - centre;
                    if let Some(a) = l.apex.as_mut() {
                        *a += nc - centre;
                    }
                    // Its record's frame goes along when the file is read at a time: statue's two
                    // spotlights, which hang on its camera, stood half a unit to a unit and a half
                    // off at 10 s, and a save after Select All wrote that into their keys where the
                    // original's changes nothing (real/ld2). REBORN_CAMLIGHT_FRAMESTAY: it stays.
                    if frames_go && l.mat_frame != (Mat3::IDENTITY, Vec3::ZERO) {
                        l.mat_frame.1 = nc;
                    }
                    centres.insert(ptr, nc);
                }
            }
        }
        for (k, ptr) in object_ptrs.iter().enumerate() {
            if groups.parent.get(ptr) == Some(&c.ptr) {
                if let Some(x) = objects[k].xform {
                    let (m, o) = match local(*ptr) {
                        Some((lm, lt)) if !crate::envflag::flag("REBORN_CAMCHILDDELTA") => (eval * lm, c.pos + eval * lt),
                        _ => (delta * x.to_local.inverse(), c.pos + delta * (x.origin - rt)),
                    };
                    objects[k].xform = crate::scene::Xform::from_world(m, o);
                }
            }
        }
    }
    // A tracking spotlight turns its beam (local -Y) toward the target, keeping its size.
    if !crate::envflag::flag("REBORN_NOTRACKLINK") && !crate::envflag::flag("REBORN_NOSPOTTRACK") {
        // At a time each turns from how its record has it, not from its own turn's keys: the
        // original's Spotlight 2 keeps its roll at 10 s (real/ld2: x axis (-0.232, 0.442, 0.866)).
        let tracks = |p: u32| track_links.iter().any(|(a, _)| *a == p);
        let by_rec: Vec<Mat3> = if frames_go && spot_frames.iter().any(|s| tracks(s.1)) {
            import_at_inner(comp.data.clone(), None, false).map(|i| i.scene.lights.iter().map(|l| crate::wire::light_record(l).0).collect()).unwrap_or_default()
        } else {
            Vec::new()
        };
        for &(k, ptr, centre0, mw, apex) in &spot_frames {
            let centre = centres.get(&ptr).copied().unwrap_or(centre0);
            let Some(t) = track_links.iter().find(|(a, _)| *a == ptr).and_then(|(_, b)| centres.get(b)) else { continue };
            let turned = by_rec.get(k).map(|m| Mat3::from_cols(m.x_axis.normalize_or_zero() * mw.x_axis.length(), m.y_axis.normalize_or_zero() * mw.y_axis.length(), m.z_axis.normalize_or_zero() * mw.z_axis.length()));
            let mw = turned.unwrap_or(mw);
            let d = (*t - centre).normalize_or_zero();
            if d == Vec3::ZERO {
                continue;
            }
            let (sx, sy, sz) = (mw.x_axis.length(), mw.y_axis.length(), mw.z_axis.length());
            let y = -d;
            let x0 = mw.x_axis.normalize_or_zero();
            // The shortest turn from there, as everything that tracks (`follow`).
            let x0 = match mw.y_axis.try_normalize().filter(|_| turned.is_some()) {
                Some(y0) => glam::Quat::from_rotation_arc(y0, y) * x0,
                None => x0,
            };
            let x = (x0 - y * x0.dot(y)).try_normalize().unwrap_or_else(|| y.any_orthonormal_vector());
            let z = x.cross(y);
            let m = Mat3::from_cols(x * sx, y * sy, z * sz);
            if let Some(l) = lights.get_mut(k) {
                l.position = centre + m * Vec3::new(0.0, apex, 0.0);
                if l.apex.is_some() {
                    l.apex = Some(l.position);
                    l.position = centre;
                }
                if let Some((_, square)) = l.cone {
                    l.cone = Some((m.inverse(), square));
                }
                if frames_go && l.mat_frame != (Mat3::IDENTITY, Vec3::ZERO) {
                    l.mat_frame = (m, centre);
                }
                notes.push(format!("spotlight at {:.2} (centre {:.2}, apex {:.2}) tracks an object at {:.2}", l.position, centre, apex, t));
            }
        }
    }
    // Camera view with a camera that tracks an object (Bryce 3D.exe 0x409410 greys the camera
    // controls then: the camera's track target at +0x870 is set).
    if let Some((sun, second)) = chip_sun {
        chips.push(("sun picker", vec![sun]));
        if let Some((mid, horizon)) = chip_custom {
            chips.push(("sky mode picker", vec![second, mid, horizon]));
        }
    }
    let sky_chips = chips;
    // The document's object and polygon counts (Bryce 3D.exe 0x42ac0a..0x42ade2): every listed
    // object but cameras, and the sum of each one's polygon count (vtable +0x180), groups excluded.
    let info = (!crate::envflag::flag("REBORN_NOINFO")).then(|| {
        let (mut n, mut polys) = (0u32, 0u64);
        // The sun sits outside the saved object lists but in Bryce's (oldcanyon: 10 terrains + sun = 11).
        for o in raw.iter().filter(|o| o.class == "C3dSunLight" || !unlisted(o)) {
            // A visible light's body (the cone or sphere added above for the render) is not one of
            // Bryce's objects: real calypso reads "46 objects" / "527041 polygons", its list (gdb at
            // 0x42acff, listcal/) holding the six cone lights once; with their bodies we said 52 / 527233.
            // REBORN_INFO_BODIES counts them.
            if body_ptrs.contains(&o.ptr) && !o.class.ends_with("Light") && !crate::envflag::flag("REBORN_INFO_BODIES") {
                continue;
            }
            let p: u64 = match o.class.as_str() {
                "C3dSphere" | "C3dTorusType" | "C3dSphereLight" => 256,
                "C3dCone" | "C3dCylinder" | "C3dConeLight" | "C3dCylinderLight" => 32,
                "C3dCube" | "C3dPyramid" | "C3dCubeLight" | "C3dPyramidLight" => 6,
                "C3dSlab" => 2,
                "C3dPlane" | "C3dSquare" | "C3dDisk" | "C3dCircle" | "C3dPath" => 1,
                "C3dSunLight" | "C3dGroupType" => 0,
                // 2·side² (0x551620: two triangles per grid cell, side from the grid image).
                "C3dHeightField" => record_endian(&o.data).and_then(|le| heightfield(&Rec { d: &o.data, le })).map_or(0, |f| 2 * (f.res as u64).pow(2)),
                // The mesh's own triangle count (0x5b8fb0: +0xc00).
                "C3dTriMeshType2" => record_endian(&o.data).and_then(|le| trimesh(&Rec { d: &o.data, le })).map_or(0, |m| m.tris.len() as u64),
                _ => continue,
            };
            n += 1;
            polys += p;
            if crate::envflag::flag("REBORN_INFODUMP") {
                eprintln!("info {} {:?} {p}", o.class, o.name);
            }
        }
        (n, polys)
    });
    let camera_tracks = !in_director && cams.get(pick).or(cams.first()).is_some_and(|c| track_links.iter().any(|(a, _)| *a == c.ptr));
    let build = |c: &BrCamera| -> Camera {
            let ok = |v: f32| v.is_finite() && v.abs() > 1e-3 && v.abs() < 100.0;
            let zoom = if ok(c.zoom.0) && ok(c.zoom.1) { c.zoom } else { (1.0, 1.0) };
            let zp: f32 = std::env::var("REBORN_ZOOMPOW").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
            let zoom = (zoom.0.powf(zp), zoom.1.powf(zp));
            let pan = if c.pan.0.is_finite() && c.pan.1.is_finite() && c.pan.0.abs() < 10.0 && c.pan.1.abs() < 10.0 { c.pan } else { (0.0, 0.0) };
            let mode = std::env::var("REBORN_PANZOOM").unwrap_or_else(|_| "1".into());
            let (zoom, pan) = if mode == "0" { ((1.0, 1.0), (0.0, 0.0)) } else { (zoom, pan) };
            let flip = |v: Vec3| if crate::envflag::flag("REBORN_CAMFLIP") { Vec3::new(-v.x, v.y, -v.z) } else { v };
            Camera {
                panorama: false,
                position: flip(c.pos),
                target: flip(c.pos + c.fwd),
                fov_deg: c.fov.to_degrees() * std::env::var("REBORN_FOVK").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0),
                fov_horizontal: std::env::var("REBORN_FOVV").is_err(),
                up: c.up.is_finite().then_some(c.up),
                zoom,
                pan,
                ortho: None,
                pivot: c.to_pivot.map(|p| c.pos + p),
                // Only where the pose above is just the rounding of the record's doubles (no link, path
                // or tracking moved the camera) and none of the framing overrides is in force.
                hi: c.hi.map(|mut h| {
                    // Zoom and pan as validated above; the record's doubles where they are the same numbers.
                    if (h.zoom.0 as f32, h.zoom.1 as f32) != zoom { h.zoom = (zoom.0 as f64, zoom.1 as f64); }
                    if (h.pan.0 as f32, h.pan.1 as f32) != pan { h.pan = (pan.0 as f64, pan.1 as f64); }
                    if crate::envflag::flag("REBORN_CAMDEBUG") {
                        eprintln!("camhi pos {:?} vs {:?} fwd {:?} vs {:?} up {:?} vs {:?} fov {} zoom {:?} pan {:?}", h.pos, c.pos, h.fwd, c.fwd, h.up, c.up, h.fov, h.zoom, h.pan);
                    }
                    h
                }).filter(|h| {
                    // The single camera's up may be the world's (a level-banked camera): compare the
                    // camera's own up that both give. City's camera, up (0, 1, 0) against the record's
                    // (0.2042, 0.9526, -0.2257), lost its doubles and drew every line 3e-4 px off the
                    // original's (real/rascity9, the line drawer's arguments to 9 digits).
                    // REBORN_CAMHI_UPSTRICT: the up vectors as stored, as before.
                    let own_up = |up: Vec3, fwd: Vec3| fwd.cross(up.cross(fwd)).normalize_or_zero();
                    let up_ok = if crate::envflag::flag("REBORN_CAMHI_UPSTRICT") { h.up.as_vec3().abs_diff_eq(c.up, 1e-5) } else { own_up(h.up.as_vec3(), c.fwd).abs_diff_eq(own_up(c.up, c.fwd), 1e-5) };
                    h.pos.as_vec3().abs_diff_eq(c.pos, 1e-5 * (1.0 + c.pos.length())) && h.fwd.as_vec3().abs_diff_eq(c.fwd, 1e-5) && up_ok
                        && ["REBORN_CAMFLIP", "REBORN_FOVK", "REBORN_FOVV", "REBORN_ZOOMPOW", "REBORN_PANZOOM"].iter().all(|k| std::env::var_os(k).is_none())
                }),
            }
    };
    let usable = |c: &&BrCamera| c.pos.is_finite() && c.fwd.is_finite();
    let other_camera = other_idx.and_then(|k| cams.get(k)).filter(usable).map(&build);
    let view_cameras: Vec<Option<Camera>> = ["top", "right", "front", "left", "back", "bottom"].iter().map(|n| {
        let o = raw.iter().find(|o| o.class == "C3dBaseCamera" && o.data.len() >= 0x30c && o.name == *n)?;
        let r = Rec { d: &o.data, le: best_endian(&o.data, camera_score) };
        let (_, t) = r.placement();
        let m = r.mat3(0x17c);
        let c = BrCamera { ptr: o.ptr, rec: (m, t), pos: t, fwd: m.z_axis.normalize(), up: m.y_axis.normalize(), fov: r.f64(0x2d4) as f32, zoom: (r.f64(0x2fc) as f32, r.f64(0x304) as f32), pan: (r.f64(0x2ec) as f32, r.f64(0x2f4) as f32), hi: None, to_pivot: None };
        // Its doubles go along, for the last digits of its lines (real/vgb, vgc). REBORN_SIDECAM32:
        // singles, as before.
        let c = BrCamera { hi: br_camera(o.ptr, &r).hi.filter(|_| !crate::envflag::flag("REBORN_SIDECAM32")), ..c };
        if crate::envflag::flag("REBORN_CAMDEBUG") {
            eprintln!("viewcam {n} at {:?} fwd {:?} up {:?} fov {} zoom {:?} pan {:?}", c.pos, c.fwd, c.up, c.fov, c.zoom, c.pan);
        }
        (c.pos.is_finite() && c.fwd.is_finite() && c.fov.is_finite() && c.fov > 1e-4).then(|| {
            let mut v = build(&c);
            // The pan is taken as it is, however large: spacestation's top view, -5 and -527 (an older
            // way of counting it), shows nothing at all in the original (real/op_spacestation s2, s4).
            // REBORN_SIDEPAN_SMALL: ten and more are none, as before.
            if c.pan.0.is_finite() && c.pan.1.is_finite() && !crate::envflag::flag("REBORN_SIDEPAN_SMALL") {
                v.pan = c.pan;
                if let (Some(h), Some(d)) = (v.hi.as_mut(), c.hi) {
                    h.pan = d.pan;
                }
            }
            v
        })
    }).collect();
    // The control palette's camera memories: the first camera of each name, held when its word
    // 0x110 has 0x80000 (0x424aa6..0x424b1e).
    let view_dots: Vec<Option<ViewDot>> = (0..8).map(|k| {
        let n = format!("dot{k}");
        let o = raw.iter().find(|o| o.class == "C3dBaseCamera" && o.data.len() >= 0x30c && o.name == n)?;
        let r = Rec { d: &o.data, le: best_endian(&o.data, camera_score) };
        let c = br_camera(o.ptr, &r);
        (r.u32(0x110) & 0x80000 != 0 && usable(&&c)).then(|| ViewDot { kind: 0, cam: build(&c), flags: r.u32(0x10c), checks: crate::camsave::checks_of(&o.data) })
    }).collect();
    let camera = match cams.get(pick).or(cams.first()) {
        Some(c) if usable(&c) => {
            notes.push(format!("camera {}/{} at {:.2}, looking {:.2}, up {:.2}, fov {:.1}°", pick, cams.len(), c.pos, c.fwd, c.up, c.fov.to_degrees()));
            build(c)
        }
        _ => {
            notes.push("no usable perspective camera; framing the scene".into());
            let c = (lo + hi) * 0.5;
            Camera::look(c + Vec3::new(0.0, extent * 0.3, -extent), c, 60.0)
        }
    };
    sky.link_clouds(camera.position);
    if let (true, Some(v)) = (link_sun, sun_vec) {
        // "Link Sun to View": the stored sun vector is in camera space (right, up, forward).
        let fwd = (camera.target - camera.position).normalize();
        let up0 = camera.up.unwrap_or(Vec3::Y);
        let right = up0.cross(fwd).normalize();
        let up = fwd.cross(right);
        let w = match std::env::var("REBORN_LINKSUN").as_deref() {
            Ok("world") => v,
            Ok("negz") => right * v.x + up * v.y - fwd * v.z,
            Ok("negx") => -right * v.x + up * v.y + fwd * v.z,
            Ok("negxz") => -right * v.x + up * v.y - fwd * v.z,
            Ok("yz") => right * v.x - up * v.z + fwd * v.y,
            Ok("negy") => right * v.x - up * v.y + fwd * v.z,
            Ok("yz2") => right * v.x + up * v.z - fwd * v.y,
            Ok("flat") => {
                // Camera frame without pitch: right / world up / level forward.
                let f = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
                let r = Vec3::Y.cross(f).normalize_or_zero();
                r * v.x + Vec3::Y * v.y + f * v.z
            }
            _ => right * v.x + up * v.y + fwd * v.z,
        };
        if w.is_finite() && w.length() > 0.1 {
            sky.sun_dir = w.normalize();
        }
    }
    match std::env::var("REBORN_SUNMIRROR").as_deref() {
        Ok("x") => sky.sun_dir.x = -sky.sun_dir.x,
        Ok("z") => sky.sun_dir.z = -sky.sun_dir.z,
        Ok("xunlinked") if !link_sun => sky.sun_dir.x = -sky.sun_dir.x,
        Ok("zunlinked") if !link_sun => sky.sun_dir.z = -sky.sun_dir.z,
        _ => {}
    }
    notes.push(format!("sun direction {:.2?} (elevation {:.1}°), colour {:.2?}, ambient {:.2?}", sky.sun_dir.to_array(), sky.sun_dir.y.clamp(-1.0, 1.0).asin().to_degrees(), sky.sun_color.to_array(), sky.ambient.to_array()));
    sky.day_sun_color = Some(sky.sun_color);
    if sky.resolve_night() {
        notes.push(format!("night: moon light from {:.2?}, colour {:.4?}", sky.sun_dir.to_array(), sky.sun_color.to_array()));
    }
    sky.resolve_fill();
    notes.push(format!("{} lights: {:?}", lights.len(), lights.iter().map(|l| (l.position.to_array().map(|v| (v * 100.0).round() / 100.0), l.intensity)).collect::<Vec<_>>()));
    notes.push(format!("{} objects imported, {} with their own material, {} posed from keyframes", objects.len(), matched, animated));
    let mut sk: Vec<_> = skipped.into_iter().collect();
    sk.sort();
    for (k, n) in sk {
        notes.push(format!("not yet supported: {k} ×{n}"));
    }
    // A group is a boolean solid only when something in it subtracts or intersects; terrains and
    // meshes have no inside test, so they stay ordinary objects (terrains are solid below their surface).
    {
        use crate::scene::{Role, Shape};
        // Booleans only act inside groups (ungrouped objects carry the bits but Bryce ignores them
        // in renders). An ungrouped object keeps its role as group 0, which the renderer leaves
        // alone, for the wireframe: real duck with its skull's word 0x110 set to 0x10 draws the
        // skull dotted (real/duckneg s0), as after the n key. REBORN_FILEROLE_DROP: dropped.
        let drop_ungrouped = crate::envflag::flag("REBORN_FILEROLE_DROP");
        for o in &mut objects {
            // Meshes keep their role: they have no inside, but the group's other members clip them
            // (thelight's lightning mesh is grouped with an intersect sphere and ends at it in Bryce's
            // render). REBORN_NOMESHCSG drops the role as before.
            let no_inside = (matches!(o.shape, Shape::Mesh(_)) && crate::envflag::flag("REBORN_NOMESHCSG")) || (matches!(o.shape, Shape::Terrain(_)) && crate::envflag::flag("REBORN_NOTERRCSG"));
            if no_inside || (drop_ungrouped && o.csg.is_some_and(|(g, _)| g == 0)) {
                o.csg = None;
            }
        }
        // A group whose members are all positive is still a boolean union: syncrovelo's glass sphere and
        // the ten cones inside it (all 0x10000048) — Bryce's rays entering the sphere report the group
        // as the hit object and land on the sphere's far side, never on a cone (gdb at 0x5e4865,
        // workdata/orighit.sh). REBORN_NOPOSUNION restores "boolean only with a negative/intersect member".
        let union_ok = !crate::envflag::flag("REBORN_NOPOSUNION");
        let active: Vec<u32> = objects.iter().filter_map(|o: &Object| o.csg.filter(|(_, r)| union_ok || *r != Role::Positive).map(|(g, _)| g)).collect();
        for o in &mut objects {
            if o.csg.is_some_and(|(g, _)| !active.contains(&g)) {
                o.csg = None;
            }
        }
        // A group with the boolean-member bit (word 0x110: 0x10000000) and a role is a member of the group
        // that holds it: its solid joins that group's boolean. citydesertdusklanding: the building groups
        // (0x10020048) inside each dome group lie inside the dome sphere, and Bryce's ray through the dome
        // at pixel (416, 352) goes on to the ground at (10.624, 0.031, 25.389) (workdata/raytree2.sh, probe
        // pixel (130, 110)) where ours met a building at (9.257, 1.669, 27.606): the union has no inner
        // faces. REBORN_NONESTEDCSG keeps nested groups as separate solids.
        if !crate::envflag::flag("REBORN_NONESTEDCSG") {
            for o in raw.iter().filter(|o| o.class == "C3dGroupType" && o.data.len() >= 0x114) {
                let f = Rec { d: &o.data, le: record_le(&o.class, &o.data) }.u32(0x110);
                use crate::scene::Role::*;
                let role = if f & 0x10 != 0 {
                    Negative
                } else if f & 0x20 != 0 {
                    Intersect
                } else if f & 0x08 != 0 {
                    Positive
                } else {
                    continue;
                };
                if f & 0x1000_0000 == 0 || !active.contains(&o.ptr) {
                    continue;
                }
                if let Some(&parent) = groups.parent.get(&o.ptr).filter(|p| **p != 0 && **p != o.ptr) {
                    csg_sub.push((o.ptr, parent, role));
                }
            }
        }
    }
    // Atmosphere Off: the sun no longer lights surfaces; only light objects do (lavalake, statue).
    // The sun lights surfaces when its flags have 0x100, whatever the sky mode: heirspinner (Atmosphere
    // Off, sun flags 0x400501) gets the sun at I = 1.1255 in Bryce's light loop (gdb at 0x5e28b9), while
    // statue's sun (0x400) is off. REBORN_OFFSUNMODE restores "no sun with the atmosphere off".
    let flag_rule = !crate::envflag::flag("REBORN_OFFSUNMODE");
    if flag_rule && sun_on == Some(false) {
        sky.sun_color = Vec3::ZERO;
    }
    sky.sun_in_loop = sun_on != Some(false);
    if !crate::envflag::flag("REBORN_OFFSUN") && sky.bryce.is_some_and(|b| b.mode == crate::sky::SkyMode::AtmosphereOff) {
        if !flag_rule {
            sky.sun_color = Vec3::ZERO;
        }
        // Surfaces get the full ambient light: heirspinner's red spheres show exactly the material's
        // ambience (0.0706 = 18/255 in the unlit channels of Bryce's render). The earlier fitted 0.5
        // is available as REBORN_OFFAMB=0.5.
        sky.surface_ambient = std::env::var("REBORN_OFFAMB").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    }
    for (s, o) in sources.iter_mut().zip(&objects) {
        if let (Some(s), Some(x)) = (s.as_mut(), &o.xform) {
            s.loaded = Some((x.to_local, x.origin));
        }
    }
    if crate::envflag::flag("REBORN_LIGHTDEBUG") {
        for (i, l) in lights.iter().enumerate() {
            if let Ok(v) = std::env::var("REBORN_BEAMPROBE") {
                let c: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
                let p = Vec3::new(c[0], c[1], c[2]);
                eprintln!("probe light {i}: beam {:.3} apex {:?}", l.beam_at(p, (p - l.position).normalize()), l.apex);
            }
            eprintln!("light {i}: pos {:.2} col {:.2} int {:.2} soft {:.2} falloff {} cone {:?} vis {:?}", l.position, l.color, l.intensity, l.softness, l.falloff, l.cone.map(|(m, _)| m.inverse()), l.visible);
        }
    }
    let lights = match std::env::var("REBORN_ONLYLIGHT").ok().and_then(|s| s.parse::<usize>().ok()) {
        Some(k) => lights.into_iter().enumerate().filter(|(i, _)| *i == k).map(|(_, l)| l).collect(),
        None => lights,
    };
    // Selector-2 channel mixes (0x561a4f): q = hit y / [arg 3 + 0x20], and arg 3 is the bounding box of the
    // whole scene, not the object's. gdb (workdata/altmixprobe.sh), storm grid pixel (334, 228): q = 0.179962
    // for the hit (2.9868, 0.4161, −10.9931) on a cone whose own top is 0.483; the box is (−4, −1, −29.6431)
    // .. (17.1486, 2.3121, 4): the 441 cones' tight bounds are (0.4516, −0.39, −29.6446) .. (17.1517, 2.319,
    // −2.0512) with our poses, the rest is the water plane's box. REBORN_OBJMIXTOP keeps each object's own top.
    let mut objects = objects;
    if !crate::envflag::flag("REBORN_OBJMIXTOP") {
        let mut top = f32::NEG_INFINITY;
        for o in &objects {
            use crate::scene::Shape;
            let t = match (&o.xform, &o.shape) {
                (_, Shape::Plane { .. }) => continue,
                (None, Shape::Sphere { center, radius }) => center.y + radius,
                (None, Shape::Cube { max, .. }) => max.y,
                (None, _) => continue,
                (Some(x), shape) => {
                    // A cone light's lit volume counts with the light's own cone, not our long stand-in for
                    // the cone continued past its base. gdb at the material call on lightcompleted's dunes
                    // (workdata/chanspec.sh, FILT near (-3.29, 1.05, 0.05)): the ambient colour is A + w (B -
                    // A) with w = 0.057 at three points of height 1.056 (A, B the two textures' colours there,
                    // equal to ours), i.e. (y / 4.42)^2; with the stand-in in the box ours had a top of 144
                    // and w = 0.00005. REBORN_BEAMTOP keeps the stand-in's top.
                    let unit = o.material.volume.as_ref().and_then(|v| v.exact).filter(|e| e.beam && e.unit > 1.0 && !crate::envflag::flag("REBORN_BEAMTOP")).map(|e| e.unit);
                    let (mw, origin) = match unit {
                        Some(u) => {
                            let big = x.to_local.inverse();
                            let small = big * (1.0 / u);
                            (small, x.origin + big * Vec3::new(0.0, 0.5, 0.0) - small * Vec3::new(0.0, 0.5, 0.0))
                        }
                        None => (x.to_local.inverse(), x.origin),
                    };
                    // Support of the local shape along the world's up: g = row y of the world matrix.
                    let g = mw.row(1);
                    let s = match shape {
                        Shape::Sphere { center, radius } => g.dot(*center) + radius * g.length(),
                        Shape::Cube { min, max } => (g * *min).max(g * *max).element_sum(),
                        Shape::Cylinder => 0.5 * g.y.abs() + 0.5 * g.x.hypot(g.z),
                        Shape::Cone => (0.5 * g.y).max(-0.5 * g.y + 0.5 * g.x.hypot(g.z)),
                        _ => 0.5 * (g.x.abs() + g.y.abs() + g.z.abs()),
                    };
                    origin.y + s
                }
            };
            top = top.max(t);
        }
        if top.is_finite() {
            for o in &mut objects {
                o.material.set_scene_top(top);
            }
        }
    }
    let sky_pal = {
        let rec = |c: &str| raw.iter().find(|o| o.class == c);
        rec("C3dBaseSky").zip(rec("C3dSunLight")).and_then(|(s, u)| crate::skyrec::Pal::of(&s.data, &u.data))
    };
    let sky_widgets = widget_sky.filter(|_| crate::skywidgets::enabled()).map(|(level, amp, freq)| {
        let (sun_vector, sun_color) = widget_sun.unwrap_or(([0.0, 1.0, 0.0], [1.0; 3]));
        crate::skywidgets::SkyWidgetInputs {
            level,
            amp,
            freq,
            cloud_tex: raw.iter().find(|t| t.class == "C3dTexture" && t.name == "high cloud texture").and_then(|t| textures.get(&t.ptr)).cloned(),
            perm: perm.clone(),
            sun_vector,
            sun_color,
        }
    });
    // Groups show their bounding box in the wireframe view, in the group's family colour, selected
    // or not (real captures: the umbrella group of arrangingobjectscompleted, the box around
    // lighttut's lighthouse, thelight's grey boxes). The box bounds the members in the group's own
    // orientation; each member counts as its unit cube, a cube or mesh as its own extent (real
    // lighttut: 0.918 of our box pixels lie within a pixel of a real-only line, 0.694 with every
    // member's tight outline bounds, REBORN_GROUPBOX_TIGHT). REBORN_WIRE_NOGROUPBOX: none.
    let mut group_boxes = 0;
    // Only group records group: an object linked to another is picked by itself.
    // REBORN_CHAIN_LINKS: whatever something hangs on counted as its group, as before.
    let group_ptrs: std::collections::HashSet<u32> = raw.iter().filter(|o| o.class == "C3dGroupType").map(|o| o.ptr).collect();
    let in_chain = |g: u32| group_ptrs.contains(&g) || crate::envflag::flag("REBORN_CHAIN_LINKS");
    // What hangs on a member of a group is no member: real heirspinner's Group 1, clicked, counts
    // 2560 polygons, its ten spheres; those on them stay grey and go along once (real/hx1).
    // REBORN_CHAIN_HANGING: they belong to it too, as before.
    let hanging = crate::envflag::flag("REBORN_CHAIN_HANGING");
    let ends = |g: u32| !hanging && !in_chain(g);
    let mut group_ticks: Vec<bool> = Vec::new();
    let mut box_tops: Vec<u32> = Vec::new();
    let mut box_chains: Vec<Vec<u32>> = Vec::new();
    let mut box_ptrs: Vec<u32> = Vec::new();
    if !crate::envflag::flag("REBORN_WIRE_NOGROUPBOX") {
        let mut boxes = Vec::new();
        // Bryce's group box (0x54fb70): the union of its direct children's boxes taken in the
        // group's own frame (a child group's own box placed by its frame, 0x5500d0), then 1% of
        // its size added on every side (0.01 at 0x628f10), so each level of nesting grows it.
        // gdb on arrangingobjectscompleted ($TEMP/ui/real/fitprobe4.sh): Group 4's box is Group
        // 3's grown by 1.020 on each axis, Group 1's the cones' by 1.019-1.020.
        // REBORN_GROUPBOX_FLAT: every member at once, unpadded, as before.
        let nested = !crate::envflag::flag("REBORN_GROUPBOX_FLAT");
        // A path in a group counts by the box its record keeps (+0x28c, +0x2a4), as when it is
        // selected; one without such a box by the points of its curve (real/rd4 s2).
        // REBORN_GROUPBOX_NOPATHS: not at all, as before.
        let mut cone_pts = cone_pts.clone();
        if !crate::envflag::flag("REBORN_GROUPBOX_NOPATHS") {
            cone_pts.extend(path_nodes.iter().filter(|(_, n)| !n.is_empty()).map(|(p, nodes)| {
                if let Some(o) = raw.iter().find(|o| o.ptr == *p) {
                    let r = Rec { d: &o.data, le: record_le(&o.class, &o.data) };
                    let (pm, pt) = r.placement();
                    let (m, t) = groups.to_world(o.ptr, pm, pt);
                    let (lo, hi) = (r.vec3(0x28c), r.vec3(0x2a4));
                    if lo.x <= hi.x && lo.is_finite() && hi.is_finite() {
                        return (*p, (0..8).map(|c| m * Vec3::new(if c & 1 == 0 { lo.x } else { hi.x }, if c & 2 == 0 { lo.y } else { hi.y }, if c & 4 == 0 { lo.z } else { hi.z }) + t).collect());
                    }
                }
                let steps = path_steps(nodes.len());
                (*p, (0..=steps).map(|k| path_eval(nodes, (nodes.len() - 1) as f64 * k as f64 / steps as f64)).collect())
            }));
        }
        let mesh_boxes: HashMap<u32, (Vec3, Vec3)> = if crate::envflag::flag("REBORN_GROUPBOX_MESHVERTS") { HashMap::new() } else { raw.iter().filter_map(|o| Some((o.ptr, mesh_record_box(o)?))).collect() };
        let gframes: HashMap<u32, (Mat3, Vec3)> = raw
            .iter()
            .filter(|o| o.class == "C3dGroupType" && o.data.len() >= 0x1e4 && !unlisted(o))
            .map(|o| {
                let (m, t) = Rec { d: &o.data, le: record_le(&o.class, &o.data) }.placement();
                (o.ptr, groups.to_world(o.ptr, m, t))
            })
            .filter(|(_, (m, t))| m.is_finite() && t.is_finite() && m.determinant().abs() >= crate::scene::tiny_det())
            .collect();
        // REBORN_GROUPBOX_NOORIGIN: the origin handle shown makes no difference, as before.
        let origin_groups: std::collections::HashSet<u32> = raw
            .iter()
            .filter(|o| o.class == "C3dGroupType" && o.data.len() >= 0x1e4 && !crate::envflag::flag("REBORN_GROUPBOX_NOORIGIN"))
            .filter(|o| {
                let b: [u8; 4] = o.data[0x10c..0x110].try_into().unwrap();
                (if record_le(&o.class, &o.data) { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) & 0x1000 != 0
            })
            .map(|o| o.ptr)
            .collect();
        // A member whose word 0x110 has 4 set is left out of the box (0x54fc6e, object +0x87c):
        // wetdune2's sphere, far behind the box round its light (real/op_wetdune2 s6, s8).
        // REBORN_GROUPBOX_ALL: counted, as before.
        let mut counted = groups.parent.clone();
        if !crate::envflag::flag("REBORN_GROUPBOX_ALL") {
            for o in raw.iter().filter(|o| o.class != "C3dGroupType" && placed_word(&o.data, 0x110).is_some_and(|w| w & 4 != 0)) {
                counted.remove(&o.ptr);
            }
        }
        // A camera in a group counts by its body's points (vtable 0x627c30 +0x188, 0x530f20):
        // wetdune2's, whose box reaches a unit to its right (real/op_wetdune2 s6).
        // REBORN_GROUPBOX_NOCAMERA: not at all, as before.
        let mut cone_pts = cone_pts;
        if !crate::envflag::flag("REBORN_GROUPBOX_NOCAMERA") {
            for c in cams.iter().filter(|c| groups.parent.get(&c.ptr).is_some_and(|g| gframes.contains_key(g))) {
                let cam = build(c);
                cone_pts.push((c.ptr, crate::wire::camera_body(&cam, 640, 480).into_iter().flat_map(|(a, b)| [a, b]).collect()));
            }
        }
        for o in raw.iter().filter(|o| o.class == "C3dGroupType" && o.data.len() >= 0x1e4 && !unlisted(o)) {
            let le = record_le(&o.class, &o.data);
            let (m, t) = Rec { d: &o.data, le }.placement();
            let (gm, gt) = groups.to_world(o.ptr, m, t);
            if !(gm.is_finite() && gt.is_finite()) || gm.determinant().abs() < crate::scene::tiny_det() {
                continue;
            }
            let inv = gm.inverse();
            let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            if nested {
                match nested_box(&origin_groups, if crate::envflag::flag("REBORN_GROUPBOX_LIGHTVOL") { &[] } else { &cone_pts }, &mesh_boxes, o.ptr, &gframes, &objects, &object_ptrs, &counted, 0) {
                    Some((a, b)) => (lo, hi) = (a, b),
                    None => continue,
                }
            }
            for (ob, &ptr) in objects.iter().zip(object_ptrs.iter()).filter(|_| !nested) {
                // Members: objects with this group among their ancestors.
                let (mut p, mut member) = (ptr, false);
                for _ in 0..64 {
                    let Some(&g) = groups.parent.get(&p) else { break };
                    if g == o.ptr {
                        member = true;
                        break;
                    }
                    p = g;
                }
                let (Some(x), true) = (&ob.xform, member) else { continue };
                let Some((mut a, mut b)) = crate::wire::local_bounds(&ob.shape) else { continue };
                if !crate::envflag::flag("REBORN_GROUPBOX_TIGHT") && !matches!(ob.shape, Shape::Cube { .. } | Shape::Mesh(_)) {
                    (a, b) = (Vec3::splat(-0.5), Vec3::splat(0.5));
                }
                let (om, ot) = (x.to_local.inverse(), x.origin);
                for c in 0..8 {
                    let l = Vec3::new(if c & 1 == 0 { a.x } else { b.x }, if c & 2 == 0 { a.y } else { b.y }, if c & 4 == 0 { a.z } else { b.z });
                    let q = inv * (om * l + ot - gt);
                    lo = lo.min(q);
                    hi = hi.max(q);
                }
            }
            if lo.x > hi.x {
                continue;
            }
            let size = (hi - lo).max(Vec3::splat(1e-6));
            if let Some(x) = Xform::from_world(gm * Mat3::from_diagonal(size), gt + gm * ((lo + hi) * 0.5)) {
                let (mut top, mut q) = (o.ptr, o.ptr);
                for _ in 0..64 {
                    let Some(&g) = groups.parent.get(&q) else { break };
                    if ends(g) {
                        break;
                    }
                    if in_chain(g) {
                        top = g;
                    }
                    q = g;
                }
                box_tops.push(top);
                let mut chain = vec![o.ptr];
                let mut p = o.ptr;
                for _ in 0..64 {
                    let Some(&g) = groups.parent.get(&p) else { break };
                    if ends(g) {
                        break;
                    }
                    if in_chain(g) {
                        chain.push(g);
                    }
                    p = g;
                }
                chain.reverse();
                box_chains.push(chain);
                group_ticks.push(group_has_ticks(o.ptr, &raw, &groups.parent, 0));
                box_ptrs.push(o.ptr);
                boxes.push(Object { csg: role_bits(Rec { d: &o.data, le }.u32(0x110)).map(|r| (0, r)), name: o.name.clone(), shape: Shape::Cube { min: Vec3::splat(-0.5), max: Vec3::splat(0.5) }, material: crate::material::Material::matte(Vec3::splat(0.5)), xform: Some(x), light_box: false, unrendered: false, wire: family_colour(&o.data, le) });
            }
        }
        group_boxes = boxes.len();
        wire_only.extend(boxes);
        wire_only_ptrs.extend(box_ptrs);
    }
    // The wireframe draws the scene list in order and a group as its box, then its members
    // (gdb, $TEMP/ui/real/tlprobe.sh on calypso: the 24 loose cylinders and cones, then for each
    // dish group a pink hidden sphere, the group (36 segments), its two cone lights and its blue
    // sphere, so the dish sphere covers its group box's top edge). Each item is keyed by the
    // record positions on its path from its top-level ancestor down; a group's box takes the
    // group's own path, so it sorts before the members. Ties keep index order.
    for (k, p) in light_ptrs.iter().enumerate() {
        if let Some(&v) = body_item.get(p) {
            if !light_slots.iter().any(|&(l, _)| l == k) {
                light_slots.push((k, v));
            }
        }
    }
    let mut light_made: Vec<(usize, usize)> = Vec::new();
    let wire_order: Vec<usize> = {
        // Each object's own record position. A C3dObjList (a group's or a parent's member list)
        // shares its owner's ptr and comes after the members, so keep the first record per ptr:
        // real calypso draws Sphere 1 (record 152), Group 6's box (158), Cone Light 6 (161), Cone
        // Light 5 (168), Sphere 6 (171) in that order (real/tlcal2, t2 matched). REBORN_WIRE_POSLAST
        // keeps the last record per ptr, as before.
        let mut pos: HashMap<u32, usize> = HashMap::new();
        let last = crate::envflag::flag("REBORN_WIRE_POSLAST");
        for (k, o) in raw.iter().enumerate() {
            if last { pos.insert(o.ptr, k); } else { pos.entry(o.ptr).or_insert(k); }
        }
        let path = |p: u32| -> Vec<usize> {
            let mut v = vec![pos.get(&p).copied().unwrap_or(usize::MAX)];
            let mut q = p;
            for _ in 0..64 {
                let Some(&g) = groups.parent.get(&q) else { break };
                v.push(pos.get(&g).copied().unwrap_or(usize::MAX));
                q = g;
            }
            v.reverse();
            v
        };
        let keys: Vec<Vec<usize>> = object_ptrs.iter().chain(wire_only_ptrs.iter()).map(|&p| path(p)).collect();
        if crate::envflag::flag("REBORN_WIRE_ORDERDUMP") {
            for (k, (key, p)) in keys.iter().zip(object_ptrs.iter().chain(wire_only_ptrs.iter())).enumerate() {
                eprintln!("wire key {k} {key:?} class {}", raw.get(*pos.get(p).unwrap_or(&0)).map_or("?", |o| o.class.as_str()));
            }
        }
        if keys.len() == objects.len() + wire_only.len() {
            let mut idx: Vec<usize> = (0..keys.len()).collect();
            idx.sort_by(|&a, &b| keys[a].cmp(&keys[b]).then(a.cmp(&b)));
            // A light with no lit-volume item is still a record of the list: real draws it before
            // the first item whose record comes after its own. City's cube light and two sphere
            // lights (records 306, 309, 312) go down before Sphere 34 (record 315), whose white
            // lines then cross their green (real/rascity9: lines 65862..65966, then the white;
            // ours drew them after every item, 11 of the opening screen's 38 differing pixels).
            // Scene::light_made carries them as it does a light made in the app.
            // REBORN_WIRE_FILELIGHTSLAST: after every item, as before.
            if !crate::envflag::flag("REBORN_WIRE_FILELIGHTSLAST") {
                for (k, p) in light_ptrs.iter().enumerate() {
                    if light_slots.iter().any(|&(l, _)| l == k) || !pos.contains_key(p) {
                        continue;
                    }
                    let lk = path(*p);
                    if let Some(&it) = idx.iter().find(|&&it| keys[it] > lk) {
                        light_made.push((k, it));
                    }
                }
            }
            idx
        } else {
            Vec::new()
        }
    };
    let mut tops: Vec<u32> = Vec::new();
    let object_groups: Vec<u32> = {
        object_ptrs
            .iter()
            .map(|&ptr| {
                let (mut p, mut top) = (ptr, None);
                for _ in 0..64 {
                    let Some(&g) = groups.parent.get(&p) else { break };
                    if ends(g) {
                        break;
                    }
                    if in_chain(g) {
                        top = Some(g);
                    }
                    p = g;
                }
                match top {
                    Some(g) => (tops.iter().position(|&t| t == g).unwrap_or_else(|| { tops.push(g); tops.len() - 1 }) + 1) as u32,
                    None => 0,
                }
            })
            .collect()
    };
    let camera_lights: Vec<usize> = light_ptrs.iter().enumerate().filter(|(_, p)| groups.parent.get(p).is_some_and(|q| cams.iter().any(|c| c.ptr == *q))).map(|(k, _)| k).collect();
    let link_parent: Vec<Option<usize>> = object_ptrs.iter().map(|ptr| groups.parent.get(ptr).and_then(|p| object_ptrs.iter().position(|q| q == p))).collect();
    let view_ptrs = {
        let (shown, other) = (cams.get(pick).or(cams.first()).map(|c| c.ptr), other_idx.and_then(|k| cams.get(k)).map(|c| c.ptr));
        if in_director { [other, shown] } else { [shown, other] }
    };
    // The scene's camera also in a file that opens in the Director's View: syncrovelo's tracks a
    // group and its trackball is grey (real/is1 s10). REBORN_DIRECTOR_NOLINK: none then, as before.
    let camera_ptr = view_ptrs[0].filter(|_| !in_director || !crate::envflag::flag("REBORN_DIRECTOR_NOLINK"));
    let camera_checks = view_ptrs.map(|p| p.and_then(|p| raw.iter().find(|o| o.ptr == p && o.class == "C3dBaseCamera")).map_or_else(Default::default, |o| crate::camsave::checks_of(&o.data)));
    let camera_selected = view_ptrs[0].and_then(|p| raw.iter().find(|o| o.ptr == p && o.class == "C3dBaseCamera")).is_some_and(|o| crate::camsave::selected(&o.data));
    let link_names: HashMap<u32, String> = raw.iter().filter(|o| o.class.starts_with("C3d") && !o.class.contains("List") && (o.class == "C3dGroupType" || o.class == "C3dPath" || o.class == "C3dBaseCamera")).map(|o| (o.ptr, o.name.clone())).collect();
    let link_of = |ptr: u32| {
        use crate::links::Link;
        let to = |p: Option<u32>| match p {
            None => Link::None,
            Some(p) if camera_ptr == Some(p) => Link::Camera,
            Some(p) => match (object_ptrs.iter().position(|q| *q == p), light_ptrs.iter().position(|q| *q == p)) {
                (_, Some(k)) => Link::Light(k),
                (Some(i), _) => Link::Obj(i),
                _ if link_names.contains_key(&p) => Link::File(p),
                _ => Link::None,
            },
        };
        crate::links::ObjLink {
            // A camera's record has no "base" mark to tell its byte order by: its trajectory and Align
            // options read as the standard ones. REBORN_CAMWORD_STD: so, as before.
            word: raw.iter().find(|o| o.ptr == ptr && o.class.starts_with("C3d") && !o.class.contains("List"))
                .and_then(|o| crate::links::word(&o.data, 0, record_endian(&o.data).or_else(|| (o.class == "C3dBaseCamera" && !crate::envflag::flag("REBORN_CAMWORD_STD")).then(|| record_le(&o.class, &o.data)))?)).unwrap_or(crate::links::SHOW_SELECTED | crate::links::AXIS_Z),
            parent: to(groups.parent.get(&ptr).copied()),
            track: to(track_links.iter().find(|(a, _)| *a == ptr).map(|(_, b)| *b)),
            play: raw.iter().find(|o| o.ptr == ptr && o.class.starts_with("C3d") && !o.class.contains("List")).and_then(|o| PLAY_MODES.with(|m| m.borrow().get(&o.id).copied())).unwrap_or(0),
        }
    };
    let links: Vec<_> = object_ptrs.iter().map(|p| link_of(*p)).collect();
    let light_links: Vec<_> = light_ptrs.iter().map(|p| link_of(*p)).collect();
    let camera_link = camera_ptr.map(link_of).unwrap_or_default();
    let camera_on_path = camera_ptr.is_some_and(|p| path_s.contains_key(&p) && groups.parent.get(&p).is_some_and(|q| path_nodes.contains_key(q)));
    // Groups saved selected: their members open selected (real/gsel).
    let sel_groups: Vec<u32> = if crate::envflag::flag("REBORN_NOGROUPSEL") { Vec::new() } else { raw.iter().filter(|o| o.class == "C3dGroupType" && group_selected_bit(&o.data) == Some(true)).map(|o| o.ptr).collect() };
    let chains_of = |ptr: u32| {
        let (mut chain, mut p) = (Vec::new(), ptr);
        for _ in 0..64 {
            let Some(&g) = groups.parent.get(&p) else { break };
            if ends(g) {
                break;
            }
            chain.push(g);
            p = g;
        }
        chain
    };
    let selected: Vec<usize> = object_ptrs.iter().enumerate().filter(|(_, p)| raw.iter().find(|o| o.ptr == **p).and_then(|o| selected_bit(&o.data)) == Some(true) || chains_of(**p).iter().any(|g| sel_groups.contains(g))).map(|(k, _)| k).collect();
    let in_group = |p: &u32| groups.parent.get(p).is_some_and(|g| raw.iter().any(|o| o.ptr == *g && o.class == "C3dGroupType"));
    let own_way: Vec<usize> = (0..object_ptrs.len()).filter(|&k| in_group(&object_ptrs[k]) && raw.iter().find(|o| o.ptr == object_ptrs[k]).and_then(|o| placed_word(&o.data, 0x110)).is_some_and(|w| w & 4 != 0)).collect();
    let camera_group = view_ptrs[0].filter(in_group).and_then(|p| chains_of(p).first().copied());
    let selected_alone: Vec<usize> = if crate::envflag::flag("REBORN_FILESEL_WHOLE") { Vec::new() } else { selected.iter().copied().filter(|&k| { let p = object_ptrs[k]; !chains_of(p).is_empty() && raw.iter().find(|o| o.ptr == p).and_then(|o| selected_bit(&o.data)) == Some(true) }).collect() };
    // The lights of such a group too: brycetitleart's Group 1 of four Sphere Lights opens selected
    // (real/op_brycetitleart s2). REBORN_GROUPSEL_NOLIGHTS: only objects, as before.
    if !crate::envflag::flag("REBORN_GROUPSEL_NOLIGHTS") {
        for (k, p) in light_ptrs.iter().enumerate() {
            if !selected_lights.contains(&k) && chains_of(*p).iter().any(|g| sel_groups.contains(g)) {
                selected_lights.push(k);
            }
        }
    }
    let locked: Vec<usize> = object_ptrs.iter().enumerate().filter(|(_, p)| raw.iter().find(|o| o.ptr == **p).and_then(|o| locked_bit(&o.data)) == Some(true)).map(|(k, _)| k).collect();
    let chain_of = |ptr: u32| {
            let (mut chain, mut p) = (Vec::new(), ptr);
            for _ in 0..64 {
                let Some(&g) = groups.parent.get(&p) else { break };
                if ends(g) {
                    break;
                }
                if in_chain(g) {
                    chain.push(g);
                }
                p = g;
            }
            chain.reverse();
            chain
        };
    let object_chains: Vec<Vec<u32>> = object_ptrs.iter().map(|&p| chain_of(p)).collect();
    let path_chains: HashMap<u32, Vec<u32>> = path_nodes.keys().map(|&p| (p, chain_of(p))).collect();
    let light_chains: HashMap<u32, Vec<u32>> = raw.iter().filter(|o| light_blocks.contains(&o.id)).map(|o| (o.id, chain_of(o.ptr))).collect();
    let box_groups: Vec<u32> = box_tops.iter().map(|t| tops.iter().position(|x| x == t).map_or(0, |k| k as u32 + 1)).collect();
    for (k, p) in &mut origin_lines {
        if let Some(x) = objects.get(*k).and_then(|o| o.xform) {
            *p = x.to_local * (*p - x.origin);
        }
    }
    let ticked = |bit: u32| -> Vec<usize> {
        let of = |p: &u32| raw.iter().find(|o| o.ptr == *p).and_then(|o| Some(Rec { d: &o.data, le: record_endian(&o.data)? }.u32(0x10c)));
        object_ptrs.iter().enumerate().filter(|(_, p)| of(p).is_some_and(|v| v & bit != 0)).map(|(k, _)| k).collect()
    };
    let (boxed, origin_shown) = (ticked(8), ticked(0x1000));
    let render_kind = render_kind(comp.screen_render().map(|r| r.2), panorama);
    Ok(Import { camera_on_path, render_kind, pictures, view_dots, boxed, origin_shown, scene: Scene { objects, sky, camera, lights, screen_render: comp.screen_render(), sample_corner: comp.sample_word() == 1, render_opts: comp.render_opts(), jitter_grid: comp.sample_word() == 2, csg_sub, wire_only, group_boxes, group_ticks, light_volumes, light_fit, wire_order, light_slots, light_made, saved_time: None, kind: Default::default(), render_poses: Vec::new(), box_poses: Vec::new(), origin_lines }, notes, sources, sky_save, anim, doc_size: comp.doc_size(), camera_tracks, camera_fov: CAM_FOV.with(|c| c.get()).filter(|v| *v > 1e-3 && *v < 3.2).map(|v| v.to_degrees() as f32), in_director, saved_side, side_ptrs, camera_checks, camera_selected, camera_flags: persp_flags, director_flags, camera_family: persp_family, camera_colour: persp_colour, camera_hidden: persp_flags.is_some_and(|f| f & 0x14 != 0) && !crate::envflag::flag("REBORN_CAMSHOWN"), path_lines: { let mut seen = std::collections::HashSet::new(); raw.iter().filter(|o| seen.insert(o.ptr) || crate::envflag::flag("REBORN_PATHDUP")).filter(|o| !unlisted(o) || crate::envflag::flag("REBORN_PATHUNLISTED")).filter_map(|o| { let nodes = path_nodes.get(&o.ptr)?; let steps = path_steps(nodes.len()); Some(crate::wire::PathLine { shift: Vec3::ZERO, node_pos: nodes.iter().map(|n| n.p).collect(), name: o.name.clone(), points: (0..=steps).map(|k| path_eval(nodes, (nodes.len() - 1) as f64 * k as f64 / steps as f64)).collect(), nodes: nodes.len(), colour: family_colour(&o.data, record_le(&o.class, &o.data)), material: crate::wire::PathMaterial(material_for(o.id).map(|bm| Arc::new(bm.to_material(&textures, perm.as_ref(), &picts)))), rendered: o.data.get(0x110..0x114).is_some_and(|b| { let b: [u8; 4] = b.try_into().unwrap(); let v = if record_le(&o.class, &o.data) { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }; v & 0x0040_0000 == 0 }), moved: glam::Vec3::ZERO, id: o.id, ptr: o.ptr, selected: selected_bit(&o.data) == Some(true), tcb: nodes.iter().map(|n| n.tcb).collect(), to_local: { let r = Rec { d: &o.data, le: record_le(&o.class, &o.data) }; let (pm, pt) = r.placement(); groups.to_world(o.ptr, pm, pt).0.inverse() }, node_moved: Vec::new(), node_local: { let r = Rec { d: &o.data, le: record_le(&o.class, &o.data) }; (0..nodes.len()).map(|k| r.vec3(0x2bc + 0x64 * k)).collect() }, stored_box: { let r = Rec { d: &o.data, le: record_le(&o.class, &o.data) }; let (pm, pt) = r.placement(); let (m, t) = groups.to_world(o.ptr, pm, pt); let (lo, hi) = (r.vec3(0x28c), r.vec3(0x2a4)); (lo.x <= hi.x && lo.is_finite() && hi.is_finite()).then(|| std::array::from_fn(|c| m * glam::Vec3::new(if c & 1 == 0 { lo.x } else { hi.x }, if c & 2 == 0 { lo.y } else { hi.y }, if c & 4 == 0 { lo.z } else { hi.z }) + t)) } }) }).collect() }, other_camera, view_cameras, sky_chips, info, sky_widgets, sky_pal, object_groups, box_groups, object_chains, path_chains, light_chains, box_chains, group_names: raw.iter().filter(|o| o.class == "C3dGroupType").map(|o| (o.ptr, o.name.clone())).collect(), group_hung: raw.iter().filter(|o| o.class == "C3dGroupType" && groups.parent.get(&o.ptr).is_some_and(|p| !raw.iter().any(|q| q.ptr == *p && q.class == "C3dGroupType"))).map(|o| o.ptr).collect(), group_on: raw.iter().filter(|o| o.class == "C3dGroupType").filter_map(|o| { let p = groups.parent.get(&o.ptr)?; let on = raw.iter().find(|q| q.ptr == *p && q.class != "C3dGroupType")?; Some((o.ptr, (on.id, crate::links::word(&o.data, 0, record_le(&o.class, &o.data))?))) }).collect(), group_blocks: raw.iter().filter(|o| o.class == "C3dGroupType").map(|o| (o.ptr, o.id)).collect(), selected_alone, own_way, camera_group, group_words: raw.iter().filter(|o| o.class == "C3dGroupType").filter_map(|o| { let r = Rec { d: &o.data, le: record_le(&o.class, &o.data) }; (o.data.len() >= 0x114).then(|| (o.ptr, [r.u32(0x10c), r.u32(0x110)])) }).collect(), selected, selected_lights, light_order, light_blocks, light_mats, light_tracks, locked, link_parent, links, light_links, camera_link, view_ptrs, camera_ptr, link_names, camera_lights, on_path: object_ptrs.iter().enumerate().filter(|(_, p)| path_s.contains_key(p) && groups.parent.get(p).is_some_and(|q| path_nodes.contains_key(q))).map(|(i, _)| i).collect(), key_times: KEY_TIMES.with(|m| std::mem::take(&mut *m.borrow_mut())), track_times: TRACK_TIMES.with(|m| std::mem::take(&mut *m.borrow_mut())) })
}

/// Terrain record: 900-byte header then an N×N grid of 16-bit heights.
fn heightfield(r: &Rec) -> Option<HeightField> {
    if r.d.len() < 900 {
        return None;
    }
    // Compressed grids: "rle_" tag at 0x2e8, compressed size at 0x2ec, grid side at 0x2e0, then
    // big-endian (count, height) u16 runs from offset 900 (Mac byte order even in PC files).
    if &r.d[0x2e8..0x2ec] == b"_elr" || &r.d[0x2e8..0x2ec] == b"rle_" {
        let le = &r.d[0x2e8..0x2ec] == b"_elr";
        let rd = Rec { d: r.d, le };
        let u32_at = |o: usize| {
            let b = [r.d[o], r.d[o + 1], r.d[o + 2], r.d[o + 3]];
            if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
        };
        let n = u32_at(0x2e0) as usize;
        let cs = u32_at(0x2ec) as usize;
        if !(2..=4096).contains(&n) || 900 + cs > r.d.len() {
            return None;
        }
        let _ = rd;
        let mut f = HeightField::flat(n);
        let mut i = 0;
        let body = &r.d[900..900 + cs];
        for run in body.chunks_exact(4) {
            let c = u16::from_be_bytes([run[0], run[1]]) as usize;
            let v = u16::from_be_bytes([run[2], run[3]]) as f32 / 65535.0;
            for _ in 0..c.min(n * n - i) {
                f.h[i] = v;
                i += 1;
            }
            if i >= n * n {
                break;
            }
        }
        return (i == n * n).then_some(f);
    }
    let n2 = (r.d.len() - 900) / 2;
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

/// Decode a C3dTriMeshType2 record: header (2, nv, nn, nf) at 0x280, vertices then normals
/// (f64 triples) from 0x35c, then UVs (f32 pairs), then 76-byte faces at the end of the record.
/// Whether a face is shaded flat, by its record's last four words: bit 0 of the last one clear (0x5bc0aa; the
/// Edit Mesh window's Unsmooth clears it and sets bit 0 of the other three, Smooth the reverse, 0x5bf110). In
/// the scenes' meshes: 3, 3, 3, 0 or 0, 0, 0 with 1 or 3. REBORN_MESHFLAT333: by three words of 3, as before.
fn flat_face(w: [u32; 4]) -> bool {
    !crate::envflag::flag("REBORN_MESHSMOOTH3") && if crate::envflag::flag("REBORN_MESHFLAT333") { w[..3] == [3; 3] } else { w[3] & 1 == 0 }
}

fn trimesh(r: &Rec) -> Option<crate::mesh::MeshShape> {
    let u32_at = |o: usize| -> u32 {
        let b = [r.d[o], r.d[o + 1], r.d[o + 2], r.d[o + 3]];
        if r.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    };
    if r.d.len() < 0x35c {
        return None;
    }
    let (nv, nn, nf) = (u32_at(0x284) as usize, u32_at(0x288) as usize, u32_at(0x28c) as usize);
    if crate::envflag::flag("REBORN_MESHHDR") {
        eprintln!("mesh hdr nv {nv} nn {nn} nf {nf} words {:08x?}", (0..55).map(|i| u32_at(0x280 + 4 * i)).collect::<Vec<_>>());
        let fs = r.d.len().saturating_sub(nf * 76);
        for k in 0..nf.min(3) {
            eprintln!("  face {k}: {:08x?}", (0..19).map(|i| u32_at(fs + 76 * k + 4 * i)).collect::<Vec<_>>());
        }
        let mut hist: std::collections::BTreeMap<[u32; 4], usize> = Default::default();
        for k in 0..nf {
            *hist.entry([15, 16, 17, 18].map(|i| u32_at(fs + 76 * k + 4 * i))).or_default() += 1;
        }
        eprintln!("  tail words: {hist:?}");
        let vend = 0x35c + 24 * (nv + nn);
        eprintln!("  record len {:#x}, vertices end {vend:#x}, faces from the end start {fs:#x}; at vertices end: {:08x?}", r.d.len(), (0..19).map(|i| u32_at(vend + 4 * i)).collect::<Vec<_>>());
    }
    let vend = 0x35c + 24 * (nv.checked_add(nn)?);
    // The meshes of Presets/Imported Objects.obp keep 64-byte faces with no texture
    // coordinates: three vertex indices, three normal indices, the face normal as doubles at
    // +24 and the corner words at +48 (all 31 records: length - vertices end = faces x 64
    // exactly, e.g. Icosahedron 20 x 64 = 0x500). Ours rejected them ("bad layout") and the
    // whole category added nothing. REBORN_MESH64_OFF: rejected, as before.
    if r.d.len().checked_sub(vend) == nf.checked_mul(64) && nf > 0 && !crate::envflag::flag("REBORN_MESH64_OFF") {
        let verts: Vec<Vec3> = (0..nv).map(|i| r.vec3(0x35c + 24 * i)).collect();
        let normals: Vec<Vec3> = (0..nn).map(|i| r.vec3(0x35c + 24 * (nv + i))).collect();
        let mut tris = Vec::with_capacity(nf);
        for k in 0..nf {
            let o = vend + 64 * k;
            let v = [u32_at(o), u32_at(o + 4), u32_at(o + 8)];
            if v.iter().any(|&i| i as usize >= nv) {
                return None;
            }
            let n = [u32_at(o + 12), u32_at(o + 16), u32_at(o + 20)].map(|i| if (i as usize) < nn { i } else { u32::MAX });
            let flat = flat_face([12, 13, 14, 15].map(|i| u32_at(o + 4 * i)));
            let fnv = r.vec3(o + 24);
            let fnorm = (fnv.is_finite() && (fnv.length() - 1.0).abs() < 1e-3).then_some(fnv);
            tris.push(crate::mesh::Tri { v, n, uv: [-1; 3], flat, fnorm });
        }
        let mut m = crate::mesh::MeshShape::new(verts, normals, Vec::new(), tris);
        let (blo, bhi) = (r.vec3(0x294), r.vec3(0x2ac));
        if blo.is_finite() && bhi.is_finite() && (bhi - blo).min_element() > 0.0 {
            m.rec_bounds = Some((blo, bhi));
        }
        return Some(m);
    }
    let fstart = r.d.len().checked_sub(nf.checked_mul(76)?)?;
    if fstart < vend || (fstart - vend) % 8 != 0 {
        return None;
    }
    let verts: Vec<Vec3> = (0..nv).map(|i| r.vec3(0x35c + 24 * i)).collect();
    let normals: Vec<Vec3> = (0..nn).map(|i| r.vec3(0x35c + 24 * (nv + i))).collect();
    let nuv = (fstart - vend) / 8;
    let uvs: Vec<glam::Vec2> = (0..nuv).map(|i| glam::Vec2::new(r.f32(vend + 8 * i), r.f32(vend + 8 * i + 4))).collect();
    let mut tris = Vec::with_capacity(nf);
    for k in 0..nf {
        let o = fstart + 76 * k;
        let v = [u32_at(o), u32_at(o + 4), u32_at(o + 8)];
        if v.iter().any(|&i| i as usize >= nv) {
            return None;
        }
        let n = [u32_at(o + 12), u32_at(o + 16), u32_at(o + 20)];
        let uv = [u32_at(o + 24) as i32, u32_at(o + 28) as i32, u32_at(o + 32) as i32];
        // Face record words 15..17 (one per corner) are 3 in thelight's lightning and dockworld4's mesh and 0
        // elsewhere. gdb (workdata/disknorm.sh thelight 170 233): the lightning's hits at (-30.34525035,
        // 40.12362323, 57.90019793) and (-30.34498133, 40.12365469, 57.89981132) are shaded with exactly
        // the triangle's normal (ctx+0x168 = -/+ ctx+0x150: (0.629602, 0.766161, -0.128834) and (-0.078223,
        // -0.580473, 0.810514)), where our interpolated vertex normal was (-0.254, -0.483, 0.838) (N·L 0.399
        // for the lamp against Bryce's 0.235). Such faces take the flat normal. REBORN_MESHSMOOTH3 keeps
        // the vertex normals.
        let flat = flat_face([15, 16, 17, 18].map(|i| u32_at(o + 4 * i)));
        // The face's own normal, doubles at +36 (used for its plane, see mesh::MeshShape::tri_hit).
        let fnv = r.vec3(o + 36);
        let fnorm = (fnv.is_finite() && (fnv.length() - 1.0).abs() < 1e-3).then_some(fnv);
        tris.push(crate::mesh::Tri { v, n, uv, flat, fnorm });
    }
    let mut m = crate::mesh::MeshShape::new(verts, normals, uvs, tris);
    // The record's own bounding box (doubles at 0x294: min x y z, max x y z), which Bryce's object-space
    // texture mapping normalises by (see MeshShape::rec_bounds).
    let (blo, bhi) = (r.vec3(0x294), r.vec3(0x2ac));
    if crate::envflag::flag("REBORN_MESHHDR") {
        eprintln!("mesh record box {blo:?} {bhi:?} vertex box {:?}", m.bounds());
    }
    if blo.is_finite() && bhi.is_finite() && (bhi - blo).min_element() > 0.0 {
        m.rec_bounds = Some((blo, bhi));
    }
    m.verts64 = (0..nv).map(|i| glam::DVec3::new(r.f64(0x35c + 24 * i), r.f64(0x35c + 24 * i + 8), r.f64(0x35c + 24 * i + 16))).collect();
    Some(m)
}

/// Group membership: child pointer -> parent group pointer, and each group's own placement.
struct Groups {
    parent: HashMap<u32, u32>,
    xform: HashMap<u32, (glam::Mat3, Vec3)>,
    /// The same placements in the records' doubles (see Xform::hi).
    xform64: HashMap<u32, (glam::DMat3, glam::DVec3)>,
    /// Parents that ride a motion path: their world position there (see `import`).
    on_path: HashMap<u32, Vec3>,
    /// Options words (0x10c) of the records that do not take everything from their parent
    /// (`links::passed_on`). REBORN_NOPROPAGATE: everything is passed on, as before.
    word: HashMap<u32, u32>,
}

impl Groups {
    fn to_world(&self, ptr: u32, mut m: glam::Mat3, mut t: Vec3) -> (glam::Mat3, Vec3) {
        let mut p = ptr;
        for _ in 0..64 {
            let Some(&g) = self.parent.get(&p) else { break };
            if let Some(&(gm, gt)) = self.xform.get(&g) {
                let (gm, gt) = self.word.get(&p).map_or((gm, gt), |&w| crate::links::passed_on(w, gm, gt));
                if let Some(&w) = self.on_path.get(&g) {
                    m = gm * m;
                    t = gm * t + w;
                    break;
                }
                m = gm * m;
                t = gm * t + gt;
            }
            p = g;
        }
        (m, t)
    }
    fn to_world64(&self, ptr: u32, mut m: glam::DMat3, mut t: glam::DVec3) -> (glam::DMat3, glam::DVec3) {
        let mut p = ptr;
        for _ in 0..64 {
            let Some(&g) = self.parent.get(&p) else { break };
            if let Some(&(gm, gt)) = self.xform64.get(&g) {
                let (gm, gt) = self.word.get(&p).map_or((gm, gt), |&w| {
                    let (a, b) = crate::links::passed_on(w, gm.as_mat3(), gt.as_vec3());
                    (a.as_dmat3(), b.as_dvec3())
                });
                m = gm * m;
                t = gm * t + gt;
            }
            p = g;
        }
        (m, t)
    }
}

/// A C3dPath node: world position and its tension, continuity and bias (file node +24/+28/+32;
/// Bryce's memory node +0x18/+0x1c/+0x20).
#[derive(Clone, Copy, Debug)]
struct PathNode {
    p: Vec3,
    tcb: [f32; 3],
}

/// Every C3dPath's nodes (count at 0x288, 100-byte nodes from 0x2bc) placed in the world.
fn path_nodes(raw: &[RawObject], groups: &Groups) -> HashMap<u32, Vec<PathNode>> {
    raw.iter()
        .filter(|o| o.class == "C3dPath")
        .filter_map(|o| {
            let le = record_le(&o.class, &o.data);
            let r = Rec { d: &o.data, le };
            let n = (o.data.len() >= 0x28c).then(|| r.u32(0x288) as usize)?;
            if !(2..=256).contains(&n) || 0x2bc + 0x64 * (n - 1) + 36 > o.data.len() {
                return None;
            }
            let (pm, pt) = r.placement();
            let (m, t) = groups.to_world(o.ptr, pm, pt);
            Some((
                o.ptr,
                (0..n)
                    .map(|k| {
                        let b = 0x2bc + 0x64 * k;
                        PathNode { p: m * r.vec3(b) + t, tcb: [r.f32(b + 24), r.f32(b + 28), r.f32(b + 32)] }
                    })
                    .collect(),
            ))
        })
        .collect()
}

/// Steps a path's line is drawn in: 20 per node segment. Bryce's ribbon loop (0x57b8e8..
/// 0x57be1f) steps a segment parameter from 0.05 (0x629fc0) by 0.05 (minus 0x629fd0, -0.05) to
/// 1.0 (0x629fb0) through the segment's Bezier (0x57cb20); real statue's 3-node path gave 41
/// points. A 12-node Paths preset (real/pathlib2) drew smooth where 41 points over the whole
/// path drew it in straight pieces. REBORN_PATH41: 40 steps over the whole path, as before.
fn path_steps(nodes: usize) -> usize {
    if crate::envflag::flag("REBORN_PATH41") {
        40
    } else {
        20 * nodes.saturating_sub(1).max(1)
    }
}

/// Point on a Bryce path at parameter s (node units: segment i = floor(s), fraction s - i, uniform
/// per segment; the path parameter is C3dPath memory +0xbf0, read at 0x579ae3). Each segment is a
/// cubic Bezier (de Casteljau, 0x57cb20) whose handles come from Bryce's segment builder 0x57ddd0,
/// a Kochanek-Bartels rule with 0.25 (0x629ffc), decoded at 0x57e43d..0x57e4a5:
///   out(p) = 0.25(1-T)[(1+C)(1+B)(p-prev) + (1-C)(1-B)(next-p)], handle p + out(p);
///   in(p)  = 0.25(1-T)[(1-C)(1+B)(p-prev) + (1+C)(1-B)(next-p)], handle p - in(p);
/// an end node p with neighbour q, whose handle on this segment is h: p + a(q-p) + a(1+C)(h-q),
/// a = T + 0.25 (0x62a000, 0x57e6ce / 0x57e7c2). Checked: bouncingbal's ball at t = 5 comes out
/// at (1.894902, 1.080665, 1.894902); Bryce's render-time matrix has (1.8949, 1.0807, 1.8949).
/// A path's line from its nodes in the world and their tension / continuity / bias, sampled as
/// the importer samples it (`path_steps` points per segment): for a path whose nodes were moved.
pub fn path_points(pos: &[Vec3], tcb: &[[f32; 3]]) -> Vec<Vec3> {
    let nodes: Vec<PathNode> = pos.iter().zip(tcb).map(|(p, t)| PathNode { p: *p, tcb: *t }).collect();
    if nodes.is_empty() {
        return Vec::new();
    }
    let steps = path_steps(nodes.len());
    (0..=steps).map(|k| path_eval(&nodes, (nodes.len() - 1) as f64 * k as f64 / steps as f64)).collect()
}

fn path_eval(nodes: &[PathNode], s: f64) -> Vec3 {
    let n = nodes.len();
    if n == 1 {
        return nodes[0].p;
    }
    let s = s.clamp(0.0, (n - 1) as f64);
    let i = (s.floor() as usize).min(n - 2);
    let f = (s - i as f64) as f32;
    let inner = |k: usize, out: bool| {
        let (p, prev, next) = (nodes[k].p, nodes[k - 1].p, nodes[k + 1].p);
        let [t, c, b] = nodes[k].tcb;
        let (wa, wb) = if out { ((1.0 + c) * (1.0 + b), (1.0 - c) * (1.0 - b)) } else { ((1.0 - c) * (1.0 + b), (1.0 + c) * (1.0 - b)) };
        ((p - prev) * wa + (next - p) * wb) * 0.25 * (1.0 - t)
    };
    let (p0, p3) = (nodes[i].p, nodes[i + 1].p);
    let h0_inner = (i > 0).then(|| p0 + inner(i, true));
    let h1_inner = (i + 2 < n).then(|| p3 - inner(i + 1, false));
    let end = |k: usize, q: Vec3, h: Vec3| {
        let [t, c, _] = nodes[k].tcb;
        let a = t + 0.25;
        nodes[k].p + (q - nodes[k].p) * a + (h - q) * a * (1.0 + c)
    };
    let (h0, h1) = match (h0_inner, h1_inner) {
        (Some(a), Some(b)) => (a, b),
        (Some(a), None) => (a, end(i + 1, p0, a)),
        (None, Some(b)) => (end(i, p3, b), b),
        // Two-node path: no neighbour handle to build from; a straight segment (not checked).
        (None, None) => (p0.lerp(p3, 1.0 / 3.0), p0.lerp(p3, 2.0 / 3.0)),
    };
    let g = 1.0 - f;
    p0 * (g * g * g) + h0 * (3.0 * g * g * f) + h1 * (3.0 * g * f * f) + p3 * (f * f * f)
}

/// Path parameters at time `now` from each object's Obj_ePathT track (the track right before its
/// record). Track layout (loader 0x5c5100 / 0x5ccee0): key count at +8, keys every 48 bytes, key k's
/// value (f32, node units) at 192 + 48k and its time (f64) at 148 + 48k (key 0 at time 0). After the
/// last value comes a time map (read by 0x5cefc0): count at +8, points from +44, every 28 bytes
/// (x f32, y f32, word; 2 = curved). Evaluation 0x5182f0: t clamped to the key range, x = (t - t0) /
/// length, t' = y(x)·length + t0 (map 0x51bf70), then the value linearly between the keys around t'
/// (linear checked numerically on bouncingbal only).
fn path_params(all: &[RawObject], now: f64) -> HashMap<u32, f64> {
    let mut out = HashMap::new();
    let mut pending: Option<f64> = None;
    for o in all {
        if o.class == "Obj_ePathT" {
            pending = path_track_value(&o.data, now);
            continue;
        }
        let side = o.class.starts_with("Obj_e") || o.class.starts_with("Cam_e") || o.class.starts_with("Mat_e") || o.class.starts_with("Light_");
        if side || o.class == "C3dBaseMaterial" || o.class == "C3dTexture" || o.class == "CPictTexture" {
            continue;
        }
        if let Some(s) = pending.take() {
            out.insert(o.ptr, s);
        }
    }
    out
}

/// An object on its path: where it is along it (in nodes) and the block of the track that says so.
pub struct Ride {
    nodes: Vec<PathNode>,
    pub s: f64,
    pub track: u32,
    /// The rider's record.
    pub block: u32,
}

impl Ride {
    /// `s` kept to the path (0x57f8b0), and the place there.
    pub fn at(&self, s: f64) -> (f64, Vec3) {
        let s = s.clamp(0.0, (self.nodes.len() - 1) as f64);
        (s, path_eval(&self.nodes, s))
    }
}

/// The ride of the object with record block `block` at time `now`.
pub fn ride_of(bytes: &[u8], block: u32, now: f64) -> Option<Ride> {
    let all = Composite::parse(bytes.to_vec()).ok()?.objects();
    let k = all.iter().position(|o| o.id == block)?;
    let side = |c: &str| c.starts_with("Obj_e") || c.starts_with("Cam_e") || c.starts_with("Mat_e") || c.starts_with("Light_") || matches!(c, "C3dBaseMaterial" | "C3dTexture" | "CPictTexture");
    let t = all[..k].iter().rev().take_while(|o| side(&o.class)).find(|o| o.class == "Obj_ePathT")?;
    let s = path_track_value(&t.data, now)?;
    let groups = group_parents(&all);
    let nodes = path_nodes(&all, &groups).remove(groups.parent.get(&all[k].ptr)?)?;
    (!nodes.is_empty()).then_some(Ride { nodes, s, track: t.id, block })
}

/// The path track `d` with a key of value `v` at time `now`: at the time its curve makes of `now`,
/// a key there already changed. A further key is 48 bytes, put before the value it is followed by:
/// its time, the word 2, zeros, its value (real/rp1, rp2: keys at 0 and 5.04, one added at the end,
/// 5.0, at 4.997766886077102).
pub fn key_path(d: &[u8], now: f64, v: f64) -> Option<Vec<u8>> {
    let (keys, t, le) = path_track_time(d, now)?;
    let mut d = d.to_vec();
    let w32 = |x: u32| if le { x.to_le_bytes() } else { x.to_be_bytes() };
    let v = w32((v as f32).to_bits());
    if let Some(k) = keys.iter().position(|k| (k.0 - t).abs() < 1e-4) {
        d[192 + 48 * k..196 + 48 * k].copy_from_slice(&v);
        return Some(d);
    }
    let n = keys.iter().filter(|k| k.0 < t).count();
    let mut key = [0u8; 48];
    key[..8].copy_from_slice(&if le { t.to_le_bytes() } else { t.to_be_bytes() });
    key[8..12].copy_from_slice(&w32(2));
    key[44..].copy_from_slice(&v);
    d.splice(148 + 48 * n..148 + 48 * n, key);
    d[8..12].copy_from_slice(&w32(keys.len() as u32 + 1));
    Some(d)
}

fn path_track_value(d: &[u8], now: f64) -> Option<f64> {
    let (keys, t, _) = path_track_time(d, now)?;
    let n = keys.len();
    if n == 1 {
        return Some(keys[0].1);
    }
    let k = (0..n - 1).find(|&k| t < keys[k + 1].0).unwrap_or(n - 2);
    let (ta, va) = keys[k];
    let (tb, vb) = keys[k + 1];
    let f = if tb > ta { ((t - ta) / (tb - ta)).clamp(0.0, 1.0) } else { 1.0 };
    Some(va + (vb - va) * f)
}

/// A path track's keys, the time in them its curve makes of `now`, and its byte order.
#[allow(clippy::type_complexity)]
fn path_track_time(d: &[u8], now: f64) -> Option<(Vec<(f64, f64)>, f64, bool)> {
    if d.len() < 196 {
        return None;
    }
    let u32_at = |o: usize, le: bool| {
        let b = [d[o], d[o + 1], d[o + 2], d[o + 3]];
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    };
    let le = u32_at(8, true) < 4096;
    let f32_at = |o: usize| f32::from_bits(u32_at(o, le)) as f64;
    let f64_at = |o: usize| {
        let b: [u8; 8] = d[o..o + 8].try_into().unwrap();
        if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
    };
    let n = u32_at(8, le) as usize;
    if n == 0 || 192 + 48 * (n - 1) + 4 > d.len() {
        return None;
    }
    let keys: Vec<(f64, f64)> = (0..n).map(|k| (if k == 0 { 0.0 } else { f64_at(148 + 48 * k) }, f32_at(192 + 48 * k))).collect();
    if n == 1 {
        return Some((keys, now.max(0.0), le));
    }
    let (t0, t1) = (keys[0].0, keys[n - 1].0);
    let len = t1 - t0;
    let mut t = now.clamp(t0, t1 - 1e-5);
    let m = 192 + 48 * (n - 1) + 4;
    if len > 0.0 && m + 44 <= d.len() {
        let cnt = u32_at(m + 8, le) as usize;
        if (2..=1024).contains(&cnt) && m + 44 + 28 * cnt <= d.len() {
            let pts: Vec<(f64, f64, u32)> = (0..cnt)
                .map(|j| {
                    let b = m + 44 + 28 * j;
                    (f32_at(b), f32_at(b + 4), u32_at(b + 8, le))
                })
                .collect();
            let x = ((t - t0) / len).clamp(0.0, 1.0);
            t = time_map(&pts, x) * len + t0;
        }
    }
    Some((keys, t, le))
}

/// Whether segment `j` of a time map is straight: its first point has no bit 2 (0x51c6a5), or it is
/// the only one. REBORN_MAP_OLDHANDLES: neither of its points has, as before.
fn map_straight(pts: &[(f64, f64, u32)], j: usize) -> bool {
    pts[j].2 & 2 == 0 && (pts[j + 1].2 & 2 == 0 || !crate::envflag::flag("REBORN_MAP_OLDHANDLES"))
}

/// Segment `j` of a time map as a Bezier curve: its ends and its handles (0x51c660).
pub(crate) fn map_segment(pts: &[(f64, f64, u32)], j: usize) -> [glam::DVec2; 4] {
    let n = pts.len();
    let p = |k: usize| glam::DVec2::new(pts[k].0, pts[k].1);
    let (p0, p1) = (p(j), p(j + 1));
    if map_straight(pts, j) {
        return [p0, p0.lerp(p1, 1.0 / 3.0), p0.lerp(p1, 2.0 / 3.0), p1];
    }
    let dx = p1.x - p0.x;
    let dir = |k: usize, d: f64| {
        let v = if k > 0 && k + 1 < n {
            (p(k) - p(k - 1)) * (p(k + 1).x - p(k).x) + (p(k + 1) - p(k)) * (p(k).x - p(k - 1).x)
        } else if k + 1 < n {
            p(k + 1) - p(k)
        } else {
            p(k) - p(k - 1)
        };
        v.normalize_or_zero() * 0.4 * d
    };
    if !crate::envflag::flag("REBORN_MAP_OLDHANDLES") {
        // The whole of 0x51c660. A handle leans on its point's two neighbours, on the one before
        // alone when that begins a straight piece, on the one after when its own point does; at an
        // end it aims at the other handle. (Before, the first aimed at the next point: real/lc4
        // s13's curve begins below the window.)
        let away = |q: glam::DVec2| q.normalize_or_zero() * 0.4 * dx;
        let round = |k: usize| pts[k].2 & 2 != 0;
        let lean = |k: usize| (p(k) - p(k - 1)) * (p(k + 1).x - p(k).x) + (p(k + 1) - p(k)) * (p(k).x - p(k - 1).x);
        return match (j > 0, j + 2 < n) {
            (false, false) => [p0, p0 + away(p1 - p0), p1 - away(p1 - p0), p1],
            (false, true) => {
                let h1 = p1 - away(if round(1) { lean(1) } else { p(2) - p1 });
                // Before a corner the whole length, not 0.4 of it (0x51cb5d reads the wrong number;
                // real/lc5 s20).
                [p0, p0 + away(h1 - p0) * if round(1) { 1.0 } else { 2.5 }, h1, p1]
            }
            (true, next) => {
                let h0 = p0 + away(if round(j - 1) { lean(j) } else { p0 - p(j - 1) });
                [p0, h0, if next { p1 - away(lean(j + 1)) } else { p1 + away(h0 - p1) }, p1]
            }
        };
    }
    let h0 = p0 + dir(j, dx);
    let h1 = if j + 2 >= n { p1 + (h0 - p1).normalize_or_zero() * 0.4 * dx } else { p1 - dir(j + 1, dx) };
    [p0, h0, h1, p1]
}

/// Bryce's time map (0x51bf70, handles 0x51c660): a piecewise curve through (x, y) points; a segment
/// whose point word has bit 2 is a 2-D cubic Bezier P0 H0 H1 P1 solved for x (Bryce: cubic solver
/// 0x5e1900), otherwise linear. Handles with 0.4 (0x6275d8), dx = x1 - x0:
/// H0 = P0 + 0.4·dx·unit((P0 - Pprev)·dx + (P1 - P0)·(x0 - xprev)) (towards P1 at the first point);
/// at the last segment H1 = P1 + 0.4·dx·unit(H0 - P1); inner H1 by symmetry (inferred).
pub(crate) fn time_map(pts: &[(f64, f64, u32)], x: f64) -> f64 {
    let n = pts.len();
    if x <= 1e-10 {
        return pts[0].1;
    }
    if x >= 1.0 - 1e-10 {
        return pts[n - 1].1;
    }
    let j = (1..n).find(|&j| pts[j].0 >= x).unwrap_or(n - 1) - 1;
    let p = |k: usize| glam::DVec2::new(pts[k].0, pts[k].1);
    let (p0, p1) = (p(j), p(j + 1));
    let dx = p1.x - p0.x;
    if dx <= 0.0 {
        return p1.y;
    }
    if map_straight(pts, j) {
        return p0.y + (p1.y - p0.y) * (x - p0.x) / dx;
    }
    let [_, h0, h1, _] = map_segment(pts, j);
    let bez = |u: f64| {
        let g = 1.0 - u;
        p0 * (g * g * g) + h0 * (3.0 * g * g * u) + h1 * (3.0 * g * u * u) + p1 * (u * u * u)
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if bez(mid).x < x {
            lo = mid
        } else {
            hi = mid
        }
    }
    bez(lo).y.clamp(0.0, 1.0)
}

/// Point at u (0..1, uniform over segments) on a Bryce path through `nodes`. Tangents follow
/// Bryce's path routine (0x57e4ab: (next - previous) / 4 with default tension/bias); segments are
/// cubic Bezier between nodes with those tangents as handles. Exact at the nodes.
fn path_point(nodes: &[Vec3], u: f32) -> Vec3 {
    let n = nodes.len();
    if n == 1 {
        return nodes[0];
    }
    let s = u.clamp(0.0, 1.0) * (n - 1) as f32;
    let i = (s.floor() as usize).min(n - 2);
    let f = s - i as f32;
    let tan = |k: usize| (nodes[(k + 1).min(n - 1)] - nodes[k.saturating_sub(1)]) * 0.25;
    let (p0, p3) = (nodes[i], nodes[i + 1]);
    let (p1, p2) = (p0 + tan(i), p3 - tan(i + 1));
    let g = 1.0 - f;
    p0 * (g * g * g) + p1 * (3.0 * g * g * f) + p2 * (3.0 * g * f * f) + p3 * (f * f * f)
}

/// Tracking links: count at +8, then 24-byte entries (tracker tag 8, tracker pointer, target tag 8,
/// target pointer). Byte order from the tags, as for object lists.
pub(crate) fn track_list(d: &[u8]) -> Vec<(u32, u32)> {
    if d.len() < 12 {
        return Vec::new();
    }
    // Told as the object lists' is: the tags of a file saved by real Bryce on a PC read "rmac"
    // and "bod3", letters too, and statue saved there lost its camera's tracking (real/tq5).
    // REBORN_TRACKLIST_BE: letters mean big-endian, as before.
    let le = d.len() >= 16 && if crate::envflag::flag("REBORN_TRACKLIST_BE") { !d[12..16].iter().all(|c| c.is_ascii_alphanumeric()) } else { !(d[12..16].starts_with(b"3d") || &d[12..16] == b"lght" || &d[12..16] == b"camr") };
    let rd = |o: usize| {
        let b = [d[o], d[o + 1], d[o + 2], d[o + 3]];
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    };
    // No more than the record holds: a damaged count of four billion took ten seconds.
    let n = (rd(8) as usize).min(d.len() / 24);
    (0..n).filter(|k| 12 + 24 * k + 24 <= d.len()).map(|k| (rd(12 + 24 * k + 8), rd(12 + 24 * k + 20))).collect()
}

/// Decode an object list (count at +8, then 16-byte entries: 8-char tag, pointer). The tag
/// tells the byte order: "3dob"/"lght"/"camr" read forwards in big-endian records.
fn object_list(d: &[u8]) -> Vec<u32> {
    if d.len() < 12 {
        return Vec::new();
    }
    let le = if d.len() >= 16 {
        let tag = &d[12..16];
        !(tag.iter().all(|c| c.is_ascii_alphanumeric()) && (tag == b"3dob" || tag == b"lght" || tag == b"camr" || tag.starts_with(b"3d")))
    } else {
        false
    };
    let rd = |o: usize| {
        let b = [d[o], d[o + 1], d[o + 2], d[o + 3]];
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    };
    let n = (rd(8) as usize).min(d.len() / 16);
    (0..n).map(|k| 12 + 16 * k).filter(|o| o + 16 <= d.len()).map(|o| rd(o + 8)).collect()
}

fn group_parents(raw: &[RawObject]) -> Groups {
    let mut parent = HashMap::new();
    let mut xform = HashMap::new();
    let mut xform64 = HashMap::new();
    for o in raw {
        match o.class.as_str() {
            // A group's member list shares the group's runtime pointer.
            "C3dObjList" => {
                for c in object_list(&o.data) {
                    if crate::envflag::flag("REBORN_DUMP") {
                        eprintln!("objlist {:#x} child {:#x}", o.ptr, c);
                    }
                    if c != 0 && c != o.ptr {
                        parent.insert(c, o.ptr);
                    }
                }
            }
            // Linking: objects attached to a camera, a path or another object are stored relative
            // to their parent like group members (statue's spotlights ride its path camera).
            c if o.data.len() >= 0x1dc
                && (c == "C3dGroupType"
                    || (!crate::envflag::flag("REBORN_NOLINKXFORM") && (c == "C3dBaseCamera" || c == "C3dPath" || PLACED.contains(&c)))) =>
            {
                let r = Rec { d: &o.data, le: record_le(&o.class, &o.data) };
                // A placed parent passes on only its keyframed transform (rotation·scale at 0x17c,
                // position at 0x1c4), not its own origin offset (0x11c/0x164): Bryce's child world
                // matrix is origin_c · L_c · L_parent (gdb, torusballet: object+0x268 / +0x2c8 / +0x388).
                // A path the same: statue's camera at (7.45192, 2.58978, 1.60398) in its record is at
                // (6.42742, 10.65338, -2.42838) in the opened view, further by the path's 0x1c4 alone,
                // (-1.02450, 8.06357, -4.03237). REBORN_PATHPARENT_WHOLE: both of its matrices, as before.
                let own = PLACED.contains(&c) && !crate::envflag::flag("REBORN_OLDLINKPARENT") || c == "C3dPath" && !crate::envflag::flag("REBORN_PATHPARENT_WHOLE");
                let (m, t) = if own {
                    (r.mat3(0x17c), r.vec3(0x1c4))
                } else {
                    r.placement()
                };
                if m.is_finite() && t.is_finite() && m.determinant().abs() > crate::scene::tiny_det() {
                    xform64.insert(o.ptr, if own {
                        (r.dmat3(0x17c), r.dvec3(0x1c4))
                    } else {
                        let (m1, t1, m2, t2) = (r.dmat3(0x11c), r.dvec3(0x164), r.dmat3(0x17c), r.dvec3(0x1c4));
                        (m2 * m1, m2 * t1 + t2)
                    });
                    xform.insert(o.ptr, (m, t));
                }
            }
            _ => {}
        }
    }
    let some = crate::links::NO_DISTANCE | crate::links::NO_SIZE | crate::links::NO_ROTATION | crate::links::NO_OFFSET;
    let word = if crate::envflag::flag("REBORN_NOPROPAGATE") {
        HashMap::new()
    } else {
        raw.iter().filter(|o| PLACED.contains(&o.class.as_str()) || o.class == "C3dGroupType").filter_map(|o| Some((o.ptr, crate::links::word(&o.data, 0, record_endian(&o.data)?)?))).filter(|(_, w)| w & some != 0).collect()
    };
    Groups { parent, xform, xform64, on_path: HashMap::new(), word }
}

/// Inverse of `quat_rows`: the (x, y, z, w) whose rotation rows give `g`.
pub(crate) fn rows_quat(g: Mat3) -> [f32; 4] {
    // quat_rows builds glam columns from the standard matrix's rows, so g is that matrix transposed.
    let q = glam::Quat::from_mat3(&g.transpose());
    // glam's from_mat3 expects a column-vector rotation; quat_rows' rows equal the standard
    // matrix of (x, y, z, w), so the transpose round-trips (checked in tests).
    [q.x, q.y, q.z, q.w]
}

/// The document settings block as the dialogs leave it, for `save_doc`; None: as the file has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DocSave {
    /// Document resolution.
    pub size: Option<(u32, u32)>,
    /// The on-screen render's resolution.
    pub render: Option<(u32, u32)>,
    /// Antialiasing: 0 none, 1 normal, 2 superfine.
    pub aa: Option<u32>,
    pub report: Option<bool>,
    /// The palette's two balls: Fast Preview (bit 0x4000 of word 14) and Textures (0x200).
    pub fast: Option<bool>,
    pub textures: Option<bool>,
    /// What the renders show (`Import::render_kind`).
    pub kind: Option<usize>,
    /// Duration, frames per second, current time, range start, range end.
    pub anim: [Option<f32>; 5],
}

/// The kind of render in the settings block's flag word (memory +0xeb0, set at 0x4184a0). A file
/// saved with one of them (real/rnk1, rnk2, rnk3) was not known to have the block at all.
const MASK: u32 = 0x400;
const DISTANCE: u32 = 0x800;
const ALTITUDE: u32 = 0x1000;
/// The bits of the flag word that differ from file to file.
const DOC_FLAGS: u32 = 0x6200 | MASK | DISTANCE | ALTITUDE;

/// `Import::render_kind` of the flag word and the camera's panorama bit.
/// REBORN_KIND_NOLOAD: Perspective, as before.
fn render_kind(flags: Option<u32>, panorama: bool) -> usize {
    if crate::envflag::flag("REBORN_KIND_NOLOAD") {
        return 0;
    }
    match flags.unwrap_or(0) {
        f if f & MASK != 0 => 2,
        f if f & DISTANCE != 0 => 3,
        f if f & ALTITUDE != 0 => 4,
        _ => panorama as usize,
    }
}

/// Write Document Setup, Animation Setup and the current time into the file's settings block, word
/// by word as the original's own saves have them: size in words 0 and 1, the render size in 2 and
/// 3 and turned round in 6 and 7, bit 0x2000 of word 14 for normal antialiasing only, the
/// animation in 15 to 19, the antialiasing in 20 and Report Render Time in 22 (real/dsv, aa1, aa2,
/// asv, tsv; Repeat and Frame Count are not in the file). False: the file has no such block.
pub fn save_doc(out: &mut [u8], s: &DocSave) -> bool {
    let Some((at, len, le)) = Composite::parse(out.to_vec()).ok().and_then(|c| {
        let (d, le) = c.doc_block()?;
        Some((d.as_ptr() as usize - c.raw().as_ptr() as usize, d.len(), le))
    }) else {
        return false;
    };
    let mut put = |w: usize, v: u32| {
        if 4 * w + 4 <= len {
            out[at + 4 * w..at + 4 * w + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        }
    };
    if let Some((w, h)) = s.size {
        put(0, w);
        put(1, h);
    }
    if let Some((w, h)) = s.render {
        put(2, w);
        put(3, h);
        put(6, h);
        put(7, w);
    }
    for (i, v) in s.anim.iter().enumerate() {
        if let Some(v) = v {
            put(15 + i, v.to_bits());
        }
    }
    if let Some(a) = s.aa {
        put(20, a);
    }
    if let Some(r) = s.report {
        put(22, r as u32);
    }
    let k = |n: usize| s.kind.map(|k| k == n);
    for (bit, on) in [(0x2000, s.aa.map(|a| a == 1)), (0x4000, s.fast), (0x200, s.textures), (MASK, k(2)), (DISTANCE, k(3)), (ALTITUDE, k(4))] {
        let Some(on) = on else { continue };
        let b: [u8; 4] = out[at + 56..at + 60].try_into().unwrap();
        let f = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
        let f = if on { f | bit } else { f & !bit };
        out[at + 56..at + 60].copy_from_slice(&if le { f.to_le_bytes() } else { f.to_be_bytes() });
    }
    true
}

/// Write edited object placements back into a copy of the original .br3 bytes (round-trip save).
/// Each saved object gets M2 (0x17c) and t2 (0x1c4) solved from its world placement with M1/t1
/// kept, and its single-key Obj_ePosition / Obj_eOrient / Obj_eScale tracks updated to match
/// (tracks override records on load). `posed`: the sources were read at the document's own time and
/// not at 0. The original saves each record's matrix as the object stands at that time, keys left
/// alone (real/tsv: duck saved at its last frame), and opens the file in that pose again
/// (real/tso), so an object that was only carried along by the time has its matrix written too.
/// `parents`: the object each object is linked to. A parent goes first, and its children are then
/// written against the place it has now (`linked_frame`): with duck's Mesh 1 moved, Sphere 1, whose
/// record holds its place on the mesh, was saved against the old one and jumped when the file was
/// opened again.
pub fn save_edits(source: &[u8], sources: &[Option<SaveInfo>], objects: &[Object], posed: bool, parents: &[Option<usize>]) -> Vec<u8> {
    let mut out = source.to_vec();
    let depth = |mut i: usize| {
        let mut n = 0;
        while let (Some(p), true) = (parents.get(i).copied().flatten(), n < 64) {
            (i, n) = (p, n + 1);
        }
        n
    };
    let mut order: Vec<usize> = (0..objects.len().min(sources.len())).collect();
    order.sort_by_key(|&i| depth(i));
    let mut moved: HashMap<usize, (Mat3, Vec3)> = HashMap::new();
    for i in order {
        let (o, s) = (&objects[i], &sources[i]);
        let (Some(s), Some(x)) = (s, &o.xform) else { continue };
        // The parent's frame, when the parent itself was written anew.
        let frame = parents.get(i).copied().flatten().and_then(|p| {
            let ps = sources.get(p)?.as_ref()?;
            let same = !moved.contains_key(&p) && source.get(ps.record + 0x17c..ps.record + 0x1dc) == out.get(ps.record + 0x17c..ps.record + 0x1dc);
            (!same).then(|| linked_frame(&out, s, ps, moved.get(&p).copied().or(ps.group)))
        });
        if let Some(f) = frame {
            moved.insert(i, f);
        }
        let still = frame.is_none() && s.loaded.is_some_and(|(l, t)| l.abs_diff_eq(x.to_local, 1e-6 * l.abs().to_cols_array().iter().fold(1.0f32, |a, &b| a.max(b))) && (t - x.origin).length() <= 1e-6 * t.length().max(1.0));
        if still && !posed {
            continue;
        }
        let (m, t) = (x.to_local.inverse(), x.origin);
        // Grouped objects are stored relative to their groups.
        let (m, t) = match frame.or(s.group) {
            Some((g, gt)) => {
                let gi = g.inverse();
                (gi * m, gi * (t - gt))
            }
            None => (m, t),
        };
        let base = s.m1 * s.k;
        if base.determinant().abs() < crate::scene::tiny_det() {
            continue;
        }
        let m2 = m * base.inverse();
        let t2 = t - m2 * s.t1;
        if crate::envflag::flag("REBORN_DUMP") {
            let old = |o: usize| f64_at(source, o, s.le);
            eprintln!("save {}: t2 {:?} (was {:?}) pos keys {:?}", o.name, t2.to_array(),
                [old(s.record + 0x1c4), old(s.record + 0x1cc), old(s.record + 0x1d4)],
                s.position.as_ref().map(|(v, le)| v.iter().map(|&p| [f64_at(source, p, *le), f64_at(source, p + 8, *le), f64_at(source, p + 16, *le)]).collect::<Vec<_>>()));
        }
        let cols = [m2.x_axis, m2.y_axis, m2.z_axis];
        // Leave untouched objects byte-identical: f32 round-off would otherwise rewrite them.
        let unchanged = (0..3).all(|i| {
            (0..3).all(|j| {
                let was = f64_at(source, s.record + 0x17c + 24 * i + 8 * j, s.le) as f32;
                (was - cols[i][j]).abs() <= 1e-4 * was.abs().max(1.0)
            })
        }) && (0..3).all(|j| {
            let was = f64_at(source, s.record + 0x1c4 + 8 * j, s.le) as f32;
            (was - t2[j]).abs() <= 1e-4 * was.abs().max(1.0)
        });
        if unchanged {
            continue;
        }
        for (i, c) in cols.iter().enumerate() {
            for j in 0..3 {
                put_f64(&mut out, s.record + 0x17c + 24 * i + 8 * j, c[j] as f64, s.le);
            }
        }
        for j in 0..3 {
            put_f64(&mut out, s.record + 0x1c4 + 8 * j, t2[j] as f64, s.le);
        }
        if still {
            continue;
        }
        for (off, le) in s.position.iter().flat_map(|(v, le)| v.iter().map(move |o| (*o, *le))) {
            for j in 0..3 {
                put_f64(&mut out, off + 8 * j, t2[j] as f64, le);
            }
        }
        // A skewed one: turn, size and shear as the original's keys have them (`objkeys::skew`).
        // REBORN_KEYS_NOSHEAR: the columns' lengths and nothing in the shear, as before.
        let bent = crate::objkeys::skew(m2);
        let flat = bent.2.iter().all(|v| v.abs() < 1e-5) || crate::envflag::flag("REBORN_KEYS_NOSHEAR");
        if !crate::envflag::flag("REBORN_KEYS_NOSHEAR") {
            for (off, le) in s.shear.iter().flat_map(|(v, le)| v.iter().map(move |o| (*o, *le))) {
                for j in 0..3 {
                    if !flat || f64_at(&out, off + 8 * j, le).abs() > 1e-9 {
                        put_f64(&mut out, off + 8 * j, if flat { 0.0 } else { bent.2[j] }, le);
                    }
                }
            }
        }
        // Columns = scale_i · rotation column i.
        let sc = if flat { cols.map(|c| c.length()) } else { [0, 1, 2].map(|j| bent.1[j] as f32) };
        for (off, le) in s.scale.iter().flat_map(|(v, le)| v.iter().map(move |o| (*o, *le))) {
            for j in 0..3 {
                put_f64(&mut out, off + 8 * j, sc[j] as f64, le);
            }
        }
        for (off, le) in s.orient.iter().flat_map(|(v, le)| v.iter().map(move |o| (*o, *le))) {
            if !flat {
                for j in 0..4 {
                    put_f64(&mut out, off + 8 * j, bent.0[j], le);
                }
            } else if sc.iter().all(|v| *v > 1e-9) {
                let g = Mat3::from_cols(cols[0] / sc[0], cols[1] / sc[1], cols[2] / sc[2]);
                let q = rows_quat(g);
                for j in 0..4 {
                    put_f64(&mut out, off + 8 * j, q[j] as f64, le);
                }
            }
        }
    }
    out
}

/// What `child`'s record is relative to, with its parent's record at `parent` in `out` as it is
/// now: the parent's second matrix and position (`group_parents`), of which the child takes what
/// its options say (`links::passed_on`), inside `outer`, the parent's own groups.
pub fn linked_frame(out: &[u8], child: &SaveInfo, parent: &SaveInfo, outer: Option<(Mat3, Vec3)>) -> (Mat3, Vec3) {
    let r = Rec { d: &out[parent.record..], le: parent.le };
    let (m, t) = (r.mat3(0x17c), r.vec3(0x1c4));
    let (m, t) = crate::links::word(out, child.record, child.le).map_or((m, t), |w| crate::links::passed_on(w, m, t));
    outer.map_or((m, t), |(g, gt)| (g * m, g * t + gt))
}

/// A new object's record as the original writes one: every new object of the Create palette
/// has its whole shape matrix in the first matrix (0x11c), nothing at 0x164, the identity
/// in the second (0x17c) and its centre at 0x1c4, with a position key of the centre, a scale
/// key of ones and an orientation key (0, 0, 0, 1) (real/ns_*: 30 saves of the duck with one
/// new object each). `save_edits` keeps a copied record's first matrix and puts the rest in
/// the second, in single precision.
pub fn save_as_made(out: &mut [u8], s: &SaveInfo, m1: &[f64; 9], t2: &[f64; 3]) {
    if s.group.is_some() || s.record + 0x1dc > out.len() {
        return;
    }
    for k in 0..9 {
        put_f64(out, s.record + 0x11c + 8 * k, m1[k], s.le);
        put_f64(out, s.record + 0x17c + 8 * k, if k % 4 == 0 { 1.0 } else { 0.0 }, s.le);
    }
    for j in 0..3 {
        put_f64(out, s.record + 0x164 + 8 * j, 0.0, s.le);
        put_f64(out, s.record + 0x1c4 + 8 * j, t2[j], s.le);
    }
    for (off, le) in s.position.iter().flat_map(|(v, le)| v.iter().map(move |o| (*o, *le))) {
        for j in 0..3 {
            put_f64(out, off + 8 * j, t2[j], le);
        }
    }
    for (off, le) in s.scale.iter().flat_map(|(v, le)| v.iter().map(move |o| (*o, *le))) {
        for j in 0..3 {
            put_f64(out, off + 8 * j, 1.0, le);
        }
    }
    for (off, le) in s.orient.iter().flat_map(|(v, le)| v.iter().map(move |o| (*o, *le))) {
        for j in 0..4 {
            put_f64(out, off + 8 * j, if j == 3 { 1.0 } else { 0.0 }, le);
        }
    }
}

#[cfg(test)]
mod save_tests {
    use super::*;
    #[test]
    fn quaternion_round_trip() {
        for q in [[0.0f32, 0.0, 0.0, 1.0], [0.3, 0.1, -0.2, 0.927], [0.0, 0.707, 0.0, 0.707], [0.5, 0.5, 0.5, 0.5]] {
            let n = (q.iter().map(|v| v * v).sum::<f32>()).sqrt();
            let q = q.map(|v| v / n);
            let g = quat_rows(q);
            let back = quat_rows(rows_quat(g));
            assert!((g - back).abs_diff_eq(Mat3::ZERO, 1e-4), "{q:?}: {g:?} vs {back:?}");
        }
    }
}

fn f64_at(b: &[u8], o: usize, le: bool) -> f64 {
    let a: [u8; 8] = b[o..o + 8].try_into().unwrap();
    if le { f64::from_le_bytes(a) } else { f64::from_be_bytes(a) }
}

/// Write family choices back: per object index, the family number (record word 0x1dc, 0-based:
/// "Family 13" is 12) and its colour (0x1e0, 0x00RRGGBB), in the record's byte order. Real
/// Bryce 3D, duck, new ellipsoid given Family 13 and saved: 0c 00 00 00 95 a7 3e 00 (LE record).
pub fn save_families(out: &mut [u8], sources: &[Option<SaveInfo>], fams: &[(usize, u32, [u8; 3])]) {
    for &(i, num, c) in fams {
        let Some(Some(s)) = sources.get(i) else { continue };
        let (r, le) = (s.record, s.le);
        if r + 0x1e4 > out.len() {
            continue;
        }
        let v = (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
        out[r + 0x1dc..r + 0x1e0].copy_from_slice(&if le { num.to_le_bytes() } else { num.to_be_bytes() });
        out[r + 0x1e0..r + 0x1e4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
}

/// A record's family number and colour set to `num` and `c`, unless it is in that family already.
pub fn put_family(d: &mut [u8], le: bool, num: u32, c: [u8; 3]) -> bool {
    if d.len() < 0x1e4 || family_colour(d, le) == Some(c) {
        return false;
    }
    let v = u32::from_be_bytes([0, c[0], c[1], c[2]]);
    d[0x1dc..0x1e0].copy_from_slice(&if le { num.to_le_bytes() } else { num.to_be_bytes() });
    d[0x1e0..0x1e4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    true
}

/// Write Materials Lab edits back into a saved file. `edits` holds, per edited object index, the
/// material as imported and as edited; only channels that differ are written, so values the
/// importer clamps or approximates stay untouched in the file.
pub fn save_materials(out: &mut [u8], source: &[u8], sources: &[Option<SaveInfo>], edits: &[(usize, &Material, &Material)]) {
    use crate::material::Texture;
    for &(i, old, new) in edits {
        let Some(Some(ms)) = sources.get(i).map(|s| s.as_ref().and_then(|s| s.material.as_ref())) else { continue };
        let (r, le) = (ms.record, ms.le);
        let col = |out: &mut [u8], o: usize, c: Vec3| {
            for k in 0..3 {
                put_f32(out, r + o + 4 * k, c[k], le);
            }
        };
        let solid = |m: &Material| match &m.texture {
            Texture::Solid(c) => Some(*c),
            Texture::Bryce { fallback, .. } => Some(*fallback),
            _ => None,
        };
        if let (Some(a), Some(b)) = (solid(old), solid(new)) {
            if a != b {
                col(out, MAT_DIFFUSE_C, b);
            }
        }
        if old.ambient_color != new.ambient_color {
            if let Some(c) = new.ambient_color {
                col(out, MAT_AMBIENT_C, c);
            }
        }
        if old.specular_color != new.specular_color {
            col(out, MAT_SPECULAR_C, new.specular_color);
        }
        if old.trans_color != new.trans_color {
            col(out, MAT_TRANS_C, new.trans_color);
        }
        let refl = |m: &Material| if m.fresnel { m.min_reflect } else { m.reflection };
        let bump = |m: &Material| {
            m.bump.as_ref().map_or(0.0, |b| {
                let k: f32 = std::env::var("REBORN_BUMPK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.3);
                if b.tex.is_some() { b.amount / k } else { b.amount / 0.15 }
            })
        };
        // Value channels in file order: diffusion, ambience, specularity, transparency,
        // reflection, bump, metallicity.
        let vals = |m: &Material| [m.diffuse, m.ambient, m.specular, m.transparency, refl(m), bump(m), m.metallic];
        for (k, (a, b)) in vals(old).into_iter().zip(vals(new)).enumerate() {
            if (a - b).abs() > 1e-6 {
                put_f32(out, r + MAT_VALUES + 40 * k, b, le);
            }
        }
        if (old.ior - new.ior).abs() > 1e-6 && new.transparency > 0.0 {
            put_f32(out, r + MAT_REFRACT, new.ior, le);
        }
        if let (Some(a), Some(b)) = (&old.volume, &new.volume) {
            if a.color != b.color {
                col(out, 872, b.color);
            }
        }
        // Static tracks override the record on load: mirror every changed field into their keys.
        for (f, keys, vlen) in &ms.tracks {
            let (a, b) = (r + f, r + f + vlen);
            if b <= out.len() && out[a..b] != source[a..b] {
                let v = out[a..b].to_vec();
                for &kk in keys {
                    if kk + vlen <= out.len() {
                        out[kk..kk + vlen].copy_from_slice(&v);
                    }
                }
            }
        }
        // A Deep Texture Editor edit replaces the diffuse texture: write what changed into the
        // material's own C3dTexture record, against the record as the file has it. Only when the
        // file's texture was taken as it is (one Bryce reproduces exactly), not an approximation
        // standing in for it. REBORN_NOTEXSAVE: not written.
        if let (Texture::Bryce { tex: a, .. }, Texture::Bryce { tex: b, .. }, Some(t)) = (&old.texture, &new.texture, ms.texture) {
            if !std::sync::Arc::ptr_eq(a, b) && t < source.len() && !crate::envflag::flag("REBORN_NOTEXSAVE") {
                let le = source[t] == 1;
                if let Some(file) = crate::btexture::Texture::parse(&source[t..], le).filter(|f| f.supported()) {
                    crate::btexture::write_diff(&file, b, &mut out[t..], le);
                }
            }
        }
    }
}

/// Write Sky & Fog edits into the sky record: only values that changed since import are written.
pub fn save_sky(out: &mut [u8], sky_save: Option<(usize, bool)>, old: &crate::sky::SkyRaw, new: &crate::sky::SkyRaw, shadow: Option<(f32, f32)>) {
    let Some((r, le)) = sky_save else { return };
    // Shadow intensity: record 416 holds the light left inside shadows.
    if let Some((a, b)) = shadow {
        if (a - b).abs() > 1e-6 {
            put_f64(out, r + SKY_SHADOW, b as f64, le);
        }
    }
    for (o, a, b) in [(SKY_HAZE, old.haze, new.haze), (SKY_FOG, old.fog, new.fog), (SKY_FOG_HEIGHT, old.fog_height, new.fog_height), (SKY_COVER, old.cover, new.cover), (SKY_LEVEL, old.level, new.level)] {
        if (a - b).abs() > 1e-9 {
            put_f64(out, r + o, b, le);
        }
    }
}

/// A terrain's record with the altitudes it is cut at (0x2d0, 0x2d8): a hundred thousandth over
/// either end when it is all there, as the Terrain Editor's OK writes them (0x4e1c60).
pub fn clipped_record(mut rec: Vec<u8>, le: bool, clip: (f32, f32)) -> Vec<u8> {
    let exact = |v: f32, whole: f64| if (v as f64 - whole).abs() < 1e-7 { whole } else { v as f64 };
    if rec.len() >= 900 && clip.0 >= -0.5 && clip.1 <= 1.5 {
        for (at, v) in [(0x2d0, exact(clip.0, -0.00001)), (0x2d8, exact(clip.1, 1.00001))] {
            rec[at..at + 8].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        }
    }
    rec
}

/// A terrain's "Solid" and "Smooth" and the sides a boolean makes for it, into its record
/// (0x304 .. 0x30c, see TerrainShape).
pub fn sided_record(mut rec: Vec<u8>, le: bool, t: &crate::scene::TerrainShape) -> Vec<u8> {
    if rec.len() >= 900 {
        for (at, v) in [(0x304, t.faces as u32), (0x308, t.made as u32), (0x30c, t.flat as u32)] {
            rec[at..at + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        }
    }
    rec
}

/// Rebuild a C3dHeightField record around an edited grid, keeping its 900-byte header.
/// Run-length records stay run-length (big-endian (count, height) u16 runs, side at 0x2e0,
/// compressed size at 0x2ec); plain records are u16 heights in the record's byte order.
pub fn heightfield_record(old: &[u8], le: bool, f: &HeightField) -> Vec<u8> {
    let mut out = old[..900.min(old.len())].to_vec();
    out.resize(900, 0);
    // A grid of another side than the record had: the side word, the first matrix's x and z
    // (1 / side) and the box's x and z (side / 2 + 0.01) follow it. The original's new 128
    // terrain has 0x80, 1 / 128 and +-64.01 there (real/ns_ter); written into a copy of a 512
    // terrain's record with that record's 0x200, 1 / 512 and +-256.01 left in place (a new
    // terrain saved from the duck, whose template came from a library scene), the original
    // read "524288 polygons" of spikes (real/fo_ter). REBORN_HF_KEEPSIDE: left, as before.
    if old.len() >= 900 && !crate::envflag::flag("REBORN_HF_KEEPSIDE") {
        let tag = &old[0x2e8..0x2ec];
        let sle = if tag == b"_elr" { true } else if tag == b"rle_" { false } else { le };
        let b4: [u8; 4] = old[0x2e0..0x2e4].try_into().unwrap();
        let side = if sle { u32::from_le_bytes(b4) } else { u32::from_be_bytes(b4) } as usize;
        if side >= 2 && side != f.res && f.res >= 2 {
            let getd = |o: &[u8], at: usize| {
                let b: [u8; 8] = o[at..at + 8].try_into().unwrap();
                if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
            };
            let putd = |o: &mut Vec<u8>, at: usize, v: f64| o[at..at + 8].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
            for at in [0x11c, 0x15c] {
                let v = getd(&out, at) * side as f64 / f.res as f64;
                putd(&mut out, at, v);
            }
            let half = f.res as f64 / 2.0 + 0.01;
            for (at, v) in [(0x288, -half), (0x298, -half), (0x2a0, half), (0x2b0, half)] {
                putd(&mut out, at, v);
            }
            let s = f.res as u32;
            out[0x2e0..0x2e4].copy_from_slice(&if sle { s.to_le_bytes() } else { s.to_be_bytes() });
        }
    }
    let q = |v: f32| (v.clamp(0.0, 1.0) * 65535.0).round() as u16;
    let tag = &old[0x2e8..0x2ec];
    if tag == b"_elr" || tag == b"rle_" {
        let tle = tag == b"_elr";
        let mut body = Vec::new();
        let mut i = 0;
        while i < f.h.len() {
            let v = q(f.h[i]);
            let mut c = 1;
            while i + c < f.h.len() && c < 0xffff && q(f.h[i + c]) == v {
                c += 1;
            }
            body.extend_from_slice(&(c as u16).to_be_bytes());
            body.extend_from_slice(&v.to_be_bytes());
            i += c;
        }
        // Bryce ends the run list with a (0, 0) marker (and reads until it): without it, it crashes.
        body.extend_from_slice(&[0, 0, 0, 0]);
        // Bryce only keeps runs that are smaller than the plain grid; a larger run list stops it
        // loading the rest of the scene (an edited terrain went empty), so fall back to plain.
        if body.len() < 2 * f.h.len() || crate::envflag::flag("REBORN_HFALWAYSRLE") {
            let put = |o: &mut Vec<u8>, at: usize, v: u32| o[at..at + 4].copy_from_slice(&if tle { v.to_le_bytes() } else { v.to_be_bytes() });
            put(&mut out, 0x2e0, f.res as u32);
            put(&mut out, 0x2ec, body.len() as u32);
            out.extend_from_slice(&body);
            return out;
        }
        // Plain record: side at 0x2e0 in the record's byte order, no tag, no run size.
        out[0x2e0..0x2f0].fill(0);
        let side = f.res as u32;
        out[0x2e0..0x2e4].copy_from_slice(&if le { side.to_le_bytes() } else { side.to_be_bytes() });
        for &v in &f.h {
            out.extend_from_slice(&if le { q(v).to_le_bytes() } else { q(v).to_be_bytes() });
        }
    } else {
        for &v in &f.h {
            out.extend_from_slice(&if le { q(v).to_le_bytes() } else { q(v).to_be_bytes() });
        }
    }
    out
}

/// The first 0x35c bytes of a mesh record: `old`'s, or those of a plain object's 640-byte record
/// `old`, which are laid out the same, with the mesh's own part empty (duck's and statue's meshes
/// have a 2 at 0x280, their counts and box, and nothing else there).
fn mesh_head(old: &[u8], le: bool) -> Option<Vec<u8>> {
    if old.len() >= 0x35c {
        return Some(old[..0x35c].to_vec());
    }
    let mut out = old.get(..0x280)?.to_vec();
    out.resize(0x35c, 0);
    out[0x280..0x284].copy_from_slice(&if le { 2u32.to_le_bytes() } else { 2u32.to_be_bytes() });
    Some(out)
}

/// A new stone's mesh record, built round the first 0x35c bytes of another mesh's record `old`
/// (byte order `le`). The original's own (real/ns_sto, st_1: C3dTriMeshType2 "Stone 1") has
/// word 0x110 = 0x02040000, the first matrix 2 x identity with nothing at 0x164, the counts of
/// vertices, normals and faces at 0x284, 0x288 and 0x28c, the box at 0x294 (1 % wider each
/// way than the vertices'), then the vertices and the normals as doubles, no texture
/// coordinates, and a 76-byte record a face: three vertex indices, three normal indices,
/// three texture-coordinate indices (left as they were in memory there; 0 here), the face's
/// unit normal (b - a) x (c - a) as doubles, the words 2, 2, 2 and 1.
pub fn stone_record(old: &[u8], le: bool, m: &crate::mesh::MeshShape) -> Option<Vec<u8>> {
    let mut out = mesh_head(old, le)?;
    let w32 = |o: &mut Vec<u8>, at: usize, v: u32| o[at..at + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    let p32 = |o: &mut Vec<u8>, v: u32| o.extend_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    let pd = |o: &mut Vec<u8>, v: f64| o.extend_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    let verts: Vec<glam::DVec3> = if m.verts64.len() == m.verts.len() { m.verts64.clone() } else { m.verts.iter().map(|p| p.as_dvec3()).collect() };
    w32(&mut out, 0x110, if m.sheet { 0x0004_0000 } else { 0x0204_0000 });
    for k in 0..9 {
        put_f64(&mut out, 0x11c + 8 * k, if k % 4 == 0 { 2.0 } else { 0.0 }, le);
    }
    for k in 0..3 {
        put_f64(&mut out, 0x164 + 8 * k, 0.0, le);
    }
    w32(&mut out, 0x284, verts.len() as u32);
    w32(&mut out, 0x288, m.normals.len() as u32);
    w32(&mut out, 0x28c, m.tris.len() as u32);
    let (lo, hi) = verts.iter().fold((glam::DVec3::splat(f64::MAX), glam::DVec3::splat(f64::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
    let pad = (hi - lo) * 0.01;
    for (k, v) in (lo - pad).to_array().into_iter().chain((hi + pad).to_array()).enumerate() {
        put_f64(&mut out, 0x294 + 8 * k, v, le);
    }
    for p in &verts {
        for v in p.to_array() {
            pd(&mut out, v);
        }
    }
    for p in &m.normals {
        for v in p.to_array() {
            pd(&mut out, v as f64);
        }
    }
    for t in &m.tris {
        for i in t.v.iter().chain(&t.n) {
            p32(&mut out, *i);
        }
        for _ in 0..3 {
            p32(&mut out, 0);
        }
        let (a, b, c) = (verts[t.v[0] as usize], verts[t.v[1] as usize], verts[t.v[2] as usize]);
        for v in (b - a).cross(c - a).normalize().to_array() {
            pd(&mut out, v);
        }
        for v in if t.flat { [3, 3, 3, 0] } else { [2, 2, 2, 1] } {
            p32(&mut out, v);
        }
    }
    Some(out)
}

/// An imported mesh's record, built as `stone_record` is. The originals' (duck, statue, thelight and
/// dockworld4, whose meshes were imported): word 0x110 zero, the first matrix the identity, the
/// number of texture coordinates at 0x290, those as pairs of floats after the normals, and a face's
/// last words 0, 0, 0 and 1 for normals plus 2 for texture coordinates (statue 3, duck 1), or
/// 3, 3, 3 and 0 for a face shaded flat (thelight, dockworld4).
pub fn mesh_record(old: &[u8], le: bool, m: &crate::mesh::MeshShape) -> Option<Vec<u8>> {
    if m.tris.iter().any(|t| t.v.iter().any(|&i| i as usize >= m.verts.len())) {
        return None;
    }
    let mut out = mesh_head(old, le)?;
    let w32 = |o: &mut Vec<u8>, at: usize, v: u32| o[at..at + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    let p32 = |o: &mut Vec<u8>, v: u32| o.extend_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    let pd = |o: &mut Vec<u8>, v: f64| o.extend_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    let verts: Vec<glam::DVec3> = if m.verts64.len() == m.verts.len() { m.verts64.clone() } else { m.verts.iter().map(|p| p.as_dvec3()).collect() };
    w32(&mut out, 0x110, if m.sheet { 0 } else { 0x0200_0000 });
    for k in 0..9 {
        put_f64(&mut out, 0x11c + 8 * k, if k % 4 == 0 { 1.0 } else { 0.0 }, le);
    }
    for k in 0..3 {
        put_f64(&mut out, 0x164 + 8 * k, 0.0, le);
    }
    for (at, n) in [(0x280, 2), (0x284, verts.len()), (0x288, m.normals.len()), (0x28c, m.tris.len()), (0x290, m.uvs.len())] {
        w32(&mut out, at, n as u32);
    }
    let (lo, hi) = match m.rec_bounds {
        Some((a, b)) => (a.as_dvec3(), b.as_dvec3()),
        None => {
            let (lo, hi) = verts.iter().fold((glam::DVec3::splat(f64::MAX), glam::DVec3::splat(f64::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
            let pad = (hi - lo) * 0.01;
            (lo - pad, hi + pad)
        }
    };
    for (k, v) in lo.to_array().into_iter().chain(hi.to_array()).enumerate() {
        put_f64(&mut out, 0x294 + 8 * k, v, le);
    }
    verts.iter().flat_map(|p| p.to_array()).for_each(|v| pd(&mut out, v));
    m.normals.iter().flat_map(|p| p.to_array()).for_each(|v| pd(&mut out, v as f64));
    m.uvs.iter().flat_map(|p| p.to_array()).for_each(|v| p32(&mut out, v.to_bits()));
    for t in &m.tris {
        let normals = t.n.iter().all(|&n| (n as usize) < m.normals.len());
        let uv = t.uv.iter().all(|&k| k >= 0 && (k as usize) < m.uvs.len());
        t.v.iter().for_each(|i| p32(&mut out, *i));
        t.n.iter().for_each(|i| p32(&mut out, if normals { *i } else { 0 }));
        t.uv.iter().for_each(|i| p32(&mut out, if uv { *i as u32 } else { 0 }));
        let (a, b, c) = (verts[t.v[0] as usize], verts[t.v[1] as usize], verts[t.v[2] as usize]);
        let f = t.fnorm.map_or_else(|| (b - a).cross(c - a).normalize_or_zero(), |f| f.as_dvec3());
        f.to_array().into_iter().for_each(|v| pd(&mut out, v));
        let tail = if t.flat || !normals { [3, 3, 3, if uv { 2 } else { 0 }] } else { [0, 0, 0, if uv { 3 } else { 1 }] };
        tail.into_iter().for_each(|v| p32(&mut out, v));
    }
    Some(out)
}

/// A torus's radii, tube and ring, in its record (0x284, 0x28c): changed when they are others.
pub fn put_radii(rec: &mut [u8], le: bool, tube: f64, ring: f64) -> bool {
    let same = |o: usize, v: f64| (get_f64(rec, o, le) - v).abs() < 1e-6;
    if rec.len() < 0x294 || same(0x284, tube) && same(0x28c, ring) {
        return false;
    }
    put_f64(rec, 0x284, tube, le);
    put_f64(rec, 0x28c, ring, le);
    true
}

/// The record of a file's mesh with what the Edit Mesh window changed: its normals and the faces' normal
/// indices, own normals and last words (see `flat_face`), and the solid bit of word 0x110 (0x49b442).
pub fn edited_mesh_record(old: &[u8], le: bool, m: &crate::mesh::MeshShape) -> Option<Vec<u8>> {
    let u = |o: usize| old.get(o..o + 4).map(|b| { let b: [u8; 4] = b.try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } });
    let word = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() };
    let (nv, nn, nf) = (u(0x284)? as usize, u(0x288)? as usize, u(0x28c)? as usize);
    let (vend, nend) = (0x35c + 24 * nv, 0x35c + 24 * (nv + nn));
    if nv != m.verts.len() || nf != m.tris.len() || nf == 0 || old.len() < nend {
        return None;
    }
    let size = if old.len() - nend == nf * 64 { 64 } else { 76 };
    let faces = old.len().checked_sub(nf * size)?;
    let mut out = old.get(..vend)?.to_vec();
    let flags = u(0x110)? & !0x0200_0000 | if m.sheet { 0 } else { 0x0200_0000 };
    out[0x110..0x114].copy_from_slice(&word(flags));
    out[0x288..0x28c].copy_from_slice(&word(m.normals.len() as u32));
    for v in m.normals.iter().flat_map(|p| p.to_array()) {
        out.extend_from_slice(&if le { (v as f64).to_le_bytes() } else { (v as f64).to_be_bytes() });
    }
    out.extend_from_slice(old.get(nend..faces)?);
    for (k, t) in m.tris.iter().enumerate() {
        let mut f = old.get(faces + k * size..faces + (k + 1) * size)?.to_vec();
        for (c, n) in t.n.iter().enumerate() {
            f[12 + 4 * c..16 + 4 * c].copy_from_slice(&word(*n));
        }
        if let Some(n) = t.fnorm {
            for (c, v) in n.to_array().into_iter().enumerate() {
                put_f64(&mut f, size - 40 + 8 * c, v as f64, le);
            }
        }
        for c in 0..4 {
            let o = size - 16 + 4 * c;
            let was = u(faces + k * size + o)? & !1;
            f[o..o + 4].copy_from_slice(&word(was | u32::from((c < 3) == t.flat)));
        }
        out.extend_from_slice(&f);
    }
    Some(out)
}

/// The height entry of a new lattice's first matrix in the original's saved record (real/ns_sym).
pub const LATTICE_M1Y: f64 = 1.5259019568319286e-05;

/// `heightfield_record` for a height field made in the session (its record a copy of another's):
/// also the lattice word at 0x2e4 with the first matrix and box that go with it, and the clip
/// altitudes at 0x2d0 and 0x2d8 where the copy's differ. The original's new lattice has word 1,
/// M1 diag(1 / 64.01, 1 / 65535, 1 / 64.01), box y +-65535.01 and clip 0.03 .. 1.00001; its new
/// terrain word 0, M1 diag(1 / 128, 1 / 65535, 1 / 128), box y +-32767.51 and clip -0.00001 ..
/// 1.00001 (real/ns_sym, ns_ter).
pub fn heightfield_record_new(old: &[u8], le: bool, t: &crate::scene::TerrainShape) -> Vec<u8> {
    let mut out = heightfield_record(old, le, &t.field);
    if out.len() < 900 || crate::envflag::flag("REBORN_HF_KEEPSIDE") {
        return out;
    }
    let tag = &old[0x2e8..0x2ec];
    let sle = if tag == b"_elr" { true } else if tag == b"rle_" { false } else { le };
    let putd = |o: &mut Vec<u8>, at: usize, v: f64| o[at..at + 8].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    let getd = |o: &[u8], at: usize| {
        let b: [u8; 8] = o[at..at + 8].try_into().unwrap();
        if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
    };
    let was = matches!(old[0x2e4..0x2e8], [1, 0, 0, 0] | [0, 0, 0, 1]);
    if was != t.mirror || t.mirror {
        let w = t.mirror as u32;
        out[0x2e4..0x2e8].copy_from_slice(&if sle { w.to_le_bytes() } else { w.to_be_bytes() });
        let side = t.field.res as f64;
        // The shortest decimal of a single is the double the original wrote (0.03, 1 / 64.01).
        let d = |v: f32| format!("{v}").parse::<f64>().unwrap_or(v as f64);
        let (mx, my, mz, by) = if t.mirror {
            let half = side / 2.0 + 0.01;
            let rel = |k: f32| if (k as f64 - side / 2.0 / half).abs() < 1e-6 { 1.0 / half } else { d(k) * 2.0 / side };
            // The original's y entry is 1.5259019568319286e-05 (real/ns_sym), 1 / 65535.01 to
            // the last digit but one.
            (rel(t.size.x), if (t.size.y as f64 - 0.5 * 65535.0 * LATTICE_M1Y).abs() < 1e-6 { LATTICE_M1Y } else { d(t.size.y) * 2.0 / 65535.0 }, rel(t.size.z), 65535.01)
        } else {
            (1.0 / side, 1.0 / 65535.0, 1.0 / side, 32767.51)
        };
        for k in 0..9 {
            putd(&mut out, 0x11c + 8 * k, [mx, 0.0, 0.0, 0.0, my, 0.0, 0.0, 0.0, mz][k]);
        }
        putd(&mut out, 0x290, -by);
        putd(&mut out, 0x2a8, by);
    }
    for (at, v) in [(0x2d0, t.clip.0), (0x2d8, t.clip.1)] {
        if getd(&out, at) as f32 != v && v.is_finite() && (-0.5..=1.5).contains(&v) {
            putd(&mut out, at, format!("{v}").parse::<f64>().unwrap_or(v as f64));
        }
    }
    out
}

#[cfg(test)]
mod hf_tests {
    /// Re-encoding an unedited terrain reproduces its record (REBORN_SCENES).
    #[test]
    fn heightfield_round_trip() {
        let Ok(dir) = std::env::var("REBORN_SCENES") else { return };
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let Ok(c) = super::Composite::parse(std::fs::read(e.path()).unwrap()) else { continue };
            for o in c.objects().into_iter().filter(|o| o.class == "C3dHeightField") {
                let Some(le) = super::record_endian(&o.data) else { continue };
                let r = super::Rec { d: &o.data, le };
                let Some(f) = super::heightfield(&r) else { continue };
                let rec = super::heightfield_record(&o.data, le, &f);
                let r2 = super::Rec { d: &rec, le };
                let f2 = super::heightfield(&r2).unwrap();
                assert_eq!(f.h, f2.h, "{}", e.path().display());
                // Byte-identical: Bryce is strict about the run list (end marker, sizes).
                assert!(rec == o.data, "{} '{}': re-encoded record differs (len {} vs {}, first diff {:?})", e.path().display(), o.name, rec.len(), o.data.len(), rec.iter().zip(&o.data).position(|(a, b)| a != b));
                n += 1;
            }
        }
        eprintln!("{n} terrains round-trip");
    }
}
