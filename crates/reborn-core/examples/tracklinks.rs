//! tracklinks <file.br3>: each tracking link as "tracker -> target" with classes and names.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let objs = c.objects();
    let name = |p: u32| objs.iter().find(|o| o.ptr == p && o.class.starts_with("C3d")).map(|o| format!("{} '{}'", o.class, o.name)).unwrap_or(format!("?{p:08x}"));
    for o in objs.iter().filter(|o| o.class == "C3dObjTrackList") {
        let d = &o.data;
        let rd = |k: usize| u32::from_be_bytes([d[k], d[k + 1], d[k + 2], d[k + 3]]);
        let n = rd(8) as usize;
        for k in 0..n.min(40) {
            let b = 12 + 24 * k;
            if b + 24 > d.len() { break; }
            println!("{} [{}] -> {} [{}]", name(rd(b + 8)), String::from_utf8_lossy(&d[b..b + 8]), name(rd(b + 20)), String::from_utf8_lossy(&d[b + 12..b + 20]));
        }
        if n > 40 { println!("... {n} links"); }
    }
}
