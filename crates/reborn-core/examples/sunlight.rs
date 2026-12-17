//! sunlight <scene.br3>: the imported sky's sun colour, direction, night factor and the scene's lights.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let s = &imp.scene.sky;
    println!("sun_color {:?} sun_dir {:?} night {} day_sun_color {:?}", s.sun_color, s.sun_dir, s.night, s.day_sun_color);
}
