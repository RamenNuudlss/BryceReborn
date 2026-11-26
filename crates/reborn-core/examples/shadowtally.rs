//! shadowtally <file.br3>: for a grid of image points, which object (index, class extent) shadows the surface hit.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let sc = &imp.scene;
    let mut tally: std::collections::BTreeMap<usize, usize> = Default::default();
    let (mut lit, mut total) = (0, 0);
    for j in 0..12 {
        for i in 0..16 {
            let ray = sc.camera.ray((i as f32 + 0.5) / 16.0, (j as f32 + 0.5) / 12.0, 4.0 / 3.0);
            let Some(h) = sc.intersect(&ray) else { continue };
            total += 1;
            let p = ray.o + ray.d * h.t;
            match sc.intersect(&reborn_core::scene::Ray { o: p + h.n * 1e-3, d: sc.sky.sun_dir }) {
                Some(s) => *tally.entry(s.obj).or_default() += 1,
                None => lit += 1,
            }
        }
    }
    println!("{lit}/{total} sunlit");
    for (k, n) in tally {
        let o = &sc.objects[k];
        let sz = o.xform.map(|x| x.to_local.inverse().x_axis.length()).unwrap_or(0.0);
        println!("#{k} '{}' {:?} scale {:.2} shadows {n}", o.name, std::mem::discriminant(&o.shape), sz);
    }
}
