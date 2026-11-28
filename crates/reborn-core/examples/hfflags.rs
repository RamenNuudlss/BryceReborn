//! hfflags <file.br3>...: every height field's record words at 476 and 480 (little-endian files) and whether its
//! grid is run-length stored (tag at 744), for finding the per-terrain clip attribute.
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()) else { continue };
        for o in c.objects().iter().filter(|o| o.class == "C3dHeightField") {
            let le = o.data[0] == 1;
            let w = |i: usize| {
                let b = [o.data[i], o.data[i + 1], o.data[i + 2], o.data[i + 3]];
                if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
            };
            let name = std::path::Path::new(&f).file_stem().unwrap().to_string_lossy().to_string();
            println!("{name:26} {:22} len {:7} w476 {:#x} w480 {:#x} w272 {:#x} w744 {:#x}", o.name, o.data.len(), w(476), w(480), w(0x110), w(744));
        }
    }
}
