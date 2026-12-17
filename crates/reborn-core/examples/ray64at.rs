//! ray64at <scene.br3> w h x y: the double camera ray (Camera::ray64's lane) through screen point (x + 0.5, y + 0.5).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let (w, h): (f64, f64) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let (x, y): (f64, f64) = (a[4].parse().unwrap(), a[5].parse().unwrap());
    let (u, v) = ((x + 0.5) / w, (y + 0.5) / h);
    let r = imp.scene.camera.ray64(u * 2.0 - 1.0, 1.0 - v * 2.0, w / h);
    let l = reborn_core::scene::ray64_of(&r);
    println!("hi {:?}", imp.scene.camera.hi.is_some());
    println!("f32 o {:?} d {:?}", r.o, r.d);
    if let Some((o, d)) = l { println!("f64 o {:.15?} d {:.15?}", o, d); }
}
