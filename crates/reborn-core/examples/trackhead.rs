//! trackhead <file.br3>...: the header words (first 192 bytes) of every Obj_/Cam_ track with two keys or more.
fn main() {
    let mut seen: std::collections::BTreeMap<(usize, u32), (u32, String)> = Default::default();
    for p in std::env::args().skip(1) {
        let Ok(c) = reborn_core::br3::Composite::parse(std::fs::read(&p).unwrap_or_default()) else { continue };
        for o in c.objects() {
            if o.class.starts_with("C3d") { continue; }
            let Some((offs, _, le)) = reborn_core::br3::track_key_offsets(&o.data) else { continue };
            if offs.len() < 2 { continue; }
            for k in 0..48 {
                let b: [u8; 4] = o.data[4 * k..4 * k + 4].try_into().unwrap();
                let w = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
                let e = seen.entry((k, w)).or_insert((0, format!("{} {}", p.rsplit(['/', '\\']).next().unwrap(), o.class)));
                e.0 += 1;
            }
        }
    }
    let mut at = 99;
    let mut n = 0;
    for ((k, w), (c, e)) in seen {
        if k != at { at = k; n = 0; println!("+{:#x}", 4 * k); }
        n += 1;
        if n <= 6 { println!("    {w:08x} x{c} {e}"); }
    }
}
