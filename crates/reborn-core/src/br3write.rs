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

use glam::{DMat3, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};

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
    blocks: HashMap<u32, Arc<Vec<u8>>>,
    used: BTreeSet<u32>,
    /// Layout order: Ok(table index) or Err(block id).
    order: Vec<Result<usize, u32>>,
    ntables: usize,
    /// New blocks are laid out just before this block (records must precede the lists that point
    /// at them: Bryce resolves pointers in file order).
    pub(crate) anchor: Option<u32>,
    /// Highest id allocated by this writer (the header's "last id" field must cover it).
    allocated: u32,
    /// `instances` as it was last made, while no class list or the registry has changed.
    index: Mutex<Option<Arc<Index>>>,
}

/// In a fixed order, so that the same steps give the same file each time.
type Instances = BTreeMap<String, Vec<Inst>>;

#[derive(Clone)]
struct Index {
    all: Arc<Instances>,
    /// The class lists' classes.
    lists: HashMap<u32, String>,
}

/// A copy to read from while the first is written to; the blocks are shared.
impl Clone for Writer {
    fn clone(&self) -> Writer {
        Writer { header: self.header.clone(), blocks: self.blocks.clone(), used: self.used.clone(), order: self.order.clone(), ntables: self.ntables, anchor: None, allocated: 0, index: Mutex::new(self.index.lock().unwrap().clone()) }
    }
}

/// One class instance: runtime pointer, header block id, record block id, and where its entry sits
/// in the class list (list block id, byte offset).
#[derive(Clone, Copy, Debug, PartialEq)]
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
        // A table has 128 entries, or a multiple of it: Boolean Objects.obp's second has 256,
        // Tutorial.obp one of 768. Read as 128 each, everything behind such a table had another
        // block's data (real/pa7: "Boolean Lesson #4" came in without its group). They are written
        // back as tables of 128. REBORN_WRITER_TABLE128: 128 each, as before.
        let old = crate::envflag::flag("REBORN_WRITER_TABLE128");
        while t != 0 && t + 12 <= data.len() && tables.len() < 4096 {
            let n = if old { 128 } else { be32(&data, t + 4) as usize / 12 };
            if t + 12 + 12 * n > data.len() {
                break;
            }
            // (file offset of the table, of its entries from the k-th on)
            tables.extend((0..n.div_ceil(128).max(1)).map(|k| (t, t + 12 + 1536 * k, n.saturating_sub(128 * k).min(128))));
            t = be32(&data, t + 8) as usize;
        }
        let mut blocks = HashMap::new();
        let mut used = BTreeSet::new();
        let mut chunks: Vec<(usize, Result<usize, u32>)> = tables.iter().enumerate().map(|(i, t)| (t.0, Ok(i))).collect();
        for (ti, &(_, from, n)) in tables.iter().enumerate() {
            for j in 0..n {
                let e = from + 12 * j;
                let id = (ti * 128 + j + 1) as u32;
                let (flag, sz, off) = (be32(&data, e), be32(&data, e + 4) as usize, be32(&data, e + 8) as usize);
                if flag != 0 || sz != 0 {
                    used.insert(id);
                }
                if sz > 0 && off + 12 + sz <= data.len() {
                    blocks.insert(id, Arc::new(chained_payload(&data, off, sz)));
                    chunks.push((off, Err(id)));
                }
            }
        }
        chunks.sort_by_key(|c| c.0);
        Some(Writer { header: data[..FIRST_TABLE].to_vec(), blocks, used, order: chunks.into_iter().map(|c| c.1).collect(), ntables: tables.len(), allocated: 0, anchor: None, index: Mutex::new(None) })
    }

    /// The ids of the blocks in the order they lie in the file.
    pub fn layout(&self) -> Vec<u32> {
        self.order.iter().filter_map(|o| o.err()).collect()
    }

    /// The ids of the blocks there are.
    pub fn ids(&self) -> Vec<u32> {
        self.blocks.keys().copied().collect()
    }

    pub fn block(&self, id: u32) -> &[u8] {
        self.blocks.get(&id).map_or(&[], |b| b.as_slice())
    }

    /// Replace (or create) a block's payload; new blocks go at the end of the file.
    pub fn put_block(&mut self, id: u32, payload: &[u8]) {
        self.used.insert(id);
        self.touch(id, payload);
        if payload.is_empty() {
            if self.blocks.remove(&id).is_some() {
                self.order.retain(|c| *c != Err(id));
            }
            return;
        }
        if self.blocks.insert(id, Arc::new(payload.to_vec())).is_none() {
            match self.anchor.and_then(|a| self.order.iter().position(|c| *c == Err(a))) {
                Some(at) => self.order.insert(at, Err(id)),
                None => self.order.push(Err(id)),
            }
        }
    }

    /// Give block `old`'s layout slot to block `new` (new id, same place in the file).
    pub fn move_id(&mut self, old: u32, new: u32) {
        *self.index.lock().unwrap() = None;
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
        let id = self.used.last().copied().unwrap_or(0) + 1;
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
                let mut w2 = Writer { allocated: self.allocated, ..self.clone() };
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
    /// Made once and kept: storm's 440 objects duplicated asked for it a hundred thousand times.
    pub fn instances(&self) -> Arc<Instances> {
        let mut index = self.index.lock().unwrap();
        if let Some(i) = &*index {
            debug_assert!(*i.all == self.read_instances().0, "the kept instances are not the file's");
            return i.all.clone();
        }
        let (out, lists) = self.read_instances();
        let all = Arc::new(out);
        *index = Some(Arc::new(Index { all: all.clone(), lists }));
        all
    }

    fn read_instances(&self) -> (Instances, HashMap<u32, String>) {
        let mut out = Instances::new();
        let mut lists = HashMap::new();
        for (class, list) in self.classes() {
            lists.insert(list, class.clone());
            let lb = self.block(list);
            let live: Vec<Inst> = lb.chunks_exact(60).enumerate().filter(|(_, e)| be32(e, 0) != 0).map(|(k, e)| Inst { ptr: be32(e, 0), ia: be32(e, 4), ib: be32(e, 8), list, at: 60 * k }).collect();
            if !live.is_empty() {
                out.entry(class).or_default().extend(live);
            }
        }
        (out, lists)
    }

    pub fn instances_owned(&self) -> Instances {
        (*self.instances()).clone()
    }

    /// Block `id` is about to be `new`: what is known of the instances holds unless it is the
    /// registry or a class list with other entries.
    fn touch(&mut self, id: u32, new: &[u8]) {
        let old = self.blocks.get(&id).cloned();
        let index = self.index.get_mut().unwrap();
        let Some(i) = index else { return };
        let entry = |d: &[u8], k: usize| d.get(60 * k..60 * k + 12).map_or([0; 12], |e| <[u8; 12]>::try_from(e).unwrap());
        let changed = |old: &[u8]| (0..old.len().max(new.len()) / 60).any(|k| entry(old, k) != entry(new, k));
        if id == REGISTRY_BLOCK || i.lists.contains_key(&id) && old.is_none_or(|o| changed(&o)) {
            *index = None;
        }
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
        // The one new entry is put into what is known, where it stands in the list.
        let known = self.index.get_mut().unwrap().take();
        self.put_block(template.list, &lb);
        if let Some(mut k) = known.filter(|k| k.lists.contains_key(&template.list) && ptr != 0) {
            let class = k.lists[&template.list].clone();
            let i = Inst { ptr, ia, ib, list: template.list, at };
            let all = &mut Arc::make_mut(&mut k).all;
            let v = Arc::make_mut(all).entry(class).or_default();
            // Two lists of one class: in the registry's order, so from scratch.
            if v.iter().all(|x| x.list == template.list) {
                v.insert(v.partition_point(|x| x.at < at), i);
                *self.index.get_mut().unwrap() = Some(k);
            }
        }
    }

    /// Lay block `ib` out just before `at`, with its instance's empty header block.
    fn move_before(&mut self, ib: u32, at: u32) {
        for id in [ib - 1, ib] {
            if let Some(k) = self.order.iter().position(|o| *o == Err(id)) {
                let o = self.order.remove(k);
                let to = self.order.iter().position(|o| *o == Err(at)).unwrap_or(self.order.len());
                self.order.insert(to, o);
            }
        }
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
        // An imported model likewise (`br3::mesh_record`). REBORN_NOMESHSAVE: not saved, as before.
        Shape::Mesh(m) if m.primitive.is_none() && !m.tris.is_empty() && !crate::envflag::flag("REBORN_NOMESHSAVE") => "C3dTriMeshType2",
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
    const KINDS: [(&str, [u8; 4]); 10] = [
        ("C3dSphere", *b"sphr"), ("C3dCube", *b"cube"), ("C3dCone", *b"cone"), ("C3dCylinder", *b"cylr"), ("C3dPlane", *b"plne"),
        ("C3dSlab", *b"slab"), ("C3dPyramid", *b"pyra"), ("C3dSquare", *b"sqre"), ("C3dCircle", *b"circ"),
        // A mesh record is the same 640 bytes and its own part after them (`br3::mesh_record`).
        ("C3dTriMeshType2", *b"tmsh"),
    ];
    // A template of the file's byte order or none: with one of the other order in it the original
    // opens the file as an empty document (real/fo_tor). No scene of Windows make has a mesh, so
    // a stone or a model saved in one took a Mac record, and the second one there was lost.
    // REBORN_ANYORDER_TEMPLATE: the first scene with the class, as before.
    let kind = KINDS.iter().find(|(c, _)| *c == class);
    let want = record_order(w, None);
    let fits = crate::envflag::flag("REBORN_ANYORDER_TEMPLATE") || crate::envflag::flag("REBORN_NOPRIMFROM") || want.is_none() || kind.is_none()
        || record_order(w, Some(class)) == want || library.is_some_and(|l| l.iter().any(|x| record_order(x, Some(class)) == want));
    if fits {
        if let Some(ib) = add_object_from(w, library, class, name) {
            return Some(ib);
        }
    }
    let tag = kind?.1;
    if crate::envflag::flag("REBORN_NOPRIMFROM") {
        return None;
    }
    let from = KINDS.iter().map(|(c, _)| *c).find(|c| *c != class && w.instances().get(*c).is_some_and(|v| v.iter().any(|i| w.block(i.ib).len() == 640)));
    let Some(from) = from else { return if fits { None } else { add_object_from(w, library, class, name) } };
    add_object_as(w, library, from, name, Some((class, tag)))
}

/// The byte order of the object records of a file, or of those of one class (`Some(false)`: Mac).
fn record_order(w: &Writer, only: Option<&str>) -> Option<bool> {
    let inst = w.instances();
    inst.iter()
        .filter(|(c, _)| only.map_or(c.starts_with("C3d") && !c.contains("List"), |o| c.as_str() == o))
        .flat_map(|(_, v)| v.iter())
        .find_map(|i| w.block(i.ib).get(0x114..0x118).and_then(|t| if t == b"base" { Some(false) } else if t == b"esab" { Some(true) } else { None }))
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
        src_owned = w.clone();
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
    let mut by_ptr: HashMap<u32, Vec<(String, Inst)>> = HashMap::new();
    for (c, v) in sinst.iter() {
        for i in v {
            by_ptr.entry(i.ptr).or_default().push((c.clone(), *i));
        }
    }
    if let Some((lo, hi)) = PREFER_RANGE.with(|r| r.get()) {
        by_ptr.values_mut().for_each(|v| v.sort_by_key(|(_, i)| (lo..=hi).contains(&i.ib)));
    }
    let named = |of: &str, at: usize, p: u32| by_ptr.get(&p).and_then(|v| v.iter().rev().find(|(c, _)| crate::br3::belongs(of, at, c)));
    let entry_of = |i: &Inst| src.block(i.list)[i.at..i.at + 60].to_vec();
    // Prefer a template whose material has no texture slots (a plain material carries over cleanly).
    let tagged = |m: &[u8]| [b"brtx", b"xtrb", b"pctx", b"xtcp"].iter().any(|t| m.windows(4).any(|x| x == *t));
    let cands = sinst.get(class)?;
    let template = *cands
        .iter()
        .min_by_key(|i| {
            let r = src.block(i.ib);
            let m = (r.len() >= OBJ_MATERIAL + 4).then(|| if crate::br3::record_endian(r) == Some(false) { be32(r, OBJ_MATERIAL) } else { le32(r, OBJ_MATERIAL) }).and_then(|p| named(class, OBJ_MATERIAL, p)).map(|(_, mi)| src.block(mi.ib)).unwrap_or(&[]);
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
    // A group's record may have no tag: with calypso's, heirspinner's or vlx's own as the template,
    // Mac files, no new group could be made (real/hx4). REBORN_TEMPLATE_TAGORDER: the tag only.
    let be = if crate::envflag::flag("REBORN_TEMPLATE_TAGORDER") { crate::br3::record_endian(&rec) } else { endian_at(src, template.ib) } == Some(false);
    let r32 = |d: &[u8], o: usize| if be { be32(d, o) } else { le32(d, o) };
    let w32 = |d: &mut [u8], o: usize, v: u32| d[o..o + 4].copy_from_slice(&if be { v.to_be_bytes() } else { v.to_le_bytes() });
    // Pointers are opaque handles; new ones just have to be unique in the target file.
    let mut next_ptr = winst.values().flatten().map(|i| i.ptr).max().unwrap_or(0x100000).max(0x100000) + 0x100;
    let mut fresh = || {
        next_ptr += 0x100;
        next_ptr
    };
    let mut new_rec = rec.clone();
    if let Some((c, mt)) = named(class, OBJ_MATERIAL, r32(&rec, OBJ_MATERIAL)).filter(|(c, _)| c == "C3dBaseMaterial") {
        let mut mrec = src.block(mt.ib).to_vec();
        // The copy is static and untextured unless it came from this same file.
        for o in (0x380..mrec.len().min(0x3d0)).step_by(4) {
            if named("C3dBaseMaterial", o, r32(&mrec, o)).is_some_and(|(c, _)| c.starts_with("Mat_e")) {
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
        if let Some((c, tt)) = named(class, o, r32(&rec, o)) {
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
                        // Nor its time map, whose length is in word 4, or its play mode.
                        data[16..24].fill(0);
                        if k >= 3 {
                            data[192..192 + vlen.min(24)].fill(0);
                        }
                    }
                }
            }
            // Word 4 is 1 in every track the original writes for a new thing (real/famsave, na1 to na7);
            // old files' own have 0. REBORN_NEWREC_TRACKWORD: the template's, as before.
            if let Some((_, _, le)) = crate::br3::track_key_offsets(&data).filter(|_| !crate::envflag::flag("REBORN_NEWREC_TRACKWORD")) {
                data[4..8].copy_from_slice(&if le { 1u32.to_le_bytes() } else { 1u32.to_be_bytes() });
                // And a new Orient track has a word 0 after its quaternion, which old files' lack.
                if data.len() == 224 && c == "Obj_eOrient" {
                    data.extend([0; 4]);
                }
            }
            let p = fresh();
            add_instance_like(w, c, &entry_of(tt), p, data, None)?;
            w32(&mut new_rec, o, p);
        } else if !crate::envflag::flag("REBORN_NEWREC_NOTRACKS") {
            // The template has none (the libraries' square and parallel lights): every new thing of
            // the original's has its five, one key each (real/na6, na7).
            let one = 1f64.to_be_bytes();
            let v = match k {
                1 => [&[0; 24][..], &one, &[0; 4]].concat(),
                2 => [one; 3].concat(),
                3 => vec![0; 24],
                _ => vec![0; 48],
            };
            let p = fresh();
            let class = ["Obj_ePosition", "Obj_eOrient", "Obj_eScale", "Obj_eShear", "Obj_eOrigin"][k];
            add_instance_like(w, class, &entry_of(&template), p, crate::tracks::Track::single(0.0, v, false).bytes(), None)?;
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

/// An object list's entries as numbers: the object's tag in two words, its pointer, and its pointer
/// again when it has a list of its own. A list is in the byte order of the computer that saved the
/// file; Mac files such as the samples' duck are big-endian, which delete, group and ungroup read
/// as little-endian, so a deleted object was back when the file was opened again.
/// REBORN_LISTS_LE: always little-endian, as before.
fn list_entries(d: &[u8]) -> Vec<[u32; 4]> {
    let be = list_be(d);
    d.get(12..).unwrap_or(&[]).chunks_exact(16).map(|e| std::array::from_fn(|k| if be { be32(e, 4 * k) } else { le32(e, 4 * k) })).collect()
}

/// Whether a list's words are big-endian (its first word is 1).
fn list_be(d: &[u8]) -> bool {
    d.len() >= 4 && d[..4] == [0, 0, 0, 1] && !crate::envflag::flag("REBORN_LISTS_LE")
}

/// Write `entries` as the list `l` (`head`: the list block to take the header and byte order from).
fn put_list(w: &mut Writer, l: &Inst, head: &[u8], entries: &[[u32; 4]]) {
    w.put_block(l.ib, &list_block(head, entries));
    w.set_list_count(l, entries.len() as u32);
}

fn list_block(head: &[u8], entries: &[[u32; 4]]) -> Vec<u8> {
    let be = list_be(head);
    let bytes = |v: u32| if be { v.to_be_bytes() } else { v.to_le_bytes() };
    let mut out = head[..12].to_vec();
    out[8..12].copy_from_slice(&bytes(entries.len() as u32));
    out.extend(entries.iter().flatten().flat_map(|v| bytes(*v)));
    out
}

/// Every object list of the file, the root list first.
fn object_lists(w: &Writer) -> Vec<Inst> {
    let inst = w.instances();
    ["C3dRootObjList", "C3dObjList"].iter().filter_map(|c| inst.get(*c)).flatten().copied().filter(|l| w.block(l.ib).len() >= 12).collect()
}

/// Group the top-level objects whose records are blocks `members` under a new C3dGroupType named
/// `name` (copied from this file or the library, keeping that group's placement): the group joins
/// the root list, the members leave it for the group's own C3dObjList. Members keep their records;
/// the caller re-expresses their placements relative to the group (a re-import shows them grouped).
///
/// The group's own pose is the original's: not turned or scaled, at `centre`, the middle of its
/// members' box in the world; every member's record and keys are put into it (real/gn1: Group 1 at
/// (9.1852, 4.1694, -0.2589), all of Mesh 1's position keys less by that much). None: the pose of
/// the group that was copied, the keys left, as before.
pub fn make_group(w: &mut Writer, library: Option<&[Writer]>, name: &str, members: &[u32], centre: Option<[f64; 3]>) -> Option<u32> {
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
    // Members that hang on another object come out of its list into the root list first: real
    // duck's Select All and Group (real/gn1) saves Sphere 1, which was linked to Mesh 1, as the
    // group's own second member, bit 4 of its word 0x110 clear.
    let frames: Vec<Frame> = ptrs.iter().map(|p| frame_of(w, *p)).collect();
    for p in &ptrs {
        relink(w, library, *p, None, &ptrs);
    }
    // Move the members' entries from the root list into the group's list.
    let root = w.instances().get("C3dRootObjList")?.first().copied()?;
    let rl = w.block(root.ib).to_vec();
    let (mut moved, keep): (Vec<_>, Vec<_>) = list_entries(&rl).into_iter().partition(|e| ptrs.contains(&e[2]));
    if moved.len() < 2 {
        return None;
    }
    moved.sort_by_key(|e| ptrs.iter().position(|p| *p == e[2]));
    // The group has a list of its own: its pointer again in the last word.
    let keep: Vec<_> = keep.into_iter().map(|e| if e[2] == gptr { [e[0], e[1], e[2], gptr] } else { e }).collect();
    put_list(w, &root, &rl, &keep);
    let nm = moved.len() as u32;
    let list = list_block(if list_be(&rl) == list_be(&header) { &header } else { &rl }, &moved);
    // The list must follow its members and the group record: lay it out just before the root list.
    w.anchor = Some(root.ib);
    let lib = add_instance_like(w, "C3dObjList", &entry, gptr, list, None)?;
    let li = w.instances().get("C3dObjList")?.iter().find(|i| i.ib == lib).copied()?;
    w.set_list_count(&li, nm);
    if let Some(c) = centre {
        let mut rec = w.block(gib).to_vec();
        // A group copied from one without a byte order tag (arrangingobjectscompleted's) by its
        // matrix: without it only the group's track had its place, and all in it moved by that
        // much when the file was opened and rendered.
        if let Some(le) = endian_at(w, gib) {
            for (m, t) in [(0x11c, [0.0; 3]), (0x17c, c)] {
                put_pose(&mut rec, m, le, &(DMat3::IDENTITY, DVec3::from(t)));
            }
            // In the default family whatever its members' (0x410b1f, 0x410b2a; real/lf7, whose only
            // other groups are green). REBORN_GROUP_TEMPLATEFAMILY: the copied group's, as before.
            if rec.len() >= 0x1e4 && !crate::envflag::flag("REBORN_GROUP_TEMPLATEFAMILY") {
                let grey = 0x0055_5555u32;
                rec[0x1dc..0x1e0].fill(0);
                rec[0x1e0..0x1e4].copy_from_slice(&if le { grey.to_le_bytes() } else { grey.to_be_bytes() });
            }
            w.put_block(gib, &rec);
        }
        // Neutral, with none of the copied group's ticks (real/gn1, mk6: 0x08000040, 0x50000000).
        // REBORN_GROUP_TEMPLATEFLAGS: the template's words, as before.
        if !crate::envflag::flag("REBORN_GROUP_TEMPLATEFLAGS") {
            put_name_words(w, gib, name, [0x0800_0040, 0x5000_0000]);
        }
        for (k, v) in [vec![c[0], c[1], c[2]], vec![0.0, 0.0, 0.0, 1.0], vec![1.0; 3], vec![0.0; 3], vec![0.0; 3]].into_iter().enumerate() {
            let Some(b) = crate::objkeys::track_blocks(w, gib).and_then(|t| t[k]) else { continue };
            let mut d = w.block(b).to_vec();
            if let Some((offs, _, le)) = crate::br3::track_key_offsets(&d) {
                offs.iter().for_each(|&o| v.iter().enumerate().for_each(|(j, x)| put64(&mut d, o + 8 * j, *x, le)));
                w.put_block(b, &d);
            }
        }
        for (p, old) in ptrs.iter().zip(frames) {
            rebase(w, *p, old);
        }
    }
    Some(gib)
}

/// Copy the object, light or group in block `ib` whole, as the original's Duplicate does (real/du1,
/// duck's skull; real/du2, a group of groups): its record, its material ("Material", whatever the
/// source's was called) with the material's textures, and every track with all of its keys. A
/// group's list and everything in it are copied too, those inside keeping their names, and so is
/// what hangs on an object (real/du4: the duck's Mesh 1 copied brings its Sphere 1 along). Pictures
/// (C3dCImage) are shared. The copy goes to the end of the list the object is in: real/du4's copy
/// of Sphere 1 by itself hangs on Mesh 1 too. Returns (block copied, its copy) for each record.
pub fn copy_object(w: &mut Writer, ib: u32, name: &str) -> Option<Vec<(u32, u32)>> {
    copy_from(w, None, ib, Some(name), None)
}

/// `copy_object` out of another file (`from`; None: `w` itself), with its pictures and what hangs
/// on it, names as they are unless one is given. `range`: the blocks of one preset in a preset file, whose pointers count
/// only among themselves (`add_object_from_library`).
pub fn copy_from(w: &mut Writer, from: Option<&Writer>, ib: u32, name: Option<&str>, range: Option<(u32, u32)>) -> Option<Vec<(u32, u32)>> {
    let own;
    let src = match from {
        Some(f) => f,
        None => {
            own = w.clone();
            &own
        }
    };
    let root = w.instances().get("C3dRootObjList")?.first().copied()?;
    w.anchor = Some(root.ib);
    let mut by: HashMap<u32, Vec<(String, Inst)>> = HashMap::new();
    let mut lists: HashMap<u32, Inst> = HashMap::new();
    let inside = |i: &Inst| range.is_none_or(|(lo, hi)| (lo..=hi).contains(&i.ib));
    let mut all: Vec<(String, Inst)> = src.instances_owned().into_iter().flat_map(|(c, v)| v.into_iter().map(move |i| (c.clone(), i))).collect();
    // A pointer names the record inside the range first.
    all.sort_by_key(|(_, i)| (inside(i), i.ib));
    let mut entries: Vec<[u32; 4]> = Vec::new();
    for (c, i) in &all {
        if c == "C3dObjList" || c == "C3dRootObjList" {
            if c == "C3dObjList" {
                lists.insert(i.ptr, *i);
            }
            entries.extend(list_entries(src.block(i.ib)));
        } else if !c.contains("List") {
            by.entry(i.ptr).or_default().push((c.clone(), *i));
        }
    }
    let (class, i) = all.iter().find(|(_, i)| i.ib == ib)?.clone();
    let old = frame_of(src, i.ptr);
    let mut c = Copier { src, by, lists, same: from.is_none(), done: Vec::new(), pictures: HashMap::new() };
    let entry = entries.iter().rev().find(|e| e[2] == i.ptr)?;
    let own = c.lists.contains_key(&i.ptr) && (entry[3] != 0 || c.same);
    let ptr = c.tree(w, &class, i, name, own, 0)?;
    let done = c.done;
    let into = parent_of(w, i.ptr).filter(|_| from.is_none()).and_then(|p| w.instances().get("C3dObjList")?.iter().find(|l| l.ptr == p).copied());
    let list = into.unwrap_or(root);
    let rl = w.block(list.ib).to_vec();
    let mut to = list_entries(&rl);
    to.push([entry[0], entry[1], ptr, if own { ptr } else { 0 }]);
    put_list(w, &list, &rl, &to);
    if into.is_some() {
        // A list stands after the records it names.
        w.move_before(list.ib, root.ib);
    } else {
        rebase(w, ptr, old);
    }
    Some(done)
}

/// What `copy_from` copies out of.
struct Copier<'a> {
    src: &'a Writer,
    /// By address; the last of a class counts.
    by: HashMap<u32, Vec<(String, Inst)>>,
    lists: HashMap<u32, Inst>,
    /// Within one file: pictures are shared.
    same: bool,
    done: Vec<(u32, u32)>,
    /// Pictures brought over, by their old pointer.
    pictures: HashMap<u32, u32>,
}

impl Copier<'_> {
    fn entry(&self, i: &Inst) -> (Vec<u8>, String) {
        let e = self.src.block(i.list)[i.at..i.at + 60].to_vec();
        let n = String::from_utf8_lossy(&e[12..40]).split('\0').next().unwrap_or("").to_string();
        (e, n)
    }

    /// `own`: things hang on it (its list entry says so: addresses repeat in preset files).
    fn tree(&mut self, w: &mut Writer, class: &str, i: Inst, name: Option<&str>, own: bool, depth: usize) -> Option<u32> {
        let mut rec = self.src.block(i.ib).to_vec();
        self.parts(w, class, &mut rec, 0x118, &mut HashMap::new())?;
        if let Some(n) = name {
            rec.get_mut(8..40)?.fill(0);
            let b = n.as_bytes();
            rec[8..8 + b.len().min(31)].copy_from_slice(&b[..b.len().min(31)]);
        }
        let (entry, kept) = self.entry(&i);
        let ptr = new_ptr(w);
        let ib = add_instance_like(w, class, &entry, ptr, rec, Some(name.unwrap_or(&kept)))?;
        self.done.push((i.ib, ib));
        if let Some(l) = self.lists.get(&i.ptr).copied().filter(|_| own && depth < 64) {
            let d = self.src.block(l.ib).to_vec();
            let mut to = Vec::new();
            for e in list_entries(&d) {
                let thing = |c: &str| c.starts_with("C3d") && !matches!(c, "C3dBaseMaterial" | "C3dTexture" | "C3dCImage");
                let Some((c, m)) = self.by.get(&e[2]).and_then(|v| v.iter().rev().find(|(c, _)| thing(c))).cloned() else { continue };
                let own = self.lists.contains_key(&m.ptr) && (e[3] != 0 || self.same);
                let p = self.tree(w, &c, m, None, own, depth + 1)?;
                to.push([e[0], e[1], p, if own { p } else { 0 }]);
            }
            // The list in the byte order of the file it goes to.
            let head = w.instances().get("C3dRootObjList").and_then(|v| v.first().copied()).map(|r| w.block(r.ib).to_vec()).unwrap_or(d);
            let nb = add_instance_like(w, "C3dObjList", &self.entry(&l).0, ptr, list_block(&head, &to), None)?;
            let li = w.instances().get("C3dObjList")?.iter().find(|i| i.ib == nb).copied()?;
            w.set_list_count(&li, to.len() as u32);
        }
        Some(ptr)
    }

    /// Copy what `rec` alone points at from byte `at` on, and point it at the copies.
    fn parts(&mut self, w: &mut Writer, of: &str, rec: &mut [u8], at: usize, map: &mut HashMap<(u32, String), u32>) -> Option<()> {
        // The pointers stand in the records' heads; a mesh's points follow from 0x35c on.
        let end = if at == 192 { rec.len() } else { rec.len().min(0x640) };
        for o in (at..end.saturating_sub(3)).step_by(4) {
            for be in [false, true] {
                let p = if be { be32(rec, o) } else { le32(rec, o) };
                let picture = |c: &str| c == "C3dCImage";
                let own = |c: &str| matches!(c, "C3dBaseMaterial" | "C3dTexture" | "CPictTexture") || (!c.starts_with("C3d") && c.contains("_e")) || (picture(c) && !self.same);
                let Some((class, i)) = self.by.get(&p).and_then(|v| v.iter().rev().find(|(c, _)| p >= 0x10000 && own(c) && crate::br3::belongs(of, o, c))).cloned() else { continue };
                let had = if picture(&class) { self.pictures.get(&p) } else { map.get(&(p, class.clone())) }.copied();
                let q = match had {
                    Some(q) => q,
                    None => {
                        let mut r = self.src.block(i.ib).to_vec();
                        if class == "C3dBaseMaterial" {
                            r.get_mut(8..40)?.fill(0);
                            r[8..16].copy_from_slice(b"Material");
                        }
                        if !class.contains("_e") && !picture(&class) {
                            self.parts(w, &class, &mut r, 0x108, map)?;
                        } else if class.starts_with("Mat_e") && !crate::envflag::flag("REBORN_COPY_KEYTEX") {
                            // The keys of a channel name its textures: the copy's own. REBORN_COPY_KEYTEX:
                            // those of what was copied, as before.
                            self.parts(w, &class, &mut r, 192, map)?;
                        }
                        let (entry, kept) = self.entry(&i);
                        let q = new_ptr(w);
                        let ib = add_instance_like(w, &class, &entry, q, r, Some(if class == "C3dBaseMaterial" { "Material" } else { &kept }))?;
                        if picture(&class) {
                            // Its size, in the block after it.
                            let size = self.src.block(i.ib + 1).to_vec();
                            w.put_block(ib + 1, &size);
                        }
                        if picture(&class) {
                            self.pictures.insert(p, q);
                        } else {
                            map.insert((p, class.clone()), q);
                        }
                        q
                    }
                };
                rec[o..o + 4].copy_from_slice(&if be { q.to_be_bytes() } else { q.to_le_bytes() });
                break;
            }
        }
        Some(())
    }
}

/// Add a track of `class` (its list entry like `like`'s), laid out before the record at block
/// `before`; its pointer.
pub fn add_track(w: &mut Writer, class: &str, like: &Inst, data: Vec<u8>, before: u32) -> Option<u32> {
    let entry = w.block(like.list)[like.at..like.at + 60].to_vec();
    let ptr = new_ptr(w);
    let ib = add_instance_like(w, class, &entry, ptr, data, None)?;
    w.move_before(ib, before - 1);
    Some(ptr)
}

/// Add a record of `class`, laid out before the record at block `before`; its pointer. Its list entry
/// has the name; what else the original has in one is left over from before (it differs from file
/// to file).
pub fn add_part(w: &mut Writer, class: &str, name: &str, data: Vec<u8>, before: u32) -> Option<u32> {
    let ptr = new_ptr(w);
    let ib = add_instance_like(w, class, &[0; 60], ptr, data, Some(name))?;
    w.move_before(ib, before - 1);
    Some(ptr)
}

/// A picture's own record, laid out before the record at block `before`; its pointer. One already
/// there with the very same picture is used again.
pub fn add_picture(w: &mut Writer, name: &str, img: &crate::picture::Image, before: u32) -> Option<u32> {
    let (data, size) = (crate::picture::encode_rle2(img), crate::picture::size_block(img.w, img.h));
    if let Some(i) = w.instances().get("C3dCImage").and_then(|v| v.iter().find(|i| w.block(i.ib) == &data[..] && w.block(i.ib + 1) == &size[..])) {
        return Some(i.ptr);
    }
    let ptr = new_picture(w, name, img)?;
    let ib = block_of(w, ptr)?;
    w.move_before(ib, before - 1);
    Some(ptr)
}

/// Picture `img` as a record of its own at the end of the file; its pointer.
pub fn new_picture(w: &mut Writer, name: &str, img: &crate::picture::Image) -> Option<u32> {
    let ptr = new_ptr(w);
    let ib = add_instance_like(w, "C3dCImage", &[0; 60], ptr, crate::picture::encode_rle2(img), Some(name))?;
    w.put_block(ib + 1, &crate::picture::size_block(img.w, img.h));
    Some(ptr)
}

/// Picture `old` of the file becomes `new`, wherever it is used.
pub fn change_picture(w: &mut Writer, old: &crate::picture::Image, new: &crate::picture::Image) -> bool {
    let size = crate::picture::size_block(old.w, old.h);
    let same = |w: &Writer, ib: u32| {
        let s = w.block(ib + 1);
        s.len() >= 24 && s[..24] == size[..24] && crate::picture::decode_rle2(w.block(ib), old.w, old.h).is_some_and(|i| i.px == old.px)
    };
    let Some(ib) = w.instances().get("C3dCImage").and_then(|v| v.iter().find(|i| same(w, i.ib)).map(|i| i.ib)) else { return false };
    w.put_block(ib, &crate::picture::encode_rle2(new));
    w.put_block(ib + 1, &crate::picture::size_block(new.w, new.h));
    true
}

/// Whether the object, light or group at `ptr` is inside the group (or on the object) at `g`.
pub fn is_inside(w: &Writer, ptr: u32, g: u32) -> bool {
    let (mut p, mut n) = (ptr, 0);
    while let (Some(q), true) = (parent_of(w, p), n < 64) {
        if q == g {
            return true;
        }
        (p, n) = (q, n + 1);
    }
    false
}

fn new_ptr(w: &Writer) -> u32 {
    w.instances().values().flatten().map(|i| i.ptr).max().unwrap_or(0x100000).max(0x100000) + 0x100
}

/// A turn, scale and place: the columns are a record's rows.
pub type Frame = (DMat3, DVec3);

fn get64(d: &[u8], o: usize, le: bool) -> f64 {
    d.get(o..o + 8).map_or(0.0, |b| {
        let b: [u8; 8] = b.try_into().unwrap();
        if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
    })
}

fn put64(d: &mut [u8], o: usize, v: f64, le: bool) {
    if let Some(b) = d.get_mut(o..o + 8) {
        b.copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
}

fn get_pose(d: &[u8], o: usize, le: bool) -> Frame {
    let v: Vec<f64> = (0..12).map(|k| get64(d, o + 8 * k, le)).collect();
    (DMat3::from_cols_slice(&v[..9]), DVec3::from_slice(&v[9..]))
}

fn put_pose(d: &mut [u8], o: usize, le: bool, p: &Frame) {
    p.0.to_cols_array().iter().chain(p.1.to_array().iter()).enumerate().for_each(|(k, v)| put64(d, o + 8 * k, *v, le));
}

/// The byte order of record `ib`, a camera's too (its tag is not where the objects have theirs),
/// and a group's without one (booleanwaist's, a Mac file: moved, it was not written, and what is in
/// it was not taken for being in it).
pub fn endian_at(w: &Writer, ib: u32) -> Option<bool> {
    let d = w.block(ib);
    let group = || (d.len() >= 0x1dc && w.instances().get("C3dGroupType")?.iter().any(|i| i.ib == ib)).then(|| crate::br3::record_le("C3dGroupType", d));
    crate::br3::record_endian(d).or_else(group).or_else(|| w.instances().get("C3dBaseCamera")?.iter().any(|i| i.ib == ib).then(|| crate::br3::record_le("C3dBaseCamera", d)))
}

/// The second matrix and offset of record `ib`: a group's whole place.
pub fn place_of(w: &Writer, ib: u32) -> Option<(DMat3, DVec3)> {
    let le = endian_at(w, ib)?;
    (w.block(ib).len() >= 0x1dc).then(|| get_pose(w.block(ib), 0x17c, le))
}

/// Words 0x10c and 0x110 of record `ib`: selection, display ticks, boolean role.
pub fn words_of(w: &Writer, ib: u32) -> Option<[u32; 2]> {
    let (le, d) = (endian_at(w, ib)?, w.block(ib));
    let at = |o: usize| d.get(o..o + 4).map(|b| { let b: [u8; 4] = b.try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } });
    Some([at(0x10c)?, at(0x110)?])
}

/// Take the mark of a member that is a thing of its own (word 0x110 & 4, see `Import::own_way`) from
/// record `ib`, unless it is a group's.
pub fn clear_own_way(w: &mut Writer, ib: u32) {
    if crate::propkeys::class_of(w, ib).is_none_or(|c| c == "C3dGroupType") {
        return;
    }
    let (Some(le), Some([_, v])) = (endian_at(w, ib), words_of(w, ib)) else { return };
    if v & 4 == 0 {
        return;
    }
    let mut d = w.block(ib).to_vec();
    let v = v & !4;
    d[0x110..0x114].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    w.put_block(ib, &d);
}

/// Give record `ib` this name (32 bytes at 8, ended by a nought) and these words.
pub fn put_name_words(w: &mut Writer, ib: u32, name: &str, words: [u32; 2]) -> bool {
    let Some(le) = endian_at(w, ib) else { return false };
    let mut d = w.block(ib).to_vec();
    if d.len() < 0x114 {
        return false;
    }
    let b: Vec<u8> = name.chars().map(|c| if (c as u32) < 256 { c as u32 as u8 } else { b'?' }).take(31).collect();
    d[8..40].fill(0);
    d[8..8 + b.len()].copy_from_slice(&b);
    for (o, v) in [(0x10c, words[0]), (0x110, words[1])] {
        d[o..o + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
    w.put_block(ib, &d);
    true
}

/// Give record `ib` this boolean role. False when it has it already, or no such word.
pub fn put_role(w: &mut Writer, ib: u32, role: Option<crate::scene::Role>) -> bool {
    let (Some(le), Some([_, v])) = (endian_at(w, ib), words_of(w, ib)) else { return false };
    if crate::br3::role_bits(v) == role {
        return false;
    }
    let mut d = w.block(ib).to_vec();
    crate::br3::put_role_bits(&mut d, 0, le, role);
    w.put_block(ib, &d);
    true
}

fn record_at(w: &Writer, ptr: u32) -> Option<u32> {
    w.instances().iter().filter(|(c, _)| c.starts_with("C3d") && !c.contains("List")).flat_map(|(_, v)| v).find(|i| i.ptr == ptr).map(|i| i.ib)
}

/// What the record of the object at `child` is relative to: the poses of all it hangs on or is
/// grouped in, of which each takes what its options say (`links::passed_on`).
pub fn frame_of(w: &Writer, child: u32) -> Frame {
    let (mut f, mut at, mut n) = ((DMat3::IDENTITY, DVec3::ZERO), child, 0);
    while let (Some(p), true) = (parent_of(w, at), n < 64) {
        let word = record_at(w, at).and_then(|b| crate::links::word(w.block(b), 0, endian_at(w, b)?)).unwrap_or(0);
        if let Some((d, le)) = record_at(w, p).and_then(|b| Some((w.block(b), endian_at(w, b)?))) {
            let mut g = get_pose(d, 0x17c, le);
            if word & (crate::links::NO_DISTANCE | crate::links::NO_SIZE | crate::links::NO_ROTATION | crate::links::NO_OFFSET) != 0 {
                let (m, t) = crate::links::passed_on(word, g.0.as_mat3(), g.1.as_vec3());
                g = (m.as_dmat3(), t.as_dvec3());
            }
            f = (g.0 * f.0, g.0 * f.1 + g.1);
        }
        (at, n) = (p, n + 1);
    }
    f
}

/// The object at `child` was inside `old` and hangs elsewhere now: its record and every key of its
/// tracks are put into the new frame, so that it stays where it was in the world at all times.
pub fn rebase(w: &mut Writer, child: u32, old: Frame) {
    let new = frame_of(w, child);
    let Some(ib) = record_at(w, child).filter(|_| new.0.determinant().abs() > crate::scene::tiny_det() as f64) else { return };
    let (d, v) = (new.0.inverse() * old.0, new.0.inverse() * (old.1 - new.1));
    let turned = !d.abs_diff_eq(DMat3::IDENTITY, 1e-12);
    if !turned && v.length() < 1e-12 {
        return;
    }
    let mut rec = w.block(ib).to_vec();
    let Some(le) = endian_at(w, ib).filter(|_| rec.len() >= 0x1dc) else { return };
    let (m, t) = get_pose(&rec, 0x17c, le);
    put_pose(&mut rec, 0x17c, le, &(if turned { d * m } else { m }, d * t + v));
    w.put_block(ib, &rec);
    let camera = w.instances().get("C3dBaseCamera").is_some_and(|v| v.iter().any(|i| i.ib == ib));
    // A camera turns by its own angles' track, which stays as it is; its place moves (real/sv3).
    let ids = if camera { Some([tracks_of(w, ib).get("Obj_ePosition").copied(), None, None, None, None]) } else { crate::objkeys::track_blocks(w, ib) };
    let Some(ids) = ids else { return };
    let mut tr: Vec<Option<(u32, Vec<u8>, Vec<usize>, bool)>> = ids.iter().map(|b| b.and_then(|b| {
        let t = w.block(b).to_vec();
        let (offs, _, le) = crate::br3::track_key_offsets(&t)?;
        Some((b, t, offs, le))
    })).collect();
    if let Some((_, t, offs, le)) = &mut tr[0] {
        for &o in offs.iter() {
            let p = d * DVec3::new(get64(t, o, *le), get64(t, o + 8, *le), get64(t, o + 16, *le)) + v;
            p.to_array().iter().enumerate().for_each(|(j, x)| put64(t, o + 8 * j, *x, *le));
        }
    }
    if turned {
        // Rows = scale x [1 0 0; s0 1 0; s1 s2 1] x turn (`br3`), each key of the longest track with
        // the others' of the same number, their last when they have fewer.
        let read = |k: usize, i: usize, n: usize, none: f64| -> Vec<f64> {
            tr[k].as_ref().map_or(vec![none; n], |(_, t, offs, le)| (0..n).map(|j| get64(t, offs[i.min(offs.len() - 1)] + 8 * j, *le)).collect())
        };
        let count = (1..4).filter_map(|k| tr[k].as_ref()).map(|t| t.2.len()).max().unwrap_or(0);
        let new: Vec<([f64; 4], [f64; 4])> = (0..count)
            .map(|i| {
                let (q, s, sh) = (read(1, i, 4, 0.0), read(2, i, 3, 1.0), read(3, i, 3, 0.0));
                let q = if tr[1].is_some() { [q[0] as f32, q[1] as f32, q[2] as f32, q[3] as f32] } else { [0.0, 0.0, 0.0, 1.0] };
                let r = crate::br3::quat_rows(q).as_dmat3();
                let (x, y, z) = (r.x_axis, r.y_axis + r.x_axis * sh[0], r.z_axis + r.x_axis * sh[1] + r.y_axis * sh[2]);
                let (x, y, z) = (d * x * s[0], d * y * s[1], d * z * s[2]);
                let (q, s) = crate::objkeys::split(DMat3::from_cols(x, y, z).as_mat3());
                (q, s)
            })
            .collect();
        // The original leaves no shear in the keys (`objkeys::split`).
        for (k, t) in tr.iter_mut().enumerate().take(4).skip(1) {
            let Some((_, t, offs, le)) = t else { continue };
            for (i, &o) in offs.iter().enumerate() {
                let v: &[f64] = match k { 1 => &new[i].0, 2 => &new[i].1[..3], _ => &[0.0; 3] };
                v.iter().enumerate().for_each(|(j, x)| put64(t, o + 8 * j, *x, *le));
            }
        }
    }
    for (b, t, _, _) in tr.into_iter().flatten() {
        w.put_block(b, &t);
    }
}

/// The record of `child` with `at` for its own turn, size and place in the world (its second matrix,
/// without the first one and the size its kind is made at), its keys left alone.
pub fn stand_own(w: &mut Writer, child: u32, at: Frame) {
    let f = frame_of(w, child);
    let Some(ib) = record_at(w, child).filter(|_| f.0.determinant().abs() > crate::scene::tiny_det() as f64) else { return };
    let mut rec = w.block(ib).to_vec();
    let Some(le) = endian_at(w, ib).filter(|_| rec.len() >= 0x1dc) else { return };
    let inv = f.0.inverse();
    put_pose(&mut rec, 0x17c, le, &(inv * at.0, inv * (at.1 - f.1)));
    w.put_block(ib, &rec);
}

/// The record of `child` placed so that it stands at `at` in the world, its keys left alone.
pub fn stand(w: &mut Writer, child: u32, at: Frame) {
    let f = frame_of(w, child);
    let Some(ib) = record_at(w, child).filter(|_| f.0.determinant().abs() > crate::scene::tiny_det() as f64) else { return };
    let mut rec = w.block(ib).to_vec();
    let Some(le) = endian_at(w, ib).filter(|_| rec.len() >= 0x1dc) else { return };
    // The record's place is that of its frame's origin: the offset (0x164) goes on top of it.
    let m = f.0.inverse() * at.0;
    let off = DVec3::new(get64(&rec, 0x164, le), get64(&rec, 0x16c, le), get64(&rec, 0x174, le));
    put_pose(&mut rec, 0x17c, le, &(m, f.0.inverse() * (at.1 - f.1) - m * off));
    w.put_block(ib, &rec);
}

/// The pointer of what the object at `child` hangs on; None at the top.
pub fn parent_of(w: &Writer, child: u32) -> Option<u32> {
    let inst = w.instances();
    inst.get("C3dObjList")?.iter().find(|l| list_entries(w.block(l.ib)).iter().any(|e| e[2] == child)).map(|l| l.ptr)
}

/// The records the document's lists hold, each followed by what hangs on it: the order the original
/// goes through them in.
pub fn blocks_in_order(w: &Writer) -> Vec<u32> {
    let inst = w.instances();
    let at: HashMap<u32, u32> = inst.iter().filter(|(c, _)| c.starts_with("C3d") && !c.contains("List")).flat_map(|(_, v)| v).map(|i| (i.ptr, i.ib)).collect();
    let on: HashMap<u32, u32> = inst.get("C3dObjList").into_iter().flatten().map(|l| (l.ptr, l.ib)).collect();
    let Some(root) = inst.get("C3dRootObjList").and_then(|v| v.first()) else { return Vec::new() };
    let mut out = Vec::new();
    let mut todo: Vec<u32> = list_entries(w.block(root.ib)).iter().rev().map(|e| e[2]).collect();
    while let (Some(p), true) = (todo.pop(), out.len() < 100_000) {
        out.extend(at.get(&p));
        if let Some(l) = on.get(&p) {
            todo.extend(list_entries(w.block(*l)).iter().rev().map(|e| e[2]));
        }
    }
    out
}

/// The root list among the blocks lo..=hi with all that hangs on it, lists and records; a pointer
/// names the record in there first, else the last one before.
pub fn blocks_of_list(w: &Writer, lo: u32, hi: u32) -> HashSet<u32> {
    let inst = w.instances();
    let near = |v: &mut dyn Iterator<Item = &Inst>, p: u32| v.filter(|i| i.ptr == p).max_by_key(|i| ((lo..=hi).contains(&i.ib), i.ib < lo, i.ib)).map(|i| i.ib);
    let Some(root) = inst.get("C3dRootObjList").and_then(|v| v.iter().filter(|i| (lo..=hi).contains(&i.ib)).max_by_key(|i| i.ib)) else { return HashSet::new() };
    let mut out = HashSet::from([root.ib]);
    let mut todo = vec![root.ib];
    while let (Some(l), true) = (todo.pop(), out.len() < 100_000) {
        for e in list_entries(w.block(l)) {
            if let Some(b) = near(&mut inst.iter().filter(|(c, _)| c.starts_with("C3d") && !c.contains("List")).flat_map(|(_, v)| v), e[2]) {
                out.insert(b);
            }
            // An entry's last word names the list of what hangs on it, or is 0: Boolean Lesson #3's
            // sphere has the address a group of another preset had.
            if let Some(b) = near(&mut inst.get("C3dObjList").into_iter().flatten(), e[3]).filter(|_| e[3] != 0) {
                if out.insert(b) {
                    todo.push(b);
                }
            }
        }
    }
    out
}

/// The record of the instance at `ptr`.
pub fn block_of(w: &Writer, ptr: u32) -> Option<u32> {
    w.instances().iter().filter(|(c, _)| c.starts_with("C3d") && !c.contains("List")).flat_map(|(_, v)| v).find(|i| i.ptr == ptr).map(|i| i.ib)
}

/// The track records (Obj_e, Cam_e) of record `ib`, by class: a record's tracks stand just before it.
pub fn tracks_of(w: &Writer, ib: u32) -> HashMap<String, u32> {
    let mut all: Vec<(u32, String)> = w.instances_owned().into_iter().flat_map(|(c, v)| v.into_iter().map(move |i| (i.ib, c.clone()))).filter(|i| i.0 < ib).collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter().take_while(|(_, c)| !c.starts_with("C3d")).filter(|(_, c)| c.starts_with("Obj_e") || c.starts_with("Cam_e")).map(|(i, c)| (c, i)).collect()
}

/// Multiply the times of every track's keys by `r`. Returns how many tracks with several keys were
/// not understood.
pub fn stretch_times(w: &mut Writer, r: f64) -> usize {
    let ids: Vec<u32> = w.instances_owned().into_iter().filter(|(c, _)| c.contains("_e")).flat_map(|(_, v)| v.into_iter().map(|i| i.ib)).collect();
    let mut left = 0;
    for id in ids {
        let mut d = w.block(id).to_vec();
        let Some((offs, _, le)) = crate::br3::track_key_offsets(&d) else {
            left += (d.len() > 200) as usize;
            continue;
        };
        let get = |d: &[u8], o: usize| {
            let b: [u8; 8] = d[o..o + 8].try_into().unwrap();
            if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
        };
        let first = crate::br3::first_key_time(&d, offs.get(1).map(|o| get(&d, o - 44)), le);
        for (k, o) in offs.iter().enumerate() {
            let t = r * if k == 0 { first } else { get(&d, o - 44) };
            d[o - 44..o - 36].copy_from_slice(&if le { t.to_le_bytes() } else { t.to_be_bytes() });
        }
        w.put_block(id, &d);
    }
    left
}

/// Set what record `ib`'s position track does past its last key (`br3::PLAY_MODE`).
pub fn set_play(w: &mut Writer, ib: u32, mode: u32) {
    let id = crate::objkeys::track_blocks(w, ib).and_then(|t| t[0]).or_else(|| tracks_of(w, ib).get("Obj_ePosition").copied());
    if let Some(id) = id {
        let mut d = w.block(id).to_vec();
        if let (Some((_, _, le)), true) = (crate::br3::track_key_offsets(&d), d.len() >= 192) {
            let at = crate::br3::PLAY_MODE;
            d[at..at + 4].copy_from_slice(&if le { mode.to_le_bytes() } else { mode.to_be_bytes() });
            w.put_block(id, &d);
        }
    }
}

pub fn ptr_of(w: &Writer, ib: u32) -> Option<u32> {
    w.instances().iter().filter(|(c, _)| !c.contains("List")).flat_map(|(_, v)| v).find(|i| i.ib == ib).map(|i| i.ptr)
}

/// Link the object at `child` to the one at `parent`, or unlink it: its entry moves to the
/// parent's object list or back to the root list, among the objects of `order` (the scene's order,
/// as pointers) where it belongs, and bit 4 of record word 0x110 is set while it hangs on an object
/// or a camera. A parent's own entry holds its pointer twice (real/oa5: Beach Ball linked to Cone 1;
/// real/ul1: duck's Sphere 1 unlinked). Placements are the caller's to write.
pub fn relink(w: &mut Writer, library: Option<&[Writer]>, child: u32, parent: Option<u32>, order: &[u32]) -> bool {
    let from = parent_of(w, child);
    if from == parent {
        return true;
    }
    // Nothing hangs on itself or on what hangs on it.
    let (mut up, mut n) = (parent, 0);
    while let (Some(p), true) = (up, n < 64) {
        if p == child {
            return false;
        }
        (up, n) = (parent_of(w, p), n + 1);
    }
    let mut entry = None;
    for l in object_lists(w) {
        let d = w.block(l.ib).to_vec();
        let (out, all): (Vec<_>, Vec<_>) = list_entries(&d).into_iter().partition(|e| e[2] == child);
        if let Some(e) = out.first() {
            entry = Some(*e);
            put_list(w, &l, &d, &all);
            if let Some(f) = from.filter(|_| all.is_empty()) {
                set_owner(w, f, false);
            }
        }
    }
    let Some(entry) = entry else { return false };
    let rank = |p: u32| order.iter().position(|q| *q == p);
    let root = w.instances().get("C3dRootObjList").and_then(|v| v.first().copied());
    let list = match parent {
        None => root,
        Some(p) => w.instances().get("C3dObjList").and_then(|v| v.iter().find(|l| l.ptr == p).copied()),
    };
    let Some(root) = root else { return false };
    if let Some(l) = list {
        let d = w.block(l.ib).to_vec();
        let mut all = list_entries(&d);
        let at = rank(child).and_then(|r| all.iter().position(|e| rank(e[2]).is_some_and(|q| q > r))).unwrap_or(all.len());
        all.insert(at, entry);
        put_list(w, &l, &d, &all);
        // A list stands after the records it names.
        if parent.is_some() {
            w.move_before(l.ib, root.ib);
        }
    } else if let Some(p) = parent {
        let src_list = |src: &Writer| src.instances().get("C3dObjList").and_then(|v| v.first().copied()).map(|i| src.block(i.list)[i.at..i.at + 60].to_vec());
        let Some(like) = src_list(w).or_else(|| library?.iter().find_map(src_list)) else { return false };
        let rl = w.block(root.ib).to_vec();
        w.anchor = Some(root.ib);
        let made = add_instance_like(w, "C3dObjList", &like, p, list_block(&rl, &[entry]), None);
        w.anchor = None;
        let Some(li) = made.and_then(|ib| w.instances().get("C3dObjList")?.iter().find(|i| i.ib == ib).copied()) else { return false };
        w.set_list_count(&li, 1);
    }
    let inst = w.instances();
    let hangs = parent.is_some_and(|p| !inst.get("C3dGroupType").into_iter().flatten().any(|g| g.ptr == p));
    if let Some(p) = parent {
        set_owner(w, p, true);
    }
    let rec = inst.iter().filter(|(c, _)| c.starts_with("C3d") && !c.contains("List")).flat_map(|(_, v)| v).find(|i| i.ptr == child).copied();
    if let Some(i) = rec {
        let mut d = w.block(i.ib).to_vec();
        if let (Some(le), true) = (endian_at(w, i.ib), d.len() >= 0x114) {
            let v = if le { le32(&d, 0x110) } else { be32(&d, 0x110) };
            let v = if hangs { v | 4 } else { v & !4 };
            d[0x110..0x114].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
            // Off its path it has no place along one any more: real bouncingbal's ball, put into a
            // group, has no Obj_ePathT (real/gq5). REBORN_PATHT_STAYS: it keeps it, as before.
            let path = |p: Option<u32>| p.is_some_and(|p| inst.get("C3dPath").into_iter().flatten().any(|g| g.ptr == p));
            if path(from) && !path(parent) && d.len() >= 492 && !crate::envflag::flag("REBORN_PATHT_STAYS") {
                let v = if le { le32(&d, 488) } else { be32(&d, 488) };
                if inst.get("Obj_ePathT").into_iter().flatten().any(|t| t.ptr == v) {
                    d[488..492].fill(0);
                }
            }
            w.put_block(i.ib, &d);
        }
    }
    true
}

/// The last word of the entry of `ptr`: its pointer while it has a list of its own, else 0.
fn set_owner(w: &mut Writer, ptr: u32, on: bool) {
    for l in object_lists(w) {
        let d = w.block(l.ib).to_vec();
        let mut all = list_entries(&d);
        let Some(e) = all.iter_mut().find(|e| e[2] == ptr) else { continue };
        e[3] = if on { ptr } else { 0 };
        put_list(w, &l, &d, &all);
    }
}

/// Make the file's track links these (tracker, target) pointers, in their list C3dObjTrackList:
/// each entry the two objects' tags and pointers (real/oa6: Beach Ball to Cone 1).
pub fn set_tracks(w: &mut Writer, links: &[(u32, u32)]) -> bool {
    let tag: HashMap<u32, [u32; 2]> = object_lists(w).iter().flat_map(|l| list_entries(w.block(l.ib))).map(|e| (e[2], [e[0], e[1]])).collect();
    let words: Vec<u32> = links.iter().filter_map(|(a, b)| Some((*tag.get(a)?, *a, *tag.get(b)?, *b))).flat_map(|(ta, a, tb, b)| [ta[0], ta[1], a, tb[0], tb[1], b]).collect();
    let Some(root) = w.instances().get("C3dRootObjList").and_then(|v| v.first().copied()) else { return false };
    let old = w.instances().get("C3dObjTrackList").and_then(|v| v.first().copied());
    let head = w.block(old.unwrap_or(root).ib)[..12].to_vec();
    let be = list_be(&head);
    let bytes = |v: u32| if be { v.to_be_bytes() } else { v.to_le_bytes() };
    let mut d = head;
    let n = words.len() as u32 / 6;
    d[8..12].copy_from_slice(&bytes(n));
    d.extend(words.iter().flat_map(|v| bytes(*v)));
    match old {
        Some(l) => {
            if w.block(l.ib) != d {
                w.put_block(l.ib, &d);
                w.set_list_count(&l, n);
            }
            true
        }
        None if n == 0 => true,
        None => {
            let like = w.block(root.list)[root.at..root.at + 60].to_vec();
            let made = add_instance_like(w, "C3dObjTrackList", &like, 1, d, None);
            made.and_then(|ib| w.instances().get("C3dObjTrackList")?.iter().find(|i| i.ib == ib).copied()).map(|l| w.set_list_count(&l, n)).is_some()
        }
    }
}

/// The file's track links as pointers, tracker first.
pub fn tracks(w: &Writer) -> Vec<(u32, u32)> {
    w.instances().get("C3dObjTrackList").into_iter().flatten().flat_map(|l| crate::br3::track_list(w.block(l.ib))).collect()
}

/// Ungroup a group from the file (real/ugrp2, arrangingobjectscompleted's Group 4): the group's
/// entry in the list that holds it is replaced by its members' entries, its own member list is
/// emptied (its record stays, unreferenced, as Bryce's deletes leave records), and members that
/// are groups get its placement folded into theirs. Object members are re-placed by
/// `br3::save_edits` once the file is read again. False when the group is not found.
pub fn ungroup(w: &mut Writer, gptr: u32) -> bool {
    take_apart(w, gptr, true)
}

fn take_apart(w: &mut Writer, gptr: u32, fold: bool) -> bool {
    let inst = w.instances();
    let Some(own) = inst.get("C3dObjList").and_then(|v| v.iter().find(|i| i.ptr == gptr)).copied() else { return false };
    let Some(grec) = inst.get("C3dGroupType").and_then(|v| v.iter().find(|i| i.ptr == gptr)).copied() else { return false };
    let ol = w.block(own.ib).to_vec();
    if ol.len() < 12 {
        return false;
    }
    let members = list_entries(&ol);
    let ptrs: Vec<u32> = members.iter().map(|e| e[2]).collect();
    let Some((l, d)) = object_lists(w).into_iter().filter(|l| l.ib != own.ib).map(|l| (l, w.block(l.ib).to_vec())).find(|(_, d)| list_entries(d).iter().any(|e| e[2] == gptr)) else { return false };
    let out: Vec<_> = list_entries(&d).into_iter().flat_map(|e| if e[2] == gptr { members.clone() } else { vec![e] }).collect();
    put_list(w, &l, &d, &out);
    put_list(w, &own, &ol, &[]);
    let parent = w.block(grec.ib).to_vec();
    for c in inst.get("C3dGroupType").into_iter().flatten().filter(|i| fold && ptrs.contains(&i.ptr)) {
        let mut d = w.block(c.ib).to_vec();
        if crate::br3::fold_group_placement(&mut d, &parent) {
            w.put_block(c.ib, &d);
        }
    }
    true
}

/// `ungroup`, the members put where they stood, keys and all; so are the groups among them (vlx, all
/// grouped and ungrouped: Group 5's keys stayed as they were in the group, and it was lower as soon
/// as anything was done in the saved file). REBORN_UNGROUP_FOLD: those by their records alone, as before.
pub fn ungroup_in_place(w: &mut Writer, gptr: u32) -> bool {
    let inst = w.instances();
    let Some(own) = inst.get("C3dObjList").and_then(|v| v.iter().find(|i| i.ptr == gptr)).copied() else { return false };
    let fold = crate::envflag::flag("REBORN_UNGROUP_FOLD");
    let groups: Vec<u32> = inst.get("C3dGroupType").into_iter().flatten().map(|i| i.ptr).collect();
    let was: Vec<(u32, Frame)> = list_entries(w.block(own.ib)).iter().map(|e| e[2]).filter(|p| !fold || !groups.contains(p)).map(|p| (p, frame_of(w, p))).collect();
    if !take_apart(w, gptr, fold) {
        return false;
    }
    for (p, f) in was {
        rebase(w, p, f);
    }
    true
}

/// Put the first offset and the position into the record at block `ib`.
pub fn put_offsets(w: &mut Writer, ib: u32, t1: glam::Vec3, t2: glam::Vec3) -> bool {
    let Some(le) = endian_at(w, ib) else { return false };
    let mut d = w.block(ib).to_vec();
    if d.len() < 0x1dc {
        return false;
    }
    for (o, v) in [(0x164, t1), (0x1c4, t2)] {
        v.to_array().iter().enumerate().for_each(|(j, x)| put64(&mut d, o + 8 * j, *x as f64, le));
    }
    w.put_block(ib, &d);
    true
}

/// A new path called `name` through `nodes` (in the world), as Create Path makes it: real duck's
/// skull, with position keys at 0, 7.85 and 20.05 s (real/mk8), gives a C3dPath record of
/// 0x2bc + 100 bytes a node: not turned, in the middle of the curve's box (which reaches past its
/// lowest nodes there), which is at 0x28c and 0x2a4; 1, 2 and the count at 0x280 (the 2 whatever the count, real/re3, gm2); words 0x08000040 and 0x00400000 (not
/// rendered); each node's place from that middle, its tension, continuity and bias nought.
pub fn new_path(w: &mut Writer, library: Option<&[Writer]>, name: &str, nodes: &[DVec3]) -> Option<u32> {
    if nodes.len() < 2 {
        return None;
    }
    let curve = crate::br3::path_points(&nodes.iter().map(|p| p.as_vec3()).collect::<Vec<_>>(), &vec![[0.0; 3]; nodes.len()]);
    let (lo, hi) = nodes.iter().copied().chain(curve.iter().map(|p| p.as_dvec3())).fold((DVec3::MAX, DVec3::MIN), |a, p| (a.0.min(p), a.1.max(p)));
    let mid = (lo + hi) * 0.5;
    let own: Vec<DVec3> = nodes.iter().map(|p| *p - mid).collect();
    path_record(w, library, name, &own, (lo - mid, hi - mid), DVec3::ONE, mid)
}

/// The path Create Path makes with nothing selected (0x41cb30, 0x57ceb0; real/gm2): four nodes, down
/// and up in turn, twice as large and standing on the ground in the middle of the scene; its box is
/// that of the nodes alone.
pub fn new_default_path(w: &mut Writer, library: Option<&[Writer]>, name: &str) -> Option<u32> {
    let nodes = [-1.5, -0.5, 0.5, 1.5].map(|x: f64| DVec3::new(x, if x == -1.5 || x == 0.5 { -1.0 } else { 1.0 }, 0.0));
    path_record(w, library, name, &nodes, (nodes[0], nodes[3]), DVec3::new(2.0, 2.0, 1.0), DVec3::new(0.0, 2.0, 0.0))
}

/// The record of a path through `nodes` round `mid`, `size` times as large.
fn path_record(w: &mut Writer, library: Option<&[Writer]>, name: &str, nodes: &[DVec3], (lo, hi): (DVec3, DVec3), size: DVec3, mid: DVec3) -> Option<u32> {
    let ib = add_object_from(w, library, "C3dPath", name)?;
    let mut d = w.block(ib).to_vec();
    let le = endian_at(w, ib)?;
    let u32_at = |d: &[u8], o: usize| { let b: [u8; 4] = d[o..o + 4].try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } };
    let was = u32_at(&d, 0x288) as usize;
    let one = d.get(0x2bc..0x2bc + 100)?.to_vec();
    let tail = d.get(0x2bc + 100 * was..).unwrap_or(&[]).to_vec();
    d.truncate(0x2bc);
    put_pose(&mut d, 0x11c, le, &(DMat3::from_diagonal(size), DVec3::ZERO));
    put_pose(&mut d, 0x17c, le, &(DMat3::IDENTITY, mid));
    for (o, v) in [(0x280, 1), (0x284, 2), (0x288, nodes.len() as u32)] {
        d[o..o + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
    for (o, v) in [(0x28c, lo), (0x2a4, hi)] {
        v.to_array().iter().enumerate().for_each(|(j, x)| put64(&mut d, o + 8 * j, *x, le));
    }
    for p in nodes {
        let mut n = one.clone();
        n[..36].fill(0);
        p.to_array().iter().enumerate().for_each(|(j, x)| put64(&mut n, 8 * j, *x, le));
        d.extend(n);
    }
    d.extend(tail);
    w.put_block(ib, &d);
    put_name_words(w, ib, name, [0x0800_0040, 0x0040_0000]);
    new_object_material(w, ib);
    for (k, v) in [mid.to_array().to_vec(), vec![0.0, 0.0, 0.0, 1.0], vec![1.0; 3], vec![0.0; 3], vec![0.0; 3]].into_iter().enumerate() {
        let Some(b) = crate::objkeys::track_blocks(w, ib).and_then(|t| t[k]) else { continue };
        let mut d = w.block(b).to_vec();
        if let Some((offs, _, le)) = crate::br3::track_key_offsets(&d) {
            offs.iter().for_each(|&o| v.iter().enumerate().for_each(|(j, x)| put64(&mut d, o + 8 * j, *x, le)));
            w.put_block(b, &d);
        }
    }
    Some(ib)
}

/// Set or clear the saved-selection bit of the object whose record is block `ib`.
pub fn set_selected(w: &mut Writer, ib: u32, on: bool) {
    let mut d = w.block(ib).to_vec();
    if let Some(le) = endian_at(w, ib).filter(|_| d.len() >= 0x1dc) {
        crate::br3::put_selected_bit(&mut d, 0, le, on);
        w.put_block(ib, &d);
    }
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
    let from = parent_of(w, ptr);
    for l in object_lists(w) {
        let d = w.block(l.ib).to_vec();
        let all = list_entries(&d);
        let out: Vec<_> = all.iter().copied().filter(|e| e[2] != ptr).collect();
        if out.len() != all.len() {
            put_list(w, &l, &d, &out);
            if let Some(f) = from.filter(|_| out.is_empty()) {
                set_owner(w, f, false);
            }
        }
    }
    let left: Vec<_> = tracks(w).into_iter().filter(|(a, b)| *a != ptr && *b != ptr).collect();
    if left.len() != tracks(w).len() {
        set_tracks(w, &left);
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
        "C3dSphereLight", "C3dConeLight", "C3dCubeLight", "C3dParallelLight", "C3dPyrLightType", "C3dGroupType", "C3dObjList", "C3dPyramid", "C3dDisk", "C3dCircle", "C3dSquare",
    ];
    let inst = w.instances();
    // Root list keeps only the cameras.
    if let Some(root) = inst.get("C3dRootObjList").and_then(|v| v.first().copied()) {
        let d = w.block(root.ib).to_vec();
        let camr = u32::from_be_bytes(*b"camr");
        let out: Vec<_> = list_entries(&d).into_iter().filter(|e| e[0] == camr).collect();
        put_list(w, &root, &d, &out);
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
    if let Some((id, le, d)) = doc {
        let mut d = d.to_vec();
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
