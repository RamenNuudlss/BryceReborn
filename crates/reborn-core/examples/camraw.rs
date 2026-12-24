//! camraw <a.br3> <camera>: the camera record's doubles from 0x118 on, whatever the byte order.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects().into_iter().filter(|o| o.class == "C3dBaseCamera" && a.get(2).map_or(true, |n| o.name == *n)) {
        let le = o.data[0] == 1;
        let g = |k: usize| {
            let b: [u8; 8] = o.data[k..k + 8].try_into().unwrap();
            if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
        };
        println!("{} at {} m1 {:.4?} t1 {:.4?}", o.name, if le { "LE" } else { "BE" }, (0..9).map(|k| g(0x11c + 8 * k)).collect::<Vec<_>>(), (0..3).map(|k| g(0x164 + 8 * k)).collect::<Vec<_>>());
        let w = |k: usize| { let b: [u8; 4] = o.data[k..k + 4].try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } };
        println!("  flags {:#x} {:#x}", w(0x10c), w(0x110));
        println!("  m2 {:.4?} t2 {:.4?}", (0..9).map(|k| g(0x17c + 8 * k)).collect::<Vec<_>>(), (0..3).map(|k| g(0x1c4 + 8 * k)).collect::<Vec<_>>());
        for k in (0x27c..0x30c).step_by(8) {
            print!("{k:x}:{:.4} ", g(k));
        }
        println!();
    }
}
