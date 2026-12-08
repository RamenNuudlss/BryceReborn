//! rawrec <scene.br3> <class> <out>: write the first record of a class (raw bytes).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).expect("parse");
    let o = c.objects().into_iter().find(|o| o.class == a[2]).expect("class");
    std::fs::write(&a[3], &o.data).unwrap();
    println!("{} {} bytes", o.name, o.data.len());
}
