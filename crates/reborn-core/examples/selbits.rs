//! selbits <file.br3>: every object's saved-selection bit (word 0x10c), and the raw word 0x10c
//! of every group record (groups carry no "base" tag, so their byte order is not told).
fn main() {
    let a = std::env::args().nth(1).unwrap();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a).unwrap()).unwrap();
    for o in c.objects() {
        if let Some(s) = reborn_core::br3::selected_bit(&o.data) {
            println!("{:<18} {:<20} ptr {:08x} sel {}", o.class, o.name, o.ptr, s);
        } else if o.class == "C3dGroupType" && o.data.len() >= 0x110 {
            println!("{:<18} {:<20} ptr {:08x} 0x10c {:02x?}", o.class, o.name, o.ptr, &o.data[0x10c..0x110]);
        }
    }
}
