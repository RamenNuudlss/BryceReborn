//! findbytes <file.br3> <hex bytes>: every record whose data contains the byte pattern, with the offset.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let pat: Vec<u8> = (0..a[2].len()).step_by(2).map(|i| u8::from_str_radix(&a[2][i..i + 2], 16).unwrap()).collect();
    for o in c.objects() {
        let d = &o.data;
        for i in 0..d.len().saturating_sub(pat.len()) {
            if d[i..i + pat.len()] == pat[..] {
                println!("{} '{}' len {} at {} ({:#x})", o.class, o.name, d.len(), i, i);
            }
        }
    }
}
