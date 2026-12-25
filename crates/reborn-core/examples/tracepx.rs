//! tracepx <scene.br3> <width> <height> x y: trace the one camera ray through pixel (x, y) (centre at
//! x + 0.5) and print its colour; debug environment switches then print for this ray only.
//! tracepx <scene.br3> ray ox oy oz dx dy dz: an arbitrary ray (depth 0).
//! tracepx <scene.br3> to px py pz: the camera ray through a world point instead (REBORN_PROBEALL-style
//! shading output with REBORN_SHADEPROBE=1).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    // REBORN_SIDEVIEW=1: the sky of the app's side views (no haze, no fog).
    if reborn_core::envflag::flag("REBORN_SIDEVIEW") {
        imp.scene.sky.haze_density = 0.0;
        imp.scene.sky.no_haze();
        imp.scene.sky.fog_density_raw = 0.0;
    }
    let f = |i: usize| a[i].parse::<f32>().unwrap();
    let r = if a[2] == "ray" {
        reborn_core::scene::Ray { o: glam::Vec3::new(f(3), f(4), f(5)), d: glam::Vec3::new(f(6), f(7), f(8)).normalize() }
    } else if a[2] == "to" {
        let p = glam::Vec3::new(a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
        let o = imp.scene.camera.position;
        reborn_core::scene::Ray { o, d: (p - o).normalize() }
    } else {
        let (w, h, x, y): (f64, f64, f64, f64) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
        let (u, v) = ((x + 0.5) / w, (y + 0.5) / h);
        let (u, v) = if std::env::var_os("REBORN_UVF32").is_some() { (u as f32 as f64, v as f32 as f64) } else { (u, v) };
        imp.scene.camera.ray64(u * 2.0 - 1.0, 1.0 - v * 2.0, w / h)
    };
    if std::env::var_os("REBORN_SHADEPROBE").is_some() {
        reborn_core::render::set_shade_probe(true);
    }
    let c = imp.scene.trace(&r, 0, reborn_core::render::bryce_max_depth());
    println!("o {:.5} d {:.9} colour {c:.4}", r.o, r.d);
}
