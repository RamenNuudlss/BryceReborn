//! recdump <file.br3> <class> [name]: a record as f64 / u32 words with offsets.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = hoodoo_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects().iter().filter(|o| o.class == a[2] && a.get(3).is_none_or(|n| &o.name == n)) {
        let le = hoodoo_core::br3::record_endian(&o.data).unwrap_or(false);
        println!("{} {} le={le} len {}", o.class, o.name, o.data.len());
        for p in (0..o.data.len().saturating_sub(7)).step_by(8) {
            let b: [u8; 8] = o.data[p..p + 8].try_into().unwrap();
            let f = if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) };
            let w = |q: usize| { let b: [u8; 4] = o.data[q..q + 4].try_into().unwrap(); if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } };
            println!("{p:#06x} {:>14.5} {:08x} {:08x}", if f.is_finite() && f.abs() < 1e6 { f } else { f64::NAN }, w(p), w(p + 4));
        }
    }
}
