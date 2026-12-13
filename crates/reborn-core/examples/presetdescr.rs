//! presetdescr <library.mat>: the library's presets (CPresetDescr records) in record order, each
//! with its id, pointer and name, and the C3dBaseMaterial records in record order with the
//! preset each belongs to (same pointer) and the textures around it, then the materials in the
//! order of their class's instance slots (the order Bryce 3D picks a random preset by).
fn main() {
    let f = std::env::args().nth(1).expect("usage: presetdescr <file>");
    let c = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()).expect("parse");
    let objs = c.objects();
    let descr: Vec<_> = objs.iter().filter(|o| o.class == "CPresetDescr").collect();
    for (k, o) in descr.iter().enumerate() {
        let name: String = o.data.iter().take_while(|&&b| b >= 32).map(|&b| b as char).collect();
        println!("preset {k:3} id {:5} ptr {:#010x} {name}", o.id, o.ptr);
    }
    let mut k = 0;
    for (n, o) in objs.iter().enumerate() {
        if o.class == "C3dBaseMaterial" {
            let p = descr.iter().position(|d| d.ptr == o.ptr);
            let before: Vec<&str> = objs[..n].iter().rev().take_while(|r| r.class != "CPresetDescr" && r.class != "C3dBaseMaterial").filter(|r| r.class == "C3dTexture").map(|r| r.name.as_str()).collect();
            let after: Vec<&str> = objs[n + 1..].iter().take_while(|r| r.class != "CPresetDescr" && r.class != "C3dBaseMaterial" && r.class != "matprevcimage").filter(|r| r.class == "C3dTexture").map(|r| r.name.as_str()).collect();
            println!("material {k:3} id {:5} ptr {:#010x} preset {p:?} textures before {before:?} after {after:?}", o.id, o.ptr);
            k += 1;
        }
    }
    // The order Bryce holds them in: the material class's instance slots.
    for (k, o) in c.objects_by_slot().iter().filter(|o| o.class == "C3dBaseMaterial" && descr.iter().any(|d| d.ptr == o.ptr)).enumerate() {
        println!("slot {k:3} id {:5} ptr {:#010x} preset {:?}", o.id, o.ptr, descr.iter().position(|d| d.ptr == o.ptr));
    }
}
