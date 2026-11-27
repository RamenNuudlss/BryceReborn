//! sunflags <scene.br3>...: the sun record's flag word at 0x110 (Bryce memory +0x87c).
fn main() {
    for f in std::env::args().skip(1) {
        let c = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()).unwrap();
        for o in c.objects().into_iter().filter(|o| o.class == "C3dSunLight") {
            let d = &o.data;
            let be = u32::from_be_bytes([d[0x110], d[0x111], d[0x112], d[0x113]]);
            let le = u32::from_le_bytes([d[0x110], d[0x111], d[0x112], d[0x113]]);
            println!("{:28} be {be:08x} le {le:08x}", std::path::Path::new(&f).file_stem().unwrap().to_string_lossy());
        }
    }
}
