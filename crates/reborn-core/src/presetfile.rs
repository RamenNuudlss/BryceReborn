//! Export: one preset of a library file written as a preset file of its own.
//!
//! Real capture (workdata-only real/lexp2: Sky & Fog library, "The Big Sky" picked, Export, saved
//! as exp.bsk) gives a fresh compact composite, not a copy of the library:
//! - the header is the library's own with the table bytes (0x24c), id capacity (0x260) and
//!   last id (0x264) set for the new file; one block table of 128 entries;
//! - ids 1..16 are allocated but empty, 17 is the registry (16 entries of 32 bytes: the class
//!   name, then its list and header ids stored one lower) and 18 its header (0x20, 0x10, 0x10,
//!   class count);
//! - each class kept gets the next two ids: its list (32 entries of 60 bytes, copied from the
//!   library's entries with new ids) and its header (0x3c, 0x20, 0x20, count, the rest as the
//!   library's); then each of its instances gets two ids: its record and the block after it
//!   (empty, or the preview's 80-byte "imgeiv32" information);
//! - the classes come in the library registry's order with CPresetDescr moved last
//!   (C3dTexture, C3dBaseSky, C3dSunLight, skyprevcimage, CPresetDescr);
//! - the file lays out the registry header, then each class's header and records, then the
//!   lists last class first, then the registry;
//! - kept are the instances sharing the preview's runtime pointer (a preset's sky, sun, preview
//!   and descriptor; a material preset's material, preview and descriptor, Simple&Fast.mat),
//!   and the C3dTexture instances whose pointer the kept records hold.
//!
//! Ours matches that file block for block (same ids, sizes and offsets). It differs only in
//! runtime pointers, which real Bryce renumbers and we keep from the library, and in unset
//! bytes of the registry and list entries. Pictures copied from the library keep their
//! instance ids, so no other fields need changing.

use crate::br3::Composite;

fn be32(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}
fn put(d: &mut [u8], o: usize, v: u32) {
    d[o..o + 4].copy_from_slice(&v.to_be_bytes());
}

struct Inst {
    class: usize,
    ptr: u32,
    ib: u32,
    entry: Vec<u8>,
}

/// The index-th preset (in the order of its `prev_class` preview records) of a library file,
/// as a preset file of its own.
pub fn extract(data: &[u8], prev_class: &str, index: usize) -> Option<Vec<u8>> {
    let c = Composite::parse(data.to_vec()).ok()?;
    let classes = c.classes();
    let reg = c.block(17).to_vec();
    let reg_entry = |name: &str| reg.chunks_exact(32).find(|e| e[..16].iter().take_while(|&&b| b != 0).eq(name.as_bytes().iter())).map(|e| e.to_vec());
    let mut inst = Vec::new();
    for (k, (_, _, list)) in classes.iter().enumerate() {
        for e in c.block(*list).chunks_exact(60) {
            if be32(e, 0) != 0 && be32(e, 8) != 0 && !c.block(be32(e, 8)).is_empty() {
                inst.push(Inst { class: k, ptr: be32(e, 0), ib: be32(e, 8), entry: e.to_vec() });
            }
        }
    }
    inst.sort_by_key(|i| i.ib);
    let prev = classes.iter().position(|(n, _, _)| n == prev_class)?;
    let ptr = inst.iter().filter(|i| i.class == prev).nth(index)?.ptr;
    let mut keep: Vec<&Inst> = inst.iter().filter(|i| i.ptr == ptr).collect();
    // (the preview's picture bytes are not searched: they could hold anything)
    let held = |p: u32| keep.iter().filter(|k| k.class != prev).any(|k| c.block(k.ib).windows(4).any(|w| w == p.to_le_bytes()));
    let tex: Vec<&Inst> = inst.iter().filter(|i| classes[i.class].0 == "C3dTexture" && held(i.ptr)).collect();
    keep.splice(0..0, tex);
    let descr = classes.iter().position(|(n, _, _)| n == "CPresetDescr");
    let mut order: Vec<usize> = (0..classes.len()).filter(|k| Some(*k) != descr && keep.iter().any(|i| i.class == *k)).collect();
    order.extend(descr.filter(|d| keep.iter().any(|i| i.class == *d)));

    let mut blocks: std::collections::HashMap<u32, Vec<u8>> = Default::default();
    let (mut layout, mut lists, mut regs) = (Vec::new(), Vec::new(), Vec::new());
    let mut next = 19u32;
    for &k in &order {
        let (name, _, src_list) = &classes[k];
        let (l, h) = (next, next + 1);
        let mine: Vec<&&Inst> = keep.iter().filter(|i| i.class == k).collect();
        let mut hdr = c.block(src_list + 1).to_vec();
        if hdr.len() < 16 {
            return None;
        }
        put(&mut hdr, 4, 32);
        put(&mut hdr, 12, mine.len() as u32);
        blocks.insert(h, hdr);
        layout.push(h);
        let mut lb = vec![0u8; 60 * 32.max(mine.len())];
        let mut cur = h;
        for (j, i) in mine.iter().enumerate() {
            let r = cur + 1;
            cur = r + 1;
            let mut e = i.entry.clone();
            put(&mut e, 4, r - 1);
            put(&mut e, 8, r);
            lb[60 * j..60 * j + 60].copy_from_slice(&e);
            blocks.insert(r, c.block(i.ib).to_vec());
            layout.push(r);
            let aux = c.block(i.ib + 1).to_vec();
            if !aux.is_empty() {
                layout.push(cur);
            }
            blocks.insert(cur, aux);
        }
        blocks.insert(l, lb);
        lists.push(l);
        let mut e = reg_entry(name)?;
        put(&mut e, 16, l - 1);
        put(&mut e, 20, l);
        regs.push(e);
        next = cur + 1;
    }
    let last = next - 1;
    let mut r = vec![0u8; 512.max(32 * regs.len())];
    for (k, e) in regs.iter().enumerate() {
        r[32 * k..32 * k + 32].copy_from_slice(e);
    }
    blocks.insert(17, r);
    let mut rh = c.block(18).to_vec();
    if rh.len() < 16 {
        return None;
    }
    put(&mut rh, 12, regs.len() as u32);
    blocks.insert(18, rh);
    let mut all = vec![18];
    all.extend(layout);
    all.extend(lists.iter().rev());
    all.push(17);

    let ntab = (last as usize).div_ceil(128);
    let mut out = data.get(..0x290)?.to_vec();
    let mut tab_at = Vec::new();
    for _ in 0..ntab {
        tab_at.push(out.len());
        out.extend_from_slice(&1548u32.to_be_bytes());
        out.extend_from_slice(&1536u32.to_be_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend(std::iter::repeat(0).take(1536));
    }
    let mut at = std::collections::HashMap::new();
    for id in all {
        let b = &blocks[&id];
        at.insert(id, out.len());
        out.extend_from_slice(&(b.len() as u32 + 12).to_be_bytes());
        out.extend_from_slice(&(b.len() as u32).to_be_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(b);
    }
    for t in 0..ntab {
        let link = tab_at.get(t + 1).copied().unwrap_or(0) as u32;
        put(&mut out, tab_at[t] + 8, link);
        for j in 0..128 {
            let id = (t * 128 + j + 1) as u32;
            if id > last {
                break;
            }
            let e = tab_at[t] + 12 + 12 * j;
            put(&mut out, e, 0x0100_0000);
            if let Some(b) = blocks.get(&id).filter(|b| !b.is_empty()) {
                put(&mut out, e + 4, b.len() as u32);
                put(&mut out, e + 8, at[&id] as u32);
            }
        }
    }
    put(&mut out, 0x24c, (ntab * 1536) as u32);
    put(&mut out, 0x260, (ntab * 128) as u32);
    put(&mut out, 0x264, last);
    Some(out)
}
