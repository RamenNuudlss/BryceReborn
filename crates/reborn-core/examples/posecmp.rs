//! posecmp <file.br3> <original's save at another time.br3> [out.br3]: the fields the tracks drive,
//! as the original saved them there and as `br3::pose_records` makes them from the first file.
use reborn_core::br3;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (src, real) = (std::fs::read(&a[1]).unwrap(), std::fs::read(&a[2]).unwrap());
    let cb = br3::Composite::parse(real.clone()).unwrap();
    let t = cb.anim_settings().unwrap()[2] as f64;
    println!("time {t}");
    let ours = br3::pose_records(src.clone(), t, |_| true);
    if let Some(p) = a.get(3) {
        std::fs::write(p, &ours).unwrap();
    }
    let (o, x, y) = (br3::Composite::parse(src).unwrap().objects(), br3::Composite::parse(ours).unwrap().objects(), cb.objects());
    let d = |v: &br3::RawObject, at: usize| -> Option<f64> {
        let b: [u8; 8] = v.data.get(at..at + 8)?.try_into().ok()?;
        Some(if br3::record_le(&v.class, &v.data) { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) })
    };
    let s = |v: &br3::RawObject, at: usize| -> Option<f64> {
        let b: [u8; 4] = v.data.get(at..at + 4)?.try_into().ok()?;
        Some(if br3::record_le(&v.class, &v.data) { f32::from_le_bytes(b) } else { f32::from_be_bytes(b) } as f64)
    };
    let mut seen = std::collections::HashMap::<(String, String), usize>::new();
    for v in y.iter().filter(|v| v.class.starts_with("C3d") && !v.class.contains("List")) {
        let key = (v.class.clone(), v.name.clone());
        let n = *seen.entry(key.clone()).and_modify(|n| *n += 1).or_insert(0);
        let find = |l: &Vec<br3::RawObject>| l.iter().filter(|q| q.class == key.0 && q.name == key.1).nth(n).cloned();
        let (Some(o), Some(x)) = (find(&o), find(&x)) else { continue };
        let doubles: Vec<usize> = match &*v.class {
            "C3dBaseSky" => vec![272, 320, 328, 336, 416, 436, 456, 476, 484],
            "C3dBaseMaterial" | "C3dTexture" => vec![],
            "C3dSunLight" => vec![860, 868, 876],
            c => (0x11c..0x1dc).step_by(8).chain(if c.ends_with("Light") { vec![656] } else { vec![] }).chain(if c == "C3dBaseCamera" { vec![0x284, 0x28c, 0x2cc, 0x2d4, 0x2ec, 0x2f4, 0x2fc, 0x304] } else { vec![] }).collect(),
        };
        let singles: Vec<usize> = match &*v.class {
            "C3dBaseSky" => (280..304).chain(368..416).chain(424..436).chain(444..456).chain(464..476).step_by(4).collect(),
            "C3dSunLight" => (644..656).chain(848..860).step_by(4).collect(),
            "C3dBaseMaterial" => (0..5).flat_map(|k| (0..3).map(move |j| 272 + 56 * k + 28 + 4 * j)).chain((0..8).map(|k| 552 + 40 * k + 28)).chain((872..900).step_by(4)).collect(),
            c if c.ends_with("Light") => (644..656).step_by(4).collect(),
            _ => vec![],
        };
        let mut show = |at: usize, f: &dyn Fn(&br3::RawObject, usize) -> Option<f64>| {
            if let (Some(p), Some(q), Some(r)) = (f(&o, at), f(&x, at), f(v, at)) {
                let far = |a: f64, b: f64| (a - b).abs() > 1e-4 * (1.0 + a.abs()) && a.is_finite() && b.is_finite();
                if far(q, r) || far(p, r) {
                    println!("{} {:?} {at:#x}: file {p:.5} original {r:.5} ours {q:.5}{}", v.class, v.name, if far(q, r) { "   <<<" } else { "" });
                }
            }
        };
        doubles.iter().for_each(|&k| show(k, &d));
        singles.iter().for_each(|&k| show(k, &s));
    }
}
