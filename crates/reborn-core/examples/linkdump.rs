//! linkdump <file.br3>...: object lists and track lists: owner pointer, class-list entry, entries.
fn main() {
    let hex = |d: &[u8]| d.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join("");
    for p in std::env::args().skip(1) {
        let w = reborn_core::br3write::Writer::new(std::fs::read(&p).unwrap()).unwrap();
        let inst = w.instances();
        println!("== {p}");
        let name = |p: u32| {
            inst.iter().filter(|(c, _)| !c.contains("List")).flat_map(|(c, v)| v.iter().map(move |i| (c, i))).find(|(_, i)| i.ptr == p).map(|(c, i)| {
                let d = w.block(i.ib);
                format!("{c}:{}", d.get(8..40).map(|n| String::from_utf8_lossy(n).trim_end_matches('\0').to_string()).unwrap_or_default())
            })
        };
        for c in ["C3dRootObjList", "C3dObjList", "C3dObjTrackList"] {
            for i in inst.get(c).into_iter().flatten() {
                let d = w.block(i.ib);
                println!("{c} ib {} ptr {:08x} {:?} head {} entry {}", i.ib, i.ptr, name(i.ptr), hex(&d[..d.len().min(12)]), hex(&w.block(i.list)[i.at..i.at + 60]));
                let size = if c == "C3dObjTrackList" { 24 } else { 16 };
                for e in d.get(12..).unwrap_or(&[]).chunks(size) {
                    let ps: Vec<String> = e.chunks(4).filter_map(|q| q.try_into().ok()).flat_map(|q: [u8; 4]| [u32::from_le_bytes(q), u32::from_be_bytes(q)]).filter_map(|p| name(p)).collect();
                    println!("    {} {ps:?}", hex(e));
                }
            }
        }
    }
}
