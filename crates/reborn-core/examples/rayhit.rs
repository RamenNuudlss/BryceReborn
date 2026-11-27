//! rayhit <scene.br3> ox oy oz tx ty tz: every object our scene hits on the segment from o to t.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let v: Vec<f32> = a[2..8].iter().map(|s| s.parse().unwrap()).collect();
    let (o, t) = (glam::Vec3::new(v[0], v[1], v[2]), glam::Vec3::new(v[3], v[4], v[5]));
    let d = (t - o).normalize();
    let len = (t - o).length();
    for (i, obj) in imp.scene.objects.iter().enumerate() {
        let mut start = o + d * 1e-3;
        for _ in 0..4 {
            let ray = reborn_core::scene::Ray { o: start, d };
            match obj.intersect(&ray, len) {
                Some((tt, n)) if (start - o).length() + tt < len => {
                    println!("obj {i} {:24} t {:.4} n {n:.3} trans {:.2} vol {}", obj.name, (start - o).length() + tt, obj.material.transparency, obj.material.volume.is_some());
                    start = start + d * (tt + 1e-3);
                }
                _ => break,
            }
        }
    }
}
