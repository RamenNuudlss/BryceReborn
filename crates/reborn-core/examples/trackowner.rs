//! Tracks whose owner by its pointer is not the record that follows them in the file.
use reborn_core::br3::Composite;
fn main() {
    let (mut same, mut other, mut none, mut many) = (0, 0, 0, 0);
    for f in std::env::args().skip(1) {
        let Ok(c) = Composite::parse(std::fs::read(&f).unwrap()) else { continue };
        let raw = c.objects();
        let track = |o: &reborn_core::br3::RawObject| !o.class.starts_with("C3d") && !o.class.starts_with("CPict");
        for (k, t) in raw.iter().enumerate().filter(|(_, o)| o.class.contains("_e") || o.class.starts_with("Light_")) {
            let next = raw[k..].iter().find(|o| !track(o)).map(|o| o.id);
            let own: Vec<_> = raw.iter().filter(|o| !track(o) && (356..o.data.len().min(1100).saturating_sub(3)).step_by(4).any(|p| o.data[p..p + 4] == t.ptr.to_le_bytes() || o.data[p..p + 4] == t.ptr.to_be_bytes())).collect();
            match own.len() {
                0 => none += 1,
                1 if Some(own[0].id) == next => same += 1,
                1 => {
                    other += 1;
                    println!("{f} {} {} next {next:?} own {} {} {}", t.class, t.id, own[0].id, own[0].class, own[0].name);
                }
                _ => many += 1,
            }
        }
    }
    println!("same {same} other {other} none {none} many {many}");
}
