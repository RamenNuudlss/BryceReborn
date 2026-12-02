//! bumpat <scene.br3> <object name> px py pz nx ny nz ...: our bumped normal for that object's
//! material at world points with the given geometric normals, and the implied bump vector
//! (n - n') per unit amount, for comparison with Bryce's 0x5617e2 probe.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let o = match a[2].strip_prefix('#') {
        Some(k) => &imp.scene.objects[k.parse::<usize>().unwrap()],
        None => imp.scene.objects.iter().find(|o| o.name == a[2]).expect("object"),
    };
    let v: Vec<f32> = a[3..].iter().map(|s| s.parse().unwrap()).collect();
    let amt = o.material.bump.as_ref().map_or(0.0, |b| b.amount);
    println!("amount {amt}");
    for q in v.chunks(6) {
        let p = glam::Vec3::new(q[0], q[1], q[2]);
        let n = glam::Vec3::new(q[3], q[4], q[5]);
        let nb = o.material.bumped_normal(p, n);
        println!("p {p:.4} n' {nb:.5} dot {:.5} colour {:.4} ambient {:?}", nb.dot(n), o.material.color_at(p, n), o.material.ambient_at(p, n));
        println!("   refl {:?} diffval {:?} ambval {:?}", reborn_core::material::Material::value_at(&o.material.refl_val, p, n), reborn_core::material::Material::value_at(&o.material.diff_val, p, n), reborn_core::material::Material::value_at(&o.material.amb_val, p, n));
        if let reborn_core::material::Texture::Bryce { tex, perm, space, .. } = &o.material.texture {
            let tp = space.apply(p);
            println!("   texture point {tp:?} component values {:?} ncomp {} blend {:?} mapping mode {}", tex.comp_values(perm, tp, &reborn_core::material::globals(n, tp)), tex.ncomp, tex.blend, tex.mapping.mode); println!("      mapping {:?}", tex.mapping);
            for c in &tex.comps[..tex.ncomp] {
                println!("      comp flags {:#x} ntype {} mode {} oct {} acc {} turb {} t_type {} filter {:?} colour mode {} m {:?}", c.flags, c.ntype, c.mode, c.octaves, c.acc, c.turb, c.t_type, c.filter, c.colour.mode, c.m);
            }
        }
        if let reborn_core::material::Texture::Picture { space, .. } = &o.material.texture {
            println!("   picture uvw {:?}", space.apply(p));
        }
        if let Some((a, b, c)) = &o.material.colour_mix {
            let (va, ca) = a.eval(p, n);
            let (vb, cb) = b.eval(p, n);
            let (vc, _) = c.eval(p, n);
            println!("   mix A {ca:.4} (v {va:.5}) B {cb:.4} (v {vb:.5}) vC {vc:.5}");
        }
        // Our own hit along the camera ray through p.
        let c = imp.scene.camera.position;
        let ray = reborn_core::scene::Ray { o: c, d: (p - c).normalize() };
        if let Some(h) = imp.scene.intersect(&ray) {
            println!("   ours: cam {c:.4} t {:.5} (bryce {:.5}) hit {:.5} n {:.5} obj {}", h.t, (p - c).length(), ray.o + ray.d * h.t, h.n, imp.scene.objects[h.obj].name);
        }
    }
}
