//! mattracks FILE [name prefix]: each object's material record, its textures and their tracks.
use reborn_core::{br3::Composite, tracks::Track};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let all = Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap().objects();
    let r = |d: &[u8], o: usize, le: bool| d.get(o..o + 4).map_or(0, |b| { let b: [u8; 4] = b.try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } });
    let words = |d: &[u8], le: bool| -> String {
        (0..d.len() / 4).map(|k| { let v = r(d, 4 * k, le); let f = f32::from_bits(v); if v == 0 { "0".into() } else if (1e-6..1e6).contains(&f.abs()) { format!("{f}") } else { format!("{v:x}") } }).collect::<Vec<_>>().join(" ")
    };
    let owner_tracks = |d: &[u8], at: usize, n: usize, le: bool| {
        for k in 0..n {
            let p = r(d, at + 4 * k, le);
            let Some(t) = all.iter().find(|o| o.ptr == p && p != 0 && o.class.contains("_e")) else { if p != 0 { println!("    track slot {k}: {p:x}?"); } continue };
            match Track::parse(&t.data) {
                Some(tr) => {
                    println!("    {} block {} mode {} curve {} len {}", t.class, t.id, tr.mode, tr.curve.is_some(), t.data.len());
                    for (t0, m, v) in &tr.keys { println!("      {t0:.4} [{m}] {}", words(v, r(&t.data, 0, true) == 1)); }
                }
                None => println!("    {} block {} unreadable, {} bytes", t.class, t.id, t.data.len()),
            }
        }
    };
    for o in all.iter().filter(|o| o.class.starts_with("C3d") && o.data.len() > 0x11c && a.get(2).is_none_or(|n| o.name.starts_with(n.as_str())) && !o.class.contains("Material") && !o.class.contains("List")) {
        let Some((m, _)) = [true, false].iter().find_map(|&le| all.iter().find(|m| m.class == "C3dBaseMaterial" && m.ptr == r(&o.data, 0x118, le)).map(|m| (m, le))) else { continue };
        // Its track pointers and its diffusion say the byte order.
        let le = r(&m.data, 0, true) == 1;
        println!("{} (block {}): material block {} ptr {:x} le {le} flags {:x} len {}", o.name, o.id, m.id, m.ptr, r(&m.data, 268, le), m.data.len());
        println!("  head {}", words(&m.data[0..12], le));
        for c in 0..13 {
            let (b, n) = if c < 5 { (272 + 56 * c, 56) } else { (552 + 40 * (c - 5), 40) };
            println!("  ch{c}: {}", words(&m.data[b..b + n], le));
        }
        println!("  rest: {}", words(&m.data[872..900], le));
        owner_tracks(&m.data, 900, 19, le);
        for t in all.iter().filter(|t| (t.class == "C3dTexture" || t.class == "CPictTexture") && (272..872).step_by(4).any(|k| r(&m.data, k, le) == t.ptr)) {
            let tle = if t.class == "C3dTexture" { t.data[0] == 1 } else { t.data[4] == 1 };
            println!("  {} \"{}\" block {} ptr {:x} le {tle} len {} words 0x100: {}", t.class, t.name, t.id, t.ptr, t.data.len(), words(&t.data[0x100..0x180], tle));
            owner_tracks(&t.data, 356, 4, tle);
        }
    }
}
