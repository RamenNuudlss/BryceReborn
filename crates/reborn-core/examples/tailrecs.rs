//! tailrecs <scene.br3> <n> <outdir>: the last n object records, in record order, as
//! <k>_<class>.bin (k counted from the end, 0 = last), with a line each.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).expect("parse");
    let n: usize = a[2].parse().unwrap();
    let objs = c.objects();
    for (k, o) in objs.iter().rev().take(n).enumerate() {
        std::fs::write(format!("{}/{k}_{}.bin", a[3], o.class), &o.data).unwrap();
        println!("{k} {} {:?} {} ptr {:#x}", o.class, o.name, o.data.len(), o.ptr);
    }
}
