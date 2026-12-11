// elfields <file.dat>: every element's id, name, layer, priority, opts, imel, rect.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).unwrap();
    for e in &u.elements {
        println!("{:5} {:24} layer {} pri {} opts {:#x} imel {:?} rect {:?}", e.id, e.name, e.layer, e.priority, e.opts, e.imel, (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom));
    }
}
