// esets <file.dat>: each eset's children in file order with priority and create flag.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).unwrap();
    for (k, v) in &u.esets {
        println!("{k}:");
        for c in v { println!("   {:24} pri {} create {}", c.name, c.priority, c.create); }
    }
}
