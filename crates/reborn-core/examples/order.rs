//! order <file.br3>: every block in file order: id, class, name, ptr, length.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects() {
        if o.class.contains("_e") { continue; }
        println!("{:>5} {:<18} {:<14} ptr {:08x} len {}", o.id, o.class, o.name, o.ptr, o.data.len());
    }
}
