//! hfdiff <a.br3> <b.br3>: compare height-field records by name (length, first differing header words).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let load = |p: &str| reborn_core::br3::Composite::parse(std::fs::read(p).unwrap()).unwrap();
    let (ca, cb) = (load(&a[1]), load(&a[2]));
    let hf = |c: &reborn_core::br3::Composite| c.objects().into_iter().filter(|o| o.class == "C3dHeightField").map(|o| (o.name.clone(), o.data.clone())).collect::<Vec<_>>();
    let (ha, hb) = (hf(&ca), hf(&cb));
    for (n, d) in &hb {
        println!("{n}: len {}", d.len());
    }
    let blanket = &ha.iter().find(|(n, _)| n == "Blanket").unwrap().1;
    for (n, d) in hb.iter().filter(|(n, _)| n.starts_with("Blanket")) {
        let diffs: Vec<usize> = (0..900.min(d.len()).min(blanket.len())).step_by(4).filter(|&o| d[o..o + 4] != blanket[o..o + 4]).collect();
        let grid_same = d.len() == blanket.len() && d[900..] == blanket[900..];
        println!("{n} vs original Blanket: header words differing at {:x?}  grid same {}", diffs, grid_same);
    }
}
