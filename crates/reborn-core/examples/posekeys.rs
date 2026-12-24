//! posekeys <name> <file.br3>...: the record's flags, pose at 0x17c and keys of the objects or groups of that name.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for p in &a[1..] {
        let w = reborn_core::br3write::Writer::new(std::fs::read(p).unwrap()).unwrap();
        let inst = w.instances();
        for (c, v) in inst.iter().filter(|(c, _)| c.starts_with("C3d") && !c.contains("List")) {
            for i in v {
                let d = w.block(i.ib);
                if d.get(8..40).map(|n| String::from_utf8_lossy(n).split('\0').next().unwrap_or("").to_string()).as_deref() != Some(a[0].as_str()) || d.len() < 0x200 {
                    continue;
                }
                let le = reborn_core::br3::record_endian(d) != Some(false);
                let f = |d: &[u8], o: usize| { let b: [u8; 8] = d[o..o + 8].try_into().unwrap(); if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) } };
                println!("== {p} {c} block {} flags {:02x?}", i.ib, &d[0x10c..0x114]);
                println!("  m1 {:.4?}", (0..12).map(|k| f(d, 0x11c + 8 * k)).collect::<Vec<_>>());
                println!("  m2 {:.4?}", (0..12).map(|k| f(d, 0x17c + 8 * k)).collect::<Vec<_>>());
                for k in 0..5 {
                    let b: [u8; 4] = d[0x1ec + 4 * k..0x1f0 + 4 * k].try_into().unwrap();
                    let q = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
                    let Some((c, t)) = inst.iter().filter(|(c, _)| c.starts_with("Obj_e")).flat_map(|(c, v)| v.iter().map(move |i| (c, i))).find(|(_, i)| i.ptr == q) else { continue };
                    let t = w.block(t.ib);
                    let Some((offs, n, _)) = reborn_core::br3::track_key_offsets(t) else { continue };
                    let ts: Vec<f64> = offs.iter().enumerate().map(|(j, &o)| if j == 0 { 0.0 } else { f(t, o - 44) }).collect();
                    println!("  {c} {}", offs.iter().enumerate().map(|(j, &o)| format!("{:.3}:{:.4?}", ts.get(j).copied().unwrap_or(f64::NAN), (0..n / 8).take(4).map(|m| f(t, o + 8 * m)).collect::<Vec<_>>())).collect::<Vec<_>>().join(" "));
                }
            }
        }
    }
}
