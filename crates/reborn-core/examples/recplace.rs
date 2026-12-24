//! recplace <file.br3>: both matrices and offsets of every named record, as stored.
fn main() {
    let d = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let imp = reborn_core::br3::import(d.clone()).unwrap();
    let w = reborn_core::br3write::Writer::new(d).unwrap();
    for (k, s) in imp.sources.iter().enumerate() {
        let Some(s) = s else { continue };
        let b = w.block(s.block);
        let Some(le) = reborn_core::br3::record_endian(b) else { continue };
        let f = |o: usize, n: usize| (0..n).map(|j| { let q: [u8; 8] = b[o + 8 * j..o + 8 * j + 8].try_into().unwrap(); format!("{:.5}", if le { f64::from_le_bytes(q) } else { f64::from_be_bytes(q) }) }).collect::<Vec<_>>().join(" ");
        println!("{}\n  m1 {}\n  t1 {}\n  m2 {}\n  t2 {}", imp.scene.objects[k].name, f(0x11c, 9), f(0x164, 3), f(0x17c, 9), f(0x1c4, 3));
    }
}
