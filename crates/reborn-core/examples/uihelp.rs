//! uihelp <file.dat>: each element's help lines (ixtx records).
fn main() {
    let a = std::env::args().nth(1).unwrap();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a)).unwrap();
    let mut v: Vec<_> = u.help.iter().collect();
    v.sort();
    for (k, l) in v {
        println!("{k:<28} {l:?}");
    }
}
