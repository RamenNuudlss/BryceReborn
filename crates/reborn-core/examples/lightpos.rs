//! lightpos <scene.br3>: each imported light's name, world position and wireframe frame
//! (wire::light_frame: matrix columns and origin), and its apex/axis ends in world space.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    println!("selected {:?} selected_lights {:?} objects {} wire_only {} volumes {:?} slots {:?}", imp.selected, imp.selected_lights, imp.scene.objects.len(), imp.scene.wire_only.len(), imp.scene.light_volumes, imp.scene.light_slots);
    { let c = &imp.scene.camera; println!("camera pos {:?} target {:?} up {:?} fov {}", c.position, c.target, c.up, c.fov_deg); }
    for (i, l) in imp.scene.lights.iter().enumerate() {
        let (m, t) = reborn_core::wire::light_frame(l);
        println!("light {i} {} pos {:.3?}", l.name, l.position);
        println!("  frame cols {:.3?} {:.3?} {:.3?} t {:.3?}", m.x_axis, m.y_axis, m.z_axis, t);
        println!("  box {:.3?}", reborn_core::wire::light_box(l));
        println!("  apex {:.3?} axis end {:.3?}", m * reborn_core::glam::Vec3::new(0.0, 0.5, 0.0) + t, m * reborn_core::glam::Vec3::new(0.0, -0.5, 0.0) + t);
    }
}
