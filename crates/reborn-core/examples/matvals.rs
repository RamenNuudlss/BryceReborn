//! matvals <file.br3> <transparency>: matching material records' eight value blocks (file 580 + 40k: the f32 value
//! and the 28 bytes before it as u32 words), for reading which channels carry a texture.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let objs = c.objects();
    for (i, o) in objs.iter().enumerate() {
        // every material record whose transparency value (block 3) is within 0.005 of the argument
        let _ = i;
        for m in [o] {
            if !m.class.contains("Material") || m.data.len() < 900 { continue; }
            if (f32::from_be_bytes(m.data[700..704].try_into().unwrap()) - a[2].parse::<f32>().unwrap()).abs() > 0.005 { continue; }
            println!("{} {} len {}", m.class, m.name, m.data.len());
            for k in 0..8 {
                let at = 580 + 40 * k;
                let w: Vec<String> = (0..10).map(|j| format!("{:08x}", u32::from_be_bytes(m.data[at - 28 + 4 * j..at - 24 + 4 * j].try_into().unwrap()))).collect();
                println!("  value {k}: {:.4}  words {}", f32::from_be_bytes(m.data[at..at + 4].try_into().unwrap()), w.join(" "));
            }
        }
    }
}
