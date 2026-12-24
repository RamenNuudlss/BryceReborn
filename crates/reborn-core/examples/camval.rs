//! camval <a.br3> <b.br3> [camera]: the values in which each camera's record differs, whatever
//! each file's byte order is; words as f32 and, at multiples of 8, as f64.
fn cams(p: &str) -> Vec<(String, Vec<u8>)> {
    let c = reborn_core::br3::Composite::parse(std::fs::read(p).unwrap()).unwrap();
    c.objects()
        .into_iter()
        .filter(|o| o.class == "C3dBaseCamera")
        .map(|o| {
            // The first word is 1: written the other way round, the record is turned.
            let d = if o.data[0] == 1 { o.data.chunks_exact(4).enumerate().flat_map(|(k, w)| if (2..10).contains(&k) { [w[0], w[1], w[2], w[3]] } else { [w[3], w[2], w[1], w[0]] }).collect() } else { o.data };
            (o.name, d)
        })
        .collect()
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    for ((n, x), (_, y)) in cams(&a[1]).into_iter().zip(cams(&a[2])) {
        if a.get(3).is_some_and(|w| *w != n) {
            continue;
        }
        println!("== {n}");
        let f = |d: &[u8], k: usize| f32::from_be_bytes(d[k..k + 4].try_into().unwrap());
        // Doubles written the other way round come out with their halves swapped.
        let g = |d: &[u8], k: usize| (f64::from_be_bytes(d[k..k + 8].try_into().unwrap()), f64::from_be_bytes([&d[k + 4..k + 8], &d[k..k + 4]].concat().try_into().unwrap()));
        for k in (40..x.len().min(y.len()) - 8).step_by(4) {
            if x[k..k + 4] != y[k..k + 4] {
                println!("{k:4x}: {:02x?} {:02x?} f32 {:.5} {:.5} f64 {:.6?} {:.6?}", &x[k..k + 4], &y[k..k + 4], f(&x, k), f(&y, k), g(&x, k), g(&y, k));
            }
        }
    }
}
