//! npcheck <scene.br3>...: for every C3dTexture, the largest difference between each component's
//! file matrices and the ones built from its stored direction and frequency.
fn main() {
    let (mut worst_m, mut worst_t, mut n) = (0f64, 0f64, 0);
    for f in std::env::args().skip(1) {
        let Ok(b) = std::fs::read(&f) else { continue };
        let Ok(c) = reborn_core::br3::Composite::parse(b) else { continue };
        for o in c.objects().into_iter().filter(|o| o.class == "C3dTexture") {
            let Some(t) = reborn_core::btexture::Texture::parse(&o.data, o.data[0] == 1) else { continue };
            for (k, cp) in t.comps.iter().take(t.ncomp).enumerate() {
                let rel = |a: [f64; 9], b: [f64; 9]| {
                    let s = b.iter().map(|v| v.abs()).fold(1e-9, f64::max);
                    a.iter().zip(b.iter()).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max) / s
                };
                let em = rel(reborn_core::btexture::noise_matrix(cp.np), cp.m);
                let et = rel(reborn_core::btexture::phase_matrix(cp.tp), cp.t);
                n += 1;
                if em > 1e-6 || et > 1e-6 {
                    println!("{f} {} comp {k}: np {:?} rel {em:.1e} tp {:?} rel {et:.1e}", o.name, cp.np, cp.tp);
                }
                worst_m = worst_m.max(em);
                worst_t = worst_t.max(et);
            }
        }
    }
    println!("{n} components; worst relative difference: noise {worst_m:.2e}, phase {worst_t:.2e}");
}
