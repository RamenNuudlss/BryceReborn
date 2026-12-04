//! texmap <scene.br3>...: every C3dTexture / CPictTexture record's name and placement (mode,
//! flags, scale, offset, rotation) from Mapping::parse.
fn main() {
    for f in std::env::args().skip(1) {
        let c = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()).expect("parse");
        println!("== {f}");
        for o in c.objects().into_iter().filter(|o| o.class == "C3dTexture" || o.class == "CPictTexture") {
            let le = o.data[0] == 1;
            let m = reborn_core::btexture::Mapping::parse(&o.data, le, o.class == "CPictTexture");
            println!("{:14} {:24} mode {} flags {:#x} scale {:?} offset {:?} quat {:?}", o.class, o.name, m.mode, m.flags, m.scale, m.offset, m.quat);
        }
    }
}
