//! starwords <files…>: the sky record's flags and its last words, and the sun's flags.
fn main() {
    for a in std::env::args().skip(1) {
        let Some(c) = std::fs::read(&a).ok().and_then(|b| reborn_core::br3::Composite::parse(b).ok()) else { continue };
        let o = c.objects();
        let r = |c: &str| o.iter().find(|x| x.class == c).map(|x| reborn_core::br3::Rec { d: x.data.clone().leak(), le: x.data.get(264) != Some(&0) });
        let (Some(s), Some(u)) = (r("C3dBaseSky"), r("C3dSunLight")) else { continue };
        let n = a.rsplit(['/', '\\']).next().unwrap();
        println!("{n:28} sky {:08x} {:?} len {} sun {:08x}", s.u32(268), (856..s.d.len() - 3).step_by(4).map(|k| s.u32(k)).collect::<Vec<_>>(), s.d.len(), u.u32(268));
    }
}
