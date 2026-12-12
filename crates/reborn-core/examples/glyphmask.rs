//! glyphmask <system.dat> <font> <size> <x> <baseline> <chars>: for each char, our Axiom-style mask
//! (255 = no ink) of it drawn alone by OutlineFont::draw_axiom at (x, baseline) in a 48 x 40 buffer:
//! a line "char <c>" then 40 rows of 48 numbers. For comparison with real/glyphmask.sh masks.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = reborn_core::font::OutlineFont::load(std::path::Path::new(&a[1]), &a[2]).expect("font");
    let (size, x, base): (f32, f32, f32) = (a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    let (w, h) = (48usize, 40usize);
    // Invert BlastColor on white with black at alpha 255: out = 255 + (-255 * w >> 16), w = 65535 - 258 m.
    let out_of = |m: i64| (255 + ((-255 * (65535 - 258 * m)) >> 16)) as u8;
    let inv: Vec<u8> = (0..256).map(|v| (0..256i64).find(|&m| out_of(m) == v as u8).unwrap_or(255) as u8).collect();
    for c in a[6].chars() {
        let mut px = vec![[255u8, 255, 255, 255]; w * h];
        f.draw_axiom(&mut px, w, h, x, base, &c.to_string(), size, 0xff00_0000, [i32::MIN, i32::MIN, i32::MAX, i32::MAX]);
        println!("char {}", c as u32);
        for y in 0..h {
            println!("{}", (0..w).map(|xx| inv[px[y * w + xx][0] as usize].to_string()).collect::<Vec<_>>().join(" "));
        }
    }
}
