//! texval <record.bin> x y z ...: a C3dTexture record's evaluator output (value, colour) at raw
//! texture-space points, for comparison with Bryce's own evaluator run on a memory snapshot.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let rec = std::fs::read(&a[1]).unwrap();
    let tex = reborn_core::btexture::Texture::parse(&rec, rec[0] == 1).expect("parse");
    let perm = reborn_core::bnoise::Perm::locate().expect("perm");
    let n: Vec<f64> = a[2..].iter().map(|s| s.parse().unwrap()).collect();
    for p in n.chunks(3) {
        let (val, c) = tex.eval(&perm, [p[0], p[1], p[2]], &reborn_core::btexture::Globals::default());
        println!("{:.6} {:?}", val, c);
        if std::env::var_os("REBORN_TEXCOMPS").is_some() {
            eprintln!("   comps {:?}", tex.comp_values(&perm, [p[0], p[1], p[2]], &reborn_core::btexture::Globals::default()));
        }
    }
}
