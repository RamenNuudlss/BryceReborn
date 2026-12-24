//! The importer's notes on a scene: notes <in.br3>
fn main() {
    let imp = reborn_core::br3::import(std::fs::read(std::env::args().nth(1).unwrap()).unwrap()).unwrap();
    for n in &imp.notes {
        println!("{n}");
    }
    let c = &imp.scene.camera;
    println!("camera {:?} -> {:?} hi {:?}", c.position, c.target, c.hi);
}
