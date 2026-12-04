//! uiimg <Data/file.dat> <out-dir> [substring]: write the file's interface images (those whose
//! name contains the substring) as PPM over white, named after the image, and list their sizes.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).expect("load");
    let filt = a.get(3).cloned().unwrap_or_default();
    let mut names: Vec<&String> = u.images.keys().filter(|n| n.contains(&filt)).collect();
    names.sort();
    for n in names {
        let img = &u.images[n];
        println!("{n:40} {}x{}", img.w, img.h);
        let mut out = format!("P6\n{} {}\n255\n", img.w, img.h).into_bytes();
        for p in &img.px {
            // px is [R, G, B, A]; composite over white for viewing.
            let al = if std::env::var_os("RGB").is_some() { 255 } else { p[3] as u32 };
            for c in &p[..3] {
                out.push(((*c as u32 * al + 255 * (255 - al)) / 255) as u8);
            }
        }
        let f = n.replace(['/', '\\', ' '], "_");
        std::fs::write(format!("{}/{f}.ppm", a[2]), out).unwrap();
    }
}
