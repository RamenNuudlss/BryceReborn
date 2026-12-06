//! uicolors <Data/file.dat>: the colour elements ("bottom color strip" and the like) and their ARGB.
fn main() {
    let a = std::env::args().nth(1).expect("usage: uicolors <file.dat>");
    let f = reborn_core::ui::UiFile::load(std::path::Path::new(&a)).unwrap();
    let mut v: Vec<_> = f.colors.iter().collect();
    v.sort();
    for (n, c) in v {
        println!("{n:36} {c:?} image {}", f.images.contains_key(n));
    }
}
