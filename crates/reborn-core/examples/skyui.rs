//! skyui <scene.br3>...: the Sky & Fog palette values (0..100) the importer derives, and the raw
//! sky record values behind them.
fn main() {
    for f in std::env::args().skip(1) {
        let imp = reborn_core::br3::import(std::fs::read(&f).unwrap()).expect("import");
        let s = &imp.scene.sky;
        let names = ["shadow intensity", "haze intensity", "cloud cover", "cloud height", "fog intensity", "fog height"];
        let v: Vec<String> = names.iter().map(|n| format!("{n}={:.3}", s.ui(n))).collect();
        println!("{f}: {}", v.join(" "));
        println!("    states {:?} flags {:#x}", s.thumb_states(|n| if n.starts_with("fog") { 72 } else { 21 }), s.flags);
        if let Some(r) = s.raw {
            println!("    raw haze {:.4} fog {:.4} fog_height {:.4} cover {:.4} level {:.4} extent {:.4} floor {:.4}", r.haze, r.fog, r.fog_height, r.cover, r.level, r.extent, s.diffuse_floor);
        }
    }
}
