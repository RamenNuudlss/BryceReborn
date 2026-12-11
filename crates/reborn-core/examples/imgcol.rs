// imgcol <file.dat> <image name> <col>: print an image's pixels (RGBA) down one column.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).unwrap();
    let img = u.images.get(&a[2]).expect("no image");
    let c: i64 = a[3].parse().unwrap();
    let c = if c < 0 { img.w as i64 + c } else { c } as usize;
    println!("{} {}x{} col {}", a[2], img.w, img.h, c);
    for y in 0..img.h {
        println!("{y} {:?}", img.px[y * img.w + c]);
    }
}
