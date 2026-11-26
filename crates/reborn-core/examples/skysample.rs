//! skysample <file.br3> <width> <height> <step>: for a grid of pixels whose ray misses everything,
//! print "x y dir_elevation_deg angle_to_sun_deg sun_elevation_deg" (same pixel mapping as render).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let (w, h, step): (usize, usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    let sc = &imp.scene;
    let sun = sc.sky.sun_dir;
    let sel = sun.y.clamp(-1.0, 1.0).asin().to_degrees();
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            let u = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
            let v = 1.0 - (y as f32 + 0.5) / h as f32 * 2.0;
            let ray = sc.camera.ray(u, v, w as f32 / h as f32);
            if sc.intersect(&ray).is_some() {
                continue;
            }
            let d = ray.d.normalize();
            println!("{x} {y} {:.3} {:.3} {:.2}", d.y.clamp(-1.0, 1.0).asin().to_degrees(), d.dot(sun).clamp(-1.0, 1.0).acos().to_degrees(), sel);
        }
    }
}
