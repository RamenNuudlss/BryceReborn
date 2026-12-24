//! lightrec FILE…: the light records of files, with their tracks and materials.
use reborn_core::br3write::Writer;
fn main() {
    for f in std::env::args().skip(1) {
        let w = Writer::new(std::fs::read(&f).unwrap()).unwrap();
        println!("{f}");
        for (c, v) in w.instances().iter().filter(|(c, _)| c.contains("Light") && !c.starts_with("Light_") && c.as_str() != "C3dSunLight") {
            for i in v {
                let d = w.block(i.ib);
                let Some(le) = reborn_core::br3::record_endian(d) else { continue };
                let u = |d: &[u8], o: usize, le: bool| d.get(o..o + 4).map_or(0, |b| { let b: [u8; 4] = b.try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } });
                let g = |o: usize| f32::from_bits(u(d, o, le));
                let q = |o: usize| { let b: [u8; 8] = d[o..o + 8].try_into().unwrap(); if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) } };
                let n: String = d[8..40].iter().take_while(|b| **b != 0).map(|b| *b as char).collect();
                println!("  {c} {n:?} le {le} len {} 10c {:#x} 110 {:#x} colour {:?} int {}", d.len(), u(d, 0x10c, le), u(d, 0x110, le), [g(644), g(648), g(652)], q(656));
                println!("    tail {:?}", (664..d.len() - 3).step_by(4).filter(|o| u(d, *o, le) != 0).map(|o| format!("{o}:{:#x}/{}", u(d, o, le), g(o))).collect::<Vec<_>>());
                for (tc, tv) in w.instances().iter().filter(|(c, _)| c.contains("_e") || c.starts_with("Light_")) {
                    for t in tv {
                        for o in (356..d.len() - 3).step_by(4).filter(|o| u(d, *o, le) == t.ptr) {
                            let b = w.block(t.ib);
                            println!("    track {tc} at {o}: len {} head {:?} value {:?}", b.len(), &b[..12], &b[192.min(b.len())..b.len().min(224)]);
                        }
                    }
                }
                if let Some(m) = reborn_core::matsave::material_of(&w, i.ib) {
                    let m = w.block(m.ib);
                    let le = m[0] == 1;
                    println!("    material {:?}", (264..m.len() - 3).step_by(4).filter(|o| u(m, *o, le) != 0).map(|o| format!("{o}:{:#x}/{}", u(m, o, le), f32::from_bits(u(m, o, le)))).collect::<Vec<_>>());
                }
            }
        }
    }
}
