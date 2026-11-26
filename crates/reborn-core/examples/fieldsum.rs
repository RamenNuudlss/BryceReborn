//! fieldsum <file.br3>: each terrain's grid size and a checksum of its heights.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in &imp.scene.objects {
        if let reborn_core::scene::Shape::Terrain(t) = &o.shape {
            let f = &t.field;
            let sum: f64 = (0..f.res).flat_map(|z| (0..f.res).map(move |x| (x, z))).map(|(x, z)| f.get(x, z) as f64 * ((x * 7 + z * 13) % 17) as f64).sum();
            println!("{:<20} res {} checksum {:.4}", o.name, f.res, sum);
        }
    }
}
