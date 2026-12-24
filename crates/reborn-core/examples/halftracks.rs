//! halftracks <file.br3>…: the objects and groups that have some of the position, turn and size
//! tracks but not all, with whether their record is turned (T) or sized (S) by itself.
fn main() {
    for f in std::env::args().skip(1) {
        let Some(w) = std::fs::read(&f).ok().and_then(reborn_core::br3write::Writer::new) else { continue };
        let inst = w.instances();
        let ptrs: std::collections::HashSet<u32> = inst.iter().filter(|(c, _)| c.starts_with("Obj_e")).flat_map(|(_, v)| v.iter().map(|i| i.ptr)).collect();
        for (c, v) in inst.iter().filter(|(c, _)| c.starts_with("C3d") && !c.contains("List")) {
            for i in v {
                let d = w.block(i.ib);
                if d.len() < 0x210 {
                    continue;
                }
                let le = reborn_core::br3::record_endian(d) != Some(false);
                let has: Vec<bool> = (0..5).map(|k| {
                    let b: [u8; 4] = d[0x1ec + 4 * k..0x1f0 + 4 * k].try_into().unwrap();
                    ptrs.contains(&if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
                }).collect();
                if has[..3].iter().all(|h| *h) || !has.iter().any(|h| *h) {
                    continue;
                }
                let g = |o: usize| { let b: [u8; 8] = d[o..o + 8].try_into().unwrap(); if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) } };
                let m: Vec<f64> = (0..9).map(|j| g(0x17c + 8 * j)).collect();
                let turned = [1, 2, 3, 5, 6, 7].iter().any(|&j| m[j].abs() > 1e-6);
                let sized = (0..3).any(|r| ((m[3 * r].powi(2) + m[3 * r + 1].powi(2) + m[3 * r + 2].powi(2)).sqrt() - 1.0).abs() > 1e-6);
                let name = String::from_utf8_lossy(&d[8..40]).split('\0').next().unwrap_or("").to_string();
                println!("{} {c} {name}: {} {}{}", std::path::Path::new(&f).file_stem().unwrap().to_string_lossy(), has.iter().zip("ptsho".chars()).map(|(h, c)| if *h { c } else { '-' }).collect::<String>(), if turned { "T" } else { "" }, if sized { "S" } else { "" });
            }
        }
    }
}
