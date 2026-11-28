//! texcols <file.br3>: every C3dTexture's colour maps (texture-wide and per component) and mapping.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects().iter().filter(|o| o.class == "C3dTexture") {
        let Some(t) = reborn_core::btexture::Texture::parse(&o.data, o.data[0] == 1) else { continue };
        println!("{} ptr {:#x} ncomp {} outputs {:#x} colour {:?} stored {:?} mapping {:?}", o.name, o.ptr, t.ncomp, t.outputs, t.colour, t.stored_colour, t.mapping);
        for k in &t.comps[..t.ncomp] {
            println!("   flags {:#x} has_colour {} colour {:?}", k.flags, k.has_colour, k.colour);
        }
    }
}
