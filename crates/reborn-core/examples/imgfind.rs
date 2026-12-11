// imgfind <file.dat> <col.txt>: find image columns matching a run of RGB rows (tolerance 2), in any image.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let u = reborn_core::ui::UiFile::load(std::path::Path::new(&a[1])).unwrap();
    let want: Vec<[i32; 3]> = std::fs::read_to_string(&a[2]).unwrap().lines().map(|l| { let v: Vec<i32> = l.split_whitespace().map(|t| t.parse().unwrap()).collect(); [v[0], v[1], v[2]] }).collect();
    let mut hits = Vec::new();
    for (name, img) in &u.images {
        for c in 0..img.w {
            for off in -(want.len() as i64)..img.h as i64 {
                let mut n = 0; let mut bad = 0; let mut blue = 0;
                for (k, w) in want.iter().enumerate() {
                    let y = off + k as i64;
                    if y < 0 || y >= img.h as i64 { continue; }
                    let p = img.px[y as usize * img.w + c];
                    if p[3] < 128 { continue; }
                    n += 1;
                    if (0..3).any(|i| (p[i] as i32 - w[i]).abs() > 2) { bad += 1; } else if w[2] - w[1] > 6 { blue += 1; }
                }
                if n >= 8 && bad == 0 { hits.push((blue, n, name.clone(), c, off)); }
            }
        }
    }
    hits.sort();
    for h in hits.iter().rev().take(15) { println!("{:?}", h); }
}
