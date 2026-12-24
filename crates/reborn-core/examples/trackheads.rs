//! trackheads <file.br3>...: the first 192 bytes' words of tracks, told apart by whether a time map follows.
use std::collections::BTreeMap;
fn main() {
    let mut m: BTreeMap<(bool, usize), BTreeMap<u32, usize>> = BTreeMap::new();
    for f in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()) else { continue };
        for o in c.objects().iter().filter(|o| o.class.contains("_e")) {
            let d = &o.data;
            if d.len() < 200 { continue }
            let Some((offs, v, le)) = reborn_core::br3::track_key_offsets(d) else { continue };
            if offs.len() < 2 { continue }
            let u = |o: usize| { let b: [u8; 4] = d[o..o + 4].try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } };
            let has = d.len() > offs.last().unwrap() + v;
            for k in (0..192).step_by(4) { *m.entry((has, k)).or_default().entry(u(k)).or_insert(0) += 1; }
        }
    }
    for ((h, k), v) in m {
        let mut l: Vec<_> = v.into_iter().collect();
        l.sort_by_key(|x| std::cmp::Reverse(x.1));
        println!("{h} {k}: {}", l.iter().take(6).map(|(a, n)| format!("{a:x}x{n}")).collect::<Vec<_>>().join(" "));
    }
}
