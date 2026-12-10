//! lighttrack <scene.br3> <seconds> <steps>: each light's world position at `steps` + 1 times
//! from 0 to `seconds` (import_at), for comparing with the motion path real Bryce draws.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let secs: f64 = a.get(2).and_then(|v| v.parse().ok()).unwrap_or(10.0);
    let steps: usize = a.get(3).and_then(|v| v.parse().ok()).unwrap_or(40);
    for (i, l) in reborn_core::br3::import(bytes.clone()).unwrap().path_lines.iter().enumerate() {
        for (k, p) in l.points.iter().enumerate() {
            println!("path {i} {k} {:.3?} col {:?} nodes {}", p, l.colour, l.nodes);
        }
    }
    for s in 0..=steps {
        let t = secs * s as f64 / steps as f64;
        let imp = reborn_core::br3::import_at(bytes.clone(), Some(t)).unwrap();
        let p: Vec<String> = imp.scene.lights.iter().map(|l| format!("{} {:.3?}", l.name, l.position)).collect();
        println!("t {t:.3} cam {:.3?} | {}", imp.scene.camera.position, p.join(" | "));
    }
}
