//! styles <Data/file.dat> [filter]: font styles (font, size, colour, justification).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).expect("load");
    let mut v: Vec<_> = u.styles.iter().filter(|(n, _)| a.get(2).is_none_or(|f| n.contains(f.as_str()))).collect();
    v.sort_by(|x, y| x.0.cmp(y.0));
    for (n, s) in v {
        println!("{n:28} {:16} {:5.1} {:08x} {:?}", s.font, s.size, s.argb, s.justify);
    }
}
