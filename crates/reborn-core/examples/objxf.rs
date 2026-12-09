//! objxf <scene.br3> [name-substring]: each imported object's (and hidden object's) name and its
//! world matrix (columns of to_local's inverse, for a unit-cube local frame ±0.5) and origin.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let f = a.get(2).cloned().unwrap_or_default();
    for (i, o) in imp.scene.objects.iter().chain(imp.scene.wire_only.iter()).enumerate() {
        if !o.name.contains(&f) {
            continue;
        }
        if let Some(x) = &o.xform {
            let m = x.to_local.inverse();
            println!("{i} {} csg {:?} cols {:.4?} {:.4?} {:.4?} origin {:.4?}", o.name, o.csg, m.x_axis, m.y_axis, m.z_axis, x.origin);
        }
    }
}
