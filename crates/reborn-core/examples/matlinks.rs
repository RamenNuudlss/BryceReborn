//! matlinks <file.br3>...: what each object's and material's record points at (offset -> class name block).
fn main() {
    for p in std::env::args().skip(1) {
        println!("== {p}");
        let w = reborn_core::br3write::Writer::new(std::fs::read(&p).unwrap()).unwrap();
        let inst = w.instances();
        let all: std::collections::HashMap<u32, (String, u32, String)> = inst.iter().filter(|(c, _)| !c.contains("List")).flat_map(|(c, v)| v.iter().map(move |i| (i, c))).map(|(i, c)| (i.ptr, (c.clone(), i.ib, String::from_utf8_lossy(&w.block(i.list)[i.at + 12..i.at + 40]).split('\0').next().unwrap_or("").to_string()))).collect();
        let mut v: Vec<_> = inst.iter().filter(|(c, _)| c.starts_with('C') && !c.contains("List") && !c.contains("_e") && !c.contains("Camera")).flat_map(|(c, v)| v.iter().map(move |i| (i.ib, c, i.ptr))).collect();
        v.sort();
        for (ib, c, ptr) in v {
            let d = w.block(ib);
            let mut s = String::new();
            for o in (0..d.len().min(0x640) / 4 * 4).step_by(4) {
                let b: [u8; 4] = d[o..o + 4].try_into().unwrap();
                if let Some((c, i, n)) = all.get(&u32::from_le_bytes(b)).or(all.get(&u32::from_be_bytes(b))).filter(|x| !x.0.starts_with("Obj_e")) {
                    s += &format!(" {o:#x}->{}{}#{i}", c.trim_start_matches("C3d"), if n.is_empty() { String::new() } else { format!(":{n}") });
                }
            }
            println!("{ib} {c} {} {ptr:x}:{s}", all.get(&ptr).map_or("", |a| &a.2));
        }
    }
}
