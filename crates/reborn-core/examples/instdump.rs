//! instdump <file> <class>: the writer's instances of a class (pointer, blocks, list entry).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let w = reborn_core::br3write::Writer::new(std::fs::read(&a[1]).unwrap()).expect("not a Bryce file");
    let inst = w.instances();
    println!("classes: {:?}", inst.keys().collect::<Vec<_>>());
    for i in inst.get(a[2].as_str()).into_iter().flatten() {
        println!("ptr {:#010x} ia {} ib {} list {} at {} len {}", i.ptr, i.ia, i.ib, i.list, i.at, w.block(i.ib).len());
    }
}
