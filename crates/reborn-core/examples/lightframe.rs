//! lightframe <file.br3>: each light's kind, wire frame (light_frame) and record frame.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[1]).unwrap();
    let imp = match a.get(2) { Some(t) => reborn_core::br3::import_at(b, Some(t.parse().unwrap())).unwrap(), None => reborn_core::br3::import(b).unwrap() };
    for l in &imp.scene.lights {
        let (m, c) = reborn_core::wire::light_frame(l);
        let (r, rc) = reborn_core::wire::light_record(l);
        println!("{:?} pos {:.4}\n frame c {:.4} x {:.4} y {:.4} z {:.4}\n record c {:.4} x {:.4} y {:.4} z {:.4}", l.kind, l.position, c, m.x_axis, m.y_axis, m.z_axis, rc, r.x_axis, r.y_axis, r.z_axis);
    }
}
