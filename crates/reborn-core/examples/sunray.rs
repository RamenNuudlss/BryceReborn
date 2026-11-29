//! sunray <scene.br3> <w> <h> x y: the primary hit of pixel (x, y), then what the scene's intersect returns for
//! rays from that point toward the sun, started 0, 1e-4, 1e-3 and 1e-2 along the hit normal.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let f = |i: usize| a[i].parse::<f32>().unwrap();
    let r = imp.scene.camera.ray((f(4) + 0.5) / f(2) * 2.0 - 1.0, 1.0 - (f(5) + 0.5) / f(3) * 2.0, f(2) / f(3));
    let Some(h) = imp.scene.intersect(&r) else { println!("miss"); return };
    let p = r.o + r.d * h.t;
    let l = imp.scene.sky.sun_dir;
    println!("hit obj {} t {:.6} p {:.6} n {:.4} front {:?} geo {:?} sun {:.5} n.l {:.4}", h.obj, h.t, p, h.n, h.front, h.geo, l, h.n.dot(l));
    for e in [0.0f32, 1e-4, 1e-3, 1e-2] {
        let mut o = p + h.n * e;
        let mut line = format!("  start +{e}:");
        for _ in 0..5 {
            match imp.scene.intersect(&reborn_core::scene::Ray { o, d: l }) {
                Some(s) => {
                    line += &format!(" [obj {} t {:.5} n.l {:.3} front {:?}]", s.obj, s.t, s.n.dot(l), s.front);
                    o = o + l * (s.t + 1e-4);
                }
                None => { line += " none"; break; }
            }
        }
        println!("{line}");
    }
}
