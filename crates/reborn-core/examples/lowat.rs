//! lowat <scene.br3> ox oy oz dx dy dz ...: our low cloud layer arguments and texture value.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let cl = imp.scene.sky.exact_clouds.as_ref().expect("clouds");
    println!("level {} freq {} wind {:?} cover {} amp {} oct {:?}", cl.level, cl.freq, cl.wind, cl.cover, cl.amp, cl.oct);
    let v: Vec<f64> = a[2..].iter().map(|s| s.parse().unwrap()).collect();
    for q in v.chunks(6) {
        let sc = cl.freq * 0.00256;
        let h = cl.level;
        let t = (h - q[1]) / q[4];
        let x = (t * q[3] + q[0] + cl.wind.0) * sc;
        let z = (t * q[5] + q[2] + cl.wind.1) * sc;
        let tex = cl.low.as_ref().expect("low texture");
        let (val, _) = tex.eval(&cl.perm, [x + 360.3, z + 360.3, h], &reborn_core::btexture::Globals::default());
        println!("args {:.4} {:.4} {:.4} v {:.5}", x + 360.3, z + 360.3, h, val);
    }
}
