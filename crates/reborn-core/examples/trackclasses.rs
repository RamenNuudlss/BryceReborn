//! trackclasses <file.br3>...: count of each animation track class in a file (classes with "_e" or "Light_").
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()) else { continue };
        let mut m = std::collections::BTreeMap::new();
        for o in c.objects() {
            if o.class.contains("_e") || o.class.starts_with("Light_") {
                *m.entry((o.class.clone(), o.data.len())).or_insert(0usize) += 1;
            }
        }
        let name = std::path::Path::new(&f).file_stem().unwrap().to_string_lossy().to_string();
        println!("{name}: {}", m.iter().map(|((k, l), n)| format!("{k}[{l}]x{n}")).collect::<Vec<_>>().join(" "));
    }
}
