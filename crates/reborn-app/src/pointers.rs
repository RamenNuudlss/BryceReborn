//! The mouse pointers and the tools held with Space.
//!
//! The pictures are the cursor resources 107..124 of the user's own `Bryce 3D.exe`, read when the
//! program starts; nothing of them is kept here. Which one shows where was read off the running
//! original with the pointer moved over every control (real/cu1 to cu5, XFixes' cursor picture
//! told apart by the resource it equals) and from its code: 0x4f7d80 sets one, 0x4f7e80 puts the
//! arrow back, the numbers are the globals 0x6341e4..0x634224.
//! REBORN_NOPOINTERS: always the arrow. REBORN_NOSPACETOOLS: Space does nothing.

use super::*;
use reborn_core::glam::Vec3;
use std::collections::HashMap;

pub const ACROSS: u16 = 112;
const UPDOWN: u16 = 110;
const EVERY_WAY: u16 = 124;
const X: u16 = 114;
const Y: u16 = 111;
const Z: u16 = 123;
const SCALE: u16 = 116;
const HAND: u16 = 108;
const TURN: u16 = 115;
const ZOOM_IN: u16 = 121;
const ZOOM_OUT: u16 = 120;
const CROSS: u16 = 118;
const DROPPER: u16 = 119;

/// A press with Space held, until the button goes up.
#[derive(Clone, Copy)]
pub enum SpaceTool {
    /// The hand: from the last pointer place.
    Hand(i32, i32),
    /// Alt: the trackball.
    Turn(i32, i32, i32, i32),
    /// Ctrl: a rectangle to zoom to, from the press.
    Zoom(i32, i32, bool),
}

/// One cursor resource: 32 x 32 pixels and its hot spot.
pub struct Picture {
    pub rgba: Vec<u8>,
    pub hot: (u16, u16),
}

/// The cursors of a program file by resource number: the group's first picture (type 12), whose
/// data (type 1) begins with the hot spot, then a one bit bitmap, the image over the mask.
pub fn cursors(exe: &[u8]) -> Option<HashMap<u16, Picture>> {
    let u16_at = |p: usize| exe.get(p..p + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |p: usize| exe.get(p..p + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let pe = u32_at(0x3c)?;
    let sections = u16_at(pe + 6)? as usize;
    let table = pe + 24 + u16_at(pe + 20)? as usize;
    let offset = |rva: usize| {
        (0..sections).find_map(|k| {
            let s = table + 40 * k;
            let (size, at, raw) = (u32_at(s + 8)?, u32_at(s + 12)?, u32_at(s + 20)?);
            (rva >= at && rva < at + size.max(1)).then(|| rva - at + raw)
        })
    };
    let root = offset(u32_at(pe + 24 + 96 + 16)?)?;
    let entries = |dir: usize| -> Option<Vec<(usize, usize)>> {
        let n = u16_at(root + dir + 12)? as usize + u16_at(root + dir + 14)? as usize;
        (0..n).map(|k| Some((u32_at(root + dir + 16 + 8 * k)?, u32_at(root + dir + 20 + 8 * k)?))).collect()
    };
    let sub = |v: usize| v & 0x7fff_ffff;
    let of_type = |t: usize| -> Option<HashMap<usize, (usize, usize)>> {
        let dir = sub(entries(0)?.into_iter().find(|e| e.0 == t)?.1);
        let mut out = HashMap::new();
        for (id, at) in entries(dir)? {
            let leaf = root + entries(sub(at))?.first()?.1;
            out.insert(id, (offset(u32_at(leaf)?)?, u32_at(leaf + 4)?));
        }
        Some(out)
    };
    let (pictures, groups) = (of_type(1)?, of_type(12)?);
    let mut out = HashMap::new();
    for (id, (g, _)) in groups {
        let Some(&(p, size)) = u16_at(g + 6 + 12).and_then(|c| pictures.get(&(c as usize))) else { continue };
        let (Some(hx), Some(hy), Some(head)) = (u16_at(p), u16_at(p + 2), u32_at(p + 4)) else { continue };
        let bits = p + 4 + head + 8;
        if u16_at(p + 4 + 14) != Some(1) || u32_at(p + 8) != Some(32) || size < 4 + head + 8 + 256 || exe.len() < bits + 256 {
            continue;
        }
        let bit = |plane: usize, x: usize, y: usize| exe[bits + plane * 128 + (31 - y) * 4 + x / 8] >> (7 - x % 8) & 1;
        let rgba = (0..1024)
            .flat_map(|i| {
                let v = bit(0, i % 32, i / 32) * 255;
                let a = 255 - bit(1, i % 32, i / 32) * 255;
                [v & a, v & a, v & a, a]
            })
            .collect();
        out.insert(id as u16, Picture { rgba, hot: (hx.min(31), hy.min(31)) });
    }
    Some(out)
}

/// What the window needs for them, made once it exists.
#[derive(Default)]
pub struct Pointers {
    made: HashMap<u16, winit::window::CustomCursor>,
    /// The one showing, 0 the arrow.
    pub now: u16,
}

impl Pointers {
    pub fn load(&mut self, el: &ActiveEventLoop, bryce: &std::path::Path) {
        if reborn_core::envflag::flag("REBORN_NOPOINTERS") {
            return;
        }
        let found = std::fs::read(bryce.join("Bryce 3D.exe")).ok().and_then(|b| cursors(&b)).unwrap_or_default();
        for (id, p) in found {
            if let Ok(s) = winit::window::CustomCursor::from_rgba(p.rgba, 32, 32, p.hot.0, p.hot.1) {
                self.made.insert(id, el.create_custom_cursor(s));
            }
        }
    }
}

impl App {
    /// The pointer over workspace point (x, y).
    pub fn pointer_for(&self, x: i32, y: i32) -> u16 {
        // Over the render area's button the arrow (0x42af50).
        if self.rendered && !self.space && self.patch_part(x, y).is_some() {
            return 0;
        }
        if let Some(d) = &self.back_color {
            return if d.picking() { DROPPER } else { 0 };
        }
        if self.flyaround.is_some() {
            return EVERY_WAY; // 0x42e3ec
        }
        if !self.main_keys() || self.form.is_some() || self.attrs.is_some() || self.dte.is_some() || self.lightlab.is_some() || self.browse.is_some() || self.ws.marker.is_some() || self.prefs.modern_ui {
            return 0;
        }
        if self.space && !reborn_core::envflag::flag("REBORN_NOSPACETOOLS") {
            // 0x42a944: with Ctrl the magnifier, a minus in it with Alt; with Alt the turning arrow.
            return match (self.modifiers.control_key(), self.modifiers.alt_key()) {
                (true, true) => ZOOM_OUT,
                (true, false) => ZOOM_IN,
                (false, true) => TURN,
                _ => HAND,
            };
        }
        let Some((pi, ei)) = self.ws.element_at(x, y) else {
            let (dx, dy, dw, dh) = doc_rect();
            if !(dx..dx + dw).contains(&x) || !(dy..dy + dh).contains(&y) {
                return 0;
            }
            // Over a finished picture the cross (0x42b01e); by the selected camera's line the
            // four arrows (0x42a9c6).
            return if self.rendered {
                CROSS
            } else if self.on_sight_line(x, y) {
                EVERY_WAY
            } else {
                0
            };
        };
        let part = self.ws.part_at(pi, ei, x, y).unwrap_or(0);
        let axis = |n: usize, by: &[u16]| by.get(n).copied().unwrap_or(0);
        match self.ws.palettes[pi].ui.elements[ei].name.as_str() {
            "view control" | "banking button" | "field of view button" => ACROSS,
            // Only on its picture, not in the corners round it (real/cu3, 720 280).
            "randomize" if self.ws.alpha_at(pi, ei, x, y) < 255 => ACROSS,
            "shadow intensity" | "haze intensity" | "cloud height" | "cloud cover" => ACROSS,
            "trackball control" | "fog height & intensity" | "cloud freq & amp" => EVERY_WAY,
            // 0x409225: an axis at the ends of the cross, all ways in its middle.
            "camera YZ control" | "camera XY control" | "camera XZ control" => match self.ws.alpha_at(pi, ei, x, y) {
                1 => X,
                2 => Z,
                3 => EVERY_WAY,
                4 => Y,
                _ => 0,
            },
            // 0x432060: the middle, then the ends of x, z and y.
            "resize" if part > 0 => axis(part / 2, &[SCALE, X, Z, Y]),
            "rotate" if part > 0 => axis(part - 1, &[Y, X, Z]), // 0x4327be
            "reposition" if part > 0 => axis((part - 1) / 2, &[X, Y, Z]), // 0x432e1e
            n if n.starts_with("align x") => X,
            n if n.starts_with("align y") => Y,
            n if n.starts_with("align z") => Z,
            _ => 0,
        }
    }

    fn set_pointer(&mut self, id: u16) {
        if self.pointers.now == id {
            return;
        }
        self.pointers.now = id;
        if let Some(w) = &self.window {
            match self.pointers.made.get(&id) {
                Some(c) => w.set_cursor(c.clone()),
                None => w.set_cursor(winit::window::CursorIcon::Default),
            }
        }
    }

    /// After a window event. A drag keeps the pointer it began with and so does the release, until
    /// the mouse moves; only the depth cue's is up while it is held (real/cu5). Space and the
    /// keys with it change it at once.
    pub fn pointer_after(&mut self, ev: &WindowEvent) {
        match ev {
            WindowEvent::CursorMoved { .. } if self.left_down && !self.space => {}
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } if !self.space => {
                let on = self.drag.is_some_and(|((p, e), _)| self.ws.palettes.get(p).and_then(|p| p.ui.elements.get(e)).is_some_and(|e| e.name == "depth cue control"));
                if *state == ElementState::Pressed && on {
                    self.set_pointer(UPDOWN);
                } else if *state == ElementState::Released && self.pointers.now == UPDOWN {
                    self.set_pointer(0);
                } else if !self.left_down && self.back_color.is_none() && self.pointers.now == DROPPER {
                    self.set_pointer(0);
                }
            }
            WindowEvent::CursorMoved { .. } | WindowEvent::ModifiersChanged(_) => self.pointer_key(),
            _ => {}
        }
    }

    /// The pointer after a key, or a move with the button up.
    pub fn pointer_key(&mut self) {
        if self.left_down && self.space_tool.is_none() && !self.space {
            return;
        }
        let (x, y) = self.ws_cursor();
        let id = self.pointer_for(x, y);
        self.set_pointer(id);
    }

    /// The Space key: let go, the status text a tool emptied is back (real/ky5 s6).
    pub fn space_key(&mut self, down: bool) {
        self.space = down;
        if !down && self.ws.info.is_empty() {
            self.refresh();
        }
    }

    /// Space held: a press on the document is the hand, the trackball or the zoom (0x410733; over
    /// a finished picture 0x412340 moves the picture alone).
    pub fn space_event(&mut self, ev: &WindowEvent) -> bool {
        let (x, y) = self.ws_cursor();
        match ev {
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if self.space && self.main_keys() && !reborn_core::envflag::flag("REBORN_NOSPACETOOLS") => {
                let (dx, dy, dw, dh) = doc_rect();
                if self.ws.element_at(x, y).is_some() || !(dx..dx + dw).contains(&x) || !(dy..dy + dh).contains(&y) {
                    return false;
                }
                let (ctrl, alt) = (self.modifiers.control_key(), self.modifiers.alt_key());
                self.space_tool = match (ctrl && !self.rendered, alt && !self.rendered) {
                    (true, true) => {
                        self.space_zoom(false);
                        self.ws.info = Vec::new();
                        None
                    }
                    (true, false) => Some(SpaceTool::Zoom(x, y, false)),
                    // Only the camera's own view and the director's turn (0x410889).
                    (false, true) => Some(SpaceTool::Turn(x, y, x, y)).filter(|_| self.view == 0),
                    _ => Some(SpaceTool::Hand(x, y)),
                };
                if matches!(self.space_tool, Some(SpaceTool::Hand(..) | SpaceTool::Turn(..))) && !self.rendered {
                    self.checkpoint();
                    self.step_moves_cam();
                    self.cam_held = true;
                }
                true
            }
            WindowEvent::CursorMoved { position, .. } if self.space_tool.is_some() => {
                self.cursor = (position.x, position.y);
                let (x, y) = self.ws_cursor();
                match self.space_tool {
                    Some(SpaceTool::Hand(lx, ly)) => {
                        self.space_tool = Some(SpaceTool::Hand(x, y));
                        if self.rendered {
                            self.scroll_picture(x - lx, y - ly);
                        } else {
                            self.drag_camera("pan", x - lx, y - ly);
                            self.cam_held = true;
                            // Outside the camera's view the text goes at once (real/ky7 s4).
                            if self.view != 0 {
                                self.ws.info = Vec::new();
                            }
                        }
                    }
                    Some(SpaceTool::Turn(lx, ly, px, py)) => {
                        self.space_tool = Some(SpaceTool::Turn(x, y, px, py));
                        self.drag_camera("trackball control", x - lx, y - ly);
                        self.cam_held = true;
                    }
                    Some(SpaceTool::Zoom(px, py, _)) => {
                        self.space_tool = Some(SpaceTool::Zoom(px, py, (x, y) != (px, py)));
                        let (dx, dy, dw, dh) = doc_rect();
                        self.ws.marquee = Some((px, py, x.clamp(dx, dx + dw - 1), y.clamp(dy, dy + dh - 1)));
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    }
                    None => {}
                }
                true
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } if self.space_tool.is_some() => {
                self.ws.marquee = None;
                let area = matches!(self.space_tool, Some(SpaceTool::Zoom(_, _, true)));
                match self.space_tool.take() {
                    Some(SpaceTool::Zoom(px, py, true)) => self.zoom_to((px, py), (x, y)),
                    Some(SpaceTool::Zoom(..)) => self.space_zoom(true),
                    _ if !self.rendered => {
                        self.cam_held = false;
                        self.ws.inset = None;
                        self.commit_keys(false);
                        self.refresh();
                    }
                    _ => {}
                }
                // The status text goes with the tool and is back when Space is let go
                // (real/ky5 s5, s9, s14, s21, s24; a rectangle leaves it: real/ky6 s13).
                if !self.rendered && !area {
                    self.ws.info = Vec::new();
                }
                true
            }
            _ => false,
        }
    }

    /// One step of the zoom buttons, without their Alt.
    fn space_zoom(&mut self, zoom_in: bool) {
        let m = std::mem::take(&mut self.modifiers);
        self.palette_action(if zoom_in { "zoom in" } else { "zoom out" }, 0, 0, false);
        self.modifiers = m;
    }

    /// 0x412400: the finished picture follows the hand, a picture pixel a pixel whatever its size
    /// on screen, as far as it goes.
    fn scroll_picture(&mut self, dx: i32, dy: i32) {
        let Some((w, h)) = self.bitmap.as_ref().map(|b| (b.0 as i32, b.1 as i32)) else { return };
        let Some((n, [l, t, r, b])) = self.pic_zoom else { return };
        let to = |lo: i32, hi: i32, d: i32, full: i32| {
            let size = hi - lo;
            let lo = (lo - d).min(full - size).max(0);
            (lo, lo + size)
        };
        let ((l, r), (t, b)) = (to(l, r, dx, w), to(t, b, dy, h));
        self.pic_zoom = Some((n, [l, t, r, b]));
        self.stale = true;
        self.drop_hires();
        self.refresh();
    }

    /// 0x42b920: the rectangle fills the view. The original does it in Director's View alone; in
    /// the others it stops after making its undo record (0x42b92d), so nothing is seen.
    /// It takes the picture's size (doc +0x9b8), which is the render size, for the document's: in
    /// real duck, 640x480 rendered at 320x240, a rectangle 200x150 at (120, 138) shows the 400x300
    /// at (240, 276) (real/dv2 s9, saved.br3). REBORN_ZOOMRECT_DOC: the rectangle itself.
    pub fn zoom_to(&mut self, p: (i32, i32), q: (i32, i32)) {
        if !self.director || self.view != 0 {
            return;
        }
        let (dx, dy, dw, dh) = doc_rect();
        let Some(cam) = self.scene_data.as_ref().map(|s| s.camera.clone()) else { return };
        let (zoom, pan) = cam.hi.map_or(((cam.zoom.0 as f64, cam.zoom.1 as f64), (cam.pan.0 as f64, cam.pan.1 as f64)), |h| (h.zoom, h.pan));
        if 1.0 / zoom.0 >= 150.0 || 1.0 / zoom.1 >= 150.0 {
            return;
        }
        let (num, den) = if reborn_core::envflag::flag("REBORN_ZOOMRECT_DOC") { (1, 1) } else { crate::RENDER_RES[self.render_res.min(crate::RENDER_RES.len() - 1)] };
        let side = |a: i32, b: i32, at: i32, shown: i32, zoom: f64, pan: f64| {
            let (a, b) = ((a.min(b) - at).clamp(0, shown), (a.max(b) - at).clamp(0, shown));
            let full = (shown * num as i32 / den as i32).max(1);
            let mid = full / 2;
            let o = (mid as f64 - zoom * pan * full as f64) as i32;
            let (a, b) = ((o as f64 - (mid - a) as f64 * zoom) as i32, (o as f64 - (mid - b) as f64 * zoom) as i32);
            ((b - a) as f64 / full as f64, ((a + b) / 2 - mid) as f64 / full as f64)
        };
        let (wx, cx) = side(p.0, q.0, dx, dw, zoom.0, pan.0);
        let (wy, cy) = side(p.1, q.1, dy, dh, zoom.1, pan.1);
        let z = wx.max(wy);
        if z <= 0.0 {
            return;
        }
        self.checkpoint();
        self.step_moves_cam();
        if let Some(c) = self.scene_data.as_mut().map(|s| &mut s.camera) {
            let pan = (-cx / z, -cy / z);
            c.zoom = (z as f32, z as f32);
            c.pan = (pan.0 as f32, pan.1 as f32);
            if let Some(h) = &mut c.hi {
                (h.zoom, h.pan) = ((z, z), pan);
            }
        }
        self.refresh();
    }

    /// The ends of the selected camera's short line, one and two units ahead of it (0x530bfd),
    /// in whole pixels of the workspace.
    fn sight_line(&self) -> Option<[(i32, i32); 2]> {
        if self.rendered || reborn_core::envflag::flag("REBORN_NOAIMDRAG") {
            return None;
        }
        let c = self.picked_camera()?;
        let scene = self.scene_data.as_ref()?;
        let fwd = (c.target - c.position).normalize_or_zero();
        let (dx, dy, dw, dh) = doc_rect();
        let pr = reborn_core::wire::Projector::new(&scene.camera, dw as usize, dh as usize);
        let at = |k: f32| pr.point(c.position + fwd * k).map(|(x, y)| (x as i32 + dx, y as i32 + dy));
        Some([at(1.0)?, at(2.0)?])
    }

    /// 0x530db0: within three pixels of that line, across its steeper side.
    fn on_sight_line(&self, x: i32, y: i32) -> bool {
        let Some([a, b]) = self.sight_line() else { return false };
        let (w, h) = (b.0 - a.0, b.1 - a.1);
        let within = |p: i32, q: i32, v: i32| (p.min(q)..=p.max(q)).contains(&v);
        if w == 0 && (x - a.0).abs() < 3 && within(a.1, b.1, y) || h == 0 && (y - a.1).abs() < 3 && within(a.0, b.0, x) {
            return true;
        }
        if w.abs() >= h.abs() {
            w != 0 && within(a.0, b.0, x) && (a.1 + (x - a.0) * h / w - y).abs() < 3
        } else {
            within(a.1, b.1, y) && (a.0 + (y - a.1) * w / h - x).abs() < 3
        }
    }

    /// A press by the selected camera's line takes hold of its far end (0x40f739).
    pub fn aim_press(&mut self, x: i32, y: i32) -> bool {
        // Not when it tracks something (0x40f729). REBORN_TRACK_SHORTLENS: also then.
        if !self.on_sight_line(x, y) || self.camera_target().is_some() && !reborn_core::envflag::flag("REBORN_TRACK_SHORTLENS") {
            return false;
        }
        self.aim = self.picked_camera().map(|c| c.position + (c.target - c.position).normalize_or_zero() * 2.0);
        self.obj_drag = Some(((x, y), false));
        true
    }

    /// 0x40f9cd: the end goes 0.07 units a pixel along the view's own right and up, and the camera
    /// looks at it (0x52e480), its bank as it was.
    pub fn aim_move(&mut self, dx: i32, dy: i32) {
        let (Some(p), Some(v)) = (self.aim, self.scene_data.as_ref().map(|s| s.camera.clone())) else { return };
        let fwd = (v.target - v.position).normalize_or_zero();
        let up = v.up.unwrap_or(Vec3::Y);
        let up = fwd.cross(up.cross(fwd)).normalize_or_zero();
        let p = p + (up.cross(fwd) * dx as f32 - up * dy as f32) * 0.07;
        self.aim = Some(p);
        if self.picked_camera().is_none() {
            return;
        }
        let c = if self.director { self.other_cam.as_mut() } else { self.doc_camera.as_mut() };
        let Some(c) = c else { return };
        let level = |f: Vec3| f.cross(Vec3::Y.cross(f)).normalize_or_zero();
        let was = (c.target - c.position).normalize_or_zero();
        let to = (p - c.position).normalize_or_zero();
        if to == Vec3::ZERO {
            return;
        }
        if let Some(u) = c.up {
            let l = level(was);
            let bank = l.cross(u).dot(was).atan2(l.dot(u));
            c.up = Some(reborn_core::glam::Mat3::from_axis_angle(to, bank) * level(to));
        }
        c.target = c.position + to * (c.target - c.position).length();
        c.hi = None;
    }
}
