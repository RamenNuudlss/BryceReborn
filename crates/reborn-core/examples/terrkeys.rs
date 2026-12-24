//! The terrains of a file with the keys of their own tracks: `terrkeys FILE...`.
use reborn_core::br3write::Writer;
use reborn_core::tracks::Track;

fn main() {
    for f in std::env::args().skip(1) {
        println!("{f}");
        let w = Writer::new(std::fs::read(&f).unwrap()).unwrap();
        let all = w.instances();
        for t in all.get("C3dHeightField").into_iter().flatten() {
            let d = w.block(t.ib);
            println!("  {}", String::from_utf8_lossy(&d[8..40]).trim_end_matches('\0'));
            for (at, class) in [(752, "HF_eGradShift"), (756, "HF_eHFMem"), (760, "HF_eGradient"), (764, "HF_eClipMin"), (768, "HF_eClipMax")] {
                let b: [u8; 4] = d[at..at + 4].try_into().unwrap();
                let Some(i) = all.get(class).into_iter().flatten().find(|i| [u32::from_le_bytes(b), u32::from_be_bytes(b)].contains(&i.ptr)) else { continue };
                let Some(tr) = Track::parse(w.block(i.ib)) else {
                    println!("    {class} not read");
                    continue;
                };
                for (t, word, v) in &tr.keys {
                    let sum = v.iter().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(*b as u32));
                    let val = match (v.len(), tr.le()) {
                        (8, true) => format!("{}", f64::from_le_bytes(v[..].try_into().unwrap())),
                        (8, false) => format!("{}", f64::from_be_bytes(v[..].try_into().unwrap())),
                        (4, true) => format!("{}", i32::from_le_bytes(v[..].try_into().unwrap())),
                        (4, false) => format!("{}", i32::from_be_bytes(v[..].try_into().unwrap())),
                        (n, _) => format!("{n} bytes, sum {sum:08x}"),
                    };
                    println!("    {class} {t:.4} word {word} {val}");
                }
            }
        }
    }
}
