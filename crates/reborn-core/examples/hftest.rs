//! hftest <in.br3> <name> <out.br3> <mode>: rewrite one terrain record for Bryce load tests.
//! mode "values": change heights in place (same run count, same size); "grow": append 16 zero bytes.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let c = reborn_core::br3::Composite::parse(bytes.clone()).unwrap();
    let o = c.objects().into_iter().find(|o| o.class == "C3dHeightField" && o.name == a[2]).unwrap();
    let mut w = reborn_core::br3write::Writer::new(bytes).unwrap();
    let mut rec = w.block(o.id).to_vec();
    match a[4].as_str() {
        "values" => {
            for k in (900..rec.len() - 4).step_by(4) {
                let v = u16::from_be_bytes([rec[k + 2], rec[k + 3]]);
                if v > 1000 { rec[k + 2..k + 4].copy_from_slice(&(v / 2).to_be_bytes()); }
            }
        }
        "grow" => rec.extend_from_slice(&[0u8; 16]),
        _ => panic!("mode"),
    }
    w.put_block(o.id, &rec);
    std::fs::write(&a[3], w.serialize()).unwrap();
}
