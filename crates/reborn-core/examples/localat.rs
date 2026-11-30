//! localat <scene.br3> <object name or #index> x y z ...: the object's local coordinates of world points
//! (f64 from the f32 transform), and for a cone the residual sqrt(x^2 + z^2) - 0.5 (0.5 - y).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let o = match a[2].strip_prefix('#') {
        Some(k) => &imp.scene.objects[k.parse::<usize>().unwrap()],
        None => imp.scene.objects.iter().find(|o| o.name == a[2]).expect("object"),
    };
    let x = o.xform.as_ref().expect("xform");
    println!("origin {:?} to_local {:?}", x.origin, x.to_local);
    let v: Vec<f64> = a[3..].iter().map(|s| s.parse().unwrap()).collect();
    for q in v.chunks(3) {
        let p = glam::DVec3::new(q[0], q[1], q[2]);
        let l = x.to_local.as_dmat3() * (p - x.origin.as_dvec3());
        println!("local {l:.7} cone residual {:.7}", (l.x * l.x + l.z * l.z).sqrt() - 0.5 * (0.5 - l.y));
    }
}
