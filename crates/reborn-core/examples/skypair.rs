//! skypair <a.br3> <b.br3>: the fields of the sky and sun records that differ, and the track pointers
//! that are set in one of them only.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let read = |p: &str| reborn_core::br3::Composite::parse(std::fs::read(p).unwrap()).unwrap().objects();
    let (x, y) = (read(&a[1]), read(&a[2]));
    for class in ["C3dBaseSky", "C3dSunLight"] {
        let (Some(p), Some(q)) = (x.iter().find(|o| o.class == class), y.iter().find(|o| o.class == class)) else { continue };
        // Byte order by the version word at 264, a small number.
        let r = |d: &'static [u8]| reborn_core::br3::Rec { d, le: d.get(264) != Some(&0) };
        let (p, q) = (r(p.data.clone().leak()), r(q.data.clone().leak()));
        let sky = class == "C3dBaseSky";
        let (words, cols, nums, ptrs): (Vec<usize>, Vec<usize>, Vec<usize>, std::ops::Range<usize>) = if sky {
            (vec![268], vec![280, 292, 368, 380, 392, 404, 424, 444, 464], [272, 320, 328, 336, 416, 436, 456, 476, 484].into_iter().chain((680..872).step_by(8)).collect(), 492..680)
        } else {
            (vec![268, 272], vec![644, 836, 848], vec![656, 664, 860, 868, 876], 480..640)
        };
        println!("{class}");
        for o in words {
            if p.u32(o) != q.u32(o) {
                println!("  {o}: {:08x} -> {:08x}", p.u32(o), q.u32(o));
            }
        }
        for o in cols {
            if p.col(o) != q.col(o) {
                println!("  {o}: colour {:?} -> {:?}", p.col(o).to_array(), q.col(o).to_array());
            }
        }
        for o in nums {
            if p.f64(o) != q.f64(o) {
                println!("  {o}: {:.9} -> {:.9}", p.f64(o), q.f64(o));
            }
        }
        let made: Vec<usize> = ptrs.step_by(4).filter(|&o| (p.u32(o) == 0) != (q.u32(o) == 0)).collect();
        println!("  pointers now set or cleared {made:?}");
    }
}
