//! objlists <file.br3>: every object list (root and group/link lists) with its members' names.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let objs = c.objects();
    let name = |p: u32| objs.iter().find(|o| o.ptr == p && o.class.starts_with("C3d") && !o.class.contains("ObjList")).map(|o| format!("{} '{}'", o.class, o.name)).unwrap_or(format!("?{p:08x}"));
    for o in objs.iter().filter(|o| o.class.contains("ObjList") && !o.class.contains("Track")) {
        let d = &o.data;
        let le = !(d.len() >= 16 && d[12..16].iter().all(|c| c.is_ascii_alphanumeric()));
        let rd = |k: usize| { let b = [d[k], d[k + 1], d[k + 2], d[k + 3]]; if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } };
        let n = rd(8) as usize;
        let owner = name(o.ptr);
        let members: Vec<String> = (0..n).filter(|k| 12 + 16 * k + 16 <= d.len()).map(|k| name(rd(12 + 16 * k + 8))).collect();
        println!("{} ({:08x}, owner {}): {:?}", o.class, o.ptr, owner, members);
    }
}
