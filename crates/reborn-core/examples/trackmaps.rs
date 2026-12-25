//! trackmaps <file.br3>: every keyframe track with more than one key, its times and what follows its keys:
//! the time map (0x51bf70) as (x, y, word) points.
use reborn_core::{br3, br3write::Writer};
fn main() {
    let w = Writer::new(std::fs::read(std::env::args().nth(1).unwrap()).unwrap()).unwrap();
    let mut all: Vec<_> = w.instances_owned().into_iter().filter(|(c, _)| c.contains("_e")).flat_map(|(c, v)| v.into_iter().map(move |i| (i.ib, c.clone()))).collect();
    all.sort();
    for (ib, c) in all {
        let d = w.block(ib);
        let Some((offs, vlen, le)) = br3::track_key_offsets(d) else { continue };
        if offs.len() < 2 {
            continue;
        }
        let u = |o: usize| d.get(o..o + 4).map_or(0, |b| { let b: [u8; 4] = b.try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } });
        let m = offs[offs.len() - 1] + vlen;
        let n = u(m + 8) as usize;
        let head: Vec<String> = (0..11).map(|k| format!("{:x}", u(m + 4 * k))).collect();
        let pts: Vec<String> = (0..n.min(12)).map(|j| format!("({:.4} {:.4} {:x})", f32::from_bits(u(m + 44 + 28 * j)), f32::from_bits(u(m + 48 + 28 * j)), u(m + 52 + 28 * j))).collect();
        println!("{ib} {c} keys {} len {} map at {m} head {} pts {n} {}", offs.len(), d.len(), head.join(" "), pts.join(" "));
    }
}
