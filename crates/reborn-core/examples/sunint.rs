//! sunint <scene.br3>...: the sun record's doubles from 640 to 700 (looking for the intensity).
fn main() {
    for f in std::env::args().skip(1) {
        let c = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()).unwrap();
        for o in c.objects().into_iter().filter(|o| o.class == "C3dSunLight") {
            let le = reborn_core::br3::record_endian(&o.data).unwrap_or(true);
            let r = reborn_core::br3::Rec { d: &o.data, le };
            let v: Vec<String> = (0..12).map(|k| format!("{}:{:.4}", 652 + 4 * k, r.f64(652 + 4 * k))).collect();
            println!("{} {}", std::path::Path::new(&f).file_stem().unwrap().to_string_lossy(), v.join(" "));
        }
    }
}
