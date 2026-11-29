//! shapeof <scene.br3>: index, name, shape variant, transparency, material flags and boolean role of each object.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    for (i, o) in imp.scene.objects.iter().enumerate() {
        let s = format!("{:?}", std::mem::discriminant(&o.shape));
        println!("{i} {:20} {:12} T {:.3} bflags {:#x} volume {} csg {:?}", o.name, s, o.material.transparency, o.material.bflags, o.material.volume.is_some(), o.csg);
    }
}
