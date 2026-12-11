// imgnames <file.dat>: every image name with its size.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).unwrap();
    let mut v: Vec<_> = u.images.iter().map(|(k, i)| format!("{k} {}x{}", i.w, i.h)).collect();
    v.sort();
    for s in v { println!("{s}"); }
}
