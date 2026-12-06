//! sunword <scene.br3>...: the sun record's big-endian u32 at 268 (Environmental Attributes'
//! Starfield / Comets candidates) and 272.
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()) else { continue };
        for o in c.objects().into_iter().filter(|o| o.class == "C3dSunLight" && o.data.len() > 276) {
            let w = |k: usize| u32::from_be_bytes(o.data[k..k + 4].try_into().unwrap());
            println!("{:28} {:08x} {:08x}", std::path::Path::new(&f).file_stem().unwrap().to_string_lossy(), w(268), w(272));
        }
    }
}
