//! rawrecs <Data/file.dat> <class>: a UI file's records of one class, as words.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    for (n, d) in reborn_core::ui::raw_records(std::path::Path::new(&a[1]), &a[2]) {
        println!("{n}: {}", d.chunks_exact(4).enumerate().filter(|(i, _)| *i >= 3).map(|(i, c)| format!("{:x}:{}", i * 4, c.iter().map(|b| format!("{b:02x}")).collect::<String>())).filter(|s| !s.ends_with("00000000")).collect::<Vec<_>>().join(" "));
    }
}
