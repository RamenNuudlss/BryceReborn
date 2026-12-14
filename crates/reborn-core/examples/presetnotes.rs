//! presetnotes <preset file> <preset index>: import's notes for one preset's blocks
//! (Composite::keep_objects) and each object's material: picture texture or not.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    // <k>: the k-th preset, from after the previous descriptor to its own (as objlib does).
    let k: usize = a[2].parse().unwrap();
    let descs: Vec<u32> = c.objects().iter().filter(|o| o.class == "objpresetdesc" || o.class == "CPresetDescr").map(|o| o.id).collect();
    let (lo, hi) = if descs.is_empty() { (0, u32::MAX) } else { (if k == 0 { 1 } else { descs[k - 1] + 1 }, descs[k]) };
    println!("preset {k}: blocks {lo}..={hi}");
    let imp = if std::env::var("WHOLE").is_ok() { reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap() } else { reborn_core::br3::import(c.keep_objects(lo, hi)).unwrap() };
    for n in &imp.notes {
        println!("note {n}");
    }
    for o in &imp.scene.objects {
        let m = &o.material;
        let kind = match &m.texture {
            reborn_core::material::Texture::Solid(c) => format!("solid {c:?}"),
            reborn_core::material::Texture::Picture { .. } => "picture".into(),
            reborn_core::material::Texture::Bryce { .. } => "procedural".into(),
            _ => "other".into(),
        };
        let shape = match &o.shape { reborn_core::scene::Shape::Mesh(m) => format!("mesh {} tris, vertex box {:?}", m.tris.len(), m.bounds()), reborn_core::scene::Shape::Terrain(t) => { let h = &t.field.h; let mx = h.iter().cloned().fold(0f32, f32::max); format!("terrain res {} max height {mx} cells above clip {} clip {:?} min {:?} size {:?}", t.field.res, h.iter().filter(|&&v| v > t.clip.0).count(), t.clip, t.min, t.size) } _ => "primitive".into() };
        println!("{:<24} {shape}; world box {:?}", o.name, o.world_box_padded());
        println!("{:<24} diffuse {kind}; transparency {} pict-values {:?} trans-col-pict {} ambient {} diffuse {}", o.name, m.transparency, m.val_picts.iter().map(|v| v.is_some()).collect::<Vec<_>>(), m.trans_col_pict.is_some(), m.ambient, m.diffuse);
    }
}
