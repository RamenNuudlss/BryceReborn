//! presetone <preset file> <first id> <last id>: the objects `import` makes of one preset
//! (Composite::keep_objects), with world origin and axes, and the group records' f64 words.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let (lo, hi): (u32, u32) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let imp = reborn_core::br3::import(c.keep_objects(lo, hi)).unwrap();
    for o in &imp.scene.objects {
        if let Some(x) = o.xform {
            let m = x.to_local.inverse();
            println!("{:<14} origin {:.3} axes {:.3} {:.3} {:.3}", o.name, x.origin, m.x_axis, m.y_axis, m.z_axis);
        }
    }
    for o in c.objects().iter().filter(|o| (lo..=hi).contains(&o.id) && o.class != "C3dBaseMaterial") {
        let d = &o.data;
        let f: Vec<String> = (0x100..d.len().min(0x260)).step_by(8).map(|k| {
            let b: [u8; 8] = d[k..k + 8].try_into().unwrap();
            let v = f64::from_be_bytes(b);
            if v.is_finite() && v.abs() < 1e6 && (v == 0.0 || v.abs() > 1e-6) { format!("{k:x}:{v:.3}") } else { String::new() }
        }).filter(|s| !s.is_empty()).collect();
        println!("{} {} {}", o.id, o.class, f.join(" "));
    }
}
