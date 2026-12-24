//! Fly Around (the control palette's fly through control, Ctrl+F): Bryce 3D.exe 0x42e3e0.
//!
//! The document is seen through a camera of its own, "flyaround camera", until a click or Escape:
//! it starts from the box around everything that is in no group (c its centre, s its size) at
//! c + (1.25 sx, 2 sy + 1.5, 1.25 sz), looks at c, and turns about c by -0.075 a frame (0x42e813).
//! The document's camera is drawn as in Director's View. In the loop:
//! - the mouse moved up or down tilts the camera 0.01 a pixel (0x42ead2);
//! - Up and Down change the turn a frame by 0.0005 (0x42edd7, 0x42ede7);
//! - Space holds the turn, A the time, which runs in seconds from 0 to the last and around again
//!   while Auto Key is on (0x42ee60);
//! - Return ends it and leaves the view's own camera where the flight was (0x42ef8c).
//! One step is a drawn frame, as fast as the machine goes; ours draws 25 a second.

use crate::App;
use reborn_core::glam::{Mat3, Vec3};
use reborn_core::scene::Camera;

/// A frame of ours.
pub const FRAME: std::time::Duration = std::time::Duration::from_millis(40);

pub struct Fly {
    pub yaw: f32,
    pub pitch: f32,
    pub step: f32,
    pub still: bool,
    /// The time runs (A), from `began` on; `clock` is where it has got to.
    pub time_runs: bool,
    pub clock: f64,
    pub last: std::time::Instant,
    /// The document's time before.
    pub was: f64,
    /// The box's centre and the camera's first offset from it.
    pub centre: Vec3,
    pub off: Vec3,
    pub cursor: Option<f64>,
}

impl Fly {
    /// The flight's camera now.
    pub fn camera(&self) -> Camera {
        let level = Vec3::new(self.off.x, 0.0, self.off.z).length().max(1e-6);
        let (yaw, pitch) = (self.off.x.atan2(self.off.z) + self.yaw, self.off.y.atan2(level) + self.pitch);
        // Rx(pitch) then Ry(yaw), as the camera's own turn (0x52e6d0): past the top it goes on over.
        let r = Mat3::from_rotation_y(yaw) * Mat3::from_rotation_x(-pitch);
        let mut c = Camera::look(self.centre + r * Vec3::new(0.0, 0.0, self.off.length()), self.centre, 60.0);
        c.fov_horizontal = true;
        c.up = Some(r.y_axis);
        c.pivot = Some(self.centre);
        c
    }
}

impl App {
    pub fn fly_start(&mut self) {
        let Some((lo, hi)) = self.scene_box() else { return };
        let s = hi - lo;
        self.flyaround = Some(Fly {
            yaw: 0.0,
            pitch: 0.0,
            step: -0.075,
            still: false,
            time_runs: true,
            clock: 0.0,
            last: std::time::Instant::now(),
            was: self.time,
            centre: (lo + hi) * 0.5,
            off: Vec3::new(1.25 * s.x, 2.0 * s.y + 1.5, 1.25 * s.z),
            cursor: None,
        });
    }

    /// One frame of the flight.
    pub fn fly_step(&mut self) {
        let auto = self.auto_key;
        let last = self.anim[0].max(0.0) as f64;
        let Some(f) = &mut self.flyaround else { return };
        if !f.still {
            f.yaw += f.step;
        }
        let dt = f.last.elapsed().as_secs_f64();
        f.last = std::time::Instant::now();
        if f.time_runs {
            f.clock += dt;
            if f.clock > last {
                f.clock = 0.0;
            }
        }
        let t = f.clock;
        if auto && f.time_runs && self.key_times.values().any(|v| v.len() > 1) {
            self.set_time(t);
        } else {
            self.update_doc();
        }
    }

    /// End the flight; `keep`: the view's camera takes its place.
    pub fn fly_end(&mut self, keep: bool) {
        let Some(f) = self.flyaround.take() else { return };
        if (self.time - f.was).abs() > 1e-9 {
            self.set_time(f.was);
        }
        if keep {
            for _ in 0..7 {
                if self.view == 0 {
                    break;
                }
                self.next_view();
            }
            if let Some(sc) = &mut self.scene_data {
                let c = f.camera();
                (sc.camera.position, sc.camera.target, sc.camera.up, sc.camera.pivot, sc.camera.hi) = (c.position, c.target, c.up, c.pivot, None);
            }
        }
        self.rendered = false;
        self.refresh();
        // No status text after it (real/mk9 s4). REBORN_NUDGE_INFO: the selection's.
        if !reborn_core::envflag::flag("REBORN_NUDGE_INFO") {
            self.ws.info = Vec::new();
        }
    }

    /// A key while flying; false when it is not one of its keys.
    pub fn fly_key(&mut self, k: &winit::keyboard::Key) -> bool {
        use winit::keyboard::{Key, NamedKey};
        let Some(f) = &mut self.flyaround else { return false };
        match k {
            Key::Named(NamedKey::Enter) => self.fly_end(true),
            Key::Named(NamedKey::Escape) => self.fly_end(false),
            Key::Named(NamedKey::Space) => f.still = !f.still,
            Key::Named(NamedKey::ArrowUp) => f.step -= 0.0005,
            Key::Named(NamedKey::ArrowDown) => f.step += 0.0005,
            Key::Character(c) if c.eq_ignore_ascii_case("a") => f.time_runs = !f.time_runs,
            _ => return false,
        }
        true
    }

    /// The box around the scene's objects and the document's camera (0x42e5d4: a loop that skips
    /// what lies in a group, the group having its own box, and what is not drawn, the sun).
    pub fn scene_box(&self) -> Option<(Vec3, Vec3)> {
        let sc = self.scene_data.as_ref()?;
        let cam = if self.director { self.other_cam.as_ref() } else { Some(self.doc_camera.as_ref().unwrap_or(&sc.camera)) };
        crate::fit_box(sc, cam, None)
    }
}
