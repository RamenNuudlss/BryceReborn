//! camwords <file.br3>...: one line per perspective / director camera record, as 32-bit words
//! in the record's own byte order (for decoding which view renders).
fn main() {
    for a in std::env::args().skip(1) {
        let Ok(c) = hoodoo_core::br3::Composite::parse(std::fs::read(&a).unwrap_or_default()) else { continue };
        let stem = std::path::Path::new(&a).file_stem().unwrap().to_string_lossy().into_owned();
        let mut seen = std::collections::HashSet::new();
        for o in c.objects().iter().filter(|o| (o.class == "C3dBaseCamera" && (o.name == "perspective" || o.name == "director")) || std::env::var("CW_CLASS").is_ok_and(|c| c.split(',').any(|c| c == o.class))) {
            let key = if o.class == "C3dBaseCamera" { o.name.clone() } else { o.class.clone() };
            if !seen.insert(key.clone()) {
                continue;
            }
            let le = hoodoo_core::br3::record_endian(&o.data).unwrap_or(false);
            let w: Vec<String> = (0..o.data.len() / 4)
                .map(|i| {
                    let b = [o.data[4 * i], o.data[4 * i + 1], o.data[4 * i + 2], o.data[4 * i + 3]];
                    format!("{:08x}", if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
                })
                .collect();
            println!("{stem} {} {}", key, w.join(" "));
        }
    }
}
