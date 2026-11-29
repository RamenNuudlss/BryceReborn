//! trackhex <file.br3> <class substring>: hex dump of matching records from offset 0x80.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects().iter().filter(|o| o.class.contains(a[2].as_str())) {
        println!("{} len {}", o.class, o.data.len());
        for (i, ch) in o.data.chunks(16).enumerate().skip(8) {
            println!("  {:#05x}: {}", i * 16, ch.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "));
        }
    }
}
