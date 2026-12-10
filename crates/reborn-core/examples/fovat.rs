// fovat <scene.br3> [t]: the camera (position, basis rows right / up / forward, fov) as imported,
// at the saved time or at t.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let at = a.get(2).map(|t| t.parse::<f64>().unwrap());
    let imp = reborn_core::br3::import_at(bytes, at).unwrap();
    let c = &imp.scene.camera;
    let f = (c.target - c.position).normalize();
    let r = c.up.unwrap_or(reborn_core::glam::Vec3::Y).cross(f).normalize();
    let u = f.cross(r);
    for o in &imp.scene.objects { println!("obj {:<12} origin {:.4?} shape {:.4?}", o.name, o.xform.as_ref().map(|x| x.origin), match &o.shape { reborn_core::scene::Shape::Sphere { center, .. } => Some(*center), _ => None }); }
    for l in &imp.scene.lights { println!("light {:<12} pos {:.4?}", l.name, l.position); }
    println!("fov {:.6} pos {:?}\nright {:?}\nup {:?}\nfwd {:?}\nzoom {:?} pan {:?}", c.fov_deg, c.position, r, u, f, c.zoom, c.pan);
}
#[allow(dead_code)]
fn _unused() {}
