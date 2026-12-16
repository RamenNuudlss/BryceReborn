//! matsample <file.br3> <object index>: the object's diffuse colour at points on a world grid (y from argv[3]).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let i: usize = a[2].parse().unwrap();
    let y: f32 = a.get(3).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let o = &imp.scene.objects[i];
    println!("{} {:?}", o.name, std::mem::discriminant(&o.shape));
    let m = &o.material;
    for z in [-2.0f32, 0.0, 2.0, 5.0] {
        let row: Vec<String> = [-3.0f32, -1.0, 1.0, 3.0].iter().map(|&x| { let c = m.color_at(glam::Vec3::new(x, y, z), glam::Vec3::Y); format!("({:.2},{:.2},{:.2})", c.x, c.y, c.z) }).collect();
        println!("z {z:>4}: {}", row.join(" "));
    }
    // Transparency (texture-driven channels) over a wider grid, with the min/max seen.
    let (mut lo, mut hi, mut sum, mut n) = (f32::MAX, f32::MIN, 0.0f32, 0);
    for zi in -40..=40 {
        for xi in -40..=40 {
            let p = glam::Vec3::new(xi as f32 * 0.5, y, zi as f32 * 0.5);
            if let Some(t) = m.trans_at(p, -glam::Vec3::Y) {
                lo = lo.min(t);
                hi = hi.max(t);
                sum += t;
                n += 1;
            }
        }
    }
    if n > 0 {
        println!("transparency over 81x81 (step 0.5): min {lo:.3} max {hi:.3} mean {:.3}", sum / n as f32);
    }
}
