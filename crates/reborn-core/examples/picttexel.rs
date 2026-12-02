//! picttexel <scene.br3> <#index|name> x y [w h]: the RGBA bytes of the object's diffuse picture in the
//! block of texels starting at (x, y) (row 0 at the top), and the picture's size.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let o = match a[2].strip_prefix('#') {
        Some(k) => &imp.scene.objects[k.parse::<usize>().unwrap()],
        None => imp.scene.objects.iter().find(|o| o.name == a[2]).expect("object"),
    };
    let n = |i: usize, d: usize| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (x, y, w, h) = (n(3, 0), n(4, 0), n(5, 3), n(6, 3));
    if let reborn_core::material::Texture::Picture { pict, .. } = &o.material.texture {
        let im = &pict.image;
        println!("size {} x {}", im.w, im.h);
        for yy in y..(y + h).min(im.h) {
            println!("row {yy}: {:?}", (x..(x + w).min(im.w)).map(|xx| im.px[yy * im.w + xx]).collect::<Vec<_>>());
        }
    }
}
