//! noise9 lx ly lz: the two noise values mapping mode 8 takes at an object-local point (type 9 at 10 × L and
//! at (10 Ly, 10 Lx, −10 Lz)), for comparison with st0 at 0x560899 / 0x5608f5 (workdata/mode8probe.sh).
fn main() {
    let a: Vec<f64> = std::env::args().skip(1).map(|s| s.parse().unwrap()).collect();
    let pm = reborn_core::bnoise::Perm::shared().expect("Bryce install not found (REBORN_BRYCE)");
    for mode in [2, 0, 1, 3] {
        println!("mode {mode}: r1 {:.6} r2 {:.6}", reborn_core::bnoise::noise(pm, 9, 10.0 * a[0], 10.0 * a[1], 10.0 * a[2], mode), reborn_core::bnoise::noise(pm, 9, 10.0 * a[1], 10.0 * a[0], -10.0 * a[2], mode));
    }
}
