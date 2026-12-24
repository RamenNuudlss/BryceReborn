//! trackposes <file>…: objects whose tracks at the document's time place them elsewhere than their records (Scene::render_poses).
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(imp) = reborn_core::br3::import(std::fs::read(&f).unwrap()) else { continue };
        for (i, a, b) in &imp.scene.render_poses {
            let (Some(a), Some(b)) = (a, b) else { continue };
            let (d, m) = ((a.origin - b.origin).length(), (0..3).map(|k| (a.to_local.inverse().col(k) - b.to_local.inverse().col(k)).length()).fold(0f32, f32::max));
            if d > 1e-3 || m > 1e-3 {
                println!("{} {i} {} moved {d:.4} turned {m:.4}", f.rsplit('/').next().unwrap(), imp.scene.objects[*i].name);
            }
        }
    }
}
