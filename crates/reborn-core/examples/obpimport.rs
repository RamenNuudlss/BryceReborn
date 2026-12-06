//! obpimport <file>: what br3::import makes of a preset file (objects, names, shapes).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    match reborn_core::br3::import(std::fs::read(&a[1]).unwrap()) {
        Ok(i) => {
            println!("{} objects, groups {:?}", i.scene.objects.len(), i.object_groups.iter().take(20).collect::<Vec<_>>());
            for o in i.scene.objects.iter().take(30) {
                let s = format!("{:?}", o.xform.map(|x| x.origin));
                println!("  {:20} {}", o.name, &s[..s.len().min(60)]);
            }
            for n in i.notes.iter().take(10) {
                println!("note {n}");
            }
        }
        Err(e) => println!("error {e}"),
    }
}
