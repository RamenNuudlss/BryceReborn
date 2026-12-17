//! poses <scene.br3>: each render pose (track-evaluated placement at the saved time) next to the record's.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    for (i, v, r) in &imp.scene.render_poses {
        let o = &imp.scene.objects[*i];
        let (Some(v), Some(r)) = (v, r) else { println!("{} {:?} {:?}", o.name, v.is_some(), r.is_some()); continue };
        println!("{}\n  rec origin {:?} to_local {:?}\n  pose origin {:?} to_local {:?}\n  dorigin {:?}", o.name, v.origin, v.to_local, r.origin, r.to_local, r.origin - v.origin);
    }
}
