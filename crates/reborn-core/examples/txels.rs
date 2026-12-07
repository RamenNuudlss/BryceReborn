//! txels <Data/file.dat> [filter]: text elements (style, flags, text) with their element rects.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).expect("load");
    let mut v: Vec<_> = u.texts.iter().filter(|(n, _)| a.get(2).is_none_or(|f| n.contains(f.as_str()))).collect();
    v.sort_by(|x, y| x.0.cmp(y.0));
    for (n, (t, s, f)) in v {
        let r = u.elements.iter().find(|e| &e.name == n).map(|e| e.rect);
        println!("{n:28} {s:16} {f:#06x} {:?} {t:?}", r.map(|r| (r.left, r.top, r.right - r.left, r.bottom - r.top)));
    }
}
