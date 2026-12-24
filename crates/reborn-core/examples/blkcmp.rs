//! blkcmp <a.br3> <block> <b.br3> <block>: 32-bit words that differ between two blocks (decimal ids).
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let w = |p: &str| reborn_core::br3write::Writer::new(std::fs::read(p).unwrap()).unwrap();
    let (x, y) = (w(&a[0]), w(&a[2]));
    let (p, q) = (x.block(a[1].parse().unwrap()).to_vec(), y.block(a[3].parse().unwrap()).to_vec());
    println!("sizes {} {}", p.len(), q.len());
    let mut n = 0;
    for k in (0..p.len().min(q.len()) / 4 * 4).step_by(4) {
        if p[k..k + 4] != q[k..k + 4] {
            n += 1;
            if n <= 60 {
                println!("{k:#x}: {:02x?} {:02x?}", &p[k..k + 4], &q[k..k + 4]);
            }
        }
    }
    println!("{n} words differ");
}
