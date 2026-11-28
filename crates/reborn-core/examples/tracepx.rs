//! tracepx <scene.br3> <width> <height> x y: trace the one camera ray through pixel (x, y) (centre at
//! x + 0.5) and print its colour; debug environment switches then print for this ray only.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let (w, h, x, y): (f32, f32, f32, f32) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    let r = imp.scene.camera.ray((x + 0.5) / w * 2.0 - 1.0, 1.0 - (y + 0.5) / h * 2.0, w / h);
    let c = imp.scene.trace(&r, 0, reborn_core::render::bryce_max_depth());
    println!("o {:.5} d {:.6} colour {c:.4}", r.o, r.d.normalize());
}
