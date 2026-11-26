//! deltest <file.br3> <record block id>: remove one object, re-import, and list every object's world position before/after.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let before = reborn_core::br3::import(bytes.clone()).unwrap();
    let mut w = reborn_core::br3write::Writer::new(bytes).unwrap();
    reborn_core::br3write::remove_object(&mut w, a[2].parse().unwrap());
    let data = w.serialize();
    std::fs::write("/tmp/deltest_out.br3", &data).unwrap();
    let after = reborn_core::br3::import(data).unwrap();
    for o in &after.scene.objects {
        let b = before.scene.objects.iter().find(|x| x.name == o.name);
        let p = |x: &reborn_core::scene::Object| x.xform.map(|x| x.origin).unwrap_or_default();
        println!("{:<16} before {:?} after {:?}", o.name, b.map(p), p(o));
    }
}
