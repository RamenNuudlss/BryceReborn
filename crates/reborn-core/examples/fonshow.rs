// fonshow <file.fon> <text>: list the strikes, then the 13 px strike's rendering of text.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v = reborn_core::winfont::load(std::path::Path::new(&a[1]));
    for s in &v { println!("strike {} px ascent {}", s.pix_height, s.ascent); }
    let Some(s) = v.iter().find(|s| s.pix_height == 13) else { return };
    let (w, h) = (s.width(&a[2]) as usize + 2, 15);
    let mut px = vec![[255u8; 4]; w * h];
    s.draw(&mut px, w, h, 1, 1, &a[2], [0, 0, 0, 255], [0, 0, w as i32, h as i32]);
    for y in 0..h { println!("{}", (0..w).map(|x| if px[y * w + x][0] == 0 { '#' } else { '.' }).collect::<String>()); }
}
