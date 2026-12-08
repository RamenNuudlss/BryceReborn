//! objflags <file.br3>: each placed object's class, name and flag words 0x10c / 0x110 / 0x114 / 0x108.
fn main() {
    let a = std::env::args().nth(1).unwrap();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a).unwrap()).unwrap();
    for o in c.objects() {
        if !o.class.starts_with("C3d") || o.data.len() < 0x114 || o.class.contains("Camera") || o.class.contains("Material") || o.class.contains("Texture") || o.class.contains("Sky") {
            continue;
        }
        let le = reborn_core::br3::record_endian(&o.data).unwrap_or(false);
        let w = |p: usize| {
            let b = [o.data[p], o.data[p + 1], o.data[p + 2], o.data[p + 3]];
            if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
        };
        println!("{:<18} {:<20} {:08x} {:08x} {:08x} {:08x}", o.class, o.name, w(0x10c), w(0x110), w(0x114), w(0x108));
    }
}
