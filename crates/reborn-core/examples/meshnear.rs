//! meshnear <scene.br3> <object index> x y z [n]: the mesh triangles nearest to a world point (by distance to
//! the triangle's plane within its bounding box grown by 0.02): index, corners (world), barycentric
//! coordinates of the point's projection, distance to the plane.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let imp = reborn_core::br3::import_at(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let oi: usize = a[2].parse().unwrap();
    let p = glam::Vec3::new(a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    let n: usize = a.get(6).map_or(8, |v| v.parse().unwrap());
    let o = &imp.scene.objects[oi];
    let reborn_core::scene::Shape::Mesh(m) = &o.shape else { panic!("not a mesh") };
    let x = o.xform.as_ref().unwrap();
    let lp = x.to_local * (p - x.origin);
    let w = |v: glam::Vec3| x.to_local.inverse() * v + x.origin;
    let mut list: Vec<(f32, usize, [f32; 3])> = Vec::new();
    for (i, t) in m.tris.iter().enumerate() {
        let (va, vb, vc) = (m.verts[t.v[0] as usize], m.verts[t.v[1] as usize], m.verts[t.v[2] as usize]);
        let (wa, wb, wc) = (w(va), w(vb), w(vc));
        let nrm = (wb - wa).cross(wc - wa);
        if nrm.length() == 0.0 { continue; }
        let nn = nrm.normalize();
        let dist = (p - wa).dot(nn);
        let q = p - nn * dist;
        // barycentric of q
        let v0 = wb - wa; let v1 = wc - wa; let v2 = q - wa;
        let (d00, d01, d11, d20, d21) = (v0.dot(v0), v0.dot(v1), v1.dot(v1), v2.dot(v0), v2.dot(v1));
        let den = d00 * d11 - d01 * d01;
        let bv = (d11 * d20 - d01 * d21) / den; let bw = (d00 * d21 - d01 * d20) / den;
        let bu = 1.0 - bv - bw;
        let out = (-bu).max(-bv).max(-bw).max(0.0);
        list.push((dist.abs() + out * (v0.length() + v1.length()) * 0.5, i, [bu, bv, bw]));
        let _ = lp;
    }
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Optional ray (ox oy oz dx dy dz after n): Möller-Trumbore in f64 against the nearest triangles, world space.
    if a.len() >= 13 {
        let f = |i: usize| a[i].parse::<f64>().unwrap();
        let (ro, rd) = (glam::DVec3::new(f(7), f(8), f(9)), glam::DVec3::new(f(10), f(11), f(12)));
        for (_, i, _) in list.iter().take(n) {
            let t = &m.tris[*i];
            let c = |k: usize| w(m.verts[t.v[k] as usize]).as_dvec3();
            let (va, e1, e2) = (c(0), c(1) - c(0), c(2) - c(0));
            let pp = rd.cross(e2); let det = e1.dot(pp); let id = 1.0 / det; let sv = ro - va;
            let u = sv.dot(pp) * id; let q = sv.cross(e1); let v = rd.dot(q) * id; let tt = e2.dot(q) * id;
            println!("ray vs tri {i}: u {u:.7} v {v:.7} w {:.7} t {tt:.7}", 1.0 - u - v);
        }
    }
    for (s, i, b) in list.iter().take(n) {
        let t = &m.tris[*i];
        let fw = t.fnorm.map(|f| (x.to_local.transpose() * f).normalize());
        let (la, lb, lc) = (m.verts[t.v[0] as usize], m.verts[t.v[1] as usize], m.verts[t.v[2] as usize]);
        println!("  local fnorm {:?} corners' {:.6?} world fnorm {:.6?}", t.fnorm, (lb - la).cross(lc - la).normalize(), fw);
        println!("tri {i} score {s:.6} bary {:.5?} v {:?} corners {:.5?} {:.5?} {:.5?}", b, t.v, w(m.verts[t.v[0] as usize]), w(m.verts[t.v[1] as usize]), w(m.verts[t.v[2] as usize]));
    }
}
