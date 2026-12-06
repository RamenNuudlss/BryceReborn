//! cloudprev <scene.br3> <capture.png> <scale>...: renders "low cloud texture" and "high cloud
//! texture" (Stratus box: the high texture; Cumulus: the low one) as 92 x 92 colour thumbnails (reborn_core::labthumbs::thumbnails_scaled) and compares
//! them with the Environmental Attributes Cloud Cover previews in a real capture (dialog at
//! 455,336; Stratus box 38,77, Cumulus 240,77). Prints the mean abs difference per scale.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let perm = reborn_core::bnoise::Perm::locate().expect("set REBORN_BRYCE");
    let img = image_load(&a[2]);
    for (name, bx) in [("high cloud texture", 38usize), ("low cloud texture", 240)] {
        let Some(o) = c.objects().into_iter().find(|o| o.class == "C3dTexture" && o.name == name) else { println!("{name}: none"); continue };
        let Some(t) = reborn_core::btexture::Texture::parse(&o.data, o.data[0] == 1) else { continue };
        for s in &a[3..] {
            let sc: f64 = s.parse().unwrap();
            for inset in [0usize] {
                let n = 92 - 2 * inset;
                let [th, _, _] = reborn_core::labthumbs::thumbnails_scaled(&t, &perm, n, sc);
                let mut sum = 0.0;
                for y in 0..n {
                    for x in 0..n {
                        let cp = img.2[(336 + 77 + inset + y) * img.0 + 455 + bx + inset + x];
                        let p = th[y * n + x];
                        sum += (0..3).map(|i| (cp[i] as f64 - p[i] as f64).abs()).sum::<f64>() / 3.0;
                    }
                }
                println!("{name} scale {sc} inset {inset}: diff {:.2}  ours[0] {:?} cap[0] {:?}", sum / (n * n) as f64, th[0], img.2[(336 + 77 + inset) * img.0 + 455 + bx + inset]);
            }
        }
    }
}

fn image_load(path: &str) -> (usize, usize, Vec<[u8; 3]>) {
    let mut dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut rd = dec.read_info().unwrap();
    let mut buf = vec![0; rd.output_buffer_size().unwrap()];
    let info = rd.next_frame(&mut buf).unwrap();
    let ch = info.color_type.samples();
    let (w, h) = (info.width as usize, info.height as usize);
    let px = (0..w * h).map(|i| { let o = (i / w) * info.line_size + (i % w) * ch; [buf[o], buf[o + 1], buf[o + 2]] }).collect();
    (w, h, px)
}
