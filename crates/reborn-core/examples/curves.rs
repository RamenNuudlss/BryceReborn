//! curves <file.br3>...: every track with a velocity curve and its points.
fn main() {
    for f in std::env::args().skip(1) {
        let bytes = std::fs::read(&f).unwrap();
        let by: std::collections::HashMap<u32, (String, &'static str)> = reborn_core::tracks::items(&bytes).into_iter().flat_map(|i| i.props.into_iter().map(move |p| (p.block, (i.name.clone(), p.name)))).collect();
        let Ok(c) = reborn_core::br3::Composite::parse(bytes) else { continue };
        for o in c.objects().iter().filter(|o| o.class.contains("_e")) {
            let Some(t) = reborn_core::tracks::Track::parse(&o.data) else { continue };
            if t.curve.is_some() || std::env::var("ALL").is_ok() {
                println!("{} {:?} {} keys {:?} mode {} {:?}", o.class, by.get(&o.id), o.id, t.times(), t.mode, t.curve);
            }
        }
    }
}
