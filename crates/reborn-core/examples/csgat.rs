//! csgat <scene.br3> x y z: each boolean member's role and whether it contains the point.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let p = glam::Vec3::new(a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    for (i, o) in imp.scene.objects.iter().enumerate() {
        if let Some((g, r)) = o.csg {
            println!("obj {i} {:16} group {g:#x} role {:?} contains {}", o.name, r, o.contains(p));
        }
    }
}
