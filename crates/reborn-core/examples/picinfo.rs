//! What a picture file reads as: picinfo FILE [out.ppm]
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let d = std::fs::read(&a[0]).unwrap();
    match reborn_core::import::decode_bmp(&d).or_else(|| reborn_core::picfile::decode(&d)) {
        None => println!("{}: not read", a[0]),
        Some(i) => {
            let sum = i.px.iter().flatten().fold(0u64, |s, b| s.wrapping_mul(31).wrapping_add(*b as u64));
            println!("{} {}x{} {sum:016x}", a[0], i.w, i.h);
            if let Some(o) = a.get(1) {
                let mut v = Vec::new();
                i.px.iter().for_each(|p| v.extend_from_slice(p));
                std::fs::write(o, v).unwrap();
            }
        }
    }
}
