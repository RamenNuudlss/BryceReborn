//! Wireframe view (Bryce opens scenes in wireframe): object outlines projected through the
//! scene camera into an RGBA buffer.

use crate::scene::{Camera, LightKind, Scene, Shape};
use glam::{Mat3, Vec3};

pub struct WireStyle {
    /// The document's paper, w x h, drawn on instead of a transparent buffer (paper style only):
    /// strokes blend into it as Bryce's do. None: a transparent buffer for the caller to composite.
    pub paper_bg: Option<std::sync::Arc<Vec<[u8; 4]>>>,
    /// The steps round shapes are drawn in: while a tool drags, not selected, selected (the
    /// Wireframe Resolution menu, Bryce 3D.exe 0x40e490).
    pub res: [usize; 3],
    /// What lines fade to with their depth, and locked objects and shadows are moved toward: the
    /// view's colour (+0x1d4, 0xcacaca at 0x5d222e), a flat background's own when it has one
    /// (0x40e340, real/bg1 s11 black, s23 white).
    pub fade_to: [u8; 3],
    /// The camera's family colour, its body's.
    pub camera_colour: [u8; 3],
    pub background: [u8; 4],
    pub object: [u8; 4],
    pub ground: [u8; 4],
    pub selected: [u8; 4],
    /// Depth cueing: lines fade toward the background with distance from the camera.
    pub depth_cue: bool,
    /// The Depth Cue control's amount (view +0x1e8; 0.5 to start with, 0 none, 2 the most).
    pub fade_amount: f32,
    /// Plain lines in whole pixels of the full colour, not smoothed (Control+click on Depth Cue).
    pub plain: bool,
    /// Locked objects (Object Attributes), drawn at half the usual strength.
    pub locked: Vec<usize>,
    /// Objects not drawn (Attributes ▸ Hidden).
    pub hidden: Vec<usize>,
    /// Objects marked with an origin cross (Attributes ▸ Show Origin).
    pub origins: Vec<usize>,
    /// Near clipping distance in front of the camera.
    pub near: f32,
    /// Near clipping distance as a fraction of the camera's distance from the world origin (the larger
    /// of `near` and this applies).
    pub near_rel: f32,

    /// Bryce's look: a transparent buffer (the workspace paper shows through) and anti-aliased
    /// half-opacity strokes. False: solid lines on `background`.
    pub paper: bool,
    /// The selected light (drawn in the selection colour, with the box and handles).
    pub sel_light: Option<usize>,
    /// The lights of a selection of several things (drawn like the selected light; the box and
    /// handles go round them and the selected objects together).
    pub more_lights: Vec<usize>,
    /// Lights drawn in that colour without being selected.
    pub marked_lights: Vec<usize>,
    /// Objects drawn at half the wire resolution, 16 steps: those made in this session. Real duck
    /// scene, blurred difference at 32 / 16 steps: new cylinder 2.48 / 1.50, new cone 2.01 / 1.58,
    /// new ellipsoid 4.42 / 2.28, while objects loaded from files keep 32 (calypso 1.459 / 1.642,
    /// arrangingobjectscompleted 8.51 / 9.05, selected or not). REBORN_WIRE_NOHALF: 32 for all.
    pub half_res: Vec<usize>,
    /// The display option "hide underground shadows" is on (Bryce's default): object lines are cut
    /// at world y = -0.01 (see `draw_with`).
    pub hide_underground: bool,
    /// A drag from the link or target chiclet: the object under the cursor, if any, and the cursor
    /// in document pixels. Real Bryce (real/link1, targ1): that object is drawn blue, a blue line
    /// runs from the selection to the cursor, and the selection loses its box and handles.
    pub link: Option<(Option<usize>, (f32, f32))>,
    /// A drag is on (an object moved in the view, or a link / target drag): everything is drawn
    /// coarser and the selection has no box or handles (real/drag1, link1).
    pub dragging: bool,
    /// The selection's box where it is not the world's: Object Space's (see the app's `own_box`).
    pub own_box: Option<[Vec3; 8]>,
    /// Box matrices of objects turned by tracking (see `selection_box_with`).
    pub rest: Vec<(usize, Mat3)>,
    /// The selected objects and lights inside groups selected whole (see `selection_box_with`).
    pub grouped: Vec<usize>,
    pub grouped_lights: Vec<usize>,
    /// The selected paths inside selected groups: drawn selected, but not counted in the box.
    pub grouped_paths: Vec<usize>,
    /// Ground shadow opacity (0: none) and the height they are dropped onto.
    pub shadow_alpha: f32,
    pub shadow_y: f32,
    /// Director's View: the document camera, drawn as its view pyramid (see `camera_strokes`).
    pub camera_obj: Option<Camera>,
    /// The selection in its colour only, without box and handles (the Motion Lab's preview).
    pub no_handles: bool,
    /// The size of the picture `camera_obj` takes, when it is not the one drawn into.
    pub camera_size: Option<(usize, usize)>,
    /// The document's camera where the view is another's and it is not drawn (hidden): the scene's
    /// box, and so the depth fade, counts it all the same. Real torusballet opens in Director's
    /// View with its camera hidden, and its lines fade over 2.83..40.26 (real/tp2 s0).
    pub fade_cam: Option<Camera>,
    /// It is the selection: its body in the selection's red (real/dc4 s2).
    pub sel_cam: bool,
    /// Where the selected camera's lens line ends while it is dragged (0x40f739).
    pub aim: Option<Vec3>,
    /// The place of what the camera tracks: its lens line reaches there (0x530b0e; real/is1 s14).
    pub cam_tracks: Option<Vec3>,
    /// Its field of view is drawn (the camera dialog's Show FOV).
    pub camera_fov: bool,
    /// Motion paths of selected animated objects: the sampled curve and the key positions
    /// (real/sel_animatetutorcompleted: a grey curve like an object line, 3 x 3 pure blue squares
    /// at the keys).
    pub motion: Vec<(Vec<Vec3>, Vec<Vec3>)>,
    /// The object each entry of `motion` belongs to: its keys and curve go down just before it.
    pub motion_of: Vec<usize>,
    /// How each entry of `motion` is drawn (its object's Animation tab).
    pub motion_look: Vec<crate::links::MotionLook>,
    /// Motion paths (C3dPath objects), drawn as ribbons like any object line (see `path_ribbon`).
    pub paths: Vec<PathLine>,
    /// The selected path, an index into `paths`: drawn in the selection colour with a 3 x 3
    /// pure blue square at each node (real/pathlib3: "Path 2" added, deselected, clicked).
    pub sel_path: Option<usize>,
    /// Paths selected together with other things (real statue, Select All: "6 objects", the path
    /// among them, its nodes marked and the handles round it too, real/tq5 s1).
    pub more_paths: Vec<usize>,
}

impl WireStyle {
    /// Path `k` is selected, alone or among other things.
    fn path_sel(&self, k: usize) -> bool {
        self.sel_path == Some(k) || self.more_paths.contains(&k)
    }

    /// Light `k` is selected, alone or among other things.
    fn light_sel(&self, k: usize) -> bool {
        self.sel_light == Some(k) || self.more_lights.contains(&k) || self.marked_lights.contains(&k)
    }
}

impl Default for WireStyle {
    fn default() -> Self {
        // Colours sampled from the original's wireframe view.
        // The selection's red is 0xff0000 before the depth fade: gdb at the rasteriser 0x5e1490
        // on real duck with the skull selected (real/selras) gives its lines 0xf52424 (near) to
        // 0xf22f2f (far), 255 + (202 - 255) t / 256 and 202 t / 256 for t 46..60. With (220, 30,
        // 30) the selected skull was 22,761 pixels off real's, 10,593 with this.
        // REBORN_WIRE_SELOLDRED: (220, 30, 30).
        WireStyle { fade_to: [202; 3], camera_colour: [0, 11, 244], own_box: None, cam_tracks: None, res: [8, 32, 16], more_paths: Vec::new(), marked_lights: Vec::new(), fade_cam: None, grouped: Vec::new(), grouped_lights: Vec::new(), grouped_paths: Vec::new(), more_lights: Vec::new(), paper_bg: None, background: [222, 222, 222, 255], object: [90, 90, 90, 255], ground: [210, 120, 210, 255], selected: if crate::envflag::flag("REBORN_WIRE_SELOLDRED") { [220, 30, 30, 255] } else { [255, 0, 0, 255] }, depth_cue: false, fade_amount: 0.5, plain: false, locked: Vec::new(), hidden: Vec::new(), origins: Vec::new(), near: 0.01, near_rel: 0.0, paper: false, sel_light: None, half_res: Vec::new(), hide_underground: true, link: None, dragging: false, rest: Vec::new(), shadow_alpha: 0.0, shadow_y: 0.0, camera_obj: None, no_handles: false, camera_size: None, sel_cam: false, aim: None, camera_fov: true, motion: Vec::new(), motion_of: Vec::new(), motion_look: Vec::new(), paths: Vec::new(), sel_path: None }
    }
}

/// Camera projection matching `Camera::ray` (diagonal FOV, 2D zoom and pan).
pub struct Projector {
    pub pos: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub fwd: Vec3,
    hx: f32,
    hy: f32,
    pan: (f32, f32),
    w: f32,
    h: f32,
    ortho: Option<f32>,
    near: f32,
    /// The camera's rows in the file's doubles (right, up, forward, each with its translation),
    /// when the camera still carries them: see `point_hi`.
    hi: Option<[(glam::DVec3, f64); 3]>,
    /// The view's own numbers for a camera with a horizontal field of view, each rounded to a single where
    /// the original keeps one: focal length (+0x1e4), the inverse zooms (+0x388, +0x38c) and the pan in
    /// pixels (+0x390, +0x394), from 0x52e150 and 0x5d2406..0x5d2733.
    lens: Option<(f32, [f32; 2], [f32; 2])>,
}

impl Projector {
    pub fn new(cam: &Camera, w: usize, h: usize) -> Projector {
        let aspect = w as f32 / h as f32;
        let fwd = (cam.target - cam.position).normalize();
        let up0 = cam.up.unwrap_or(Vec3::Y);
        let right = up0.cross(fwd).normalize();
        let up = fwd.cross(right);
        let t = (cam.fov_deg.to_radians() * 0.5).tan();
        let (hx, hy) = if cam.fov_horizontal && !crate::envflag::flag("REBORN_FOVDIAG") {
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
        let lens = (cam.fov_horizontal && cam.ortho.is_none() && !crate::envflag::flag("REBORN_FOVDIAG")).then(|| {
            // The file's doubles, unless the app has changed the value since.
            let or = |hi: Option<f64>, now: f32| hi.filter(|v| *v as f32 == now).unwrap_or(now as f64);
            let fov = cam.hi.map(|h| h.fov).filter(|f| (f.to_degrees() as f32 - cam.fov_deg).abs() < 1e-4).unwrap_or((cam.fov_deg as f64).to_radians());
            let (zx, zy) = (or(cam.hi.map(|h| h.zoom.0), cam.zoom.0), or(cam.hi.map(|h| h.zoom.1), cam.zoom.1));
            let (px, py) = (or(cam.hi.map(|h| h.pan.0), cam.pan.0), or(cam.hi.map(|h| h.pan.1), cam.pan.1));
            // On a film of so many hundred-thousandths (0x52e150; pendulum's grid from above, its line
            // ends to the last bit: real/vgb). REBORN_LENS_UNIT: on one of 1, as before.
            let film = if crate::envflag::flag("REBORN_LENS_UNIT") { 1.0 } else {
                let v = cam.hi.map_or(if cam.fov_deg < 11.0 && fwd.y < -0.9999 { 5.0 } else { 1.0 }, |h| h.film);
                1e-5 * if v.is_finite() && v > 0.0 { v } else { 1.0 }
            };
            let (sx, sy) = ((film * (w as f64 / h as f64)) as f32, film as f32);
            let f = (sx as f64 * 0.5 / (fov * 0.8 * 0.5).tan()) as f32;
            let inv = |z: f64| (1.0 / z as f32 as f64) as f32;
            (f, [inv(zx * sx as f64), inv(zy * sy as f64)], [(px * w as f64) as f32, (py * h as f64) as f32])
        });
        Projector {
            lens,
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
            near: 0.01,
            hi: cam.hi.filter(|_| cam.ortho.is_none()).map(|h| {
                // A camera that tracks an object is aimed with plain world up, not square to the
                // view: real calib1 opens looking down at its sphere (real/cl1 s0), where taking
                // that up as it was drew the horizon across the middle. REBORN_WIRE_RAWUP.
                let (mut r, mut up) = (h.up.cross(h.fwd), h.up);
                if h.up.dot(h.fwd).abs() > 1e-9 && !crate::envflag::flag("REBORN_WIRE_RAWUP") {
                    r = r.normalize_or_zero();
                    up = h.fwd.cross(r);
                }
                [r, up, h.fwd].map(|a| (a, -(h.pos.x * a.x + h.pos.y * a.y + h.pos.z * a.z)))
            }),
        }
    }

    /// `point` worked in doubles from the camera's own doubles, for the places where the
    /// original's rounding shows. Its view matrix is in doubles and a new document's camera is
    /// not exactly diagonal: the matrix read live (real/np_new, view +0x148) has 0.7071067811866524
    /// and 0.7071067811864427 where sin and cos of 45 degrees would be equal, the same doubles the
    /// scene files carry. A point on the diagonal plane through the camera then projects a
    /// hair (1e-11 px) to one side of the document's centre column instead of onto it, and the
    /// handle's floor + 1 lands a pixel apart: of a new ellipsoid's four handles on that plane
    /// the two far corners sit at x 700 and the rest at 701 (real/keyind2 s1). In singles all
    /// four project to exactly 240.0. None when the camera has no doubles (moved in the app).
    pub fn point_hi(&self, p: Vec3) -> Option<(f64, f64)> {
        let m = self.hi.as_ref()?;
        let c = m.map(|(a, t)| (p.x as f64 * a.x + p.y as f64 * a.y + p.z as f64 * a.z) + t);
        if c[2] < self.near as f64 {
            return None;
        }
        let sx = c[0] / c[2] / self.hx as f64 - self.pan.0 as f64;
        let sy = c[1] / c[2] / self.hy as f64 - self.pan.1 as f64;
        Some(((sx + 1.0) * 0.5 * self.w as f64, (1.0 - sy) * 0.5 * self.h as f64))
    }

    /// Camera-space point (x right, y up, z forward).
    fn cam(&self, p: Vec3) -> Vec3 {
        if let Some(m) = self.hi.as_ref().filter(|_| !crate::envflag::flag("REBORN_WIRE_CAMF32")) {
            let c = m.map(|(a, t)| (p.x as f64 * a.x + p.y as f64 * a.y + p.z as f64 * a.z) + t);
            return Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32);
        }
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

    /// As `segment`, recording the clipped ends' camera depths for REBORN_WIRE_DEPTHDUMP.
    fn segment_z(&self, a: Vec3, b: Vec3, exact: Option<(glam::DVec3, glam::DVec3)>) -> Option<((f32, f32), (f32, f32))> {
        let r = match exact {
            Some((p, q)) => self.segment64(p, q)?,
            None => self.segment(a, b)?,
        };
        let (za, zb) = (self.cam(a).z.max(self.near), self.cam(b).z.max(self.near));
        DEPTH.with(|d| d.borrow_mut().1 = [r.0 .0, r.0 .1, r.1 .0, r.1 .1, za, zb]);
        Some(r)
    }

    /// The same projection with another near clipping distance.
    pub fn with_near(mut self, near: f32) -> Projector {
        self.near = near;
        self
    }

    /// Project a world point; None behind the near plane.
    pub fn point(&self, p: Vec3) -> Option<(f32, f32)> {
        let c = self.cam(p);
        (self.ortho.is_some() || c.z >= self.near).then(|| self.screen(c))
    }

    /// `segment` as the original works it: in doubles to the end, then one rounding to singles
    /// (0x5d3255..0x5d3587). It shows on lines of exactly 45 degrees, where a last digit makes the line
    /// go by its rows or by its columns (0x5e14f4): the ground's in the side views (real/op_rendertut s2).
    fn segment64(&self, a: glam::DVec3, b: glam::DVec3) -> Option<((f32, f32), (f32, f32))> {
        use glam::DVec3;
        let cam = |p: DVec3| match self.hi.as_ref().filter(|_| !crate::envflag::flag("REBORN_WIRE_CAMF32")) {
            Some(m) => DVec3::from_array(m.map(|(a, t)| (p.x * a.x + p.y * a.y + p.z * a.z) + t)),
            None => {
                let d = p - self.pos.as_dvec3();
                DVec3::new(d.dot(self.right.as_dvec3()), d.dot(self.up.as_dvec3()), d.dot(self.fwd.as_dvec3()))
            }
        };
        let (w, h) = (self.w as f64, self.h as f64);
        let screen = |c: DVec3| -> (f32, f32) {
            if let Some((f, z, pan)) = self.lens {
                let k = f as f64 / c.z;
                let at = |v: f64, n: f64, z: f32| v * k * (n * z as f64);
                return ((((w * 0.5) as f32 as f64 + at(c.x, w, z[0])) + pan[0] as f64) as f32, (((h * 0.5) as f32 as f64 - at(c.y, h, z[1])) + pan[1] as f64) as f32);
            }
            let (sx, sy) = match self.ortho {
                Some(hh) => (c.x / (hh as f64 * w / h), c.y / hh as f64),
                None => (c.x / c.z / self.hx as f64 - self.pan.0 as f64, c.y / c.z / self.hy as f64 - self.pan.1 as f64),
            };
            (((sx + 1.0) * 0.5 * w) as f32, ((1.0 - sy) * 0.5 * h) as f32)
        };
        let (mut ca, mut cb) = (cam(a), cam(b));
        let near = self.near as f64;
        if self.ortho.is_none() {
            if ca.z < near && cb.z < near {
                return None;
            }
            if ca.z < near {
                ca += (cb - ca) * ((near - ca.z) / (cb.z - ca.z));
            } else if cb.z < near {
                cb += (ca - cb) * ((near - cb.z) / (ca.z - cb.z));
            }
        }
        Some((screen(ca), screen(cb)))
    }

    /// Project a world segment, clipped against the near plane.
    pub fn segment(&self, a: Vec3, b: Vec3) -> Option<((f32, f32), (f32, f32))> {
        if !crate::envflag::flag("REBORN_WIRE_SCREEN32") {
            return self.segment64(a.as_dvec3(), b.as_dvec3());
        }
        let (mut ca, mut cb) = (self.cam(a), self.cam(b));
        if self.ortho.is_some() {
            return Some((self.screen(ca), self.screen(cb)));
        }
        let near = self.near;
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

/// How lines are put down: Bryce's anti-aliased half-opacity strokes, or solid one-pixel ones.
#[derive(Clone, Copy)]
struct Pen {
    aa: bool,
    alpha: f32,
    /// Keep each pixel's strongest coverage instead of blending over it (strokes of one object).
    max: bool,
    /// Dashed: two pixels on, two off along the major axis, counted from the line's start.
    /// Dashes: this many pixels on, then as many off (0: solid).
    dash: u8,
}

thread_local! {
    /// Set while drawing over the document's own paper (`WireStyle::paper_bg`): opaque pixels take
    /// Bryce's integer blend.
    static ON_PAPER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// `WireStyle::plain` while drawing.
    static PLAIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// REBORN_WIRE_DEPTHDUMP measuring aid: per-pixel camera depth of the last stroke plotted, and the
    /// current segment's screen ends and depths.
    static DEPTH: std::cell::RefCell<(Vec<f32>, [f32; 6])> = const { std::cell::RefCell::new((Vec::new(), [0.0; 6])) };
}

/// Blend colour `c` at opacity `a` over the pixel (straight alpha, "over"): the buffer starts transparent
/// and the workspace composites it onto the paper, so overlapping strokes darken as they do in Bryce.
fn plot(px: &mut [[u8; 4]], w: usize, h: usize, x: i32, y: i32, c: [u8; 4], a: f32, max: bool) {
    if x < 0 || y < 0 || x as usize >= w || y as usize >= h || a <= 0.0 {
        return;
    }
    DEPTH.with(|d| {
        let mut d = d.borrow_mut();
        if d.0.len() == w * h {
            let [ax, ay, bx, by, za, zb] = d.1;
            let (vx, vy) = (bx - ax, by - ay);
            let t = (((x as f32 - ax) * vx + (y as f32 - ay) * vy) / (vx * vx + vy * vy).max(1e-6)).clamp(0.0, 1.0);
            d.0[y as usize * w + x as usize] = 1.0 / ((1.0 - t) / za.max(1e-6) + t / zb.max(1e-6));
        }
    });
    let d = &mut px[y as usize * w + x as usize];
    // Over the paper itself Bryce blends each pixel in integers, d += ((c - d) * a) >> 8 with a
    // the stroke's weight of 256 (0x5e1020 / 0x5e0b60, see `line`): the shift floors, so every
    // darkening step loses its fraction. Blending into a transparent layer rounded instead left
    // dense wire 1 to 3 levels lighter than real wherever lines cross (calypso: 26883 pixels +1,
    // 7839 +2 against 247 -1).
    if !max && d[3] == 255 && ON_PAPER.with(|o| o.get()) {
        let ai = (a * 256.0) as i32;
        if crate::envflag::flag("REBORN_WIRE_CHANBLEND") {
            for k in 0..3 {
                let v = d[k] as i32;
                d[k] = (v + (((c[k] as i32 - v) * ai) >> 8)).clamp(0, 255) as u8;
            }
        } else {
            let pack = |p: [u8; 4]| (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
            let r = bryce_blend(pack(*d), pack(c), ai);
            *d = [(r >> 16) as u8, (r >> 8) as u8, r as u8, 255];
        }
        return;
    }
    let da = d[3] as f32 / 255.0;
    if max {
        if a > da {
            *d = [c[0], c[1], c[2], (a * 255.0).round() as u8];
        }
        return;
    }
    let oa = a + da * (1.0 - a);
    for k in 0..3 {
        d[k] = ((c[k] as f32 * a + d[k] as f32 * da * (1.0 - a)) / oa).round().clamp(0.0, 255.0) as u8;
    }
    d[3] = (oa * 255.0).round() as u8;
}

/// One pixel of Bryce's line blend (0x5e1230.. in the x-major body, the same at its end pixels
/// and in the y-major twin): 0x00RRGGBB words, two channels at a time in 0xff00ff pairs (R with B,
/// then G with the empty top byte): pair + (((colour pair - pixel pair) * weight) >> 8) in 32-bit
/// signed arithmetic, R and B kept from the first, G from the second. A negative low channel
/// borrows from the high one, so R can come out one lower than a channel-by-channel blend. Weight
/// 0 leaves the pixel, 256 writes the colour. REBORN_WIRE_CHANBLEND: per channel.
fn bryce_blend(d: u32, c: u32, a: i32) -> u32 {
    if a <= 0 {
        return d;
    }
    if a == 256 {
        return c;
    }
    let (lo_d, lo_c) = ((d & 0xff00ff) as i32, (c & 0xff00ff) as i32);
    let lo = (lo_c.wrapping_sub(lo_d).wrapping_mul(a) >> 8).wrapping_add(lo_d) as u32;
    let (hi_d, hi_c) = (((d >> 8) & 0xff00ff) as i32, ((c >> 8) & 0xff00ff) as i32);
    let hi = (hi_c.wrapping_sub(hi_d).wrapping_mul(a) >> 8).wrapping_add(hi_d) as u32;
    (lo & 0xff00ff) | ((hi << 8) & !0xff00ff)
}

/// Whether lines are drawn with Bryce's own rasteriser (see `line`). REBORN_WIRE_OLDRASTER: ours.
pub fn bryce_raster() -> bool {
    !crate::envflag::flag("REBORN_WIRE_OLDRASTER")
}

/// Bryce's 2D line clip (0x5e0860, called from 0x5d33c0 before the rasteriser): Cohen-Sutherland
/// on x in [1, w - 2], y in [1, h - 2] in single floats, outcodes 2 / 1 for x below / above and
/// 4 / 8 for y, the end clipped in the order x < 1, x > max, y > max, y < 1, at most eight rounds.
/// So a line lying on the view's first or last two rows or columns is not drawn: real lighttut's
/// Director's View shows nothing of the camera's far rectangle, which falls on the view border.
fn clip2d(mut a: (f32, f32), mut b: (f32, f32), w: usize, h: usize) -> Option<((f32, f32), (f32, f32))> {
    let (xm, ym) = ((w as f32) - 2.0, (h as f32) - 2.0);
    let code = |p: (f32, f32)| -> u8 {
        let mut c = if p.0 > xm { 1 } else if p.0 < 1.0 { 2 } else { 0 };
        c |= if p.1 > ym { 8 } else if p.1 < 1.0 { 4 } else { 0 };
        c
    };
    // One rounding at the end, as with the original's x87 stack (0x5e09c2..0x5e09d7).
    let cut = |m: f32, a: f32, b: f32, p: f32, q: f32| ((q as f64 - p as f64) * (m as f64 - a as f64) / (b as f64 - a as f64) + p as f64) as f32;
    let (mut ca, mut cb) = (code(a), code(b));
    let mut n = 0;
    while ca | cb != 0 {
        n += 1;
        if n > 8 || ca & cb != 0 {
            return None;
        }
        if ca == 0 {
            std::mem::swap(&mut a, &mut b);
            std::mem::swap(&mut ca, &mut cb);
        }
        if ca & 2 != 0 {
            if b.0 != a.0 {
                a.1 = cut(1.0, a.0, b.0, a.1, b.1);
            }
            a.0 = 1.0;
        } else if ca & 1 != 0 {
            if b.0 != a.0 {
                a.1 = cut(xm, a.0, b.0, a.1, b.1);
            }
            a.0 = xm;
        } else if ca & 8 != 0 {
            if b.1 != a.1 {
                a.0 = cut(ym, a.1, b.1, a.0, b.0);
            }
            a.1 = ym;
        } else if ca & 4 != 0 {
            if b.1 != a.1 {
                a.0 = cut(1.0, a.1, b.1, a.0, b.0);
            }
            a.1 = 1.0;
        }
        ca = code(a);
    }
    Some((a, b))
}

/// Bryce's anti-aliased line in a picture of its own (the Motion Lab's curves), at its half
/// strength; `dash` as `Pen::dash`.
pub fn smooth_line(px: &mut [[u8; 4]], w: usize, h: usize, a: (f32, f32), b: (f32, f32), c: [u8; 4], dash: u8) {
    line(px, w, h, Pen { aa: true, alpha: 0.5, max: false, dash }, a, b, c);
}

fn line(px: &mut [[u8; 4]], w: usize, h: usize, pen: Pen, a: (f32, f32), b: (f32, f32), c: [u8; 4]) {
    // REBORN_WIRE_NOCLIP2D: no clip, every pixel inside the image is drawn.
    let (a, b) = if pen.aa && bryce_raster() && !crate::envflag::flag("REBORN_WIRE_NOCLIP2D") {
        match clip2d(a, b, w, h) {
            Some(s) => s,
            None => return,
        }
    } else {
        (a, b)
    };
    if crate::envflag::flag("REBORN_WIRE_LINEDUMP") {
        // Measuring aid: each clipped line's ends, as real's 0x5e1490 arguments (rasprobe3.sh).
        // REBORN_WIRE_LINEDUMP=9: every digit of the f32 ends (real/rasall3.sh prints %.9g).
        if std::env::var("REBORN_WIRE_LINEDUMP").as_deref() == Ok("9") {
            eprintln!("line {:?} {:?} {:?} {:?} c {:02x}{:02x}{:02x}", a.0, a.1, b.0, b.1, c[0], c[1], c[2]);
        } else {
            eprintln!("line {:.3} {:.3} {:.3} {:.3} c {:02x}{:02x}{:02x}", a.0, a.1, b.0, b.1, c[0], c[1], c[2]);
        }
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    // The view's smoothing off (+0x1dc, 0x5d356b): the plain line of 0x5e1620 (y-major) and
    // 0x5e0af0 (x-major), one pixel of the colour itself a step, no dashes, the same 16.16 ends.
    if pen.aa && PLAIN.with(|p| p.get()) {
        let steep = dy.abs() >= dx.abs();
        if dx == 0.0 && dy == 0.0 || dx.abs().max(dy.abs()) > 8192.0 {
            return;
        }
        let (mut a, mut b) = if steep { ((a.1, a.0), (b.1, b.0)) } else { (a, b) };
        if a.0 > b.0 {
            std::mem::swap(&mut a, &mut b);
        }
        const S: f32 = 65536.0;
        let slope = (((b.1 - a.1) as f64 / (b.0 - a.0) as f64) * S as f64) as i64;
        let (x0, x1, mut yy) = ((a.0 * S) as i64, (b.0 * S) as i64, (a.1 * S) as i64);
        for k in 0..=(x1 - x0) >> 16 {
            let (m, n) = (((x0 >> 16) + k) as i32, (yy >> 16) as i32);
            let (x, y) = if steep { (n, m) } else { (m, n) };
            plot(px, w, h, x, y, c, 1.0, false);
            yy += slope;
        }
        return;
    }
    // Negative members' dash (2) is the same line-drawer mask (see below), counted from the
    // segment's far end: real arrangingobjectscompleted's umbrella, whose negative Cone 2 lies
    // over the positive Cone 1, matches pixel for pixel this way (745 pixels off by over 40
    // before, none after). REBORN_WIRE_NEGWU: their dashes from the Wu line's start, as before.
    // The camera's dotted rays (dash 1) likewise: real arrangingobjectscompleted's camera rays light
    // the other pixel of each pair from ours before (mask 1 on the pixels still to go).
    // REBORN_WIRE_CAMWU: the camera's dots from the Wu line's start, as before.
    let mask_ok = pen.dash == 0
        || pen.dash >= 4
        || (pen.dash == 2 && !crate::envflag::flag("REBORN_WIRE_NEGWU"))
        || (pen.dash == 1 && !crate::envflag::flag("REBORN_WIRE_CAMWU"));
    if pen.aa && bryce_raster() && mask_ok {
        // Bryce's own anti-aliased line (0x5e1490: x-major 0x5e1020, y-major 0x5e0b60), in 16.16
        // fixed point (scale at 0x6379a0): ends ordered along the major axis; the first pixel,
        // floor(x0), gets the stroke split between rows floor(y0) / +1 by y0's fraction, times the
        // gap ceil(x0) - x0; then one pixel per unit step with y advanced by the slope, split as
        // (255 - f) / 2 and f / 2 of 256 (f the fraction's top byte); then the last pixel weighted
        // by x1 - floor(x1). So the ends of a polyline's segments share their pixel instead of each
        // drawing it. Every pixel is blended straight into the image: d += (c - d) * a / 256.
        // REBORN_WIRE_OLDRASTER: our earlier Wu line (full end pixels, coverage times the pen alpha).
        let steep = dy.abs() >= dx.abs();
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        let (mut a, mut b) = if steep { ((a.1, a.0), (b.1, b.0)) } else { (a, b) };
        if a.0 > b.0 {
            std::mem::swap(&mut a, &mut b);
        }
        if b.0 - a.0 > 8192.0 {
            return;
        }
        const S: f32 = 65536.0;
        let slope = (((b.1 - a.1) as f64 / (b.0 - a.0) as f64) * S as f64) as i64;
        let x0 = (a.0 * S) as i64;
        let x1 = (b.0 * S) as i64;
        let mut yy = (a.1 * S) as i64;
        let fl = |v: i64| v & !0xffff;
        let mut col = x0 >> 16;
        let mut put = |col: i64, row: i64, al: i64| {
            if al > 0 {
                let (x, y) = if steep { (row as i32, col as i32) } else { (col as i32, row as i32) };
                plot(px, w, h, x, y, c, al as f32 / 256.0 * (pen.alpha / 0.5), false);
            }
        };
        let gap = fl(x0 + 0xffff) - x0;
        if gap > 0 {
            let fy = yy - fl(yy);
            put(col, yy >> 16, ((0x10000 - fy) >> 2) * (gap >> 2) >> 21);
            put(col, (yy >> 16) + 1, (fy >> 2) * (gap >> 2) >> 21);
        }
        col += 1;
        yy += slope;
        let n = (fl(x1) - fl(x0 + 0xffff)) >> 16;
        // A dash mask (pen.dash >= 4, the line drawer's word +8) skips the body pixels whose count
        // of pixels still to go has a mask bit set (0x5e1226 / its y-major twin); the end pixels
        // are always drawn.
        for left in (1..=n.max(0)).rev() {
            if pen.dash == 0 || left & pen.dash as i64 == 0 {
                let f8 = (yy - fl(yy)) >> 8;
                put(col, yy >> 16, (0xff - f8) >> 1);
                put(col, (yy >> 16) + 1, f8 >> 1);
            }
            col += 1;
            yy += slope;
        }
        let gap = x1 - fl(x1);
        if gap >= 0 {
            let fy = yy - fl(yy);
            put(col, yy >> 16, ((0x10000 - fy) >> 2) * (gap >> 2) >> 21);
            put(col, (yy >> 16) + 1, (fy >> 2) * (gap >> 2) >> 21);
        }
        return;
    }
    if pen.aa {
        // Wu line: each step along the major axis splits the stroke between the two pixels it straddles
        // (real wireframe, calypso purple grid: rows 721/722 at 0.21 + 0.35 of the family colour, a
        // centred row at 0.5: (158, 111, 171) over paper 222 for family 0x640080).
        let steep = dy.abs() > dx.abs();
        let (mut a, mut b) = if steep { ((a.1, a.0), (b.1, b.0)) } else { (a, b) };
        if a.0 > b.0 {
            std::mem::swap(&mut a, &mut b);
        }
        let len = b.0 - a.0;
        if len > 8192.0 {
            return;
        }
        let grad = if len > 1e-6 { (b.1 - a.1) / len } else { 0.0 };
        // Pixel k is centred on coordinate k (real duck: the horizon at y 552.0 fills row 552 alone,
        // where centres at k + 0.5 split it between rows 551 and 552). REBORN_WIRE_HALFPX: centres at
        // k + 0.5.
        let o = if crate::envflag::flag("REBORN_WIRE_HALFPX") { 0.5 } else { 0.0 };
        let x0 = (a.0 - o).round() as i32;
        let x1 = (b.0 - o).round() as i32;
        for x in x0..=x1 {
            if pen.dash > 0 && (x - x0).rem_euclid(2 * pen.dash as i32) >= pen.dash as i32 {
                continue;
            }
            let yf = a.1 + grad * (x as f32 + o - a.0) - o;
            let yi = yf.floor();
            let f = yf - yi;
            let (p, q) = (yi as i32, yi as i32 + 1);
            if steep {
                plot(px, w, h, p, x, c, pen.alpha * (1.0 - f), pen.max);
                plot(px, w, h, q, x, c, pen.alpha * f, pen.max);
            } else {
                plot(px, w, h, x, p, c, pen.alpha * (1.0 - f), pen.max);
                plot(px, w, h, x, q, c, pen.alpha * f, pen.max);
            }
        }
        return;
    }
    let n = dx.abs().max(dy.abs()).ceil().min(4096.0) as i32;
    if n <= 0 {
        return;
    }
    for i in 0..=n {
        if pen.dash > 0 && i % (2 * pen.dash as i32) >= pen.dash as i32 {
            continue;
        }
        let t = i as f32 / n as f32;
        let (x, y) = ((a.0 + dx * t) as i32, (a.1 + dy * t) as i32);
        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
            px[y as usize * w + x as usize] = c;
        }
    }
}

/// A shape's local bounding box, from its wireframe outline (None for infinite planes).
pub fn local_bounds(shape: &Shape) -> Option<(Vec3, Vec3)> {
    if matches!(shape, Shape::Plane { .. }) {
        return None;
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for (a, b) in outline(shape) {
        lo = lo.min(a).min(b);
        hi = hi.max(a).max(b);
    }
    (lo.x <= hi.x).then_some((lo, hi))
}

/// Whether square spotlights and parallel lights are drawn and boxed as real Bryce does (below).
/// REBORN_WIRE_OLDSQUARE: a square spotlight as a spotlight, a parallel light as a star, as before.
pub fn square_lights() -> bool {
    !crate::envflag::flag("REBORN_WIRE_OLDSQUARE")
}

/// A light's matrix and centre as Bryce's box functions take them (br3's `*_light_points`): an
/// imported light's record matrix and centre; a light made in the app has the identity there and
/// takes its position, turned as its beam is, at the size a new one has in real Bryce (duck,
/// fitprobe8.sh: boxes (-1, 2, -1) .. (1, 4, 1) radial, (-1, 1, -1) .. (1, 4, 1) spotlight, from
/// the identity; (-1, 1.25, -1) .. (1, 4.25, 1) square spotlight and parallel light, from twice it).
pub fn light_record(l: &crate::scene::Light) -> (Mat3, Vec3) {
    let (mw, c) = l.mat_frame;
    if (mw, c) != (Mat3::IDENTITY, Vec3::ZERO) && mw.is_finite() && mw.determinant().abs() > crate::scene::tiny_det() {
        return (mw, c);
    }
    let rot = l.cone.map(|(to_local, _)| to_local).filter(|m| m.determinant().abs() > crate::scene::tiny_det()).map_or(Mat3::IDENTITY, |m| m.inverse());
    let big = square_lights() && matches!(l.kind, LightKind::SquareSpot | LightKind::Parallel);
    (if big { rot * 2.0 } else { rot }, l.position)
}

/// A light's box as the wireframe shows it: world = m * local + t over the unit cube (half-size 0.5).
/// Real Bryce, new lights in the duck scene (created at (0, 3, 0)): a radial light's box is
/// 2 x 2 x 2 around the light; a spotlight's is 2 x 3 x 2 from y 1 to 4
/// with the light a third of the way down from the apex. Square spotlights and parallel lights
/// (created at (0, 3.25, 0)): 2 x 3 x 2 from y 1.25 to 4.25, the light a third of the way down:
/// the box of their box points (record cube and (0, -1, 0)).
pub fn light_frame(l: &crate::scene::Light) -> (Mat3, Vec3) {
    // The record's cube is half a radial or spot light's size (br3 builds the lit volume from
    // twice the matrix), and a spotlight's box is half as tall again below its cone, as a new one's
    // is. Real calypso, Cone Light 6: a white pyramid from the apex down the height and width of
    // our 2 x 2 x 2 volume cone, its axis drawn on below the base. REBORN_WIRE_LIGHTREC: the
    // record's cube as it is.
    let (mw, c) = light_record(l);
    if l.mat_frame != (Mat3::IDENTITY, Vec3::ZERO) && crate::envflag::flag("REBORN_WIRE_LIGHTREC") {
        return (mw, c);
    }
    match l.kind {
        LightKind::SquareSpot | LightKind::Parallel if square_lights() => (mw * Mat3::from_diagonal(Vec3::new(1.0, 1.5, 1.0)), c - mw * Vec3::new(0.0, 0.25, 0.0)),
        _ if l.cone.is_some() => (mw * Mat3::from_diagonal(Vec3::new(2.0, 3.0, 2.0)), c - mw * Vec3::new(0.0, 0.5, 0.0)),
        _ => (mw * 2.0, c),
    }
}

/// A light's wireframe in its box's local frame (see `light_frame`). Real captures, duck scene:
/// a spotlight is a four-sided pyramid from the apex at the top centre to a base two thirds of the
/// way down, corners toward the box's corners at a third of its width (yellow pixels: apex (624,
/// 501), base row 603 spanning x 578..672 in a box whose diagonal spans 553..696), with its axis
/// drawn on to the box's bottom (x 624 down to row 653); a radial light is a coarse sphere filling
/// its box.
fn light_outline(l: &crate::scene::Light) -> Vec<(Vec3, Vec3)> {
    let mut s = Vec::new();
    // Square spotlight and parallel light, real duck (pl_sq, pl_par): the record cube is the top two
    // thirds of the box (local y -1/6 .. 1/2). A square spotlight is a pyramid from the apex at the
    // top centre to the cube's four bottom corners; a parallel light is the cube itself. Both have
    // their axis drawn on to the box's bottom, the spotlight's from the apex, the parallel light's
    // from the cube's centre (the box points (0, 0, 0) and (0, -1, 0)).
    if square_lights() && matches!(l.kind, LightKind::SquareSpot | LightKind::Parallel) {
        let y0 = -1.0 / 6.0;
        let base = [Vec3::new(-0.5, y0, -0.5), Vec3::new(0.5, y0, -0.5), Vec3::new(0.5, y0, 0.5), Vec3::new(-0.5, y0, 0.5)];
        let bottom = Vec3::new(0.0, -0.5, 0.0);
        if l.kind == LightKind::SquareSpot {
            let apex = Vec3::new(0.0, 0.5, 0.0);
            for k in 0..4 {
                s.push((apex, base[k]));
                s.push((base[k], base[(k + 1) % 4]));
            }
            // The axis starts at the light's centre, a third of the way down the box, as the
            // other lights' do, not at the apex: real duck, a new square spotlight selected
            // (real/spot_s s2), has bare paper on the centre line from the apex at screen
            // y 491 down to 540 and the line from 541 on. REBORN_WIRE_SQAXIS_APEX: from the
            // apex, as before.
            let from = if crate::envflag::flag("REBORN_WIRE_SQAXIS_APEX") { apex } else { Vec3::new(0.0, 1.0 / 6.0, 0.0) };
            s.push((from, bottom));
        } else {
            let top = base.map(|p| Vec3::new(p.x, 0.5, p.z));
            for k in 0..4 {
                s.push((base[k], base[(k + 1) % 4]));
                s.push((top[k], top[(k + 1) % 4]));
                s.push((base[k], top[k]));
            }
            s.push((Vec3::new(0.0, 1.0 / 6.0, 0.0), bottom));
        }
        return s;
    }
    // Real statue, both cone lights (gdb, segments at 0x5d322b, segprobe.sh): 13 segments, in the
    // record frame (light at the origin) a hexagon of radius 1 at y -1 with vertices
    // (sin 60k, -1, cos 60k), each vertex joined to the next and to the apex (0, 1, 0), then the axis
    // (0, 0, 0) .. (0, -2, 0); here in the box frame (x, z halved, y (r + 0.5) / 3).
    // REBORN_WIRE_SQUARECONE: the four-sided pyramid fitted to the duck capture before.
    if l.cone.is_some() && !crate::envflag::flag("REBORN_WIRE_SQUARECONE") {
        let apex = Vec3::new(0.0, 0.5, 0.0);
        let h = |k: usize| {
            let a = (k % 6) as f32 * std::f32::consts::FRAC_PI_3;
            Vec3::new(a.sin() * 0.5, -1.0 / 6.0, a.cos() * 0.5)
        };
        for k in 0..6 {
            s.push((h(k), h(k + 1)));
            s.push((h(k), apex));
        }
        s.push((Vec3::new(0.0, 1.0 / 6.0, 0.0), Vec3::new(0.0, -0.5, 0.0)));
    } else if l.cone.is_some() {
        let apex = Vec3::new(0.0, 0.5, 0.0);
        let (y, r) = (-1.0 / 6.0, 1.0 / 3.0);
        let base = [Vec3::new(-r, y, -r), Vec3::new(r, y, -r), Vec3::new(r, y, r), Vec3::new(-r, y, r)];
        for k in 0..4 {
            s.push((apex, base[k]));
            s.push((base[k], base[(k + 1) % 4]));
        }
        s.push((apex, Vec3::new(0.0, -0.5, 0.0)));
    } else {
        use std::f32::consts::{PI, TAU};
        let p = |lat: f32, lon: f32| Vec3::new(lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin()) * 0.5;
        // Six meridians half a step off the axes and parallels every 30 degrees, joined straight
        // between meridians. Mean difference from the real new radial light over its box: 3.4 for 6
        // meridians x 6 bands; 6.8 for 8 x 6, 6.3 for 4 x 6, 7.4 for 6 x 4, 8.3 for 12 x 6.
        // REBORN_WIRE_LIGHTSPH=<meridians>,<bands> for other counts.
        let n: Vec<usize> = std::env::var("REBORN_WIRE_LIGHTSPH").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
        let (nm, nb) = (n.first().copied().unwrap_or(6).max(3), n.get(1).copied().unwrap_or(6).max(2));
        let lon = |k: usize| (k as f32 + 0.5) / nm as f32 * TAU;
        let lat = |j: usize| -PI / 2.0 + j as f32 * PI / nb as f32;
        for k in 0..nm {
            for j in 0..nb {
                s.push((p(lat(j), lon(k)), p(lat(j + 1), lon(k))));
                if j > 0 {
                    s.push((p(lat(j), lon(k)), p(lat(j), lon(k + 1))));
                }
            }
        }
    }
    s
}

/// The eight world corners of a light's box (bit 0 = +x, bit 1 = +y, bit 2 = +z).
pub fn light_box(l: &crate::scene::Light) -> [Vec3; 8] {
    // A radial light's box is world-aligned round its ball: real duck's new radial light turned 30
    // degrees about y (real/lm8 s5) shows its lines turned and the box as it was. REBORN_LIGHTBOX_OWN:
    // turned with it.
    if l.kind == LightKind::Radial && !crate::envflag::flag("REBORN_LIGHTBOX_OWN") {
        let (mw, c) = light_record(l);
        // The box of 25 x 24 points on the ball (0x59e630), a little within it where it is turned
        // or stretched (real/cs5 s7). REBORN_LIGHTBOX_EXACT: the ball's own, as before.
        if !crate::envflag::flag("REBORN_LIGHTBOX_EXACT") {
            let (lo, hi) = crate::br3::sphere_light_points(mw, c).iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), q| (a.min(*q), b.max(*q)));
            return std::array::from_fn(|k| Vec3::new(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z }));
        }
        let r = mw.transpose();
        let h = Vec3::new(r.x_axis.length(), r.y_axis.length(), r.z_axis.length());
        return std::array::from_fn(|k| c + h * Vec3::new(if k & 1 == 0 { -1.0 } else { 1.0 }, if k & 2 == 0 { -1.0 } else { 1.0 }, if k & 4 == 0 { -1.0 } else { 1.0 }));
    }
    // A cone light's selection box is world-aligned around its cone (real statue, Spotlight 1
    // selected, gdb at 0x5d44f2..0x5d45db (box corners projected for 0x5ef749): x 4.906 .. 7.472,
    // y 5.538 .. 7.359, z -2.955 .. -1.005, the bounds of the apex (0, 1, 0), the axis end
    // (0, -2, 0) and the cross points at y -1 below, in the record frame, not the hexagon drawn).
    // Unturned, that is the 2 x 3 x 2 box of a new spotlight (duck). REBORN_LIGHTBOX_OWN:
    // the light's own turned box for cone lights too.
    if l.cone.is_some() && !(square_lights() && l.kind == LightKind::SquareSpot) && !crate::envflag::flag("REBORN_LIGHTBOX_OWN") {
        let (mw, c) = light_record(l);
        let (ax, ay, az) = (mw.x_axis, mw.y_axis, mw.z_axis);
        let ends = [c + ay, c - ay * 2.0];
        let centre = c - ay;
        // Not the whole circle at y -1 but its four cross points (+-1, -1, 0), (0, -1, +-1): with
        // the light's matrix as real holds it (gdb, matrix stack at view +0xc4 when its lines are
        // added: origin (6.614782, 6.892208, -2.205331)), these six points give real statue's box
        // edges (boxw.sh, adds 0x5d44f2..0x5d45db) to 4e-6, the circle misses by 0.0027.
        // REBORN_LIGHTBOX_CIRCLE: the whole circle.
        let (lo, hi) = if crate::envflag::flag("REBORN_LIGHTBOX_CIRCLE") {
            let r = Vec3::new(Vec3::new(ax.x, az.x, 0.0).length(), Vec3::new(ax.y, az.y, 0.0).length(), Vec3::new(ax.z, az.z, 0.0).length());
            (ends[0].min(ends[1]).min(centre - r), ends[0].max(ends[1]).max(centre + r))
        } else {
            // 24 points, 15 degrees apart (0x53bd62), which for statue's are the four at the ends.
            // REBORN_LIGHTBOX_EXACT: the four, as before.
            let n = if crate::envflag::flag("REBORN_LIGHTBOX_EXACT") { 4 } else { 24 };
            let pts: Vec<Vec3> = (0..n).map(|k| (k as f32 * 360.0 / n as f32).to_radians().sin_cos()).map(|(s, co)| centre + ax * s + az * co).collect();
            (pts.iter().fold(ends[0].min(ends[1]), |a, p| a.min(*p)), pts.iter().fold(ends[0].max(ends[1]), |a, p| a.max(*p)))
        };
        return std::array::from_fn(|k| Vec3::new(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z }));
    }
    // Square spotlights' and parallel lights' too, round the points of `square_light_points`: the
    // duck's skull made one of each, turned 68 degrees (real/cs7 s7, s11). REBORN_LIGHTBOX_SQOWN:
    // turned with the light, as before.
    if square_lights() && matches!(l.kind, LightKind::SquareSpot | LightKind::Parallel) && !crate::envflag::flag("REBORN_LIGHTBOX_OWN") && !crate::envflag::flag("REBORN_LIGHTBOX_SQOWN") {
        let (mw, c) = light_record(l);
        let v = crate::br3::square_light_points(mw, c);
        let (lo, hi) = v.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), q| (a.min(*q), b.max(*q)));
        return std::array::from_fn(|k| Vec3::new(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z }));
    }
    let (m, t) = light_frame(l);
    std::array::from_fn(|c| m * Vec3::new(if c & 1 == 0 { -0.5 } else { 0.5 }, if c & 2 == 0 { -0.5 } else { 0.5 }, if c & 4 == 0 { -0.5 } else { 0.5 }) + t)
}

/// A selected path's box: the world-aligned box round its drawn line (bit 0 = +x, bit 1 = +y,
/// bit 2 = +z), its handles drawn like an object's (real/pathlib2 s6: the box edge and corner
/// handles round "Path 2"). Round the line's points: an assumption, checked against the
/// handles real shows on screen.
pub fn path_box(p: &PathLine) -> Option<[Vec3; 8]> {
    // Real draws the box its record keeps at +0x28c / +0x2a4, centred on the path's origin
    // (real's own "Path 2": x -8.0344 .. 8.0344 where its nodes reach -8.0344 .. 7.7024), not
    // the curve's extent. Ours uses it while no node has been moved (what real does after a
    // node drag is not known). REBORN_PATHBOX_CURVE: the curve's extent, as before.
    if let (Some(b), true, false) = (p.stored_box, p.node_moved.iter().all(|v| *v == Vec3::ZERO), crate::envflag::flag("REBORN_PATHBOX_CURVE")) {
        return Some(b.map(|c| c + p.moved));
    }
    let (lo, hi) = p.points.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), q| (a.min(*q), b.max(*q)));
    (lo.x <= hi.x).then(|| std::array::from_fn(|c| Vec3::new(if c & 1 == 0 { lo.x } else { hi.x }, if c & 2 == 0 { lo.y } else { hi.y }, if c & 4 == 0 { lo.z } else { hi.z })))
}

/// The world-aligned box around the selected objects and the selected lights together (real
/// duck, two new radial lights and the objects added one by one with Shift held and Tab:
/// real/ml5 s5..s10, the handles go round everything selected).
pub fn selection_box_lights(scene: &Scene, selected: &[usize], as_box: &[usize], rest: &[(usize, Mat3)], lights: &[usize], grouped: &[usize], paths: &[[Vec3; 8]]) -> Option<[Vec3; 8]> {
    let mut boxes: Vec<[Vec3; 8]> = selection_box_with(scene, selected, as_box, rest, grouped).into_iter().collect();
    boxes.extend(lights.iter().filter_map(|&k| scene.lights.get(k)).map(light_box));
    boxes.extend(paths);
    if boxes.len() < 2 {
        return boxes.pop();
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in boxes.iter().flatten() {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    Some(std::array::from_fn(|c| Vec3::new(if c & 1 == 0 { lo.x } else { hi.x }, if c & 2 == 0 { lo.y } else { hi.y }, if c & 4 == 0 { lo.z } else { hi.z })))
}

/// The eight world corners of the selection's bounding box (bit 0 = +x, bit 1 = +y, bit 2 = +z): the
/// world-aligned box around the selected objects' own boxes. None with nothing
/// selected or only infinite planes.
pub fn selection_box(scene: &Scene, selected: &[usize], as_box: &[usize]) -> Option<[Vec3; 8]> {
    selection_box_with(scene, selected, as_box, &[], selected)
}

/// As `selection_box`, with the box of the objects in `rest` taken from the given matrix instead of
/// their own: an object turned to face its track object keeps the box it had before (real/targ1:
/// the new sphere's wire turns towards the duck, its handles stay where they were).
/// `grouped`: the selected objects inside selected groups, which count by the group's box. The
/// rest count beside the groups: calypso with everything selected has its handles round the
/// ground and the mountains as well as the dish groups (real/hg5 s1).
/// REBORN_GROUPSEL_ALONE: the groups' boxes alone, as before.
pub fn selection_box_with(scene: &Scene, selected: &[usize], as_box: &[usize], rest: &[(usize, Mat3)], grouped: &[usize]) -> Option<[Vec3; 8]> {
    selection_box_inner(scene, selected, as_box, rest, grouped, true, false)
}

/// One object's box in its own frame, not the world's: the frame of handles in Object Space.
pub fn object_frame_box(scene: &Scene, i: usize, as_box: &[usize], rest: &[(usize, Mat3)]) -> Option<[Vec3; 8]> {
    selection_box_inner(scene, &[i], as_box, rest, &[], true, true)
}

/// One object's own (turned) box around its outline, as the view fit takes it (real calypso's
/// fit loop, see the app's `fit_view`), not the world-aligned selection box.
pub fn object_own_box(scene: &Scene, i: usize) -> Option<[Vec3; 8]> {
    selection_box_inner(scene, &[i], &[], &[], &[], false, true)
}

/// How large a shape's own box is, unscaled: what Size in Object Attributes is counted in. Real
/// duck's skull reads 85.52, 80.94, 82.25 (real/au1 s2), its scale of 21.38 times the 4 x 3.786 x
/// 3.846 box of its record. REBORN_ATTR_SCALE: 1 for every shape (the scale alone), as before.
pub fn own_size(s: &Shape) -> Vec3 {
    if crate::envflag::flag("REBORN_ATTR_SCALE") {
        return Vec3::ONE;
    }
    let span = |v: &[Vec3]| v.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), q| (a.min(*q), b.max(*q)));
    let d = match s {
        Shape::Mesh(m) if m.primitive.is_none() => m.rec_bounds.unwrap_or_else(|| span(&m.verts)),
        Shape::Torus { .. } => crate::br3::primitive_box_points(s).map_or((Vec3::splat(-0.5), Vec3::splat(0.5)), |v| span(&v)),
        // A terrain's record box is 0.01 of its grid larger on each side: 128.01 for 128 and 32767.51
        // for 32767.5 (its rows are 1/256 and 1/65535). Real reads 163.71 for a scale of 15.98626
        // (real/ra2 s2). REBORN_ATTR_TERRAINBOX: without, as before.
        Shape::Terrain(t) if !crate::envflag::flag("REBORN_ATTR_TERRAINBOX") => {
            let r = 1.0 + 0.02 / t.field.res.max(1) as f32;
            return Vec3::new(r, 65535.02 / 65535.0, r);
        }
        _ => return Vec3::ONE,
    };
    let d = d.1 - d.0;
    Vec3::from_array(d.to_array().map(|v| if v.is_finite() && v > 1e-6 { v } else { 1.0 }))
}

/// The box Show As Box draws an object as, in its own frame: a mesh's as its record keeps it (real
/// duck's skull, real/au2 s4: turned with it, round it), a terrain's whole cube, else round its
/// outline. REBORN_ASBOX_UNIT: the unit cube for everything, as before.
fn shown_box(o: &crate::scene::Object) -> (Vec3, Vec3) {
    let unit = (Vec3::splat(-0.5), Vec3::splat(0.5));
    if crate::envflag::flag("REBORN_ASBOX_UNIT") {
        return unit;
    }
    match &o.shape {
        Shape::Terrain(_) => unit,
        Shape::Mesh(ms) if ms.rec_bounds.is_some() => ms.rec_bounds.unwrap_or(unit),
        s => {
            let v = outline(s);
            let (lo, hi) = v.iter().flat_map(|e| [e.0, e.1]).fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), q| (a.min(q), b.max(q)));
            if lo.x <= hi.x { (lo, hi) } else { unit }
        }
    }
}

fn selection_box_inner(scene: &Scene, selected: &[usize], as_box: &[usize], rest: &[(usize, Mat3)], grouped: &[usize], bryce: bool, own: bool) -> Option<[Vec3; 8]> {
    let mut boxes: Vec<[Vec3; 8]> = Vec::new();
    // A selected group (its bounding boxes are in the selection, numbered after the objects):
    // the handles sit on the outermost group's own box (real arrangingobjectscompleted, umbrella
    // group selected: the largest red box carries them).
    let first = scene.objects.len() + scene.wire_only.len().saturating_sub(scene.group_boxes);
    let group = selected
        .iter()
        .filter(|&&i| i >= first)
        .filter_map(|&i| scene.wire_only.get(i - scene.objects.len())?.xform.as_ref())
        .map(|x| (x.to_local.inverse(), x.origin))
        .max_by(|a, b| a.0.determinant().abs().total_cmp(&b.0.determinant().abs()));
    if let Some((m, t)) = group {
        let own: [Vec3; 8] = std::array::from_fn(|c| m * Vec3::new(if c & 1 == 0 { -0.5 } else { 0.5 }, if c & 2 == 0 { -0.5 } else { 0.5 }, if c & 4 == 0 { -0.5 } else { 0.5 }) + t);
        // REBORN_GROUPSEL_OWN: the group's own (tilted) box; default the world-aligned box around it.
        if crate::envflag::flag("REBORN_GROUPSEL_OWN") {
            return Some(own);
        }
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        let top_only = crate::envflag::flag("REBORN_GROUPSEL_TOP");
        for x in selected.iter().filter(|&&i| i >= first).filter_map(|&i| scene.wire_only.get(i - scene.objects.len())?.xform.as_ref()) {
            let (bm, bt) = (x.to_local.inverse(), x.origin);
            if top_only && (bm, bt) != (m, t) {
                continue;
            }
            for c in 0..8 {
                let p = bm * Vec3::new(if c & 1 == 0 { -0.5 } else { 0.5 }, if c & 2 == 0 { -0.5 } else { 0.5 }, if c & 4 == 0 { -0.5 } else { 0.5 }) + bt;
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        let all = std::array::from_fn(|c| Vec3::new(if c & 1 == 0 { lo.x } else { hi.x }, if c & 2 == 0 { lo.y } else { hi.y }, if c & 4 == 0 { lo.z } else { hi.z }));
        if crate::envflag::flag("REBORN_GROUPSEL_ALONE") || selected.iter().all(|i| *i >= first || grouped.contains(i)) {
            return Some(all);
        }
        boxes.push(all);
    }
    let in_group = group.is_some();
    for &i in selected.iter().filter(|i| !in_group || !grouped.contains(i)) {
        let Some(o) = scene.objects.get(i) else { continue };
        // A plane's box is its grid square, flat: real duck's Water Plane 1 selected alone
        // (real/marq s7) has handles on the grid's four corners, its edge middles and centre,
        // and the chiclet column at the right corner. REBORN_SELBOX_NOPLANE: no box, as before.
        let plane = match o.shape {
            Shape::Plane { y } if bryce && !crate::envflag::flag("REBORN_SELBOX_NOPLANE") => Some(y),
            Shape::Plane { .. } => continue,
            _ => None,
        };
        let (m, t): (Mat3, Vec3) = match &o.xform {
            Some(x) => (x.to_local.inverse(), x.origin),
            None => (Mat3::IDENTITY, Vec3::ZERO),
        };
        let m = rest.iter().find(|r| r.0 == i).map_or(m, |r| r.1);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        // A terrain's box is its whole unit cube, not the span of its heights (real oldcanyon, a
        // terrain picked at screen (640, 560), real/akoldsel: the top face handle at (117, 85) of
        // the 240 x 180 view, where the heights' span puts it at (117, 88)). REBORN_SELBOX_FIT:
        // the heights' span.
        let unit = bryce && matches!(o.shape, Shape::Terrain(_)) && !crate::envflag::flag("REBORN_SELBOX_FIT");
        if let Some(y) = plane {
            (lo, hi) = (Vec3::new(-5.0, y, -5.0), Vec3::new(5.0, y, 5.0));
        // Show As Box leaves the frame of handles as it was: real duck's skull ticked so (real/au2
        // s4) has them where au1's, not ticked, has them. REBORN_ASBOX_UNIT: on the unit cube.
        } else if (as_box.contains(&i) && crate::envflag::flag("REBORN_ASBOX_UNIT")) || unit {
            (lo, hi) = (Vec3::splat(-0.5), Vec3::splat(0.5));
            // A lattice's box is its record's, +-65535.01 height units of 1.5259019568319286e-05
            // under the identity: 1.0000000000000002 in doubles, so the new one about (0, 1, 0)
            // dips 2.2e-16 under the ground and its four lower corners and lower face centre
            // are rings (real/ns_sym s1). Held here as the next single beyond 0.5 (6e-8 more).
            // A new terrain's +-32767.51 is under a second matrix of 1.9999994 and stays above
            // (real/ns_ter: solid). REBORN_LATTICE_BOX1: +-0.5, as a terrain's.
            if let (Shape::Terrain(t), false) = (&o.shape, crate::envflag::flag("REBORN_LATTICE_BOX1")) {
                if t.mirror && !as_box.contains(&i) {
                    let k = f32::from_bits(0.5f32.to_bits() + 1);
                    (lo.y, hi.y) = (-k, k);
                }
            }
        } else if let Some(rb) = match &o.shape {
            // A mesh's box is the one stored in its record, not the span of its vertices: real
            // duck's skull (Mesh 2) picked at screen (660, 560), real/selplain, has its handles
            // on the record's (-2, 1.107, -1.923)..(2, 4.893, 1.923) (corners at (656, 385),
            // (656, 643), (1002, 690)), where the vertices' (-1.961, 1.144, -1.886)..(1.961,
            // 4.856, 1.886) puts them at (656, 386), (656, 642), (995, 686): whole view 10,593
            // pixels off -> 1,312. REBORN_SELBOX_MESHVERTS: the outline's span, as before.
            Shape::Mesh(ms) if bryce && !crate::envflag::flag("REBORN_SELBOX_MESHVERTS") => ms.rec_bounds,
            _ => None,
        } {
            (lo, hi) = rb;
        } else {
            for (a, b) in outline(&o.shape) {
                lo = lo.min(a).min(b);
                hi = hi.max(a).max(b);
            }
        }
        if lo.x > hi.x {
            continue;
        }
        // A sphere or cone counts by the points Bryce's box function merges for it (0x59c480,
        // 0x538f20; br3::primitive_box_points), not its cube's corners; they differ once it is
        // turned. Real duck's Sphere 1 with the Water Plane (real/tab s6): the box's top
        // corners at (404, 569), (585, 615), (917, 590), where the cube's corners put them at
        // (404, 568), (585, 613), (917, 588). REBORN_SELBOX_CUBEPTS: the cube's corners.
        if bryce && !own && plane.is_none() && !(as_box.contains(&i) && crate::envflag::flag("REBORN_ASBOX_UNIT")) && !crate::envflag::flag("REBORN_SELBOX_CUBEPTS") {
            if let Some(pts) = crate::br3::primitive_box_points(&o.shape) {
                let (mut a, mut b) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
                for q in pts {
                    let w = m * q + t;
                    a = a.min(w);
                    b = b.max(w);
                }
                boxes.push(std::array::from_fn(|c| Vec3::new(if c & 1 == 0 { a.x } else { b.x }, if c & 2 == 0 { a.y } else { b.y }, if c & 4 == 0 { a.z } else { b.z })));
                continue;
            }
        }
        // The corners' heights in doubles: the lying cylinder's 0.25 - 0.25 - 2.07e-13 is lost
        // in single precision, and with it which handles are under the ground (see the rings).
        boxes.push(std::array::from_fn(|c| {
            let q = Vec3::new(if c & 1 == 0 { lo.x } else { hi.x }, if c & 2 == 0 { lo.y } else { hi.y }, if c & 4 == 0 { lo.z } else { hi.z });
            let mut p = m * q + t;
            p.y = (m.x_axis.y as f64 * q.x as f64 + m.y_axis.y as f64 * q.y as f64 + m.z_axis.y as f64 * q.z as f64 + t.y as f64) as f32;
            p
        }));
    }
    // One object's box is world-aligned too, around its turned box: the turned oldcanyon terrain
    // above shows corner handles at (91, 92) and (91, 108) and side face handles at (11, 99) and
    // (176, 102), where its own turned box puts them at (56, 90), (56, 109), (15, 107), (136, 101)
    // (fitted camera, $TEMP/ui/selfit.py). REBORN_SELBOX_OWN: the object's own box.
    let own = own || crate::envflag::flag("REBORN_SELBOX_OWN");
    match boxes.len() {
        0 => None,
        1 if own => Some(boxes[0]),
        _ => {
            let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            for p in boxes.iter().flatten() {
                lo = lo.min(*p);
                hi = hi.max(*p);
            }
            Some(std::array::from_fn(|c| Vec3::new(if c & 1 == 0 { lo.x } else { hi.x }, if c & 2 == 0 { lo.y } else { hi.y }, if c & 4 == 0 { lo.z } else { hi.z })))
        }
    }
}

/// The line of a link drag over nothing (real/bo6 s10: (201, 192, 192) on paper 222).
const LINK_FAINT: f32 = 0.16;
const LINK_CAMERA: f32 = 0.27;
const LINK_BLUE: [u8; 4] = [52, 52, 240, 255];

/// One object's strokes, kept apart until the object is done (see `draw_with`).
struct Layer {
    on: bool,
    w: usize,
    h: usize,
    buf: Vec<[u8; 4]>,
    /// Object being drawn, and the dirty rectangle (x0, y0, x1, y1) of its strokes.
    cur: usize,
    rect: (i32, i32, i32, i32),
}

impl Layer {
    fn new(w: usize, h: usize, on: bool) -> Layer {
        Layer { on, w, h, buf: if on { vec![[0; 4]; w * h] } else { Vec::new() }, cur: usize::MAX, rect: (i32::MAX, i32::MAX, i32::MIN, i32::MIN) }
    }

    /// Start object `i`'s strokes, blending the previous object's layer into `px` first.
    fn next(&mut self, i: usize, px: &mut [[u8; 4]]) {
        if !self.on || (i == self.cur && i != usize::MAX) {
            return;
        }
        let one = std::env::var("REBORN_WIRE_BLEND").map(|b| b == "max").unwrap_or(false);
        if one && i != usize::MAX {
            self.cur = i;
            return;
        }
        let (x0, y0, x1, y1) = self.rect;
        if x0 <= x1 {
            for y in y0.max(0)..=y1.min(self.h as i32 - 1) {
                for x in x0.max(0)..=x1.min(self.w as i32 - 1) {
                    let k = y as usize * self.w + x as usize;
                    let l = self.buf[k];
                    if l[3] > 0 {
                        plot(px, self.w, self.h, x, y, l, l[3] as f32 / 255.0, false);
                        self.buf[k] = [0; 4];
                    }
                }
            }
        }
        self.cur = i;
        self.rect = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    }

    fn line(&mut self, px: &mut [[u8; 4]], pen: Pen, a: (f32, f32), b: (f32, f32), c: [u8; 4]) {
        if !self.on {
            line(px, self.w, self.h, pen, a, b, c);
            return;
        }
        let r = &mut self.rect;
        r.0 = r.0.min(a.0.min(b.0).floor() as i32 - 2);
        r.1 = r.1.min(a.1.min(b.1).floor() as i32 - 2);
        r.2 = r.2.max(a.0.max(b.0).ceil() as i32 + 2);
        r.3 = r.3.max(a.1.max(b.1).ceil() as i32 + 2);
        line(&mut self.buf, self.w, self.h, Pen { max: true, ..pen }, a, b, c);
    }
}

/// Local-space outline segments of a shape (our local frames; see scene.rs).
/// Which of a cube's axes the lattice's u and w are (see `outline_n`): bit 0 swaps x and z,
/// bit 1 turns u, bit 2 turns w.
const CUBE_MAP: u8 = 0;

fn outline(shape: &Shape) -> Vec<(Vec3, Vec3)> {
    outline_n(shape, 32)
}

/// The twelve edges of the box from `a` to `b` (an object drawn as its box; a cube itself has
/// face lines too, see `outline_n`).
/// A square light that the file makes a solid (br3's `square_solids`) is still drawn as the light
/// it is: its box's twelve edges and its axis, not a cube's lattice. Real citydesertdusklanding's
/// Square Light 4 and 5 (real/rascity, gdb at the line drawer 0x5e1490 on opening): thirteen
/// segments, in the cube lattice's coordinates (u, v, w) with v down (see the Shape::Cube outline):
/// the face w = -1 round from (-1, -1) by (1, -1), (1, 1) and (-1, 1), the four edges along w from
/// those corners, the face w = 1 the same way, then the axis from the centre down one box height
/// to (0, 2, 0), as a parallel light's (`light_outline`). Ours drew the 3 x 3 x 3 lattice.
/// REBORN_WIRE_LIGHTSOLID_LATTICE: that, as before.
fn light_solid_edges(a: Vec3, b: Vec3) -> Vec<(Vec3, Vec3)> {
    let map = std::env::var("REBORN_WIRE_CUBEMAP").ok().and_then(|v| v.parse::<u8>().ok()).unwrap_or(CUBE_MAP);
    let at = |u: i32, v: i32, w: i32| {
        let f = |lo: f32, hi: f32, k: i32| lo + (hi - lo) * (k + 1) as f32 * 0.5;
        let (su, sw) = (if map & 2 != 0 { -u } else { u }, if map & 4 != 0 { -w } else { w });
        let (x, z) = if map & 1 != 0 { (sw, su) } else { (su, sw) };
        Vec3::new(f(a.x, b.x, x), f(a.y, b.y, -v), f(a.z, b.z, z))
    };
    let face = [(-1, -1), (1, -1), (1, 1), (-1, 1)];
    let mut s = Vec::new();
    for k in 0..4 {
        s.push((at(face[k].0, face[k].1, -1), at(face[(k + 1) % 4].0, face[(k + 1) % 4].1, -1)));
    }
    for (u, v) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
        s.push((at(u, v, -1), at(u, v, 1)));
    }
    for k in 0..4 {
        s.push((at(face[k].0, face[k].1, 1), at(face[(k + 1) % 4].0, face[(k + 1) % 4].1, 1)));
    }
    s.push((at(0, 0, 0), at(0, 2, 0)));
    s
}

fn box_edges(a: Vec3, b: Vec3) -> Vec<(Vec3, Vec3)> {
    let p = |i: u8| Vec3::new(if i & 1 != 0 { b.x } else { a.x }, if i & 2 != 0 { b.y } else { a.y }, if i & 4 != 0 { b.z } else { a.z });
    let mut s = Vec::new();
    for i in 0..8u8 {
        for bit in [1u8, 2, 4] {
            if i & bit == 0 {
                s.push((p(i), p(i | bit)));
            }
        }
    }
    s
}

/// `shape`'s wire outline with round primitives drawn in `N` steps: 32 for objects loaded from a
/// file, 16 for objects made in this session (see WireStyle::half_res).
#[allow(non_snake_case)]
fn outline_n(shape: &Shape, N: usize) -> Vec<(Vec3, Vec3)> {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let coarse = crate::envflag::flag("REBORN_WIRE_COARSE");
    let mut s = Vec::new();
    let ring = |s: &mut Vec<(Vec3, Vec3)>, f: &dyn Fn(f32) -> Vec3, n: usize| {
        for i in 0..n {
            let (a, b) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            s.push((f(a * std::f32::consts::TAU), f(b * std::f32::consts::TAU)));
        }
    };
    match shape {
        // Bryce draws primitives in 32 steps (real arrangingobjectscompleted, wireobjs precision: the beach
        // ball 0.93 at 16 and 0.91 at 32, the lines 32 adds 0.89, those 64 adds 0.57, 20/24/28 0.82;
        // the cones 0.90 at 16 and 32, the lines 32 adds 0.91, those 48 adds 0.26). REBORN_WIRE_SPHN /
        // REBORN_WIRE_PRIMN=<n> change the sphere / cone and cylinder count; REBORN_WIRE_COARSE: our old,
        // sparser outlines.
        Shape::Sphere { center, radius } if !coarse => {
            let (c, r) = (*center, *radius);
            let sn: usize = std::env::var("REBORN_WIRE_SPHN").ok().and_then(|v| v.parse().ok()).unwrap_or(N);
            let pt = |lat: f32, lon: f32| c + Vec3::new(lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin()) * r;
            // Real draw order (gdb, $TEMP/ui/real/sphprobe.sh on calypso: segments at 0x5d322b for
            // each C3dSphere): rows from the top pole down; at each vertex first the edge up to the
            // previous row, then the edge to the next longitude (the pole rows' edges have zero
            // length and draw nothing). The set of edges is ours; only the order differs, which
            // matters where the blended lines cross. REBORN_WIRE_SPHORDER0 keeps rings, then meridians.
            if !crate::envflag::flag("REBORN_WIRE_SPHORDER0") {
                let lat = |j: usize| FRAC_PI_2 - j as f32 * PI / sn as f32;
                let dir = if crate::envflag::flag("REBORN_WIRE_SPHLONNEG") { -1.0 } else { 1.0 };
                let lon = |k: i64| dir * k as f32 * TAU / sn as f32;
                for j in 1..=sn {
                    for k in 0..sn as i64 {
                        if j < sn {
                            s.push((pt(lat(j), lon(k - 1)), pt(lat(j), lon(k))));
                        }
                        s.push((pt(lat(j), lon(k)), pt(lat(j - 1), lon(k))));
                    }
                }
            } else {
                for k in 1..sn {
                    let lat = -FRAC_PI_2 + k as f32 * PI / sn as f32;
                    ring(&mut s, &|t| pt(lat, t), sn);
                }
                for k in 0..sn {
                    let lon = k as f32 * TAU / sn as f32;
                    for j in 0..sn {
                        let (a, b) = (-FRAC_PI_2 + j as f32 * PI / sn as f32, -FRAC_PI_2 + (j + 1) as f32 * PI / sn as f32);
                        s.push((pt(a, lon), pt(b, lon)));
                    }
                }
            }
        }
        Shape::Cylinder | Shape::Cone if !coarse => {
            let pn: usize = std::env::var("REBORN_WIRE_PRIMN").ok().and_then(|v| v.parse().ok()).unwrap_or(N);
            let top = if matches!(shape, Shape::Cone) { 0.0 } else { 0.5 };
            ring(&mut s, &|t| Vec3::new(t.cos() * 0.5, -0.5, t.sin() * 0.5), pn);
            if top > 0.0 {
                ring(&mut s, &|t| Vec3::new(t.cos() * 0.5, 0.5, t.sin() * 0.5), pn);
            }
            for k in 0..pn {
                let a = k as f32 * TAU / pn as f32;
                s.push((Vec3::new(a.cos() * 0.5, -0.5, a.sin() * 0.5), Vec3::new(a.cos() * top, 0.5, a.sin() * top)));
            }
        }
        Shape::Torus { ring: rr, tube } if !coarse => {
            let (rr, tb) = (*rr, *tube);
            // 16 circles round the tube (N for a new object) and 32 tube sections: blurred difference from the real new torus
            // (duck scene) 2.79, against 3.57 for 32 x 32, 3.21 for 12 x 24, 3.36 for 24 x 48.
            // REBORN_WIRE_TORUS=<circles round the tube>,<tube sections>,<segments>: other counts.
            let v: Vec<usize> = std::env::var("REBORN_WIRE_TORUS").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
            // The real lattice (gdb, the duck saved by the original with a new torus, the 2048
            // segments real Bryce 3D adds for it at 0x5d322b: torprobe.sh, real/tor_seg): 32
            // sections of the tube by 32 points round each, 11.25 degrees apart both ways. A
            // section is drawn from its top (local +y) outward and round; first the section at
            // local +x, then for each next one toward +z that section and the 32 links from
            // the one before it to it, top first in the same order; last the links from the
            // first section back to the last. Before, 16 circles and 32 sections were fitted.
            // Selected, it is 16 by 16 in the same order, 512 segments (torprobe2.sh,
            // real/tor_seg2), as for the other round primitives (`WireStyle::half_res`).
            // REBORN_WIRE_TORUS=16,32,32: the fitted lattice.
            if v.is_empty() {
                let (n, top) = (N, N as i32 / 4);
                let at = |a: usize, t: i32| {
                    let (a, t) = (a as f32 * TAU / n as f32, t as f32 * TAU / n as f32);
                    Vec3::new(a.cos() * (rr + t.cos() * tb), t.sin() * tb, a.sin() * (rr + t.cos() * tb))
                };
                let section = |s: &mut Vec<(Vec3, Vec3)>, a: usize| (0..n as i32).for_each(|j| s.push((at(a, top - j), at(a, top - 1 - j))));
                let links = |s: &mut Vec<(Vec3, Vec3)>, a: usize, b: usize| (0..n as i32).for_each(|j| s.push((at(a, top - j), at(b, top - j))));
                section(&mut s, 0);
                for a in 1..n {
                    section(&mut s, a);
                    links(&mut s, a - 1, a);
                }
                links(&mut s, 0, n - 1);
            }
            let (nc, ns, seg) = if v.is_empty() { (0, 0, 0) } else { (v.first().copied().unwrap_or(N), v.get(1).copied().unwrap_or(32), v.get(2).copied().unwrap_or(32)) };
            for k in 0..nc {
                let a = k as f32 * TAU / nc as f32;
                let (y, r) = (a.sin() * tb, rr + a.cos() * tb);
                ring(&mut s, &|t| Vec3::new(t.cos() * r, y, t.sin() * r), seg);
            }
            for k in 0..ns {
                let a = k as f32 * TAU / ns as f32;
                ring(&mut s, &|t| Vec3::new(a.cos() * (rr + t.cos() * tb), t.sin() * tb, a.sin() * (rr + t.cos() * tb)), seg);
            }
        }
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
        Shape::Cube { min, max } if min.x <= -1000.0 && !crate::envflag::flag("REBORN_WIRE_SLABBOX") => {
            // An infinite slab (br3 C3dSlab) is drawn as the ground plane's grid, 8 cells over local
            // -5..5 (the slab's box in Fit in View, docs/ui.md), on its top and bottom faces. Real
            // lighttut draws its OCEAN as lines in its family magenta over rows 85-130 under the
            // horizon (ours 85-131); its 20000-unit box collapsed onto the horizon. Magenta pixels
            // within a pixel of real's: both faces precision 0.68 recall 0.90, top face only
            // 0.78 / 0.67, 16 cells over -20..20 0.63 / 0.91, the old box 0 / 0.
            // REBORN_WIRE_SLABBOX: the box. REBORN_WIRE_SLABFACES=top: the top face only.
            // REBORN_WIRE_SLABGRID=<cells/2>,<half extent>.
            let (n, ext) = std::env::var("REBORN_WIRE_SLABGRID").ok().and_then(|v| { let mut i = v.split(','); Some((i.next()?.parse().ok()?, i.next()?.parse().ok()?)) }).unwrap_or((4i32, 5.0f32));
            // gdb on real lighttut (segprobe.sh, seglt): OCEAN adds 38 segments, all on local
            // -5..5. On the top face, the 15 lines x + z = c and then the 15 lines x - z = c,
            // c = -8.75 .. 8.75 in steps of 1.25 (8 cells a side), cut to the square; then the top
            // square, then the four vertical edges down (cut at the ground). Anything on the bottom
            // face is under the ground there, so it is not known; the box's bottom square is drawn.
            // REBORN_WIRE_SLABOLDGRID: the axis-aligned grid on both faces fitted before.
            // The bottom face has the same lines: the original's new cloud slab, whose bottom
            // is 4 above the ground, shows them (real/sv_cld; ours against it 18,240 pixels with
            // the bottom square alone). REBORN_WIRE_SLABTOPGRID: the top face only, as before.
            if !crate::envflag::flag("REBORN_WIRE_SLABOLDGRID") {
                let (e, st) = (ext, ext / n as f32);
                let faces: &[f32] = if crate::envflag::flag("REBORN_WIRE_SLABTOPGRID") { &[max.y] } else { &[max.y, min.y] };
                for &y in faces {
                    for sign in [1.0f32, -1.0] {
                        for k in -(2 * n - 1)..=(2 * n - 1) {
                            let c = k as f32 * st;
                            // x + sign * z = c, cut to |x|, |z| <= e.
                            let (x0, x1) = ((c - e).max(-e), (c + e).min(e));
                            s.push((Vec3::new(x0, y, (c - x0) * sign), Vec3::new(x1, y, (c - x1) * sign)));
                        }
                    }
                }
                let p = |x: f32, y: f32, z: f32| Vec3::new(x * e, y, z * e);
                let sq = [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)];
                for y in [max.y, min.y] {
                    for k in 0..4 {
                        let (a, b) = (sq[k], sq[(k + 1) % 4]);
                        s.push((p(a.0, y, a.1), p(b.0, y, b.1)));
                    }
                }
                for (x, z) in sq {
                    s.push((p(x, max.y, z), p(x, min.y, z)));
                }
                return s;
            }
            let both = std::env::var("REBORN_WIRE_SLABFACES").map_or(true, |v| v != "top");
            for y in if both { vec![min.y, max.y] } else { vec![max.y] } {
                for k in -n..=n {
                    let f = k as f32 * ext / n as f32;
                    s.push((Vec3::new(f, y, -ext), Vec3::new(f, y, ext)));
                    s.push((Vec3::new(-ext, y, f), Vec3::new(ext, y, f)));
                }
            }
        }
        Shape::Cube { min, max } if crate::envflag::flag("REBORN_WIRE_CUBE_PLAIN") => {
            s.extend(box_edges(*min, *max));
        }
        // A cube is drawn on the 3 x 3 x 3 lattice of its box: the twelve edges and a line across
        // the middle of each face both ways, every one in two halves. gdb on real rendertut
        // (real/cubeprobe, each of its cubes, vtable 0x628528, 48 segments), in lattice
        // coordinates (u, v, w) with v down: the 3 x 3 grid of the face w = -1 (row by row: the
        // two segments along u, then the three along v to the next row), the ring of eight at
        // w = 0, the grid of the face w = 1, then the eight segments along w from -1 to 0 and the
        // eight from 0 to 1. Real duck with a cube from the Create palette shows the same lines
        // (real/sp5 s1, real/sp4 s7). Ours drew the twelve edges whole.
        // REBORN_WIRE_CUBE_PLAIN: that, as before. REBORN_WIRE_CUBEMAP=<0..7>: which of the box's
        // axes u and w are and their senses (measuring).
        Shape::Cube { min, max } => {
            let (a, b) = (*min, *max);
            let map = std::env::var("REBORN_WIRE_CUBEMAP").ok().and_then(|v| v.parse::<u8>().ok()).unwrap_or(CUBE_MAP);
            let at = |u: i32, v: i32, w: i32| {
                let f = |lo: f32, hi: f32, k: i32| lo + (hi - lo) * (k + 1) as f32 * 0.5;
                let (su, sw) = (if map & 2 != 0 { -u } else { u }, if map & 4 != 0 { -w } else { w });
                let (x, z) = if map & 1 != 0 { (sw, su) } else { (su, sw) };
                Vec3::new(f(a.x, b.x, x), f(a.y, b.y, -v), f(a.z, b.z, z))
            };
            let ring = [(-1, -1), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0)];
            let rim = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];
            for w in [-1, 0, 1] {
                if w == 0 {
                    for k in 0..8 {
                        let (p, q) = (ring[k], ring[(k + 1) % 8]);
                        s.push((at(p.0, p.1, 0), at(q.0, q.1, 0)));
                    }
                    continue;
                }
                for v in [-1, 0, 1] {
                    s.push((at(-1, v, w), at(0, v, w)));
                    s.push((at(0, v, w), at(1, v, w)));
                    if v < 1 {
                        for u in [-1, 0, 1] {
                            s.push((at(u, v, w), at(u, v + 1, w)));
                        }
                    }
                }
            }
            for w in [-1, 0] {
                for (u, v) in rim {
                    s.push((at(u, v, w), at(u, v, w + 1)));
                }
            }
        }
        // The 2D disk is its rim alone, 32 segments from +z towards +x, and the 2D face its four
        // edges from (-1, 1) round by (1, 1), (1, -1) and (-1, -1) (x, z of a shape 2 across):
        // the segments real Bryce 3D hands its line drawer for a new 2D Disk (vtable 0x627eb0)
        // and a new 2D Face (0x62b2c0), read with gdb (real/seg_hdkA, seg_hfaA: 32 and 4).
        // Before, the disk had a cross through its centre and the face both diagonals, which the
        // original does not draw (real/ns_hdk, ns_hfa). REBORN_WIRE_2DCROSS: with them.
        // The selected disk has 16 segments, from +z the same way (real/seg_hdkN, read while
        // it was selected), as the other round primitives halve (`WireStyle::half_res`).
        Shape::Disk if !crate::envflag::flag("REBORN_WIRE_2DCROSS") => {
            let n = N.clamp(4, 32);
            let at = |k: usize| {
                let t = std::f32::consts::FRAC_PI_2 - (k % n) as f32 * std::f32::consts::TAU / n as f32;
                Vec3::new(t.cos() * 0.5, 0.0, t.sin() * 0.5)
            };
            for k in 0..n {
                s.push((at(k), at(k + 1)));
            }
        }
        Shape::Square if !crate::envflag::flag("REBORN_WIRE_2DCROSS") => {
            let c = [Vec3::new(-0.5, 0.0, 0.5), Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.0, -0.5), Vec3::new(-0.5, 0.0, -0.5)];
            for k in 0..4 {
                s.push((c[k], c[(k + 1) % 4]));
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
            // 32 grid lines a side: the real calypso terrain (256 samples) crosses rows 720-760 of the
            // screen 16, 14 and 13 times, as ours does with 32 (24 gave 13, 11, 10).
            // REBORN_WIRE_TLINES=<n> for another count (24 was the old one).
            // A terrain made in this session gets 16, like the other new objects (N).
            let lines = std::env::var("REBORN_WIRE_TLINES").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(N);
            let step = (n / lines).max(1);
            // Vertex i at 1/N of the box, as the renderer places it (scene.rs `grid_scale`).
            // REBORN_WIRE_TOLDGRID: 1/(N-1), as before.
            let g = if crate::envflag::flag("REBORN_WIRE_TOLDGRID") { (n - 1) as f32 } else { n as f32 };
            let at = |i: usize, j: usize| {
                let hgt = t.field.h[j.min(n - 1) * n + i.min(n - 1)];
                t.min + Vec3::new(i as f32 / g * t.size.x, hgt * t.size.y, j as f32 / g * t.size.z)
            };
            // REBORN_WIRE_TADAPT=<height error>,<max depth>: an adaptive mesh instead of the grid, right
            // triangles split at the middle of their long side while the surface strays from them
            // by more than the error (in units of the terrain's height).
            let adapt: Option<(f32, u32)> = std::env::var("REBORN_WIRE_TADAPT").ok().and_then(|v| { let mut i = v.split(','); Some((i.next()?.parse().ok()?, i.next()?.parse().ok()?)) });
            if let (Some((tol, maxd)), true) = (adapt, n >= 3) {
                type P = (i32, i32);
                let hh = |p: P| t.field.h[(p.1 as usize).min(n - 1) * n + (p.0 as usize).min(n - 1)];
                fn err(hh: &dyn Fn(P) -> f32, a: P, b: P, c: P, d: u32) -> f32 {
                    let m = ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
                    if d == 0 || m == a || m == b {
                        return 0.0;
                    }
                    let e = (hh(m) - 0.5 * (hh(a) + hh(b))).abs();
                    e.max(err(hh, c, a, m, d - 1)).max(err(hh, b, c, m, d - 1))
                }
                fn emit(hh: &dyn Fn(P) -> f32, a: P, b: P, c: P, d: u32, look: u32, tol: f32, out: &mut Vec<(P, P)>) {
                    let m = ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
                    if d > 0 && m != a && m != b && err(hh, a, b, c, look.min(d)) > tol {
                        emit(hh, c, a, m, d - 1, look, tol, out);
                        emit(hh, b, c, m, d - 1, look, tol, out);
                    } else {
                        out.extend([(a, b), (b, c), (c, a)]);
                    }
                }
                let e = n as i32 - 1;
                let mut out = Vec::new();
                let look = std::env::var("REBORN_WIRE_TLOOK").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
                emit(&hh, (0, 0), (e, e), (e, 0), maxd, look, tol, &mut out);
                emit(&hh, (e, e), (0, 0), (0, e), maxd, look, tol, &mut out);
                for (p, q) in &mut out {
                    if p > q {
                        std::mem::swap(p, q);
                    }
                }
                out.sort();
                out.dedup();
                for (p, q) in out {
                    s.push((at(p.0 as usize, p.1 as usize), at(q.0 as usize, q.1 as usize)));
                }
                return s;
            }
            // Bryce's height field wire routine (C3dHeightField vtable +0x190, 0x554970): step =
            // max(1, res / N) (unsigned, 0x554a04-0x554a1f); lines at 0, step, 2 step, ... with the
            // index clamped to res-1 and the last line always res-1 (0x554ab5, 0x55564c-0x55565c);
            // each line runs as segments [i, i+step] while i < res-step, then a closing segment to
            // res-1 (0x5552e5). Each segment is clipped to the terrain's clipping band, the part
            // outside cut off at the crossing by interpolation (0x55b630/0x55b570).
            // REBORN_WIRE_TOLDLINES: the old grid (no last row or closing segment; lines dropped
            // whole per REBORN_WIRE_TCLIP=off|any|both).
            if !crate::envflag::flag("REBORN_WIRE_TOLDLINES") && n >= 2 {
                let last = n - 1;
                let mut idx = Vec::new();
                let mut k = 0usize;
                loop {
                    let e = k.min(last);
                    idx.push(e);
                    if e == last {
                        break;
                    }
                    k += step;
                    if k > n {
                        break;
                    }
                }
                let mut segs = Vec::new();
                let mut i = 0usize;
                while i + step < n {
                    segs.push((i, i + step));
                    i += step;
                }
                if i < last {
                    segs.push((i, last));
                }
                let hv = |i: usize, j: usize| t.field.h[j * n + i];
                let (lo, hi) = t.clip;
                let mut cut = |a: (usize, usize), b: (usize, usize)| {
                    let (ha, hb) = (hv(a.0, a.1), hv(b.0, b.1));
                    let (pa, pb) = (at(a.0, a.1), at(b.0, b.1));
                    let (mut t0, mut t1) = (0.0f32, 1.0f32);
                    for (lim, above) in [(lo, true), (hi, false)] {
                        // keep h >= lo, h <= hi
                        let fa = if above { ha - lim } else { lim - ha };
                        let fb = if above { hb - lim } else { lim - hb };
                        if fa < 0.0 && fb < 0.0 {
                            return;
                        }
                        if fa < 0.0 {
                            t0 = t0.max(fa / (fa - fb));
                        } else if fb < 0.0 {
                            t1 = t1.min(fa / (fa - fb));
                        }
                    }
                    if t0 < t1 {
                        s.push((pa.lerp(pb, t0), pa.lerp(pb, t1)));
                        // A lattice: the same clipped line again, mirrored in the floor altitude
                        // (0x554d0e: heights 2 lo - h, cut where the first was).
                        if t.mirror {
                            let ym = t.min.y + lo * t.size.y;
                            let f = |p: Vec3| Vec3::new(p.x, 2.0 * ym - p.y, p.z);
                            s.push((f(pa.lerp(pb, t0)), f(pa.lerp(pb, t1))));
                        }
                    }
                };
                for &j in &idx {
                    for &(a, b) in &segs {
                        cut((a, j), (b, j));
                        cut((j, a), (j, b));
                    }
                }
                return s;
            }
            // Cells outside the clipping bracket are not drawn, as they are not rendered
            // (TerrainShape::clip). REBORN_WIRE_TCLIP=off|any|both: no clipping, or drop a line
            // when either / both of its ends are outside.
            let mode = std::env::var("REBORN_WIRE_TCLIP").unwrap_or_else(|_| "both".into());
            let hidden = |i: usize, j: usize| {
                let h = t.field.h[j.min(n - 1) * n + i.min(n - 1)];
                h < t.clip.0 || h > t.clip.1
            };
            let drop = |a: (usize, usize), b: (usize, usize)| match mode.as_str() {
                "off" => false,
                "any" => hidden(a.0, a.1) || hidden(b.0, b.1),
                _ => hidden(a.0, a.1) && hidden(b.0, b.1),
            };
            for j in (0..n).step_by(step) {
                for i in (0..n.saturating_sub(step)).step_by(step) {
                    if !drop((i, j), (i + step, j)) {
                        s.push((at(i, j), at(i + step, j)));
                    }
                    if !drop((j, i), (j, i + step)) {
                        s.push((at(j, i), at(j, i + step)));
                    }
                }
            }
        }
        Shape::Mesh(m) => {
            // A pyramid primitive is its eight edges: the base square, then each base corner to
            // the apex (gdb on the original, pyrprobeA/B.sh, real/pyr_segA and pyr_segB: the
            // same eight segments selected or not). As a mesh it had the base's diagonal too
            // and every edge twice. REBORN_WIRE_PYRMESH: as a mesh.
            if m.primitive == Some("C3dPyramid") && m.verts.len() == 5 && !crate::envflag::flag("REBORN_WIRE_PYRMESH") {
                (0..4).for_each(|k| s.push((m.verts[k], m.verts[(k + 1) % 4])));
                (0..4).for_each(|k| s.push((m.verts[k], m.verts[4])));
                return s;
            }
            // Bryce draws every k-th triangle from the first, k = triangles / N (integer). Real captures
            // single out one stride each: duck Mesh 2 (1243) 4, statue (5476) 17, thelight (20088) 65
            // (wireobjs precision 0.76, 0.92, 0.88 against about 0.65 for neighbouring strides, and
            // 0.29-0.45 for starting offsets 1-3). Together they put N in (304.4, 309.05]: 307.
            // REBORN_WIRE_MSTRIDE=<k> forces a stride (the old rule was triangles / 1500).
            // During a drag (N of 8 or less, see `draw_with`) the count drops: the duck's Mesh 2
            // under a link drag is every 9th triangle (precision 0.994, recall 0.998 on its blue
            // pixels; 0.48-0.64 for strides 5-8 and 10-20; real/link1), so N in (124.3, 138.1]: 128.
            // The code (triangle mesh 'tmsh', vtable 0x62c0f8 +0x190 = 0x5bcb80) has the rule: t =
            // (N - 1) / 127 (0x62c058) clamped to 0..1, stride = max(1, trunc(triangles x 0.01
            // (0x62c030) x (1 - t)^4 (pow at 0x5bccd9, 4.0 at 0x62c060))), three edges a triangle.
            // N = 32 gives triangles / 306.2, inside the fitted (304.4, 309.05]; N = 8 gives / 125.5.
            // REBORN_WIRE_MSTRIDEFIT: the fitted divisors (307, 128 for N <= 8).
            let stride = if crate::envflag::flag("REBORN_WIRE_MSTRIDEFIT") {
                let limit = if N <= 8 { 128 } else { 307 };
                (m.tris.len() / limit).max(1)
            } else {
                let t = ((N as f32 - 1.0) * (1.0f32 / 127.0)).clamp(0.0, 1.0);
                ((m.tris.len() as f64 * 0.01 * (1.0 - t as f64).powi(4)) as usize).max(1)
            };
            let stride = std::env::var("REBORN_WIRE_MSTRIDE").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(stride);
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

/// A locked object's colour: 0.6 of the way to the fade colour (0x5d3f02-0x5d3fa0).
fn lock_pale(mut col: [u8; 4], style: &WireStyle) -> [u8; 4] {
    for ch in 0..3 {
        let v = col[ch] as f32 * (1.0 / 255.0);
        col[ch] = ((v + (style.fade_to[ch] as f32 / 255.0 - v) * 0.6) * 255.0) as u8;
    }
    col
}

/// A motion curve's segments. Under the ground the curve is cut like any line and a key is a ring
/// like a handle: real duck's Mesh 1 selected (real/tab s4; its path lies 1.3 units under the
/// ground) shows no curve between its keys and the keys hollow, where ours drew a dark line across
/// the view. REBORN_MOTION_UNDERGROUND: uncut and solid, as before.
fn motion_segs(curve: &[Vec3], style: &WireStyle) -> Vec<(Vec3, Vec3)> {
    let cut = style.hide_underground && !crate::envflag::flag("REBORN_MOTION_UNDERGROUND");
    const Y0: f32 = -0.01;
    curve
        .windows(2)
        .filter_map(|seg| {
            let (mut wa, mut wb) = (seg[0], seg[1]);
            if cut {
                let (ya, yb) = (wa.y, wb.y);
                if ya < Y0 && yb < Y0 {
                    return None;
                }
                if ya < Y0 {
                    wa = wa.lerp(wb, (Y0 - ya) / (yb - ya));
                } else if yb < Y0 {
                    wb = wb.lerp(wa, (Y0 - yb) / (ya - yb));
                }
            }
            Some((wa, wb))
        })
        .collect()
}

/// Stroke index of the camera drawn in Director's View, and of its body.
const CAMERA_STROKE: usize = usize::MAX - 16;
/// Stroke ids of lights drawn among the objects (`LIGHT_STROKE + light index`): no ground shadow.
pub const LIGHT_STROKE: usize = usize::MAX - (1 << 20);
const CAMERA_BODY: usize = usize::MAX - 15;
const PATH_STROKE: usize = usize::MAX - 14;

/// A motion path as the wireframe draws it: its points at even steps of the path parameter, its
/// node count and its family colour.
#[derive(Clone, Debug, PartialEq)]
pub struct PathLine {
    pub points: Vec<Vec3>,
    pub nodes: usize,
    pub colour: Option<[u8; 3]>,
    /// The nodes in the world, marked when the path is selected.
    pub node_pos: Vec<Vec3>,
    /// The record's name ("Path 2"), shown in the status line when selected.
    pub name: String,
    /// The record's material, for the ribbon real Bryce renders (`path_render_objects`).
    pub material: PathMaterial,
    /// Whether the path is rendered: bit 0x00400000 of record word 0x110 clear (see
    /// `path_render_objects`).
    pub rendered: bool,
    /// How far the path was moved since it was read (the nudge keys), added to its record's
    /// translation and position key on Save.
    pub moved: Vec3,
    /// How far it was moved in all since it was read, `moved` being put into the file now and then.
    pub shift: Vec3,
    /// The record's block id and runtime pointer in the file it was read from (a deleted file
    /// path leaves the file's object list by them on Save).
    pub id: u32,
    pub ptr: u32,
    /// Saved selected (bit 0 of record word 0x10c, `br3::selected_bit`).
    pub selected: bool,
    /// Each node's tension, continuity and bias (file node +24/+28/+32).
    pub tcb: Vec<[f32; 3]>,
    /// World to the record's node frame (the inverse of its placement's matrix).
    pub to_local: glam::Mat3,
    /// How far each node was dragged since the path was read, in the node frame (empty: none);
    /// added to the record's nodes on Save.
    pub node_moved: Vec<Vec3>,
    /// Each node's place as read, in the node frame (record node +0).
    pub node_local: Vec<Vec3>,
    /// The box the record keeps (+0x28c low, +0x2a4 high, in the node frame), in world.
    pub stored_box: Option<[Vec3; 8]>,
}

/// A path's material; two are equal when they are the same one.
#[derive(Clone, Default)]
pub struct PathMaterial(pub Option<std::sync::Arc<crate::material::Material>>);

impl PartialEq for PathMaterial {
    fn eq(&self, o: &Self) -> bool {
        match (&self.0, &o.0) {
            (None, None) => true,
            (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl std::fmt::Debug for PathMaterial {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PathMaterial({})", self.0.is_some())
    }
}

/// The ribbon's two rails at each of the path's points (see `path_ribbon`).
pub fn path_rails(p: &PathLine) -> Vec<(Vec3, Vec3)> {
    let pts = &p.points;
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    let horiz = crate::envflag::flag("REBORN_WIRE_PATHHORIZ");
    let tan = |k: usize| (pts[(k + 1).min(n - 1)] - pts[k.saturating_sub(1)]).normalize_or_zero();
    let mut sd = tan(0).cross(Vec3::Y).normalize_or_zero();
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        if horiz {
            let t = if k + 1 < n { pts[k + 1] - pts[k] } else { pts[k] - pts[k - 1] };
            sd = t.cross(Vec3::Y).normalize_or_zero();
        } else if k > 0 {
            let (t0, t1) = (tan(k - 1), tan(k));
            if t0 != Vec3::ZERO && t1 != Vec3::ZERO {
                sd = (glam::Quat::from_rotation_arc(t0, t1) * sd).normalize_or_zero();
            }
        }
        out.push((pts[k] - sd * 0.15, pts[k] + sd * 0.15));
    }
    out
}

/// A path whose record has bit 0x00400000 of word 0x110 clear is rendered as its ribbon. Every
/// path real Bryce writes has the bit set (the 30 in Paths.obp, bouncingbal, statue, and
/// real's own save of an added preset, real/pathlib2 probe_path.br3) and none of them shows
/// in a render or the nano preview (real/rp_own; real/pathnano: the nano preview redone for a
/// new sphere shows the sphere and no path). Ours once saved a path with the word cleared;
/// real rendered that one as dark bands along the wireframe's ribbon, in the nano preview
/// and the render (real/rp_duck, rp_rend). Each such path becomes a strip of triangles
/// between its rails, in its record's material, for rendering only (not an object of the
/// scene: not counted, picked or listed). Its width is the wireframe ribbon's, an
/// assumption. REBORN_PATH_NORENDER: no path is rendered; REBORN_PATH_RENDERALL: every
/// path is, whatever its bit.
pub fn path_render_objects(paths: &[PathLine]) -> Vec<crate::scene::Object> {
    if crate::envflag::flag("REBORN_PATH_NORENDER") {
        return Vec::new();
    }
    paths
        .iter()
        .filter(|p| p.rendered || crate::envflag::flag("REBORN_PATH_RENDERALL"))
        .filter_map(|p| {
            let mat = p.material.0.as_ref()?;
            let rails = path_rails(p);
            if rails.len() < 2 {
                return None;
            }
            let verts: Vec<Vec3> = rails.iter().flat_map(|(a, b)| [*a, *b]).collect();
            let tri = |v: [u32; 3]| crate::mesh::Tri { v, n: [u32::MAX; 3], uv: [-1; 3], flat: false, fnorm: None };
            let tris = (0..rails.len() as u32 - 1).flat_map(|k| [tri([2 * k, 2 * k + 2, 2 * k + 3]), tri([2 * k, 2 * k + 3, 2 * k + 1])]).collect();
            Some(crate::scene::Object {
                csg: None,
                name: p.name.clone(),
                shape: crate::scene::Shape::Mesh(std::sync::Arc::new(crate::mesh::MeshShape::new(verts, Vec::new(), Vec::new(), tris))),
                material: (**mat).clone(),
                xform: None,
                light_box: false, unrendered: false, wire: p.colour,
            })
        })
        .collect()
}

/// A path's ribbon, in real's order (gdb on the line adds of real statue, real/ltstat; the loop at
/// 0x57b9xx-0x57be xx): for each step k two rails, k -> k + 1, at the points moved 0.15 (0x629fe0)
/// to either side (0x57bbfe, 0x57bc83), a rung across at every other point (0x57bd14), and on the
/// last node segment a rung at each point after its first (0x57bdfa), the end point's after the
/// loop. Bryce takes the side from a frame along the path (0x57ee10); real statue's offsets are
/// within about 15 degrees of the horizontal perpendicular to the path used here.
pub fn path_ribbon(p: &PathLine) -> Vec<(Vec3, Vec3)> {
    let n = p.points.len();
    let mut out = Vec::new();
    if n < 2 {
        return out;
    }
    // The side is carried along the path: horizontal at the start, then turned at each point by
    // the rotation between consecutive tangents, which are central differences. gdb on real statue
    // (real/wstpa, the camera path's 41 points): within 0.17 degrees of real's sides everywhere,
    // against up to 17.8 for the horizontal side across each step. REBORN_WIRE_PATHHORIZ: horizontal.
    let rails = path_rails(p);
    let side = |k: usize| rails[k];
    let segs = p.nodes.saturating_sub(1).max(1);
    let last_from = (n - 1) * (segs - 1) / segs;
    for k in 0..n - 1 {
        let (a0, b0) = side(k);
        let (a1, b1) = side(k + 1);
        if k > last_from {
            out.push((b0, a0));
        }
        out.push((a0, a1));
        out.push((b0, b1));
        if k % 2 == 0 {
            out.push((b0, a0));
        }
    }
    let (a, b) = side(n - 1);
    out.push((b, a));
    out
}

/// The camera's body: a flat square about the camera's position, across its view, with an X
/// corner to corner, in blue. Real/amb1 (duck's Motion Lab preview): a 20 px square with its
/// diagonals, lines of (155, 158, 222) on paper 222, i.e. (90, 96, 222) at the usual half
/// opacity; real arrangingobjectscompleted (saved in Director's View): a 78 x 74 px square
/// centred within 3 px of ours, with no depth. Edge 2.1 fits both sizes. REBORN_WIRE_CAMBODY=<edge
/// length>.
pub fn camera_body(cam: &Camera, w: usize, h: usize) -> Vec<(Vec3, Vec3)> {
    let p = Projector::new(cam, w, h);
    // The camera's own wire (0x52f7c0, vtable 0x627c30 +0x190), gdb at 0x5d322b on real
    // arrangingobjectscompleted (eye (-10, 3, 10) looking along (0.707, 0, -0.707)): besides the view
    // rays and far frame, a lens line from 1 to 2 units ahead of the eye, a square 1 unit ahead with
    // corners 1 unit out along right and up, and its four corners joined to a point 1 unit behind
    // the eye. From behind, those four edges read as a cross. REBORN_WIRE_OLDCAMBODY: the earlier
    // fitted square (2.1 across, at the eye, with its diagonals).
    if !crate::envflag::flag("REBORN_WIRE_OLDCAMBODY") {
        let at = |x: f32, y: f32| p.pos + p.fwd + p.right * x + p.up * y;
        let q = [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)];
        let apex = p.pos - p.fwd;
        let mut out = vec![(p.pos + p.fwd, p.pos + p.fwd * 2.0)];
        for k in 0..4 {
            out.push((q[k], q[(k + 1) % 4]));
        }
        for k in 0..4 {
            out.push((q[k], apex));
        }
        return out;
    }
    let s = std::env::var("REBORN_WIRE_CAMBODY").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(2.1) * 0.5;
    let at = |x: f32, y: f32| p.pos + (p.right * x + p.up * y) * s;
    let q = [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)];
    let mut out: Vec<(Vec3, Vec3)> = (0..4).map(|k| (q[k], q[(k + 1) % 4])).collect();
    out.push((q[0], q[2]));
    out.push((q[1], q[3]));
    out
}

/// The camera as Director's View shows it (real/dir1, duck): dotted lines from the camera through
/// the corners of its view to a frame 21.8 units ahead, the frame itself, and nothing below the
/// ground, whose shadow drops onto it like any object's. The lines are dotted, one pixel on and
/// one off (the negative booleans' dashes are two and two). Fitted on duck's director view: the
/// frame's top-left corner at (112, 60) of the 640 x 480 view, the lower right ray meeting the
/// ground at (206, 363), the frame's right edge meeting it at (628, 325), and the shadow line
/// from below the camera through both. REBORN_WIRE_CAMLEN=<distance>.
pub fn camera_strokes(cam: &Camera, w: usize, h: usize, ground: f32) -> Vec<(Vec3, Vec3)> {
    let len = std::env::var("REBORN_WIRE_CAMLEN").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(21.8);
    let p = Projector::new(cam, w, h);
    // Real's corners lie 25 units from the eye along the rays through the view's corners, pan
    // and zoom included (gdb on the camera's line adds 0x5300d4..0x530955, real/camoc: the
    // default camera's (+-9.726, +-7.294, 21.845), |25|; oldcanyon's four corners each 25.0 from
    // the eye and on the view's corners (0, 1), (240, 1), (0.8, 180), (240.7, 180)). For an
    // unpanned 48 degree camera that is duck's fitted 21.8 ahead. REBORN_WIRE_CAMOLD: the
    // unpanned frame `len` ahead.
    let old = crate::envflag::flag("REBORN_WIRE_CAMOLD") || crate::envflag::flag("REBORN_WIRE_CAMLEN");
    let corner = |sx: f32, sy: f32| {
        if old {
            p.pos + (p.fwd + p.right * (sx * p.hx) + p.up * (sy * p.hy)) * len
        } else {
            p.pos + (p.fwd + p.right * ((sx + p.pan.0) * p.hx) + p.up * ((sy + p.pan.1) * p.hy)).normalize() * 25.0
        }
    };
    let c = [corner(-1.0, 1.0), corner(1.0, 1.0), corner(1.0, -1.0), corner(-1.0, -1.0)];
    let mut out = Vec::new();
    for k in 0..4 {
        out.push((p.pos, c[k]));
        out.push((c[k], c[(k + 1) % 4]));
    }
    // Only what is above the ground.
    out.into_iter()
        .filter_map(|(a, b)| {
            let (a, b) = if a.y < b.y { (b, a) } else { (a, b) };
            if a.y < ground {
                return None;
            }
            if b.y >= ground {
                return Some((a, b));
            }
            let t = (a.y - ground) / (a.y - b.y);
            Some((a, a + (b - a) * t))
        })
        .collect()
}

/// `camera_strokes` in doubles, for a camera that still has its own: the corners as they are, and the
/// four lines from one focal length behind the eye (gdb on the line add, real/vgb: from (0, 0,
/// -1.49736e-5) to (9.725945, 7.294459, 21.844836)). The default camera looks along a diagonal, so
/// from above its far edge lies at exactly 45 degrees and a last digit moves every other dot.
/// REBORN_WIRE_CAMRAYS32: in singles from the eye, as before.
fn camera_strokes_hi(cam: &Camera, w: usize, h: usize, ground: f32) -> Option<Vec<(glam::DVec3, glam::DVec3)>> {
    if crate::envflag::flag("REBORN_WIRE_CAMRAYS32") || crate::envflag::flag("REBORN_WIRE_CAMOLD") || crate::envflag::flag("REBORN_WIRE_CAMLEN") || cam.ortho.is_some() {
        return None;
    }
    let p = Projector::new(cam, w, h);
    let (m, hi) = (p.hi?, cam.hi?);
    let f = p.lens?.0 as f64;
    let ((r, _), (u, _), (d, _)) = (m[0], m[1], m[2]);
    let at = |sx: f64, sy: f64| hi.pos + (d + r * ((sx + p.pan.0 as f64) * p.hx as f64) + u * ((sy + p.pan.1 as f64) * p.hy as f64)).normalize() * 25.0;
    let c = [at(-1.0, 1.0), at(1.0, 1.0), at(1.0, -1.0), at(-1.0, -1.0)];
    let (eye, ground) = (hi.pos - d * f, ground as f64);
    let all = (0..4).flat_map(|k| [(eye, c[k]), (c[k], c[(k + 1) % 4])]);
    Some(all.filter_map(|(a, b)| {
        let (a, b) = if a.y < b.y { (b, a) } else { (a, b) };
        if a.y < ground {
            None
        } else if b.y >= ground {
            Some((a, b))
        } else {
            Some((a, a.lerp(b, (a.y - ground) / (a.y - b.y))))
        }
    }).collect())
}

/// Draw the scene as a wireframe. `selected` objects are highlighted.
pub fn draw(scene: &Scene, w: usize, h: usize, style: &WireStyle, selected: &[usize]) -> Vec<[u8; 4]> {
    draw_with(scene, w, h, style, selected, &[], &[])
}

/// As `draw`, with the objects in `as_box` shown as their bounding box (Objects ▸ Show Object As Box).
/// `paths` are motion paths (Objects ▸ Create Path), drawn as polylines with a dot at each key.
pub fn draw_with(scene: &Scene, w: usize, h: usize, style: &WireStyle, selected: &[usize], as_box: &[usize], paths: &[Vec<Vec3>]) -> Vec<[u8; 4]> {
    // REBORN_WIRE_LAYERPAPER: draw into a transparent buffer as before, composited by the caller.
    let on_paper = style.paper && !crate::envflag::flag("REBORN_WIRE_LAYERPAPER") && style.paper_bg.as_ref().is_some_and(|b| b.len() == w * h);
    let mut px = match &style.paper_bg {
        Some(b) if on_paper => b.as_ref().clone(),
        _ => vec![if style.paper { [0, 0, 0, 0] } else { style.background }; w * h],
    };
    ON_PAPER.with(|o| o.set(on_paper));
    PLAIN.with(|o| o.set(style.plain));
    let pen = Pen { aa: style.paper, alpha: 0.5, max: false, dash: 0 };
    let dump = std::env::var("REBORN_WIRE_DEPTHDUMP").ok();
    DEPTH.with(|d| d.borrow_mut().0 = if dump.is_some() { vec![0.0; w * h] } else { Vec::new() });
    let mut pr = Projector::new(&scene.camera, w, h);
    pr.near = style.near.max(style.near_rel * scene.camera.position.length());
    if style.paper && style.hide_underground && pr.ortho.is_none() && !crate::envflag::flag("REBORN_WIRE_NOHORIZON") {
        // The horizon: where level directions meet the image, drawn under everything in blue
        // (real duck wireframe: one row of (111, 174, 238) over paper 222 and (105, 168, 232) over
        // 210, i.e. (0, 126, 254) at half opacity, across the whole document). REBORN_WIRE_NOHORIZON: none.
        let f = Vec3::new(pr.fwd.x, 0.0, pr.fwd.z).normalize_or_zero();
        if f != Vec3::ZERO {
            let side = Vec3::Y.cross(f);
            let far = 1.0e6;
            let ends: Vec<(f32, f32)> = [-0.2f32, 0.2].iter().map(|k| pr.screen(pr.cam(pr.pos + (f + side * *k) * far))).collect();
            let (a, b) = (ends[0], ends[1]);
            if (b.0 - a.0).abs() > 1e-3 {
                let slope = (b.1 - a.1) / (b.0 - a.0);
                let y_at = |x: f32| a.1 + slope * (x - a.0);
                // Bryce's horizon (0x5d4d60, colour 0x7fff, called while view flag +0x1dd is set) truncates
                // both ends' rows to integers before drawing (0x5d4e88, 0x5d4eb9): real
                // arrangingobjectscompleted's horizon at 499.97 is on row 499. REBORN_WIRE_HORIZONF:
                // fractional rows.
                let (mut ya, mut yb) = if crate::envflag::flag("REBORN_WIRE_HORIZONF") { (y_at(0.0), y_at(w as f32)) } else { (y_at(0.0).trunc(), y_at(w as f32).trunc()) };
                // Its ends in full (0x5d4d60): with A, B and C the heights of the camera's right, up
                // and forward (the middle column of its world matrix, 0x604cb0), hw and hh half the
                // document and d the focal length in pixels, zoom and all (real sulfurplanet, row 375
                // of 480, and channelmarker, row 85: real/fy4, fy5), the left end is
                // hh + (d C - hw A) / B stored as a float (0x5d4e6a) and the right one
                // hh + (d C + hw A) / B kept in the FPU's doubles, each plus the vertical pan and
                // truncated. The order of the sums decides at a whole row: real thelight 144 on the
                // left and 143 on the right (dr -3.9e-14), tlfov 144 on both (-1.6e-14, a tie once
                // the pan is added; real/rasfov), discogateway 240 on both (C 1.15e-15, real/dm2),
                // dockworld4 pitched by 0.1 (real/kp1), oldcanyon rolled 95 to 100 (rasall.sh).
                // REBORN_WIRE_HORIZONCASES: from the up vector for a level camera, the slope of the
                // projection for a rolled one and the projection for a pitched one.
                // REBORN_WIRE_HORIZONOLD: both ends from the projection.
                let old = crate::envflag::flag("REBORN_WIRE_HORIZONOLD") || crate::envflag::flag("REBORN_WIRE_HORIZONF");
                let exact = scene.camera.up.filter(|u| u.y > 0.5 && u.x.abs() < 1e-9 && u.z.abs() < 1e-9 && pr.fwd.y.abs() < 1e-6);
                let (cx, cy) = ((w / 2) as f64, (h / 2) as f64);
                let pan = (pr.pan.1 * 0.5 * h as f32) as f64;
                if old {
                } else if !crate::envflag::flag("REBORN_WIRE_HORIZONCASES") {
                    let (r, u, f) = match &pr.hi {
                        Some(m) => (m[0].0.y, m[1].0.y, m[2].0.y),
                        None => (pr.right.y as f64, pr.up.y as f64, pr.fwd.y as f64),
                    };
                    let d = h as f64 / (2.0 * pr.hy as f64);
                    let (dl, dr) = ((d * f - cx * r) / u, (cx * r + d * f) / u);
                    let l = ((cy + dl) as f32) as f64 + pan;
                    let r = (cy + dr) + pan;
                    if crate::envflag::flag("REBORN_WIRE_HORIZONDUMP") {
                        eprintln!("horizon old {ya} {yb} now {l} {r} (dl {dl:e} dr {dr:e})");
                    }
                    (ya, yb) = (l.trunc() as f32, r.trunc() as f32);
                } else if let Some(u) = exact {
                    let f = h as f64 / (2.0 * pr.hy as f64);
                    let (m1, m4, m7) = (u.x as f64, u.y as f64, u.z as f64);
                    let dl = (f * m7 - cx * m1) / m4;
                    let dr = (f * m7 + cx * m1) / m4;
                    let l = ((cy + dl) as f32) as f64 + pan;
                    (ya, yb) = (l.trunc() as f32, (cy + pan + dr).floor() as f32);
                } else if pr.fwd.y.abs() < 1e-6 {
                    let dr = cx * slope as f64;
                    let l = ((cy - dr) as f32) as f64 + pan;
                    let base = cy + pan;
                    let r = base.floor() + (base - base.floor() + dr).floor();
                    (ya, yb) = (l.trunc() as f32, r as f32);
                }
                // Colour 0x007fff, as real passes it to the rasteriser (0x5e1490's ecx+4: real thelight
                // and oldcanyon, rasall.sh). REBORN_WIRE_HORIZON7EFE: the earlier fit (0, 126, 254).
                let hc = if crate::envflag::flag("REBORN_WIRE_HORIZON7EFE") { [0, 126, 254, 255] } else { [0, 127, 255, 255] };
                line(&mut px, w, h, pen, (0.0, ya), (w as f32, yb), hc);
            }
        }
    }
    // Strokes of one object don't darken each other: each object is drawn into a layer keeping every
    // pixel's strongest coverage, and the layer is then blended over the others. Real Bryce: dense
    // single objects stay at the half-opacity tone (lighttut's lighthouse, oldcanyon's terrain band,
    // arrangingobjectscompleted's beach ball), which is what read as per-scene "opacity" before
    // (blurred diff, every stroke blended → per-object layers: oldcanyon 14.20 → 7.81, thelight 24.3 →
    // 19.8, lighttut 0.78 → 0.51, arrangingobjectscompleted 1.25 → 1.16, duck 0.238 → 0.214, statue
    // 0.221 → 0.174, calypso 1.671 → 1.678). One layer for the whole view scores about the same
    // except calypso (1.80), whose stacked dish parts do darken each other; one layer per family
    // colour 1.76. REBORN_WIRE_BLEND=over: every stroke blended (the old look); =max: one layer.
    let blend = std::env::var("REBORN_WIRE_BLEND").unwrap_or_default();
    // With Bryce's rasteriser (`bryce_raster`) every stroke is blended straight into the image, as its
    // line routine does (0x5e1020: d += (c - d) * a / 256); REBORN_WIRE_BLEND=layers keeps the layers.
    let layered = style.paper && if bryce_raster() { blend == "layers" } else { blend != "over" };
    // Every object stroke in world space, so the ground shadows can go down first.
    let mut strokes: Vec<(Vec3, Vec3, [u8; 4], usize)> = Vec::new();
    // The strokes' ends in the file's doubles, where the object still has them (see `segment64`).
    let mut exact: Vec<Option<(glam::DVec3, glam::DVec3)>> = Vec::new();
    let world_hi = |o: &crate::scene::Object, a: Vec3, b: Vec3, wa: Vec3, wb: Vec3| -> Option<(glam::DVec3, glam::DVec3)> {
        let (inv, t) = o.xform.as_ref()?.hi?;
        let m = inv.inverse();
        let (mut p, mut q) = (m * a.as_dvec3() + t, m * b.as_dvec3() + t);
        const Y0: f64 = -0.01;
        if style.hide_underground {
            if p.y < Y0 && q.y >= Y0 {
                p = p.lerp(q, (Y0 - p.y) / (q.y - p.y));
            } else if q.y < Y0 && p.y >= Y0 {
                q = q.lerp(p, (Y0 - q.y) / (p.y - q.y));
            }
        }
        // Only where it is the line just worked in singles (not cut otherwise, not moved since).
        let near = |x: glam::DVec3, y: Vec3| (x - y.as_dvec3()).length() <= 1e-5 * (1.0 + y.length() as f64);
        (near(p, wa) && near(q, wb) && !crate::envflag::flag("REBORN_WIRE_SCREEN32")).then_some((p, q))
    };
    // Each stroke's colour before the depth fade (the shadow pass derives its own from it).
    let mut base: Vec<[u8; 4]> = Vec::new();
    // Bryce fades every object line toward (202, 202, 202) with its depth (view flag +0x1df, on by
    // default at 0x5d2280): the scene's box (0x56dc40) gives the nearest and farthest camera depths
    // of its eight corners (0x5d36fc-0x5d3906, the camera matrix +0x210), +0x1f4 = 0.5 (+0x1e8) /
    // max(far - near, 1), and each segment's colour moves toward +0x1d4 (0xcacaca, 0x5d222e) by
    // t / 256, t = clamp(trunc(((z0 + z1) / 2 - near) * +0x1f4 * 256), 0, 256) (0x5d327d-0x5d339c),
    // z the ends' camera depths after the ground cut and before the near clip.
    // REBORN_WIRE_NOFADE: no fade.
    let fade: Option<(f32, f32)> = (!crate::envflag::flag("REBORN_WIRE_NOFADE") && style.paper).then(|| {
        // The scene box (0x56dc40) is the union over the scene's top-level list of each item's local
        // box (vtable +0x184) taken to world by its eight corners (0x5ca1c0). gdb on real
        // arrangingobjectscompleted: planes flat at their height, terrains their whole box (not their
        // heights), the sun light -1..1 about the origin, the camera a unit cube turned by its heading
        // about its position. REBORN_WIRE_FADETIGHT: the objects' outlines only.
        let (mut bl, mut bh) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        let tight = crate::envflag::flag("REBORN_WIRE_FADETIGHT");
        let mut add = |p: Vec3| {
            bl = bl.min(p);
            bh = bh.max(p);
        };
        // Not the lights' lit volumes, which are no items of that list: movingsmoker's fills 256 units
        // and hid the fade of its top view (real/op_movingsmoker s2). REBORN_WIRE_FADEVOLUMES: them too.
        let volumes = !crate::envflag::flag("REBORN_WIRE_FADEVOLUMES");
        let listed = scene.objects.iter().enumerate().filter(|(i, _)| !(volumes && scene.light_volumes.contains(i))).map(|(_, o)| o);
        for o in listed.chain(scene.wire_only.iter()) {
            let bx = if tight {
                local_bounds(&o.shape)
            } else {
                match &o.shape {
                    Shape::Plane { y } => Some((Vec3::new(-5.0, *y, -5.0), Vec3::new(5.0, *y, 5.0))),
                    Shape::Cube { min, max } if min.x <= -1000.0 => Some((Vec3::new(-5.0, min.y, -5.0), Vec3::new(5.0, max.y, 5.0))),
                    Shape::Terrain(_) => Some((Vec3::splat(-0.5), Vec3::splat(0.5))),
                    Shape::Sphere { center, radius } => Some((*center - Vec3::splat(*radius), *center + Vec3::splat(*radius))),
                    Shape::Cylinder | Shape::Cone => Some((Vec3::splat(-0.5), Vec3::splat(0.5))),
                    Shape::Disk => Some((Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 0.0, 0.5))),
                    Shape::Torus { ring, tube } => Some((-Vec3::new(ring + tube, *tube, ring + tube), Vec3::new(ring + tube, *tube, ring + tube))),
                    _ => local_bounds(&o.shape),
                }
            };
            let Some((a, b)) = bx else { continue };
            let (m, t): (Mat3, Vec3) = match &o.xform {
                Some(x) => (x.to_local.inverse(), x.origin),
                None => (Mat3::IDENTITY, Vec3::ZERO),
            };
            for k in 0..8 {
                let c = Vec3::new(if k & 1 == 0 { a.x } else { b.x }, if k & 2 == 0 { a.y } else { b.y }, if k & 4 == 0 { a.z } else { b.z });
                add(m * c + t);
            }
        }
        if !tight {
            add(Vec3::splat(-1.0));
            add(Vec3::splat(1.0));
            // The document camera: Director's View draws it as an object (`camera_obj`), else it is
            // the view's own eye.
            let cam = match style.camera_obj.as_ref().or(style.fade_cam.as_ref()) {
                Some(c) => Some((c.position, c.target - c.position)),
                None => pr.ortho.is_none().then_some((pr.pos, pr.fwd)),
            };
            // Turned by the camera's whole frame: real statue's camera looks 47 degrees down and its
            // fade range (gdb on the view, +0x1ec / +0x1f0: near -3.2549, far 21.3006) needs the
            // cube's pitch (and the lights below); for a level camera this is the heading turn.
            // REBORN_WIRE_FADEHEADING: heading only, as before.
            if let Some((cp, cf)) = cam {
                let e = if crate::envflag::flag("REBORN_WIRE_FADEHEADING") {
                    let f = Vec3::new(cf.x, 0.0, cf.z).normalize_or_zero();
                    Vec3::new(f.x.abs() + f.z.abs(), 1.0, f.x.abs() + f.z.abs())
                } else {
                    let f = cf.normalize_or_zero();
                    let r = f.cross(Vec3::Y).normalize_or_zero();
                    let (r, u) = if r.length_squared() > 0.5 { (r, r.cross(f)) } else { (Vec3::X, Vec3::Z) };
                    r.abs() + u.abs() + f.abs()
                };
                add(cp - e);
                add(cp + e);
            }
            // Each light (not the sun, already in) as its local -0.5..0.5 cube through its frame:
            // with these, statue's range comes out at -3.2556 / 21.2991. REBORN_WIRE_FADENOLIGHTS:
            // none.
            if !crate::envflag::flag("REBORN_WIRE_FADENOLIGHTS") {
                for l in scene.lights.iter().filter(|l| l.parallel.is_none()) {
                    let (m, t) = light_frame(l);
                    for k in 0..8 {
                        let c = Vec3::new(if k & 1 == 0 { -0.5 } else { 0.5 }, if k & 2 == 0 { -0.5 } else { 0.5 }, if k & 4 == 0 { -0.5 } else { 0.5 });
                        add(m * c + t);
                    }
                }
            }
        }
        // One world-aligned box for the scene, then its eight corners in camera space.
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        if bl.x <= bh.x {
            for k in 0..8 {
                let c = Vec3::new(if k & 1 == 0 { bl.x } else { bh.x }, if k & 2 == 0 { bl.y } else { bh.y }, if k & 4 == 0 { bl.z } else { bh.z });
                let z = (c - pr.pos).dot(pr.fwd);
                lo = lo.min(z);
                hi = hi.max(z);
            }
        }
        if crate::envflag::flag("REBORN_WIRE_FADEDUMP") {
            eprintln!("fade near {lo} far {hi} box {bl} {bh} view hx {} hy {} pos {:?} fwd {:?}", pr.hx, pr.hy, pr.pos, pr.fwd);
        }
        // REBORN_WIRE_FADESET=near,far: that range, to try one.
        if let Some((a, b)) = std::env::var("REBORN_WIRE_FADESET").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))) {
            (lo, hi) = (a, b);
        }
        (lo, style.fade_amount / (hi - lo).max(1.0))
    }).filter(|f| f.0 < f32::MAX);
    // For each stroke, whether it is on the near side of a selected object (see below).
    let mut front: Vec<bool> = Vec::new();
    // Hidden objects (Scene::wire_only) after the others, never selected or flagged. Drawn in the
    // scene's record order (Scene::wire_order: real draws each group's box where the group sits in
    // the list, before the objects after it) while that is a permutation of the current items;
    // REBORN_WIRE_INDEXORDER: index order, as before.
    let all: Vec<&crate::scene::Object> = scene.objects.iter().chain(scene.wire_only.iter()).collect();
    let order: Vec<usize> = {
        let o = &scene.wire_order;
        let ok = o.len() == all.len() && !crate::envflag::flag("REBORN_WIRE_INDEXORDER") && {
            let mut seen = vec![false; all.len()];
            o.iter().all(|&i| i < seen.len() && !std::mem::replace(&mut seen[i], true))
        };
        if crate::envflag::flag("REBORN_WIRE_ORDERDUMP") {
            eprintln!("wire order ok {ok} len {} items {} order {:?}", o.len(), all.len(), o);
        }
        if ok { o.clone() } else { (0..all.len()).collect() }
    };
    // A light's lines, in world space with their colours: its outline (`light_outline`) in its
    // family colour (the selection colour when selected), cut at the ground and depth-faded like
    // an object's, since lights are items of the scene's list too. REBORN_WIRE_LIGHTNOFADE: neither.
    let light_strokes = |k: usize, l: &crate::scene::Light| -> Vec<(Vec3, Vec3, [u8; 4])> {
        let (m, t) = light_frame(l);
        let col = if style.light_sel(k) { style.selected } else { l.wire.map(|c| [c[0], c[1], c[2], 255]).unwrap_or([252, 239, 7, 255]) };
        let lfade = !crate::envflag::flag("REBORN_WIRE_LIGHTNOFADE");
        let mut out = Vec::new();
        for (a, b) in light_outline(l) {
            let (mut wa, mut wb) = (m * a + t, m * b + t);
            let mut c = col;
            if lfade {
                if style.hide_underground && !crate::envflag::flag("REBORN_WIRE_UNDERGROUND") {
                    const Y0: f32 = -0.01;
                    if wa.y < Y0 && wb.y < Y0 {
                        continue;
                    }
                    if wa.y < Y0 {
                        wa = wa.lerp(wb, (Y0 - wa.y) / (wb.y - wa.y));
                    } else if wb.y < Y0 {
                        wb = wb.lerp(wa, (Y0 - wb.y) / (wa.y - wb.y));
                    }
                }
                if let Some((near, k)) = fade {
                    let zm = ((wa - pr.pos).dot(pr.fwd) + (wb - pr.pos).dot(pr.fwd)) * 0.5;
                    let f = (((zm - near) * k * 256.0) as i32).clamp(0, 256);
                    for ch in 0..3 {
                        c[ch] = (c[ch] as i32 + ((style.fade_to[ch] as i32 - c[ch] as i32) * f >> 8)) as u8;
                    }
                }
            }
            out.push((wa, wb, c));
        }
        out
    };
    // Real draws each light where its record comes in the scene's list (calypso, tlprobe2.sh: each
    // dish's hidden sphere, its two cone lights, then the visible sphere), so the objects after it
    // go over its lines: the dish rings cover the cone lights' white strokes. Here a light goes
    // where its lit-volume item is in the order (Scene::light_slots). Only outline-drawn lights
    // (not the star). REBORN_WIRE_LIGHTSLAST: every light after the objects, as before.
    let star = !style.paper || crate::envflag::flag("REBORN_WIRE_LIGHTSTAR");
    let slot_of: std::collections::HashMap<usize, usize> = if !crate::envflag::flag("REBORN_WIRE_LIGHTSLAST") && !star {
        scene.light_slots.iter().filter(|&&(k, v)| {
            scene.light_volumes.contains(&v)
                && scene.lights.get(k).is_some_and(|l| !(l.parallel.is_some() && !square_lights()) && !(l.wire_hidden && !style.light_sel(k)))
        }).map(|&(k, v)| (v, k)).collect()
    } else {
        Default::default()
    };
    let mut slotted: Vec<usize> = slot_of.values().copied().collect();
    // A light made in the app is an item of the list like any object: it is drawn after what
    // was made before it and under what was made later, and the Director's View camera goes
    // over it. Real, new document: a sphere then a radial light has the light's lines over the
    // sphere's where they meet, a light then a sphere the sphere's over the light's, and the
    // camera's blue square lies over the light either way (real/ord_a, real/ord_b,
    // real/lights1). Ours drew such lights after everything. REBORN_WIRE_NEWLIGHTSLAST: as
    // before.
    let made: Vec<(usize, usize)> = if star || crate::envflag::flag("REBORN_WIRE_NEWLIGHTSLAST") {
        Vec::new()
    } else {
        scene.light_made.iter().copied().filter(|&(k, _)| {
            !slotted.contains(&k) && scene.lights.get(k).is_some_and(|l| !(l.parallel.is_some() && !square_lights()) && !(l.wire_hidden && !style.light_sel(k)))
        }).collect()
    };
    slotted.extend(made.iter().map(|m| m.0));
    let items = all.len();
    for (i, o) in order.into_iter().map(|i| (i, Some(all[i]))).chain(std::iter::once((items, None))) {
        for &(k, n) in &made {
            if n == i || (i == items && n > items) {
                for (a, b, c) in light_strokes(k, &scene.lights[k]) {
                    strokes.push((a, b, c, LIGHT_STROKE + k));
                    base.push(c);
                }
            }
        }
        let Some(o) = o else { break };
        if let Some(&k) = slot_of.get(&i) {
            for (a, b, c) in light_strokes(k, &scene.lights[k]) {
                strokes.push((a, b, c, LIGHT_STROKE + k));
                base.push(c);
            }
            continue;
        }
        let (m, t): (Mat3, Vec3) = match &o.xform {
            Some(x) => (x.to_local.inverse(), x.origin),
            None => (Mat3::IDENTITY, Vec3::ZERO),
        };
        // A light's lit volume is not an object of the view: real calypso shows each cone light as a
        // pyramid in its family colour and nothing of the volume. REBORN_WIRE_LIGHTVOL draws them.
        if style.hidden.contains(&i) || (scene.light_volumes.contains(&i) && !crate::envflag::flag("REBORN_WIRE_LIGHTVOL")) {
            continue;
        }
        // REBORN_WIRE_ONLY=<i>[,<j>..]: draw only these objects (measuring tool; -1 draws none).
        if let Ok(v) = std::env::var("REBORN_WIRE_ONLY") {
            if !v.split(',').filter_map(|x| x.trim().parse::<i64>().ok()).any(|k| k == i as i64) {
                continue;
            }
        }
        if style.origins.contains(&i) && crate::envflag::flag("REBORN_ORIGIN_CROSS") {
            for d in [Vec3::X, Vec3::Y, Vec3::Z] {
                if let Some((a, b)) = pr.segment(t - d * 0.4, t + d * 0.4) {
                    line(&mut px, w, h, pen, a, b, [0, 150, 0, 255]);
                }
            }
        }
        // The object's family colour (Object::wire), else the view's default.
        let fam = o.wire.map(|c| [c[0], c[1], c[2], 255]);
        let mut col = if selected.contains(&i) { style.selected } else { fam.unwrap_or(style.object) };
        // The object a link drag is over: (131, 131, 225) on paper 210, (52, 52, 240) at the
        // usual half opacity (real/link1).
        if matches!(style.link, Some((Some(k), _)) if k == i) && i < scene.objects.len() {
            col = LINK_BLUE;
        }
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
            // Real duck and arrangingobjectscompleted: 8 cells a side over local -5..5 (F1 0.988 against
            // the real duck's purple grid; 10 cells over -20..20, the old guess, 0.19).
            // REBORN_WIRE_PLANE=<cells/2>,<half extent>: another grid (10,20 the old one).
            let (n, ext) = std::env::var("REBORN_WIRE_PLANE").ok().and_then(|v| { let mut i = v.split(','); Some((i.next()?.parse().ok()?, i.next()?.parse().ok()?)) }).unwrap_or((4, 5.0));
            // Real statue (tlprobe10.sh, segments at 0x5d30a0): the nine lines along z (x = -10 ..
            // 10 local), then the nine along x, each from its -10 end. REBORN_WIRE_PLANEPAIRS: the
            // two directions interleaved, as before.
            // Shown as a box it is the flat box round the grid (real/mk5 s3).
            // REBORN_ASBOX_PLANEGRID: the whole grid, as before.
            let lines: Vec<(Vec3, Vec3)> = if as_box.contains(&i) && !crate::envflag::flag("REBORN_ASBOX_PLANEGRID") {
                box_edges(Vec3::new(-ext, y, -ext), Vec3::new(ext, y, ext))
            } else if crate::envflag::flag("REBORN_WIRE_PLANEPAIRS") {
                (-n..=n).flat_map(|k| {
                    let f = k as f32 * ext / n as f32;
                    [(Vec3::new(f, y, -ext), Vec3::new(f, y, ext)), (Vec3::new(-ext, y, f), Vec3::new(ext, y, f))]
                }).collect()
            } else {
                let f = |k: i32| k as f32 * ext / n as f32;
                (-n..=n).map(|k| (Vec3::new(f(k), y, -ext), Vec3::new(f(k), y, ext)))
                    .chain((-n..=n).map(|k| (Vec3::new(-ext, y, f(k)), Vec3::new(ext, y, f(k)))))
                    .collect()
            };
            {
                for (a, b) in lines {
                    // A locked plane is paler too (real/xa_renderanimate_0, whose Plane 1 is locked:
                    // 2289 pixels off). REBORN_WIRE_PLANELOCKFULL: as an unlocked one, as before.
                    let c = if selected.contains(&i) {
                        style.selected
                    } else if style.locked.contains(&i) && !crate::envflag::flag("REBORN_WIRE_LOCKFULL") && !crate::envflag::flag("REBORN_WIRE_PLANELOCKFULL") {
                        lock_pale(fam.unwrap_or(style.ground), style)
                    } else {
                        fam.unwrap_or(style.ground)
                    };
                    // Below the ground it is dropped or cut like any line (a mesh turned into a
                    // plane 2.1 under it shows its handles alone, real/cv2 s7).
                    // REBORN_WIRE_PLANEUNDER: drawn there too, as before.
                    let (wa, wb) = if crate::envflag::flag("REBORN_WIRE_PLANEUNDER") {
                        (m * a + t, m * b + t)
                    } else {
                        match motion_segs(&[m * a + t, m * b + t], style).first() {
                            Some(&s) => s,
                            None => continue,
                        }
                    };
                    base.push(c);
                    // Plane lines go through the same line-list add (0x5d30a0) and so get the
                    // depth fade like any other. REBORN_WIRE_PLANENOFADE: unfaded.
                    let mut fc = c;
                    if let Some((near, k)) = fade.filter(|_| !crate::envflag::flag("REBORN_WIRE_PLANENOFADE")) {
                        let zm = ((wa - pr.pos).dot(pr.fwd) + (wb - pr.pos).dot(pr.fwd)) * 0.5;
                        let t = (((zm - near) * k * 256.0) as i32).clamp(0, 256);
                        for ch in 0..3 {
                            fc[ch] = (fc[ch] as i32 + ((style.fade_to[ch] as i32 - fc[ch] as i32) * t >> 8)) as u8;
                        }
                    }
                    exact.resize(strokes.len(), None);
                    exact.push(world_hi(o, a, b, wa, wb));
                    strokes.push((wa, wb, fc, i));
                }
            }
            continue;
        }
        // Group bounding boxes are drawn like any line: the group's wire (vtable 0x628d30 +0x190 =
        // 0x54f1e0) passes its local box to 0x5d4350, which adds its twelve edges through the
        // ordinary line add (0x5d30a0) in the group's colour. The half strength fitted earlier on
        // arrangingobjectscompleted and lighttut was standing in for the depth fade, not there
        // then. Blurred difference, half -> full: arrangingobjectscompleted 1.37 -> 0.52, thelight
        // 0.77 -> 0.64, calypso 0.70 -> 0.65, lighttut 1.22 -> 1.17. The colour's alpha carries the
        // factor. REBORN_WIRE_GROUPALPHA=<factor> (0.5: the old rule).
        // A selected group's box is as strong as object lines (real/olib2: the Boolean Lesson #3
        // box's top edge at green 131 over paper 222, a sphere line's strength).
        // REBORN_WIRE_SELGROUPHALF: half like the rest.
        let sel_full = selected.contains(&i) && !crate::envflag::flag("REBORN_WIRE_SELGROUPHALF");
        if i >= scene.objects.len() + scene.wire_only.len().saturating_sub(scene.group_boxes) && !sel_full {
            let f = std::env::var("REBORN_WIRE_GROUPALPHA").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
            col[3] = (255.0 * f.clamp(0.0, 1.0)) as u8;
        }
        // A locked object's lines are half as strong: real/lock2 against real/nolock, the same new
        // ellipsoid in the duck scene deselected, darkness over the paper locked / unlocked 0.489
        // (least squares; 0.48-0.51 in every darkness band). Real lighttut's four locked objects
        // (Terrain 1, the light house base, Cylinder 1, Torus 1) are 0.48-0.59 of ours unhalved,
        // its unlocked ones about 0.9. Selected, it is drawn as usual (real/lock1).
        // REBORN_WIRE_LOCKFULL: full strength.
        // Bryce itself (0x5d3f02-0x5d3fa0): when the object or a group above it has flag +0x878
        // bit 1 (vtable +0xb4 = 0x575ec0), its colour is moved 0.6 of the way (0x3f19999a) to the
        // fade colour 0xcacaca, per channel in floats of 1/255, truncated; it is drawn at the
        // usual strength. REBORN_WIRE_LOCKHALF: the fitted half opacity instead.
        // The shadow pass takes the colour before this (0x5d3fed works from the +0x888 floats).
        let shadow_col = col;
        if style.locked.contains(&i) && !selected.contains(&i) && !crate::envflag::flag("REBORN_WIRE_LOCKFULL") {
            if crate::envflag::flag("REBORN_WIRE_LOCKHALF") {
                col[3] = (col[3] as f32 * 0.5).round() as u8;
            } else {
                col = lock_pale(col, style);
            }
        }
        // While a link or target drag is on, everything is drawn coarser. REBORN_WIRE_DRAGN=<steps>
        // (32: full detail).
        let underground_cut = !crate::envflag::flag("REBORN_WIRE_UNDERGROUND");
        let dragn = (style.dragging || style.link.is_some()).then(|| std::env::var("REBORN_WIRE_DRAGN").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(style.res[0]));
        let mut edges = if as_box.contains(&i) { let (a, b) = shown_box(o); box_edges(a, b) } else if let (true, Shape::Cube { min, max }) = (o.light_box && !crate::envflag::flag("REBORN_WIRE_LIGHTSOLID_LATTICE"), &o.shape) { light_solid_edges(*min, *max) } else if let Some(n) = dragn { outline_n(&o.shape, n) } else if style.half_res.contains(&i) && !crate::envflag::flag("REBORN_WIRE_NOHALF") { outline_n(&o.shape, style.res[2]) } else { outline_n(&o.shape, style.res[1]) };
        // A group's box is its twelve edges, without a cube's face lines (12 segments for each
        // group, vtable 0x628d30, where a cube adds 48: gdb on real rendertut, real/cubeprobe).
        if i >= scene.objects.len() + scene.wire_only.len().saturating_sub(scene.group_boxes) {
            if let Shape::Cube { min, max } = &o.shape {
                edges = box_edges(*min, *max);
            }
        }
        // Corner triangles on a group's box (Bryce's group wire 0x54f1e0, when 0x54d210 holds; see
        // br3 `group_has_ticks`): at each corner the points 0.15 (0x628f08) of the way along its
        // three edges, joined. gdb on real arrangingobjectscompleted: 24 segments after the 12 edges,
        // the points at 0.150 of each edge.
        let first_box = scene.objects.len() + scene.wire_only.len().saturating_sub(scene.group_boxes);
        if i >= first_box && scene.group_ticks.get(i - first_box).copied().unwrap_or(false) && !as_box.contains(&i) {
            let c = |k: u8| Vec3::new(if k & 1 != 0 { 0.5 } else { -0.5 }, if k & 2 != 0 { 0.5 } else { -0.5 }, if k & 4 != 0 { 0.5 } else { -0.5 });
            for k in 0..8u8 {
                let p = [1u8, 2, 4].map(|b| c(k).lerp(c(k ^ b), 0.15));
                edges.extend([(p[0], p[1]), (p[1], p[2]), (p[2], p[0])]);
            }
        }
        // A moved origin's line, first, from the centre (Scene::origin_lines).
        if let Some(&(_, p)) = scene.origin_lines.iter().find(|(k, _)| *k == i) {
            if m.determinant().abs() > crate::scene::tiny_det() && !as_box.contains(&i) {
                edges.insert(0, (Vec3::ZERO, p));
            }
        }
        // The selection is drawn as two layers, the side facing away and the side facing the
        // camera, each keeping its strongest coverage and the near one blended over the far one, so
        // its lines only strengthen where front crosses back. Share of line pixels above half
        // opacity on new objects in the duck scene (real / two layers / one layer / every stroke
        // blended): sphere 440 / 392 / 9 / 747 of about 4600, cylinder 87 / 103 / 1 / 126, cone
        // 60 / 85 / 0, torus 442 / 180 / 4 / 1631 (real/new_*). REBORN_WIRE_SEL1: one layer.
        let two = style.paper && i < scene.objects.len() && selected.contains(&i) && !as_box.contains(&i) && !crate::envflag::flag("REBORN_WIRE_SEL1") && !matches!(o.shape, Shape::Mesh(_) | Shape::Terrain(_));
        let nm = if two { m.inverse().transpose() } else { m };
        let lc = if two { local_bounds(&o.shape).map_or(Vec3::ZERO, |(lo, hi)| (lo + hi) * 0.5) } else { Vec3::ZERO };
        for (a, b) in edges {
            let (mut wa, mut wb) = (m * a + t, m * b + t);
            // Bryce's line-list add (0x5d30a0) takes each segment in world space and, while the view's
            // flag +0x1dd is set, drops it when both ends are below y = -0.01 (0x62c6e0) and cuts it at
            // that height when one is (0x5d3151-0x5d3227). The flag is the display option "hide
            // underground shadows" (0x409721 copies it from the option toggled at 0x41455c, string
            // 0x62f72c), on by default (0x5d2264). gdb on real oldcanyon: 173 of the first terrain's
            // 681 segments pass. REBORN_WIRE_UNDERGROUND: no cut.
            if style.hide_underground && underground_cut {
                const Y0: f32 = -0.01;
                let (ya, yb) = (wa.y, wb.y);
                if ya < Y0 && yb < Y0 {
                    continue;
                }
                if ya < Y0 {
                    wa = wa.lerp(wb, (Y0 - ya) / (yb - ya));
                } else if yb < Y0 {
                    wb = wb.lerp(wa, (Y0 - yb) / (ya - yb));
                }
            }
            if two {
                let mid = (a + b) * 0.5;
                // Near and far are told apart from the object's centre. For a torus the tube's own
                // facing was tried too and overshoots (622 pixels above half opacity against the
                // real 442; from the centre 180), with a worse blurred difference (0.774 / 0.754).
                let n = mid - lc;
                let wm = m * mid + t;
                let to_eye = if pr.ortho.is_some() { -pr.fwd } else { pr.pos - wm };
                if (nm * n).dot(to_eye) > 0.0 {
                    front.resize(strokes.len(), false);
                    front.push(true);
                }
            }
            base.push(shadow_col);
            let col = match fade {
                Some((near, k)) => {
                    let zm = ((wa - pr.pos).dot(pr.fwd) + (wb - pr.pos).dot(pr.fwd)) * 0.5;
                    let t = (((zm - near) * k * 256.0) as i32).clamp(0, 256);
                    let mut c = col;
                    for ch in 0..3 {
                        c[ch] = (c[ch] as i32 + ((style.fade_to[ch] as i32 - c[ch] as i32) * t >> 8)) as u8;
                    }
                    c
                }
                None => col,
            };
            exact.resize(strokes.len(), None);
            exact.push(world_hi(o, a, b, wa, wb));
            strokes.push((wa, wb, col, i));
        }
    }
    // Motion paths: ribbons in the path's family colour, depth-faded like object lines; the
    // selected one in the selection colour (real/pathlib3).
    for (pi, pl) in style.paths.iter().enumerate() {
        let col = if style.path_sel(pi) { style.selected } else { pl.colour.map_or(style.object, |c| [c[0], c[1], c[2], 255]) };
        // Cut at the ground like every line the list add takes, shadow and all (0x5d3143..0x5d322b:
        // nothing of one wholly below; real/mk8 s3, a path under the ground: no shadow).
        // REBORN_PATH_UNDERGROUND: whole, as before.
        for (wa, wb) in path_ribbon(pl).into_iter().flat_map(|(a, b)| if crate::envflag::flag("REBORN_PATH_UNDERGROUND") { vec![(a, b)] } else { motion_segs(&[a, b], style) }) {
            base.push(col);
            let mut c = col;
            if let Some((near, k)) = fade {
                let zm = ((wa - pr.pos).dot(pr.fwd) + (wb - pr.pos).dot(pr.fwd)) * 0.5;
                let t = (((zm - near) * k * 256.0) as i32).clamp(0, 256);
                for ch in 0..3 {
                    c[ch] = (c[ch] as i32 + ((style.fade_to[ch] as i32 - c[ch] as i32) * t >> 8)) as u8;
                }
            }
            strokes.push((wa, wb, c, PATH_STROKE));
        }
    }
    if let Some(cam) = style.camera_obj.as_ref().filter(|_| !crate::envflag::flag("REBORN_WIRE_NOCAMOBJ")) {
        // Real's camera rays go through the line-list add like any line, cut at y -0.01 (0x62c6e0)
        // when underground lines are hidden; that end decides the dots' phase (mask 1 counted from
        // it). REBORN_WIRE_CAMGROUND: cut at the shadow ground as before.
        let cam_cut = if style.hide_underground && !crate::envflag::flag("REBORN_WIRE_CAMGROUND") { -0.01 } else { style.shadow_y };
        // Depth-faded like every line the list add takes (0x5d327d: real arrangingobjectscompleted's
        // camera rays come to the rasteriser as 0x66..0x76 greys, not the unfaded 0x5a).
        // The body stays unfaded (fading it too takes arrangingobjectscompleted from 0.034 to
        // 0.086). REBORN_WIRE_CAMNOFADE: unfaded, as before.
        let cfade = |a: Vec3, b: Vec3, c: [u8; 4]| match fade.filter(|_| !crate::envflag::flag("REBORN_WIRE_CAMNOFADE")) {
            Some((near, k)) => {
                let zm = ((a - pr.pos).dot(pr.fwd) + (b - pr.pos).dot(pr.fwd)) * 0.5;
                let t = (((zm - near) * k * 256.0) as i32).clamp(0, 256);
                let mut c = c;
                for ch in 0..3 {
                    c[ch] = (c[ch] as i32 + ((style.fade_to[ch] as i32 - c[ch] as i32) * t >> 8)) as u8;
                }
                c
            }
            None => c,
        };
        // Their colour before the fade is 0x444444: gdb at the fade (0x5d328b, rayz.sh) on real
        // arrangingobjectscompleted gives the four rays' depths as ours (eye 15.7903, ends -6.1407,
        // -2.8821, 7.2454, 5.9008: t 66, 74, 97, 94) and 0x44 + (0xca - 0x44) t / 256 is the 0x66,
        // 0x6a, 0x76, 0x75 they are drawn in. REBORN_WIRE_CAMOBJCOL: the object colour, as before.
        let cam_col = if crate::envflag::flag("REBORN_WIRE_CAMOBJCOL") { style.object } else { [0x44, 0x44, 0x44, 255] };
        let (cw, ch) = style.camera_size.unwrap_or((w, h));
        let rays: Vec<(Vec3, Vec3, Option<(glam::DVec3, glam::DVec3)>)> = match camera_strokes_hi(cam, cw, ch, cam_cut) {
            Some(v) => v.into_iter().map(|(a, b)| (a.as_vec3(), b.as_vec3(), Some((a, b)))).collect(),
            None => camera_strokes(cam, cw, ch, cam_cut).into_iter().map(|(a, b)| (a, b, None)).collect(),
        };
        for (a, b, e) in rays.into_iter().filter(|_| style.camera_fov) {
            exact.resize(strokes.len(), None);
            exact.push(e);
            strokes.push((a, b, cfade(a, b, cam_col), CAMERA_STROKE));
            base.push(style.object);
        }
        // The lens line (the body's first segment) is black, depth-faded like any line: gdb at the
        // rasteriser (0x5e1490) shows it in 0x1f1f1f on real lighttut, whose view looks down it (the
        // centre pixel 222 -> 137), and 0x565656 on arrangingobjectscompleted, where its depth gives
        // t 110 and 202 x 110 / 256 = 86. Its shadow is the body's (below). REBORN_WIRE_BLUELENS:
        // the body's blue.
        let black_lens = !crate::envflag::flag("REBORN_WIRE_BLUELENS") && !crate::envflag::flag("REBORN_WIRE_OLDCAMBODY");
        // The body is 0x000bf4, depth-faded like any line: gdb at the rasteriser in real duck's
        // left view (real/orthoras.sh; fade range 487.50..523.49, the camera 488.9 deep, t 5) has
        // its lines in 0x040ff3, 0x0510f2, 0x0712f2, 0x020df3, 0x030ef3, the lens in 0x060606 and
        // the rays in 0x49..0x6f greys. At the middle depths of a camera view that fade gives the
        // (90, 96, 222) used unfaded before, which was too pale close to the near plane: the
        // camera in the orthographic views (real/views). REBORN_WIRE_CAMBODYOLD: as before.
        let body_old = crate::envflag::flag("REBORN_WIRE_CAMBODYOLD");
        for (n, (a, mut b)) in camera_body(cam, w, h).into_iter().enumerate() {
            // Dragged by its lens line, the camera has that line reach to the point it looks at
            // (0x52f7fb..0x52f883; real/sl1 s6).
            if let (0, Some(p)) = (n, style.aim.or(style.cam_tracks)) {
                b = p;
            }
            let c = if n == 0 && black_lens {
                cfade(a, b, [0, 0, 0, 255])
            } else if body_old {
                [90, 96, 222, 255]
            } else if style.sel_cam {
                cfade(a, b, style.selected)
            } else {
                let c = style.camera_colour;
                cfade(a, b, [c[0], c[1], c[2], 255])
            };
            // Cut at the ground like any line: b3dboxanim's camera, seen from the Director's place,
            // reaches under it (real/xa_b3dboxanim_0: its four lower edges end there).
            // REBORN_WIRE_CAMBODYWHOLE: whole, as before.
            let parts = if crate::envflag::flag("REBORN_WIRE_CAMBODYWHOLE") { vec![(a, b)] } else { motion_segs(&[a, b], style) };
            for (a, b) in parts {
                strokes.push((a, b, c, CAMERA_BODY));
                base.push(if body_old { [90, 96, 222, 255] } else { c });
            }
        }
    }
    front.resize(strokes.len(), false);
    // A mesh's triangles are blended one by one, so shared edges and crossings build up, where a
    // primitive's lines never do: a new 142 polygon stone drawn in full has a quarter of its red
    // pixels at green 30-60 over paper 222 (two or three strokes at 0.5), against none below 60
    // for ours when the whole mesh shared one layer (real/stone7). REBORN_WIRE_MESHMAX: one layer.
    let mesh_acc = !crate::envflag::flag("REBORN_WIRE_MESHMAX");
    let nobj = scene.objects.len();
    let per_tri = |i: usize| mesh_acc && i < nobj && matches!(scene.objects[i].shape, Shape::Mesh(_)) && !as_box.contains(&i);
    let sel_acc = crate::envflag::flag("REBORN_WIRE_SELOVER");
    let sel_over = |i: usize| sel_acc && selected.contains(&i);
    if style.paper && style.shadow_alpha > 0.0 {
        // Ground shadows: each stroke dropped straight down onto y 0, drawn faintly in its own colour
        // under everything. Real duck wireframe: a grey copy of the duck and a pale pink copy of the
        // raised water-plane grid below them; real calypso: blue bands under the floating terrain and
        // filled ellipses under the dishes. Fitted on duck and calypso: ground y 0 (blurred diff
        // 0.24 / 1.68 against 0.40 / 1.81 at -0.5 and 0.40 / 1.85 at 0.5), opacity 0.1 (0.15: 0.27 /
        // 1.72; none: 0.34 / 1.99). REBORN_WIRE_SHADOW=<alpha>[,<ground y>] in the app; 0 hides them.
        let sp = Pen { aa: pen.aa, alpha: style.shadow_alpha, max: false, dash: 0 };
        // A dotted or dashed object's shadow is dotted or dashed like it (real duck's skull after
        // the n and i keys, real/pk8 s2, s4). REBORN_WIRE_SHSOLID: solid, as before.
        // So is that of a group's box (real/rl2 s6).
        let sh_dash = |i: usize| -> u8 {
            if crate::envflag::flag("REBORN_WIRE_SHSOLID") {
                return 0;
            }
            let grouped = crate::envflag::flag("REBORN_WIRE_ROLEGROUPED");
            let of_box = || scene.wire_only.get(i - scene.objects.len()).filter(|_| !crate::envflag::flag("REBORN_WIRE_GROUPSOLID"));
            match scene.objects.get(i).or_else(of_box).and_then(|o| o.csg) {
                Some((g, crate::scene::Role::Negative)) if (g != 0 || !grouped) && !crate::envflag::flag("REBORN_WIRE_NEGSOLID") => 2,
                Some((g, crate::scene::Role::Intersect)) if g != 0 || !grouped => std::env::var("REBORN_WIRE_ISECTMASK").ok().and_then(|v| v.parse().ok()).filter(|m: &u8| *m >= 4 || *m == 0).unwrap_or(4),
                _ => 0,
            }
        };
        let g = style.shadow_y;
        let below = !crate::envflag::flag("REBORN_WIRE_SHBELOW");
        // The selection's shadow is darker and builds up to a flat tone: the box-edge colour
        // (102, 32, 32), its strokes blended over each other and the result laid down at 0.3. Under a
        // new sphere in the duck scene the paper drops by (18.4, 32.2, 32.2) on average, red / green
        // 0.57 ((102, 32, 32) on paper 211: 0.61), where one layer of the selection red at 0.1 gave
        // (1, 12.5, 12.5); under a new torus and new stones, whose strokes pile up, it settles at
        // (181, 156, 156), which is 0.28-0.31 of that colour (real/new_sphere, new_torus, stone4).
        // REBORN_WIRE_SELSHADOW=<cap>[,<stroke opacity>]; 0: as every other object's.
        let sel_shadow = {
            let v: Vec<f32> = std::env::var("REBORN_WIRE_SELSHADOW").map(|s| s.split(',').filter_map(|t| t.parse().ok()).collect()).unwrap_or_default();
            Some((v.first().copied().unwrap_or(0.3), v.get(1).copied().unwrap_or(0.5))).filter(|a| a.0 > 0.0)
        };
        let mut selsh: Vec<[u8; 4]> = Vec::new();
        let mut layer = Layer::new(w, h, layered);
        let (mut prev, mut k) = (usize::MAX, 0usize);
        // Bryce's shadow pass (view +0x1f8, the first of the two passes of 0x5d39f0, run while
        // +0x1de is set): the line-list add (0x5d30a0) sets both ends' world y to 0 after the
        // underground cut (0x5d322b) and draws the segment with the ordinary rasteriser in the
        // shadow colour +0x1d0, depth-faded toward +0x1d4 (0xcacaca) like any line (0x5d32c5). That
        // colour is the object's (+0x888) moved 0.8 of the way to 0xcacaca, per channel in floats
        // of 1/255 and truncated (0x5d3fed-0x5d4097: 0x597860 scale by 0.8 = 0x3f4ccccd, 0x597510
        // add); a selected object's is 0xb09090 (0x5d40ae). Strokes already on the ground are
        // drawn too. REBORN_WIRE_OLDSHADOW: the earlier fitted shadows (object colour at 0.1).
        let bryce_shadow = bryce_raster() && !crate::envflag::flag("REBORN_WIRE_OLDSHADOW");
        // Lights drop shadows like objects: real statue's faint yellow cone at the top left of its
        // camera view is Spotlight 2's outline at y 0 (its apex (-9.39, 5.17, -3.86) lands on the
        // cone's tip at (62, 76) of the 480 x 360 view; the light itself is above the view). The
        // colour is the light's before the depth fade. Lights drawn after the objects (not in
        // the list order) shadow here too. REBORN_WIRE_LIGHTNOSHADOW: lights drop none.
        let light_shadows = !crate::envflag::flag("REBORN_WIRE_LIGHTNOSHADOW");
        let light_base = |k: usize| -> [u8; 4] {
            if style.light_sel(k) { style.selected } else { scene.lights.get(k).and_then(|l| l.wire).map(|c| [c[0], c[1], c[2], 255]).unwrap_or([252, 239, 7, 255]) }
        };
        let mut sh_strokes = strokes.clone();
        let mut sh_base = base.clone();
        // In doubles where the line is (a grid from above has its shadow's last digits too: real/vgb,
        // vgc). REBORN_WIRE_SHADOW32: in singles, as before.
        let mut sh_exact = if crate::envflag::flag("REBORN_WIRE_SHADOW32") { Vec::new() } else { exact.clone() };
        if bryce_shadow && light_shadows && style.paper {
            for (k, l) in scene.lights.iter().enumerate() {
                if slotted.contains(&k) || (l.wire_hidden && !style.light_sel(k)) || (l.parallel.is_some() && !square_lights()) {
                    continue;
                }
                for (a, b, c) in light_strokes(k, l) {
                    sh_strokes.push((a, b, c, LIGHT_STROKE + k));
                    sh_base.push(c);
                }
            }
        }
        // A motion curve drops its shadow before its object's (0x5d3d19 calls the path's drawing,
        // +0x194, before the object's own colours are worked out at 0x5d3e4d), so in the shadow
        // colour the thing drawn before left in the view (+0x1d0): the selection's in randomspheres
        // with everything selected (real/op_randomspheres s8), the skeleton's blue in skeletondream
        // (op_skeletondream s6), the ice cream cone's teal in animatetutorcompleted (real/oa2 s0, s17).
        // A ribbon's rails and bars and the tangents drop theirs too (s10, s5).
        // REBORN_MOTION_SHADOWTEAL: always the tangents' teal, as before;
        // REBORN_MOTION_SHADOWRED: the plain curve's, in the selection's, as before that;
        // REBORN_MOTION_NOSHADOW: none.
        let path_shadow = [0u8, 0x77, 0x66, 255];
        let left_over = !crate::envflag::flag("REBORN_MOTION_SHADOWTEAL") && !crate::envflag::flag("REBORN_MOTION_SHADOWRED");
        let mut sh_path = vec![false; sh_strokes.len()];
        let shadow_red = crate::envflag::flag("REBORN_MOTION_SHADOWRED");
        if bryce_shadow && !crate::envflag::flag("REBORN_MOTION_NOSHADOW") && !crate::envflag::flag("REBORN_MOTION_CURVELATE") {
            for (m, (curve, _)) in style.motion.iter().enumerate() {
                let Some(&i) = style.motion_of.get(m).filter(|i| **i < nobj + scene.wire_only.len() || **i >= LIGHT_STROKE - 1) else { continue };
                let at = sh_strokes.iter().position(|s| s.3 == i).unwrap_or(sh_strokes.len());
                let mut segs = motion_segs(curve, style);
                if let Some(look) = style.motion_look.get(m).filter(|_| !shadow_red) {
                    if !look.ribbon.is_empty() {
                        segs = look.ribbon.iter().flat_map(|(a, b)| motion_segs(&[*a, *b], style)).collect();
                    }
                    segs.extend(look.tangents.iter().flat_map(|(a, b)| motion_segs(&[*a, *b], style)));
                }
                let c = if shadow_red { style.selected } else { path_shadow };
                sh_base.splice(at..at, segs.iter().map(|_| c));
                sh_exact.resize(sh_strokes.len(), None);
                sh_exact.splice(at..at, segs.iter().map(|_| None));
                sh_path.splice(at..at, segs.iter().map(|_| left_over));
                sh_strokes.splice(at..at, segs.into_iter().map(|(a, b)| (a, b, c, i)));
            }
        }
        let (strokes, base) = (&sh_strokes, &sh_base);
        // The shadow colour last set, before its fading; a new view's is 0xb0b0b0 (0x5d2242).
        let mut last_shadow = [0xb0u8, 0xb0, 0xb0, 255];
        // The camera's rays cast their shadow like any line: 0xa1a3d2 depth-faded at the flattened
        // ends' depths (gdb at the fade, 0x5d328b, real arrangingobjectscompleted: depths 3.897,
        // 5.527, 11.309, 10.637, t 62, 70, 96, 93, drawn in 0xaaacd0, 0xacadcf, 0xb0b1cf, 0xafb1cf,
        // each channel exact), dotted. REBORN_WIRE_CAMSHADOWOLD: (60, 60, 180) at 0.15, as before.
        let cam_sh_new = !crate::envflag::flag("REBORN_WIRE_CAMSHADOWOLD");
        for (si, (a, b, c, i)) in strokes.iter().enumerate() {
            if bryce_shadow && (*i != CAMERA_STROKE || cam_sh_new) && (light_shadows || !(LIGHT_STROKE..CAMERA_STROKE).contains(i)) {
                k = if *i == prev { k + 1 } else { 0 };
                prev = *i;
                if (per_tri(*i) && k % 3 == 0) || sel_over(*i) {
                    layer.cur = usize::MAX - 1;
                }
                layer.next(*i, &mut px);
                let (fa, fb) = (Vec3::new(a.x, g, a.z), Vec3::new(b.x, g, b.z));
                let c0 = if (LIGHT_STROKE..CAMERA_STROKE).contains(i) { light_base(i - LIGHT_STROKE) } else { base[si] };
                let mut sc = if sh_path[si] {
                    last_shadow
                } else if *i == CAMERA_STROKE {
                    [0xa1, 0xa3, 0xd2, 255]
                // A selected light's shadow is the selection's too: under a new radial light
                // in real duck the paper drops by (13, 22.5, 23) (real/sp14 s1), where the
                // selection red faded like a family colour gave (1, 17, 18).
                // REBORN_WIRE_LIGHTSHRED: that, as before.
                // The selected path's too (real/pathlib2 s6: (183, 160, 160) under "Path 2", where
                // its red moved toward 0xcacaca gave (209, 172, 172)); its strokes are the ones in
                // the selection colour.
                } else if (selected.contains(i) && (*i < nobj || (nobj..nobj + scene.wire_only.len()).contains(i) && !crate::envflag::flag("REBORN_WIRE_BOXSHRED")) && (shadow_red || c0 != path_shadow)) || (*i >= LIGHT_STROKE && style.light_sel(*i - LIGHT_STROKE) && !crate::envflag::flag("REBORN_WIRE_LIGHTSHRED")) || (*i == PATH_STROKE && (style.sel_path.is_some() || !style.more_paths.is_empty()) && c0 == style.selected) {
                    [0xb0, 0x90, 0x90, c0[3]]
                } else {
                    let mut o = c0;
                    for ch in 0..3 {
                        let v = c0[ch] as f32 * (1.0 / 255.0);
                        o[ch] = ((v + (style.fade_to[ch] as f32 / 255.0 - v) * 0.8) * 255.0) as u8;
                    }
                    o
                };
                last_shadow = sc;
                // The camera body's shadow is not faded: real arrangingobjectscompleted's body and
                // lens shadows reach the rasteriser as 0xb2b3ce .. 0xb3b4ce (rasarr.sh), the body
                // blue's shadow colour 0xb3b4ce itself. REBORN_WIRE_CAMBODYSHFADE: faded.
                let body_sh_flat = *i == CAMERA_BODY && !crate::envflag::flag("REBORN_WIRE_CAMBODYSHFADE");
                if let Some((near, kk)) = fade.filter(|_| !body_sh_flat) {
                    let zm = ((fa - pr.pos).dot(pr.fwd) + (fb - pr.pos).dot(pr.fwd)) * 0.5;
                    let t = (((zm - near) * kk * 256.0) as i32).clamp(0, 256);
                    for ch in 0..3 {
                        sc[ch] = (sc[ch] as i32 + ((style.fade_to[ch] as i32 - sc[ch] as i32) * t >> 8)) as u8;
                    }
                }
                if let Some((sa, sb)) = pr.segment_z(fa, fb, sh_exact.get(si).copied().flatten().map(|(p, q)| (glam::DVec3::new(p.x, g as f64, p.z), glam::DVec3::new(q.x, g as f64, q.z)))) {
                    layer.line(&mut px, Pen { alpha: pen.alpha * sc[3] as f32 / 255.0, dash: if *i == CAMERA_STROKE { 1 } else { sh_dash(*i) }, ..pen }, sa, sb, [sc[0], sc[1], sc[2], 255]);
                }
                continue;
            }
            k = if *i == prev { k + 1 } else { 0 };
            prev = *i;
            let sel_sh = sel_shadow.is_some() && selected.contains(i);
            if (per_tri(*i) && k % 3 == 0) || sel_over(*i) {
                layer.cur = usize::MAX - 1;
            }
            layer.next(*i, &mut px);
            // A stroke already lying on the ground is its own shadow (a ground plane at y 0 would
            // otherwise draw over itself twice).
            if (a.y - g).abs() < 1e-3 && (b.y - g).abs() < 1e-3 {
                continue;
            }
            // Nothing below the ground drops onto it (oldcanyon, whose terrains reach under y 0: blurred
            // diff 14.88 with them, 14.20 without). REBORN_WIRE_SHBELOW: drop those too.
            if below && (a.y < g - 1e-3 || b.y < g - 1e-3) {
                continue;
            }
            if let Some((sa, sb)) = pr.segment(Vec3::new(a.x, g, a.z), Vec3::new(b.x, g, b.z)) {
                match sel_shadow.filter(|_| sel_sh) {
                    Some((_, st)) => {
                        if selsh.is_empty() {
                            selsh = vec![[0u8; 4]; w * h];
                        }
                        line(&mut selsh, w, h, Pen { alpha: st * c[3] as f32 / 255.0, dash: sh_dash(*i), ..sp }, sa, sb, [102, 32, 32, 255]);
                    }
                    // The camera's shadow is dotted like the camera and bluish: real/dir1 drops
                    // paper 222 to about (199, 200, 216) on every other pixel, which (60, 60, 180)
                    // at 0.15 gives (fitted on that one line).
                    None if *i == CAMERA_STROKE => layer.line(&mut px, Pen { alpha: 0.15, dash: 1, ..sp }, sa, sb, [60, 60, 180, 255]),
                    None => layer.line(&mut px, Pen { alpha: sp.alpha * c[3] as f32 / 255.0, dash: sh_dash(*i), ..sp }, sa, sb, [c[0], c[1], c[2], 255]),
                }
            }
        }
        layer.next(usize::MAX, &mut px);
        if let Some((cap, _)) = sel_shadow {
            for (k, l) in selsh.iter().enumerate() {
                if l[3] > 0 {
                    plot(&mut px, w, h, (k % w) as i32, (k / w) as i32, [102, 32, 32, 255], cap * l[3] as f32 / 255.0, false);
                }
            }
        }
    }
    // A motion path's key squares go down before the objects: real kairock's still keys
    // (one square on its cube's centre) have the cube's red line over their middle row, red
    // at half over blue (real/kair s0). They sit at floor + 1 of the point worked in doubles
    // like the handles. REBORN_MOTION_KEYSLATE: after everything, in singles, as before.
    let keys_late = crate::envflag::flag("REBORN_MOTION_KEYSLATE");
    let key_px = |p: Vec3| -> Option<(i32, i32)> {
        let (x, y) = pr.point(p)?;
        let (x, y) = if keys_late { (x as f64, y as f64) } else { pr.point_hi(p).unwrap_or((x as f64, y as f64)) };
        Some((x.floor() as i32 + 1, y.floor() as i32 + 1))
    };
    // Each object's keys and then its curve go down just before the object, over whatever is
    // behind it in the document's order: real duck's new sphere, keyed at 0 and at the end, has
    // its lines over the curve ((209, 102, 102) where they cross) and the curve over its key's blue
    // square ((15, 15, 234)), while the squares cover the duck and the water plane's grid
    // (real/kk5 s6, s7). The curve is (85, 85, 85), paled with the distance like any line.
    // REBORN_MOTION_CURVELATE: the curve over the objects, unpaled, and the squares under them
    // all, as before.
    let curve_late = crate::envflag::flag("REBORN_MOTION_CURVELATE");
    let plain = crate::links::MotionLook::default();
    let look = |m: usize| style.motion_look.get(m).unwrap_or(&plain);
    let draw_curves = |px: &mut [[u8; 4]], from: usize, of: &[(Vec<Vec3>, Vec<Vec3>)], part: Option<&crate::links::MotionLook>| {
        for (k, (curve, _)) in of.iter().enumerate() {
            let look = part.unwrap_or_else(|| look(from + k));
            // Show As Ribbon: two rails and the bars between (0x570369); Show Tangents: the
            // curve's arms in their own colour (0x5701e4).
            let arms = look.tangents.iter().flat_map(|(a, b)| motion_segs(&[*a, *b], style)).map(|s| (s, [0u8, 0x77, 0x66, 255]));
            // The object's family colour: real pendulum's Radial Light 2 is blue and so is its
            // curve (real/hg4 s1); Cylinder 1's beside it is grey like it.
            let pen_of = look.colour.map_or([85u8, 85, 85, 255], |c| [c[0], c[1], c[2], 255]);
            let body = if look.ribbon.is_empty() { motion_segs(curve, style) } else { look.ribbon.iter().flat_map(|(a, b)| motion_segs(&[*a, *b], style)).collect() };
            // The arms of a stretch before it (0x5702f4, 0x570358). REBORN_MOTION_ARMSLATE: after it.
            let late = crate::envflag::flag("REBORN_MOTION_ARMSLATE");
            let arms: Vec<_> = arms.collect();
            let (first, last) = if late { (Vec::new(), arms) } else { (arms, Vec::new()) };
            for ((wa, wb), pen_col) in first.into_iter().chain(body.into_iter().map(|s| (s, pen_of))).chain(last) {
                if let Some((a, b)) = pr.segment(wa, wb) {
                    let mut col = pen_col;
                    if let Some((near, k)) = fade.filter(|_| !curve_late) {
                        let zm = ((wa - pr.pos).dot(pr.fwd) + (wb - pr.pos).dot(pr.fwd)) * 0.5;
                        let t = (((zm - near) * k * 256.0) as i32).clamp(0, 256);
                        for ch in 0..3 {
                            col[ch] = (col[ch] as i32 + ((style.fade_to[ch] as i32 - col[ch] as i32) * t >> 8)) as u8;
                        }
                    }
                    line(px, w, h, pen, a, b, col);
                }
            }
        }
    };
    let draw_keys = |px: &mut [[u8; 4]], from: usize, of: &[(Vec<Vec3>, Vec<Vec3>)]| {
        let cut = style.hide_underground && !crate::envflag::flag("REBORN_MOTION_UNDERGROUND");
        // They stay a pixel inside the view like the lines (`clip2d`): storm's, all round (real/op_storm
        // s8). REBORN_MOTION_KEYSEDGE: up to its edge, as before.
        let edge = if crate::envflag::flag("REBORN_MOTION_KEYSEDGE") { 0 } else { 1 };
        for (_, keys) in of.iter().enumerate().filter(|(k, _)| !look(from + k).no_keys).map(|(_, m)| m) {
            for k in keys {
                if crate::envflag::flag("REBORN_WIRE_KEYDUMP") {
                    eprintln!("key {k:?} at {:?}", key_px(*k));
                }
                if let Some((x, y)) = key_px(*k) {
                    let ring = cut && k.y < -1e-4;
                    for yy in y - 1..=y + 1 {
                        for xx in x - 1..=x + 1 {
                            if ring && xx == x && yy == y {
                                continue;
                            }
                            if xx >= edge && yy >= edge && xx < w as i32 - edge && yy < h as i32 - edge {
                                px[yy as usize * w + xx as usize] = [0, 0, 255, 255];
                            }
                        }
                    }
                }
            }
        }
    };
    if !keys_late && curve_late {
        draw_keys(&mut px, 0, &style.motion);
    }
    let mut motion_left: Vec<usize> = if curve_late { Vec::new() } else { (0..style.motion.len()).collect() };
    let mut draw_motion = |px: &mut [[u8; 4]], i: Option<usize>| {
        motion_left.retain(|&m| {
            let now = i.is_none_or(|i| style.motion_of.get(m) == Some(&i));
            if now {
                let of = std::slice::from_ref(&style.motion[m]);
                // Stretch by stretch (0x56fd32..0x57087f): the square of its first key, of its second
                // too if it is the last stretch, and then its line, so the next square covers where
                // it comes in (storm's cones, real/op_storm s8). REBORN_MOTION_KEYSFIRST: all the
                // squares and then the curve, as before.
                const N: usize = 20;
                let (curve, keys) = &style.motion[m];
                let segs = curve.len().saturating_sub(1) / N;
                if keys_late || segs == 0 || curve.len() != segs * N + 1 || keys.len() < segs || crate::envflag::flag("REBORN_MOTION_KEYSFIRST") {
                    if !keys_late {
                        draw_keys(px, m, of);
                    }
                    draw_curves(px, m, of, None);
                } else {
                    let all = look(m);
                    for s in 0..segs {
                        let upto = if s + 1 == segs { keys.len() } else { s + 1 };
                        draw_keys(px, m, &[(Vec::new(), keys[s..upto].to_vec())]);
                        let bars = N * 5 / 2;
                        let part = crate::links::MotionLook {
                            colour: all.colour,
                            no_keys: all.no_keys,
                            tangents: all.tangents.iter().skip(2 * s).take(2).copied().collect(),
                            ribbon: all.ribbon.iter().skip(bars * s).take(if s + 1 == segs { usize::MAX } else { bars }).copied().collect(),
                        };
                        draw_curves(px, m, &[(curve[s * N..=(s + 1) * N].to_vec(), Vec::new())], Some(&part));
                    }
                }
            }
            !now
        });
    };
    // Negative boolean members are drawn dashed, two pixels on and two off along each line from its
    // start (real/olib: Boolean Lesson #3's negative cube, on both its horizontal and vertical
    // edges; its positive sphere stays solid). REBORN_WIRE_NEGSOLID: solid like the rest.
    let neg_dash = !crate::envflag::flag("REBORN_WIRE_NEGSOLID");
    // The dashes follow the role, in a group or not: real duck's skull, ungrouped, is dotted
    // after the n key and dashed after i (real/pk3 s2, pk2 s10); a file's ungrouped object
    // too (real/duckneg). REBORN_WIRE_ROLEGROUPED: only in a group, as before.
    let grouped_only = crate::envflag::flag("REBORN_WIRE_ROLEGROUPED");
    // A group's role shows in its box, what is in it stays as it was (real/rl2: all of duck grouped,
    // then n). REBORN_WIRE_GROUPSOLID: solid, as before.
    let nbox = if crate::envflag::flag("REBORN_WIRE_GROUPSOLID") { 0 } else { scene.wire_only.len() };
    let csg = |i: usize| if i < nobj { scene.objects[i].csg } else { scene.wire_only.get(i - nobj).filter(|_| i - nobj < nbox).and_then(|o| o.csg) };
    let negative = |i: usize| neg_dash && csg(i).is_some_and(|(g, r)| (g != 0 || !grouped_only) && r == crate::scene::Role::Negative);
    // Intersect members (word 0x110 bit 0x20) are dashed by the rasteriser's mask: real thelight's
    // Sphere 2 (0x10000060) leaves its body pixels out wherever the count still to go has bit 2
    // set, four on and four off from each segment's end. Mask 4 against none / 2 / 8 / 16 on that
    // capture: blurred 0.269 against 0.423 / 0.330 / 0.364 / 0.419, pixels off by over 20 421
    // against 4126 / 5808 / 4783 / 4199. REBORN_WIRE_ISECTMASK=<mask> tries another (0: solid).
    let isect_mask: u8 = std::env::var("REBORN_WIRE_ISECTMASK").ok().and_then(|v| v.parse().ok()).unwrap_or(4);
    let intersect = |i: usize| isect_mask >= 4 && csg(i).is_some_and(|(g, r)| (g != 0 || !grouped_only) && r == crate::scene::Role::Intersect);
    if crate::envflag::flag("REBORN_WIRE_ORDERDUMP") {
        let mut seq: Vec<(usize, usize)> = Vec::new();
        for s in &strokes {
            match seq.last_mut() {
                Some((i, n)) if *i == s.3 => *n += 1,
                _ => seq.push((s.3, 1)),
            }
        }
        eprintln!("wire stroke order {:?}", seq.iter().map(|&(i, n)| format!("{}:{n}", if i >= LIGHT_STROKE { format!("L{}", i.wrapping_sub(LIGHT_STROKE)) } else { i.to_string() })).collect::<Vec<_>>());
    }
    let mut layer = Layer::new(w, h, layered);
    let mut at = 0usize;
    while at < strokes.len() {
        let i = strokes[at].3;
        let end = at + strokes[at..].iter().take_while(|s| s.3 == i).count();
        let chunk = &strokes[at..end];
        let group = &front[at..end];
        at = end;
        if style.motion_of.contains(&i) {
            layer.next(i, &mut px);
            draw_motion(&mut px, Some(i));
        }
        for pass in [false, true] {
            if pass && !group.iter().any(|g| *g) {
                break;
            }
            if pass {
                layer.cur = usize::MAX - 1;
            }
            for (k, (a, b, c, _)) in chunk.iter().enumerate() {
                if group[k] != pass {
                    continue;
                }
                if (per_tri(i) && k % 3 == 0) || sel_over(i) {
                    layer.cur = usize::MAX - 1;
                }
                layer.next(i, &mut px);
                if let Some((sa, sb)) = pr.segment_z(*a, *b, exact.get(end - chunk.len() + k).copied().flatten()) {
                    layer.line(&mut px, Pen { alpha: pen.alpha * c[3] as f32 / 255.0, dash: if i == CAMERA_STROKE { 1 } else if negative(i) { 2 } else if intersect(i) { isect_mask } else { 0 }, ..pen }, sa, sb, [c[0], c[1], c[2], 255]);
                }
            }
        }
    }
    layer.next(usize::MAX, &mut px);
    draw_motion(&mut px, None);
    // The dot at that point: two rows of four pixels and four of six between them, dark red, the
    // four paler for a point under the ground (0x52f8bc..0x52fa9b, 0x53098c).
    if let Some((p, (x, y))) = style.aim.and_then(|p| Some((p, pr.point(p)?))) {
        let (x, y) = (x.floor() as i32 - 1, y.floor() as i32 - 2);
        for r in 0..6 {
            let side = (1..5).contains(&r) as i32;
            for i in x - side..=x + 3 + side {
                if i >= 0 && y + r >= 0 && (i as usize) < w && ((y + r) as usize) < h {
                    let g = if side == 1 && p.y < 0.0 { 0x55 } else { 0 };
                    px[(y + r) as usize * w + i as usize] = [0xaa, g, g, 255];
                }
            }
        }
    }
    if let (Some((_, cur)), true, Some(c)) = (style.link, style.sel_cam, &style.camera_obj) {
        // From the selected camera's own place, grey also over an object (real/sv3 s4: 163 and 182
        // on paper 222 and 210 at row 460).
        if let Some(a) = pr.point(c.position) {
            line(&mut px, w, h, Pen { alpha: LINK_CAMERA, ..pen }, a, cur, [0, 0, 0, 255]);
        }
    } else if let Some((_, cur)) = style.link {
        // From the middle of the selection to the cursor.
        if let Some(c) = selection_box_with(scene, selected, as_box, &style.rest, &style.grouped) {
            if let Some(a) = pr.point(c.iter().copied().sum::<Vec3>() / 8.0) {
                // Blue over an object; over nothing the faint dark red of the box edges
                // ((194, 179, 179) on paper 210: (102, 32, 32) at about 0.16; real/link3).
                match style.link {
                    Some((Some(_), _)) => line(&mut px, w, h, pen, a, cur, LINK_BLUE),
                    _ => line(&mut px, w, h, Pen { alpha: LINK_FAINT, ..pen }, a, cur, [102, 32, 32, 255]),
                }
            }
        }
    }
    // A selected light's box and handles go down after the light itself, as an object's go
    // down after the objects: real duck, a new radial light selected, has the 77 grey handles
    // whole and the box edges over the light's red lines (real/sp14 s1: rows 501 and 552 read
    // (77, 77, 77) where ours, drawing the light last, had red over them).
    // REBORN_WIRE_LIGHTLAST: the light over its box and handles, as before.
    // An unselected light is under them too: real duck with two new radial lights and Sphere 1
    // with the water plane selected has the box's faint edge across the lights' yellow
    // (real/ml5 s5; ours had the yellow over it, 105 pixels). REBORN_WIRE_HANDLES_SELLIGHT:
    // over the lights only while one is selected, as before.
    let any_light = !scene.lights.is_empty() && !crate::envflag::flag("REBORN_WIRE_HANDLES_SELLIGHT");
    let handles_late = ((style.sel_light.is_some() && selected.is_empty()) || !style.more_lights.is_empty() || any_light) && !crate::envflag::flag("REBORN_WIRE_LIGHTLAST");
    macro_rules! handles {
        () => {
        if style.paper && style.link.is_none() && !style.dragging && !style.no_handles && !crate::envflag::flag("REBORN_WIRE_NOHANDLES") {
            // The selection's bounding box and handles (real duck scene, new sphere selected): faint box
            // edges ((-12, -19, -19) on paper 222: (102, 32, 32) at opacity 0.1), a black 3 x 3 square
            // on each of the eight corners and a 77 grey one on each face centre. REBORN_WIRE_NOHANDLES:
            // none.
            let sel_box = if style.own_box.is_some() { style.own_box } else if style.more_lights.is_empty() && style.more_paths.is_empty() { selection_box_with(scene, selected, as_box, &style.rest, &style.grouped).or_else(|| style.sel_light.and_then(|k| scene.lights.get(k)).map(light_box)).or_else(|| style.sel_path.and_then(|k| style.paths.get(k)).and_then(path_box)) } else { selection_box_lights(scene, selected, as_box, &style.rest, &style.more_lights.iter().copied().filter(|k| !style.grouped_lights.contains(k)).collect::<Vec<_>>(), &style.grouped, &style.more_paths.iter().filter(|k| !style.grouped_paths.contains(k)).filter_map(|&k| path_box(style.paths.get(k)?)).collect::<Vec<_>>()) };
            if let Some(c) = sel_box {
                // Real draws the box's twelve edges (0x5d4350, adds at 0x5d44ed..0x5d45d6) through the
                // line-list add like any line, main pass only, in 0xb09090 (view +0x1cc at the add, gdb
                // on real statue) depth-faded toward 0xcacaca. REBORN_WIRE_OLDSELBOX: (102, 32, 32) at
                // 0.1, the earlier fit on duck.
                let old_box = crate::envflag::flag("REBORN_WIRE_OLDSELBOX");
                let bp = Pen { aa: pen.aa, alpha: 0.1, max: false, dash: 0 };
                for a in 0..8usize {
                    for bit in [1usize, 2, 4] {
                        if a & bit == 0 {
                            let (mut wa, mut wb) = (c[a], c[a | bit]);
                            // The box's edges take the list add's underground cut like any line:
                            // real duck's skull nudged half a unit under the ground (real/keys2
                            // s7) has no box edges below it. REBORN_SELBOX_UNDERGROUND: uncut.
                            if style.hide_underground && !crate::envflag::flag("REBORN_SELBOX_UNDERGROUND") && !crate::envflag::flag("REBORN_WIRE_UNDERGROUND") {
                                const Y0: f32 = -0.01;
                                let (ya, yb) = (wa.y, wb.y);
                                if ya < Y0 && yb < Y0 {
                                    continue;
                                }
                                if ya < Y0 {
                                    wa = wa.lerp(wb, (Y0 - ya) / (yb - ya));
                                } else if yb < Y0 {
                                    wb = wb.lerp(wa, (Y0 - yb) / (ya - yb));
                                }
                            }
                            if let Some((sa, sb)) = pr.segment(wa, wb) {
                                if old_box {
                                    line(&mut px, w, h, bp, sa, sb, [102, 32, 32, 255]);
                                } else {
                                    let mut col = [0xb0, 0x90, 0x90, 255];
                                    if let Some((near, k)) = fade {
                                        let zm = ((wa - pr.pos).dot(pr.fwd) + (wb - pr.pos).dot(pr.fwd)) * 0.5;
                                        let t = (((zm - near) * k * 256.0) as i32).clamp(0, 256);
                                        for ch in 0..3 {
                                            col[ch] = (col[ch] as i32 + ((style.fade_to[ch] as i32 - col[ch] as i32) * t >> 8)) as u8;
                                        }
                                    }
                                    line(&mut px, w, h, pen, sa, sb, col);
                                }
                            }
                        }
                    }
                }
                let solid = crate::envflag::flag("REBORN_WIRE_SOLIDHANDLES");
                let mut dot = |p: Vec3, col: [u8; 4]| {
                    if let Some((x, y)) = pr.point(p) {
                        // Real handles sit at floor + 1 of the projected point (all eight corners of the
                        // duck scene's new ellipsoid; rounding to nearest misses four of them by one).
                        let (mut x, mut y) = (x.floor() as i32 + 1, y.floor() as i32 + 1);
                        // Across, the floor is taken of the point worked in doubles where the
                        // camera has them (`point_hi`). REBORN_HANDLE_F32: in singles, as before.
                        if let Some((hx, hy)) = pr.point_hi(p).filter(|_| !crate::envflag::flag("REBORN_HANDLE_F32")) {
                            // Down too: real kairock's cube, its centre level with the camera (y exactly at the
                            // view's middle row in doubles, a hair over in singles), has its middle
                            // handles on 551..553 where singles put them a row lower (real/kair s0).
                            // REBORN_HANDLE_F32Y: down in singles.
                            if !crate::envflag::flag("REBORN_HANDLE_F32Y") {
                                y = hy.floor() as i32 + 1;
                            }
                            if std::env::var_os("REBORN_HANDLE_LOG").is_some() {
                                eprintln!("HANDLE {p:?} -> {x} / {hx:.13}");
                            }
                            x = hx.floor() as i32 + 1;
                        }
                        // A handle under the ground is a ring: the four lower corners and the lower face
                        // centre of new stones whose boxes dip 0.65 to 1.37 Bryce units below it
                        // (real/stone6, 7: centre pixel untouched). REBORN_WIRE_SOLIDHANDLES: all solid.
                        // Any depth counts: the original's lying cylinder (the palette's "tuboid")
                        // has its box 2.07e-13 under the ground, from the rounding in its turned
                        // matrix (real/ns_lcy: -2.0694557179012918e-13 in the first matrix), and
                        // its four lower corners and lower face centre are rings (real/nw_tub
                        // s1), while a new cube's, at 0 exactly, are solid, and become rings once
                        // it is nudged down (real/hol1). REBORN_WIRE_RING1E4: only from 0.0001
                        // under, as before.
                        let ring = p.y < if crate::envflag::flag("REBORN_WIRE_RING1E4") { -1e-4 } else { 0.0 } && !solid;
                        for yy in y - 1..=y + 1 {
                            for xx in x - 1..=x + 1 {
                                if ring && xx == x && yy == y {
                                    continue;
                                }
                                if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                                    px[yy as usize * w + xx as usize] = col;
                                }
                            }
                        }
                    }
                };
                for (bit, rest) in [(1usize, [0usize, 2, 4, 6]), (2, [0, 1, 4, 5]), (4, [0, 1, 2, 3])] {
                    for side in [0, bit] {
                        let centre = rest.iter().map(|&r| c[r | side]).sum::<Vec3>() / 4.0;
                        dot(centre, [77, 77, 77, 255]);
                    }
                }
                for p in c {
                    dot(p, [0, 0, 0, 255]);
                }
            }
        }
        };
    }
    if !handles_late {
        handles!();
    }
    for path in paths {
        for seg in path.windows(2) {
            if let Some((a, b)) = pr.segment(seg[0], seg[1]) {
                line(&mut px, w, h, pen, a, b, [0, 120, 255, 255]);
            }
        }
        for p in path {
            for d in [Vec3::X, Vec3::Y] {
                if let Some((a, b)) = pr.segment(*p - d * 0.08, *p + d * 0.08) {
                    line(&mut px, w, h, pen, a, b, [0, 60, 200, 255]);
                }
            }
        }
    }
    if curve_late {
        draw_curves(&mut px, 0, &style.motion, None);
    }
    if keys_late {
        draw_keys(&mut px, 0, &style.motion);
    }
    // The selected path's nodes: 3 x 3 pure blue squares (real/pathlib3 s6 and s10, every node
    // of "Path 2" on screen), placed as the motion keys' squares.
    for pl in style.sel_path.iter().chain(&style.more_paths).filter_map(|&k| style.paths.get(k)) {
        for k in &pl.node_pos {
            if let Some((x, y)) = pr.point(*k) {
                let (x, y) = (x.floor() as i32 + 1, y.floor() as i32 + 1);
                for yy in y - 1..=y + 1 {
                    for xx in x - 1..=x + 1 {
                        if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                            px[yy as usize * w + xx as usize] = [0, 0, 255, 255];
                        }
                    }
                }
            }
        }
    }
    if let Some(path) = dump {
        // Raw little-endian f32 depths, w x h, 0 where no object stroke landed.
        DEPTH.with(|d| {
            let d = d.borrow();
            let bytes: Vec<u8> = d.0.iter().flat_map(|v| v.to_le_bytes()).collect();
            let _ = std::fs::write(&path, bytes);
        });
    }
    // Lights: radial lights and spotlights as Bryce draws them (see `light_outline`), in the light
    // family's yellow (252, 239, 7: the family chiclet of a new light), parallel lights too (with
    // REBORN_WIRE_OLDSQUARE they keep our six-armed star). REBORN_WIRE_LIGHTSTAR: the star for every
    // light, as before.
    for (k, l) in scene.lights.iter().enumerate() {
        if l.wire_hidden && style.paper && !style.light_sel(k) {
            continue;
        }
        if star || (l.parallel.is_some() && !square_lights()) {
            for d in [Vec3::X, Vec3::Y, Vec3::Z] {
                if let Some((a, b)) = pr.segment(l.position - d * 0.3, l.position + d * 0.3) {
                    line(&mut px, w, h, pen, a, b, [200, 160, 0, 255]);
                }
            }
            continue;
        }
        if slotted.contains(&k) {
            continue;
        }
        let mut layer = Layer::new(w, h, layered);
        layer.next(k, &mut px);
        for (wa, wb, c) in light_strokes(k, l) {
            if let Some((sa, sb)) = pr.segment(wa, wb) {
                layer.line(&mut px, pen, sa, sb, c);
            }
        }
        layer.next(usize::MAX, &mut px);
    }
    if handles_late {
        handles!();
    }
    // Show Origin Handle: a selected object ticked so has a 3 x 3 square of pure green at its
    // origin, over the motion keys' blue ones; one not selected has none (real pendulum with bit
    // 0x1000 put in Cylinder 1's record, real/og1, og3, og4; torusballet's Torus 2, real/tp2).
    // Like the handles it is gone while the object is dragged (real/rc1 s7).
    // Those selected with a whole group have none, single ones each their own (Select All in real
    // rendertut, animatemat and materials1 against storm, op_* s8). REBORN_ORIGIN_MEMBERS: there too.
    // REBORN_NOORIGINSQUARE: none, as before.
    if style.paper && !style.dragging && !style.no_handles && !crate::envflag::flag("REBORN_NOORIGINSQUARE") {
        let member = |i: &usize| style.grouped.contains(i) && !crate::envflag::flag("REBORN_ORIGIN_MEMBERS");
        for p in style.origins.iter().filter(|i| selected.contains(i) && !member(i)).filter_map(|&i| scene.origin_of(i)) {
            let Some((x, y)) = pr.point(p) else { continue };
            if crate::envflag::flag("REBORN_ORIGIN_LOG") {
                eprintln!("origin square at {x} {y}");
            }
            let (x, y) = (x.floor() as i32 + 1, y.floor() as i32 + 1);
            for (xx, yy) in (0..9).map(|k| (x - 1 + k % 3, y - 1 + k / 3)) {
                if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                    px[yy as usize * w + xx as usize] = [0, 255, 0, 255];
                }
            }
        }
    }
    ON_PAPER.with(|o| o.set(false));
    px
}
