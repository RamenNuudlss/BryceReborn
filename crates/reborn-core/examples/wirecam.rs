//! wirecam <file.br3>: the camera, and each object's local unit-box corners in camera space.
use glam::Vec3;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let c = &imp.scene.camera;
    println!("cam pos {:.2} target {:.2} fov {} horiz {} zoom {:?} pan {:?} up {:?}", c.position, c.target, c.fov_deg, c.fov_horizontal, c.zoom, c.pan, c.up);
    let f = (c.target - c.position).normalize();
    let r = f.cross(Vec3::Y).normalize();
    let u = r.cross(f);
    for o in &imp.scene.objects {
        let kind = format!("{:?}", std::mem::discriminant(&o.shape));
        let (m, t) = match o.xform { Some(x) => (x.to_local.inverse(), x.origin), None => (glam::Mat3::IDENTITY, Vec3::ZERO) };
        let mut zs = vec![];
        for i in 0..8 {
            let p = Vec3::new(if i & 1 != 0 { 0.5 } else { -0.5 }, if i & 2 != 0 { 0.5 } else { -0.5 }, if i & 4 != 0 { 0.5 } else { -0.5 });
            let d = m * p + t - c.position;
            zs.push((d.dot(r), d.dot(u), d.dot(f)));
        }
        let zmin = zs.iter().map(|z| z.2).fold(f32::MAX, f32::min);
        let zmax = zs.iter().map(|z| z.2).fold(f32::MIN, f32::max);
        println!("{:<10} {} z {:.1}..{:.1} centre {:.1}", o.name, kind, zmin, zmax, (t - c.position).dot(f));
    }
}
