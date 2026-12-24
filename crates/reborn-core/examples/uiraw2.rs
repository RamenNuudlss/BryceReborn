//! uiraw2 <file.dat> <image>: the first channel and the alpha of each pixel of a small image.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).unwrap();
    let i = &u.images[a[2].as_str()];
    for y in 0..i.h {
        println!("{}", (0..i.w).map(|x| { let p = i.px[y * i.w + x]; format!("{},{}", p[0], p[3]) }).collect::<Vec<_>>().join(" "));
    }
}
