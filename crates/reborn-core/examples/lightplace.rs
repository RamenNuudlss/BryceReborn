//! lightplace <file.br3>…: both matrices and offsets of every light and camera record, as stored.
fn main() {
    for p in std::env::args().skip(1) {
        println!("== {p}");
        let c = reborn_core::br3::Composite::parse(std::fs::read(&p).unwrap()).unwrap();
        for o in c.objects().iter().filter(|o| (o.class.contains("Light") || o.class.contains("Camera")) && o.data.len() > 0x1dc) {
            let b = &o.data;
            let Some(le) = reborn_core::br3::record_endian(b) else { continue };
            let f = |o: usize, n: usize| (0..n).map(|j| { let q: [u8; 8] = b[o + 8 * j..o + 8 * j + 8].try_into().unwrap(); format!("{:.6}", if le { f64::from_le_bytes(q) } else { f64::from_be_bytes(q) }) }).collect::<Vec<_>>().join(" ");
            println!("{} ({}) {:08x}\n  m1 {}\n  t1 {}\n  m2 {}\n  t2 {}", o.name, o.id, o.ptr, f(0x11c, 9), f(0x164, 3), f(0x17c, 9), f(0x1c4, 3));
        }
    }
}
