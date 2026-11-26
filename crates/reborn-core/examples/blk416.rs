//! blk416 <file.br3>: every 416-byte block's first 16 words (document settings candidates).
fn main() {
    let a = std::env::args().nth(1).unwrap();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a).unwrap()).unwrap();
    for id in 1..20000u32 {
        let Some((_, n)) = c.block_range(id) else { continue };
        if n != 416 {
            continue;
        }
        let d = c.block(id);
        let w: Vec<String> = (0..16).map(|i| format!("{:x}", u32::from_be_bytes([d[4 * i], d[4 * i + 1], d[4 * i + 2], d[4 * i + 3]]))).collect();
        println!("{id}: {}", w.join(" "));
    }
}
