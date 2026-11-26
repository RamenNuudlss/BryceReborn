//! docdump <file.br3>...: the document settings block as 32-bit words (for decoding).
fn main() {
    for a in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&a).unwrap_or_default()) else { continue };
        let Some((d, le)) = c.doc_block() else {
            println!("{a} none");
            continue;
        };
        let w: Vec<String> = (0..d.len() / 4).map(|i| {
            let b = [d[4 * i], d[4 * i + 1], d[4 * i + 2], d[4 * i + 3]];
            format!("{:08x}", if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
        }).collect();
        println!("{} {}", std::path::Path::new(&a).file_stem().unwrap().to_string_lossy(), w.join(" "));
    }
}
