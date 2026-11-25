//! bigblocks <file.br3>: the largest blocks with their ids and first bytes (looking for the
//! document's stored preview picture).
fn main() {
    let a: String = std::env::args().nth(1).unwrap();
    let c = hoodoo_core::br3::Composite::parse(std::fs::read(&a).unwrap()).unwrap();
    let objs: std::collections::HashMap<u32, String> = c.objects().into_iter().map(|o| (o.id, format!("{} {}", o.class, o.name))).collect();
    let mut v: Vec<(usize, u32)> = (1..20000u32).filter_map(|id| c.block_range(id).map(|(_, n)| (n, id))).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    for (n, id) in v.into_iter().take(15) {
        let d = c.block(id);
        let head: String = d.iter().take(24).map(|b| format!("{b:02x}")).collect();
        println!("{id:6} {n:8} {:<30} {head}", objs.get(&id).cloned().unwrap_or_default());
    }
}
