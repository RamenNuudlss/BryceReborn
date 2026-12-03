//! shapeof <scene.br3>: index, name, shape variant, transparency, material flags and boolean role of each object.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    for (i, o) in imp.scene.objects.iter().enumerate() {
        let s = format!("{:?}", std::mem::discriminant(&o.shape));
        println!("{i} {:20} {:12} T {:.3} bflags {:#x} volume {} csg {:?}", o.name, s, o.material.transparency, o.material.bflags, o.material.volume.is_some(), o.csg);
        if std::env::var_os("REBORN_SHOWMAT").is_some() {
            if let Some(x) = &o.xform {
                let m = x.to_local.inverse();
                println!("   mat x {:.7?} y {:.7?} z {:.7?} origin {:.7?}", m.x_axis.to_array(), m.y_axis.to_array(), m.z_axis.to_array(), x.origin.to_array());
            }
        }
        if std::env::var_os("REBORN_SHOWHI").is_some() {
            if let Some(x) = &o.xform {
                match x.hi {
                    Some((tl, org)) => { let m = tl.inverse(); println!("   hi origin {:.10?} y-axis {:.10?} top {:.10} bottom {:.10}", org.to_array(), m.y_axis.to_array(), org.y + 0.5 * m.y_axis.y, org.y - 0.5 * m.y_axis.y) }
                    None => println!("   no hi; origin {:?}", x.origin),
                }
            }
        }
    }
}
