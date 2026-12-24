//! uiimg <file.dat> <image> <out.ppm>: one of a dialog's images over mid grey.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).unwrap();
    let i = &u.images[a[2].as_str()];
    let mut o = format!("P6\n{} {}\n255\n", i.w, i.h).into_bytes();
    let mut alpha = [0usize; 256];
    for p in &i.px {
        alpha[p[3] as usize] += 1;
        o.extend(p[..3].iter().map(|c| ((*c as u32 * p[3] as u32 + 100 * (255 - p[3] as u32)) / 255) as u8));
    }
    println!("alpha {:?}", alpha.iter().enumerate().filter(|(_, n)| **n > 0).collect::<Vec<_>>());
    std::fs::write(&a[3], o).unwrap();
}
