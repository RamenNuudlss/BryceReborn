//! whereoff <file.br3> <offset>...: which block (id, class, name) holds each file offset, and where in it.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let objs = c.objects();
    for s in &a[2..] {
        let off: usize = s.parse().unwrap();
        let hit = objs.iter().find(|o| c.block_range(o.id).is_some_and(|(st, len)| off >= st && off < st + len));
        match hit {
            Some(o) => {
                let (st, _) = c.block_range(o.id).unwrap();
                println!("{off}: block {} {} '{}' +{:#x}", o.id, o.class, o.name, off - st);
            }
            None => println!("{off}: not in an object block"),
        }
    }
}
