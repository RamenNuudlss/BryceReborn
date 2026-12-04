//! statefit <Data/file.dat> <capture.ppm> <palette-x> <palette-y> [element...]: for each element
//! (default: all with ixim states), the ixim state index whose image best matches the capture
//! at the element's rect (mean absolute difference), with the runner-up.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).expect("load");
    let ppm = std::fs::read(&a[2]).unwrap();
    let mut it = ppm.split(|&b| b == b'\n');
    let _ = it.next();
    let dims = String::from_utf8_lossy(it.next().unwrap()).to_string();
    let v: Vec<usize> = dims.split(' ').map(|x| x.parse().unwrap()).collect();
    let (w, h) = (v[0], v[1]);
    let px = &ppm[format!("P6\n{dims}\n255\n").len()..];
    let (ox, oy): (i32, i32) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    let only: Vec<&String> = a.iter().skip(5).collect();
    for e in &u.elements {
        if e.states.len() < 2 || (!only.is_empty() && !only.contains(&&e.name)) {
            continue;
        }
        let mut scores: Vec<(f64, usize, &String)> = Vec::new();
        for (k, n) in e.states.iter().enumerate() {
            let Some(img) = u.images.get(n) else { continue };
            let (mut s, mut c) = (0.0, 0.0);
            for y in 0..img.h {
                for x in 0..img.w {
                    let (sx, sy) = (ox + e.rect.left + x as i32, oy + e.rect.top + y as i32);
                    if sx < 0 || sy < 0 || sx as usize >= w || sy as usize >= h {
                        continue;
                    }
                    let p = img.px[y * img.w + x];
                    if p[3] < 255 {
                        continue;
                    }
                    let o = (sy as usize * w + sx as usize) * 3;
                    s += (0..3).map(|i| (p[i] as f64 - px[o + i] as f64).abs()).sum::<f64>();
                    c += 3.0;
                }
            }
            if c > 0.0 {
                scores.push((s / c, k, n));
            }
        }
        scores.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let top: Vec<String> = scores.iter().take(3).map(|(s, k, n)| format!("{k} {n:?} {s:.2}")).collect();
        println!("{:28} {}", e.name, top.join(" | "));
    }
}
