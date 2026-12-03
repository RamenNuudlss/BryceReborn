//! hitalong <scene.br3> ox oy oz dx dy dz: what Scene::intersect (booleans included) returns along a ray.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let v: Vec<f32> = a[2..8].iter().map(|s| s.parse().unwrap()).collect();
    let ray = reborn_core::scene::Ray { o: glam::Vec3::new(v[0], v[1], v[2]), d: glam::Vec3::new(v[3], v[4], v[5]).normalize() };
    match imp.scene.intersect(&ray) {
        Some(h) => println!("hit t {:.6} at {:.6} n {:.4} obj {} {} front {:?}", h.t, ray.o + ray.d * h.t, h.n, h.obj, imp.scene.objects[h.obj].name, h.front),
        None => println!("no hit"),
    }
    for (i, o) in imp.scene.objects.iter().enumerate() {
        if let Some((t, n)) = o.intersect(&ray, f32::INFINITY) {
            println!("  alone {i} {} t {t:.5} at {:.5} n {n:.3} contains(start) {}", o.name, ray.o + ray.d * t, o.contains(ray.o));
        }
    }
    for (i, o) in imp.scene.objects.iter().enumerate() {
        if let Some((g, r)) = o.csg {
            println!("  member {i} {} group {g} role {:?}", o.name, r as u8);
        }
    }
}
