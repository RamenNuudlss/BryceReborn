//! Triangle meshes (Bryce C3dTriMeshType2) with a binned-SAH-free median BVH.

use crate::scene::Ray;
use glam::{Vec2, Vec3};

#[derive(Clone)]
pub struct Tri {
    pub v: [u32; 3],
    pub n: [u32; 3],
    pub uv: [i32; 3],
    /// The face is shaded with its flat normal (face record words 15..17 all 3; see br3::trimesh).
    pub flat: bool,
    /// The face normal stored in the record (object space), when there is one: Bryce intersects the face's
    /// plane with this normal (see MeshShape::tri_hit).
    pub fnorm: Option<Vec3>,
}

thread_local! {
    /// The flat normal (object space, as wound) of the triangle the last Mesh::intersect returned.
    pub(crate) static LAST_GEO: std::cell::Cell<Vec3> = const { std::cell::Cell::new(Vec3::ZERO) };
}

#[derive(Clone)]
pub struct MeshShape {
    pub verts: Vec<Vec3>,
    /// The vertices in the record's doubles (empty when not known): see intersect64.
    pub verts64: Vec<glam::DVec3>,
    /// The bounding box stored in the record (object-space texture mapping normalises by it).
    pub rec_bounds: Option<(Vec3, Vec3)>,
    /// A new stone's centre as its builder leaves it, in doubles (`bryce_stone_of`).
    pub place64: Option<[f64; 3]>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub tris: Vec<Tri>,
    /// The Bryce primitive class this mesh stands in for (Some("C3dPyramid") for a Create
    /// palette pyramid), None for real meshes. The Materials Lab previews a C3dPyramid as real
    /// Bryce does (matlab.rs).
    pub primitive: Option<&'static str>,
    /// Not solid (record word 0x110 without 0x2000000): in a boolean group each crossing with it is
    /// followed by an unseen one, so that it is a thin sheet there (0x5bc80f).
    pub sheet: bool,
    /// Changed in the Edit Mesh window: its record is written anew (`br3::edited_mesh_record`).
    pub edited: bool,
    nodes: Vec<Node>,
    order: Vec<u32>,
}

#[derive(Clone, Copy)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    /// Leaf: first index into `order`; inner: index of the right child (left = self + 1).
    a: u32,
    /// Leaf: triangle count; inner: 0.
    count: u32,
}

const LEAF: usize = 4;

/// Bryce's pyramid primitive (class C3dPyramid) as a mesh: a square base at -h and the apex at
/// +h over its middle. The base corners come in the order the original draws them (gdb,
/// pyrprobeA.sh on the duck saved by the original with a new pyramid, real/pyr_segA: the
/// base (-1, 0, 1), (1, 0, 1), (1, 0, -1), (-1, 0, -1), then each corner to the apex).
pub fn pyramid(h: f32) -> MeshShape {
    let v = vec![Vec3::new(-h, -h, h), Vec3::new(h, -h, h), Vec3::new(h, -h, -h), Vec3::new(-h, -h, -h), Vec3::new(0.0, h, 0.0)];
    let faces = [[0u32, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4], [0, 2, 1], [0, 3, 2]];
    let tris = faces.iter().map(|f| Tri { v: *f, n: [u32::MAX; 3], uv: [-1; 3], flat: false, fnorm: None }).collect();
    let mut m = MeshShape::new(v, Vec::new(), Vec::new(), tris);
    m.primitive = Some("C3dPyramid");
    m
}

impl MeshShape {
    pub fn new(verts: Vec<Vec3>, normals: Vec<Vec3>, uvs: Vec<Vec2>, tris: Vec<Tri>) -> Self {
        let mut m = MeshShape { verts, verts64: Vec::new(), rec_bounds: None, place64: None, normals, uvs, tris, primitive: None, sheet: false, edited: false, nodes: Vec::new(), order: Vec::new() };
        m.order = (0..m.tris.len() as u32).collect();
        let cent: Vec<Vec3> = m.tris.iter().map(|t| (m.verts[t.v[0] as usize] + m.verts[t.v[1] as usize] + m.verts[t.v[2] as usize]) / 3.0).collect();
        if !m.tris.is_empty() {
            let mut order = std::mem::take(&mut m.order);
            m.build(&mut order, 0, &cent);
            m.order = order;
        }
        m
    }

    /// As the Edit Mesh window's Smooth with its angle in degrees (0x5be340), or Unsmooth (None, 0x5bf110).
    /// Smooth: every corner's normal is the average, not made unit again, of its own face's normal and of
    /// those of the other faces at that vertex which lie within the angle of it; equal ones (each part within
    /// 1e-10) are kept once. Unsmooth only marks the faces flat.
    pub fn smoothed(&self, angle: Option<f64>) -> MeshShape {
        let mut m = self.clone();
        m.edited = true;
        let at = |k: u32| self.verts64.get(k as usize).copied().unwrap_or_else(|| self.verts[k as usize].as_dvec3());
        // The faces' normals are worked out anew first (0x5be0c0).
        let faces: Vec<glam::DVec3> = self.tris.iter().map(|t| { let a = at(t.v[0]); (at(t.v[1]) - a).cross(at(t.v[2]) - a).normalize_or_zero() }).collect();
        for (t, f) in m.tris.iter_mut().zip(&faces) {
            t.flat = angle.is_none();
            t.fnorm = (*f != glam::DVec3::ZERO).then(|| f.as_vec3());
        }
        let Some(angle) = angle else { return m };
        let least = angle.to_radians().cos();
        let mut at_vertex: Vec<Vec<u32>> = vec![Vec::new(); self.verts.len()];
        for (k, t) in self.tris.iter().enumerate() {
            for (c, &v) in t.v.iter().enumerate() {
                if !t.v[..c].contains(&v) {
                    at_vertex[v as usize].push(k as u32);
                }
            }
        }
        let mut normals: Vec<glam::DVec3> = Vec::new();
        let mut seen: std::collections::HashMap<[i64; 3], Vec<u32>> = std::collections::HashMap::new();
        for k in 0..m.tris.len() {
            for c in 0..3 {
                let own = faces[k];
                let (mut sum, mut n) = (own, 1.0);
                for &j in at_vertex[m.tris[k].v[c] as usize].iter().filter(|&&j| j as usize != k) {
                    if own.dot(faces[j as usize]) >= least {
                        sum += faces[j as usize];
                        n += 1.0;
                    }
                }
                let v = sum / n;
                // Looked up by neighbourhoods of 1e-6, the first within 1e-10 taken as in the original's list.
                let cell = v.to_array().map(|x| (x * 1e6).floor() as i64);
                let mut found: Option<u32> = None;
                for d in 0..27 {
                    let near = [cell[0] + d % 3 - 1, cell[1] + d / 3 % 3 - 1, cell[2] + d / 9 - 1];
                    for &i in seen.get(&near).into_iter().flatten() {
                        if (normals[i as usize] - v).abs().max_element() < 1e-10 && found.is_none_or(|f| i < f) {
                            found = Some(i);
                        }
                    }
                }
                m.tris[k].n[c] = found.unwrap_or_else(|| {
                    seen.entry(cell).or_default().push(normals.len() as u32);
                    normals.push(v);
                    normals.len() as u32 - 1
                });
            }
        }
        m.normals = normals.iter().map(|n| n.as_vec3()).collect();
        m
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.nodes.first().map_or((Vec3::ZERO, Vec3::ZERO), |n| (n.lo, n.hi))
    }

    fn tri_bounds(&self, i: u32) -> (Vec3, Vec3) {
        let t = &self.tris[i as usize];
        let (a, b, c) = (self.verts[t.v[0] as usize], self.verts[t.v[1] as usize], self.verts[t.v[2] as usize]);
        (a.min(b).min(c), a.max(b).max(c))
    }

    fn build(&mut self, order: &mut [u32], base: usize, cent: &[Vec3]) {
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        let (mut clo, mut chi) = (lo, hi);
        for &i in order.iter() {
            let (a, b) = self.tri_bounds(i);
            lo = lo.min(a);
            hi = hi.max(b);
            clo = clo.min(cent[i as usize]);
            chi = chi.max(cent[i as usize]);
        }
        let me = self.nodes.len();
        self.nodes.push(Node { lo, hi, a: base as u32, count: order.len() as u32 });
        if order.len() <= LEAF {
            return;
        }
        let ext = chi - clo;
        let axis = if ext.x >= ext.y && ext.x >= ext.z { 0 } else if ext.y >= ext.z { 1 } else { 2 };
        let mid = order.len() / 2;
        order.select_nth_unstable_by(mid, |&p, &q| cent[p as usize][axis].total_cmp(&cent[q as usize][axis]));
        let (l, r) = order.split_at_mut(mid);
        self.build(l, base, cent);
        let right = self.nodes.len() as u32;
        self.build(r, base + mid, cent);
        self.nodes[me].a = right;
        self.nodes[me].count = 0;
    }

    pub fn intersect(&self, ray: &Ray, t_max: f32) -> Option<(f32, Vec3)> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = ray.d.recip();
        let mut best = t_max;
        let mut hit: Option<(u32, f32, f32)> = None;
        let mut stack = [0u32; 64];
        let mut sp = 1;
        if crate::envflag::flag("REBORN_MESHBRUTE") {
            sp = 0;
            for ti in 0..self.tris.len() as u32 {
                if let Some((t, u, v)) = self.tri_hit(ti, ray, best) {
                    best = t;
                    hit = Some((ti, u, v));
                }
            }
        }
        while sp > 0 {
            sp -= 1;
            let ni = stack[sp] as usize;
            let n = self.nodes[ni];
            let t0 = (n.lo - ray.o) * inv;
            let t1 = (n.hi - ray.o) * inv;
            let tn = t0.min(t1).max_element();
            let tf = t0.max(t1).min_element();
            if tn > tf || tf < 1e-4 || tn > best {
                continue;
            }
            if n.count > 0 {
                for &ti in &self.order[n.a as usize..(n.a + n.count) as usize] {
                    if let Some((t, u, v)) = self.tri_hit(ti, ray, best) {
                        best = t;
                        hit = Some((ti, u, v));
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = n.a;
                stack[sp + 1] = ni as u32 + 1;
                sp += 2;
            }
        }
        let (ti, u, v) = hit?;
        Some((best, self.finish(ti, u, v, ray.d)))
    }

    /// The same in doubles, from a ray in the mesh's local frame (the record's double vertices and the
    /// object's double placement). Bryce's tracer works in doubles: gdb (workdata/diskwray.sh thelight, an
    /// antialiasing ray of pixel (267, 253)) shows the lightning hit at (-30.61471076, 40.04167641,
    /// 57.73007951), within 3e-5 of the shared edge of two faces; in single precision our ray passed
    /// between them. REBORN_MESH32 keeps single precision.
    pub fn intersect64(&self, o: glam::DVec3, d: glam::DVec3, t_max: f64) -> Option<(f64, Vec3)> {
        if self.nodes.is_empty() || self.verts64.len() != self.verts.len() {
            return None;
        }
        let inv = glam::DVec3::ONE / d;
        let mut best = t_max;
        let mut hit: Option<(u32, f64, f64)> = None;
        let mut stack = [0u32; 64];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let ni = stack[sp] as usize;
            let n = self.nodes[ni];
            let pad = glam::DVec3::splat(1e-4);
            let t0 = (n.lo.as_dvec3() - pad - o) * inv;
            let t1 = (n.hi.as_dvec3() + pad - o) * inv;
            let tn = t0.min(t1).max_element();
            let tf = t0.max(t1).min_element();
            if tn > tf || tf < 1e-4 || tn > best {
                continue;
            }
            if n.count > 0 {
                for &ti in &self.order[n.a as usize..(n.a + n.count) as usize] {
                    if let Some((t, u, v)) = self.tri_hit64(ti, o, d, best) {
                        best = t;
                        hit = Some((ti, u, v));
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = n.a;
                stack[sp + 1] = ni as u32 + 1;
                sp += 2;
            }
        }
        let (ti, u, v) = hit?;
        if crate::envflag::flag("REBORN_MESHHITDBG") {
            let t = &self.tris[ti as usize];
            eprintln!("mesh64 hit tri {ti} t {best:.9} u {u:.3e} v {v:.3e} w {:.3e} verts {:?} fnorm {:?} flat {}", 1.0 - u - v, t.v.iter().map(|&k| self.verts64[k as usize]).collect::<Vec<_>>(), t.fnorm, t.flat);
        }
        Some((best, self.finish(ti, u as f32, v as f32, d.as_vec3())))
    }

    /// Every crossing of the whole line o + t·d (local frame, doubles) with the mesh's faces, behind the origin
    /// included, sorted by t, each face once (Bryce's all-hits slot +0x150 = 0x5bb4c0: the face tests of
    /// intersect64 without the t range, each with its normal and its face's own as wound; the box clip does not clamp to the origin). gdb, thelight's lightning
    /// in its boolean group (real/glist.sh, pixel (247, 100)): the ray from (-30.941776, 40.795529, 58.109630)
    /// along (0.484587, 0.208608, -0.849505) lists 0.27727766 and 0.27737558, two faces 1e-4 apart.
    pub fn all_hits64(&self, o: glam::DVec3, d: glam::DVec3) -> Vec<(f64, Vec3, Vec3)> {
        let mut out: Vec<(f64, Vec3, Vec3)> = Vec::new();
        if self.nodes.is_empty() || self.verts64.len() != self.verts.len() {
            return out;
        }
        let inv = glam::DVec3::ONE / d;
        let mut stack = [0u32; 64];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let ni = stack[sp] as usize;
            let n = self.nodes[ni];
            let pad = glam::DVec3::splat(1e-4);
            let t0 = (n.lo.as_dvec3() - pad - o) * inv;
            let t1 = (n.hi.as_dvec3() + pad - o) * inv;
            if t0.min(t1).max_element() > t0.max(t1).min_element() {
                continue;
            }
            if n.count > 0 {
                for &ti in &self.order[n.a as usize..(n.a + n.count) as usize] {
                    if let Some((t, u, v)) = self.tri_hit64_in(ti, o, d, f64::NEG_INFINITY, f64::INFINITY) {
                        let n = self.finish(ti, u as f32, v as f32, d.as_vec3());
                        out.push((t, n, LAST_GEO.with(|c| c.get())));
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = n.a;
                stack[sp + 1] = ni as u32 + 1;
                sp += 2;
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    fn tri_hit64(&self, ti: u32, o: glam::DVec3, d: glam::DVec3, t_max: f64) -> Option<(f64, f64, f64)> {
        self.tri_hit64_in(ti, o, d, 1e-4, t_max)
    }

    fn tri_hit64_in(&self, ti: u32, o: glam::DVec3, d: glam::DVec3, t_min: f64, t_max: f64) -> Option<(f64, f64, f64)> {
        let t = &self.tris[ti as usize];
        let a = self.verts64[t.v[0] as usize];
        let b = self.verts64[t.v[1] as usize];
        let c = self.verts64[t.v[2] as usize];
        let (e1, e2) = (b - a, c - a);
        if let (Some(nf), true) = (t.fnorm, use_fnorm()) {
            let n = nf.as_dvec3();
            let den = n.dot(d);
            if den.abs() < 1e-10 {
                return None;
            }
            let tt = n.dot(a - o) / den;
            if !(tt > t_min && tt < t_max) {
                return None;
            }
            let q = o + d * tt - a;
            let ax = n.abs();
            let (i, j) = if ax.x >= ax.y && ax.x >= ax.z { (1, 2) } else if ax.y >= ax.z { (0, 2) } else { (0, 1) };
            let det = e1[i] * e2[j] - e2[i] * e1[j];
            if det.abs() < 1e-300 {
                return None;
            }
            let beta = (q[i] * e2[j] - e2[i] * q[j]) / det;
            let gamma = (e1[i] * q[j] - q[i] * e1[j]) / det;
            if beta < -1e-8 || gamma < -1e-8 || beta + gamma > 1.00000001 {
                return None;
            }
            return Some((tt, beta, gamma));
        }
        let p = d.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-14 {
            return None;
        }
        let id = 1.0 / det;
        let sv = o - a;
        let u = sv.dot(p) * id;
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let q = sv.cross(e1);
        let v = d.dot(q) * id;
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        let tt = e2.dot(q) * id;
        (tt > t_min && tt < t_max).then_some((tt, u, v))
    }

    fn finish(&self, ti: u32, u: f32, v: f32, rd: Vec3) -> Vec3 {
        let ray_d = rd;
        let tr = &self.tris[ti as usize];
        let (a, b, c) = (self.verts[tr.v[0] as usize], self.verts[tr.v[1] as usize], self.verts[tr.v[2] as usize]);
        let geo = tr.fnorm.filter(|_| use_fnorm()).unwrap_or_else(|| (b - a).cross(c - a).normalize_or_zero());
        let nn = self.normals.len() as u32;
        let mut n = if !tr.flat && tr.n.iter().all(|&k| k < nn) {
            let s = self.normals[tr.n[0] as usize] * (1.0 - u - v) + self.normals[tr.n[1] as usize] * u + self.normals[tr.n[2] as usize] * v;
            s.normalize_or_zero()
        } else {
            geo
        };
        if n == Vec3::ZERO {
            n = geo;
        }
        // The triangle's own normal G, turned toward the ray, decides the side, and the smoothed normal is
        // put on that side even where it then faces away from the ray by a little (silhouettes). gdb on
        // skeletondream's Render to Disk (workdata/disknorm.sh: ctx+0x150 geometric, ctx+0x168 shading as
        // left at return). Pixel (287, 205), hit (-0.06671177, 1.18046682, -1.20075862) on Mesh 3:
        // geometric (0.003876, 0.515105, 0.857118), colour (0.357, 1.128, 0.607): the radial light's share
        // is 0.618 of what the flat normal -G would get (N·L 0.925), i.e. N·L 0.572, that of the smoothed
        // normal on G's near side, (-0.434, -0.718, -0.545), which faces away from the ray (N·d = +0.058).
        // Ours had kept its mirror image (it faced the ray by that hair) and left the point unlit. (At
        // return ctx+0x168 holds -G: the tracer's replacement of a shading normal that faces away, made
        // after the light loop.) Pixel (289, 204): geometric (-0.687655, -0.623049, 0.372747), shading
        // (0.561825, 0.785070, 0.260802) = the smoothed normal, on G's near side.
        // REBORN_MESHSMOOTHFACE only turns the smoothed normal to face the ray, as before.
        if geo != Vec3::ZERO && !crate::envflag::flag("REBORN_MESHSMOOTHFACE") {
            let g = if geo.dot(ray_d) > 0.0 { -geo } else { geo };
            if n.dot(g) < 0.0 {
                n = -n;
            }
        } else if n.dot(ray_d) > 0.0 {
            n = -n;
        }
        LAST_GEO.with(|c| c.set(geo));
        n
    }

    fn tri_hit(&self, ti: u32, ray: &Ray, t_max: f32) -> Option<(f32, f32, f32)> {
        let t = &self.tris[ti as usize];
        if let (Some(nf), true) = (t.fnorm, use_fnorm()) {
            // Bryce's face test (0x5b9510 -> 0x5ba1b5..0x5ba611): the plane through the first corner with the
            // face's stored normal, the hit point on it, and barycentric coordinates in the coordinate plane
            // that drops the normal's largest axis, accepted from -1e-8 to 1.00000001 (0x62c038, 0x62c040).
            // gdb (workdata/diskwray.sh thelight, an antialiasing ray of pixel (267, 253)): the lightning is hit
            // at (-30.61471076, 40.04167641, 57.73007951) with the geometric normal (0.953202, 0.135209,
            // -0.270416), the stored one; the corners' own normal is (0.95320, 0.13446, -0.27078), and with it
            // the point lies outside both faces of that edge (w -0.0005 and u -0.0011): our ray passed through
            // the crack. REBORN_MESHMT keeps the corners' plane (Moller-Trumbore).
            let (o, d) = (ray.o.as_dvec3(), ray.d.as_dvec3());
            let n = nf.as_dvec3();
            let a = self.verts[t.v[0] as usize].as_dvec3();
            let den = n.dot(d);
            if den.abs() < 1e-10 {
                return None;
            }
            let tt = n.dot(a - o) / den;
            if !(tt > 1e-4 && tt < t_max as f64) {
                return None;
            }
            let p = o + d * tt;
            let ax = n.abs();
            let (i, j) = if ax.x >= ax.y && ax.x >= ax.z { (1, 2) } else if ax.y >= ax.z { (0, 2) } else { (0, 1) };
            let b = self.verts[t.v[1] as usize].as_dvec3();
            let c = self.verts[t.v[2] as usize].as_dvec3();
            let (e1, e2, q) = (b - a, c - a, p - a);
            let (u1, v1, u2, v2, qu, qv) = (e1[i], e1[j], e2[i], e2[j], q[i], q[j]);
            let det = u1 * v2 - u2 * v1;
            if det.abs() < 1e-300 {
                return None;
            }
            let beta = (qu * v2 - u2 * qv) / det;
            let gamma = (u1 * qv - qu * v1) / det;
            if beta < -1e-8 || gamma < -1e-8 || beta + gamma > 1.00000001 {
                return None;
            }
            return Some((tt as f32, beta as f32, gamma as f32));
        }
        let a = self.verts[t.v[0] as usize];
        let e1 = self.verts[t.v[1] as usize] - a;
        let e2 = self.verts[t.v[2] as usize] - a;
        let p = ray.d.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-14 {
            return None;
        }
        let id = 1.0 / det;
        let s = ray.o - a;
        let u = s.dot(p) * id;
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let q = s.cross(e1);
        let v = ray.d.dot(q) * id;
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        let tt = e2.dot(q) * id;
        (tt > 1e-4 && tt < t_max).then_some((tt, u, v))
    }
}

/// Create ▸ Stone: a lumpy rock, an icosphere pushed in and out by fractal noise, in the unit
/// cube (radius 0.5) like the other created primitives.
pub fn stone(seed: u64) -> MeshShape {
    let noise = crate::noise::Noise::new(seed);
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let mut v: Vec<Vec3> = [
        (-1.0, t, 0.0), (1.0, t, 0.0), (-1.0, -t, 0.0), (1.0, -t, 0.0), (0.0, -1.0, t), (0.0, 1.0, t),
        (0.0, -1.0, -t), (0.0, 1.0, -t), (t, 0.0, -1.0), (t, 0.0, 1.0), (-t, 0.0, -1.0), (-t, 0.0, 1.0),
    ]
    .iter()
    .map(|&(x, y, z)| Vec3::new(x, y, z).normalize())
    .collect();
    let mut f: Vec<[u32; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    // Two subdivisions (320 triangles; real stones have 142 to 766). REBORN_OLDSTONE: three.
    for _ in 0..if crate::envflag::flag("REBORN_OLDSTONE") { 3 } else { 2 } {
        let mut mid = std::collections::HashMap::new();
        let mut nf = Vec::with_capacity(f.len() * 4);
        let mut m = |a: u32, b: u32, v: &mut Vec<Vec3>| -> u32 {
            *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
                v.push(((v[a as usize] + v[b as usize]) * 0.5).normalize());
                v.len() as u32 - 1
            })
        };
        for [a, b, c] in f {
            let (ab, bc, ca) = (m(a, b, &mut v), m(b, c, &mut v), m(c, a, &mut v));
            nf.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        f = nf;
    }
    // Real stones are angular lumps (real/stone4, 7), so the bumps are a little tighter and deeper
    // than the first guess. REBORN_STONE_NOISE=<frequency>,<depth> (the old shape: 1.6,0.35).
    let nz: Vec<f32> = std::env::var("REBORN_STONE_NOISE").map(|s| s.split(',').filter_map(|t| t.parse().ok()).collect()).unwrap_or_default();
    let old = crate::envflag::flag("REBORN_OLDSTONE");
    let (fq, amp) = (nz.first().copied().unwrap_or(if old { 1.6 } else { 2.4 }), nz.get(1).copied().unwrap_or(if old { 0.35 } else { 0.45 }));
    for p in &mut v {
        let k = 1.0 + amp * noise.fbm(*p * fq, 4, 2.0, 0.5);
        *p *= 0.5 * k.max(0.4);
    }
    // Refit into the unit cube.
    let (lo, hi) = v.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
    let (c, s) = ((lo + hi) * 0.5, 1.0 / (hi - lo).max_element().max(1e-6));
    for p in &mut v {
        *p = (*p - c) * s;
    }
    let tris = f.into_iter().map(|v| Tri { v, n: [u32::MAX; 3], uv: [-1; 3], flat: false, fnorm: None }).collect();
    MeshShape::new(v, Vec::new(), Vec::new(), tris)
}

/// A stone as real Bryce places one: the mesh refitted to the unit cube on each axis, with the
/// size and the centre of its box in our units. Real Object Attributes of new stones (Bryce units,
/// 10.24 per unit; real/stone2, 4, 7): position (0.63, 6.27, 0.60) size (23.16, 15.28, 16.89);
/// (0.14, 6.51, 0.57) / (20.84, 14.32, 16.74); (0.84, 2.91, 0.56) / (24.06, 7.52, 16.71). So about
/// 2 units wide, 1.6 deep and anything from flat to 1.5 high, the box a little off the world
/// axis and reaching 0.65 to 1.37 Bryce units under the ground. Modelled as a lump of radii
/// (1, r, 0.75), r in 0.3..0.7, resting on the ground, with the noise pushing its box out. The
/// real shapes come from Bryce's own random sequence (142 to 766 polygons) and are not reproduced.
pub fn stone_placed(seed: u64) -> (MeshShape, Vec3, Vec3) {
    let m = stone(seed);
    let mut h = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5851_F42D_4C95_7F2D;
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    let r = 0.3 + 0.4 * ((h >> 11) as f64 / (1u64 << 53) as f64) as f32;
    // `stone` fits its longest side to 1; the lump's nominal diameter there is about 1 / 1.12.
    let k = Vec3::new(2.0, 2.0 * r, 1.5) * 1.12;
    let pts: Vec<Vec3> = m.verts.iter().map(|p| *p * k).collect();
    let (lo, hi) = pts.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
    let (size, c) = (hi - lo, (lo + hi) * 0.5);
    let verts = pts.iter().map(|p| (*p - c) / size).collect();
    let tris = m.tris.iter().map(|t| Tri { v: t.v, n: [u32::MAX; 3], uv: [-1; 3], flat: false, fnorm: None }).collect();
    (MeshShape::new(verts, Vec::new(), Vec::new(), tris), size, Vec3::new(c.x, c.y + r, c.z))
}

/// The original's new stone of base type 1 (docs/re-notes/stone.md; Bryce 3D.exe 0x5c0230): a
/// cube of `k = clamp(seg / 4, 4, 16)` points a side whose cells are each cut by one draw of
/// the C library's `rand()` (0x5c1500: v = trunc(r / 32767 x 32768 + 0.5); above 20000 the
/// triangles (d, a, b), (b, c, d); above 10000 (a, b, c), (c, d, a); else a vertex at the
/// cell's middle and four triangles round it), pushed out along each vertex's direction by
/// three octaves of the lattice value noise (0x5c1840, 0x5c1720) and scaled in height.
/// `g` are the session generator's four draws for the stone (type, then the three segment
/// tests), `rand` the C library's generator. Returns the mesh in the record's units (its box
/// 1 % wider each way than the vertices', as the record's at 0x294 is), the scale 2 of the
/// first matrix and the place: (0, -2 box.lo.y, 0) less the box's centre (real/ns_sto: the
/// first stone of a session after the palette click, 73 vertices and 142 faces, vertices
/// equal to the last bit but for one of them one unit off in two coordinates; its t2 =
/// (0.01355021438596049, 0.6360870194882333, 0.055286382301805825)).
/// Base type 0 is a globe (see below): real/st_1 and st_4, first stones of two other sessions,
/// are that with 24 segments, 340 vertices and 676 faces, equal face for face and vertex for
/// vertex to 2.2e-16 (the sines and cosines are the x87's there), t2 equal.
pub fn bryce_stone(g: [u32; 4], rand: &mut dyn FnMut() -> u32, pm: &crate::bnoise::Perm) -> Option<(MeshShape, Vec3, Vec3)> {
    let ty = !g[0] & 1;
    let mut seg = 12;
    if g[1] as i32 > 0 {
        seg = 32;
    }
    if g[2] as i32 > 0 {
        seg = 24;
    }
    if g[3] as i32 > 0 {
        seg = 16;
    }
    bryce_stone_of(ty, seg, rand, pm)
}

/// `bryce_stone` with the base type and segment count given.
pub fn bryce_stone_of(ty: u32, seg: i32, rand: &mut dyn FnMut() -> u32, pm: &crate::bnoise::Perm) -> Option<(MeshShape, Vec3, Vec3)> {
    if !(4..=64).contains(&seg) {
        return None;
    }
    use glam::DVec3;
    const C: f64 = 3.051850947599719e-05;
    let mut r = || rand() as f64 * C;
    let seed = (r() * 32768.0) as i64 as f64;
    let blend = 0.66 - r() * -0.33999999999999997;
    let n = (250.0 - r() * -150.0 - -0.5) as i64 as f64;
    let b = 0.6 - r() * -1.4;
    let mut v: Vec<DVec3> = Vec::new();
    let mut tris: Vec<[u32; 3]> = Vec::new();
    // One cell of either base, cut by one draw (0x5c1500).
    let mut cell = |v: &mut Vec<DVec3>, tris: &mut Vec<[u32; 3]>, a: usize, b: usize, c: usize, d: usize| {
        let (a, b, c, d) = (a as u32, b as u32, c as u32, d as u32);
        let w = (r() * 32768.0 - -0.5) as i64;
        if w > 20000 {
            tris.extend([[d, a, b], [b, c, d]]);
        } else if w > 10000 {
            tris.extend([[a, b, c], [c, d, a]]);
        } else {
            let m = v.len() as u32;
            v.push((v[a as usize] + v[b as usize] + v[c as usize] + v[d as usize]) * 0.25);
            tris.extend([[a, b, m], [m, b, c], [c, d, m], [m, d, a]]);
        }
    };
    if ty != 1 {
        // Base type 0 (0x5c06f0): a globe of n = min(seg, 32) meridians (angles i 2 pi / n,
        // CMath::_2pi_) and n / 2 - 1 rings at latitudes l pi / (n / 2) - 1.5707963268, a pole
        // below (vertex 0) and one above (after the rings) at -+1.5707963268 (the constants
        // 0x62c0b8, 0x62c0c0, short of pi / 2). The caps are fans, two triangles a step:
        // (2c + 1, 0, 2c + 2), (2c + 2, 0, (2c + 3) mod n) below and, with L the last ring's
        // first vertex and T the upper pole, (L + 2c, L + 2c + 1, T), (L + 2c + 1, L + (2c + 2)
        // mod n, T) above; between two rings each cell (v, v + 1, v + n + 1, v + n), the last
        // one of a ring wrapping to its start, is cut by a draw as the cube's are.
        let n = seg.min(32) as usize;
        let h = n / 2;
        let lon: Vec<(f64, f64)> = (0..n).map(|i| (i as f64 * std::f64::consts::TAU / n as f64).sin_cos()).collect();
        let pole = |a: f64| DVec3::new(a.cos() * lon[0].1, a.sin(), a.cos() * lon[0].0);
        v.push(pole(-1.5707963268));
        for l in 1..h {
            let (sl, cl) = (l as f64 * std::f64::consts::PI / h as f64 - 1.5707963268).sin_cos();
            for &(si, ci) in &lon {
                v.push(DVec3::new(ci * cl, sl, si * cl));
            }
        }
        let top = v.len() as u32;
        v.push(pole(1.5707963268));
        let last = (1 + (h - 2) * n) as u32;
        let nn = n as u32;
        for c in 0..h as u32 {
            tris.extend([[2 * c + 1, 0, 2 * c + 2], [2 * c + 2, 0, (2 * c + 3) % nn]]);
        }
        for l in 1..h - 1 {
            for i in 0..n {
                let a = 1 + (l - 1) * n + i;
                let b = if i == n - 1 { a - (n - 1) } else { a + 1 };
                cell(&mut v, &mut tris, a, b, b + n, a + n);
            }
        }
        for c in 0..h as u32 {
            tris.extend([[last + 2 * c, last + 2 * c + 1, top], [last + 2 * c + 1, last + (2 * c + 2) % nn, top]]);
        }
    } else {
    let k = (seg / 4).clamp(4, 16) as usize;
    let c = |i: usize| i as f64 / (k - 1) as f64 * 2.0 - 1.0;
    let cd = |i: usize| 1.0 - i as f64 / (k - 1) as f64 * 2.0;
    let per = 4 * (k - 1);
    for j in 0..k {
        for i in 0..k {
            v.push(DVec3::new(c(i), c(j), -1.0));
        }
        for i in 1..k {
            v.push(DVec3::new(1.0, c(j), c(i)));
        }
        for i in 1..k {
            v.push(DVec3::new(cd(i), c(j), 1.0));
        }
        for i in 1..k - 1 {
            v.push(DVec3::new(-1.0, c(j), cd(i)));
        }
    }
    let caps = v.len();
    for y in [-1.0, 1.0] {
        for kz in 1..k - 1 {
            for ix in 1..k - 1 {
                v.push(DVec3::new(c(ix), y, c(kz)));
            }
        }
    }
    for j in 0..k - 1 {
        for i in 0..per {
            let i1 = (i + 1) % per;
            cell(&mut v, &mut tris, j * per + i, j * per + i1, (j + 1) * per + i1, (j + 1) * per + i);
        }
    }
    let inner = (k - 2) * (k - 2);
    for top in [false, true] {
        let at = |kz: usize, ix: usize| {
            let row = if top { (k - 1) * per } else { 0 };
            if kz == 0 {
                row + ix
            } else if ix == k - 1 {
                row + (k - 1) + kz
            } else if kz == k - 1 {
                row + 2 * (k - 1) + (k - 1 - ix)
            } else if ix == 0 {
                row + 3 * (k - 1) + (k - 1 - kz)
            } else {
                caps + if top { inner } else { 0 } + (kz - 1) * (k - 2) + (ix - 1)
            }
        };
        for kz in 0..k - 1 {
            for ix in 0..k - 1 {
                if top {
                    cell(&mut v, &mut tris, at(kz, ix), at(kz, ix + 1), at(kz + 1, ix + 1), at(kz + 1, ix));
                } else {
                    cell(&mut v, &mut tris, at(kz, ix), at(kz + 1, ix), at(kz + 1, ix + 1), at(kz, ix + 1));
                }
            }
        }
    }
    }
    // The displacement.
    let ys = r() * 0.7 - -0.3;
    let nz = |x: f64, y: f64, z: f64| crate::bnoise::noise(pm, 6, x, y, z, 2);
    for p in v.iter_mut() {
        let u = *p / p.length();
        let s = seed * 0.0009765625;
        let (mut x, mut y, mut z) = (u.x * b + s, u.y * b - s, u.z * b);
        let mut acc = nz(x, y, z);
        for _ in 0..2 {
            x *= 0.5;
            y *= 0.5;
            z *= 0.5;
            acc -= nz(x, y, z) * -2.0;
        }
        let mut out = (n * acc) as i64;
        if out > 900 {
            out = 1800 - out;
        }
        let mut q = u * ((1024 - out) as f64 * 0.0009765625);
        if blend < 1.0 {
            q = (q - *p) * blend + *p;
        }
        *p = DVec3::new(q.x, q.y * ys, q.z);
    }
    let (lo, hi) = v.iter().fold((DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
    let (size, mid) = (hi - lo, (lo + hi) * 0.5);
    let (blo, bhi) = (lo - size * 0.01, hi + size * 0.01);
    let at = DVec3::new(0.0, -2.0 * blo.y, 0.0) - mid;
    // The normals (0x5be340 with 85.0, pushed at 0x5c0651): each corner's is the mean, not made
    // unit, of the unit normals (b - a) x (c - a) of the faces round its vertex that lie
    // within 85 degrees of the corner's own face; corners of a vertex with the same faces
    // share one, and the normals are numbered as the faces' corners first need them. Read
    // off the saved records: all 2,454 corners of real/ns_sto and real/st_1 are that mean, the
    // widest face taken in at 84.91 degrees and the nearest left out at 85.09.
    let fnorm: Vec<DVec3> = tris.iter().map(|t| (v[t[1] as usize] - v[t[0] as usize]).cross(v[t[2] as usize] - v[t[0] as usize]).normalize()).collect();
    let mut round: Vec<Vec<u32>> = vec![Vec::new(); v.len()];
    for (k, t) in tris.iter().enumerate() {
        for &i in t {
            round[i as usize].push(k as u32);
        }
    }
    let crease = 85.0f64.to_radians().cos();
    let mut normals: Vec<DVec3> = Vec::new();
    let mut have: Vec<Vec<(Vec<u32>, u32)>> = vec![Vec::new(); v.len()];
    let mut nidx: Vec<[u32; 3]> = Vec::with_capacity(tris.len());
    for (k, t) in tris.iter().enumerate() {
        let mut ni = [0u32; 3];
        for (c, &i) in t.iter().enumerate() {
            let set: Vec<u32> = round[i as usize].iter().copied().filter(|&g| g as usize == k || fnorm[k].dot(fnorm[g as usize]) > crease).collect();
            ni[c] = match have[i as usize].iter().find(|(s, _)| *s == set) {
                Some(&(_, n)) => n,
                None => {
                    let n = normals.len() as u32;
                    normals.push(set.iter().map(|&g| fnorm[g as usize]).sum::<DVec3>() / set.len() as f64);
                    have[i as usize].push((set, n));
                    n
                }
            };
        }
        nidx.push(ni);
    }
    let tris = tris.iter().zip(&nidx).zip(&fnorm).map(|((t, n), f)| Tri { v: *t, n: *n, uv: [-1; 3], flat: false, fnorm: Some(f.as_vec3()) }).collect();
    let mut m = MeshShape::new(v.iter().map(|p| p.as_vec3()).collect(), normals.iter().map(|p| p.as_vec3()).collect(), Vec::new(), tris);
    m.verts64 = v;
    m.rec_bounds = Some((blo.as_vec3(), bhi.as_vec3()));
    m.place64 = Some(at.to_array());
    Some((m, Vec3::splat(2.0), at.as_vec3()))
}

#[cfg(test)]
mod bryce_stone_tests {
    /// The first stone of a session of the original, of either base type (real/ns_sto and
    /// real/st_1: counts and the saved record's t2). Needs the install's noise table.
    #[test]
    fn first_stone_of_a_session() {
        let Some(pm) = crate::bnoise::Perm::shared() else { return };
        for (ty, seg, nv, nf, at) in [(1, 12, 73, 142, [0.01355021438596049, 0.6360870194882333, 0.055286382301805825]), (0, 24, 340, 676, [0.08874499567971664, 0.33139550594541445, 0.055568018477409])] {
            let mut s = 1u32;
            let mut rand = || {
                s = s.wrapping_mul(214013).wrapping_add(2531011);
                (s >> 16) & 0x7fff
            };
            let (m, scale, p) = super::bryce_stone_of(ty, seg, &mut rand, pm).unwrap();
            assert_eq!((m.verts.len(), m.tris.len()), (nv, nf));
            assert_eq!(m.normals.len(), if ty == 1 { 98 } else { 411 });
            assert_eq!(scale, glam::Vec3::splat(2.0));
            for k in 0..3 {
                assert!((p.to_array()[k] as f64 - at[k]).abs() < 1e-6, "type {ty}: place {p:?}");
            }
        }
    }
}

/// Create ▸ Symmetrical Lattice: a terrain grid mirrored about its base, so the heights rise
/// both up and down from the middle (unit cube, base at y = 0).
pub fn sym_lattice(field: &crate::terrain::HeightField) -> MeshShape {
    let n = field.res;
    let mut v = Vec::with_capacity(2 * n * n);
    for side in [1.0f32, -1.0] {
        for z in 0..n {
            for x in 0..n {
                let h = field.get(x, z) * 0.5 * side;
                v.push(Vec3::new(x as f32 / (n - 1) as f32 - 0.5, h, z as f32 / (n - 1) as f32 - 0.5));
            }
        }
    }
    let mut tris = Vec::new();
    for (side, base) in [(0u32, 0u32), (1, (n * n) as u32)] {
        for z in 0..n - 1 {
            for x in 0..n - 1 {
                let i = base + (z * n + x) as u32;
                let (a, b, c, d) = (i, i + 1, i + n as u32, i + n as u32 + 1);
                let (t1, t2) = if side == 0 { ([a, c, b], [b, c, d]) } else { ([a, b, c], [b, d, c]) };
                tris.push(Tri { v: t1, n: [u32::MAX; 3], uv: [-1; 3], flat: false, fnorm: None });
                tris.push(Tri { v: t2, n: [u32::MAX; 3], uv: [-1; 3], flat: false, fnorm: None });
            }
        }
    }
    MeshShape::new(v, Vec::new(), Vec::new(), tris)
}

fn use_fnorm() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !crate::envflag::flag("REBORN_MESHMT"))
}
