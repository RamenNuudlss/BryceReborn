//! lighttint <scene.br3> px py pz ...: each light's material tint (Light::mat_tint) at world points.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let v: Vec<f32> = a[2..].iter().map(|s| s.parse().unwrap()).collect();
    for (i, l) in imp.scene.lights.iter().enumerate() {
        for q in v.chunks(3) {
            let p = glam::Vec3::new(q[0], q[1], q[2]);
            println!("light {i} colour {:.4} p {p:.3} tint {:.4}", l.color, l.mat_tint(p));
        }
    }
}
