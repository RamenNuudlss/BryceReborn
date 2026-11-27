//! hfstats <scene.br3>: for each terrain, grid size, the fraction of samples at exactly 0 and the minimum.
use reborn_core::scene::Shape;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    for o in &imp.scene.objects {
        if let Shape::Terrain(t) = &o.shape {
            let h = &t.field.h;
            let zeros = h.iter().filter(|v| **v == 0.0).count();
            let min_nz = h.iter().cloned().filter(|v| *v > 0.0).fold(f32::MAX, f32::min);
            println!("{:20} grid {} zeros {:.3} min nonzero {:.5} max {:.4}", o.name, t.field.res, zeros as f32 / h.len() as f32, min_nz, h.iter().cloned().fold(0.0, f32::max));
        }
    }
}
