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
    anchor: Option<u32>,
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
                    blocks.insert(id, data[off + 12..off + 12 + sz].to_vec());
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
        // Bryce reads the document-settings block at the header's "last id": when new ids were
        // allocated above it, move that block up to stay last.
        if std::env::var_os("HOODOO_NODOCMOVE").is_none() {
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

    /// Each class's first instance header block holds the class's instance count (word 3, big-endian).
    fn bump_count(&mut self, list: u32, delta: i32) {
        let lb = self.block(list).to_vec();
        for e in lb.chunks_exact(60) {
            let ia = be32(e, 4);
            if be32(e, 0) != 0 && self.block(ia).len() >= 16 {
                let mut h = self.block(ia).to_vec();
                let n = (be32(&h, 12) as i32 + delta).max(0) as u32;
                put_be32(&mut h, 12, n);
                self.put_block(ia, &h);
                return;
            }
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

/// Bryce class for a Hoodoo shape (primitives only for now).
pub fn class_for(shape: &crate::scene::Shape) -> Option<&'static str> {
    use crate::scene::Shape;
    Some(match shape {
        Shape::Sphere { .. } => "C3dSphere",
        Shape::Cube { .. } => "C3dCube",
        Shape::Cylinder => "C3dCylinder",
        Shape::Cone => "C3dCone",
        Shape::Torus { .. } => "C3dTorusType",
        Shape::Plane { .. } => "C3dPlane",
        _ => return None,
    })
}

const OBJ_MATERIAL: usize = 0x118;
const OBJ_TRACKS: usize = 0x1ec; // five pointers: position, orient, scale, shear, origin

/// Add a copy of an object of class `class` named `name`; returns its record block id, or None when
/// the file has no object of that class to copy.
pub fn add_object(w: &mut Writer, class: &str, name: &str) -> Option<u32> {
    let inst = w.instances();
    let by_ptr: HashMap<u32, (String, Inst)> = inst.iter().flat_map(|(c, v)| v.iter().map(move |i| (i.ptr, (c.clone(), *i)))).collect();
    // Prefer a template whose instance header block is empty, as Bryce's own new objects have.
    let template = *inst.get(class)?.iter().min_by_key(|i| w.block(i.ia).len())?;
    // Lay the new records out before the scene's object list (and any group lists) that will
    // point at them: anchor on whichever of those comes first in the file.
    let lists: Vec<u32> = ["C3dRootObjList", "C3dObjList"].iter().flat_map(|c| inst.get(*c).cloned().unwrap_or_default()).map(|i| i.ib).collect();
    w.anchor = if std::env::var_os("HOODOO_NOANCHOR").is_some() {
        None
    } else {
        w.order.iter().find_map(|c| match c {
            Err(id) if lists.contains(id) => Some(*id),
            _ => None,
        })
    };
    let rec = w.block(template.ib).to_vec();
    if rec.len() < OBJ_TRACKS + 20 {
        return None;
    }
    // Pointers are opaque handles; new ones just have to be unique.
    let mut next_ptr = by_ptr.keys().copied().max().unwrap_or(0x100000).max(0x100000) + 0x100;
    let mut fresh = || {
        next_ptr += 0x100;
        next_ptr
    };
    // Material first: an object's material is the one written just before it.
    let mat_ptr_old = le32(&rec, OBJ_MATERIAL);
    let mut new_rec = rec.clone();
    let skip = |k: &str| std::env::var("HOODOO_ADDSKIP").is_ok_and(|v| v.contains(k));
    if let Some((_, mt)) = by_ptr.get(&mat_ptr_old).filter(|(c, _)| c == "C3dBaseMaterial" && !skip("mat")) {
        let mut mrec = w.block(mt.ib).to_vec();
        // Drop the material's animation tracks (the copy is static).
        for o in (0x380..mrec.len().min(0x3d0)).step_by(4) {
            if by_ptr.get(&le32(&mrec, o)).is_some_and(|(c, _)| c.starts_with("Mat_e")) {
                mrec[o..o + 4].fill(0);
            }
        }
        let p = fresh();
        w.clone_inst(mt, p, mrec, None);
        new_rec[OBJ_MATERIAL..OBJ_MATERIAL + 4].copy_from_slice(&p.to_le_bytes());
    }
    for k in 0..5 {
        let o = OBJ_TRACKS + 4 * k;
        if let Some((_, tt)) = by_ptr.get(&le32(&rec, o)).filter(|_| !skip("tracks")) {
            let data = w.block(tt.ib).to_vec();
            let p = fresh();
            w.clone_inst(tt, p, data, None);
            new_rec[o..o + 4].copy_from_slice(&p.to_le_bytes());
        }
    }
    // Name at offset 8 (32 bytes).
    new_rec[8..40].fill(0);
    let nb = name.as_bytes();
    new_rec[8..8 + nb.len().min(31)].copy_from_slice(&nb[..nb.len().min(31)]);
    let obj_ptr = fresh();
    let ib = w.clone_inst(&template, obj_ptr, new_rec, Some(name));
    // Root object list entry, copied from the template's entry in whichever list holds it.
    let root = inst.get("C3dRootObjList")?.first().copied()?;
    let mut entry = None;
    for lists in ["C3dRootObjList", "C3dObjList"] {
        for l in inst.get(lists).into_iter().flatten() {
            let d = w.block(l.ib);
            for k in (12..d.len().saturating_sub(15)).step_by(16) {
                if le32(d, k + 8) == template.ptr {
                    entry = Some(d[k..k + 16].to_vec());
                }
            }
        }
    }
    if skip("root") {
        return Some(ib);
    }
    let mut e = entry?;
    e[8..12].copy_from_slice(&obj_ptr.to_le_bytes());
    e[12..16].fill(0);
    let mut rl = w.block(root.ib).to_vec();
    let n = le32(&rl, 8);
    rl[8..12].copy_from_slice(&(n + 1).to_le_bytes());
    rl.extend_from_slice(&e);
    w.put_block(root.ib, &rl);
    w.set_list_count(&root, n + 1);
    Some(ib)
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
    // Free the class-list slot.
    if let Some(i) = inst.values().flatten().find(|i| i.ib == ib).copied() {
        let mut lb = w.block(i.list).to_vec();
        let was_first = w.block(i.ia).len() >= 16;
        lb[i.at..i.at + 60].fill(0);
        w.put_block(i.list, &lb);
        if !was_first {
            w.bump_count(i.list, -1);
        }
    }
}

#[cfg(test)]
mod tests {
    /// Re-serialising an untouched file reproduces it exactly (HOODOO_SCENES = folder of .br3).
    #[test]
    fn identity() {
        let Ok(dir) = std::env::var("HOODOO_SCENES") else { return };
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
