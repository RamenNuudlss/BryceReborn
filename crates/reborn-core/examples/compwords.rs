//! compwords <scene.br3> <texture name>: each component's first 0x60 bytes as i32 / f32 words
//! (record byte order), to read the noise descriptors the Deep Texture Editor shows.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let o = c.objects().into_iter().find(|o| o.class == "C3dTexture" && o.name == a[2]).expect("texture");
    let le = o.data[0] == 1;
    let w = |p: usize| {
        let b = [o.data[p], o.data[p + 1], o.data[p + 2], o.data[p + 3]];
        if le { i32::from_le_bytes(b) } else { i32::from_be_bytes(b) }
    };
    if let Some(t) = reborn_core::btexture::Texture::parse(&o.data, le) {
        for (k, c) in t.comps.iter().take(t.ncomp).enumerate() {
            let d = reborn_core::btexture::noise_matrix(c.np);
            let e = d.iter().zip(c.m.iter()).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            let dt = reborn_core::btexture::phase_matrix(c.tp);
            let et = dt.iter().zip(c.t.iter()).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            println!("comp {k}: np {:?} max |m - matrix(np)| {e:.2e}; tp {:?} max {et:.2e} t {:?} turb {}; params(m) {:?}", c.np, c.tp, c.t, c.turb, reborn_core::btexture::noise_params(c.m));
        }
    }
    for (k, base) in [0x1f8 + 0x50, 0x1f8 + 0x160, 0x1f8 + 0x270].into_iter().enumerate() {
        println!("comp {k}:");
        for off in (0..0x60).step_by(4) {
            let v = w(base + off);
            println!("  +{off:#04x} {v:12} {:14.4}", f32::from_bits(v as u32));
        }
    }
}
