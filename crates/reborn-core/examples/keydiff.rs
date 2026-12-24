//! keydiff <a.br3> <b.br3>: for each object, light and group, by class and name: the five
//! tracks' keys (time and value) and the record's second pose where the two files differ.
use std::collections::BTreeMap;
type Keys = Vec<(f64, Vec<f64>)>;
type Rec = (Vec<f64>, [Keys; 5]);
fn read(p: &str) -> BTreeMap<(String, String, usize), Rec> {
    let w = reborn_core::br3write::Writer::new(std::fs::read(p).unwrap()).unwrap();
    let inst = w.instances();
    let tracks: std::collections::HashMap<u32, u32> = inst.iter().filter(|(c, _)| c.starts_with("Obj_e")).flat_map(|(_, v)| v.iter().map(|i| (i.ptr, i.ib))).collect();
    let mut out = BTreeMap::new();
    for (c, v) in inst.iter().filter(|(c, _)| c.starts_with("C3d") && !["List", "Camera", "Material", "Texture", "Sky"].iter().any(|x| c.contains(x))) {
        for i in v {
            let d = w.block(i.ib);
            if d.len() < 0x200 {
                continue;
            }
            let name = String::from_utf8_lossy(&d[8..40]).split('\0').next().unwrap_or("").to_string();
            let le = if c == "C3dGroupType" { reborn_core::br3::record_le(c, d) } else { reborn_core::br3::record_endian(d) != Some(false) };
            let f = |d: &[u8], o: usize, le: bool| { let b: [u8; 8] = d[o..o + 8].try_into().unwrap(); if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) } };
            let mut ks: [Keys; 5] = Default::default();
            for k in 0..5 {
                let b: [u8; 4] = d[0x1ec + 4 * k..0x1f0 + 4 * k].try_into().unwrap();
                let q = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
                let Some(t) = tracks.get(&q).map(|b| w.block(*b)) else { continue };
                let Some((offs, n, tle)) = reborn_core::br3::track_key_offsets(t) else { continue };
                ks[k] = offs.iter().map(|&o| (f(t, o - 44, tle), (0..(n / 8).min(if k == 1 { 4 } else { 3 })).map(|j| f(t, o + 8 * j, tle)).collect())).collect();
            }
            let m2 = (0..12).map(|k| f(d, 0x17c + 8 * k, le)).collect();
            let n = (0..).find(|n| !out.contains_key(&(c.to_string(), name.clone(), *n))).unwrap();
            out.insert((c.to_string(), name, n), (m2, ks));
        }
    }
    out
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (x, y) = (read(&a[0]), read(&a[1]));
    let near = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 2e-6 * (1.0 + a.abs()));
    for k in x.keys().filter(|k| !y.contains_key(k)) {
        println!("- {} {} #{}", k.0, k.1, k.2);
    }
    for (k, (m, t)) in &y {
        let Some((m0, t0)) = x.get(k) else {
            println!("+ {} {} #{}: at {:.4?} times {:?}", k.0, k.1, k.2, &m[9..], t.iter().map(|t| t.iter().map(|k| k.0).collect::<Vec<_>>()).collect::<Vec<_>>());
            continue;
        };
        let mut s = Vec::new();
        if !near(m0, m) {
            s.push(format!("  record {:.4?}\n      -> {:.4?}", m0, m));
        }
        for j in 0..5 {
            if t0[j].len() != t[j].len() || t0[j].iter().zip(&t[j]).any(|(a, b)| a.0 != b.0 || !near(&a.1, &b.1)) {
                let show = |t: &Keys| t.iter().map(|(t, v)| format!("{t}:{v:.4?}")).collect::<Vec<_>>().join(" ");
                s.push(format!("  {} {}\n      -> {}", ["pos", "turn", "size", "shear", "origin"][j], show(&t0[j]), show(&t[j])));
            }
        }
        if !s.is_empty() {
            println!("{} {} #{}\n{}", k.0, k.1, k.2, s.join("\n"));
        }
    }
}
