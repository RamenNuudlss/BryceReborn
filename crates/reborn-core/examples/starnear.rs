//! starnear <scene.br3> w h x y ...: for each sample position (centre convention like tracepx), the stars
//! whose outer cone holds the ray: index, angle to the star, inner and outer radius (radians), dd - ci.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let b = imp.scene.sky.bryce.as_ref().expect("bryce dome");
    let f = reborn_core::stars::StarField::generate(b.stars.0, b.stars.1, b.stars.2);
    let (w, h): (f64, f64) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    for p in a[4..].chunks(2) {
        let (x, y): (f64, f64) = (p[0].parse().unwrap(), p[1].parse().unwrap());
        let (u, v) = ((x + 0.5) / w, (y + 0.5) / h);
        let r = imp.scene.camera.ray64(u * 2.0 - 1.0, 1.0 - v * 2.0, w / h);
        let d = r.d.as_dvec3();
        for (i, s) in f.stars.iter().enumerate() {
            let dd = d.dot(s.d);
            if dd >= s.cos_outer {
                println!("{x} {y}: star {i} angle {:.6e} inner {:.6e} outer {:.6e} dd-ci {:.3e} dir {:.9?}", dd.min(1.0).acos(), s.cos_inner.acos(), s.cos_outer.acos(), dd - s.cos_inner, s.d);
            }
        }
    }
}
