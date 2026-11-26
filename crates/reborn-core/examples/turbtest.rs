//! turbtest <record.bin> <comp> x y z ...: a texture component's turbulence displacement.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let rec = std::fs::read(&a[1]).unwrap();
    let tex = reborn_core::btexture::Texture::parse(&rec, rec[0] == 1).expect("parse");
    let perm = reborn_core::bnoise::Perm::locate().expect("perm");
    let c = &tex.comps[a[2].parse::<usize>().unwrap()];
    let n: Vec<f64> = a[3..].iter().map(|s| s.parse().unwrap()).collect();
    for p in n.chunks(3) {
        let mut q = [p[0], p[1], p[2]];
        reborn_core::btexture::turbulence(&mut q, c, &perm);
        println!("{:.15} {:.15} {:.15}", q[0], q[1], q[2]);
    }
}
