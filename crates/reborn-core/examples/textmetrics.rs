//! textmetrics <Data dir> <file.dat> <element> <text>...: the element's text style, the font's
//! stored bounds (em units, y down), and the ink box of each text at the style's size.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::path::Path::new(&a[1]);
    let u = reborn_core::ui::UiFile::load(&data.join(&a[2])).expect("load");
    let t = u.texts.get(a[3].as_str());
    let st = t.and_then(|t| u.styles.get(&t.1)).or_else(|| u.styles.get(a[3].as_str())).expect("style");
    let f = reborn_core::font::OutlineFont::load(&data.join("system.dat"), &st.font).expect("font");
    println!("{}: font {:?} size {} argb {:08x} bounds {:?} flags {:x?}", a[3], st.font, st.size, st.argb, f.bounds, t.map(|t| t.2));
    for s in &a[4..] {
        println!("  {s:?} ink box (l, t, r, b) {:?} width {}", f.ink_box(s, st.size), f.width(s, st.size));
    }
}
