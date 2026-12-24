//! The part of the finished picture rendered by itself: a rectangle dragged over the picture,
//! with two balls (render it anew, go on with it) and a menu beside it.
//!
//! Bryce 3D.exe: the press 0x40f0f0, the rubber rectangle 0x411f30, the picture of it 0x4218d0,
//! the balls 0x413f95, the menu 0x423ab0; the rectangle is kept in the picture's own pixels
//! (doc +0x25c) and the render (0x42e010) makes only what lies in it. Real: ez1 to ez3, pp1 to pp7.
//! REBORN_NOPATCH: none of it, as before.

use super::*;

/// The button's element, docwindow.dat's "patch render": the rectangle's size until one is made.
const BUTTON: (i32, i32) = (42, 48);

#[derive(Default)]
pub struct Patch {
    /// Left, top, right, bottom in the picture; None is the whole picture.
    pub area: Option<[i32; 4]>,
    /// The rectangle as last drawn: an empty one leaves it there (real/pp3 s20).
    placed: Option<[i32; 4]>,
    pub shown: bool,
    /// In sight but not drawn: Escape there and back draws the picture alone, and the button is
    /// only drawn again with a render or a press on it (0x42a864, 0x42a875; real/pp4 s15).
    pub veiled: bool,
    /// The ball held down: 0 the big one, 1 the small one.
    held: Option<usize>,
    rubber: Option<(i32, i32)>,
}

pub fn on() -> bool {
    !reborn_core::envflag::flag("REBORN_NOPATCH")
}

impl App {
    /// Where the picture lies on screen (x, y, w, h) and whether it is the full-window render.
    fn picture_rect(&self) -> Option<(i32, i32, i32, i32, bool)> {
        let d = self.ws.doc.as_ref().filter(|_| self.rendered)?;
        let l = lay();
        let (w, h) = (d.w as i32, d.h as i32);
        Some((l.ox + 140 + (l.aw as i32 - w + 1) / 2, l.oy + 80 + (l.ah as i32 - h + 1) / 2, w, h, self.hires.is_some() && self.hires_on()))
    }

    /// How much of the picture is in sight (w, h), and its place at the screen rectangle's corner.
    fn picture_scale(&self) -> Option<(f64, f64, f64, f64)> {
        let (_, _, w, h, full) = self.picture_rect()?;
        let (bw, bh) = self.bitmap.as_ref().map(|b| (b.0 as f64, b.1 as f64))?;
        if full {
            // The full-window render shows the picture's height and more to its sides.
            let k = h as f64 / bh;
            return Some((w as f64 / k, bh, bw / 2.0 - w as f64 / 2.0 / k, 0.0));
        }
        Some(match self.pic_zoom {
            Some((n, [l, t, _, _])) if n != 0 => {
                let k = if n < 0 { -2.0 * n as f64 } else { 0.5 / n as f64 };
                (w as f64 / k, h as f64 / k, l.max(0) as f64, t.max(0) as f64)
            }
            _ => (w as f64, h as f64, 0.0, 0.0),
        })
    }

    /// The rectangle on screen.
    fn patch_rect(&self) -> Option<[i32; 4]> {
        let (x, y, w, h, _) = self.picture_rect()?;
        let (vw, vh, l, t) = self.picture_scale()?;
        // One never placed is as big as its button, in the corner (real/ez3 s4).
        let a = self.patch.placed.unwrap_or([0, 0, BUTTON.0, BUTTON.1]);
        let at = |v: i32, from: f64, o: i32, all: i32, seen: f64| o + ((v as f64 - from) / seen * all as f64) as i32;
        Some([at(a[0], l, x, w, vw), at(a[1], t, y, h, vh), at(a[2], l, x, w, vw), at(a[3], t, y, h, vh)])
    }

    /// Where the button stands: its picture left of the rectangle, or in it where there is no room.
    fn patch_button(&self, r: [i32; 4], x: i32) -> (i32, i32, i32, i32) {
        let (w, h) = self.ws.docwin.as_ref().and_then(|d| d.images.get("patch normal")).map_or(BUTTON, |i| (i.w as i32, i.h as i32));
        ((r[0] - w).max(x), r[1], w, h)
    }

    pub fn patch_hide(&mut self) {
        self.patch = Patch::default();
    }

    /// The button's part under the pointer (0x41fc10): 0 and 1 the balls, 2 the triangle.
    pub fn patch_part(&self, x: i32, y: i32) -> Option<usize> {
        if !self.patch.shown || !on() {
            return None;
        }
        let (bx, by, bw, bh) = self.patch_button(self.patch_rect()?, self.picture_rect()?.0);
        let (u, v) = (x - bx, y - by);
        ((0..=bw).contains(&u) && (0..=bh).contains(&v)).then_some(if v < 20 { 0 } else if v < 34 { 1 } else { 2 })
    }

    /// A press on the finished picture.
    pub fn patch_press(&mut self, x: i32, y: i32) {
        if !on() || self.scene_data.is_none() {
            return;
        }
        match self.patch_part(x, y) {
            Some(2) => {
                self.popup = Some(("patch menu".into(), vec!["Zoom to Selection".into(), "Hide Selection".into()], x, y));
                self.popup_ticks.clear();
                self.popup_sub = None;
                self.native_popup();
            }
            Some(k) => {
                self.patch.held = Some(k);
                self.patch.veiled = false;
                if k == 0 {
                    // The status text goes as the render begins (real/pp1 s11).
                    self.ws.info = Vec::new();
                }
            }
            None => self.patch.rubber = Some((x, y)),
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// The pointer moves or the button goes up while one of these is held; true when it was.
    pub fn patch_event(&mut self, ev: &WindowEvent) -> bool {
        if self.patch.rubber.is_none() && self.patch.held.is_none() {
            return false;
        }
        match ev {
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x, position.y);
                let (x, y) = self.ws_cursor();
                if let Some((sx, sy)) = self.patch.rubber {
                    self.ws.marquee = Some((sx, sy, x, y));
                }
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                if self.patch.rubber.take().is_some() {
                    let r = self.ws.marquee.take();
                    self.patch_place(r);
                } else if self.patch.held.take() == Some(0) {
                    self.patch_render();
                }
            }
            _ => return false,
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
        true
    }

    /// The rectangle is let go (0x40f0f0): kept in the picture's pixels; one without an inside is
    /// the whole picture again, and what is shown stays as it is.
    fn patch_place(&mut self, r: Option<(i32, i32, i32, i32)>) {
        let (Some((ox, oy, w, h, full)), Some((vw, vh, l, t)), Some((bw, bh))) = (self.picture_rect(), self.picture_scale(), self.bitmap.as_ref().map(|b| (b.0 as i32, b.1 as i32))) else { return };
        let a = r.map(|(x0, y0, x1, y1)| {
            // Cut to the document (0x412299).
            let (dx, dy, dw, dh) = doc_rect();
            let ((x0, x1), (y0, y1)) = ((x0.min(x1).max(dx), x0.max(x1).min(dx + dw)), (y0.min(y1).max(dy), y0.max(y1).min(dy + dh)));
            // 0x40f260: by the picture's size on screen, then times its own, each cut to a whole
            // number (real/pp4 s7: 98 of 360 comes back as 97).
            let at = |v: i32, o: i32, all: i32, seen: f64, from: f64| ((v - o) as f64 / all as f64 * seen) as i32 + from as i32;
            let (x0, x1) = (at(x0, ox, w, vw, l), at(x1, ox, w, vw, l));
            let (y0, y1) = (at(y0, oy, h, vh, t), at(y1, oy, h, vh, t));
            if full { [x0, y0.max(0), x1, y1.min(bh)] } else { [x0.max(0), y0.max(0), x1.min(bw), y1.min(bh)] }
        });
        match a.filter(|a| a[2] > a[0] && a[3] > a[1]) {
            Some(a) => {
                self.patch.area = Some(a);
                self.patch.placed = Some(a);
                self.patch.veiled = false;
                // With the strip's switch off a hidden one stays hidden; one in sight moves (real/ez3 s9).
                self.patch.shown |= self.ws.options_on.contains("plop render mode");
            }
            None => self.patch.area = None,
        }
    }

    /// The render when there is a part: true when only that was rendered. The full-window picture
    /// (`hires`) gone since, there is nothing to put a part into and all of it is rendered.
    pub fn patch_only(&mut self) -> bool {
        let full = FILL_AREA.load(std::sync::atomic::Ordering::Relaxed) && !modern() && self.window.is_some() && !reborn_core::envflag::flag("REBORN_RENDER_DOCRES");
        if !on() || self.patch.area.is_none() || self.bitmap.is_none() || self.scene_data.is_none() || full && self.hires.is_none() {
            return false;
        }
        self.stale = !full;
        self.patch_render();
        true
    }

    /// The big ball: the picture's part in the rectangle is rendered anew.
    fn patch_render(&mut self) {
        let Some(a) = self.patch.area else {
            self.stale = false;
            self.refresh();
            self.ws.info = Vec::new();
            return;
        };
        // The full-window render still running makes it all anyway.
        if self.hires_rx.is_some() || self.hires_due.is_some() {
            return;
        }
        let Some((w, h)) = self.bitmap.as_ref().map(|b| (b.0, b.1)) else { return };
        let crop = [a[0].clamp(0, w as i32) as usize, a[1].clamp(0, h as i32) as usize, a[2].clamp(0, w as i32) as usize, a[3].clamp(0, h as i32) as usize];
        if let Some(vis) = self.visible_scene() {
            let rs = RenderSettings { width: w, height: h, aa: 1, max_depth: reborn_core::render::bryce_max_depth() };
            let rgb = if self.opts.fast {
                vis.fast_preview(&rs)
            } else {
                reborn_core::render::crop(Some(crop));
                vis.render(&rs)
            };
            drop(vis);
            if let Some(b) = &mut self.bitmap {
                for y in crop[1]..crop[3] {
                    for x in crop[0]..crop[2] {
                        let i = y * w + x;
                        b.2[i] = [rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2], 255];
                    }
                }
            }
        }
        if self.hires.is_some() && self.hires_on() {
            self.start_hires_in(Some(a));
        } else {
            self.stale = true;
        }
        self.refresh();
        self.ws.info = Vec::new();
    }

    /// The menu's choices (0x423ab0). Zoom to Selection calls the Ctrl+Space rectangle's zoom,
    /// which stops at once outside Director's View, and there turns the camera behind the picture.
    pub fn patch_choose(&mut self, item: &str) {
        if item == "Hide Selection" {
            self.patch_hide();
        } else if let Some([x0, y0, x1, y1]) = self.patch_rect() {
            self.zoom_to((x0, y0), (x1, y1));
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// The strip's switch hides what is shown, or shows it where it was last (0x41414a).
    pub fn patch_toggle(&mut self) {
        if on() && self.rendered {
            self.patch.shown = !self.patch.shown;
            self.patch.veiled = false;
        }
    }

    /// The rectangle, its shadow and its button over the picture (0x4218d0).
    pub fn draw_patch(&self, px: &mut [[u8; 4]], sw: usize, sh: usize) {
        if !self.patch.shown || self.patch.veiled || !on() {
            return;
        }
        let (Some((x, y, w, h, full)), Some(r)) = (self.picture_rect(), self.patch_rect()) else { return };
        let (bx, by, ..) = self.patch_button(r, x);
        // Its own piece of the screen: nothing of it goes past the picture.
        let mut buf = vec![[0u8; 4]; (w * h) as usize];
        let n = px.len();
        let at = |i: i32, j: i32| ((y + j) as usize).checked_mul(sw).map(|v| v + (x + i) as usize).filter(|&k| x + i >= 0 && y + j >= 0 && ((x + i) as usize) < sw && ((y + j) as usize) < sh && k < n);
        let sample = |i: i32, j: i32| -> Option<[u8; 4]> {
            let (hw, hh, p) = self.hires.as_ref().filter(|_| full)?;
            let c = *p.get((((j as f64 + 0.5) * *hh as f64 / h as f64) as usize).min(hh - 1) * hw + (((i as f64 + 0.5) * *hw as f64 / w as f64) as usize).min(hw - 1))?;
            Some([(c >> 16) as u8, (c >> 8) as u8, c as u8, 255])
        };
        let mut was = buf.clone();
        for j in 0..h {
            for i in 0..w {
                let k = (j * w + i) as usize;
                was[k] = at(i, j).map_or([0; 4], |p| px[p]);
                buf[k] = if was[k] == HIRES_KEY { sample(i, j).unwrap_or(was[k]) } else { was[k] };
            }
        }
        let under = buf.clone();
        let l = [r[0] - x, r[1] - y, r[2] - x, r[3] - y];
        let mut once = |state: &str| {
            if let Some(img) = self.ws.docwin.as_ref().and_then(|d| d.images.get(state)) {
                reborn_core::ui::blit(&mut buf, w as usize, h as usize, img, bx - x, by - y);
            }
            const MID: [u8; 4] = [128, 128, 128, 255];
            let (x0, y0, x1, y1) = (l[0] - 1, l[1] - 1, l[2] + 1, l[3] + 1);
            let mut dot = |i: i32, j: i32| {
                if (0..w).contains(&i) && (0..h).contains(&j) {
                    buf[(j * w + i) as usize] = MID;
                }
            };
            (x0..x1).for_each(|i| [y0, y1 - 1].into_iter().for_each(|j| dot(i, j)));
            (y0..y1).for_each(|j| [x0, x1 - 1].into_iter().for_each(|i| dot(i, j)));
            // Too small for the shadow's end pictures it has none (0x421b0b, 0x421b3c; real/ez3 s4, s14).
            if x1 - x0 >= 45 && y1 - y0 >= 45 {
                drop_shadow(&self.bryce, &mut buf, w as usize, h as usize, (x0, y0, x1 - x0, y1 - y0));
            }
        };
        once("patch normal");
        // A ball held down: all of it drawn once more over what is there (real/pp1 s11).
        match self.patch.held {
            Some(0) => once("patch full render"),
            Some(_) => once("patch resume render"),
            None => {}
        }
        for j in 0..h {
            for i in 0..w {
                let k = (j * w + i) as usize;
                if let Some(p) = at(i, j).filter(|_| buf[k] != under[k]) {
                    px[p] = buf[k];
                }
            }
        }
    }
}
