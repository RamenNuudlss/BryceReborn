//! instlist <file.br3> <class start>: the instances of those classes with their class-list entry and
//! the words of their record.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let w = reborn_core::br3write::Writer::new(std::fs::read(&a[1]).unwrap()).unwrap();
    let mut v: Vec<_> = w.instances_owned().into_iter().filter(|(c, _)| c.starts_with(a[2].as_str())).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    for (c, l) in v {
        for i in l {
            println!("{c} ptr {:08x} record {} list {} entry {:02x?}", i.ptr, i.ib, i.list, &w.block(i.list)[i.at..i.at + 60]);
            let d = w.block(i.ib);
            for (k, c) in d.chunks(32).enumerate().filter(|(_, c)| c.iter().any(|b| *b != 0)) {
                println!("  {:4}: {:02x?}", 32 * k, c);
            }
        }
    }
}
