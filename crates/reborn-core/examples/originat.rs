//! originat <scene.br3> <object name> t0 t1 n: the object's transform origin when the file is imported at
//! n + 1 times from t0 to t1 (and at the document's saved time first).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[1]).unwrap();
    let show = |t: Option<f64>| {
        let imp = reborn_core::br3::import_at(data.clone(), t).unwrap();
        let o = imp.scene.objects.iter().find(|o| o.name == a[2]).expect("object");
        println!("{t:?} origin {:?}", o.xform.as_ref().map(|x| x.origin));
    };
    show(None);
    let (t0, t1, n): (f64, f64, usize) = (a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    for i in 0..=n {
        show(Some(t0 + (t1 - t0) * i as f64 / n as f64));
    }
}
