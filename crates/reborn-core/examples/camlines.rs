//! camlines <scene.br3> [w h]: the Director's View camera's frame and body lines (wire::camera_strokes /
//! camera_body), for comparing with the line adds real Bryce makes (real/camarr).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let w: usize = a.get(2).and_then(|v| v.parse().ok()).unwrap_or(640);
    let h: usize = a.get(3).and_then(|v| v.parse().ok()).unwrap_or(480);
    let cam = imp.other_camera.clone().unwrap_or(imp.scene.camera.clone());
    println!("camera pos {:?} target {:?}", cam.position, cam.target);
    let pr = reborn_core::wire::Projector::new(&imp.scene.camera, w, h);
    let g = reborn_core::glam::Vec3::new(cam.position.x, 0.0, cam.position.z);
    println!("eye shadow on screen {:?}", pr.segment(g, g + reborn_core::glam::Vec3::new(1e-3, 0.0, 0.0)));
    println!("eye on screen {:?}", pr.segment(cam.position, cam.position + reborn_core::glam::Vec3::splat(1e-3)));
    for (p, q) in reborn_core::wire::camera_strokes(&cam, w, h, -0.01) {
        println!("frame {:.3?} {:.3?} screen {:?}", p, q, pr.segment(p, q));
    }
    for l in &imp.scene.lights {
        let b = reborn_core::wire::light_box(l);
        let (m, c) = reborn_core::wire::light_record(l);
        println!("light box {:.5?} {:.5?} rec x {:.6?} y {:.6?} z {:.6?} c {:.6?} pos {:.6?}", b[0], b[7], m.x_axis, m.y_axis, m.z_axis, c, l.position);
    }
    for (p, q) in reborn_core::wire::camera_body(&cam, w, h) {
        println!("body {:.3?} {:.3?}", p, q);
    }
}
