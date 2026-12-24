//! The document's camera as an object: seen in Director's View and the orthographic views, where a
//! click on its body selects it. Real duck in the top view (real/dc4 s2): the body turns from blue
//! to red, with no box or handles, the column shows attributes, family (blue), link, target and
//! land, and the status text reads "perspective" / "6 polygons".
//! REBORN_NOCAMPICK: it cannot be selected.

use crate::App;
use reborn_core::glam::Vec3;
use reborn_core::scene::{Camera, Ray};
use reborn_core::wire;

/// The camera's family colour (its body's, wire.rs).
pub const FAMILY: [u8; 3] = [0, 11, 244];

/// The corners of a camera's body: the square ahead of it and the point behind.
fn body(cam: &Camera) -> Vec<Vec3> {
    let mut v: Vec<Vec3> = wire::camera_body(cam, 640, 480).into_iter().skip(1).take(5).map(|s| s.0).collect();
    v.push(wire::camera_body(cam, 640, 480)[5].1);
    // The lens line's far end is one of its points too: real duck's camera, turned to look 27
    // degrees off the top view's right, has its column 5 pixels further right (real/sl1 s8).
    v.push(wire::camera_body(cam, 640, 480)[0].1);
    v
}

/// The box round the camera's body, its corners as `wire::selection_box` gives them.
pub fn corners(cam: &Camera) -> [Vec3; 8] {
    let v = body(cam);
    let (a, b) = v.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
    std::array::from_fn(|c| Vec3::new(if c & 1 == 0 { a.x } else { b.x }, if c & 2 == 0 { a.y } else { b.y }, if c & 4 == 0 { a.z } else { b.z }))
}

/// Where a ray meets the body.
fn hit(cam: &Camera, ray: &Ray) -> Option<f32> {
    let segs = wire::camera_body(cam, 640, 480);
    let q: Vec<Vec3> = segs[1..5].iter().map(|s| s.0).collect();
    let p = segs[5].1;
    let tris = [[q[0], q[1], q[2]], [q[0], q[2], q[3]], [q[0], q[1], p], [q[1], q[2], p], [q[2], q[3], p], [q[3], q[0], p]];
    tris.iter()
        .filter_map(|t| {
            let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
            let h = ray.d.cross(e2);
            let det = e1.dot(h);
            if det.abs() < 1e-9 {
                return None;
            }
            let s = ray.o - t[0];
            let u = s.dot(h) / det;
            let k = s.cross(e1);
            let v = ray.d.dot(k) / det;
            let d = e2.dot(k) / det;
            (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && d > 0.0).then_some(d)
        })
        .min_by(f32::total_cmp)
}

impl App {
    /// The document's camera where the view shows it as an object.
    pub fn seen_camera(&self) -> Option<&Camera> {
        // One that is not drawn is not there to pick either, nor for Tab (torusballet's, real/tz4).
        let hid = self.camera_hidden && !reborn_core::envflag::flag("REBORN_DIRCAM_ALWAYS");
        if hid || self.cam_checks[0].hidden || self.rendered || self.flyaround.is_some() || reborn_core::envflag::flag("REBORN_NOCAMPICK") {
            None
        } else if self.director {
            self.other_cam.as_ref()
        } else if self.view != 0 {
            self.doc_camera.as_ref()
        } else {
            None
        }
    }

    /// The selected camera.
    pub fn picked_camera(&self) -> Option<&Camera> {
        self.seen_camera().filter(|_| self.sel_cam)
    }

    /// Where a ray meets the camera, unless it is locked.
    pub fn camera_hit(&self, ray: &Ray) -> Option<f32> {
        self.seen_camera().filter(|_| !self.cam_checks[0].locked).and_then(|c| hit(c, ray))
    }

    /// The camera alone selected.
    pub fn select_camera(&mut self) {
        self.set_selection(Vec::new());
        self.sel_light = None;
        self.sel_cam = true;
        self.rendered = false;
        self.refresh();
    }

    /// The selected camera moved.
    pub fn move_camera(&mut self, d: Vec3) {
        if self.picked_camera().is_none() {
            return;
        }
        let c = if self.director { self.other_cam.as_mut() } else { self.doc_camera.as_mut() };
        if let Some(c) = c {
            c.position += d;
            c.target += d;
            c.pivot = c.pivot.map(|p| p + d);
            c.hi = None;
        }
    }
}

/// The surface a click falls on. An infinite plane or slab is there only as far as its drawn grid
/// goes, local -5..5: real duck in the top view, a click at (700, 560) beside the water plane's
/// grid, deselects (real/sc5 s4). REBORN_PICK_INFINITE: everywhere, as before.
pub fn pick_surface(scene: &reborn_core::scene::Scene, ray: &Ray) -> Option<reborn_core::scene::Hit> {
    use reborn_core::scene::Shape;
    let mut hit = scene.intersect(ray)?;
    let endless = |s: &Shape| match s {
        Shape::Plane { .. } => true,
        Shape::Cube { min, .. } => min.x <= -1000.0,
        _ => false,
    };
    if reborn_core::envflag::flag("REBORN_PICK_INFINITE") {
        return Some(hit);
    }
    let mut left = std::borrow::Cow::Borrowed(scene);
    let mut names: Vec<usize> = (0..scene.objects.len()).collect();
    loop {
        let at = names[hit.obj];
        let o = &scene.objects[at];
        let p = ray.o + ray.d * hit.t;
        let l = o.xform.map_or(p, |x| x.to_local * (p - x.origin));
        if !endless(&o.shape) || (l.x.abs() <= 5.0 && l.z.abs() <= 5.0) {
            hit.obj = at;
            return Some(hit);
        }
        // One object fewer each turn, so this ends.
        left.to_mut().objects.remove(hit.obj);
        names.remove(hit.obj);
        hit = left.intersect(ray)?;
    }
}
