//! uiwords FILE.dat ELEMENT...: every word of these elements' "elem" records that is not nothing.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    for (name, d) in reborn_core::ui::element_records(std::path::Path::new(&a[1])).unwrap() {
        if a[2..].iter().any(|n| *n == name) {
            let v: Vec<String> = d.chunks_exact(4).enumerate().filter_map(|(i, w)| {
                let u = u32::from_be_bytes(w.try_into().unwrap());
                let f = f32::from_bits(u);
                (u != 0).then(|| if (0.001..100000.0).contains(&f.abs()) { format!("{:x}:{f}", i * 4) } else { format!("{:x}:{u:x}", i * 4) })
            }).collect();
            println!("{name} ({}): {}", d.len(), v.join(" "));
        }
    }
}
