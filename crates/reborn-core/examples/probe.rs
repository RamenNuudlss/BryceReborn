//! probe <file.br3> <sx 0..1> <sy 0..1>: what the primary ray at that image point hits, and the shading inputs there.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let (sx, sy): (f32, f32) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let sc = &imp.scene;
    let ray = sc.camera.ray(sx, sy, 4.0 / 3.0);
    match sc.intersect(&ray) {
        None => println!("sky"),
        Some(h) => {
            let o = &sc.objects[h.obj];
            let p = ray.o + ray.d * h.t;
            println!("hit #{} '{}' t {:.2} at {:.2?} n {:.2?} csg {:?}", h.obj, o.name, h.t, p, h.n, o.csg.map(|(g, r)| (g, r as u8)));
            println!("colour {:.2?}  sun·n {:.2}", o.material.color_at(p, h.n), h.n.dot(sc.sky.sun_dir));
            let sray = reborn_core::scene::Ray { o: p + h.n * 1e-3, d: sc.sky.sun_dir };
            match sc.intersect(&sray) { Some(s) => println!("shadowed by #{} '{}' at t {:.2}", s.obj, sc.objects[s.obj].name, s.t), None => println!("sunlit") }
            println!("rendered {:.2?}", sc.trace(&ray, 0, 4));
        }
    }
}
