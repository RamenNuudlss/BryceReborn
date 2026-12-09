//! projpts <scene.br3> x,y,z ...: world points projected into the 480 x 360 view at (460, 372),
//! as view pixels (subtract nothing: printed relative to the view's top left).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let pr = reborn_core::wire::Projector::new(&imp.scene.camera, 480, 360);
    for p in &a[2..] {
        let v: Vec<f32> = p.split(',').map(|x| x.parse().unwrap()).collect();
        println!("{p} -> {:?}", pr.point(reborn_core::glam::Vec3::new(v[0], v[1], v[2])));
    }
}
