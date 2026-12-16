//! camframe <scene.br3> <aspect>: the camera rays ray64 gives at (0,0), (1,0) and (0,1), every digit
//! (to place real's traced rays, real/crays.sh, on the image plane).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let aspect: f64 = a[2].parse().unwrap();
    for (sx, sy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
        let r = imp.scene.camera.ray64(sx, sy, aspect);
        let (o, d) = reborn_core::scene::ray64_of(&r).unwrap();
        println!("{:?} {:?} {:?} {:?} {:?} {:?}", d.x, d.y, d.z, o.x, o.y, o.z);
    }
}
