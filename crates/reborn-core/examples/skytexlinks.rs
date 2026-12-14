//! skytexlinks <file.bsk|.br3>: for each C3dBaseSky record, the C3dTexture pointers its bytes hold
//! (either byte order), and each texture's name and id.
fn main() {
    let f = std::env::args().nth(1).unwrap();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()).expect("parse");
    let objs = c.objects();
    let tex: Vec<_> = objs.iter().filter(|o| o.class == "C3dTexture").collect();
    for t in &tex {
        println!("texture id {} ptr {:#x} name {:?}", t.id, t.ptr, t.name);
    }
    for s in objs.iter().filter(|o| o.class == "C3dBaseSky") {
        let mut hits = Vec::new();
        for t in &tex {
            for (tag, pat) in [("le", t.ptr.to_le_bytes()), ("be", t.ptr.to_be_bytes())] {
                for (i, w) in s.data.windows(4).enumerate() {
                    if w == pat {
                        hits.push(format!("{:#x}@{i}{tag}", t.ptr));
                    }
                }
            }
        }
        println!("sky id {} ptr {:#x}: {:?}", s.id, s.ptr, hits);
    }
}
