//! trackf64 <file.br3> <class substring>: finite f64 values (|v| < 1e7, big-endian and little-endian) in the
//! matching records, with offsets, for reading single-key track values.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects().iter().filter(|o| o.class.contains(a[2].as_str())) {
        let mut out = Vec::new();
        for p in (0..o.data.len().saturating_sub(7)).step_by(4) {
            let b: [u8; 8] = o.data[p..p + 8].try_into().unwrap();
            for (tag, v) in [("be", f64::from_be_bytes(b)), ("le", f64::from_le_bytes(b))] {
                if v.is_finite() && v.abs() > 1e-6 && v.abs() < 1e7 && (v * 1e6).fract().abs() < 1e-3 {
                    out.push(format!("{p:#x}:{tag}:{v}"));
                }
            }
        }
        println!("{} len {}: {}", o.class, o.data.len(), out.join(" "));
    }
}
