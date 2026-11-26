//! blockdiff <a.br3> <b.br3>: blocks (by id) whose class, length or bytes differ.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let load = |p: &str| reborn_core::br3::Composite::parse(std::fs::read(p).unwrap()).unwrap();
    let (ca, cb) = (load(&a[1]), load(&a[2]));
    let ma: std::collections::HashMap<u32, _> = ca.objects().into_iter().map(|o| (o.id, o)).collect();
    let mb: std::collections::HashMap<u32, _> = cb.objects().into_iter().map(|o| (o.id, o)).collect();
    let mut ids: Vec<u32> = ma.keys().chain(mb.keys()).copied().collect();
    ids.sort();
    ids.dedup();
    for id in ids {
        match (ma.get(&id), mb.get(&id)) {
            (Some(x), Some(y)) if x.data == y.data && x.class == y.class => {}
            (Some(x), Some(y)) => {
                let n = x.data.iter().zip(&y.data).filter(|(p, q)| p != q).count();
                let first = x.data.iter().zip(&y.data).position(|(p, q)| p != q);
                println!("{id}: {} '{}' len {} -> {} ({n} bytes differ, first at {:?})", x.class, x.name, x.data.len(), y.data.len(), first.map(|f| format!("{f:#x}")));
            }
            (Some(x), None) => println!("{id}: {} '{}' only in a", x.class, x.name),
            (None, Some(y)) => println!("{id}: {} '{}' only in b", y.class, y.name),
            _ => {}
        }
    }
    let (ra, rb) = (std::fs::read(&a[1]).unwrap(), std::fs::read(&a[2]).unwrap());
    println!("file sizes {} {}", ra.len(), rb.len());
}
