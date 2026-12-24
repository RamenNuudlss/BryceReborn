//! Per material channel of the given files: the selector and which slots are filled, counted;
//! and whether a record written out from `MatRec` reads back the same.
use std::collections::BTreeMap;
fn main() {
    let mut n: BTreeMap<String, usize> = BTreeMap::new();
    for f in std::env::args().skip(1) {
        let Ok(imp) = reborn_core::br3::import(std::fs::read(&f).unwrap()) else { continue };
        for o in &imp.scene.objects {
            let Some(r) = &o.material.rec else {
                *n.entry("without a record".into()).or_default() += 1;
                continue;
            };
            for (c, ch) in r.ch.iter().enumerate() {
                let s: String = ch.tex.iter().map(|t| match t { None => '-', Some(reborn_core::matrec::Tex::Proc(_)) => 't', _ => 'p' }).collect();
                if ch.sel != 0 || s != "---" {
                    *n.entry(format!("{} sel {:08x} {s} flag40 {}", if c < 5 { "colour" } else { "value" }, ch.sel, r.flags & 0x40 != 0)).or_default() += 1;
                }
            }
            let b = r.material().rec.unwrap();
            assert!(b.ch.iter().zip(&r.ch).all(|(a, b)| a.same_textures(b)), "{f} {}", o.name);
        }
    }
    for (k, v) in n {
        println!("{v:6} {k}");
    }
}
