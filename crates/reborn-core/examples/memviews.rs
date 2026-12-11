//! memviews <scene.br3>...: which view memories hold a view (Composite::memory_views).
fn main() {
    for f in std::env::args().skip(1) {
        let c = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()).expect("parse");
        println!("{f} {:?}", c.memory_views());
    }
}
