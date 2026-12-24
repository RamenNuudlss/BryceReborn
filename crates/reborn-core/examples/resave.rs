//! resave <file.br3>: import, write every placement back unchanged, report differing bytes.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let imp = reborn_core::br3::import(bytes.clone()).unwrap();
    let out = reborn_core::br3::save_edits(&bytes, &imp.sources, &imp.scene.objects, false, &imp.link_parent);
    let n = bytes.iter().zip(&out).filter(|(x, y)| x != y).count();
    println!("{} bytes differ", n);
}
