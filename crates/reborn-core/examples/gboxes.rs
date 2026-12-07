//! gboxes <scene.br3>: world boxes (8-corner AABB) of every object and group box, for comparing with Bryce's 0x56f680 boxes.
use reborn_core::glam::Vec3;
fn main() {
    let p = std::env::args().nth(1).expect("scene");
    let imp = reborn_core::br3::import(std::fs::read(&p).unwrap()).unwrap();
    let sc = &imp.scene;
    let aabb = |o: &reborn_core::scene::Object, lo0: Vec3, hi0: Vec3| {
        let x = o.xform.as_ref().unwrap();
        let (m, t) = (x.to_local.inverse(), x.origin);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for c in 0..8 {
            let q = m * Vec3::new(if c & 1 == 0 { lo0.x } else { hi0.x }, if c & 2 == 0 { lo0.y } else { hi0.y }, if c & 4 == 0 { lo0.z } else { hi0.z }) + t;
            lo = lo.min(q);
            hi = hi.max(q);
        }
        (lo, hi)
    };
    for o in &sc.objects {
        if let (Some(_), Some((a, b))) = (&o.xform, reborn_core::wire::local_bounds(&o.shape)) {
            let (lo, hi) = aabb(o, a, b);
            let (lu, hu) = aabb(o, Vec3::splat(-0.5), Vec3::splat(0.5));
            println!("obj {:24} tight {:.3?} {:.3?} unit {:.3?} {:.3?}", o.name, lo, hi, lu, hu);
        }
    }
    for o in sc.wire_only.iter().rev().take(sc.group_boxes) {
        let (lo, hi) = aabb(o, Vec3::splat(-0.5), Vec3::splat(0.5));
        println!("grp {:24} {:.3?} {:.3?}", o.name, lo, hi);
    }
}
