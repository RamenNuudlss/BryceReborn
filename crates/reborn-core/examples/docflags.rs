//! docflags <scene.br3>...: document size and the screen-render record (width, height, flag word).
fn main() {
    for a in std::env::args().skip(1) {
        let imp = reborn_core::br3::import(std::fs::read(&a).unwrap()).unwrap();
        println!("{a}: doc {:?} render {:?}", imp.doc_size, imp.scene.screen_render.map(|r| (r.0, r.1, format!("{:#x}", r.2))));
    }
}
