//! camnow <file.br3>: the imported scene camera, and each object's distance from it.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let c = &imp.scene.camera;
    println!("camera pos {:.3} target {:.3}", c.position, c.target);
    for (i, o) in imp.scene.objects.iter().enumerate() {
        let t = o.xform.map_or(reborn_core::glam::Vec3::ZERO, |x| x.origin);
        println!("{i:2} {:<18} dist {:.3} wire {:?}", o.name, (t - c.position).length(), o.wire);
    }
}
