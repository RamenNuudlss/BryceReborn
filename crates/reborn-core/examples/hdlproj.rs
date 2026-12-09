//! hdlproj <scene.br3> <light> <x> <y>: local points of the light's wire frame (light_frame,
//! unit cube ±0.5) whose projection in the 480 x 360 view at (460, 372) lands on screen (x, y),
//! and the depth of corner 0 and the near plane.
use reborn_core::glam::Vec3;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let l = &imp.scene.lights[a[2].parse::<usize>().unwrap()];
    let (tx, ty): (f32, f32) = (a[3].parse::<f32>().unwrap() - 460.0, a[4].parse::<f32>().unwrap() - 372.0);
    let pr = reborn_core::wire::Projector::new(&imp.scene.camera, 480, 360);
    let (m, t) = reborn_core::wire::light_frame(l);
    let cam = &imp.scene.camera;
    let fwd = (cam.target - cam.position).normalize();
    for k in 0..8 {
        let p = Vec3::new(if k & 1 == 0 { -0.5 } else { 0.5 }, if k & 2 == 0 { -0.5 } else { 0.5 }, if k & 4 == 0 { -0.5 } else { 0.5 });
        println!("corner {k} depth {:.3}", (m * p + t - cam.position).dot(fwd));
    }
    let mut best = Vec::new();
    for i in 0..=60 { for j in 0..=60 { for k in 0..=60 {
        let p = Vec3::new(-0.8 + i as f32 * 0.01, -0.8 + j as f32 * 0.01, -0.8 + k as f32 * 0.01);
        if let Some((x, y)) = pr.point(m * p + t) {
            let d = ((x - tx).powi(2) + (y - ty).powi(2)).sqrt();
            if d < 0.6 { best.push((d, p)); }
        }
    }}}
    best.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("hits {}", best.len()); for (d, p) in best.iter().take(25) { println!("{d:.2} {p:.2?}"); }
}
