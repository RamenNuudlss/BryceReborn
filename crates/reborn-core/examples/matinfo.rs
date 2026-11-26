//! matinfo <file.br3> <object name>: the imported material's main fields.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in imp.scene.objects.iter().filter(|o| o.name == a[2]) {
        let m = &o.material;
        println!("{}: diffuse {:.2} ambient {:.2} spec {:.2} refl {:.3} trans {:.3} ior {:.2} fresnel {} trans_color {:.2?} spec_color {:.2?} amb_color {:?} metallic {:.2}",
            o.name, m.diffuse, m.ambient, m.specular, m.reflection, m.transparency, m.ior, m.fresnel, m.trans_color, m.specular_color, m.ambient_color, m.metallic);
    }
}
