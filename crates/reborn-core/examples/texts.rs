//! texts <Data/file.dat>: the text elements (txel) with their style, flags and rect, and the styles.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).expect("load");
    let mut t: Vec<_> = u.texts.iter().collect();
    t.sort_by_key(|x| x.0.clone());
    for (n, v) in t {
        let r = u.elements.iter().find(|e| &e.name == n).map(|e| e.rect);
        let st = u.styles.get(&v.1);
        println!("{n:32} style {:24} flags {:#x} rect {:?} font {:?} size {:?} argb {:?}", v.1, v.2, r.map(|r| (r.left, r.top, r.right, r.bottom)), st.map(|s| &s.font), st.map(|s| s.size), st.map(|s| s.argb));
    }
}
