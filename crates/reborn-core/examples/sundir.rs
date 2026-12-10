//! sundir <scene.br3>: the imported sky's sun direction and the camera's view direction.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let s = &imp.scene;
    println!("sun_dir {:?} camera fwd {:?}", s.sky.sun_dir, (s.camera.target - s.camera.position).normalize());
}
