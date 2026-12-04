//! uiimgs <Data/file.dat>: every ImageIV32ARGB record with its meta block, and every "imge"
//! header with the block that holds it (how an image finds its size).
use reborn_core::br3::Composite;
fn be32(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}
fn main() {
    let a = std::env::args().nth(1).unwrap();
    let c = Composite::parse(std::fs::read(&a).unwrap()).unwrap();
    let raw = c.raw();
    let base = raw.as_ptr() as usize;
    for (cl, _, list) in c.classes() {
        if cl != "ImageIV32ARGB" {
            continue;
        }
        for e in c.block(list).chunks_exact(60) {
            let (ia, ib) = (be32(e, 4), be32(e, 8));
            if ia == 0 && ib == 0 {
                continue;
            }
            let name: String = e[12..44].iter().take_while(|&&b| b != 0).map(|&b| b as char).collect();
            let (m, d) = (c.block(ia), c.block(ib));
            let hex: String = m.iter().take(40).map(|b| format!("{b:02x}")).collect();
            let tail: String = e[44..60].iter().map(|b| format!("{b:02x}")).collect();
            let n = reborn_core::picture::rle2_pixels(d);
            let (mw, mh) = if m.len() >= 24 { (be32(m, 12), be32(m, 20)) } else { (0, 0) };
            println!("rec {:5} {:32} meta {ia} {mw}x{mh}={} data {ib} n {:?} len {} @{:#x} {} {hex} {tail}", be32(e, 0), name, mw * mh, n, d.len(), d.as_ptr() as usize - base, m.len());
        }
    }
    let mut i = 0;
    while let Some(p) = raw[i..].windows(8).position(|w| w == b"imgeiv32") {
        let o = i + p;
        println!("hdr @{o:#x} ch {} w {} rb {} h {}", be32(raw, o + 8), be32(raw, o + 12), be32(raw, o + 16), be32(raw, o + 20));
        i = o + 8;
    }
}
