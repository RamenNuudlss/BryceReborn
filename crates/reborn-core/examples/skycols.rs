//! skycols <file.br3>: every plausible RGB triple (three f32 in 0..1) in the sky record, by offset.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects().into_iter().filter(|o| o.class == "C3dBaseSky") {
        for le in [false, true] {
            let r = reborn_core::br3::Rec { d: &o.data, le };
            let mut s = String::new();
            for p in (0..o.data.len() - 12).step_by(4) {
                let c = r.col(p);
                if c.is_finite() && c.min_element() >= 0.0 && c.max_element() <= 1.0 && c.max_element() > 0.01 && p < 0x300 {
                    s += &format!("{p}:{:.2},{:.2},{:.2} ", c.x, c.y, c.z);
                }
            }
            println!("le={le}: {s}");
        }
    }
}
