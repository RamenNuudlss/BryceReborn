//! patchf64 <in.br3> <out.br3> <class> <hex offset> <value> [name]: set one u32 field in matching records.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let c = reborn_core::br3::Composite::parse(bytes.clone()).unwrap();
    let mut w = reborn_core::br3write::Writer::new(bytes).unwrap();
    let off = usize::from_str_radix(&a[4], 16).unwrap();
    let v: u32 = u32::from_str_radix(a[5].trim_start_matches("0x"), 16).unwrap();
    for o in c.objects().into_iter().filter(|o| o.class == a[3] && a.get(6).is_none_or(|n| &o.name == n)) {
        let le = reborn_core::br3::record_endian(&o.data).unwrap_or(false);
        let mut rec = w.block(o.id).to_vec();
        rec[off..off + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        w.put_block(o.id, &rec);
        eprintln!("patched {} '{}'", o.class, o.name);
    }
    std::fs::write(&a[2], w.serialize()).unwrap();
}
