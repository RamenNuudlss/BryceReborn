//! recxf <scene.br3>: each object's raw placement doubles (record 0x11c m1, 0x164 t1, 0x17c m2,
//! 0x1c4 t2, rows as stored), to compare with in-memory objects dumped by gdb (+0x14c).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).expect("parse");
    for (i, o) in c.objects().into_iter().enumerate() {
        let d = &o.data;
        if d.len() < 0x1dc {
            continue;
        }
        let f = |k: usize| {
            let mut b = [0u8; 8];
            b.copy_from_slice(&d[k..k + 8]);
            f64::from_be_bytes(b)
        };
        let row = |k: usize, n: usize| (0..n).map(|j| format!("{:.5}", f(k + 8 * j))).collect::<Vec<_>>().join(" ");
        let w = |k: usize| u32::from_be_bytes([d[k], d[k + 1], d[k + 2], d[k + 3]]);
        println!("{i} {} {} family {} colour {:06x} flags {:08x} bool {:08x}", o.class, o.name, w(0x1dc), w(0x1e0), w(0x10c), w(0x110));
        println!("  m1 [{}] [{}] [{}] t1 [{}]", row(0x11c, 3), row(0x134, 3), row(0x14c, 3), row(0x164, 3));
        println!("  m2 [{}] [{}] [{}] t2 [{}]", row(0x17c, 3), row(0x194, 3), row(0x1ac, 3), row(0x1c4, 3));
    }
}
