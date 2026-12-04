//! uistates <Data/file.dat> [filter]: each element's state image names (state 0 first).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).expect("load");
    for e in u.elements.iter().filter(|e| a.get(2).is_none_or(|f| e.name.contains(f.as_str()))) {
        println!("{:32} {:?}", e.name, e.states);
    }
}
