//! camkeys <file.br3>...: the perspective camera's record and every key of its tracks.
fn main() {
    use reborn_core::br3::{record_endian, track_key_offsets};
    for p in std::env::args().skip(1) {
        let c = reborn_core::br3::Composite::parse(std::fs::read(&p).unwrap()).unwrap();
        println!("== {p}");
        let mut pending = Vec::new();
        for o in c.objects() {
            if !o.class.starts_with("C3d") {
                pending.push(o);
                continue;
            }
            let tracks = std::mem::take(&mut pending);
            if o.class != "C3dBaseCamera" || (o.name != "perspective" && std::env::var("CK_ALL").is_err()) {
                continue;
            }
            let d = &o.data;
            let le = record_endian(d).unwrap_or(d[4] == 1);
            let f = |d: &[u8], at: usize, le: bool| d.get(at..at + 8).map_or(f64::NAN, |b| { let b: [u8; 8] = b.try_into().unwrap(); if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) } });
            let r = |v: f64| (v * 1e5).round() / 1e5;
            let v = |at: usize, n: usize| (0..n).map(|k| r(f(d, at + 8 * k, le))).collect::<Vec<_>>();
            let w = |at: usize| { let b: [u8; 4] = d[at..at + 4].try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } };
            println!("{} len {} w10c {:08x} w110 {:08x}\n  m1 {:?} t1 {:?}\n  m2 {:?} t2 {:?}\n  1dc.. {:?}", o.name, d.len(), w(0x10c), w(0x110), v(0x11c, 9), v(0x164, 3), v(0x17c, 9), v(0x1c4, 3), (0..5).map(|k| format!("{:08x}", w(0x1ec + 4 * k))).collect::<Vec<_>>());
            println!("  f64 from 28c {:?}", (0..(d.len() - 0x28c) / 8).map(|k| r(f(d, 0x28c + 8 * k, le))).map(|x| if x.abs() > 1e9 { 9e9 } else { x }).collect::<Vec<_>>());
            for t in tracks.iter().filter(|t| t.class.starts_with("Cam_e") || t.class.starts_with("Obj_e")) {
                if let Some((offs, vl, tle)) = track_key_offsets(&t.data) {
                    println!("  {} len {} vlen {vl}: {:?}", t.class, t.data.len(), offs.iter().enumerate().map(|(k, &at)| (if k == 0 { 0.0 } else { r(f(&t.data, at - 44, tle)) }, (0..vl / 8).map(|j| r(f(&t.data, at + 8 * j, tle))).collect::<Vec<_>>())).collect::<Vec<_>>());
                } else {
                    println!("  {} len {} ?", t.class, t.data.len());
                }
            }
        }
    }
}
