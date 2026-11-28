//! gturbscan <file.br3>...: textures whose texture-wide distortion has a noise type (header word 0x10,
//! bits 2..7) and their amount (0x14): "reader" = type set, amount 0 (Bryce's 0x5a6570 leaves the
//! shifted bump points stale), "writer" = type set, amount != 0.
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()) else { continue };
        for o in c.objects().iter().filter(|o| o.class == "C3dTexture") {
            let le = o.data[0] == 1;
            let base = 0x1f8;
            if o.data.len() < base + 0x420 {
                continue;
            }
            let i = |off: usize| {
                let b = [o.data[base + off], o.data[base + off + 1], o.data[base + off + 2], o.data[base + off + 3]];
                if le { i32::from_le_bytes(b) } else { i32::from_be_bytes(b) }
            };
            let (w, amount) = (i(0x10), i(0x14));
            if (w >> 2) & 63 != 0 {
                let name = std::path::Path::new(&f).file_stem().unwrap().to_string_lossy().to_string();
                println!("{name:28} {:24} type {:2} amount {:6} word41c {} {}", o.name, (w >> 2) & 63, amount, i(0x41c), if amount == 0 { "READER" } else { "writer" });
            }
        }
    }
}
