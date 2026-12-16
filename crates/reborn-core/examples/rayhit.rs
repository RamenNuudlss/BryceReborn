//! rayhit <scene.br3> ox oy oz dx dy dz: every object a ray meets (each object's own intersect) and
//! the scene's nearest hit, to set a real ray (gdb ray tree) against our geometry.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let sc = imp.scene.for_render().into_owned();
    let v: Vec<f32> = a[2..8].iter().map(|s| s.parse().unwrap()).collect();
    let ray = reborn_core::scene::Ray { o: reborn_core::glam::Vec3::new(v[0], v[1], v[2]), d: reborn_core::glam::Vec3::new(v[3], v[4], v[5]).normalize() };
    for (i, o) in sc.objects.iter().enumerate() {
        if let Some((t, n)) = o.intersect(&ray, f32::INFINITY) {
            let p = ray.o + ray.d * t;
            println!("obj {i} {:?} {:?} t {t:.4} at {p:.4} n {n:.3}", o.name, std::mem::discriminant(&o.shape));
        }
    }
    for (i, o) in sc.objects.iter().enumerate() {
        if std::env::var("RAYHIT_OBJ").ok().and_then(|v| v.parse::<usize>().ok()) == Some(i) {
            if let Some(x) = o.xform { for k in 0..12 { let t = 0.39 + k as f32 * 0.005; let w = ray.o + ray.d * t; println!("obj {i} t {t:.3} local at {:.4} contains {}", x.to_local * (w - x.origin), o.contains(w)); } }
        }
    }
    if std::env::var_os("RH_GROUPS").is_some() { for (i, o) in sc.objects.iter().enumerate() { if let Some(c) = o.csg { println!("member {i} {:?} {:?} shape {:?} flags {:#x}", o.name, c, std::mem::discriminant(&o.shape), o.material.bflags); } } }
    if let Some(i) = std::env::var("RH_WALK").ok().and_then(|v| v.parse::<usize>().ok()) {
        let mut acc = 0.0f32;
        for _ in 0..200 {
            match sc.objects[i].intersect(&reborn_core::scene::Ray { o: ray.o + ray.d * acc, d: ray.d }, f32::INFINITY) {
                Some((t, n)) => { acc += t; println!("walk {i} t {acc:.6} n {n:.3} dn {:.3}", n.dot(ray.d)); acc += 1e-5; }
                None => break,
            }
        }
    }
    println!("nearest {:?}", sc.intersect(&ray).map(|h| (h.obj, h.t, h.n, h.front, h.geo)));
    if let Some(h) = sc.intersect(&ray) { let o = &sc.objects[h.obj]; println!("nearest obj csg {:?} shape {:?} name {:?} xform {} hi {}", o.csg, std::mem::discriminant(&o.shape), o.name, o.xform.is_some(), o.xform.as_ref().is_some_and(|x| x.hi.is_some())); }
    println!("csg of 0..3 {:?}", sc.objects.iter().take(4).map(|o| o.csg).collect::<Vec<_>>());
    for (i, o) in sc.objects.iter().enumerate() {
        if let (reborn_core::scene::Shape::Terrain(t), Some(x)) = (&o.shape, o.xform) {
            let tt = x.to_local.transpose();
            for (th, n, g) in t.all_hits(&reborn_core::scene::Ray { o: x.to_local * (ray.o - x.origin), d: x.to_local * ray.d }) {
                if th < 60.0 { println!("terr {i} t {th:.5} n {:.4} g {:.4}", (tt * n).normalize(), (tt * g).normalize()); }
            }
        }
    }
    if a.len() > 10 {
        let q = reborn_core::glam::Vec3::new(a[8].parse().unwrap(), a[9].parse().unwrap(), a[10].parse().unwrap());
        let mut near: Vec<_> = sc.objects.iter().enumerate().filter_map(|(i, o)| o.xform.map(|x| (i, o.name.clone(), x.origin, (x.origin - q).length(), x.to_local.inverse()))).collect();
        near.sort_by(|a, b| a.3.total_cmp(&b.3));
        for (i, _, _, _, _) in near.iter().take(8) {
            let o = &sc.objects[*i];
            if let (reborn_core::scene::Shape::Torus { ring, tube }, Some(x)) = (&o.shape, o.xform) {
                let f = |w: reborn_core::glam::Vec3| { let p = x.to_local * (w - x.origin); let r = (p.x * p.x + p.z * p.z).sqrt() - ring; r * r + p.y * p.y - tube * tube };
                let (mut best, mut bt) = (f32::MAX, 0.0);
                for k in 0..200000 { let t = k as f32 * 0.0005; let v = f(ray.o + ray.d * t); if v < best { best = v; bt = t; } }
                println!("torus {i} ring {ring} tube {tube} f(real hit) {:.6} min f along ray {best:.6} at t {bt:.4}", f(q));
            }
        }
        for (i, n, c, d, m) in near.iter().take(8) {
            println!("near {i} {n:?} centre {c:.3} dist {d:.3} axes {:.3} {:.3} {:.3} shape {:?}", m.x_axis, m.y_axis, m.z_axis, std::mem::discriminant(&sc.objects[*i].shape));
        }
    }
}
