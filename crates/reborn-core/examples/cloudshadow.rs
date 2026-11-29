//! cloudshadow <scene.br3> px py pz dx dy dz: the cloud layers' shadow factor (Bryce 0x594130) for a ray from
//! the point along the direction.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let f = |i: usize| a[i].parse::<f32>().unwrap();
    let (p, d) = (glam::Vec3::new(f(2), f(3), f(4)), glam::Vec3::new(f(5), f(6), f(7)).normalize());
    match (&imp.scene.sky.exact_clouds, &imp.scene.sky.bryce) {
        (Some(cl), Some(b)) => println!("flags {:#x} shadow {:.5}", b.flags, cl.shadow(p, d, b.flags)),
        _ => println!("no exact clouds"),
    }
}
