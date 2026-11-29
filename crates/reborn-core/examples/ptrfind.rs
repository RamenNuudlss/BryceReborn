//! ptrfind <file.br3> <class substring>: the runtime pointer of each matching record and every place that
//! 32-bit value (big- or little-endian) occurs in the other records' data.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = reborn_core::br3::Composite::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let objs = c.objects();
    for (i, o) in objs.iter().enumerate().filter(|(_, o)| o.class.contains(a[2].as_str())) {
        println!("record {i} {} '{}' ptr {:#x} len {}", o.class, o.name, o.ptr, o.data.len());
        for (j, r) in objs.iter().enumerate() {
            for k in (0..r.data.len().saturating_sub(3)).step_by(4) {
                let w = [r.data[k], r.data[k + 1], r.data[k + 2], r.data[k + 3]];
                if j != i && (u32::from_be_bytes(w) == o.ptr || u32::from_le_bytes(w) == o.ptr) {
                    println!("   in record {j} {} '{}' at {k}", r.class, r.name);
                }
            }
        }
    }
}
