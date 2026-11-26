//! hfenc <file.br3> <name>: re-encode a terrain after nudging its heights; print record length and stored run size.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let imp = reborn_core::br3::import(bytes.clone()).unwrap();
    let c = reborn_core::br3::Composite::parse(bytes).unwrap();
    let o = c.objects().into_iter().find(|o| o.class == "C3dHeightField" && o.name == a[2]).unwrap();
    let obj = imp.scene.objects.iter().find(|x| x.name == a[2]).unwrap();
    let reborn_core::scene::Shape::Terrain(t) = &obj.shape else { panic!() };
    let mut f = (*t.field).clone();
    f.smooth(1);
    let le = reborn_core::br3::record_endian(&o.data).unwrap();
    let rec = reborn_core::br3::heightfield_record(&o.data, le, &f);
    let cs = u32::from_le_bytes([rec[0x2ec], rec[0x2ed], rec[0x2ee], rec[0x2ef]]);
    println!("old len {} new len {} 900+cs {}", o.data.len(), rec.len(), 900 + cs);
}
