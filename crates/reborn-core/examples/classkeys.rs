//! classkeys <file.br3>...: the key times of every track with two keys or more, by track class.
fn main() {
    for p in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&p).unwrap_or_default()) else { continue };
        let mut m: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> = Default::default();
        for o in c.objects().iter().filter(|o| !o.class.starts_with("C3d")) {
            let Some((offs, _, le)) = reborn_core::br3::track_key_offsets(&o.data) else { continue };
            let t: Vec<String> = offs.iter().filter_map(|&k| o.data.get(k..k + 8)).map(|b| { let b: [u8; 8] = b.try_into().unwrap(); format!("{:.2}", if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }) }).collect();
            if t.len() > 1 { m.entry(o.class.split('_').next().unwrap_or("").to_string()).or_default().insert(t.join(" ")); }
        }
        println!("{}", p.rsplit(['/', '\\']).next().unwrap());
        for (k, v) in m { println!("  {k}: {}", v.into_iter().collect::<Vec<_>>().join(" | ")); }
    }
}
