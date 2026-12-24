//! camdiff <a.br3> <b.br3>: the words in which each camera's record differs.
fn cams(p: &str) -> Vec<(String, Vec<u8>)> {
    let c = reborn_core::br3::Composite::parse(std::fs::read(p).unwrap()).unwrap();
    c.objects().into_iter().filter(|o| o.class == "C3dBaseCamera").map(|o| (o.name, o.data)).collect()
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    for ((n, x), (_, y)) in cams(&a[1]).into_iter().zip(cams(&a[2])) {
        let d: Vec<String> = (0..x.len().min(y.len()) / 4).map(|k| 4 * k).filter(|&k| x[k..k + 4] != y[k..k + 4]).map(|k| format!("{k:x}: {:02x?} {:02x?}", &x[k..k + 4], &y[k..k + 4])).collect();
        println!("{n} {} {} {d:?}", x.len(), y.len());
    }
}
