// docblock <scene.br3>...: the document settings block's words, one scene per line.
fn main() {
    for p in std::env::args().skip(1) {
        let comp = reborn_core::br3::Composite::parse(std::fs::read(&p).unwrap()).unwrap();
        let Some((d, le)) = comp.doc_block() else { println!("{p}: none"); continue };
        let w: Vec<String> = d.chunks(4).map(|c| { let b = [c[0], c[1], c.get(2).copied().unwrap_or(0), c.get(3).copied().unwrap_or(0)]; format!("{:08x}", if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) }).collect();
        println!("{}", w.join(" "));
    }
}
