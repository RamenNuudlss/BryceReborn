//! roles <scene.br3>: every imported object with its boolean group and role.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    for (i, o) in imp.scene.objects.iter().enumerate() {
        println!("{i} {:20} {:?} shape {:?} T {} flags {:#x}", o.name, o.csg, std::mem::discriminant(&o.shape), o.material.transparency, o.material.bflags);
    }
}
