//! hfraw <scene.br3> <name> <out>: a terrain's heights as little-endian u16 (h * 65536, rounded).
use reborn_core::scene::Shape;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    for o in &imp.scene.objects {
        if let (Shape::Terrain(t), true) = (&o.shape, o.name == a[2]) {
            let b: Vec<u8> = t.field.h.iter().flat_map(|v| ((*v * 65536.0).round().min(65535.0) as u16).to_le_bytes()).collect();
            std::fs::write(&a[3], b).unwrap();
            println!("{} res {}", o.name, t.field.res);
        }
    }
}
