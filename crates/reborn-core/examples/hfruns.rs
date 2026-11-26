//! hfruns <file.br3> <name>: header words 0x2e0..0x2f0 and the RLE runs (count, value) of a height field.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects().into_iter().filter(|o| o.class == "C3dHeightField" && o.name == a[2]) {
        let d = &o.data;
        println!("{} len {} hdr {:02x?}", o.name, d.len(), &d[0x2e0..0x2f0]);
        let runs: Vec<(u16, u16)> = d[900..].chunks_exact(4).map(|r| (u16::from_be_bytes([r[0], r[1]]), u16::from_be_bytes([r[2], r[3]]))).collect();
        let total: usize = runs.iter().map(|r| r.0 as usize).sum();
        println!("{} runs, total count {}", runs.len(), total);
        for (k, r) in runs.iter().enumerate().take(12) { print!("{k}:{:?} ", r); }
        println!();
        for (k, r) in runs.iter().enumerate().skip(runs.len().saturating_sub(4)) { print!("{k}:{:?} ", r); }
        println!();
    }
}
