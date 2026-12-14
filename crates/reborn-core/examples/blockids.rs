//! blockids <file> [class...]: block id, class, name and pointer of each record (of the classes given).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects() {
        if a.len() > 2 && !a[2..].iter().any(|k| *k == o.class) {
            continue;
        }
        println!("{:6} {:20} {:24} {:#010x}", o.id, o.class, o.name, o.ptr);
    }
}
