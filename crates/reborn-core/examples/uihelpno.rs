//! uihelpno FILE.dat: the elements that name an entry of the file's "multiplex text" list.
fn main() {
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&std::env::args().nth(1).unwrap())).unwrap();
    let none = Vec::new();
    let l = u.help.get("multiplex text").unwrap_or(&none);
    for (i, t) in l.iter().enumerate() {
        print!("{i}={t}; ");
    }
    println!();
    for e in &u.elements {
        if e.pos[0] != 0.0 {
            println!("{} {:?} opts {:x} -> {:?}", e.name, (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom), e.opts, l.get(e.pos[0] as usize));
        }
    }
}
