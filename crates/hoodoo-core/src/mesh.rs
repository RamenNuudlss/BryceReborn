//! Triangle meshes (Bryce C3dTriMeshType2) with a binned-SAH-free median BVH.

use crate::scene::Ray;
use glam::{Vec2, Vec3};

pub struct Tri {
    pub v: [u32; 3],
    pub n: [u32; 3],
    pub uv: [i32; 3],
}

pub struct MeshShape {
    pub verts: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub tris: Vec<Tri>,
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

impl MeshShape {
    pub fn new(verts: Vec<Vec3>, normals: Vec<Vec3>, uvs: Vec<Vec2>, tris: Vec<Tri>) -> Self {
        let mut m = MeshShape { verts, normals, uvs, tris, nodes: Vec::new(), order: Vec::new() };
        m.order = (0..m.tris.len() as u32).collect();
        let cent: Vec<Vec3> = m.tris.iter().map(|t| (m.verts[t.v[0] as usize] + m.verts[t.v[1] as usize] + m.verts[t.v[2] as usize]) / 3.0).collect();
        if !m.tris.is_empty() {
            let mut order = std::mem::take(&mut m.order);
            m.build(&mut order, 0, &cent);
            m.order = order;
        }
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
        let tr = &self.tris[ti as usize];
        let (a, b, c) = (self.verts[tr.v[0] as usize], self.verts[tr.v[1] as usize], self.verts[tr.v[2] as usize]);
        let geo = (b - a).cross(c - a).normalize_or_zero();
        let nn = self.normals.len() as u32;
        let mut n = if tr.n.iter().all(|&k| k < nn) {
            let s = self.normals[tr.n[0] as usize] * (1.0 - u - v) + self.normals[tr.n[1] as usize] * u + self.normals[tr.n[2] as usize] * v;
            s.normalize_or_zero()
        } else {
            geo
        };
        if n == Vec3::ZERO {
            n = geo;
        }
        // Face the ray, consistently for shading and geometric normals.
        if n.dot(ray.d) > 0.0 {
            n = -n;
        }
        Some((best, n))
    }

    fn tri_hit(&self, ti: u32, ray: &Ray, t_max: f32) -> Option<(f32, f32, f32)> {
        let t = &self.tris[ti as usize];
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
