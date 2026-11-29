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
            let d = |i: usize| {
                let mut b = [0u8; 8];
                b.copy_from_slice(&o.data[i..i + 8]);
                if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
            };
            println!("{name:26} {:22} w476 {:#x} d704 {:.6} d712 {:.6} d720 {:.6} d728 {:.6} d736 {:.6} faces772 {:#x} boolfaces776 {:#x} smooth780 {:#x}", o.name, w(476), d(704), d(712), d(720), d(728), d(736), w(772), w(776), w(780));
        }
    }
}
