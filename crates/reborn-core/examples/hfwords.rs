//! hfwords <file.br3>...: each C3dHeightField record's name, length and its first 0x300 bytes as
//! u32 words in both byte orders (for comparing terrains across scenes).
fn main() {
    for a in std::env::args().skip(1) {
        let c = reborn_core::br3::Composite::parse(std::fs::read(&a).unwrap()).unwrap();
        for o in c.objects().iter().filter(|o| o.class.contains("HeightField")) {
            let le = reborn_core::br3::record_endian(&o.data).unwrap_or(true);
            let w: Vec<String> = o.data[..o.data.len().min(0x300)].chunks(4).filter(|c| c.len() == 4).map(|c| {
                let b: [u8; 4] = c.try_into().unwrap();
                format!("{:08x}", if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
            }).collect();
            println!("{}|{}|{}|{}", std::path::Path::new(&a).file_stem().unwrap().to_string_lossy(), o.name, o.data.len(), w.join(" "));
        }
    }
}
