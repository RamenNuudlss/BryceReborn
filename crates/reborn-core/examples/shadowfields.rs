//! shadowfields <file.dat>...: the shadow words of every colour ("coel"), image ("imel") and
//! text ("txel") element record: flags, layer, offset, blur and opacity, read where Axiom's
//! element loaders read them (coel: 0x9c, 0x68, 0x6c, 0x70, 0x74, 0x78; Axiom.dll 0x10041cb0).
//! For imel and txel the words around are printed raw.
use reborn_core::br3::Composite;
fn be(d: &[u8], o: usize) -> u32 {
    if o + 4 <= d.len() { u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) } else { 0 }
}
fn main() {
    for a in std::env::args().skip(1) {
        let Ok(c) = Composite::parse(std::fs::read(&a).unwrap_or_default()) else { continue };
        println!("{a}");
        for (class, _, list) in c.classes() {
            if !matches!(class.as_str(), "coel" | "imel" | "txel") {
                continue;
            }
            for e in c.block(list).chunks_exact(60) {
                let (ia, ib) = (be(e, 4), be(e, 8));
                if ia == 0 && ib == 0 {
                    continue;
                }
                let name: String = e[12..44].iter().take_while(|&&b| b != 0).map(|&b| b as char).collect();
                let d = c.block(ib);
                if class == "coel" {
                    println!("  coel {name:28} len {:#x} flags {:#x} layer {} offset ({}, {}) blur {} opacity {}", d.len(), be(d, 0x9c), be(d, 0x68), be(d, 0x6c) as i32, be(d, 0x70) as i32, be(d, 0x74), f32::from_bits(be(d, 0x78)));
                } else {
                    let words: Vec<String> = (0x88..d.len().min(0x110)).step_by(4).map(|o| format!("{:x}", be(d, o))).collect();
                    println!("  {class} {name:28} len {:#x} [0x88..] {}", d.len(), words.join(" "));
                }
            }
        }
    }
}
