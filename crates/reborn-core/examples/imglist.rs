//! imglist <Data/file.dat> [filter]: image names with their sizes.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).expect("load");
    let mut v: Vec<_> = u.images.iter().filter(|(n, _)| a.get(2).is_none_or(|f| n.contains(f.as_str()))).map(|(n, i)| (n.clone(), i.w, i.h)).collect();
    v.sort();
    for (n, w, h) in v {
        println!("{n:40} {w}x{h}");
    }
}
