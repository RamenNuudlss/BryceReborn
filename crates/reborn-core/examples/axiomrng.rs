//! axiomrng <Axiom.dll> <seed> <stones>: the material presets Bryce's generator picks for that many
//! new stones in a session seeded with `seed` (four steps per stone, then the pick from 33 presets).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut r = reborn_core::axiom_rng::AxiomRng::from_dll(std::path::Path::new(&a[1]), a[2].parse().unwrap()).expect("table");
    for k in 0..a[3].parse::<usize>().unwrap() {
        for _ in 0..4 {
            r.step();
        }
        println!("stone {} preset {}", k + 1, r.pick(33));
    }
}
