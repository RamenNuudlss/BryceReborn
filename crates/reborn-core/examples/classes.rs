//! classes <scene.br3>...: each object record's class, name and size, in record order.
fn main() {
    for f in std::env::args().skip(1) {
        let c = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()).expect("parse");
        println!("== {f} info {:?}", reborn_core::br3::import(std::fs::read(&f).unwrap()).ok().and_then(|i| i.info));
        if std::env::var_os("INFO_ONLY").is_some() {
            continue;
        }
        for o in c.objects() {
            println!("{:28} {:32} {:7} ptr {:#x}", o.class, o.name, o.data.len(), o.ptr);
        }
    }
}
