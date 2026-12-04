//! rechex <file> <class> [name]: records as hex + ASCII, 16 bytes a line.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects().iter().filter(|o| o.class == a[2] && a.get(3).is_none_or(|n| &o.name == n)) {
        println!("{} {:?} len {}", o.class, o.name, o.data.len());
        for (i, ch) in o.data.chunks(16).enumerate() {
            let hex: String = ch.iter().map(|b| format!("{b:02x} ")).collect();
            let asc: String = ch.iter().map(|&b| if (32..127).contains(&b) { b as char } else { '.' }).collect();
            println!("{:#06x} {hex:48} {asc}", i * 16);
        }
    }
}
