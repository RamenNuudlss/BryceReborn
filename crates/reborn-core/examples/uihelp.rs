//! uihelp FILE.dat...: every help text ("ixtx") and the element it belongs to.
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(u) = reborn_core::ui::UiFile::load(std::path::Path::new(&f)) else { continue };
        let name = f.rsplit(['/', '\\']).next().unwrap();
        let mut v: Vec<_> = u.help.iter().collect();
        v.sort();
        for (k, h) in v {
            let e = u.elements.iter().find(|e| &e.name == k).map(|e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom));
            println!("{name}: {k} {e:?} {h:?}");
        }
        for e in u.elements.iter().filter(|e| e.name.contains("help") || e.name.contains("status")) {
            println!("{name}: ELEMENT {} {:?}", e.name, (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom));
        }
    }
}
