//! Wireframe view (Bryce opens scenes in wireframe): object outlines projected through the
//! scene camera into an RGBA buffer.

use crate::scene::{Camera, Scene, Shape};
use glam::{Mat3, Vec3};

pub struct WireStyle {
    pub background: [u8; 4],
    pub object: [u8; 4],
    pub ground: [u8; 4],
    pub selected: [u8; 4],
    /// Depth cueing: lines fade toward the background with distance from the camera.
    pub depth_cue: bool,
    /// Objects not drawn (Attributes ▸ Hidden).
    pub hidden: Vec<usize>,
    /// Objects marked with an origin cross (Attributes ▸ Show Origin).
    pub origins: Vec<usize>,
}

impl Default for WireStyle {
    fn default() -> Self {
        // Colours sampled from the original's wireframe view.
        WireStyle { background: [222, 222, 222, 255], object: [90, 90, 90, 255], ground: [210, 120, 210, 255], selected: [220, 30, 30, 255], depth_cue: false, hidden: Vec::new(), origins: Vec::new() }
    }
}

/// Camera projection matching `Camera::ray` (diagonal FOV, 2D zoom and pan).
pub struct Projector {
    pos: Vec3,
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
    hx: f32,
    hy: f32,
    pan: (f32, f32),
    w: f32,
    h: f32,
    ortho: Option<f32>,
}

impl Projector {
    pub fn new(cam: &Camera, w: usize, h: usize) -> Projector {
        let aspect = w as f32 / h as f32;
        let fwd = (cam.target - cam.position).normalize();
        let up0 = cam.up.unwrap_or(Vec3::Y);
        let right = up0.cross(fwd).normalize();
        let up = fwd.cross(right);
        let t = (cam.fov_deg.to_radians() * 0.5).tan();
        let (hx, hy) = if cam.fov_horizontal && std::env::var_os("REBORN_FOVDIAG").is_none() {
            // Same projection as the renderer (Bryce 0x52e150).
            let hx = (cam.fov_deg.to_radians() * 0.4).tan();
            (hx, hx / aspect)
        } else if cam.fov_horizontal {
            let diag = (1.0 + aspect * aspect).sqrt();
            (t * aspect / diag, t / diag)
        } else {
            (t * aspect, t)
        };
        let (kx, ky) = crate::scene::pan_k();
        Projector {
            pos: cam.position,
            right,
            up,
            fwd,
            hx: hx * cam.zoom.0,
            hy: hy * cam.zoom.1,
            pan: (cam.pan.0 * kx, cam.pan.1 * ky),
            w: w as f32,
            h: h as f32,
            ortho: cam.ortho,
        }
    }

    /// Camera-space point (x right, y up, z forward).
    fn cam(&self, p: Vec3) -> Vec3 {
        let d = p - self.pos;
        Vec3::new(d.dot(self.right), d.dot(self.up), d.dot(self.fwd))
    }

    fn screen(&self, c: Vec3) -> (f32, f32) {
        if let Some(hh) = self.ortho {
            let sx = c.x / (hh * self.w / self.h);
            let sy = c.y / hh;
            return ((sx + 1.0) * 0.5 * self.w, (1.0 - sy) * 0.5 * self.h);
        }
        let sx = c.x / c.z / self.hx - self.pan.0;
        let sy = c.y / c.z / self.hy - self.pan.1;
        ((sx + 1.0) * 0.5 * self.w, (1.0 - sy) * 0.5 * self.h)
    }

    /// Project a world segment, clipped against the near plane.
    pub fn segment(&self, a: Vec3, b: Vec3) -> Option<((f32, f32), (f32, f32))> {
        let (mut ca, mut cb) = (self.cam(a), self.cam(b));
        if self.ortho.is_some() {
            return Some((self.screen(ca), self.screen(cb)));
        }
        let near = 0.01;
        if ca.z < near && cb.z < near {
            return None;
        }
        if ca.z < near {
            ca = ca + (cb - ca) * ((near - ca.z) / (cb.z - ca.z));
        } else if cb.z < near {
            cb = cb + (ca - cb) * ((near - cb.z) / (ca.z - cb.z));
        }
        Some((self.screen(ca), self.screen(cb)))
    }
}

fn line(px: &mut [[u8; 4]], w: usize, h: usize, a: (f32, f32), b: (f32, f32), c: [u8; 4]) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx.abs().max(dy.abs()).ceil().min(4096.0) as i32;
    if n <= 0 {
        return;
    }
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let (x, y) = ((a.0 + dx * t) as i32, (a.1 + dy * t) as i32);
        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
            px[y as usize * w + x as usize] = c;
        }
    }
}

/// Local-space outline segments of a shape (our local frames; see scene.rs).
fn outline(shape: &Shape) -> Vec<(Vec3, Vec3)> {
    let mut s = Vec::new();
    let ring = |s: &mut Vec<(Vec3, Vec3)>, f: &dyn Fn(f32) -> Vec3, n: usize| {
        for i in 0..n {
            let (a, b) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            s.push((f(a * std::f32::consts::TAU), f(b * std::f32::consts::TAU)));
        }
    };
    match shape {
        Shape::Sphere { center, radius } => {
            let (c, r) = (*center, *radius);
            for k in 1..6 {
                let lat = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 6.0;
                let (y, rr) = (lat.sin() * r, lat.cos() * r);
                ring(&mut s, &|t| c + Vec3::new(t.cos() * rr, y, t.sin() * rr), 24);
            }
            for k in 0..6 {
                let a = k as f32 * std::f32::consts::PI / 6.0;
                ring(&mut s, &|t| c + Vec3::new(t.cos() * a.cos(), t.sin(), t.cos() * a.sin()) * r, 24);
            }
        }
        Shape::Cube { min, max } => {
            let (a, b) = (*min, *max);
            let p = |i: u8| Vec3::new(if i & 1 != 0 { b.x } else { a.x }, if i & 2 != 0 { b.y } else { a.y }, if i & 4 != 0 { b.z } else { a.z });
            for i in 0..8u8 {
                for bit in [1u8, 2, 4] {
                    if i & bit == 0 {
                        s.push((p(i), p(i | bit)));
                    }
                }
            }
        }
        Shape::Disk => {
            ring(&mut s, &|t| Vec3::new(t.cos() * 0.5, 0.0, t.sin() * 0.5), 32);
            s.push((Vec3::new(-0.5, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0)));
            s.push((Vec3::new(0.0, 0.0, -0.5), Vec3::new(0.0, 0.0, 0.5)));
        }
        Shape::Square => {
            let c = [Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 0.0, -0.5), Vec3::new(0.5, 0.0, 0.5), Vec3::new(-0.5, 0.0, 0.5)];
            for k in 0..4 {
                s.push((c[k], c[(k + 1) % 4]));
            }
            s.push((c[0], c[2]));
            s.push((c[1], c[3]));
        }
        Shape::Cylinder | Shape::Cone => {
            let top = if matches!(shape, Shape::Cone) { 0.0 } else { 0.5 };
            ring(&mut s, &|t| Vec3::new(t.cos() * 0.5, -0.5, t.sin() * 0.5), 24);
            if top > 0.0 {
                ring(&mut s, &|t| Vec3::new(t.cos() * 0.5, 0.5, t.sin() * 0.5), 24);
            }
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                s.push((Vec3::new(a.cos() * 0.5, -0.5, a.sin() * 0.5), Vec3::new(a.cos() * top, 0.5, a.sin() * top)));
            }
        }
        Shape::Torus { ring: rr, tube } => {
            let (rr, tb) = (*rr, *tube);
            for k in 0..4 {
                let a = k as f32 * std::f32::consts::FRAC_PI_2;
                let y = a.sin() * tb;
                let r = rr + a.cos() * tb;
                ring(&mut s, &|t| Vec3::new(t.cos() * r, y, t.sin() * r), 32);
            }
            for k in 0..12 {
                let a = k as f32 * std::f32::consts::TAU / 12.0;
                ring(&mut s, &|t| Vec3::new(a.cos() * (rr + t.cos() * tb), t.sin() * tb, a.sin() * (rr + t.cos() * tb)), 12);
            }
        }
        Shape::Terrain(t) => {
            let n = t.field.res;
            let step = (n / 24).max(1);
            let at = |i: usize, j: usize| {
                let hgt = t.field.h[j.min(n - 1) * n + i.min(n - 1)];
                t.min + Vec3::new(i as f32 / (n - 1) as f32 * t.size.x, hgt * t.size.y, j as f32 / (n - 1) as f32 * t.size.z)
            };
            for j in (0..n).step_by(step) {
                for i in (0..n.saturating_sub(step)).step_by(step) {
                    s.push((at(i, j), at(i + step, j)));
                    s.push((at(j, i), at(j, i + step)));
                }
            }
        }
        Shape::Mesh(m) => {
            // Every edge once would be heavy for big meshes; Bryce thins them too.
            let stride = (m.tris.len() / 1500).max(1);
            for t in m.tris.iter().step_by(stride) {
                let v = t.v.map(|i| m.verts[i as usize]);
                s.push((v[0], v[1]));
                s.push((v[1], v[2]));
                s.push((v[2], v[0]));
            }
        }
        Shape::Plane { .. } => {}
    }
    s
}

/// Draw the scene as a wireframe. `selected` objects are highlighted.
pub fn draw(scene: &Scene, w: usize, h: usize, style: &WireStyle, selected: &[usize]) -> Vec<[u8; 4]> {
    draw_with(scene, w, h, style, selected, &[], &[])
}

/// As `draw`, with the objects in `as_box` shown as their bounding box (Objects ▸ Show Object As Box).
/// `paths` are motion paths (Objects ▸ Create Path), drawn as polylines with a dot at each key.
pub fn draw_with(scene: &Scene, w: usize, h: usize, style: &WireStyle, selected: &[usize], as_box: &[usize], paths: &[Vec<Vec3>]) -> Vec<[u8; 4]> {
    let mut px = vec![style.background; w * h];
    let pr = Projector::new(&scene.camera, w, h);
    for (i, o) in scene.objects.iter().enumerate() {
        let (m, t): (Mat3, Vec3) = match &o.xform {
            Some(x) => (x.to_local.inverse(), x.origin),
            None => (Mat3::IDENTITY, Vec3::ZERO),
        };
        if style.hidden.contains(&i) {
            continue;
        }
        if style.origins.contains(&i) {
            for d in [Vec3::X, Vec3::Y, Vec3::Z] {
                if let Some((a, b)) = pr.segment(t - d * 0.4, t + d * 0.4) {
                    line(&mut px, w, h, a, b, [0, 150, 0, 255]);
                }
            }
        }
        let mut col = if selected.contains(&i) { style.selected } else { style.object };
        if style.depth_cue && !selected.contains(&i) {
            // Fade with distance: half-way to the background at 4x the camera-target distance.
            let near = (scene.camera.target - scene.camera.position).length().max(1.0);
            let d = (t - scene.camera.position).length();
            let f = (d / (4.0 * near)).clamp(0.0, 0.85);
            for c in 0..3 {
                col[c] = (col[c] as f32 * (1.0 - f) + style.background[c] as f32 * f) as u8;
            }
        }
        if let Shape::Plane { y } = o.shape {
            // Ground plane: a grid around the origin, as Bryce draws it.
            let n = 10;
            let ext = 20.0;
            for k in -n..=n {
                let f = k as f32 * ext / n as f32;
                for (a, b) in [(Vec3::new(f, y, -ext), Vec3::new(f, y, ext)), (Vec3::new(-ext, y, f), Vec3::new(ext, y, f))] {
                    if let Some((sa, sb)) = pr.segment(m * a + t, m * b + t) {
                        line(&mut px, w, h, sa, sb, if selected.contains(&i) { style.selected } else { style.ground });
                    }
                }
            }
            continue;
        }
        let edges = if as_box.contains(&i) { outline(&Shape::Cube { min: Vec3::splat(-0.5), max: Vec3::splat(0.5) }) } else { outline(&o.shape) };
        for (a, b) in edges {
            if let Some((sa, sb)) = pr.segment(m * a + t, m * b + t) {
                line(&mut px, w, h, sa, sb, col);
            }
        }
    }
    for path in paths {
        for seg in path.windows(2) {
            if let Some((a, b)) = pr.segment(seg[0], seg[1]) {
                line(&mut px, w, h, a, b, [0, 120, 255, 255]);
            }
        }
        for p in path {
            for d in [Vec3::X, Vec3::Y] {
                if let Some((a, b)) = pr.segment(*p - d * 0.08, *p + d * 0.08) {
                    line(&mut px, w, h, a, b, [0, 60, 200, 255]);
                }
            }
        }
    }
    // Lights: a small six-armed star, as Bryce marks them.
    for l in &scene.lights {
        for d in [Vec3::X, Vec3::Y, Vec3::Z] {
            if let Some((a, b)) = pr.segment(l.position - d * 0.3, l.position + d * 0.3) {
                line(&mut px, w, h, a, b, [200, 160, 0, 255]);
            }
        }
    }
    px
}
