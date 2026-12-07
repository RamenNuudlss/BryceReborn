//! terrains <file.br3>: each terrain object's name, grid side, corner, size, height range and placement.
use reborn_core::scene::Shape;
fn main() {
    let a = std::env::args().nth(1).unwrap();
    let imp = reborn_core::br3::import(std::fs::read(&a).unwrap()).unwrap();
    for o in &imp.scene.objects {
        if let Shape::Terrain(t) = &o.shape {
            let (lo, hi) = t.field.h.iter().fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
            let x = o.xform.as_ref().map(|x| (x.to_local.inverse(), x.origin));
            println!("{} res {} min {:?} size {:?} h {lo}..{hi} xform {:?}", o.name, t.field.res, t.min, t.size, x);
        }
    }
}
