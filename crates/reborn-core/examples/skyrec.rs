//! skyrec <file.br3> <offset>...: f32 triples at the given offsets of the scene's sky record(s).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    for o in c.objects() {
        if !o.class.contains("Sky") || o.data.len() < 0x400 { continue; }
        let d = &o.data;
        let le = u32::from_le_bytes([d[268], d[269], d[270], d[271]]) < 0x0100_0000 && u32::from_be_bytes([d[268], d[269], d[270], d[271]]) > 0x00ff_ffff;
        for s in &a[2..] {
            let k: usize = s.parse().unwrap();
            let f = |i: usize| { let b = [d[i], d[i + 1], d[i + 2], d[i + 3]]; if le { f32::from_le_bytes(b) } else { f32::from_be_bytes(b) } };
            println!("{} {} +{k}: {:.4} {:.4} {:.4}  {:02x?}", o.class, o.name, f(k), f(k + 4), f(k + 8), &d[k..k + 12]);
        }
    }
}
