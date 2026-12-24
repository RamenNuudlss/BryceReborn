//! uinames <file.dat>: the dialog's images (name, size), texts and styles.
fn main() {
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&std::env::args().nth(1).unwrap())).unwrap();
    let mut i: Vec<_> = u.images.iter().map(|(n, i)| format!("{n} {}x{}", i.w, i.h)).collect();
    i.sort();
    println!("{i:#?}");
    let mut t: Vec<_> = u.texts.iter().map(|(n, t)| format!("{n}: {t:?} {:?}", u.styles.get(&t.1))).collect();
    t.sort();
    println!("{t:#?}");
}
