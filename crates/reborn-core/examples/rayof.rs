//! rayof <scene.br3> <width> <height> x y: our camera ray through pixel (x, y) and what it hits.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let (w, h, x, y): (f32, f32, f32, f32) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    let r = imp.scene.camera.ray((x + 0.5) / w * 2.0 - 1.0, 1.0 - (y + 0.5) / h * 2.0, w / h);
    let d = r.d.normalize();
    println!("o {:.5} {:.5} {:.5} d {:.6} {:.6} {:.6}", r.o.x, r.o.y, r.o.z, d.x, d.y, d.z);
    match imp.scene.intersect(&reborn_core::scene::Ray { o: r.o, d }) {
        Some(hh) => println!("hit t {:.4} at {:.4} obj {} {}", hh.t, r.o + d * hh.t, hh.obj, imp.scene.objects[hh.obj].name),
        None => println!("no hit"),
    }
}
