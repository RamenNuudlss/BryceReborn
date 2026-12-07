//! rootlist <file.br3>: each C3dRootObjList / C3dObjList entry (16 bytes: tags, pointer, word) and
//! the class and name of the record it points to.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let raw = c.objects();
    for l in raw.iter().filter(|o| o.class == "C3dRootObjList" || o.class == "C3dObjList") {
        let d = &l.data;
        let n = u32::from_le_bytes(d[8..12].try_into().unwrap());
        println!("{} ptr {:#x} count {n} len {}", l.class, l.ptr, d.len());
        for k in (12..d.len().saturating_sub(15)).step_by(16) {
            let p = u32::from_le_bytes(d[k + 8..k + 12].try_into().unwrap());
            let o = raw.iter().find(|o| o.ptr == p);
            println!("   {:02x?} -> {:#x} {:?}", &d[k..k + 8], p, o.map(|o| (o.class.as_str(), o.name.as_str())));
        }
    }
}
