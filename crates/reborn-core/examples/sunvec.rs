//! sunvec <scene.br3>...: the sky record's flags (268) and the sun record's direction at 860
//! (f64 triple, both byte orders).
fn main() {
    for f in std::env::args().skip(1) {
        let c = reborn_core::br3::Composite::parse(std::fs::read(&f).unwrap()).unwrap();
        for o in c.objects().into_iter().filter(|o| o.class == "C3dBaseSky") {
            println!("sky flags 268 {:08x}", u32::from_be_bytes(o.data[268..272].try_into().unwrap()));
        }
        for o in c.objects().into_iter().filter(|o| o.class == "C3dSunLight") {
            let d = &o.data;
            let g = |k: usize, be: bool| { let b: [u8; 8] = d[k..k + 8].try_into().unwrap(); if be { f64::from_be_bytes(b) } else { f64::from_le_bytes(b) } };
            let be: Vec<f64> = (0..3).map(|i| g(860 + 8 * i, true)).collect();
            let le: Vec<f64> = (0..3).map(|i| g(860 + 8 * i, false)).collect();
            println!("{:20} be {be:.3?} le {le:.3?}", std::path::Path::new(&f).file_stem().unwrap().to_string_lossy());
        }
    }
}
