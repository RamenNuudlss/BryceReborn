//! uiraw <Data/file.dat> <image name> <out>: raw RGBA bytes of one interface image.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).expect("load");
    let i = &u.images[&a[2]];
    std::fs::write(&a[3], i.px.iter().flatten().copied().collect::<Vec<u8>>()).unwrap();
    println!("{}x{}", i.w, i.h);
}
