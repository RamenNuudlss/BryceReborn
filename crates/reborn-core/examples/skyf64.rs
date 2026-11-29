//! skyf64 <file.br3> <offset>...: big-endian f64 at the given offsets of the sky record(s), with the record length.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects() {
        if !o.class.contains("Sky") || o.class.contains("_e") || o.data.len() < 0x380 { continue; }
        let d = &o.data;
        let v: Vec<String> = a[2..].iter().map(|s| { let k: usize = s.parse().unwrap(); if k + 8 <= d.len() { format!("{k}: {:.4}", f64::from_be_bytes(d[k..k + 8].try_into().unwrap())) } else { format!("{k}: -") } }).collect();
        println!("{} len {} {}", o.class, d.len(), v.join("  "));
    }
}
