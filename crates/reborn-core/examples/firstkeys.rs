//! firstkeys <file.br3>...: tracks whose first key is not at time 0.
fn main() {
    for p in std::env::args().skip(1) {
        let Some(w) = std::fs::read(&p).ok().and_then(reborn_core::br3write::Writer::new) else { continue };
        for (c, v) in w.instances_owned() {
            let mut n = std::collections::BTreeMap::new();
            for i in &v {
                let t = w.block(i.ib);
                if !(c.contains("_e")) { continue }
                let Some((offs, _, le)) = reborn_core::br3::track_key_offsets(t) else { continue };
                let b: [u8; 8] = t[148..156].try_into().unwrap();
                let f = if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) };
                if f != 0.0 { *n.entry((format!("{f}"), offs.len())).or_insert(0) += 1; }
            }
            if !n.is_empty() { println!("{} {c} (time, keys): count {n:?}", p.rsplit(['/', '\\']).next().unwrap()); }
        }
    }
}
