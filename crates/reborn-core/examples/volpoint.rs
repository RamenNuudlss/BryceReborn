//! volpoint <scene.br3> ox oy oz dx dy dz [step]: the first volume the ray meets, its entry point, and the
//! texture-space point of the volume's density / colour texture there and one step further (to compare with
//! the point Bryce's evaluator 0x5b10c0 receives, workdata/texcalls.sh).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let f = |i: usize| a[i].parse::<f32>().unwrap();
    let (o, d) = (glam::Vec3::new(f(2), f(3), f(4)), glam::Vec3::new(f(5), f(6), f(7)).normalize());
    let step = a.get(8).map_or(0.05, |s| s.parse().unwrap());
    let mut best: Option<(f32, usize)> = None;
    for (i, ob) in imp.scene.objects.iter().enumerate() {
        if ob.material.volume.is_none() { continue; }
        if let Some((t, _)) = ob.intersect(&reborn_core::scene::Ray { o, d }, f32::INFINITY) {
            if best.is_none_or(|b| t < b.0) { best = Some((t, i)); }
        }
    }
    let Some((t, i)) = best else { println!("no volume on the ray"); return };
    let ob = &imp.scene.objects[i];
    let v = ob.material.volume.as_ref().unwrap();
    println!("volume obj {i} '{}' entry t {t:.5} p {:.5}", ob.name, o + d * t);
    for (nm, tr) in [("density", &v.density_tex), ("colour", &v.color_tex)] {
        if let Some((tex, _, space)) = tr {
            println!("  {nm}: mapping {:?}", tex.mapping);
            for k in 0..3 {
                let p = o + d * (t + step * k as f32);
                println!("    +{k} steps: world {p:.5} texture point {:?}", space.apply(p));
            }
        } else {
            println!("  {nm}: none");
        }
    }
}
