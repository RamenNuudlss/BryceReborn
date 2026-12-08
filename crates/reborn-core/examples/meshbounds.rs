//! meshbounds <file.br3>: each mesh object's local bounds (wire::local_bounds).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in &imp.scene.objects {
        if let reborn_core::scene::Shape::Mesh(_) = &o.shape {
            println!("{:<14} {:?}", o.name, reborn_core::wire::local_bounds(&o.shape));
        }
    }
}
