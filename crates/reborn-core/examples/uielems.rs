//! uielems <Data/file.dat>: every element with its rectangle and imel opacity / flags, then the
//! raw eset (child list) and elem layout fields used for the element tree.
use reborn_core::br3::Composite;
fn be32(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}
fn cstr(b: &[u8]) -> String {
    b.iter().take_while(|&&c| c != 0).map(|&c| c as char).collect()
}
fn main() {
    let a = std::env::args().nth(1).expect("usage: uielems <file.dat>");
    let f = reborn_core::ui::UiFile::load(std::path::Path::new(&a)).unwrap();
    for e in &f.elements {
        let im = e.imel.map(|(o, fl)| format!("op {o:.3} flags {fl:#x}")).unwrap_or_else(|| "-".into());
        println!("{:5} {:36} {:?} kind {:#x} mask {:#x} {}", e.id, e.name, (e.rect.left, e.rect.top, e.rect.width(), e.rect.height()), e.kind, e.flags, im);
    }
    if let Some(w) = std::env::args().nth(2).and_then(|v| v.parse::<i32>().ok()) {
        let h = f.size().map_or(38, |s| s.1 as i32);
        for p in f.tree(w, h) {
            let e = &f.elements[p.elem];
            println!("placed {:32} layer {} {:?} opts {:#x} imel {:?}", e.name, e.layer, (p.rect.left, p.rect.top, p.rect.width(), p.rect.height()), e.opts, e.imel);
        }
        return;
    }
    let c = Composite::parse(std::fs::read(&a).unwrap()).unwrap();
    for (cl, _, list) in c.classes() {
        for e in c.block(list).chunks_exact(60) {
            let (id, ib) = (be32(e, 0), be32(e, 8));
            let d = c.block(ib);
            match cl.as_str() {
                "eset" if d.len() >= 0x4c => {
                    let n = be32(d, 0x48) as usize;
                    println!("eset {id} {} count {n}", cstr(&e[12..44]));
                    for k in 0..n {
                        let o = 0x4c + k * 80;
                        if o + 80 > d.len() {
                            break;
                        }
                        let r = &d[o..o + 80];
                        println!("   {} id {} {:32} prio {} user {} f {}", String::from_utf8_lossy(&r[0..4]), be32(r, 0x10) as i32, cstr(&r[0x14..0x34]), be32(r, 0x34) as i32, be32(r, 0x38) as i32, be32(r, 0x3c));
                    }
                }
                "elem" if d.len() >= 0x1d8 => {
                    let fl = |o| f32::from_bits(be32(d, o));
                    println!("elem {id:5} {:32} eset {} {:?} opts {:#x} pos ({:.3},{:.3}) scale ({:.3},{:.3}) prio {}", cstr(&e[12..44]), be32(d, 0x88) as i32, cstr(&d[0x8c..0xac]), be32(d, 0x190), fl(0x194), fl(0x198), fl(0x19c), fl(0x1a0), be32(d, 0x1c4) as i32);
                }
                _ => {}
            }
        }
    }
}
// (appended) placed tree for a given root width: uielems <file> <w>
#[allow(dead_code)]
fn _unused() {}
