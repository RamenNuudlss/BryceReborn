//! vollist <scene.br3>: objects whose material is a volume, with shape, flags and world size.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    for (i, o) in imp.scene.objects.iter().enumerate() {
        if let Some(v) = &o.material.volume {
            let sz = o.xform.map(|x| { let m = x.to_local.inverse(); ((m * glam::Vec3::X).length(), (m * glam::Vec3::Y).length(), x.origin) });
            println!("{i} {} flags {:#x} beam {:?} shape {:?} size {:?}", o.name, o.material.bflags, v.exact.as_ref().map(|e| e.beam), std::mem::discriminant(&o.shape), sz);
        }
    }
    for l in &imp.scene.lights { println!("light at {:.3} int {} visible {:?}", l.position, l.intensity, l.visible); }
}
