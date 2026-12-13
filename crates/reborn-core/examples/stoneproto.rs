//! Check the port of the original's stone (docs/re-notes/stone.md, `mesh::bryce_stone_of`) against
//! a stone saved by the original as the first object of a session: `stoneproto <saved.br3>`
//! tries each base type and segment count from the C library's generator at its start and
//! prints how the vertices and faces compare.
use reborn_core::{bnoise, mesh};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = std::fs::read(&a[1]).unwrap();
    let name = a.get(2).map_or("Stone 1", |s| s.as_str()).as_bytes();
    let r = d.windows(name.len()).position(|w| w == name).unwrap() - 8;
    let u = |o: usize| u32::from_le_bytes(d[r + o..r + o + 4].try_into().unwrap()) as usize;
    let f = |o: usize| f64::from_le_bytes(d[r + o..r + o + 8].try_into().unwrap());
    let (nv, nn, nf) = (u(0x284), u(0x288), u(0x28c));
    let saved: Vec<[f64; 3]> = (0..nv).map(|i| [f(0x35c + 24 * i), f(0x35c + 24 * i + 8), f(0x35c + 24 * i + 16)]).collect();
    let fo = 0x35c + 24 * (nv + nn);
    let faces: Vec<[u32; 3]> = (0..nf).map(|k| [u(fo + 76 * k) as u32, u(fo + 76 * k + 4) as u32, u(fo + 76 * k + 8) as u32]).collect();
    println!("saved: {nv} vertices, {nn} normals, {nf} faces, t2 {:?}", [f(0x1c4), f(0x1cc), f(0x1d4)]);
    let pm = bnoise::Perm::shared().expect("Bryce 3D.exe (REBORN_BRYCE)");
    let skip: u32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    for ty in [0u32, 1] {
        for seg in [12, 16, 24, 32] {
            let mut s = 1u32;
            let mut rand = || {
                s = s.wrapping_mul(214013).wrapping_add(2531011);
                (s >> 16) & 0x7fff
            };
            for _ in 0..skip {
                rand();
            }
            let Some((m, _, at)) = mesh::bryce_stone_of(ty, seg, &mut rand, pm) else {
                println!("type {ty} seg {seg}: not ported");
                continue;
            };
            let same_v = m.verts64.len() == nv && m.verts64.iter().zip(&saved).filter(|(p, q)| p.to_array() == **q).count() == nv;
            let worst = m.verts64.iter().zip(&saved).map(|(p, q)| (0..3).map(|k| (p.to_array()[k] - q[k]).abs()).fold(0.0, f64::max)).fold(0.0, f64::max);
            let same_f = m.tris.len() == nf && m.tris.iter().zip(&faces).all(|(t, q)| t.v == *q);
            let sn: Vec<[f64; 3]> = (0..nn).map(|i| [f(0x35c + 24 * (nv + i)), f(0x35c + 24 * (nv + i) + 8), f(0x35c + 24 * (nv + i) + 16)]).collect();
            let nworst = m.normals.iter().zip(&sn).map(|(p, q)| (0..3).map(|k| (p.to_array()[k] as f64 - q[k]).abs()).fold(0.0, f64::max)).fold(0.0, f64::max);
            let same_n = m.normals.len() == nn && nworst < 1e-6 && m.tris.len() == nf && (0..nf).all(|k| (0..3).all(|c| m.tris[k].n[c] as usize == u(fo + 76 * k + 12 + 4 * c)));
            println!("type {ty} seg {seg}: {} vertices {} faces; vertices equal {same_v} (worst {worst:.3e}), faces equal {same_f}, {} normals equal {same_n} (worst {nworst:.2e}), place {at:?}", m.verts64.len(), m.tris.len(), m.normals.len());
        }
    }
}
