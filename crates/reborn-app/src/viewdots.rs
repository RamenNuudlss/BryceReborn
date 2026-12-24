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
use reborn_core::{br3::ViewDot, br3write as bw, camsave, glam::Vec3, scene::Camera};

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
    let turn = reborn_core::glam::Mat3::from_rotation_y(-std::f32::consts::FRAC_PI_4);
    let position = turn * Vec3::new(0.0, 3.0, -14.142_13);
    let mut c = Camera::look(position, position + turn * Vec3::Z, 60.0);
    (c.fov_horizontal, c.pivot) = (true, Some(Vec3::ZERO));
    c
}

impl App {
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
