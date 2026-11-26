//! voltex <file.br3> <object index> x y z ...: the object's volume density texture value at raw
//! texture-space points (before the object placement), for comparison with Bryce's evaluator.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let i: usize = a[2].parse().unwrap();
    let o = &imp.scene.objects[i];
    let v = o.material.volume.as_ref().expect("no volume");
    let (tex, perm, _) = v.density_tex.as_ref().expect("no density texture");
    if std::env::var_os("DUMP").is_some() { eprintln!("{:#?}", tex.comps.iter().map(|c| (c.ntype, c.mode, c.octaves, c.acc, c.filter)).collect::<Vec<_>>()); eprintln!("ncomp {} gfilter {:?} outputs {} blend {:?} ops {:?}", tex.ncomp, tex.gfilter, tex.outputs, tex.blend, tex.ops); }
    let mut t2 = (**tex).clone();
    if let Ok(k) = std::env::var("FK") { t2.comps[0].filter.kind = k.parse().unwrap(); }
    let tex = &std::sync::Arc::new(t2);
    let n: Vec<f64> = a[3..].iter().map(|s| s.parse().unwrap()).collect();
    for p in n.chunks(3) {
        let (val, c) = tex.eval(perm, [p[0], p[1], p[2]], &reborn_core::btexture::Globals::default());
        println!("{:.6} {:?}", val, c);
    }
}
