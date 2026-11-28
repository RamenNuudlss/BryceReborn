//! recdiff <file.br3> <name a> <name b> [bytes]: 32-bit words that differ between the first bytes of two records.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let objs = c.objects();
    let x = objs.iter().find(|o| o.name == a[2]).expect("a");
    let y = objs.iter().find(|o| o.name == a[3]).expect("b");
    let n: usize = a.get(4).and_then(|v| v.parse().ok()).unwrap_or(1200).min(x.data.len()).min(y.data.len());
    println!("{} {} len {} | {} {} len {}", x.class, x.name, x.data.len(), y.class, y.name, y.data.len());
    for i in (0..n - 3).step_by(4) {
        if x.data[i..i + 4] != y.data[i..i + 4] {
            println!("{i:5} ({i:#05x}): {:02x?} | {:02x?}", &x.data[i..i + 4], &y.data[i..i + 4]);
        }
    }
}
