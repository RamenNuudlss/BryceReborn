//! skydump <scene.br3> [from to]: the C3dBaseSky record's doubles (both byte orders) over a range.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let (from, to): (usize, usize) = (a.get(2).and_then(|s| s.parse().ok()).unwrap_or(264), a.get(3).and_then(|s| s.parse().ok()).unwrap_or(368));
    for o in c.objects().into_iter().filter(|o| o.class == "C3dBaseSky") {
        let d = &o.data;
        for k in (from..to).step_by(4) {
            let b: [u8; 8] = d[k..k + 8].try_into().unwrap();
            let w: [u8; 4] = d[k..k + 4].try_into().unwrap();
            println!("{k}: f64 le {:<12.5} be {:<12.5} f32 le {:<10.4} be {:<10.4} u32 {:08x}", f64::from_le_bytes(b), f64::from_be_bytes(b), f32::from_le_bytes(w), f32::from_be_bytes(w), u32::from_be_bytes(w));
        }
    }
}
