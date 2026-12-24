//! keyraw <file.br3> <name>: the tracks of the objects of that name, head words and every key's bytes as numbers.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let w = reborn_core::br3write::Writer::new(std::fs::read(&a[0]).unwrap()).unwrap();
    let inst = w.instances();
    for (c, v) in inst.iter().filter(|(c, _)| c.starts_with("C3d") && !c.contains("List")) {
        for i in v {
            let d = w.block(i.ib);
            if d.get(8..40).map(|n| String::from_utf8_lossy(n).split('\0').next().unwrap_or("").to_string()).as_deref() != Some(a[1].as_str()) || d.len() < 0x200 {
                continue;
            }
            let le = reborn_core::br3write::endian_at(&w, i.ib) != Some(false);
            println!("== {c} block {}", i.ib);
            for k in 0..5 {
                let b: [u8; 4] = d[0x1ec + 4 * k..0x1f0 + 4 * k].try_into().unwrap();
                let q = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
                let Some((c, t)) = inst.iter().filter(|(c, _)| c.starts_with("Obj_e")).flat_map(|(c, v)| v.iter().map(move |i| (c, i))).find(|(_, i)| i.ptr == q) else { continue };
                let t = w.block(t.ib);
                let Some((offs, n, tle)) = reborn_core::br3::track_key_offsets(t) else { continue };
                let f = |o: usize| t.get(o..o + 8).map_or(f64::NAN, |b| { let b: [u8; 8] = b.try_into().unwrap(); if tle { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) } });
                let u = |o: usize| t.get(o..o + 4).map_or(0, |b| { let b: [u8; 4] = b.try_into().unwrap(); if tle { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } });
                println!("  {c} len {} vlen {n} head {:x?}", t.len(), (32..48).map(|j| u(4 * j)).collect::<Vec<_>>());
                for &o in &offs {
                    println!("    before {:?} [{:x}] value {:?} after {:?}", f(o - 44), u(o - 4), (0..3).map(|j| f(o + 8 * j)).collect::<Vec<_>>(), f(o + n));
                }
            }
        }
    }
}
