//! pixof <scene.br3> <width> <height> x y z ...: the pixel whose primary ray (our camera, same
//! projection as the renderer) passes closest to each world point, and the angle off it.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let (w, h): (usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let aspect = w as f32 / h as f32;
    let cam = &imp.scene.camera;
    let v: Vec<f32> = a[4..].iter().map(|s| s.parse().unwrap()).collect();
    for p in v.chunks(3) {
        let target = glam::Vec3::new(p[0], p[1], p[2]);
        let mut best = (f32::MAX, 0, 0);
        for y in 0..h {
            for x in 0..w {
                let u = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
                let vv = 1.0 - (y as f32 + 0.5) / h as f32 * 2.0;
                let r = cam.ray(u, vv, aspect);
                let d = (target - r.o).normalize();
                let ang = r.d.normalize().dot(d).clamp(-1.0, 1.0).acos();
                if ang < best.0 {
                    best = (ang, x, y);
                }
            }
        }
        println!("{} {} {:.5}", best.1, best.2, best.0.to_degrees());
        let (bx, by) = (best.1, best.2);
        let r = cam.ray((bx as f32 + 0.5) / w as f32 * 2.0 - 1.0, 1.0 - (by as f32 + 0.5) / h as f32 * 2.0, aspect);
        println!("   our ray o {:.5} d {:.6}", r.o, r.d.normalize());
        // Shadow ray toward the sun from just above the point.
        let sun = imp.scene.sky.sun_dir.normalize();
        let sr = reborn_core::scene::Ray { o: target + sun * 1e-2, d: sun };
        match imp.scene.intersect(&sr) {
            Some(hh) => println!("   sun ray blocked at t {:.3} by {}", hh.t, imp.scene.objects[hh.obj].name),
            None => println!("   sun ray clear (sun {sun:.3})"),
        }
    }
}
