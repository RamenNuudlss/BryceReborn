//! findword <file.br3> <hex u32>: objects whose record holds that big-endian 32-bit word, with offsets.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v = u32::from_str_radix(a[2].trim_start_matches("0x"), 16).unwrap().to_be_bytes();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects().iter() {
        for i in 0..o.data.len().saturating_sub(3) {
            if o.data[i..i + 4] == v {
                println!("{} '{}' len {} offset {i} ({i:#x})", o.class, o.name, o.data.len());
            }
        }
    }
}
