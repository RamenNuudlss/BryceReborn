//! grouplens <file.br3> [class]: every group / list record's pointer, length, name and the 4-byte tag at 0x114.
fn main() {
    let a = std::env::args().nth(1).unwrap();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a).unwrap()).unwrap();
    for o in c.objects() {
        if o.class.contains("Group") || o.class.contains("ObjList") || std::env::args().nth(2).is_some_and(|k| o.class.contains(&k)) {
            let tag = if o.data.len() >= 0x118 { String::from_utf8_lossy(&o.data[0x114..0x118]).to_string() } else { String::new() };
            println!("{:<16} {:<14} ptr {:08x} len {} tag {:?} first {:02x?}", o.class, o.name, o.ptr, o.data.len(), tag, &o.data[..8.min(o.data.len())]);
        }
    }
}
