//! trackdiff <a.br3> <b.br3> [class prefix]: records of the same class and name, in order, whose bytes
//! differ, with the count of differing bytes and the first few offsets.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pre = a.get(3).cloned().unwrap_or_default();
    let ca = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let cb = reborn_core::br3::Composite::parse(std::fs::read(&a[2]).unwrap()).unwrap();
    let (oa, ob) = (ca.objects(), cb.objects());
    let fa: Vec<_> = oa.iter().filter(|o| o.class.starts_with(&pre)).collect();
    let fb: Vec<_> = ob.iter().filter(|o| o.class.starts_with(&pre)).collect();
    println!("{} vs {} records", fa.len(), fb.len());
    for (x, y) in fa.iter().zip(fb.iter()) {
        let n = x.data.len().min(y.data.len());
        let d: Vec<usize> = (0..n).filter(|&i| x.data[i] != y.data[i]).collect();
        if !d.is_empty() || x.data.len() != y.data.len() {
            println!("{} {:?} / {} {:?}: len {} {} differ {} at {:?}", x.class, x.name, y.class, y.name, x.data.len(), y.data.len(), d.len(), &d[..d.len().min(12)]);
        }
    }
}
