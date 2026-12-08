//! objpos <file.br3>: each imported object's (then each wire-only one's) name, world origin and axes (after animation).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in imp.scene.objects.iter().chain(imp.scene.wire_only.iter()) {
        if let Some(x) = o.xform {
            let m = x.to_local.inverse();
            println!("{:<14} origin {:.3} axes {:.3} {:.3} {:.3}", o.name, x.origin, m.x_axis, m.y_axis, m.z_axis);
        } else {
            println!("{:<14} (no xform)", o.name);
        }
    }
}
