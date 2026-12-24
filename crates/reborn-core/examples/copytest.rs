//! copytest <in.br3> <object name> <new name> <out.br3> [into.br3]: the file (or another one) with a whole copy of an object.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut w = reborn_core::br3write::Writer::new(std::fs::read(&a[0]).unwrap()).unwrap();
    let ib = w.instances().iter().filter(|(c, _)| c.starts_with("C3d") && !c.contains("List")).flat_map(|(_, v)| v).find(|i| w.block(i.ib).get(8..40).is_some_and(|n| String::from_utf8_lossy(n).split('\0').next() == Some(a[1].as_str()))).map(|i| i.ib).expect("no such object");
    if let Some(p) = a.get(4) {
        let from = std::mem::replace(&mut w, reborn_core::br3write::Writer::new(std::fs::read(p).unwrap()).unwrap());
        println!("{:?}", reborn_core::br3write::copy_from(&mut w, Some(&from), ib, Some(&a[2]), None));
    } else {
        println!("{:?}", reborn_core::br3write::copy_object(&mut w, ib, &a[2]));
    }
    std::fs::write(&a[3], w.serialize()).unwrap();
}
