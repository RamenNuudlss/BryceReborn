//! memflags <scene.br3>...: root list camera slots 0..15 with name and record words 0x10c / 0x110.
fn main() {
    for f in std::env::args().skip(1) {
        let c = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()).expect("parse");
        let objs = c.objects();
        let Some(root) = objs.iter().find(|o| o.class == "C3dRootObjList") else { continue };
        let w = |d: &[u8], o: usize| d.get(o..o + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        print!("{}:", std::path::Path::new(&f).file_stem().unwrap().to_string_lossy());
        for k in 0..16 {
            let p = w(&root.data, 0x14 + 16 * k);
            if let Some(cam) = objs.iter().find(|o| o.class == "C3dBaseCamera" && o.ptr == p) {
                print!(" {k}:{}:{:x}:{:x}", cam.name, w(&cam.data, 0x10c), w(&cam.data, 0x110));
            }
        }
        println!();
    }
}
