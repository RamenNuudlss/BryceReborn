//! pathkeys <file.br3>..: every Obj_ePathT track's keys (time, place along the path) with the
//! record it belongs to, and that record's own position track value.
fn main() {
    for f in std::env::args().skip(1) {
        let c = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()).unwrap();
        println!("== {f}");
        let raw = c.objects();
        for (i, o) in raw.iter().enumerate().filter(|(_, o)| o.class == "Obj_ePathT") {
            let d = &o.data;
            let le = u32::from_le_bytes(d[8..12].try_into().unwrap()) < 4096;
            let w = |a: usize| { let b: [u8; 4] = d[a..a + 4].try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } };
            let q = |a: usize| { let b: [u8; 8] = d[a..a + 8].try_into().unwrap(); if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) } };
            let n = w(8) as usize;
            let owner = raw[i..].iter().find(|x| x.class.starts_with("C3d") && x.class != "C3dBaseMaterial" && x.class != "C3dTexture");
            println!("  {:?} n {n} le {le} len {}: {:?}", owner.map(|o| o.name.as_str()), d.len(), (0..n).map(|k| (if k == 0 { 0.0 } else { q(148 + 48 * k) }, f32::from_bits(w(192 + 48 * k)))).collect::<Vec<_>>());
            if let Some(p) = raw[..i].iter().rev().take(6).chain(raw[i..].iter().take(6)).find(|x| x.class == "Obj_ePosition") {
                let e = &p.data;
                let ple = u32::from_le_bytes(e[8..12].try_into().unwrap()) < 4096;
                let g = |a: usize| { let b: [u8; 4] = e[a..a + 4].try_into().unwrap(); f32::from_bits(if ple { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) };
                println!("     position n {} : {} {} {}", if ple { e[8] } else { e[11] }, g(192), g(196), g(200));
            }
        }
    }
}
