//! imgdump <Data/file.dat> <image>: the image's size and opaque mean; with ROWS set, its pixels
//! as rows of "r,a" (ROWS=full: "r,g,b,a").
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).expect("load");
    for n in &a[2..] {
        let i = u.images.get(n).expect("image");
        let mean = (0..3).map(|c| i.px.iter().filter(|p| p[3] > 200).map(|p| p[c] as u32).sum::<u32>() / i.px.iter().filter(|p| p[3] > 200).count().max(1) as u32).collect::<Vec<_>>();
        println!("{n} {}x{} opaque mean {mean:?}", i.w, i.h);
        if std::env::var_os("ROWS").is_some() {
            for y in 0..i.h {
                println!("{}", (0..i.w).map(|x| { let p = i.px[y * i.w + x]; if std::env::var("ROWS").is_ok_and(|v| v == "full") { format!("{},{},{},{}", p[0], p[1], p[2], p[3]) } else { format!("{:3},{:3}", p[0], p[3]) } }).collect::<Vec<_>>().join(" "));
            }
        }
    }
}
