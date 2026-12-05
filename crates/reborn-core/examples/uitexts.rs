//! uitexts <Data/file.dat>: each text element with its style (font, size, colour, flags).
fn main() {
    let a = std::env::args().nth(1).expect("usage: uitexts <file.dat>");
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a)).unwrap();
    let mut v: Vec<_> = u.texts.iter().collect();
    v.sort_by_key(|(k, _)| k.as_str());
    for (n, (a, st, fl)) in v {
        println!("{n:28} {a:?} style {st:?} flags {fl:#x} -> {:?}", u.styles.get(st));
    }
    for (n, st) in &u.styles {
        println!("style {n:24} {st:?}");
    }
}
