//! place <file.br3> [name,name]: every object's and group's own record matrices and its key tracks.
fn main() {
    use reborn_core::br3::{record_endian, track_key_offsets};
    let a: Vec<String> = std::env::args().skip(1).collect();
    let want: Vec<&str> = a.get(1).map_or(Vec::new(), |s| s.split(',').collect());
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[0]).unwrap()).unwrap();
    println!("== {}", a[0]);
    let mut pending = Vec::new();
    for o in c.objects() {
        if !o.class.starts_with("C3d") {
            pending.push(o);
            continue;
        }
        let tracks = std::mem::take(&mut pending);
        if o.class.contains("List") || o.class.contains("Material") || o.class.contains("Sky") || o.data.len() < 0x1dc || (!want.is_empty() && !want.contains(&o.name.as_str())) {
            continue;
        }
        let d = &o.data;
        let le = record_endian(d).unwrap_or(d[4] == 1);
        let f = |d: &[u8], at: usize, le: bool| d.get(at..at + 8).map_or(f64::NAN, |b| { let b: [u8; 8] = b.try_into().unwrap(); if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) } });
        let r = |v: f64| (v * 1e4).round() / 1e4;
        let v = |at: usize, n: usize| (0..n).map(|k| r(f(d, at + 8 * k, le))).collect::<Vec<_>>();
        println!("{} {} ptr {:08x}\n  m1 {:?} t1 {:?}\n  m2 {:?} t2 {:?}", o.class, o.name, o.ptr, v(0x11c, 9), v(0x164, 3), v(0x17c, 9), v(0x1c4, 3));
        for t in tracks.iter().filter(|t| t.class.starts_with("Obj_e")) {
            if let Some((offs, vl, tle)) = track_key_offsets(&t.data) {
                println!("  {} {:?}", t.class, offs.iter().take(8).map(|&at| (0..(vl / 8).min(4)).map(|j| r(f(&t.data, at + 8 * j, tle))).collect::<Vec<_>>()).collect::<Vec<_>>());
            }
        }
    }
}
