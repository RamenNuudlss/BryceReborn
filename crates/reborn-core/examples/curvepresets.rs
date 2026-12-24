//! The velocity curves of a preset file (Presets/Accel Engine.tme): curvepresets FILE..
fn main() {
    for f in std::env::args().skip(1) {
        println!("{f}");
        for (k, c) in reborn_core::tracks::presets(std::fs::read(&f).unwrap()).iter().enumerate() {
            println!(" {k}: {}", c.iter().map(|p| format!("({:.3},{:.3},{})", p.x, p.y, p.f)).collect::<Vec<_>>().join(" "));
        }
    }
}
