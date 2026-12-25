//! The control palette's camera memories, the eight dots beside the view (Bryce 3D.exe 0x408110
//! the palette, 0x41363f the document).
//!
//! Dot 0 sets the director back to where it starts and shows the Director's View. Of the others,
//! an empty one takes the camera of the view that is up and which view that is; a filled one gives
//! it back to that view and shows it; with Alt a filled one is emptied. The dot last pressed has a
//! white bead, which a later camera move leaves alone.
//!
//! In the file they are the cameras named dot0 to dot7, held when word 0x110 has 0x80000. The
//! original gives the memory the view's name on a recall (0x41384e) and the view keeps the
//! memory's, so a file it saved after recalling a dot twice has two "perspective" and has lost
//! that dot. Here both keep their own names.

use crate::App;
use reborn_core::{br3::ViewDot, br3write as bw, camsave, glam::{DVec3, Vec3}, scene::{Camera, CameraHi}};

/// The dots of the document and the one with the bead; `edited`: what a save has to write.
#[derive(Clone, Default)]
pub struct ViewDots {
    pub held: [Option<ViewDot>; 8],
    pub bead: Option<usize>,
    edited: [bool; 8],
}

impl ViewDots {
    pub fn of(held: &[Option<ViewDot>]) -> ViewDots {
        ViewDots { held: std::array::from_fn(|k| held.get(k).cloned().flatten()), ..Default::default() }
    }
}

/// The view control's order (camera, top, right, front, left, back, bottom, director) as `show_view` counts.
const VIEWS: [usize; 8] = [0, 1, 6, 3, 5, 4, 2, 7];

/// The trackball's mode in a camera's word 0x10c.
pub fn mode_in(f: u32) -> usize {
    if f & 0x8000 != 0 { 2 } else if f & 0x10000 != 0 { 3 } else if f & 0x4000 != 0 { 1 } else { 0 }
}

/// Where the director starts (0x420b74..0x420c34): (0, 3, -14.142) turned -45 degrees about the
/// scene's centre, 60 degrees wide.
fn director() -> Camera {
    let (s, c) = (-std::f64::consts::FRAC_PI_4).sin_cos();
    let mut c = placed(DVec3::new(s, 0.0, c) * f64::from_bits(0xc02c_48c1_54c9_85f0) + DVec3::Y * 3.0, DVec3::new(s, 0.0, c));
    c.pivot = Some(Vec3::ZERO);
    c
}

/// A level camera 60 degrees wide (0x3ff0c152_00000000) at `pos`, looking along `fwd`.
fn placed(pos: DVec3, fwd: DVec3) -> Camera {
    let fov = f64::from_bits(0x3ff0_c152_0000_0000);
    let mut c = Camera::look(pos.as_vec3(), (pos + fwd).as_vec3(), fov.to_degrees() as f32);
    (c.fov_horizontal, c.up) = (true, Some(Vec3::Y));
    c.hi = Some(CameraHi { pos, fwd, up: DVec3::Y, fov, zoom: (1.0, 1.0), pan: (0.0, 0.0), film: 1.0 });
    c
}

/// The document's camera as the original makes it (0x420972..0x420abe): at (-10, 3, 10), turned 135
/// degrees, 60 degrees wide.
fn camera() -> Camera {
    let (s, c) = (0.75 * std::f64::consts::PI).sin_cos();
    placed(DVec3::new(-10.0, 3.0, 10.0), DVec3::new(s, 0.0, c))
}

/// The side views' cameras (0x4202d4..0x420972; real/rd3's saved file): top, right, front, left,
/// back, bottom, each 500 units out along its axis, 10 degrees wide, at half zoom.
fn sides() -> [Camera; 6] {
    [([0.0, 500.0, 0.0], Vec3::NEG_Y, Vec3::Z), ([500.0, 1.0, 0.0], Vec3::NEG_X, Vec3::Y), ([0.0, 1.0, -500.0], Vec3::Z, Vec3::Y), ([-500.0, 1.0, 0.0], Vec3::X, Vec3::Y), ([0.0, 1.0, 500.0], Vec3::NEG_Z, Vec3::Y), ([0.0, -500.0, 0.0], Vec3::Y, Vec3::NEG_Z)].map(|(p, d, up)| {
        let p = Vec3::from(p);
        let mut c = Camera::look(p, p + d, (0.174_527_777_777_777_78f64).to_degrees() as f32);
        (c.fov_horizontal, c.up, c.zoom) = (true, Some(up), (0.5, 0.5));
        c
    })
}

impl App {
    /// The view menu's Reset Views (view control 8, 0x413991..0x413a45): all eight cameras where
    /// they start, seen from the director. REBORN_RESETVIEWS_CAMERA: the camera's view and nothing
    /// else, as before.
    pub fn reset_views(&mut self) {
        self.wake_view();
        self.show_view(7);
        if reborn_core::envflag::flag("REBORN_RESETVIEWS_CAMERA") || !self.director || self.view != 0 {
            return self.show_view(0);
        }
        if let Some(sc) = self.scene_data.as_mut() {
            sc.camera = director();
        }
        self.other_cam = Some(camera());
        self.view_cams = sides().map(Some).to_vec();
        self.cam_modes = [0; 2];
        self.rendered = false;
        self.refresh();
    }

    /// The dots as the palette shows them.
    pub fn show_view_dots(&mut self) {
        for k in 0..8 {
            // Dot 0 is lit in the palette's own picture.
            let on = if self.view_dots.bead == Some(k) { 2 } else { (k > 0 && self.view_dots.held[k].is_some()) as usize };
            let n = format!("view {k} dot");
            if on > 0 && !reborn_core::envflag::flag("REBORN_NOMEMDOTS") {
                self.ws.states.insert(n, on);
            } else {
                self.ws.states.remove(&n);
            }
        }
    }

    pub fn press_view_dot(&mut self, k: usize, alt: bool) {
        self.wake_view();
        let shown = self.view_shown();
        let Some(kind) = VIEWS.iter().position(|v| *v == shown) else { return };
        let Some(cam) = self.scene_data.as_ref().map(|s| s.camera.clone()) else { return };
        let side = (self.director && self.view == 0) as usize;
        if k == 0 {
            // The director as it was goes into the first memory, which nothing gives back.
            self.show_view(7);
            if !self.director || self.view != 0 {
                return;
            }
            let was = self.scene_data.as_mut().map(|s| std::mem::replace(&mut s.camera, director()));
            self.view_dots.held[0] = was.map(|cam| ViewDot { kind: 7, cam, flags: 0x2000, checks: self.cam_checks[1] });
            self.cam_modes[1] = 0;
            self.view_dots.edited[0] = true;
            // With Alt just the same, only the bead stays away (real/vd4 s2).
            self.view_dots.bead = (!alt).then_some(0);
        } else if alt {
            if self.view_dots.held[k].take().is_none() {
                return;
            }
            self.view_dots.edited[k] = true;
            if self.view_dots.bead == Some(k) {
                self.view_dots.bead = None;
            }
        } else if let Some(d) = self.view_dots.held[k].clone() {
            self.show_view(VIEWS[d.kind.min(7)]);
            if let Some(sc) = self.scene_data.as_mut() {
                sc.camera = d.cam.clone();
            }
            match d.kind {
                0 | 7 => {
                    let i = (d.kind == 7) as usize;
                    self.cam_modes[i] = mode_in(d.flags);
                    self.cam_checks[i] = d.checks;
                }
                n => {
                    if let Some(c) = self.view_cams.get_mut(n - 1) {
                        *c = Some(d.cam);
                    }
                }
            }
            self.view_dots.bead = Some(k);
        } else {
            let flags = [0x2000, 0x4000, 0x8000, 0x10000][self.cam_modes[side].min(3)];
            self.view_dots.held[k] = Some(ViewDot { kind, cam, flags, checks: self.cam_checks[side] });
            self.view_dots.edited[k] = true;
            self.view_dots.bead = Some(k);
        }
        self.show_view_dots();
        self.rendered = false;
        self.refresh();
    }

    /// The changed memories into the file, whose cameras are at `ptrs` (camera, director) and
    /// `sides` (top to bottom).
    pub fn write_view_dots(&self, w: &mut bw::Writer, ptrs: [Option<u32>; 2], sides: &[Option<u32>]) {
        for k in (0..8).filter(|&k| self.view_dots.edited[k]) {
            let name = format!("dot{k}");
            let Some(b) = camsave::dot_record(w, &name, &ptrs) else {
                eprintln!("bryce-reborn: no record for view memory {k}");
                continue;
            };
            let from = self.view_dots.held[k].as_ref().and_then(|d| match d.kind {
                0 => ptrs[0],
                7 => ptrs[1],
                n => *sides.get(n - 1)?,
            });
            let from = from.and_then(|p| bw::block_of(w, p));
            camsave::write_dot(w, b, &name, from.zip(self.view_dots.held[k].as_ref()));
        }
    }
}
