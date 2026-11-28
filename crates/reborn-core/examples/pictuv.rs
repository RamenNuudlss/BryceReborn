//! pictuv <scene.br3> <#index|name> x y z ...: our picture (u, v) for the object's diffuse and ambient picture
//! slots at world points, for comparison with Bryce's picture lookup (workdata/pictprobe.sh).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let o = match a[2].strip_prefix('#') {
        Some(k) => &imp.scene.objects[k.parse::<usize>().unwrap()],
        None => imp.scene.objects.iter().find(|o| o.name == a[2]).expect("object"),
    };
    let v: Vec<f32> = a[3..].iter().map(|s| s.parse().unwrap()).collect();
    let m = &o.material;
    for q in v.chunks(3) {
        let p = glam::Vec3::new(q[0], q[1], q[2]);
        if let reborn_core::material::Texture::Picture { pict, space } = &m.texture {
            println!("p {p:.4} diffuse pict uv {:?} mapping {:?}", space.apply(p), pict.mapping);
        }
        if let Some((pict, space)) = &m.ambient_pict {
            println!("p {p:.4} ambient pict uv {:?} mode {}", space.apply(p), pict.mapping.mode);
        }
        if let Some(mix) = &m.colour_mix {
            println!("p {p:.4} has a colour mix: {}", std::any::type_name_of_val(mix));
        }
    }
}
