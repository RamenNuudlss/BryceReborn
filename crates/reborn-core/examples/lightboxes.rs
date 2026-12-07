//! lightboxes <file.br3>: each light's world box (wire::light_box) as an axis-aligned min / max.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    println!("light_volumes {:?} of {} objects", imp.scene.light_volumes, imp.scene.objects.len());
    for (i, l) in imp.scene.lights.iter().enumerate() {
        let c = reborn_core::wire::light_box(l);
        let lo = c.iter().fold(c[0], |m, p| m.min(*p));
        let hi = c.iter().fold(c[0], |m, p| m.max(*p));
        let (m, t) = l.mat_frame;
        println!("   frame x {:.3} y {:.3} z {:.3} t {:.3}", m.x_axis, m.y_axis, m.z_axis, t);
        println!("{i} hidden {} cone {} parallel {} min {:.3} max {:.3}", l.wire_hidden, l.cone.is_some(), l.parallel.is_some(), lo, hi);
    }
}
