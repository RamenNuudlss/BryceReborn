//! placements <file.br3> [class]: each record's m1 (0x11c), t1 (0x164), m2 (0x17c), t2 (0x1c4).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects() {
        if o.data.len() < 0x1dc || a.get(2).is_some_and(|k| !o.class.contains(k.as_str())) { continue; }
        let le = reborn_core::br3::record_endian(&o.data).unwrap_or(o.data[7] != 1);
        let r = reborn_core::br3::Rec { d: &o.data, le };
        let f = |m: glam::Mat3| format!("[{:.2} {:.2} {:.2} | {:.2} {:.2} {:.2} | {:.2} {:.2} {:.2}]", m.x_axis.x, m.x_axis.y, m.x_axis.z, m.y_axis.x, m.y_axis.y, m.y_axis.z, m.z_axis.x, m.z_axis.y, m.z_axis.z);
        println!("{:<14} {:<12} ptr {:08x} m1 {} t1 {:.2} m2 {} t2 {:.2}", o.class, o.name, o.ptr, f(r.mat3(0x11c)), r.vec3(0x164), f(r.mat3(0x17c)), r.vec3(0x1c4));
    }
}
