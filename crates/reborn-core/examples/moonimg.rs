//! moonimg <Bryce folder> <out.png prefix>: the images of Data/moonimage.dat (read from the user's install).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = std::fs::read(std::path::Path::new(&a[1]).join("Data").join("moonimage.dat")).unwrap();
    let c = reborn_core::br3::Composite::parse(d.clone()).unwrap();
    println!("headers {:?}", reborn_core::picture::image_headers(&d));
    for (i, o) in c.objects().iter().enumerate() {
        println!("{i} class {} name '{}' len {} rle2 pixels {:?}", o.class, o.name, o.data.len(), reborn_core::picture::rle2_pixels(&o.data));
        if let Some(im) = reborn_core::picture::decode_rle2(&o.data, 256, 256) {
            let mut buf = Vec::with_capacity(256 * 256 * 3);
            for p in &im.px { buf.extend_from_slice(&p[..3]); }
            let path = format!("{}{}.ppm", a[2], i);
            let mut f = format!("P6\n256 256\n255\n").into_bytes();
            f.extend(buf);
            std::fs::write(&path, f).unwrap();
            println!("   wrote {path} first px {:?} centre {:?}", im.px[0], im.px[128 * 256 + 128]);
        }
    }
}
