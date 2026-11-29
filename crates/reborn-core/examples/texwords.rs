//! texwords <file.br3>...: per C3dTexture, the record's byte order, component count, outputs word and each
//! component's flag word (c+0) and bump word (c+4), to compare the file with Bryce's memory (bumpcomp.sh).
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()) else { continue };
        for o in c.objects().iter().filter(|o| o.class == "C3dTexture") {
            let le = o.data[0] == 1;
            let Some(t) = reborn_core::btexture::Texture::parse(&o.data, le) else { continue };
            let w: Vec<String> = t.comps[..t.ncomp].iter().map(|k| format!("{:#x}/{}", k.flags, k.bump_on as u8)).collect();
            println!("{} {} le {} outputs {:#x} comps {}", std::path::Path::new(&f).file_stem().unwrap().to_string_lossy(), o.name, le as u8, t.outputs, w.join(" "));
        }
    }
}
