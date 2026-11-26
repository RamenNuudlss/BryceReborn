//! f64s <file.br3> <class> <from hex> <to hex> [name]: the record's f64 values on 4-byte steps.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let (from, to) = (usize::from_str_radix(&a[3], 16).unwrap(), usize::from_str_radix(&a[4], 16).unwrap());
    for o in c.objects().into_iter().filter(|o| o.class == a[2] && a.get(5).is_none_or(|n| &o.name == n)) {
        let le = reborn_core::br3::record_endian(&o.data).unwrap_or(false);
        let r = reborn_core::br3::Rec { d: &o.data, le };
        println!("{} '{}' le={le}", o.class, o.name);
        let mut line = String::new();
        for p in (from..to.min(o.data.len() - 8)).step_by(4) {
            let v = r.f64(p);
            if v.is_finite() && v.abs() > 1e-6 && v.abs() < 1e5 && (v * 1000.0).round() == v * 1000.0 || (v.is_finite() && v.abs() > 1e-3 && v.abs() < 1e4) {
                line += &format!("{p:#x}={v:.4} ");
            }
        }
        println!("{line}");
    }
}
