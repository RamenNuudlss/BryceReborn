//! camdump <file.br3>...: camera records (name, ptr, id) and pointers to them from the root and
//! document records (for decoding which view renders).
fn main() {
    for a in std::env::args().skip(1) {
        let Ok(c) = hoodoo_core::br3::Composite::parse(std::fs::read(&a).unwrap_or_default()) else { continue };
        let objs = c.objects();
        let cams: Vec<_> = objs.iter().filter(|o| o.class == "C3dBaseCamera").collect();
        let stem = std::path::Path::new(&a).file_stem().unwrap().to_string_lossy().into_owned();
        print!("{stem}:");
        for cam in &cams {
            print!(" {}#{}@{:x}", cam.name, cam.id, cam.ptr);
        }
        println!();
        // Who points at each camera pointer (both byte orders)?
        for cam in &cams {
            for o in &objs {
                if o.class == "C3dBaseCamera" {
                    continue;
                }
                for le in [false, true] {
                    let pat = if le { cam.ptr.to_le_bytes() } else { cam.ptr.to_be_bytes() };
                    if let Some(at) = o.data.windows(4).position(|w| w == pat) {
                        println!("   {} <- {} {} @{:#x} {}", cam.name, o.class, o.name, at, if le { "le" } else { "be" });
                    }
                }
            }
            if let Some((d, le)) = c.doc_block() {
                let pat = if le { cam.ptr.to_le_bytes() } else { cam.ptr.to_be_bytes() };
                if let Some(at) = d.windows(4).position(|w| w == pat) {
                    println!("   {} <- DOC @{:#x}", cam.name, at);
                }
            }
        }
    }
}
