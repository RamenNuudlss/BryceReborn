//! memviews <scene.br3>...: which view memories hold a view (Import::view_dots), and where it stands.
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(i) = reborn_core::br3::import(std::fs::read(&f).unwrap()) else { continue };
        let d: Vec<_> = i.view_dots.iter().enumerate().filter_map(|(k, d)| d.as_ref().map(|d| (k, d.cam.position.to_array(), format!("{:x}", d.flags)))).collect();
        println!("{f} {d:?}");
    }
}
