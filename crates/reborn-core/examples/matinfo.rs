//! matinfo <file.br3> <object name>: the imported material's main fields.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in imp.scene.objects.iter().filter(|o| o.name == a[2]) {
        let m = &o.material;
        println!("{}: diffuse {:.2} ambient {:.2} spec {:.2} refl {:.3} trans {:.3} ior {:.2} fresnel {} trans_color {:.2?} spec_color {:.2?} amb_color {:?} metallic {:.2} shin {:.2} vals d{} a{} s{} r{} t{}",
            o.name, m.diffuse, m.ambient, m.specular, m.reflection, m.transparency, m.ior, m.fresnel, m.trans_color, m.specular_color, m.ambient_color, m.metallic, m.shininess, m.diff_val.is_some(), m.amb_val.is_some(), m.spec_val.is_some(), m.refl_val.is_some(), false);
        println!("   volume {} texture {:?}", m.volume.is_some(), std::mem::discriminant(&m.texture));
        if let Some(b) = &m.bump {
            println!("   bump amount {} scale {} exact {} tex {} mix {}", b.amount, b.scale, b.exact, b.tex.as_ref().map_or(0, |t| t.0.ncomp), match &b.mix { None => "none", Some(reborn_core::material::ChanMix::Value(..)) => "value", Some(reborn_core::material::ChanMix::Alt(..)) => "alt" });
        }
        if let Some(reborn_core::material::ChanMix::Value(sa, sb, sc)) = m.bump.as_ref().and_then(|b| b.mix.as_ref()) {
            for (nm, s) in [("A", sa), ("B", sb), ("C", sc)] {
                if let reborn_core::material::MixSrc::Proc((t, _, _)) = s {
                    println!("   slot {nm} ncomp {} comps {:?}", t.ncomp, t.comps[..t.ncomp].iter().map(|c| (c.flags, c.ntype, c.mode, c.octaves, c.bump_on)).collect::<Vec<_>>());
                } else {
                    println!("   slot {nm} picture");
                }
            }
        }
        if let reborn_core::material::Texture::Solid(c) = &m.texture {
            println!("   solid colour {c:.3}");
        }
    }
}
