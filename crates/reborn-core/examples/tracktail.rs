//! tracktail <file.br3>...: for each kind of track and count of keys (1 or more), value length and
//! the length of what follows, taking what follows to be a time map, and one such map's head.
use std::collections::BTreeMap;
fn main() {
    let mut m: BTreeMap<(String, bool, usize, usize), (usize, String)> = BTreeMap::new();
    for f in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()) else { continue };
        for o in c.objects().iter().filter(|o| o.class.contains("_e")) {
            let d = &o.data;
            if d.len() < 200 { continue }
            let Some((offs, v, le)) = reborn_core::br3::track_key_offsets(d) else { { let w: Vec<String> = d[..24].chunks(4).map(|b| b.iter().map(|x| format!("{x:02x}")).collect()).collect(); println!("{f} {} {} unread {}", o.class, d.len(), w.join(" ")); } continue };
            let u = |o: usize| { let b: [u8; 4] = d[o..o + 4].try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } };
            let mut tail = 0;
            for c in 1..60usize {
                let n = 44 + 28 * c;
                if d.len() >= 196 + n && u(d.len() - n + 8) == c as u32 { tail = n; break }
            }
            let v = if offs.len() == 1 { d.len() - 192 - tail } else { v };
            let left = d.len() - offs.last().unwrap() - v;
            let e = m.entry((o.class.clone(), offs.len() > 1, v, left)).or_insert((0, String::new()));
            e.0 += 1;
            if e.1.is_empty() && tail > 0 { e.1 = d[d.len() - tail..].iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().concat() }
        }
    }
    for ((c, many, v, l), (n, h)) in m { println!("{c} {} v{v} tail{l} x{n} {}", if many { "many" } else { "one" }, &h[..h.len().min(210)]) }
}
