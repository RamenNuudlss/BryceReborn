//! chained <files...>: blocks stored in pieces (see Composite::parse), per file.
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()) else { continue };
        let n = c.objects().iter().filter(|o| c.is_chained(o.id)).map(|o| o.class.clone()).collect::<Vec<_>>();
        if !n.is_empty() {
            println!("{f}: {n:?}");
        }
    }
}
