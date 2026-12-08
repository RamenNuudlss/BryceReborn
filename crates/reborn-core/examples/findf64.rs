//! findf64 <file.br3> <value>: records and offsets holding the value as an f64 (either byte order).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let v: f64 = a[2].parse().unwrap();
    for o in c.objects() {
        let d = &o.data;
        for k in 0..d.len().saturating_sub(8) {
            let b: [u8; 8] = d[k..k + 8].try_into().unwrap();
            if [f64::from_be_bytes(b), f64::from_le_bytes(b)].iter().any(|x| (x - v).abs() < 1e-9) {
                println!("{:<18} {:<20} len {:6} off {:#x}", o.class, o.name, d.len(), k);
            }
        }
    }
}
