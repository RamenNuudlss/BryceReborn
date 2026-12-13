//! newdoctest <template.br3> <out.br3>: build the default document in a copy of a scene file.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = reborn_core::br3write::Writer::new(std::fs::read(&a[1]).unwrap()).expect("not a Bryce file");
    match reborn_core::br3write::default_document(&t) {
        Some(w) => {
            let out = w.serialize();
            println!("built: {} bytes", out.len());
            std::fs::write(&a[2], out).unwrap();
        }
        None => println!("default_document gave up"),
    }
}
