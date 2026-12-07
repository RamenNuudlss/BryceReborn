//! texwrite <scene.br3>...: round trip of btexture::write_diff on every C3dTexture record. Each
//! record is changed (noise type, octaves, frequency, phase, filter, colours, blend, matrix),
//! written with write_diff, parsed again and compared; an unchanged texture must write nothing.
use reborn_core::btexture::{write_diff, Texture};
fn main() {
    let (mut n, mut bad) = (0, 0);
    for p in std::env::args().skip(1) {
        let Ok(b) = std::fs::read(&p) else { continue };
        let Ok(comp) = reborn_core::br3::Composite::parse(b) else { continue };
        for o in comp.objects().iter().filter(|o| o.class == "C3dTexture" && o.data.len() >= 4) {
            let le = o.data[0] == 1;
            let Some(old) = Texture::parse(&o.data, le) else { continue };
            n += 1;
            let mut same = o.data.clone();
            write_diff(&old, &old, &mut same, le);
            if same != o.data {
                bad += 1;
                println!("{p} {}: unchanged texture wrote bytes", o.name);
            }
            let mut new = old.clone();
            new.blend[0] = (new.blend[0] + 1) % 20;
            new.colour.c[1] = [1, 2, 3];
            let c = &mut new.comps[0];
            c.ntype = (c.ntype + 1) % 27;
            c.octaves = (c.octaves + 1) % 10;
            c.np[2] += 3;
            c.tp[0] = (c.tp[0] + 5) % 360;
            c.filter.gain += 0.5;
            c.has_colour = !c.has_colour;
            c.turb += 0.3;
            c.m[4] *= 1.5;
            let mut rec = o.data.clone();
            write_diff(&old, &new, &mut rec, le);
            let Some(back) = Texture::parse(&rec, le) else { bad += 1; continue };
            let (a, b) = (&back.comps[0], &new.comps[0]);
            let ok = back.blend == new.blend && back.colour.c == new.colour.c && a.ntype == b.ntype && a.octaves == b.octaves && a.acc == b.acc && a.mode == b.mode
                && a.np == b.np && a.tp == b.tp && a.filter.gain == b.filter.gain && a.has_colour == b.has_colour && (a.turb - b.turb).abs() < 1e-9 && a.m == b.m
                && back.comps[1..].iter().zip(&old.comps[1..]).all(|(x, y)| x.ntype == y.ntype && x.np == y.np && x.m == y.m);
            if !ok {
                bad += 1;
                println!("{p} {}: round trip differs", o.name);
            }
        }
    }
    println!("{n} textures, {bad} bad");
}
