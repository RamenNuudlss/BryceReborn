//! noisetest <type> <mode> x y z ...: Reborn's noise type at points (for checking against Bryce).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let perm = reborn_core::bnoise::Perm::locate().expect("perm");
    let t: u32 = a[1].parse().unwrap();
    let m: i32 = a[2].parse().unwrap();
    let n: Vec<f64> = a[3..].iter().map(|s| s.parse().unwrap()).collect();
    for p in n.chunks(3) {
        println!("{:.9}", reborn_core::bnoise::noise(&perm, t, p[0], p[1], p[2], m));
    }
}
