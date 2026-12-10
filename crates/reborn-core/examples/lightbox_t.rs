//! lightbox_t <scene.br3> <t0> <t1> <steps>: the first light's selection box (wire::light_box) at
//! each time, for matching the box real Bryce draws (real/rasst, boxw.sh).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let t0: f64 = a[2].parse().unwrap();
    let t1: f64 = a[3].parse().unwrap();
    let n: usize = a[4].parse().unwrap();
    for s in 0..=n {
        let t = t0 + (t1 - t0) * s as f64 / n.max(1) as f64;
        let imp = reborn_core::br3::import_at(bytes.clone(), Some(t)).unwrap();
        let b = reborn_core::wire::light_box(&imp.scene.lights[0]);
        println!("t {t:.4} {:.5} {:.5} {:.5} {:.5} {:.5} {:.5}", b[0].x, b[0].y, b[0].z, b[7].x, b[7].y, b[7].z);
    }
}
