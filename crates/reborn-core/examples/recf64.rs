//! recf64 <file.br3> <class> <offset> <count>: f64 values at offset of every record of the class (both byte orders).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let (off, n): (usize, usize) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    for o in c.objects() {
        if o.class != a[2] || o.data.len() < off + 8 * n { continue; }
        let d = &o.data;
        let v = |le: bool| (0..n).map(|k| { let b: [u8; 8] = d[off + 8 * k..off + 8 * k + 8].try_into().unwrap(); format!("{:.4}", if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }) }).collect::<Vec<_>>().join(" ");
        println!("{} le [{}] be [{}]", o.name, v(true), v(false));
    }
}
