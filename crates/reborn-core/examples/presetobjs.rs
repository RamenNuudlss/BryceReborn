//! presetobjs <preset file>: preview records in file order (id, ptr, block offset, length).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects() {
        if o.class.contains("prev") {
            let r = c.block_range(o.id);
            println!("{} {:08x} {:?}", o.id, o.ptr, r);
        }
    }
}
