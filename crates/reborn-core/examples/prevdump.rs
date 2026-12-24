//! The preview pictures of a preset file, as they are stored: FILE OUTDIR [WxH, default 96x96].
#[allow(non_snake_case)]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (W, H) = a.get(3).map_or((96, 96), |s| s.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap())).unwrap());
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let mut n = 0;
    for o in c.objects() {
        if let Some(p) = reborn_core::picture::decode_rle2(&o.data, W, H) {
            let mut b = format!("P6\n{} {}\n255\n", p.w, p.h).into_bytes();
            p.px.iter().for_each(|q| b.extend(&q[..3]));
            std::fs::write(format!("{}/p{n}.ppm", a[2]), b).unwrap();
            println!("{n} {} ptr {:x}", o.class, o.ptr);
            n += 1;
        }
    }
}
