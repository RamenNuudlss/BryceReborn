//! trackround <file.br3>...: every track read and written again; those not the same as before are listed.
fn main() {
    let (mut same, mut n) = (0, 0);
    for f in std::env::args().skip(1) {
        let bytes = std::fs::read(&f).unwrap();
        let Ok(c) = reborn_core::br3::Composite::parse(bytes.clone()) else { continue };
        for o in c.objects().iter().filter(|o| o.class.contains("_e")) {
            n += 1;
            match reborn_core::tracks::Track::parse(&o.data) {
                None => println!("{f} {} {}: not read", o.class, o.data.len()),
                Some(t) if t.bytes() == o.data => same += 1,
                Some(t) => {
                    let b = t.bytes();
                    let at: Vec<usize> = (0..b.len().min(o.data.len())).filter(|&k| b[k] != o.data[k]).collect();
                    println!("{f} {} {}: {} bytes differ, first {:?}, curve {}", o.class, o.data.len(), at.len(), at.first(), t.curve.is_some());
                }
            }
        }
        if std::env::var("LIST").is_ok() {
            for i in reborn_core::tracks::items(&bytes) {
                println!("  {} {} {}: {}", i.block, i.class, i.name, i.props.iter().map(|p| format!("{} {:?}{}", p.name, p.times, if p.mode > 0 { format!(" mode {}", p.mode) } else { String::new() })).collect::<Vec<_>>().join("; "));
            }
        }
    }
    println!("{same} of {n} the same");
}
