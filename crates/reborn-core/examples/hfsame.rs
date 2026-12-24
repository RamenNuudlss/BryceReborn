//! hfsame <a.br3> <b.br3>: the terrains of two files, in order: sides, cuts, heights that differ,
//! differing words of the head (of one byte order).
fn main() {
    use reborn_core::scene::Shape;
    let a: Vec<String> = std::env::args().skip(1).collect();
    let recs = |p: &str| {
        let c = reborn_core::br3::Composite::parse(std::fs::read(p).unwrap()).unwrap();
        c.objects().into_iter().filter(|o| o.class == "C3dHeightField").map(|o| (o.name.clone(), o.data.clone())).collect::<Vec<_>>()
    };
    let maps = |p: &str| {
        let i = reborn_core::br3::import(std::fs::read(p).unwrap()).unwrap();
        i.scene.objects.into_iter().filter_map(|o| if let Shape::Terrain(t) = &o.shape { Some((o.name.clone(), t.field.clone(), t.clip)) } else { None }).collect::<Vec<_>>()
    };
    let (ra, rb, ma, mb) = (recs(&a[0]), recs(&a[1]), maps(&a[0]), maps(&a[1]));
    println!("{} and {} terrains", ma.len(), mb.len());
    for (k, ((n, x, c), (_, y, d))) in ma.iter().zip(&mb).enumerate() {
        let mut s = format!("{n}: {} and {}", x.res, y.res);
        if c != d {
            s += &format!(", cut {c:?} and {d:?}");
        }
        if x.res == y.res {
            let d: Vec<i32> = x.h.iter().zip(&y.h).map(|(p, q)| ((p - q) * 65535.0).round().abs() as i32).filter(|&d| d > 0).collect();
            s += &format!(", {} heights differ, most {}", d.len(), d.iter().max().unwrap_or(&0));
        }
        if let (Some(p), Some(q)) = (ra.get(k), rb.get(k)) {
            // Both read as little-endian; a record of the other order is turned word by word.
            let le = |r: &[u8]| if r[0x114..0x118] == *b"base" { r[..900].chunks(4).flat_map(|w| [w[3], w[2], w[1], w[0]]).collect::<Vec<u8>>() } else { r[..900].to_vec() };
            let (p, q) = (le(&p.1), le(&q.1));
            let w: Vec<String> = (0x120..900).step_by(4).filter(|&o| p[o..o + 4] != q[o..o + 4]).map(|o| format!("{o:x}")).collect();
            s += &format!(", head {}", w.join(" "));
        }
        println!("{s}");
    }
}
