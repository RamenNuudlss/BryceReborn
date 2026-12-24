//! ordertest <file> <object index> [<other index> …]: renders the scene, then again with each of
//! these objects in turn moved to the end of the list, and counts the pixels that differ.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[0]).unwrap()).unwrap();
    let sc = imp.scene.for_render().into_owned();
    let set = reborn_core::render::RenderSettings { width: 480, height: 360, aa: 1, max_depth: reborn_core::render::bryce_max_depth() };
    let base = sc.render(&set);
    for k in a[1..].iter().filter_map(|x| x.parse::<usize>().ok()) {
        let mut s = sc.clone();
        let o = s.objects.remove(k);
        println!("moving {k} {}", o.name);
        s.objects.push(o);
        let to = |i: usize| if i == k { s.objects.len() - 1 } else if i > k { i - 1 } else { i };
        s.light_volumes = s.light_volumes.iter().map(|&i| to(i)).collect();
        s.light_slots = s.light_slots.iter().map(|&(l, i)| (l, to(i))).collect();
        let n = s.render(&set).iter().zip(base.iter()).filter(|(x, y)| format!("{x:?}") != format!("{y:?}")).count();
        println!("  {n} pixels differ");
    }
}
