//! instdiff <a.br3> <b.br3>: instances (class, name, record size) only in one of the files, and the class order.
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let read = |p: &str| {
        let w = reborn_core::br3write::Writer::new(std::fs::read(p).unwrap()).unwrap();
        let mut m: BTreeMap<(String, String, usize), Vec<(u32, u32)>> = BTreeMap::new();
        for (c, v) in w.instances_owned() {
            for i in v {
                let e = &w.block(i.list)[i.at..i.at + 60];
                let n = String::from_utf8_lossy(&e[12..40]).split('\0').next().unwrap_or("").to_string();
                m.entry((c.clone(), n, w.block(i.ib).len())).or_default().push((i.ib, i.ptr));
            }
        }
        m
    };
    let (x, y) = (read(&a[0]), read(&a[1]));
    let keys: std::collections::BTreeSet<_> = x.keys().chain(y.keys()).collect();
    for k in keys {
        let (p, q) = (x.get(k).map_or(0, |v| v.len()), y.get(k).map_or(0, |v| v.len()));
        if p != q {
            println!("{} {:?} size {}: {p} -> {q}  {:x?}", k.0, k.1, k.2, y.get(k).or(x.get(k)));
        }
    }
}
