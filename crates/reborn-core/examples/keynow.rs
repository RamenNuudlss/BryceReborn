// keynow <scene.br3>: the saved time, the selection and each object's key times.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let imp = reborn_core::br3::import(bytes).unwrap();
    println!("anim {:?} selected {:?} lights {:?}", imp.anim, imp.selected, imp.selected_lights);
    let mut k: Vec<_> = imp.key_times.iter().collect();
    k.sort_by_key(|e| *e.0);
    for (id, t) in k { println!("  {id} {:?}", t); }
}
