//! torusradii <file.br3>...: each torus's radii in its record and at the keys of its radius tracks.
fn main() {
    for f in std::env::args().skip(1) {
        let bytes = std::fs::read(&f).unwrap();
        let Ok(c) = reborn_core::br3::Composite::parse(bytes.clone()) else { continue };
        let name = std::path::Path::new(&f).file_stem().unwrap().to_string_lossy().into_owned();
        for o in c.objects().iter().filter(|o| o.class == "C3dTorusType") {
            let d = &o.data;
            let v = |o: usize, le: bool| { let b: [u8; 8] = d[o..o + 8].try_into().unwrap(); if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) } };
            let (a, b) = [true, false].iter().map(|l| (v(0x284, *l), v(0x28c, *l))).find(|(a, b)| (1e-3..1e3).contains(&(a + b))).unwrap_or_default();
            println!("{name} record {a} {b}");
        }
        for i in reborn_core::tracks::items(&bytes) {
            for t in &i.props {
                if t.name.contains("Radius") {
                    let Some(k) = reborn_core::tracks::get(&bytes, t.block) else { continue };
                    println!("  {} {} {:?}", i.name, t.name, k.keys.iter().map(|k| (k.0, (0..k.2.len() / 8).map(|j| { let b: [u8; 8] = k.2[8 * j..8 * j + 8].try_into().unwrap(); (f64::from_le_bytes(b), f64::from_be_bytes(b)) }).collect::<Vec<_>>(), k.2.len())).collect::<Vec<_>>());
                }
            }
        }
    }
}
