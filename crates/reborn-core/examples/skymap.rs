//! skymap <files…>: which class the sky's and the sun's track pointers point at, and the record
//! offsets that hold the same value as a single-key track, counted over the files.
use std::collections::BTreeMap;
fn main() {
    let mut seen: BTreeMap<(String, usize), (usize, BTreeMap<usize, usize>)> = BTreeMap::new();
    for a in std::env::args().skip(1) {
        let Some(w) = std::fs::read(&a).ok().and_then(reborn_core::br3write::Writer::new) else { continue };
        let inst = w.instances();
        for (class, from) in [("C3dBaseSky", 492), ("C3dSunLight", 672)] {
            let Some(i) = inst.get(class).and_then(|v| v.first()) else { continue };
            let d = w.block(i.ib);
            for le in [true, false] {
                let u = |o: usize| d.get(o..o + 4).map_or(0, |b| { let b: [u8; 4] = b.try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } });
                for o in (from..d.len().min(from + 230)).step_by(4) {
                    let p = u(o);
                    let Some((c, t)) = inst.iter().filter(|(c, _)| c.starts_with("Sky_e") || c.starts_with("SunL_e")).flat_map(|(c, v)| v.iter().map(move |i| (c, i))).find(|(_, t)| p != 0 && t.ptr == p) else { continue };
                    let e = seen.entry((c.clone(), o)).or_default();
                    e.0 += 1;
                    let t = w.block(t.ib);
                    let Some((offs, n, tle)) = reborn_core::br3::track_key_offsets(t) else { continue };
                    if offs.len() != 1 { continue }
                    let el = if n % 8 == 0 && n != 24 || c.contains("Vctr") { 8 } else { 4 };
                    let mut v = t[192..192 + n.min(24)].to_vec();
                    if tle != le { v.chunks_mut(el).for_each(|c| c.reverse()); }
                    if v.iter().all(|b| *b == 0) { continue }
                    for q in (264..d.len() - v.len()).step_by(4) {
                        if d[q..q + v.len()] == v[..] { *e.1.entry(q).or_default() += 1; }
                    }
                }
            }
        }
    }
    for ((c, o), (n, at)) in seen {
        let mut at: Vec<_> = at.into_iter().collect();
        at.sort_by_key(|x| std::cmp::Reverse(x.1));
        at.truncate(4);
        println!("{o} {c} files {n} same value at {at:?}");
    }
}
