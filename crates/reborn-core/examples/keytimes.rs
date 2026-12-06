//! keytimes <file.br3>: each object's animation tracks and their key times (Import::track_times).
fn main() {
    let a = std::env::args().nth(1).unwrap();
    let imp = reborn_core::br3::import(std::fs::read(&a).unwrap()).unwrap();
    for (i, s) in imp.sources.iter().enumerate() {
        let Some(s) = s else { continue };
        println!("{} (block {})", imp.scene.objects[i].name, s.block);
        for (c, t) in imp.track_times.get(&s.block).into_iter().flatten() {
            println!("  {c:<16} {:?}", t.iter().map(|t| (t * 100.0).round() / 100.0).collect::<Vec<_>>());
        }
    }
    for (c, t) in imp.track_times.get(&u32::MAX).into_iter().flatten() {
        println!("camera {c:<16} {:?}", t.iter().map(|t| (t * 100.0).round() / 100.0).collect::<Vec<_>>());
    }
}
