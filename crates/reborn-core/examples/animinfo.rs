//! animinfo <scene.br3>...: the animation settings block of each scene.
fn main() {
    for a in std::env::args().skip(1) {
        let imp = reborn_core::br3::import(std::fs::read(&a).unwrap()).unwrap();
        println!("{a}: {:?}", imp.anim);
    }
}
