//! families <file.br3>: each imported object's shape kind, name and family (wireframe) colour.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    for (i, o) in imp.scene.objects.iter().enumerate() {
        use reborn_core::scene::Shape::*;
        let kind = match &o.shape { Sphere { .. } => "sphere", Plane { .. } => "plane", Cube { .. } => "cube", Cylinder => "cylinder", Cone => "cone", Torus { .. } => "torus", Terrain(_) => "terrain", Mesh(_) => "mesh", Disk => "disk", Square => "square" };
        let clip = if let Terrain(t) = &o.shape { format!("clip {:?} res {}", t.clip, t.field.res) } else { String::new() };
        println!("{i:2} {kind:<9} {:<16} {:?} {clip}", o.name, o.wire);
    }
}
