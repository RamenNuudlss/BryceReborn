//! words <file.br3> <class>: the option words 0x10c and 0x110 of every record of a class.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects().into_iter().filter(|o| o.class.contains(&a[2]) && o.data.len() > 0x114) {
        let le = reborn_core::br3::record_endian(&o.data).unwrap_or(o.data[4] == 1);
        let w = |at: usize| {
            let b: [u8; 4] = o.data[at..at + 4].try_into().unwrap();
            if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
        };
        println!("{} {:?} {:08x} {:08x}", o.class, o.name, w(0x10c), w(0x110));
    }
}
