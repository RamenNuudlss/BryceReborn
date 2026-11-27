//! hfconv <scene.br3> <object> px py pz ...: for world points on a terrain (e.g. Bryce's hit points),
//! the terrain-local point and the bilinear grid height under several grid conventions, to find the
//! one where the point lies on the surface (local height − grid height ≈ 0).
use reborn_core::scene::Shape;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let o = imp.scene.objects.iter().find(|o| o.name == a[2]).expect("object");
    let Shape::Terrain(t) = &o.shape else { panic!("not a terrain") };
    let f = &t.field;
    let n = f.res;
    let x = o.xform.as_ref().unwrap();
    let v: Vec<f32> = a[3..].iter().map(|s| s.parse().unwrap()).collect();
    println!("grid {n}");
    let bil = |gx: f32, gz: f32, tr: bool| {
        let (gx, gz) = (gx.clamp(0.0, (n - 1) as f32 - 1e-3), gz.clamp(0.0, (n - 1) as f32 - 1e-3));
        let (x0, z0) = (gx as usize, gz as usize);
        let (ax, az) = (gx - x0 as f32, gz - z0 as f32);
        let h = |i: usize, j: usize| if tr { f.get(j, i) } else { f.get(i, j) };
        (h(x0, z0) * (1.0 - ax) + h(x0 + 1, z0) * ax) * (1.0 - az) + (h(x0, z0 + 1) * (1.0 - ax) + h(x0 + 1, z0 + 1) * ax) * az
    };
    for p in v.chunks(3) {
        let w = glam::Vec3::new(p[0], p[1], p[2]);
        let l = x.to_local * (w - x.origin) + glam::Vec3::splat(0.5); // 0..1 over the box
        let s = (n - 1) as f32;
        let m = n as f32;
        let cands = [
            ("vertex", bil(l.x * s, l.z * s, false)),
            ("vertex-T", bil(l.x * s, l.z * s, true)),
            ("vertex-mx", bil((1.0 - l.x) * s, l.z * s, false)),
            ("vertex-mz", bil(l.x * s, (1.0 - l.z) * s, false)),
            ("vertex-T-mx", bil((1.0 - l.x) * s, l.z * s, true)),
            ("vertex-T-mz", bil(l.x * s, (1.0 - l.z) * s, true)),
            ("cell", bil(l.x * m - 0.5, l.z * m - 0.5, false)),
            ("cell-T", bil(l.x * m - 0.5, l.z * m - 0.5, true)),
            ("n-div", bil(l.x * m, l.z * m, false)),
            ("n-div-T", bil(l.x * m, l.z * m, true)),
        ];
        let s: Vec<String> = cands.iter().map(|(k, h)| format!("{k} {:+.4}", l.y - h)).collect();
        println!("local {l:.4}: {}", s.join("  "));
    }
}
