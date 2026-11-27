//! skyat <scene.br3> ox oy oz dx dy dz ...: our sky colour (Sky::background) for rays that miss.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let v: Vec<f32> = a[2..].iter().map(|s| s.parse().unwrap()).collect();
    for q in v.chunks(6) {
        let o = glam::Vec3::new(q[0], q[1], q[2]);
        let d = glam::Vec3::new(q[3], q[4], q[5]);
        println!("d {d:.4} ours {:.5}", imp.scene.sky.background(o, d));
    }
}
