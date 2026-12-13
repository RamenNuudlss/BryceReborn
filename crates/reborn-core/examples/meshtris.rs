//! meshtris <file.br3> <outdir>: each imported mesh's triangles (three u32 each) and vertices
//! (three f32 each, world placed as imported) as tris_<k>.bin / verts_<k>.bin, with a line each.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import(std::fs::read(&a[1]).unwrap()).unwrap();
    let mut k = 0;
    for o in imp.scene.objects.iter() {
        if let reborn_core::scene::Shape::Mesh(m) = &o.shape {
            let mut t = Vec::new();
            for tri in m.tris.iter() {
                for i in tri.v {
                    t.extend_from_slice(&(i as u32).to_le_bytes());
                }
            }
            let mut v = Vec::new();
            for p in m.verts.iter() {
                for c in p.to_array() {
                    v.extend_from_slice(&c.to_le_bytes());
                }
            }
            std::fs::write(format!("{}/tris_{k}.bin", a[2]), t).unwrap();
            std::fs::write(format!("{}/verts_{k}.bin", a[2]), v).unwrap();
            println!("mesh {k} {} faces {} verts {}", o.name, m.tris.len(), m.verts.len());
            k += 1;
        }
    }
}
