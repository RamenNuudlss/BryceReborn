//! recvals <scene.br3> <class> <value>...: offsets in each record of the class holding any of the
//! values as big-endian f64, f32 or u32 (to find a dialog value in a record).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let want: Vec<f64> = a[3..].iter().map(|s| s.parse().unwrap()).collect();
    for o in c.objects().into_iter().filter(|o| o.class == a[2]) {
        let d = &o.data;
        let mut hits = Vec::new();
        for k in 0..d.len().saturating_sub(3) {
            let f32v = f32::from_be_bytes(d[k..k + 4].try_into().unwrap()) as f64;
            let u = u32::from_be_bytes(d[k..k + 4].try_into().unwrap()) as f64;
            let f64v = if k + 8 <= d.len() { f64::from_be_bytes(d[k..k + 8].try_into().unwrap()) } else { f64::NAN };
            for w in &want {
                if (f64v - w).abs() < 1e-6 { hits.push(format!("{k}:f64={w}")); }
                if (f32v - w).abs() < 1e-4 && *w != 0.0 { hits.push(format!("{k}:f32={w}")); }
                if u == *w && *w != 0.0 { hits.push(format!("{k}:u32={w}")); }
            }
        }
        println!("{} len {}: {}", o.class, d.len(), hits.join(" "));
    }
}
