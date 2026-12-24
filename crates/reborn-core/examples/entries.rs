//! entries FILE CLASS…: the list entries' type bytes and, for tracks, the 192-byte heads.
use reborn_core::br3write::Writer;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let w = Writer::new(std::fs::read(&a[1]).unwrap()).unwrap();
    let inst = w.instances();
    let mut names: Vec<&String> = inst.keys().filter(|c| a[2..].iter().any(|p| c.starts_with(p.as_str()))).collect();
    names.sort();
    for c in names {
        for i in inst[c].iter().take(2) {
            let e = &w.block(i.list)[i.at..i.at + 60];
            let d = w.block(i.ib);
            let h: Vec<String> = d.iter().take(192).enumerate().filter(|(_, b)| **b != 0).map(|(k, b)| format!("{k}:{b:02x}")).collect();
            println!("{c} ib {} entry {} | {}", i.ib, e.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().concat(), if c.contains("_e") { h.join(" ") } else { String::new() });
        }
    }
}
