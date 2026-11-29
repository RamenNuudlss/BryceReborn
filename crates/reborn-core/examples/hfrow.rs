//! hfrow <scene.br3> <object> <z> [step]: one grid row of a terrain's heights (0..1).
use reborn_core::scene::Shape;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let o = imp.scene.objects.iter().find(|o| o.name == a[2]).expect("object");
    let Shape::Terrain(t) = &o.shape else { panic!("not a terrain") };
    let z: usize = a[3].parse().unwrap();
    let step: usize = a.get(4).and_then(|v| v.parse().ok()).unwrap_or(4);
    let row: Vec<String> = (0..t.field.res).step_by(step).map(|x| format!("{:.3}", t.field.get(x, z))).collect();
    println!("z {z}: {}", row.join(" "));
}
