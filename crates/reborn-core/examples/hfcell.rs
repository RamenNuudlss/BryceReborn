//! hfcell <scene.br3> <object> px py pz: the terrain grid cell under a world point (1/N spacing) and the
//! heights (0..1) of its 3x3 vertex neighbourhood, plus the point's local height.
use reborn_core::scene::Shape;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let o = imp.scene.objects.iter().find(|o| o.name == a[2]).expect("object");
    let Shape::Terrain(t) = &o.shape else { panic!("not a terrain") };
    let f = &t.field;
    let n = f.res as f32;
    let x = o.xform.as_ref().unwrap();
    let p = glam::Vec3::new(a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    let l = x.to_local * (p - x.origin) + glam::Vec3::splat(0.5);
    let (gx, gz) = (l.x * n, l.z * n);
    println!("local {l:.5} grid ({gx:.3}, {gz:.3}) height {:.5}", l.y);
    let (cx, cz) = (gx.floor() as i64, gz.floor() as i64);
    for dz in -1..=2 {
        let row: Vec<String> = (-1..=2).map(|dx| {
            let (ix, iz) = ((cx + dx).clamp(0, f.res as i64 - 1) as usize, (cz + dz).clamp(0, f.res as i64 - 1) as usize);
            format!("{:.5}", f.get(ix, iz))
        }).collect();
        println!("z {} : {}", cz + dz, row.join("  "));
    }
}
