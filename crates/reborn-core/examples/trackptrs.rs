//! trackptrs <file.br3>: for each kind of record, where in it the pointers to its tracks stand.
use std::collections::{BTreeMap, HashMap};
fn main() {
    let mut m: BTreeMap<String, BTreeMap<(usize, String), usize>> = BTreeMap::new();
    for f in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()) else { continue };
        let all = c.objects();
        let by: HashMap<u32, &str> = all.iter().filter(|o| o.class.contains("_e")).map(|o| (o.ptr, o.class.as_str())).collect();
        for o in all.iter().filter(|o| !o.class.contains("_e")) {
            for k in (0..o.data.len().min(1600).saturating_sub(3)).step_by(4) {
                let b: [u8; 4] = o.data[k..k + 4].try_into().unwrap();
                for v in [u32::from_be_bytes(b), u32::from_le_bytes(b)] {
                    if let Some(c) = by.get(&v) {
                        *m.entry(o.class.clone()).or_default().entry((k, c.to_string())).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    for (c, v) in m {
        println!("{c}: {}", v.iter().map(|((k, t), n)| format!("{k}:{t}x{n}")).collect::<Vec<_>>().join(" "));
    }
}
