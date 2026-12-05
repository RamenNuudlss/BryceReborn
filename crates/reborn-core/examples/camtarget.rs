//! camtarget <file.br3>...: the imported camera's position, its target distance and distance from the
//! world origin, and each object's depth along the view axis (from its xform origin).
fn main() {
    for f in std::env::args().skip(1) {
        let imp = reborn_core::br3::import(std::fs::read(&f).unwrap()).unwrap();
        let c = &imp.scene.camera;
        let fwd = (c.target - c.position).normalize();
        println!("== {f} pos {:.2} target dist {:.2} origin dist {:.2}", c.position, (c.target - c.position).length(), c.position.length());
        for o in imp.scene.objects.iter().chain(imp.scene.wire_only.iter()) {
            if let Some(x) = &o.xform {
                let m = x.to_local.inverse();
                print!("{:?} {} ", o.wire, match o.shape { reborn_core::scene::Shape::Plane { y } => format!("plane y {y}"), reborn_core::scene::Shape::Terrain(_) => "terrain".into(), reborn_core::scene::Shape::Cube { .. } => "cube".into(), _ => "other".into() }); println!("   {:<20} depth {:8.2} cam local {:.2} axes {:.1} {:.1} {:.1}", o.name, (x.origin - c.position).dot(fwd), x.to_local * (c.position - x.origin), (m * glam::Vec3::X).length(), (m * glam::Vec3::Y).length(), (m * glam::Vec3::Z).length());
            }
        }
    }
}
