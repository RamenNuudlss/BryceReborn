//! texsupport <file.br3>: each C3dTexture's components and why the evaluator calls it unsupported.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects().iter().filter(|o| o.class == "C3dTexture") {
        let Some(t) = reborn_core::btexture::Texture::parse(&o.data, o.data[0] == 1) else { continue };
        println!("{} supported {} ncomp {} blend {:?} colour.mode {} outputs {:#x}", o.name, t.supported(), t.ncomp, t.blend, t.colour.mode, t.outputs); println!("   cops {:?} vsel {:?} colour_known {}", t.cops, t.vsel, t.colour_known());
        for k in &t.comps[..t.ncomp] {
            println!("   ntype {} acc {} turb {} t_type {} t_acc {} colour.mode {} has_colour {} filter {:?} octaves {} mode {}", k.ntype, k.acc, k.turb, k.t_type, k.t_acc, k.colour.mode, k.has_colour, k.filter, k.octaves, k.mode);
        }
    }
}
