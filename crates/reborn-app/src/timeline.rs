//! The working range on the time palette's guide line (Bryce 3D.exe 0x450e50) and its duration
//! cap (0x450283).

use super::*;

/// A held press on the guide line, or on the duration's cap.
#[derive(Clone, Copy, Debug)]
pub struct GuideHold {
    cap: bool,
    low: bool,
    x: i32,
    /// Pixels moved since the last whole frame (+0x1b8).
    acc: i32,
    /// The press is done with (Ctrl, Alt): the pointer moves nothing more, but its help shows until
    /// the button is let go (real/sc5 s4 to s6: "Time" / "Recorded Area", then the counts).
    /// REBORN_GUIDE_NOSTILL: no hold, as before.
    still: bool,
    /// The time factor so far (`stretch`).
    factor: f64,
    /// The clock before the press, while the pointer has not moved the range.
    clock: Option<Option<f64>>,
}

impl GuideHold {
    pub fn is_cap(&self) -> bool {
        self.cap
    }
}

fn on() -> bool {
    !reborn_core::envflag::flag("REBORN_NOWORKRANGE")
}

impl App {
    /// The working range: the whole animation until it is edited (0x451de0 puts it back to that at
    /// each drawing while the palette's edited byte, +0x1d3, is 0), and never past its end.
    pub fn working_range(&self) -> (f64, f64) {
        let d = self.anim[0].max(0.0) as f64;
        self.work_range.map_or((0.0, d), |(a, b)| (a.min(d), b.min(d)))
    }

    pub fn set_range(&mut self, lo: f64, hi: f64) {
        let d = self.anim[0].max(0.0) as f64;
        // 0x45127a: nothing is edited when the range is the whole again.
        self.work_range = (lo != 0.0 || hi != d).then_some((lo, hi));
    }

    /// A press at workspace pixel `x` on `name`. Alt puts the range back to the whole; otherwise
    /// the half of the range it falls in says which end moves: with Ctrl to the middle, else to
    /// the press, and on with the pointer while the button is held.
    /// REBORN_NOWORKRANGE: the guide does nothing, as before.
    pub fn press_guide(&mut self, name: &str, x: i32) -> bool {
        if !on() || !matches!(name, "guide line" | "guide working" | "guide recorded" | "ticker mark" | "guide working cap right") {
            return false;
        }
        if name == "guide working cap right" {
            self.guide_hold = Some(GuideHold { cap: true, low: false, x, acc: 0, still: false, factor: self.stretch.factor, clock: None });
            self.refresh();
            return true;
        }
        if self.modifiers.alt_key() {
            self.work_range = None;
            self.still_guide(x);
            return true;
        }
        let Some(p) = self.ws.palettes.get(2) else { return false };
        let Some(i) = p.ui.elements.iter().position(|e| e.name == "guide line") else { return false };
        let t = (x - p.x - p.rect(i).left) as f64 * 0.01f32 as f64 + self.ws.guide_start;
        let (mut lo, mut hi) = self.working_range();
        let mid = (lo + hi) * 0.5;
        let low = t < mid;
        let ctrl = self.modifiers.control_key();
        *if low { &mut lo } else { &mut hi } = if ctrl { mid } else { t };
        self.work_range = Some((lo, hi));
        if !ctrl {
            let clock = Some(self.film_clock);
            self.film_clock = Some(t);
            self.guide_hold = Some(GuideHold { cap: false, low, x, acc: 0, still: false, factor: 1.0, clock });
            self.refresh();
        } else {
            self.still_guide(x);
        }
        true
    }

    fn still_guide(&mut self, x: i32) {
        if !reborn_core::envflag::flag("REBORN_GUIDE_NOSTILL") {
            self.guide_hold = Some(GuideHold { cap: false, low: false, x, acc: 0, still: true, factor: 1.0, clock: None });
        }
        self.refresh();
        let (cx, cy) = self.ws_cursor();
        self.ws.hover = self.ws.element_at(cx, cy);
    }

    /// The pointer at `x` with the button held (0x451038): whole frames, or with Shift freely.
    pub fn drag_guide(&mut self, x: i32) -> bool {
        let Some(mut h) = self.guide_hold else { return false };
        if h.still {
            return true;
        }
        let dx = x - h.x;
        h.x = x;
        if dx == 0 {
            return true;
        }
        let (spp, fps, free) = (0.01f32 as f64, self.anim[1].max(1.0) as f64, self.modifiers.shift_key());
        h.acc += dx;
        if h.cap {
            let n = (h.acc as f64 * (spp / (1.0 / fps))) as i32;
            if free || n != 0 {
                let moved = if free { dx } else { std::mem::take(&mut h.acc) };
                self.anim[0] = (self.anim[0] as f64 + moved as f64 * spp).max(0.0);
                // With Ctrl, or Shift and Scale the last choice, the keys are stretched and the
                // time shown goes along (0x450313, 0x450455): the keys themselves when let go.
                if if free { self.aset_scale } else { self.modifiers.control_key() } && !reborn_core::envflag::flag("REBORN_NOTIMESCALE") {
                    let f = self.factor_for(self.anim[0] as f64);
                    self.time *= h.factor / f;
                    h.factor = f;
                }
                self.film_clock = Some(self.anim[0] as f64);
            }
            self.guide_hold = Some(h);
            self.refresh();
            return true;
        }
        h.clock = None;
        let (mut lo, mut hi) = self.working_range();
        let d = dx as f64 * spp;
        if free {
            if h.low { lo = (lo + d).clamp(0.0, hi) } else { hi = (hi + d).clamp(lo, self.anim[0].max(0.0) as f64) }
            self.film_clock = Some(if h.low { lo } else { hi });
        } else {
            let n = (h.acc as f64 * (spp / (1.0 / fps))) as i64;
            if n != 0 {
                h.acc = 0;
                let f = |t: f64| (t * fps) as i64;
                // The ends as frame numbers; past the other end, or the last frame, they stop
                // there, and before frame 0 at 0.
                if h.low { lo = (f(lo) + n).clamp(0, f(hi)) as f64 / fps } else { hi = (f(hi) + n).clamp(f(lo), f(self.anim[0] as f64).max(f(lo))) as f64 / fps }
            }
            self.film_clock = Some(d);
        }
        self.work_range = Some((lo, hi));
        self.guide_hold = Some(h);
        self.refresh();
        true
    }

    pub fn release_guide(&mut self) -> bool {
        let Some(h) = self.guide_hold.take() else { return false };
        if h.cap {
            if h.factor != self.stretch.factor {
                self.time *= h.factor / self.stretch.factor;
                self.stretch_to(h.factor);
            }
            self.film_clock = None;
        } else {
            let (lo, hi) = self.working_range();
            self.set_range(lo, hi);
            // After a click the clock shows what it did before the press (real/an1, an3 and an4 s1:
            // the time; gd1 s9: still what the drag before had left); after a drag it stays as the
            // drag left it until the time moves (gd1 s5, gd4 s6, sc6 s6). REBORN_GUIDE_KEEPCLOCK:
            // the range's end after a click too, as before.
            if let Some(was) = h.clock.filter(|_| !reborn_core::envflag::flag("REBORN_GUIDE_KEEPCLOCK")) {
                self.film_clock = was;
            }
        }
        self.refresh();
        true
    }
}

impl App {
    /// The span Play runs over.
    pub fn play_range(&self) -> (f64, f64) {
        if on() { self.working_range() } else { (0.0, self.anim[0].max(0.0) as f64) }
    }
}

/// The time palette's seven memory dots (Bryce 3D.exe 0x451750, 0x44e2a0). They are the session's:
/// the file has no place for them (real/md1 saves none).
#[derive(Default)]
pub struct TimeDots {
    held: [Option<f64>; 7],
    lit: [bool; 7],
    bead: Option<usize>,
}

impl TimeDots {
    /// What each dot shows: 0 nothing, 1 a time kept, 2 that the time is its own.
    pub fn shown(&self) -> [usize; 7] {
        std::array::from_fn(|k| if !self.lit[k] { 0 } else if self.bead == Some(k) { 2 } else { 1 })
    }
}

impl App {
    /// Dot `k` pressed: an empty one keeps the time, a kept one goes back to it, and with Alt it
    /// is emptied. Alt on an empty one keeps the time as well, only the dot stays dark.
    /// REBORN_NOTIMEDOTS: they do nothing, as before.
    pub fn press_time_dot(&mut self, k: usize, alt: bool) {
        if reborn_core::envflag::flag("REBORN_NOTIMEDOTS") {
            return;
        }
        let was = self.time_dots.held[k];
        let to = if alt && was.is_some() { None } else { was.or(Some(self.time)) };
        if let (Some(t), false) = (was, alt) {
            self.set_time(t);
        }
        let d = &mut self.time_dots;
        d.held[k] = to;
        if !alt {
            d.lit[k] = true;
            d.bead = Some(k);
        } else if was.is_some() {
            d.lit[k] = false;
        }
        self.show_time_dots();
    }

    /// The time went elsewhere (0x44e430): the bead goes, the dots stay lit.
    pub fn drop_time_bead(&mut self) {
        if self.time_dots.bead.take().is_some() {
            self.show_time_dots();
        }
    }

    pub fn show_time_dots(&mut self) {
        for k in 0..7 {
            let d = &self.time_dots;
            let on = if !d.lit[k] { 0 } else if d.bead == Some(k) { 2 } else { 1 };
            self.ws.states.insert(format!("memory dot {}", k + 1), on);
        }
    }
}

impl App {
    /// The scrubber dragged by `dx` pixels (0x450000): time goes on by the whole frames in them,
    /// what is left over being dropped; with Shift it goes freely, and with Control as well it
    /// stays inside the working range (real/an6, real/wt1..wt3).
    /// REBORN_SCRUB_FREE: freely, as before.
    pub fn scrub(&mut self, dx: i32) {
        if dx == 0 {
            return;
        }
        // Drawn coarsely while it is held (real/an5 s2). REBORN_CAMDRAG_FULL: whole.
        self.cam_held = self.drag.is_some() && !reborn_core::envflag::flag("REBORN_CAMDRAG_FULL");
        let fps = self.anim[1].max(1.0) as f64;
        let spp = (1.0 / self.ws.guide_scale.max(1.0)) as f64;
        if reborn_core::envflag::flag("REBORN_SCRUB_FREE") || self.modifiers.shift_key() {
            let mut t = (self.time + dx as f64 * spp).max(0.0);
            if self.modifiers.control_key() && self.modifiers.shift_key() {
                let (lo, hi) = self.working_range();
                t = t.min(hi).max(lo);
            }
            self.set_time_past(t);
            return;
        }
        self.scrub_acc += dx;
        let n = (self.scrub_acc as f64 * (spp / (1.0 / fps))) as i64;
        if n != 0 {
            self.scrub_acc = 0;
            let at = (self.time * fps + 1e-6) as i64;
            self.set_time_past((at + n).max(0) as f64 / fps);
        }
    }

    /// The time may be scrubbed past the end of the animation, which stays as long as it is
    /// (real/cr1: 2.5833 of 2.04 s, saved so). REBORN_SCRUB_END: not past it, as before.
    pub fn set_time_past(&mut self, t: f64) {
        self.past_end = !reborn_core::envflag::flag("REBORN_SCRUB_END");
        self.set_time(t);
        self.past_end = false;
    }
}

impl crate::Workspace {
    /// The scrubber in its "hilite" picture while it is held (real/an5 s1, s2).
    /// REBORN_SCRUB_NOLIGHT: always the resting one, as before.
    pub fn light_scrubber(&mut self) {
        let held = self.pressed;
        for (pi, p) in self.palettes.iter_mut().enumerate() {
            if let Some(ei) = p.ui.elements.iter().position(|e| e.name == "scrubber") {
                let on = held == Some((pi, ei)) && !reborn_core::envflag::flag("REBORN_SCRUB_NOLIGHT");
                p.ui.elements[ei].rest = on.then(|| "scrubber hilite".to_string());
            }
        }
    }
}

/// The Depth Cue control by the document (0x40d880).
impl App {
    /// Pressed with Control: lines smoothed or plain, at once (doc +0xbc4; real/dc1 s8). Else a
    /// drag starts. REBORN_NOCUEDRAG: nothing, as before.
    pub fn press_depth_cue(&mut self, y: i32) {
        self.cue_from = y;
        if self.modifiers.control_key() && !reborn_core::envflag::flag("REBORN_NOCUEDRAG") {
            self.cue_plain = !self.cue_plain;
            self.drag = None;
            self.refresh();
        }
    }

    /// Dragged: half a hundredth more fading a pixel down, from 0 to 2, and the wireframe drawn
    /// coarsely the while (real/dc1 s2, s5, s11).
    pub fn drag_depth_cue(&mut self, y: i32) {
        let n = (y - self.cue_from) / 2;
        if n == 0 || reborn_core::envflag::flag("REBORN_NOCUEDRAG") {
            return;
        }
        self.cue_from = y;
        self.cue_amount = ((n as f32 + self.cue_amount * 100.0) as i32).clamp(0, 200) as f32 * 0.01;
        self.cam_held = !reborn_core::envflag::flag("REBORN_CAMDRAG_FULL");
        self.refresh();
    }
}

/// "Previous" and "next" with Shift held (0x44e7d0, 0x44ea90; real/sp1): one frame back or on, to
/// the frame's own time, not before the start nor past the animation's last frame.
/// REBORN_VCR_NOSHIFT: from key to key, as without Shift.
impl App {
    pub fn step_frame(&mut self, on: bool) {
        let fps = self.anim[1].max(1.0) as f64;
        let at = (self.time * fps + 1e-6) as i64;
        let last = (self.anim[0] as f64 * fps + 1e-6) as i64;
        let to = if on { at + 1 } else { at - 1 };
        if to >= 0 && (!on || to <= last) {
            self.set_time_past(to as f64 / fps);
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
        self.frame_hold = Some((on, false, std::time::Instant::now()));
    }
}
