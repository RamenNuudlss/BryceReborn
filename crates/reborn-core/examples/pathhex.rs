//! pathhex <file.br3>..: every Obj_ePathT track as big-endian words.
fn main() {
    for f in std::env::args().skip(1) {
        let c = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()).unwrap();
        println!("== {f}");
        for o in c.objects().iter().filter(|o| o.class == "Obj_ePathT") {
            let le = o.data[8] != 0;
            for (k, w) in o.data.chunks(4).enumerate() {
                let Ok(b) = <[u8; 4]>::try_from(w) else { continue };
                let v = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
                if v != 0 {
                    print!(" {}:{v:x}", k * 4);
                }
            }
            println!(" len {}", o.data.len());
        }
    }
}
