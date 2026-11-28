//! recdiff2 <a.br3> <b.br3> <name> [bytes]: 32-bit words that differ between the same-named record of two files.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let ca = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let cb = reborn_core::br3::Composite::parse(std::fs::read(&a[2]).unwrap()).unwrap();
    let (oa, ob) = (ca.objects(), cb.objects());
    let x = oa.iter().find(|o| o.name.eq_ignore_ascii_case(&a[3])).expect("a");
    let y = ob.iter().find(|o| o.name.eq_ignore_ascii_case(&a[3])).expect("b");
    let n: usize = a.get(4).and_then(|v| v.parse().ok()).unwrap_or(1200).min(x.data.len()).min(y.data.len());
    println!("{} {} len {} | {} {} len {}", x.class, x.name, x.data.len(), y.class, y.name, y.data.len());
    for i in (0..n.saturating_sub(3)).step_by(4) {
        if x.data[i..i + 4] != y.data[i..i + 4] {
            println!("{i:5} ({i:#05x}): {:02x?} | {:02x?}", &x.data[i..i + 4], &y.data[i..i + 4]);
        }
    }
}
