//! Debug tool: br3edit in.br3 out.br3 mode
//! modes: same | grow (re-put the root list unchanged) | alloc (add one empty block) | add:<class>
use hoodoo_core::br3write::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut w = Writer::new(std::fs::read(&a[1]).unwrap()).unwrap();
    let inst = w.instances();
    match a[3].as_str() {
        "same" => {}
        "grow" => {
            let r = inst["C3dRootObjList"][0];
            let d = w.block(r.ib).to_vec();
            w.put_block(r.ib, &d);
        }
        "alloc" => {
            let id = w.alloc_id();
            w.put_block(id, &[0u8; 32]);
        }
        m if m.starts_with("add:") => {
            println!("{:?}", add_object(&mut w, &m[4..], "new one"));
        }
        m if m.starts_with("del:") => remove_object(&mut w, m[4..].parse().unwrap()),
        "rootsame" => {
            // Rewrite the root list through the same path add/remove use, contents unchanged.
            let r = inst["C3dRootObjList"][0];
            let d = w.block(r.ib).to_vec();
            let mut e = d.clone();
            e.push(0);
            w.put_block(r.ib, &e);
            w.put_block(r.ib, &d);
        }
        m if m.starts_with("transplant:") => {
            // Copy an object (record, material, tracks, root entry) verbatim from another file.
            let src = Writer::new(std::fs::read(&m[11..]).unwrap()).unwrap();
            let si = src.instances();
            let name = std::env::var("OBJ").unwrap();
            let (cls, o) = si.iter().flat_map(|(c, v)| v.iter().map(move |i| (c.clone(), *i))).find(|(_, i)| {
                let d = src.block(i.ib);
                d.len() > 40 && d[8..40].split(|&b| b == 0).next() == Some(name.as_bytes())
            }).unwrap();
            let rec = src.block(o.ib).to_vec();
            let le = |o: usize| u32::from_le_bytes([rec[o], rec[o + 1], rec[o + 2], rec[o + 3]]);
            let by_ptr: std::collections::HashMap<u32, (String, Inst)> = si.iter().flat_map(|(c, v)| v.iter().map(move |i| (i.ptr, (c.clone(), *i)))).collect();
            for off in [0x118usize, 0x1ec, 0x1f0, 0x1f4, 0x1f8, 0x1fc] {
                if let Some((c, i)) = by_ptr.get(&le(off)) {
                    let t = inst[c.as_str()][0];
                    let d = src.block(i.ib).to_vec();
                    w.clone_inst(&t, i.ptr, d, None);
                }
            }
            let t = inst[cls.as_str()][0];
            w.clone_inst(&t, o.ptr, rec.clone(), Some(&name));
            let root = inst["C3dRootObjList"][0];
            let mut rl = w.block(root.ib).to_vec();
            let n = u32::from_le_bytes([rl[8], rl[9], rl[10], rl[11]]);
            rl[8..12].copy_from_slice(&(n + 1).to_le_bytes());
            let sr = src.block(si["C3dRootObjList"][0].ib).to_vec();
            let e = (12..sr.len()).step_by(16).find(|&k| u32::from_le_bytes([sr[k + 8], sr[k + 9], sr[k + 10], sr[k + 11]]) == o.ptr).unwrap();
            rl.extend_from_slice(&sr[e..e + 16]);
            w.put_block(root.ib, &rl);
            w.set_list_count(&root, n + 1);
        }
        "ungroup" => {
            // Move Sphere 1 (ptr 0xa6ff88) from its group list to the root list.
            let ptr = 0xa6ff88u32;
            let mut entry = None;
            for l in inst["C3dObjList"].clone() {
                let d = w.block(l.ib).to_vec();
                let mut out = d[..12].to_vec();
                let mut n = 0u32;
                for e in d[12..].chunks(16) {
                    if u32::from_le_bytes([e[8], e[9], e[10], e[11]]) == ptr {
                        entry = Some(e.to_vec());
                        continue;
                    }
                    n += 1;
                    out.extend_from_slice(e);
                }
                if out.len() != d.len() {
                    out[8..12].copy_from_slice(&n.to_le_bytes());
                    w.put_block(l.ib, &out);
                    w.set_list_count(&l, n);
                }
            }
            let root = inst["C3dRootObjList"][0];
            let mut rl = w.block(root.ib).to_vec();
            let n = u32::from_le_bytes([rl[8], rl[9], rl[10], rl[11]]) + 1;
            rl[8..12].copy_from_slice(&n.to_le_bytes());
            rl.extend_from_slice(&entry.unwrap());
            w.put_block(root.ib, &rl);
            w.set_list_count(&root, n);
        }
        "renumber" => {
            // Move Sphere 1's record to fresh block ids (same pointer, same slot).
            let i = inst["C3dSphere"].iter().copied().find(|i| i.ptr == 0xa6ff88).unwrap();
            let rec = w.block(i.ib).to_vec();
            let mut ia = w.alloc_id();
            if ia % 2 == 1 {
                ia = w.alloc_id();
            }
            w.put_block(ia, &[]);
            let ib = w.alloc_id();
            if std::env::var_os("INPLACE").is_some() {
                w.move_id(i.ib, ib);
            } else {
                w.put_block(ib, &rec);
                w.put_block(i.ib, &[]);
            }
            let mut lb = w.block(i.list).to_vec();
            lb[i.at + 4..i.at + 8].copy_from_slice(&ia.to_be_bytes());
            lb[i.at + 8..i.at + 12].copy_from_slice(&ib.to_be_bytes());
            w.put_block(i.list, &lb);
        }
        _ => panic!("mode"),
    }
    std::fs::write(&a[2], w.serialize()).unwrap();
}
