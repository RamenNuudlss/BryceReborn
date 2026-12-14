//! recbytes <a.br3> <b.br3> <class>: the first record of that class in each file, the runs of
//! differing bytes with both sides in hex.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let rec = |f: &str| reborn_core::br3::Composite::parse(std::fs::read(f).unwrap()).unwrap().objects().into_iter().find(|o| o.class == a[3]).unwrap().data;
    let (x, y) = (rec(&a[1]), rec(&a[2]));
    let mut i = 0;
    while i < x.len().min(y.len()) {
        if x[i] != y[i] {
            let s = i / 4 * 4;
            let mut e = s;
            while e < x.len().min(y.len()) && x[e..(e + 4).min(x.len())] != y[e..(e + 4).min(y.len())] {
                e += 4;
            }
            println!("{s:4}..{e:4}  {:02x?}\n            {:02x?}", &x[s..e.min(s + 32)], &y[s..e.min(s + 32)]);
            i = e;
        } else {
            i += 1;
        }
    }
}
