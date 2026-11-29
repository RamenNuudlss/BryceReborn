//! texdump <file.br3> <texture name> <out.bin>: write the first C3dTexture record of that name to a file
//! (input for examples/texval).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let o = c.objects().into_iter().find(|o| o.class == "C3dTexture" && o.name == a[2]).expect("texture");
    std::fs::write(&a[3], &o.data).unwrap();
    println!("{} bytes", o.data.len());
}
