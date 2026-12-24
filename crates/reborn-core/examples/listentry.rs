//! listentry <file> <class>…: the 60-byte class-list entry and first record words of each object.
use reborn_core::br3write::Writer;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let w = Writer::new(std::fs::read(&a[0]).unwrap()).unwrap();
    for c in &a[1..] {
        for i in w.instances().get(c.as_str()).into_iter().flatten().take(2) {
            let e = &w.block(i.list)[i.at..i.at + 60];
            println!("{c} ib {} len {:#x} entry {}", i.ib, w.block(i.ib).len(), e.chunks(4).map(|x| x.iter().map(|b| format!("{b:02x}")).collect::<String>()).collect::<Vec<_>>().join(" "));
            let r = w.block(i.ib);
            let z: Vec<String> = (0..r.len().min(0x35c) / 4).filter(|k| r[4 * k..4 * k + 4] != [0; 4] && !(2..10).contains(k)).map(|k| format!("{:x}:{}", 4 * k, r[4 * k..4 * k + 4].iter().map(|b| format!("{b:02x}")).collect::<String>())).collect();
            println!("   {}", z.join(" "));
        }
    }
}
