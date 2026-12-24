//! grpplace <file.br3>...: name, matrices and offsets of every group and camera record, as stored.
fn main() {
    for p in std::env::args().skip(1) {
        let mut d = std::fs::read(&p).unwrap();
        // POSEAT=<s>: with the records as the tracks have them then.
        if let Some(t) = std::env::var("POSEAT").ok().and_then(|t| t.parse().ok()) {
            d = reborn_core::br3::pose_records(d, t, |_| true);
        }
        let imp = reborn_core::br3::import(d.clone()).unwrap();
        let w = reborn_core::br3write::Writer::new(d).unwrap();
        println!("== {p}");
        let mut g: Vec<_> = imp.group_blocks.iter().collect();
        g.sort_by_key(|x| x.1);
        for (ptr, block) in g {
            let b = w.block(*block);
            let le = f64::from_le_bytes(b[0x11c..0x124].try_into().unwrap()) == 1.0;
            let f = |o: usize, n: usize| (0..n).map(|j| { let q: [u8; 8] = b[o + 8 * j..o + 8 * j + 8].try_into().unwrap(); format!("{:.7}", if le { f64::from_le_bytes(q) } else { f64::from_be_bytes(q) }) }).collect::<Vec<_>>().join(" ");
            println!("{} ({block})\n  m1 {}\n  t1 {}\n  m2 {}\n  t2 {}", imp.group_names.get(ptr).cloned().unwrap_or_default(), f(0x11c, 9), f(0x164, 3), f(0x17c, 9), f(0x1c4, 3));
        }
    }
}
