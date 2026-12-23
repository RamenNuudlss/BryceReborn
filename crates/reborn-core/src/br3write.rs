//! Structural edits to a .br3 composite: adding objects (cloned from an object of the same class
//! already in the file) and removing objects from the scene. Placement and material values of the
//! new records are then written by `br3::save_edits` / `br3::save_materials` after re-importing.
//!
//! Container layout (docs/br3-format.md): block tables are a linked list from 0x290; table n entry j
//! (flag, size, offset) describes block id 128n + j + 1, and a block is a 12-byte header
//! (size + 12, size, 0) followed by its payload. The registry (block 17) lists every class with a
//! list block of 60-byte instance entries (runtime pointer, header block id, record id, name…).
//! The scene's object list (C3dRootObjList) holds 16-byte entries (class tag, family tag, pointer, 0)
//! after a 12-byte header whose third word is the entry count.

use std::collections::HashMap;

const FIRST_TABLE: usize = 0x290;
const REGISTRY_BLOCK: u32 = 17;

fn be32(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}
fn put_be32(d: &mut [u8], o: usize, v: u32) {
    d[o..o + 4].copy_from_slice(&v.to_be_bytes());
}
fn le32(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

/// A composite held as header + tables + block payloads, re-serialised in Bryce's own layout:
/// every block and table back to back in their original order, new ones appended at the end.
pub struct Writer {
    header: Vec<u8>,
    /// Block payloads by id (absent = never allocated); `used` marks allocated ids (flag 1).
    blocks: HashMap<u32, Vec<u8>>,
    used: std::collections::HashSet<u32>,
    /// Layout order: Ok(table index) or Err(block id).
    order: Vec<Result<usize, u32>>,
    ntables: usize,
    /// New blocks are laid out just before this block (records must precede the lists that point
    /// at them: Bryce resolves pointers in file order).
    pub(crate) anchor: Option<u32>,
    /// Highest id allocated by this writer (the header's "last id" field must cover it).
    allocated: u32,
}

/// One class instance: runtime pointer, header block id, record block id, and where its entry sits
/// in the class list (list block id, byte offset).
#[derive(Clone, Copy, Debug)]
pub struct Inst {
    pub ptr: u32,
    pub ia: u32,
    pub ib: u32,
    pub list: u32,
    pub at: usize,
}

impl Writer {
    pub fn new(data: Vec<u8>) -> Option<Writer> {
        Self::new_inner(data)
    }

    fn new_inner(data: Vec<u8>) -> Option<Writer> {
        if data.len() < 0x1000 || &data[..4] != b"CCmF" {
            return None;
        }
        let mut tables = Vec::new();
        let mut t = FIRST_TABLE;
        while t != 0 && t + 12 + 1536 <= data.len() && tables.len() < 4096 {
            tables.push(t);
            t = be32(&data, t + 8) as usize;
        }
        let mut blocks = HashMap::new();
        let mut used = std::collections::HashSet::new();
        let mut chunks: Vec<(usize, Result<usize, u32>)> = tables.iter().enumerate().map(|(i, &t)| (t, Ok(i))).collect();
        for (ti, &t) in tables.iter().enumerate() {
            let n = be32(&data, t + 4) as usize / 12;
            for j in 0..n {
                let e = t + 12 + 12 * j;
                let id = (ti * 128 + j + 1) as u32;
                let (flag, sz, off) = (be32(&data, e), be32(&data, e + 4) as usize, be32(&data, e + 8) as usize);
                if flag != 0 || sz != 0 {
                    used.insert(id);
                }
                if sz > 0 && off + 12 + sz <= data.len() {
                    blocks.insert(id, chained_payload(&data, off, sz));
                    chunks.push((off, Err(id)));
                }
            }
        }
        chunks.sort_by_key(|c| c.0);
        Some(Writer { header: data[..FIRST_TABLE].to_vec(), blocks, used, order: chunks.into_iter().map(|c| c.1).collect(), ntables: tables.len(), allocated: 0, anchor: None })
    }

    pub fn block(&self, id: u32) -> &[u8] {
        self.blocks.get(&id).map_or(&[], |b| b.as_slice())
    }

    /// Replace (or create) a block's payload; new blocks go at the end of the file.
    pub fn put_block(&mut self, id: u32, payload: &[u8]) {
        self.used.insert(id);
        if payload.is_empty() {
            if self.blocks.remove(&id).is_some() {
                self.order.retain(|c| *c != Err(id));
            }
            return;
        }
        if self.blocks.insert(id, payload.to_vec()).is_none() {
            match self.anchor.and_then(|a| self.order.iter().position(|c| *c == Err(a))) {
                Some(at) => self.order.insert(at, Err(id)),
                None => self.order.push(Err(id)),
            }
        }
    }

    /// Give block `old`'s layout slot to block `new` (new id, same place in the file).
    pub fn move_id(&mut self, old: u32, new: u32) {
        if let Some(b) = self.blocks.remove(&old) {
            if let Some(pos) = self.order.iter().position(|c| *c == Err(old)) {
                self.order[pos] = Err(new);
            }
            self.blocks.insert(new, b);
            self.used.insert(new);
        }
    }

    /// A fresh block id above every id in use (adding a table when the last one is full).
    pub fn alloc_id(&mut self) -> u32 {
        let id = self.used.iter().copied().max().unwrap_or(0) + 1;
        while id as usize > self.ntables * 128 {
            self.order.push(Ok(self.ntables));
            self.ntables += 1;
        }
        self.used.insert(id);
        self.allocated = self.allocated.max(id);
        id
    }

    /// Serialise: header, then tables and blocks in layout order, with offsets filled in.
    pub fn serialize(&self) -> Vec<u8> {
        // The document-settings block stays where it is when new ids are allocated above it.
        // Real Bryce 3D opening the duck saved from ours with a new sphere: with the block
        // moved up to the new last id (as Bryce's own files have it last) it lays the whole
        // interface out small, 640 x 480 with a reduced document, as if it had no document
        // settings (real/fo_sph, fo_rad, fo_spot, fo_par); with the block left at its id the
        // layout is the usual one and the new sphere is there (real/fo_sph2).
        // REBORN_DOCMOVE: moved up to stay last, as before.
        if crate::envflag::flag("REBORN_DOCMOVE") && !crate::envflag::flag("REBORN_NODOCMOVE") {
            let last = be32(&self.header, 0x264);
            if self.allocated > last && self.blocks.contains_key(&last) {
                let mut w2 = Writer { header: self.header.clone(), blocks: self.blocks.clone(), used: self.used.clone(), order: self.order.clone(), ntables: self.ntables, allocated: self.allocated, anchor: None };
                let top = w2.alloc_id();
                w2.move_id(last, top);
                // The old slot stays allocated but empty, like Bryce's own unused ids.
                w2.header[0x264..0x268].copy_from_slice(&top.to_be_bytes());
                return w2.serialize_raw();
            }
        }
        self.serialize_raw()
    }

    fn serialize_raw(&self) -> Vec<u8> {
        let mut out = self.header.clone();
        let mut table_at = vec![0usize; self.ntables];
        let mut block_at: HashMap<u32, usize> = HashMap::new();
        for c in &self.order {
            match *c {
                Ok(t) => {
                    table_at[t] = out.len();
                    out.extend_from_slice(&1548u32.to_be_bytes());
                    out.extend_from_slice(&1536u32.to_be_bytes());
                    out.extend_from_slice(&[0; 4]);
                    out.extend(std::iter::repeat(0).take(1536));
                }
                Err(id) => {
                    let b = &self.blocks[&id];
                    block_at.insert(id, out.len());
                    out.extend_from_slice(&(b.len() as u32 + 12).to_be_bytes());
                    out.extend_from_slice(&(b.len() as u32).to_be_bytes());
                    out.extend_from_slice(&[0; 4]);
                    out.extend_from_slice(b);
                }
            }
        }
        for t in 0..self.ntables {
            let link = table_at.get(t + 1).copied().unwrap_or(0);
            put_be32(&mut out, table_at[t] + 8, link as u32);
            for j in 0..128 {
                let id = (t * 128 + j + 1) as u32;
                let e = table_at[t] + 12 + 12 * j;
                if self.used.contains(&id) {
                    put_be32(&mut out, e, 0x0100_0000);
                    if let (Some(b), Some(&at)) = (self.blocks.get(&id), block_at.get(&id)) {
                        put_be32(&mut out, e + 4, b.len() as u32);
                        put_be32(&mut out, e + 8, at as u32);
                    }
                }
            }
        }
        // Header: table bytes, id capacity and highest id in use.
        let cap = self.ntables * 128;
        put_be32(&mut out, 0x24c, (cap * 12) as u32);
        put_be32(&mut out, 0x260, cap as u32);
        put_be32(&mut out, 0x264, be32(&self.header, 0x264).max(self.allocated));
        let _ = &self.anchor;
        out
    }

    /// (class name, list block id) from the registry.
    pub fn classes(&self) -> Vec<(String, u32)> {
        self.block(REGISTRY_BLOCK)
            .chunks_exact(32)
            .filter_map(|e| {
                let name: Vec<u8> = e[..16].iter().take_while(|&&c| c != 0).copied().collect();
                (!name.is_empty()).then(|| (String::from_utf8_lossy(&name).into_owned(), be32(e, 20)))
            })
            .collect()
    }

    /// Every live instance, by class.
    pub fn instances(&self) -> HashMap<String, Vec<Inst>> {
        let mut out: HashMap<String, Vec<Inst>> = HashMap::new();
        for (class, list) in self.classes() {
            let lb = self.block(list);
            for (k, e) in lb.chunks_exact(60).enumerate() {
                if be32(e, 0) != 0 {
                    out.entry(class.clone()).or_default().push(Inst { ptr: be32(e, 0), ia: be32(e, 4), ib: be32(e, 8), list, at: 60 * k });
                }
            }
        }
        out
    }

    /// Add a class-list entry (copying `template`'s entry), growing the list by 32 slots if full.
    fn add_instance(&mut self, template: &Inst, ptr: u32, ia: u32, ib: u32, name: Option<&str>) {
        let mut lb = self.block(template.list).to_vec();
        let mut e = lb[template.at..template.at + 60].to_vec();
        put_be32(&mut e, 0, ptr);
        put_be32(&mut e, 4, ia);
        put_be32(&mut e, 8, ib);
        if let Some(n) = name {
            // Name field is bytes 12..40; byte 40 holds a type code that must be kept.
            e[12..40].fill(0);
            let b = n.as_bytes();
            e[12..12 + b.len().min(27)].copy_from_slice(&b[..b.len().min(27)]);
        }
        let slot = (0..lb.len() / 60).find(|&k| be32(&lb, 60 * k) == 0 && be32(&lb, 60 * k + 8) == 0);
        let at = match slot {
            Some(k) => 60 * k,
            None => {
                let at = lb.len();
                lb.extend(std::iter::repeat(0).take(60 * 32));
                at
            }
        };
        lb[at..at + 60].copy_from_slice(&e);
        self.put_block(template.list, &lb);
    }

    /// Object lists keep their entry count in their class-list entry (byte 24, little-endian) as
    /// well as in the list block; Bryce rejects a file where the list holds more than the count.
    pub fn set_list_count(&mut self, list: &Inst, n: u32) {
        let mut lb = self.block(list.list).to_vec();
        if list.at + 28 <= lb.len() {
            lb[list.at + 24..list.at + 28].copy_from_slice(&n.to_le_bytes());
            self.put_block(list.list, &lb);
        }
    }

    /// A class list's table header (0x3c, 0x20, 0x20, count, …) is the block right after the list
    /// (Axiom indexes its directory one lower than these ids, so the registry pair names the list
    /// data and this header). Keep its count in step with the list's live entries.
    fn bump_count(&mut self, list: u32, delta: i32) {
        // Header words: entry size, capacity (entries the list block holds), growth step, count.
        let h = self.block(list + 1).to_vec();
        if h.len() >= 16 && (1..=0x400).contains(&be32(&h, 0)) {
            let mut h = h;
            let n = (be32(&h, 12) as i32 + delta).max(0) as u32;
            put_be32(&mut h, 12, n);
            let esize = be32(&h, 0) as usize;
            put_be32(&mut h, 4, (self.block(list).len() / esize) as u32);
            self.put_block(list + 1, &h);
        }
    }

    /// Clone one instance (header block + record) under a new pointer. Returns (ptr, record id).
    pub fn clone_inst(&mut self, t: &Inst, ptr: u32, record: Vec<u8>, name: Option<&str>) -> u32 {
        // New instances start with an empty header block (Bryce's own new objects do).
        // Instance pairs start on an even id (header 2k, record 2k + 1), as in Bryce's own files.
        let mut ia = self.alloc_id();
        if ia % 2 == 1 {
            ia = self.alloc_id();
        }
        self.put_block(ia, &[]);
        let ib = self.alloc_id();
        self.put_block(ib, &record);
        // Axiom's directory is indexed one lower than these ids, and Bryce checks that both entries
        // of an instance are in use: the entry after the record must be allocated too (gdb trace of
        // CCmFile::EntryIsUsed, docs/br3-format.md session 16).
        let _spare = self.alloc_id();
        self.add_instance(t, ptr, ia, ib, name);
        self.bump_count(t.list, 1);
        ib
    }
}

/// Bryce class for a Bryce Reborn shape (primitives only for now).
pub fn class_for(shape: &crate::scene::Shape) -> Option<&'static str> {
    use crate::scene::Shape;
    Some(match shape {
        Shape::Sphere { .. } => "C3dSphere",
        // A slab made in the session (`add_slab`). REBORN_NOSLABSAVE: a cube, as before.
        Shape::Cube { min, .. } if min.x <= -1000.0 && !crate::envflag::flag("REBORN_NOSLABSAVE") => "C3dSlab",
        Shape::Cube { .. } => "C3dCube",
        Shape::Cylinder => "C3dCylinder",
        Shape::Cone => "C3dCone",
        Shape::Torus { .. } => "C3dTorusType",
        Shape::Plane { .. } => "C3dPlane",
        Shape::Disk => "C3dCircle",
        Shape::Square => "C3dSquare",
        // A copied height-field record gets the object's own grid written in afterwards.
        Shape::Terrain(_) => "C3dHeightField",
        Shape::Mesh(m) if m.primitive == Some("C3dPyramid") => "C3dPyramid",
        // A stone made in the session: a copied mesh record gets the stone's own vertices,
        // normals and faces written in afterwards (`br3::stone_record`).
        // REBORN_NOSTONESAVE: not saved, as before.
        Shape::Mesh(m) if m.primitive == Some("stone") && !m.normals.is_empty() && m.tris.iter().all(|t| t.n.iter().all(|&n| (n as usize) < m.normals.len())) && !crate::envflag::flag("REBORN_NOSTONESAVE") => "C3dTriMeshType2",
        _ => return None,
    })
}

const OBJ_MATERIAL: usize = 0x118;
const OBJ_TRACKS: usize = 0x1ec; // five pointers: position, orient, scale, shear, origin

/// The class list block of `class`, adding the class to the registry (block 17) if missing.
fn ensure_class(w: &mut Writer, class: &str) -> Option<u32> {
    if let Some((_, l)) = w.classes().into_iter().find(|(c, _)| c == class) {
        return Some(l);
    }
    let mut reg = w.block(REGISTRY_BLOCK).to_vec();
    // A full registry grows by 32 entries, as a class list does (`Writer::add_instance`).
    let slot = match (0..reg.len() / 32).find(|&k| reg[32 * k] == 0) {
        Some(k) => k,
        None => {
            let k = reg.len() / 32;
            reg.extend(std::iter::repeat(0).take(32 * 32));
            k
        }
    };
    // Registry pairs are (meta, list) on consecutive ids; the list holds 32 empty 60-byte slots.
    let mut meta = w.alloc_id();
    if meta % 2 == 1 {
        meta = w.alloc_id();
    }
    w.put_block(meta, &[]);
    let list = w.alloc_id();
    w.put_block(list, &vec![0u8; 60 * 32]);
    let hdr_id = w.alloc_id();
    let mut hdr = vec![0u8; 32];
    for (k, v) in [0x3cu32, 0x20, 0x20, 0].iter().enumerate() {
        put_be32(&mut hdr, 4 * k, *v);
    }
    w.put_block(hdr_id, &hdr);
    let e = &mut reg[32 * slot..32 * slot + 32];
    e.fill(0);
    let nb = class.as_bytes();
    e[..nb.len().min(15)].copy_from_slice(&nb[..nb.len().min(15)]);
    put_be32(e, 16, meta);
    put_be32(e, 20, list);
    w.put_block(REGISTRY_BLOCK, &reg);
    // The registry is a table like any class list: its count lives in the block after it.
    w.bump_count(REGISTRY_BLOCK, 1);
    Some(list)
}

/// Add one instance of `class` to `w`: its class-list entry is shaped like `entry` (a 60-byte entry
/// from any file), with the given pointer, record and name. Returns the record id.
fn add_instance_like(w: &mut Writer, class: &str, entry: &[u8], ptr: u32, record: Vec<u8>, name: Option<&str>) -> Option<u32> {
    let list = ensure_class(w, class)?;
    if let Some(t) = w.instances().get(class).and_then(|v| v.first().copied()) {
        let ib = w.clone_inst(&t, ptr, record, name);
        // Keep the entry's type bytes from the source (byte 40 on).
        let lb = w.block(list).to_vec();
        if let Some(k) = (0..lb.len() / 60).find(|&k| be32(&lb, 60 * k + 8) == ib) {
            let mut lb = lb;
            lb[60 * k + 40..60 * k + 60].copy_from_slice(&entry[40..60]);
            w.put_block(list, &lb);
        }
        return Some(ib);
    }
    // First instance of the class.
    let mut ia = w.alloc_id();
    if ia % 2 == 1 {
        ia = w.alloc_id();
    }
    w.put_block(ia, &[]);
    let ib = w.alloc_id();
    w.put_block(ib, &record);
    let _spare = w.alloc_id();
    let mut lb = w.block(list).to_vec();
    let mut e = entry[..60].to_vec();
    put_be32(&mut e, 0, ptr);
    put_be32(&mut e, 4, ia);
    put_be32(&mut e, 8, ib);
    if let Some(n) = name {
        e[12..40].fill(0);
        let b = n.as_bytes();
        e[12..12 + b.len().min(27)].copy_from_slice(&b[..b.len().min(27)]);
    }
    lb[..60].copy_from_slice(&e);
    w.put_block(list, &lb);
    w.bump_count(list, 1);
    Some(ib)
}

/// Add a copy of an object of class `class` named `name`, taken from `w` itself or, when the file
/// has none, from `library` (other scene files). Returns its record block id.
pub fn add_object(w: &mut Writer, class: &str, name: &str) -> Option<u32> {
    add_object_from(w, None, class, name)
}

pub fn add_object_from(w: &mut Writer, library: Option<&[Writer]>, class: &str, name: &str) -> Option<u32> {
    add_object_as(w, library, class, name, None)
}

/// A new plain primitive of a class neither this file nor the library has an object of,
/// written from another plain primitive's record. The original's new sphere, cube, cone,
/// cylinder, plane, slab, pyramid, 2D face and 2D disk have the same 640-byte record but for
/// name, pointers, matrices and the family words (real/ns_cub, ns_ssp, ns_con, ns_cyl,
/// ns_gn2, ns_pyr, ns_hfa, ns_hdk, sv_gnd compared word by word); what tells them apart is
/// the class and the root-list tag ('sphr', 'cube', 'cone', 'cylr', 'plne', 'slab', 'pyra',
/// 'sqre', 'circ'). Before, a new pyramid was left out of the file ("can't save Pyramid 1
/// yet") and a 2D disk went in as a flattened cylinder. REBORN_NOPRIMFROM: as before.
pub fn add_primitive(w: &mut Writer, library: Option<&[Writer]>, class: &str, name: &str) -> Option<u32> {
    const KINDS: [(&str, [u8; 4]); 9] = [
        ("C3dSphere", *b"sphr"), ("C3dCube", *b"cube"), ("C3dCone", *b"cone"), ("C3dCylinder", *b"cylr"), ("C3dPlane", *b"plne"),
        ("C3dSlab", *b"slab"), ("C3dPyramid", *b"pyra"), ("C3dSquare", *b"sqre"), ("C3dCircle", *b"circ"),
    ];
    if let Some(ib) = add_object_from(w, library, class, name) {
        return Some(ib);
    }
    let tag = KINDS.iter().find(|(c, _)| *c == class)?.1;
    if crate::envflag::flag("REBORN_NOPRIMFROM") {
        return None;
    }
    let from = KINDS.iter().map(|(c, _)| *c).find(|c| *c != class && w.instances().get(*c).is_some_and(|v| v.iter().any(|i| w.block(i.ib).len() == 640)))?;
    add_object_as(w, library, from, name, Some((class, tag)))
}

/// A new slab, written from a plane's record: the original's own new slab and new plane from
/// the same icon have the same 640-byte record but for name, pointers and height (real/sv_wat,
/// sv_cld, sv_gnd against ns_wa2, ns_cld, ns_gn2), the slab's class "C3dSlab" and its
/// root-list tag 'slab' where the plane has "C3dPlane" and 'plne'.
pub fn add_slab(w: &mut Writer, library: Option<&[Writer]>, name: &str) -> Option<u32> {
    add_object_as(w, library, "C3dPlane", name, Some(("C3dSlab", *b"slab")))
}

/// A new square spotlight, written from a parallel light's record. Real duck saved by the
/// original with a new square spotlight (real/sq_s) and with a new parallel light (real/par_s):
/// the two 852-byte records are the same but for their names and pointers, and so are their
/// class-list entries from byte 40; the square spotlight's class is "C3dPyrLightType" and its
/// root-list entry's second word 'pyrm' where the parallel light has "C3dCubeLight" and 'cube'.
/// No sample scene has a square spotlight to copy.
pub fn add_square_spotlight(w: &mut Writer, library: Option<&[Writer]>, name: &str) -> Option<u32> {
    add_object_as(w, library, "C3dCubeLight", name, Some(("C3dPyrLightType", *b"pyrm")))
}

/// Move the object whose record is block `ib` by `d`: its translation (t2, the three doubles
/// at 0x1c4) and the same three doubles in its position track's key. Real "Path 2" raised by
/// two Page Ups and saved (real/pathpgup) differs from its save before (real/pathlib2) only
/// in y at 0x1cc, 16.68 to 17.68, and the same double in its Obj_ePosition track. Returns
/// whether the track's key was found.
/// Add `d` to node `k` of a C3dPath record (100-byte nodes from 0x2bc, position the first three
/// doubles): a node dragged in the view (real/fpdrag: node 10 of real's own "Path 2" saved at
/// its dragged place, the other nodes and the translation unchanged).
pub fn move_path_node(w: &mut Writer, ib: u32, k: usize, d: [f64; 3]) -> bool {
    let mut rec = w.block(ib).to_vec();
    let o = 0x2bc + 0x64 * k;
    if rec.len() < o + 24 {
        return false;
    }
    let be = crate::br3::record_endian(&rec) == Some(false);
    for (j, dj) in d.iter().enumerate() {
        let a = o + 8 * j;
        let b: [u8; 8] = rec[a..a + 8].try_into().unwrap();
        let v = if be { f64::from_be_bytes(b) } else { f64::from_le_bytes(b) } + dj;
        rec[a..a + 8].copy_from_slice(&if be { v.to_be_bytes() } else { v.to_le_bytes() });
    }
    w.put_block(ib, &rec);
    true
}

pub fn translate_record(w: &mut Writer, ib: u32, d: [f64; 3]) -> bool {
    let mut rec = w.block(ib).to_vec();
    if rec.len() < OBJ_TRACKS + 4 {
        return false;
    }
    let be = crate::br3::record_endian(&rec) == Some(false);
    let old = rec[0x1c4..0x1dc].to_vec();
    for (k, dk) in d.iter().enumerate() {
        let o = 0x1c4 + 8 * k;
        let b: [u8; 8] = rec[o..o + 8].try_into().unwrap();
        let v = if be { f64::from_be_bytes(b) } else { f64::from_le_bytes(b) } + dk;
        rec[o..o + 8].copy_from_slice(&if be { v.to_be_bytes() } else { v.to_le_bytes() });
    }
    let new = rec[0x1c4..0x1dc].to_vec();
    let tp = if be { be32(&rec, OBJ_TRACKS) } else { le32(&rec, OBJ_TRACKS) };
    w.put_block(ib, &rec);
    let Some(t) = w.instances().get("Obj_ePosition").and_then(|v| v.iter().find(|i| i.ptr == tp).copied()) else { return false };
    let mut td = w.block(t.ib).to_vec();
    let Some(at) = td.windows(24).position(|x| x == old.as_slice()) else { return false };
    td[at..at + 24].copy_from_slice(&new);
    w.put_block(t.ib, &td);
    true
}

/// A block's payload, following the pieces of a chained block: each piece's header holds the
/// piece's length at +4 and the next piece's file offset at +8 (`br3::Composite::keep_objects`
/// reads class lists the same way). Paths.obp's Obj_eScale and Obj_eOrigin class lists are
/// chained; read as one run, their later entries were lost, so "Super 8 CrisCross"'s scale and
/// origin tracks (blocks 687 and 691) could not be found and the path was saved with a scale
/// pointer to nothing and another preset's position track as its origin (real Bryce opened the
/// file as an empty document, real/rp_new). The block is written back as one run.
/// REBORN_WRITER_NOCHAIN: one run, as before.
fn chained_payload(data: &[u8], off: usize, size: usize) -> Vec<u8> {
    let whole = || data[off + 12..off + 12 + size].to_vec();
    if crate::envflag::flag("REBORN_WRITER_NOCHAIN") {
        return whole();
    }
    let first = be32(data, off + 4) as usize;
    let link = be32(data, off + 8) as usize;
    if first >= size || link == 0 {
        return whole();
    }
    let mut out = Vec::with_capacity(size);
    let (mut o, mut n, mut guard) = (off, first, 0);
    loop {
        if o + 12 + n > data.len() {
            return whole();
        }
        out.extend_from_slice(&data[o + 12..o + 12 + n]);
        let link = be32(data, o + 8) as usize;
        if out.len() >= size || link == 0 || link + 12 > data.len() || guard > 64 {
            break;
        }
        o = link;
        n = (be32(data, o + 4) as usize).min(size - out.len());
        guard += 1;
    }
    if out.len() < size {
        return whole();
    }
    out
}

/// As `add_object_from`, the template always taken from `library`: a merged preset's own
/// record (a Paths.obp path with its nodes), not a record of that class already in the file.
/// `range`: the preset's block ids. A preset file is many documents saved one after another,
/// each with its own pointers, so one pointer names different records in different presets
/// (Paths.obp: 0x046c4ad8 is one preset's Origin track and another's Position track; taking
/// the wrong one left "Path 2" saved with a Position track as its origin and no scale track,
/// and real Bryce opened the file as an empty document, real/rp_new). The record that
/// template and its tracks point at is taken from inside the range when there is one there.
pub fn add_object_from_library(w: &mut Writer, library: &[Writer], class: &str, name: &str, range: Option<(u32, u32)>) -> Option<u32> {
    PREFER_RANGE.with(|r| r.set(range.filter(|_| !crate::envflag::flag("REBORN_PRESET_ANYPTR"))));
    let out = add_object_inner(w, Some(library), class, name, None, true);
    PREFER_RANGE.with(|r| r.set(None));
    out
}

thread_local! {
    static PREFER_RANGE: std::cell::Cell<Option<(u32, u32)>> = const { std::cell::Cell::new(None) };
}

fn add_object_as(w: &mut Writer, library: Option<&[Writer]>, class: &str, name: &str, write_as: Option<(&str, [u8; 4])>) -> Option<u32> {
    add_object_inner(w, library, class, name, write_as, false)
}

fn add_object_inner(w: &mut Writer, library: Option<&[Writer]>, class: &str, name: &str, write_as: Option<(&str, [u8; 4])>, lib_only: bool) -> Option<u32> {
    // Template file: this one if it has the class, else the first library file that does.
    let own = !lib_only && w.instances().contains_key(class);
    let src_owned;
    let src: &Writer = if own {
        src_owned = Writer { header: w.header.clone(), blocks: w.blocks.clone(), used: w.used.clone(), order: w.order.clone(), ntables: w.ntables, allocated: 0, anchor: None };
        &src_owned
    } else {
        // A template in the file's own byte order first. The duck is a Mac file, its records
        // big-endian ('base' at 0x114); a torus copied into it from the first library scene
        // with one, a Windows file ('esab'), made a file real Bryce 3D opens as an empty
        // untitled document (real/fo_tor), and one from a Mac scene opens (real/fo_tor2).
        // REBORN_ANYORDER_TEMPLATE: the first scene with the class, as before.
        let order_of = |x: &Writer, only: Option<&str>| {
            let inst = x.instances();
            inst.iter()
                .filter(|(c, _)| only.map_or(c.starts_with("C3d") && !c.contains("List"), |o| c.as_str() == o))
                .flat_map(|(_, v)| v.iter())
                .find_map(|i| {
                    let r = x.block(i.ib);
                    r.get(0x114..0x118).and_then(|t| if t == b"base" { Some(false) } else if t == b"esab" { Some(true) } else { None })
                })
        };
        let want = order_of(w, None);
        let lib = library?;
        lib.iter()
            .find(|l| !crate::envflag::flag("REBORN_ANYORDER_TEMPLATE") && want.is_some() && l.instances().contains_key(class) && order_of(l, Some(class)) == want)
            .or_else(|| lib.iter().find(|l| l.instances().contains_key(class)))?
    };
    let sinst = src.instances();
    let mut by_ptr: HashMap<u32, (String, Inst)> = sinst.iter().flat_map(|(c, v)| v.iter().map(move |i| (i.ptr, (c.clone(), *i)))).collect();
    if let Some((lo, hi)) = PREFER_RANGE.with(|r| r.get()) {
        for (c, v) in sinst.iter() {
            for i in v.iter().filter(|i| (lo..=hi).contains(&i.ib)) {
                by_ptr.insert(i.ptr, (c.clone(), *i));
            }
        }
    }
    let entry_of = |i: &Inst| src.block(i.list)[i.at..i.at + 60].to_vec();
    // Prefer a template whose material has no texture slots (a plain material carries over cleanly).
    let tagged = |m: &[u8]| [b"brtx", b"xtrb", b"pctx", b"xtcp"].iter().any(|t| m.windows(4).any(|x| x == *t));
    let cands = sinst.get(class)?;
    let template = *cands
        .iter()
        .min_by_key(|i| {
            let r = src.block(i.ib);
            let m = (r.len() >= OBJ_MATERIAL + 4).then(|| if crate::br3::record_endian(r) == Some(false) { be32(r, OBJ_MATERIAL) } else { le32(r, OBJ_MATERIAL) }).and_then(|p| by_ptr.get(&p)).map(|(_, mi)| src.block(mi.ib)).unwrap_or(&[]);
            (tagged(m) as u32, src.block(i.ia).len())
        })?;
    let winst = w.instances();
    let lists: Vec<u32> = ["C3dRootObjList", "C3dObjList"].iter().flat_map(|c| winst.get(*c).cloned().unwrap_or_default()).map(|i| i.ib).collect();
    w.anchor = w.order.iter().find_map(|c| match c {
        Err(id) if lists.contains(id) => Some(*id),
        _ => None,
    });
    let rec = src.block(template.ib).to_vec();
    if rec.len() < OBJ_TRACKS + 20 {
        return None;
    }
    // Pointers inside records and object-list entries are in the record's byte order: a Mac file
    // (duck.br3, "base" tags) holds them big-endian, so new objects in it were not saved (the root
    // list entry was never found, after the copies were already written).
    let be = crate::br3::record_endian(&rec) == Some(false);
    let r32 = |d: &[u8], o: usize| if be { be32(d, o) } else { le32(d, o) };
    let w32 = |d: &mut [u8], o: usize, v: u32| d[o..o + 4].copy_from_slice(&if be { v.to_be_bytes() } else { v.to_le_bytes() });
    // Pointers are opaque handles; new ones just have to be unique in the target file.
    let mut next_ptr = winst.values().flatten().map(|i| i.ptr).max().unwrap_or(0x100000).max(0x100000) + 0x100;
    let mut fresh = || {
        next_ptr += 0x100;
        next_ptr
    };
    let mut new_rec = rec.clone();
    if let Some((c, mt)) = by_ptr.get(&r32(&rec, OBJ_MATERIAL)).filter(|(c, _)| c == "C3dBaseMaterial") {
        let mut mrec = src.block(mt.ib).to_vec();
        // The copy is static and untextured unless it came from this same file.
        for o in (0x380..mrec.len().min(0x3d0)).step_by(4) {
            if by_ptr.get(&r32(&mrec, o)).is_some_and(|(c, _)| c.starts_with("Mat_e")) {
                mrec[o..o + 4].fill(0);
            }
        }
        if !own {
            for t in [b"brtx", b"xtrb", b"pctx", b"xtcp"] {
                let mut k = 0;
                while k + 8 <= mrec.len() {
                    if &mrec[k..k + 4] == t {
                        mrec[k + 4..k + 8].fill(0);
                    }
                    k += 4;
                }
            }
        }
        let p = fresh();
        add_instance_like(w, c, &entry_of(mt), p, mrec, None)?;
        w32(&mut new_rec, OBJ_MATERIAL, p);
    }
    for k in 0..5 {
        let o = OBJ_TRACKS + 4 * k;
        if let Some((c, tt)) = by_ptr.get(&r32(&rec, o)) {
            // The copy is not animated: each of its five tracks is taken from a track of the
            // same class in the source that has one key (for shear and origin, one holding
            // zeros) when the template's own has more. Real duck saved by the original with a
            // new object (real/famsave, lock1) gives it one-key tracks of 240, 228, 216, 216 and
            // 240 bytes; ours, copied from the duck's Sphere 1 with its two keys each, opened
            // in the original with the blue key dot of a motion path in the new sphere
            // (real/fo_sph2 .. fo_sph4). REBORN_NEWREC_TRACKS: the template's tracks, as before.
            let single = |d: &[u8]| crate::br3::track_nkeys(d) == 1 && (k < 3 || crate::br3::track_key_offsets(d).is_some_and(|(keys, vlen, _)| keys.iter().all(|&kk| d.get(kk..kk + vlen.min(24)).is_some_and(|v| v.iter().all(|b| *b == 0)))));
            let mut data = src.block(tt.ib).to_vec();
            if !single(&data) && !crate::envflag::flag("REBORN_NEWREC_TRACKS") {
                if let Some(alt) = sinst.get(c.as_str()).into_iter().flatten().map(|i| src.block(i.ib)).find(|d| single(d)) {
                    data = alt.to_vec();
                } else if let Some((_, vlen, le)) = crate::br3::track_key_offsets(&data).filter(|(_, v, _)| data.len() >= 192 + v) {
                    // No such track in the source: the template's own cut to its first key,
                    // shear and origin at zero. A new terrain copied from a library scene with
                    // one sheared terrain came back slanted when the file was opened, in the
                    // original too. REBORN_NEWREC_SHEAR: the template's, as before.
                    if !crate::envflag::flag("REBORN_NEWREC_SHEAR") {
                        data.truncate(192 + vlen);
                        data[8..12].copy_from_slice(&if le { 1u32.to_le_bytes() } else { 1u32.to_be_bytes() });
                        if k >= 3 {
                            data[192..192 + vlen.min(24)].fill(0);
                        }
                    }
                }
            }
            let p = fresh();
            add_instance_like(w, c, &entry_of(tt), p, data, None)?;
            w32(&mut new_rec, o, p);
        }
    }
    // The copy does not keep the template's Locked and Show Origin: bit 1 of words 0x10c and
    // 0x110 (br3::put_locked_bits) and bit 2 of 0x110. Real duck saved by the original with a
    // new sphere has 0 at 0x110 (real/famsave, lock1); ours, copied from the duck's Sphere 1
    // (0x110 = 4), opened in the original with the blue origin dot in the new sphere
    // (real/fo_sph2). REBORN_NEWREC_FLAGS: the template's bits, as before.
    // Nor its other display bits: a new sphere, ellipsoid or torus saved by the original has
    // 0x10c = 0x08000040 (| 1 selected) and 0x110 = 0 (real/famsave, lock1, tor_s); a torus
    // copied from a library scene with 0x10c = 0x08000060 and 0x110 = 0x10000050 opened in
    // the original drawn dotted (real/fo_tor2). Groups keep theirs but for those bits.
    if !crate::envflag::flag("REBORN_NEWREC_FLAGS") && new_rec.len() >= 0x114 {
        let plain = class != "C3dGroupType";
        let v = r32(&new_rec, 0x10c);
        w32(&mut new_rec, 0x10c, if plain { (v & 0xff00_0000) | 0x40 } else { v & !2 });
        let v = r32(&new_rec, 0x110);
        // A path keeps bit 0x00400000, which keeps it out of renders: every path real Bryce
        // writes has it, its own save of an added Paths preset too (real/pathlib2
        // probe_path.br3); ours, saved without it, rendered as a dark ribbon in real
        // (real/rp_rend). REBORN_PATH_CLEAR110: cleared like any object's, as before.
        let keep = if class == "C3dPath" && !crate::envflag::flag("REBORN_PATH_CLEAR110") { v & 0x0040_0000 } else { 0 };
        w32(&mut new_rec, 0x110, if plain { keep } else { v & !6 });
    }
    // A new torus's first matrix is the original's: a quarter the size and stood upright,
    // columns (0.25, 0, 0), (0, 0, -0.25), (0, 0.25, 0), with nothing at 0x164 (real/tor_s, the
    // duck saved by the original with a new torus: M2 the identity, t2 (0, 1, 0)). The record
    // holds a torus 8 across (tube 1 and ring 3 at 0x284 and 0x28c), so with the template's
    // matrix a new torus came back four times the size (real/fo_tor2).
    // REBORN_NEWTORUS_M1: the template's, as before.
    if class == "C3dTorusType" && new_rec.len() >= 0x17c && !crate::envflag::flag("REBORN_NEWTORUS_M1") {
        let m1: [f64; 9] = [0.25, 0.0, 0.0, 0.0, 0.0, -0.25, 0.0, 0.25, 0.0];
        for (k, v) in m1.iter().enumerate() {
            new_rec[0x11c + 8 * k..0x124 + 8 * k].copy_from_slice(&if be { v.to_be_bytes() } else { v.to_le_bytes() });
        }
        new_rec[0x164..0x17c].fill(0);
    }
    new_rec[8..40].fill(0);
    let nb = name.as_bytes();
    new_rec[8..8 + nb.len().min(31)].copy_from_slice(&nb[..nb.len().min(31)]);
    let obj_ptr = fresh();
    let ib = add_instance_like(w, write_as.map_or(class, |(c, _)| c), &entry_of(&template), obj_ptr, new_rec, Some(name))?;
    // Root object list entry (class and family tags) from wherever the template was listed.
    let mut entry = None;
    for lists in ["C3dRootObjList", "C3dObjList"] {
        for l in sinst.get(lists).into_iter().flatten() {
            let d = src.block(l.ib);
            for k in (12..d.len().saturating_sub(15)).step_by(16) {
                if r32(d, k + 8) == template.ptr {
                    entry = Some(d[k..k + 16].to_vec());
                }
            }
        }
    }
    let mut e = entry?;
    if let Some((_, tag)) = write_as {
        // The entry's second word is the class tag (the first, 'lght' for a light, its kind),
        // a four-character code in the record's byte order.
        e[4..8].copy_from_slice(&tag);
        if !be {
            e[4..8].reverse();
        }
    }
    w32(&mut e, 8, obj_ptr);
    e[12..16].fill(0);
    let root = w.instances().get("C3dRootObjList")?.first().copied()?;
    let mut rl = w.block(root.ib).to_vec();
    // The root list is in the file's own byte order, which a template from a library file
    // need not share: Paths.obp's records are little-endian ('esab' at 0x114), the duck's
    // big-endian. Its count and the new entry's four words were read and written in the
    // template's order, so the duck with "Path 2" saved opened in real Bryce as an empty
    // document (real/rp_duck). The file's order is that of its other object records.
    // REBORN_ROOT_TEMPLATEORDER: the template's order, as before.
    let file_be = if crate::envflag::flag("REBORN_ROOT_TEMPLATEORDER") {
        be
    } else {
        let inst = w.instances();
        inst.iter()
            .filter(|(c, _)| c.starts_with("C3d") && !c.contains("List"))
            .flat_map(|(_, v)| v.iter())
            .filter(|i| i.ib != ib)
            .find_map(|i| w.block(i.ib).get(0x114..0x118).and_then(|t| if t == b"base" { Some(true) } else if t == b"esab" { Some(false) } else { None }))
            .unwrap_or(be)
    };
    if file_be != be {
        for k in 0..4 {
            e[4 * k..4 * k + 4].reverse();
        }
    }
    let f32w = |d: &[u8], o: usize| if file_be { be32(d, o) } else { le32(d, o) };
    let n = f32w(&rl, 8);
    rl[8..12].copy_from_slice(&if file_be { (n + 1).to_be_bytes() } else { (n + 1).to_le_bytes() });
    rl.extend_from_slice(&e);
    w.put_block(root.ib, &rl);
    w.set_list_count(&root, n + 1);
    Some(ib)
}

/// Make the material of the light whose record is block `light` a new light's. Real duck saved
/// with a new radial light and with a new spotlight (real/rad_s, spot_s) has the same 976-byte
/// C3dBaseMaterial for both: words 0 and 4 = 1, 0x108 = 1, 0x10c = 0x10004; the colours at
/// 0x12c, 0x164, 0x19c and 0x20c white and the one at 0x1d4 (0.8, 0.8, 0.8); the values 1.0 at
/// 0x244, 0.1965 (0x3e49374c) at 0x26c and 0.5 at 0x2bc; 1.0 at 0x368, 0x36c, 0x370, 0x374 and
/// 0x37c and 0.75 at 0x380; nothing else from 0x108 on. A light's colour is multiplied by its
/// material's (br3.rs), so a copy of another light's material tinted the new one.
pub fn new_light_material(w: &mut Writer, light: u32) -> bool {
    new_material(w, light, true)
}

/// Give the object record at block `obj` (a copy made by `add_object_from`) the material the
/// original gives a new object: a new light's but for word 0x10c = 0x10000, the colour at 0x12c
/// (0.499, 0.499, 0.499: 0x3eff7cee) and nothing at 0x2bc (real/famsave, the duck saved by the
/// original with a new ellipsoid, against real/rad_s). A copy of the template's material showed
/// the duck's new sphere dark blue in the small preview once saved and opened again, grey before.
pub fn new_object_material(w: &mut Writer, obj: u32) -> bool {
    new_material(w, obj, false)
}

/// Give the object record at block `obj` (a copy made by `add_object_from`) the material
/// record `mat_id` of a preset library `src`, with the textures it uses. The original's save
/// of a new water plane and of a new cloud plane (real/ns_wa2, ns_cld) holds the preset's
/// material record from Waters&Liquids.mat / Clouds&Fogs.mat with bit 0x10000 set in word
/// 0x10c, 1.0 in the seven pairs of floats at 0x248 + 0x28 k (zeros in the library) and its
/// texture pointers renumbered, and the preset's 1588-byte texture record with a few words
/// from 0x578 to 0x59c and at 0x618 filled in (values worked out when the texture is
/// loaded, zeros or other values in the library: left as the library has them here).
/// In the preset's own byte order (real keeps it), and only when it has no picture textures.
pub fn preset_material_into(w: &mut Writer, obj: u32, src: &Writer, mat_id: u32) -> bool {
    let rec = w.block(obj).to_vec();
    let Some(le) = crate::br3::record_endian(&rec) else { return preset_fail(1) };
    if rec.len() < OBJ_MATERIAL + 4 {
        return preset_fail(2);
    }
    let p = if le { le32(&rec, OBJ_MATERIAL) } else { be32(&rec, OBJ_MATERIAL) };
    let winst = w.instances();
    let Some(mi) = winst.get("C3dBaseMaterial").and_then(|v| v.iter().find(|i| i.ptr == p).copied()) else { return preset_fail(3) };
    let sinst = src.instances();
    let Some(sm) = sinst.get("C3dBaseMaterial").and_then(|v| v.iter().find(|i| i.ib == mat_id).copied()) else { return preset_fail(4) };
    let mut m = src.block(sm.ib).to_vec();
    if m.len() < 0x384 {
        return preset_fail(5);
    }
    // The preset's byte order: by its texture tags when it has any ('xtrb' little-endian,
    // 'brtx' big-endian), which is sure where the guess from its values is not. It has to be
    // the object record's.
    let tagged = |t: &[u8; 4]| (0..m.len().saturating_sub(3)).step_by(4).any(|k| &m[k..k + 4] == t);
    let mle = if tagged(b"xtrb") || tagged(b"xtcp") { true } else if tagged(b"brtx") || tagged(b"pctx") { false } else { crate::br3::record_le("C3dBaseMaterial", &m) };
    // The record goes in in its own byte order, whatever the object's: real's save of a new
    // cloud plane in the big-endian duck (real/ns_cld) holds Clouds&Fogs.mat's little-endian
    // "LowSmogg2" material and textures byte for byte but for the words set below.
    // REBORN_PRESET_SAMEORDER: only when the orders agree, as before.
    if mle != le && crate::envflag::flag("REBORN_PRESET_SAMEORDER") {
        if crate::envflag::flag("REBORN_PRESET_LOG") {
            eprintln!("preset little-endian {mle}, object {le}, record {} bytes, head {:02x?}", rec.len(), &rec[..8.min(rec.len())]);
        }
        return preset_fail(6);
    }
    let r32 = |d: &[u8], o: usize| if mle { le32(d, o) } else { be32(d, o) };
    let put = |d: &mut [u8], o: usize, v: u32| d[o..o + 4].copy_from_slice(&if mle { v.to_le_bytes() } else { v.to_be_bytes() });
    let (tex_tag, pict_tag): (&[u8; 4], &[u8; 4]) = if mle { (b"xtrb", b"xtcp") } else { (b"brtx", b"pctx") };
    let mut slots = Vec::new();
    for k in (0..m.len().saturating_sub(7)).step_by(4) {
        if &m[k..k + 4] == pict_tag && r32(&m, k + 4) != 0 {
            return preset_fail(7);
        }
        if &m[k..k + 4] == tex_tag && r32(&m, k + 4) != 0 {
            slots.push(k + 4);
        }
    }
    let textures: HashMap<u32, Inst> = sinst.get("C3dTexture").into_iter().flatten().map(|i| (i.ptr, *i)).collect();
    if slots.iter().any(|&o| !textures.contains_key(&r32(&m, o))) {
        return preset_fail(8);
    }
    let mut next = winst.values().flatten().map(|i| i.ptr).max().unwrap_or(0x100000).max(0x100000) + 0x100;
    let mut renumbered: HashMap<u32, u32> = HashMap::new();
    for &o in &slots {
        let q = r32(&m, o);
        let np = match renumbered.get(&q) {
            Some(&n) => n,
            None => {
                let t = textures[&q];
                next += 0x100;
                let entry = src.block(t.list)[t.at..t.at + 60].to_vec();
                if add_instance_like(w, "C3dTexture", &entry, next, src.block(t.ib).to_vec(), None).is_none() {
                    return preset_fail(9);
                }
                renumbered.insert(q, next);
                next
            }
        };
        put(&mut m, o, np);
    }
    // The copy is not animated.
    let tracks: std::collections::HashSet<u32> = sinst.iter().filter(|(c, _)| c.starts_with("Mat_e")).flat_map(|(_, v)| v.iter().map(|i| i.ptr)).collect();
    for o in (0x380..m.len().min(0x3d0)).step_by(4) {
        if tracks.contains(&r32(&m, o)) {
            m[o..o + 4].fill(0);
        }
    }
    let v = r32(&m, 0x10c);
    put(&mut m, 0x10c, v | 0x10000);
    for k in 0..7 {
        for o in [0x248 + 0x28 * k, 0x24c + 0x28 * k] {
            if r32(&m, o) == 0 {
                put(&mut m, o, 1.0f32.to_bits());
            }
        }
    }
    w.put_block(mi.ib, &m);
    true
}

fn preset_fail(step: u32) -> bool {
    if crate::envflag::flag("REBORN_PRESET_LOG") {
        eprintln!("preset_material_into: gave up at check {step}");
    }
    false
}

fn new_material(w: &mut Writer, light: u32, is_light: bool) -> bool {
    let rec = w.block(light).to_vec();
    let Some(le) = crate::br3::record_endian(&rec) else { return false };
    if rec.len() < OBJ_MATERIAL + 4 {
        return false;
    }
    let p = if le { le32(&rec, OBJ_MATERIAL) } else { be32(&rec, OBJ_MATERIAL) };
    let Some(mi) = w.instances().get("C3dBaseMaterial").and_then(|v| v.iter().find(|i| i.ptr == p).copied()) else { return false };
    let mut m = w.block(mi.ib).to_vec();
    if m.len() < 0x384 {
        return false;
    }
    let mle = crate::br3::record_le("C3dBaseMaterial", &m);
    let put = |m: &mut [u8], o: usize, v: u32| m[o..o + 4].copy_from_slice(&if mle { v.to_le_bytes() } else { v.to_be_bytes() });
    m[0x108..].fill(0);
    for (o, v) in [(0x0, 1), (0x4, 1), (0x108, 1), (0x10c, if is_light { 0x10004 } else { 0x10000 })] {
        put(&mut m, o, v);
    }
    let one = 1.0f32.to_bits();
    for o in [0x12c, 0x164, 0x19c, 0x20c] {
        (0..3).for_each(|j| put(&mut m, o + 4 * j, one));
    }
    (0..3).for_each(|j| put(&mut m, 0x1d4 + 4 * j, 0.8f32.to_bits()));
    for (o, v) in [(0x244, one), (0x26c, 0x3e49374c), (0x2bc, 0.5f32.to_bits()), (0x368, one), (0x36c, one), (0x370, one), (0x374, one), (0x37c, one), (0x380, 0.75f32.to_bits())] {
        put(&mut m, o, v);
    }
    if !is_light {
        (0..3).for_each(|j| put(&mut m, 0x12c + 4 * j, 0x3eff_7cee));
        put(&mut m, 0x2bc, 0);
    }
    w.put_block(mi.ib, &m);
    true
}

/// Group the top-level objects whose records are blocks `members` under a new C3dGroupType named
/// `name` (copied from this file or the library, keeping that group's placement): the group joins
/// the root list, the members leave it for the group's own C3dObjList. Members keep their records;
/// the caller re-expresses their placements relative to the group (a re-import shows them grouped).
pub fn make_group(w: &mut Writer, library: Option<&[Writer]>, name: &str, members: &[u32]) -> Option<u32> {
    let inst = w.instances();
    let ptrs: Vec<u32> = members.iter().filter_map(|ib| inst.values().flatten().find(|i| i.ib == *ib).map(|i| i.ptr)).collect();
    if ptrs.len() < 2 {
        return None;
    }
    // An object list to copy the header and class entry from.
    let src_list = |src: &Writer| src.instances().get("C3dObjList").and_then(|v| v.first().copied()).map(|i| (src.block(i.ib)[..12].to_vec(), src.block(i.list)[i.at..i.at + 60].to_vec()));
    let (header, entry) = src_list(w).or_else(|| library?.iter().find_map(src_list))?;
    let gib = add_object_from(w, library, "C3dGroupType", name)?;
    let gptr = w.instances().values().flatten().find(|i| i.ib == gib)?.ptr;
    // Move the members' entries from the root list into the group's list.
    let root = w.instances().get("C3dRootObjList")?.first().copied()?;
    let rl = w.block(root.ib).to_vec();
    let mut keep = rl[..12].to_vec();
    let mut moved = Vec::new();
    for e in rl[12..].chunks(16) {
        if e.len() == 16 && ptrs.contains(&le32(e, 8)) {
            moved.extend_from_slice(e);
        } else {
            keep.extend_from_slice(e);
        }
    }
    let nm = (moved.len() / 16) as u32;
    if nm < 2 {
        return None;
    }
    let nk = ((keep.len() - 12) / 16) as u32;
    keep[8..12].copy_from_slice(&nk.to_le_bytes());
    w.put_block(root.ib, &keep);
    w.set_list_count(&root, nk);
    let mut list = header;
    list[8..12].copy_from_slice(&nm.to_le_bytes());
    list.extend_from_slice(&moved);
    // The list must follow its members and the group record: lay it out just before the root list.
    w.anchor = Some(root.ib);
    let lib = add_instance_like(w, "C3dObjList", &entry, gptr, list, None)?;
    let li = w.instances().get("C3dObjList")?.iter().find(|i| i.ib == lib).copied()?;
    w.set_list_count(&li, nm);
    Some(gib)
}

/// Ungroup a group from the file (real/ugrp2, arrangingobjectscompleted's Group 4): the group's
/// entry in the list that holds it is replaced by its members' entries, its own member list is
/// emptied (its record stays, unreferenced, as Bryce's deletes leave records), and members that
/// are groups get its placement folded into theirs. Object members are re-placed by
/// `br3::save_edits` once the file is read again. False when the group is not found.
pub fn ungroup(w: &mut Writer, gptr: u32) -> bool {
    let inst = w.instances();
    let Some(own) = inst.get("C3dObjList").and_then(|v| v.iter().find(|i| i.ptr == gptr)).copied() else { return false };
    let Some(grec) = inst.get("C3dGroupType").and_then(|v| v.iter().find(|i| i.ptr == gptr)).copied() else { return false };
    let ol = w.block(own.ib).to_vec();
    if ol.len() < 12 {
        return false;
    }
    let members: Vec<u8> = ol[12..].chunks(16).filter(|e| e.len() == 16).flatten().copied().collect();
    let ptrs: Vec<u32> = members.chunks(16).map(|e| le32(e, 8)).collect();
    let mut done = false;
    for lists in ["C3dRootObjList", "C3dObjList"] {
        for l in inst.get(lists).cloned().into_iter().flatten() {
            if done || l.ib == own.ib {
                continue;
            }
            let d = w.block(l.ib).to_vec();
            if d.len() < 12 || !d[12..].chunks(16).any(|e| e.len() == 16 && le32(e, 8) == gptr) {
                continue;
            }
            let (mut out, mut n) = (d[..12].to_vec(), 0u32);
            for e in d[12..].chunks(16) {
                if e.len() == 16 && le32(e, 8) == gptr {
                    out.extend_from_slice(&members);
                    n += ptrs.len() as u32;
                } else {
                    n += (e.len() == 16) as u32;
                    out.extend_from_slice(e);
                }
            }
            out[8..12].copy_from_slice(&n.to_le_bytes());
            w.put_block(l.ib, &out);
            w.set_list_count(&l, n);
            done = true;
        }
    }
    if !done {
        return false;
    }
    let mut empty = ol[..12].to_vec();
    empty[8..12].copy_from_slice(&0u32.to_le_bytes());
    w.put_block(own.ib, &empty);
    w.set_list_count(&own, 0);
    let parent = w.block(grec.ib).to_vec();
    for c in inst.get("C3dGroupType").into_iter().flatten().filter(|i| ptrs.contains(&i.ptr)) {
        let mut d = w.block(c.ib).to_vec();
        if crate::br3::fold_group_placement(&mut d, &parent) {
            w.put_block(c.ib, &d);
        }
    }
    true
}

/// Set the saved-selection bit of every group record: on for the groups in `sel`, off for the
/// others (real/gsel: a selected group is saved as the group's bit alone).
pub fn set_groups_selected(w: &mut Writer, sel: &[u32]) {
    let inst = w.instances();
    for g in inst.get("C3dGroupType").into_iter().flatten() {
        let mut d = w.block(g.ib).to_vec();
        let on = sel.contains(&g.ptr);
        if crate::br3::group_selected_bit(&d).is_none_or(|b| b == on) {
            continue;
        }
        crate::br3::put_group_selected_bit(&mut d, on);
        w.put_block(g.ib, &d);
    }
}

/// Remove the object whose record is block `ib` from the scene's object lists (its records stay in
/// the file, unreferenced, as Bryce's own deletes leave them).
pub fn remove_object(w: &mut Writer, ib: u32) {
    let inst = w.instances();
    let Some(ptr) = inst.values().flatten().find(|i| i.ib == ib).map(|i| i.ptr) else { return };
    for lists in ["C3dRootObjList", "C3dObjList"] {
        for l in inst.get(lists).cloned().into_iter().flatten() {
            let d = w.block(l.ib).to_vec();
            if d.len() < 12 {
                continue;
            }
            let mut out = d[..12].to_vec();
            let mut n = 0u32;
            for e in d[12..].chunks(16) {
                if e.len() == 16 && le32(e, 8) == ptr {
                    continue;
                }
                if e.len() == 16 {
                    n += 1;
                }
                out.extend_from_slice(e);
            }
            if out.len() != d.len() {
                out[8..12].copy_from_slice(&n.to_le_bytes());
                w.put_block(l.ib, &out);
                w.set_list_count(&l, n);
            }
        }
    }
    // Free the class-list slot (only on request: freeing it shifts how later entries are read,
    // which moved grouped objects; Bryce's own deletes leave the slot and record in place).
    if let Some(i) = inst.values().flatten().find(|i| i.ib == ib).copied().filter(|_| crate::envflag::flag("REBORN_FREESLOT")) {
        let mut lb = w.block(i.list).to_vec();
        lb[i.at..i.at + 60].fill(0);
        w.put_block(i.list, &lb);
        w.bump_count(i.list, -1);
    }
}

#[cfg(test)]
mod tests {
    /// Re-serialising an untouched file reproduces it exactly (REBORN_SCENES = folder of .br3).
    #[test]
    fn identity() {
        let Ok(dir) = std::env::var("REBORN_SCENES") else { return };
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("br3")) {
                let d = std::fs::read(&p).unwrap();
                let w = super::Writer::new(d.clone()).unwrap();
                let out = w.serialize();
                if out != d {
                    let first = out.iter().zip(&d).position(|(a, b)| a != b);
                    let f = first.unwrap_or(0) & !3;
                    panic!("{}: differs (len {} vs {}, first diff {:?}: ours {:02x?} theirs {:02x?})", p.display(), out.len(), d.len(), first, &out[f..f + 8], &d[f..f + 8]);
                }
                n += 1;
            }
        }
        eprintln!("{n} files identical");
    }
}

/// Empty a scene for use as a new document: every object and light leaves the scene's lists
/// (cameras, sky, sun and document settings stay).
pub fn strip_scene(w: &mut Writer) {
    const GONE: &[&str] = &[
        "C3dTorusType", "C3dSphere", "C3dCube", "C3dSlab", "C3dCylinder", "C3dCone", "C3dPlane", "C3dHeightField", "C3dTriMeshType2",
        "C3dSphereLight", "C3dConeLight", "C3dCubeLight", "C3dParallelLight", "C3dGroupType", "C3dObjList", "C3dPyramid", "C3dDisk", "C3dCircle", "C3dSquare",
    ];
    let inst = w.instances();
    // Root list keeps only the cameras.
    if let Some(root) = inst.get("C3dRootObjList").and_then(|v| v.first().copied()) {
        let d = w.block(root.ib).to_vec();
        let mut out = d[..12].to_vec();
        let mut n = 0u32;
        for e in d[12..].chunks(16) {
            if e.len() == 16 && (&e[..4] == b"rmac" || &e[..4] == b"camr") {
                out.extend_from_slice(e);
                n += 1;
            }
        }
        out[8..12].copy_from_slice(&n.to_le_bytes());
        w.put_block(root.ib, &out);
        w.set_list_count(&root, n);
    }
    // Every shape, light and group instance leaves its class list (records stay as orphans).
    for (class, list) in w.classes() {
        if !GONE.contains(&class.as_str()) {
            continue;
        }
        let mut lb = w.block(list).to_vec();
        for e in lb.chunks_mut(60) {
            e.fill(0);
        }
        w.put_block(list, &lb);
    }
    let _ = inst;
}

/// The original's new document, built in a copy of `template` (any scene file: it gives the
/// container and the two cloud textures). File > New in the original, saved at once
/// (real/nd_save/newdoc.br3), holds 73 records: the sky with its 35 tracks, the sun with 3,
/// sixteen cameras (perspective, the six sides, director and eight memory dots; the perspective
/// camera with its nine tracks), and a ground plane "Plane 1" with its material and five tracks,
/// a root list of the cameras then the plane, and a 640 x 480 document block. Their values are
/// in `newdoc_table` (made by the example `newdocgen`); pointers are given anew here. Everything
/// the template had of those classes, and its shapes, lights and groups, leaves the lists.
pub fn default_document(template: &Writer) -> Option<Writer> {
    use crate::newdoc_table::{DOC, DOC_LEN, RECS, ROOT};
    let mut w = Writer::new(template.serialize())?;
    strip_scene(&mut w);
    // The cloud textures, by name, before anything is added.
    let textures: HashMap<String, u32> = w
        .instances()
        .get("C3dTexture")
        .into_iter()
        .flatten()
        .map(|i| {
            let e = &w.block(i.list)[i.at..i.at + 60];
            (String::from_utf8_lossy(e[12..40].split(|&b| b == 0).next().unwrap_or(&[])).into_owned(), i.ptr)
        })
        .collect();
    let mut next = w.instances().values().flatten().map(|i| i.ptr).max().unwrap_or(0x100000).max(0x100000) + 0x100;
    // The template's own records of these classes leave their lists.
    let mine: std::collections::HashSet<&str> = RECS.iter().map(|r| r.class).collect();
    for (class, list) in w.classes() {
        if mine.contains(class.as_str()) {
            let n = w.block(list).len();
            w.put_block(list, &vec![0u8; n]);
            w.bump_count(list, i32::MIN / 2);
        }
    }
    let ptrs: Vec<u32> = RECS
        .iter()
        .map(|_| {
            next += 0x100;
            next
        })
        .collect();
    for (k, r) in RECS.iter().enumerate() {
        let mut d = vec![0u8; r.len];
        for &(o, v) in r.words {
            d[o as usize..o as usize + 4].copy_from_slice(&v.to_le_bytes());
        }
        for &(o, t) in r.ptrs {
            d[o as usize..o as usize + 4].copy_from_slice(&ptrs[t as usize].to_le_bytes());
        }
        for &(o, name) in r.tex {
            d[o as usize..o as usize + 4].copy_from_slice(&textures.get(name).copied().unwrap_or(0).to_le_bytes());
        }
        let mut entry = vec![0u8; 60];
        entry[12..].copy_from_slice(&r.entry);
        let name = String::from_utf8_lossy(r.entry[..28].split(|&b| b == 0).next().unwrap_or(&[])).into_owned();
        if add_instance_like(&mut w, r.class, &entry, ptrs[k], d, Some(&name)).is_none() {
            eprintln!("default_document: no room for record {k} ({})", r.class);
            return None;
        }
    }
    let Some(root) = w.instances().get("C3dRootObjList").and_then(|v| v.first().copied()) else {
        eprintln!("default_document: the template has no root list");
        return None;
    };
    let mut out = Vec::with_capacity(12 + 16 * ROOT.len());
    for v in [1u32, 1, ROOT.len() as u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for (tags, k) in ROOT {
        out.extend_from_slice(tags);
        out.extend_from_slice(&ptrs[*k as usize].to_le_bytes());
        out.extend_from_slice(&[0; 4]);
    }
    w.put_block(root.ib, &out);
    w.set_list_count(&root, ROOT.len() as u32);
    // The document block, in the byte order the template keeps it in.
    let doc = w.blocks.iter().find_map(|(&id, d)| {
        if !(64..=416).contains(&d.len()) {
            return None;
        }
        [false, true].into_iter().find(|&le| {
            let rd = |o: usize| if le { le32(d, o) } else { be32(d, o) };
            rd(56) & !0x6000 == 0x3bf && (16..=8192).contains(&rd(0)) && (16..=8192).contains(&rd(4))
        }).map(|le| (id, le))
    });
    if let Some((id, le)) = doc {
        let mut d = vec![0u8; DOC_LEN];
        for &(o, v) in DOC {
            d[o as usize..o as usize + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        }
        w.put_block(id, &d);
    }
    Some(w)
}

/// The settings of the document the original starts with when no scene is given, written over
/// those of `default_document` (which are File > New's). The original's start-up document
/// saved untouched (real/nsave1/empty.br3) differs from ours' built one in nine words of the
/// settings block and nothing else that renders: 480 x 360 (words 0..3, 6, 7), the render flag
/// word 0x23bf (word 14: 0x2000, the antialiasing sweep), and 1 in words 20 and 22 (normal
/// antialiasing, which samples at the pixel's corner, and word 22, meaning not known). With them ours'
/// document renders as the original's does (see docs/ui.md).
pub fn start_document(w: &mut Writer) {
    let doc = w.blocks.iter().find_map(|(&id, d)| {
        if !(92..=416).contains(&d.len()) {
            return None;
        }
        [false, true].into_iter().find(|&le| {
            let rd = |o: usize| if le { le32(d, o) } else { be32(d, o) };
            rd(56) & !0x6000 == 0x3bf && (16..=8192).contains(&rd(0)) && (16..=8192).contains(&rd(4))
        }).map(|le| (id, le, d.clone()))
    });
    if let Some((id, le, mut d)) = doc {
        for (k, v) in [(0usize, 480u32), (1, 360), (2, 480), (3, 360), (6, 360), (7, 480), (14, 0x23bf), (20, 1), (22, 1)] {
            d[4 * k..4 * k + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        }
        w.put_block(id, &d);
    }
}

/// Scene files to borrow object templates from: REBORN_TEMPLATES, else the "scenes" folders next
/// to the Bryce install. Only the user's own files are read; nothing is embedded in Bryce Reborn.
pub fn library(bryce: &std::path::Path) -> Vec<Writer> {
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("REBORN_TEMPLATES").map(|d| vec![d.into()]).unwrap_or_default();
    if let Some(parent) = bryce.parent() {
        for n in ["scenes", "Scenes", "Tutorial", "Samples"] {
            dirs.push(parent.join(n));
        }
    }
    let mut out = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("br3"))).collect();
        files.sort();
        for f in files.into_iter().take(80) {
            if let Some(w) = std::fs::read(&f).ok().and_then(Writer::new) {
                out.push(w);
            }
        }
    }
    out
}

impl Writer {
    pub fn has_class(&self, class: &str) -> bool {
        self.instances().contains_key(class)
    }
}
