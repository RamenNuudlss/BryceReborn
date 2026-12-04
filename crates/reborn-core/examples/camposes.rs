//! camposes <file.br3>: every C3dBaseCamera record's name, position (t2 at 0x1c4) and forward (M2 row 3).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects().iter().filter(|o| o.class == "C3dBaseCamera") {
        let le = reborn_core::br3::record_endian(&o.data).unwrap_or(false);
        let f = |p: usize| { let b: [u8; 8] = o.data[p..p + 8].try_into().unwrap(); if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) } };
        let pos = [f(0x1c4), f(0x1cc), f(0x1d4)];
        let fwd = [f(0x17c + 48), f(0x17c + 56), f(0x17c + 64)];
        println!("{:<12} id {:4} pos [{:9.3} {:9.3} {:9.3}] fwd [{:6.3} {:6.3} {:6.3}] fov {:.4}", o.name, o.id, pos[0], pos[1], pos[2], fwd[0], fwd[1], fwd[2], f(0x2d4));
    }
}
