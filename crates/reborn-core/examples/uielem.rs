// uielem <file.dat> <substring>: elements whose name contains it, with their state image names.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).unwrap();
    for n in u.images.keys().filter(|n| n.contains(a[2].as_str())) { println!("image {n:?}"); }
    for e in &u.elements {
        if e.name.contains(a[2].as_str()) {
            println!("{:?} states {:?}", e.name, e.states);
        }
    }
}
