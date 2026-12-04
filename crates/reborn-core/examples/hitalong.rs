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
    if let Some(h) = imp.scene.intersect(&ray) {
        let m = &imp.scene.objects[h.obj].material;
        if let Some((_, _, sp)) = m.amb_val.as_ref() { println!("  amb texture point {:?}", sp.apply(ray.o + ray.d * h.t)); }
        println!("  material: ior_raw {} ior {} interior {:?} ambient {} diffuse {} transparency {} ambient_color {:?} bflags {:#x} amb_val {} amb_pict {} amb_at {:?}; sky ambient {:?} surface_ambient {}", m.ior_raw, m.ior, m.interior, m.ambient, m.diffuse, m.transparency, m.ambient_color, m.bflags, m.amb_val.is_some(), m.val_picts[1].is_some(), m.value_ch(1, ray.o + ray.d * h.t, h.n), imp.scene.sky.ambient, imp.scene.sky.surface_ambient);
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
