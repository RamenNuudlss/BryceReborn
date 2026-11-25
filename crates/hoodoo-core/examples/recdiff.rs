//! recdiff a.br3 b.br3: records present in both (same class and name, in order) whose bytes
//! differ, with the first differing 32-bit word offsets (for decoding document state).
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let load = |p: &str| hoodoo_core::br3::Composite::parse(std::fs::read(p).unwrap()).unwrap();
    let (ca, cb) = (load(&a[0]), load(&a[1]));
    let (oa, ob) = (ca.objects(), cb.objects());
    println!("records: {} vs {}", oa.len(), ob.len());
    let mut used = vec![false; ob.len()];
    for x in &oa {
        let Some(j) = (0..ob.len()).find(|&j| !used[j] && ob[j].class == x.class && ob[j].name == x.name) else {
            println!("only in a: {} {}", x.class, x.name);
            continue;
        };
        used[j] = true;
        let y = &ob[j];
        if x.data != y.data {
            let diffs: Vec<String> = (0..x.data.len().min(y.data.len()) / 4).filter(|&k| x.data[4 * k..4 * k + 4] != y.data[4 * k..4 * k + 4]).take(12).map(|k| format!("{:#x}", 4 * k)).collect();
            println!("{:<22} {:<16} len {} / {} diff at {}", x.class, x.name, x.data.len(), y.data.len(), diffs.join(","));
        }
    }
    for (j, y) in ob.iter().enumerate() {
        if !used[j] {
            println!("only in b: {} {}", y.class, y.name);
        }
    }
    if let (Some((da, _)), Some((db, _))) = (ca.doc_block(), cb.doc_block()) {
        let diffs: Vec<String> = (0..104).filter(|&k| da[4 * k..4 * k + 4] != db[4 * k..4 * k + 4]).map(|k| format!("{:#x}", 4 * k)).collect();
        println!("doc block diff at {}", diffs.join(","));
    }
}
