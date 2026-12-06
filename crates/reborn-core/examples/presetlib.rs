//! presetlib <preset file> [out dir]: each preset's descriptor name and its preview picture
//! ("skyprevcimage" / "*prev*" rle2 records) with its pixel count; with an out dir, writes each
//! preview as PPM at the size given by REBORN_PREV=WxH.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let size: Option<(usize, usize)> = std::env::var("REBORN_PREV").ok().and_then(|v| v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))));
    let mut k = 0;
    for o in c.objects() {
        if o.class == "CPresetDescr" {
            let end = o.data.iter().position(|&b| b == 0).unwrap_or(0);
            println!("descr {:?} name {:?}", String::from_utf8_lossy(&o.data[..end]), o.name);
        }
        if o.class.contains("prev") {
            let n = reborn_core::picture::rle2_pixels(&o.data);
            println!("  {} len {} pixels {:?}", o.class, o.data.len(), n);
            if let (Some(dir), Some((w, h))) = (a.get(2), size) {
                if let Some(im) = reborn_core::picture::decode_rle2(&o.data, w, h) {
                    let mut out = format!("P6\n{} {}\n255\n", im.w, im.h).into_bytes();
                    for p in &im.px {
                        out.extend_from_slice(&p[..3]);
                    }
                    std::fs::write(format!("{dir}/prev{k}.ppm"), out).unwrap();
                }
                k += 1;
            }
        }
    }
}
