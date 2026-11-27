//! texinfo <scene.br3> <texture name> [x y z ...]: header fields of a scene's C3dTexture and, at raw
//! texture-space points, each component's value and the texture's output.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let o = c.objects().into_iter().find(|o| o.class == "C3dTexture" && o.name == a[2]).expect("texture");
    let le = reborn_core::br3::record_endian(&o.data).unwrap_or(true);
    let rec = &o.data[..];
    let t = reborn_core::btexture::Texture::parse(rec, le).expect("parse");
    println!("ncomp {} outputs {:#x} blend {:?} ops {:?} vsel {:?} cops {:?} sel {} stored {:?} colour {:?}", t.ncomp, t.outputs, t.blend, t.ops, t.vsel, t.cops, t.sel, t.stored_colour, t.colour);
    for (i, k) in t.comps.iter().take(t.ncomp).enumerate() {
        println!("comp {i}: has_colour {} flags {:#x} ntype {} mode {} oct {} acc {} m {:?} filter {:?} colour {:?}", k.has_colour, k.flags, k.ntype, k.mode, k.octaves, k.acc, k.m, k.filter, k.colour);
    }
    let perm = reborn_core::bnoise::Perm::locate().expect("perm");
    let v: Vec<f64> = a[3..].iter().map(|s| s.parse().unwrap()).collect();
    for p in v.chunks(3) {
        let (val, col) = t.eval(&perm, [p[0], p[1], p[2]], &reborn_core::btexture::Globals::default());
        println!("at {p:?}: value {val:.5} colour {col:?}");
    }
}
