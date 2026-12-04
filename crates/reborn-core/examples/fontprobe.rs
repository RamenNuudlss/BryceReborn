//! fontprobe <system.dat> <capture.ppm> <x0> <y0> <text> [size] [smin smax] [w h]:
//! fit the pen position and baseline (and, given smin..smax, the size) of palette text against a
//! capture with a white background, printing the best summed error. (x0, y0) is the guessed pen
//! and baseline; the compared box is w x h (default 80 x 16) with the baseline 11 px down.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = reborn_core::font::OutlineFont::load(std::path::Path::new(&a[1]), "helvetica bold").expect("font");
    println!("bounds {:?}", f.bounds);
    let ppm = std::fs::read(&a[2]).unwrap();
    // P6 w h 255
    let mut it = ppm.split(|&b| b == b'\n');
    let _ = it.next();
    let dims = String::from_utf8_lossy(it.next().unwrap()).to_string();
    let (w, _h): (usize, usize) = { let v: Vec<usize> = dims.split(' ').map(|x| x.parse().unwrap()).collect(); (v[0], v[1]) };
    let hdr = format!("P6\n{dims}\n255\n").len();
    let px = &ppm[hdr..];
    let (x0, y0): (i32, i32) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    let text = &a[5];
    let size: f32 = a.get(6).map_or(12.0, |s| s.parse().unwrap());
    let (smin, smax): (f32, f32) = match (a.get(7), a.get(8)) {
        (Some(p), Some(q)) => (p.parse().unwrap(), q.parse().unwrap()),
        _ => (size, size),
    };
    let (bw, bh): (usize, usize) = match (a.get(9), a.get(10)) {
        (Some(p), Some(q)) => (p.parse().unwrap(), q.parse().unwrap()),
        _ => (80, 16),
    };
    let up = (bh as i32 * 11) / 16;
    let mut best = (f64::MAX, 0.0, 0.0, size);
    let mut s = smin;
    while s <= smax + 1e-3 {
        for dx in -16..=16 {
            for dy in -8..=8 {
                let (pen, base) = (dx as f32 / 8.0, dy as f32 / 8.0);
                let mut buf = vec![[255u8, 255, 255, 255]; bw * bh];
                f.draw(&mut buf, bw, bh, 2.0 + pen, up as f32 + base, text, s, 0xff676767);
                let mut e = 0.0;
                for y in 0..bh {
                    for x in 0..bw {
                        let (sx, sy) = (x0 - 2 + x as i32, y0 - up + y as i32);
                        let o = (sy as usize * w + sx as usize) * 3;
                        e += (buf[y * bw + x][0] as f64 - px[o] as f64).abs();
                    }
                }
                if e < best.0 {
                    best = (e, pen, base, s);
                }
            }
        }
        s += 0.125;
    }
    println!("best error {:.0} at pen {:+.3} baseline {:+.3} size {:.3} (relative to x0, y0)", best.0, best.1, best.2, best.3);
}
