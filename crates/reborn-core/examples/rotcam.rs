//! rotcam <in.br3> <out.br3> <camera name> <degrees>: pitch a camera record's placement matrix
//! (0x17c) about the camera's right axis (positive looks up).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let c = reborn_core::br3::Composite::parse(bytes.clone()).unwrap();
    let mut w = reborn_core::br3write::Writer::new(bytes).unwrap();
    let deg: f32 = a[4].parse().unwrap();
    let before = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap().scene.camera;
    let fwd = (before.target - before.position).normalize();
    let right = glam::Vec3::Y.cross(fwd).normalize();
    let rot = glam::Mat3::from_axis_angle(right, -deg.to_radians());
    for o in c.objects().into_iter().filter(|o| o.class == "C3dBaseCamera" && o.name == a[3]) {
        let le = reborn_core::br3::record_endian(&o.data).unwrap_or(false);
        let r = reborn_core::br3::Rec { d: &o.data, le };
        let m = rot * r.mat3(0x17c);
        let mut rec = w.block(o.id).to_vec();
        for (i, col) in [m.x_axis, m.y_axis, m.z_axis].iter().enumerate() {
            for j in 0..3 {
                let v = col[j] as f64;
                let off = 0x17c + 24 * i + 8 * j;
                rec[off..off + 8].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
            }
        }
        w.put_block(o.id, &rec);
    }
    std::fs::write(&a[2], w.serialize()).unwrap();
    let after = reborn_core::br3::import(std::fs::read(&a[2]).unwrap()).unwrap().scene.camera;
    eprintln!("forward {:?} -> {:?}", fwd, (after.target - after.position).normalize());
}
