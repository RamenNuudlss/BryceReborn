//! labitems FILE: what the Motion Lab reads of each record: block, class, name, place in its list, tracks.
fn main() {
    for f in std::env::args().skip(1) {
        for i in reborn_core::tracks::items(&std::fs::read(&f).unwrap()) {
            println!("{:>5} {:08x} {:<16} {:<20} place {:?} tracks {}", i.block, i.ptr, i.class, i.name, i.place, i.props.len());
        }
    }
}
