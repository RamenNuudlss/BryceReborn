//! randfit <scene.br3> <w> <h> <kmin> <kmax> x,y,r,g,b ...: for statue-like documents (sample mode 5), the
//! numbers of rand() calls before the Render to Disk (multiples of 32 from kmin to kmax) under which the
//! listed pixels come out as in the reference picture; filters pixel by pixel and prints the survivors.
use rayon::prelude::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let (w, h): (usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let (kmin, kmax): (u64, u64) = (a[4].parse().unwrap(), a[5].parse().unwrap());
    let mut cand: Vec<u64> = (kmin / 32..=kmax / 32).map(|j| j * 32).collect();
    for p in &a[6..] {
        let v: Vec<usize> = p.split(',').map(|t| t.parse().unwrap()).collect();
        let (x, y) = (v[0], v[1]);
        let want = [v[2] as u8, v[3] as u8, v[4] as u8];
        cand = cand.into_par_iter().filter(|&k| imp.scene.jitter_pixel_at(w, h, x, y, k) == want).collect();
        println!("pixel {x},{y} want {want:?}: {} candidates left{}", cand.len(), if cand.len() <= 12 { format!(" {cand:?}") } else { String::new() });
        if cand.is_empty() {
            break;
        }
    }
}
