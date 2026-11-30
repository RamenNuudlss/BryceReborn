//! docwords <file.br3>...: the words of each file's document settings block (document and render
//! size, render flag word at 14).
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()) else { continue };
        let name = std::path::Path::new(&f).file_stem().unwrap().to_string_lossy().to_string();
        match c.doc_block() {
            Some((d, le)) => {
                let w: Vec<String> = (0..d.len() / 4)
                    .map(|k| {
                        let b = [d[4 * k], d[4 * k + 1], d[4 * k + 2], d[4 * k + 3]];
                        format!("{:x}", if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
                    })
                    .collect();
                println!("{name:26} len {} le {} {}", d.len(), le as u8, w.join(" "));
            }
            None => println!("{name:26} no block"),
        }
    }
}
