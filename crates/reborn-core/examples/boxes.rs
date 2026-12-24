//! boxes <file.br3>: every object's box in the world, from its shape's corners and (meshes) its vertices.
use reborn_core::glam::Vec3;
use reborn_core::scene::Shape;
fn main() {
    for p in std::env::args().skip(1) {
        let imp = reborn_core::br3::import(std::fs::read(&p).unwrap()).unwrap();
        for o in &imp.scene.objects {
            let Some(x) = o.xform else { continue };
            let m = x.to_local.inverse();
            let mut v: Vec<(&str, Vec<Vec3>)> = Vec::new();
            let c = |a: Vec3, b: Vec3| (0..8).map(|k| Vec3::new(if k & 1 == 0 { a.x } else { b.x }, if k & 2 == 0 { a.y } else { b.y }, if k & 4 == 0 { a.z } else { b.z })).collect::<Vec<_>>();
            match &o.shape {
                Shape::Mesh(s) => {
                    v.push(("corners", c(s.bounds().0, s.bounds().1)));
                    v.push(("record", s.rec_bounds.map_or(Vec::new(), |b| c(b.0.into(), b.1.into()))));
                    v.push(("vertices", s.verts.iter().map(|p| Vec3::from(*p)).collect()));
                }
                Shape::Plane { y } => v.push(("plane", c(Vec3::new(-0.5, *y, -0.5), Vec3::new(0.5, *y, 0.5)))),
                _ => v.push(("unit", c(Vec3::splat(-0.5), Vec3::splat(0.5)))),
            }
            for (n, v) in v {
                let w: Vec<Vec3> = v.iter().map(|p| m * *p + x.origin).collect();
                let (a, b) = w.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)));
                println!("{:16} {n:9} {:.4} .. {:.4}", o.name, a, b);
            }
        }
    }
}
