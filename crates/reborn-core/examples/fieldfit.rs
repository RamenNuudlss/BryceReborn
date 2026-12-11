// fieldfit <system.dat> <font> <text> <target.txt>: render text with the Axiom rasterizer at sizes
// 6..14 (step 0.25) and sub-pixel offsets, print the best matches against a grey target (rows of
// numbers, 255 = paper, black text on white).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = reborn_core::font::OutlineFont::load(std::path::Path::new(&a[1]), &a[2]).expect("font");
    let tgt: Vec<Vec<i32>> = std::fs::read_to_string(&a[4]).unwrap().lines().map(|l| l.split_whitespace().map(|t| t.parse().unwrap()).collect()).collect();
    let (th, tw) = (tgt.len(), tgt[0].len());
    let mut best: Vec<(i64, f32, f32, f32)> = Vec::new();
    let mut size = 6.0f32;
    while size <= 14.0 {
        for sx in 0..8 {
            for sy in 0..8 {
                let (w, h) = (tw + 20, th + 20);
                let mut px = vec![[255u8, 255, 255, 255]; w * h];
                let x = 4.0 + sx as f32 / 8.0;
                let base = 4.0 + th as f32 + sy as f32 / 8.0;
                f.draw_axiom(&mut px, w, h, x, base, &a[3], size, 0xff00_0000, [0, 0, w as i32, h as i32]);
                // best integer shift
                for dy in 0..20 { for dx in 0..20 {
                    let mut e = 0i64;
                    for y in 0..th { for xx in 0..tw {
                        let v = px[(y + dy) * w + xx + dx][0] as i64; e += (v - tgt[y][xx] as i64).abs();
                    }}
                    best.push((e, size, x, base));
                    let _ = (dx, dy);
                }}
            }
        }
        size += 0.25;
    }
    best.sort_by_key(|b| b.0);
    for b in best.iter().take(8) { println!("{:?}", b); }
}
