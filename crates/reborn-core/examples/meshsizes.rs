//! meshsizes <file.br3>: each mesh object's name and triangle count.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    for (i, o) in imp.scene.objects.iter().enumerate() {
        if let reborn_core::scene::Shape::Mesh(m) = &o.shape {
            println!("{i:2} {:<16} tris {}", o.name, m.tris.len());
        }
    }
}
