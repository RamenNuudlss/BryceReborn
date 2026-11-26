//! The Time Room (timepalette ▸ time room button, timeroom.dat): every keyframed object's keys on
//! a time line, the current-time scrubber, a velocity curve per object with Bryce's presets, a
//! small preview, zoom / fit / pan of the time scale, time memory dots and channel drawers.
//! Art and element rectangles come from the user's own install at runtime.

use reborn_core::picture::Image;
use reborn_core::ui::{blit, UiFile};

pub const W: i32 = 640;
pub const H: i32 = 480;
const ROW: i32 = 16;
const NAME_W: i32 = 110;

/// What a press asks the app to do.
pub enum TrAction {
    None,
    Redraw,
    Close,
    /// Move to this time.
    Time(f64),
    /// Select object `i` (and move to time).
    Select(usize, f64),
    /// Move key `k` of object `i` to a new time.
    MoveKey(usize, usize, f64),
    /// Set the velocity (ease) preset of object `i`.
    Ease(usize, usize),
    /// Render the preview (all objects, or the selection only).
    Preview(bool),
    /// Move the scrubber by whole frames.
    Step(i32),
    /// Open Animation Setup (current time and duration).
    SetupTime,
}

/// One row of the time line: object index, name, key times.
pub struct Track {
    pub obj: usize,
    pub name: String,
    pub keys: Vec<f64>,
    pub ease: usize,
}

pub struct TimeRoom {
    background: Image,
    ui: UiFile,
    /// Visible time range on the time line.
    pub t0: f64,
    pub t1: f64,
    top: usize,
    /// Channel drawer 1..8 shown (0 = all).
    pub drawer: usize,
    /// Time memory dots.
    mem: [Option<f64>; 8],
    drag: Option<(usize, usize)>,
    pan: Option<i32>,
    pub preview: Option<Image>,
}

fn opaque(i: &Image) -> Image {
    Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() }
}

/// Velocity presets (velocity preset0..7): maps 0..1 of a key interval to 0..1 of the motion.
pub fn ease(k: usize, u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    match k {
        1 => u * u,                                // ease in (start slow)
        2 => 1.0 - (1.0 - u) * (1.0 - u),          // ease out (end slow)
        3 => u * u * (3.0 - 2.0 * u),              // ease in and out
        4 => u * u * u,                            // strong ease in
        5 => 1.0 - (1.0 - u).powi(3),              // strong ease out
        6 => (u * 4.0).floor().min(3.0) / 3.0,     // steps
        7 => if u < 1.0 { 0.0 } else { 1.0 },      // hold, then jump
        _ => u,                                    // linear
    }
}

impl TimeRoom {
    pub fn open(bryce: &std::path::Path, dur: f64) -> Option<TimeRoom> {
        let ui = UiFile::load(&bryce.join("Data").join("timeroom.dat")).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        let mut bg = Image { w: W as usize, h: H as usize, px: vec![[150, 150, 150, 255]; (W * H) as usize] };
        for n in ["time room background", "time room background middle", "time room background bottom"] {
            if let (Some(e), Some(i)) = (ui.elements.iter().find(|e| e.name == n), ui.images.get(n)) {
                blit(&mut bg.px, bg.w, bg.h, &opaque(i), e.rect.left, e.rect.top);
            }
        }
        Some(TimeRoom { background: bg, ui, t0: 0.0, t1: dur.max(1.0), top: 0, drawer: 0, mem: [None; 8], drag: None, pan: None, preview: None })
    }

    fn rect(&self, name: &str) -> (i32, i32, i32, i32) {
        self.ui.elements.iter().find(|e| e.name == name).map_or((0, 0, 0, 0), |e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    fn line_area(&self) -> (i32, i32, i32, i32) {
        self.rect("timeline area")
    }

    fn x_of(&self, t: f64) -> i32 {
        let a = self.line_area();
        let (x0, x1) = (a.0 + NAME_W, a.2 - 4);
        x0 + ((t - self.t0) / (self.t1 - self.t0).max(1e-9) * (x1 - x0) as f64).round() as i32
    }

    fn t_of(&self, x: i32) -> f64 {
        let a = self.line_area();
        let (x0, x1) = (a.0 + NAME_W, a.2 - 4);
        self.t0 + (x - x0) as f64 / (x1 - x0).max(1) as f64 * (self.t1 - self.t0)
    }

    fn rows(&self) -> usize {
        let a = self.line_area();
        ((a.3 - a.1) / ROW).max(1) as usize
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, tracks: &[Track], selected: Option<usize>, now: f64, fps: f64, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4])) {
        blit(px, w, h, &self.background, ox, oy);
        let fill = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), c: [u8; 4]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = c;
                }
            }
        };
        // Time scale: tick per second (or per frame when zoomed in).
        let ts = self.rect("timescale bar");
        fill(px, ts, [70, 70, 76, 255]);
        let span = self.t1 - self.t0;
        let step = if span <= 4.0 { 1.0 / fps.max(1.0) } else if span <= 60.0 { 1.0 } else { 10.0 };
        let mut t = (self.t0 / step).ceil() * step;
        let mut n = 0;
        while t <= self.t1 && n < 600 {
            let x = self.x_of(t);
            let whole = (t - t.round()).abs() < 1e-6;
            fill(px, (x, ts.3 - if whole { 10 } else { 4 }, x + 1, ts.3), [220, 220, 220, 255]);
            if whole && (t.round() as i64) % (if span > 30.0 { 5 } else { 1 }) == 0 {
                text(px, ox + x + 2, oy + ts.1 + 2, &format!("{}", t.round() as i64), [230, 230, 230, 255]);
            }
            t += step;
            n += 1;
        }
        // Tracks.
        let a = self.line_area();
        fill(px, a, [42, 44, 52, 255]);
        for (r, tr) in tracks.iter().skip(self.top).take(self.rows()).enumerate() {
            let y = a.1 + r as i32 * ROW;
            let sel = selected == Some(tr.obj);
            fill(px, (a.0, y, a.2, y + ROW - 1), if sel { [70, 84, 120, 255] } else { [56, 58, 66, 255] });
            let name: String = tr.name.chars().take(13).collect();
            text(px, ox + a.0 + 3, oy + y + 4, &name, [235, 235, 235, 255]);
            if let (Some(f), Some(l)) = (tr.keys.first(), tr.keys.last()) {
                let (x0, x1) = (self.x_of(*f).max(a.0 + NAME_W), self.x_of(*l).min(a.2));
                fill(px, (x0, y + 6, x1.max(x0 + 1), y + 9), [64, 170, 170, 255]);
            }
            for &k in &tr.keys {
                let x = self.x_of(k);
                if x >= a.0 + NAME_W && x < a.2 {
                    fill(px, (x - 2, y + 3, x + 3, y + 12), [250, 210, 60, 255]);
                }
            }
        }
        // Scrubber line.
        let x = self.x_of(now);
        if x >= a.0 + NAME_W && x < a.2 {
            fill(px, (x, ts.1, x + 1, a.3), [255, 80, 60, 255]);
        }
        // Velocity curve of the selected object.
        let c = self.rect("curve area");
        fill(px, c, [30, 32, 38, 255]);
        let ease_k = selected.and_then(|s| tracks.iter().find(|t| t.obj == s)).map_or(0, |t| t.ease);
        let (cw, ch) = (c.2 - c.0, c.3 - c.1);
        for i in 0..cw {
            let v = ease(ease_k, i as f64 / (cw - 1).max(1) as f64);
            let yy = c.3 - 1 - (v * (ch - 2) as f64) as i32;
            fill(px, (c.0 + i, yy, c.0 + i + 1, yy + 2), [120, 230, 120, 255]);
        }
        // Preview.
        let p = self.rect("preview screen area");
        if let Some(img) = &self.preview {
            for y in 0..(p.3 - p.1) {
                for xx in 0..(p.2 - p.0) {
                    let s = img.px[(y as usize * img.h / (p.3 - p.1) as usize) * img.w + xx as usize * img.w / (p.2 - p.0) as usize];
                    let (dx, dy) = (ox + p.0 + xx, oy + p.1 + y);
                    if dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h {
                        px[dy as usize * w + dx as usize] = s;
                    }
                }
            }
        }
        // Read-outs: current time code and object.
        let secs = now.max(0.0);
        let tc = format!("{:02}:{:02}:{:02}.{:02}", (secs / 3600.0) as u32, (secs / 60.0) as u32 % 60, secs as u32 % 60, ((secs.fract()) * fps).round() as u32);
        let r = self.rect("smpte");
        text(px, ox + r.0 + 2, oy + r.1 + 3, &tc, [20, 20, 20, 255]);
        let r = self.rect("curobjecttext");
        let on = selected.and_then(|s| tracks.iter().find(|t| t.obj == s)).map(|t| t.name.chars().take(8).collect::<String>()).unwrap_or_default();
        text(px, ox + r.0 + 2, oy + r.1 + 3, &on, [20, 20, 20, 255]);
        let r = self.rect("curtimelinetext");
        text(px, ox + r.0 + 2, oy + r.1 + 3, &format!("{:.1}-{:.1}s", self.t0, self.t1), [20, 20, 20, 255]);
        // Memory dots that hold a time.
        for k in 0..8 {
            if self.mem[k].is_some() {
                let r = self.rect(&format!("memory dot {k}"));
                fill(px, (r.0 + 6, r.1 + 2, r.2 - 6, r.3 - 2), [250, 210, 60, 255]);
            }
        }
    }

    pub fn press(&mut self, x: i32, y: i32, tracks: &[Track], selected: Option<usize>, dur: f64, alt: bool) -> TrAction {
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
        if inside(self.rect("ok")) {
            return TrAction::Close;
        }
        let span = self.t1 - self.t0;
        if inside(self.rect("zoom in")) {
            let c = (self.t0 + self.t1) * 0.5;
            (self.t0, self.t1) = ((c - span * 0.25).max(0.0), c + span * 0.25);
            return TrAction::Redraw;
        }
        if inside(self.rect("zoom out")) {
            let c = (self.t0 + self.t1) * 0.5;
            (self.t0, self.t1) = ((c - span).max(0.0), c + span);
            return TrAction::Redraw;
        }
        if inside(self.rect("fit in view")) {
            let end = tracks.iter().flat_map(|t| t.keys.iter().copied()).fold(dur, f64::max);
            (self.t0, self.t1) = (0.0, end.max(1.0));
            return TrAction::Redraw;
        }
        if inside(self.rect("pan")) {
            self.pan = Some(x);
            return TrAction::None;
        }
        if inside(self.rect("scroll up")) {
            self.top = self.top.saturating_sub(1);
            return TrAction::Redraw;
        }
        let sb = self.rect("scroll bar");
        if inside(sb) && tracks.len() > 1 {
            // Scroll bar / knob: jump to that fraction of the rows.
            self.top = (((y - sb.1) as f64 / (sb.3 - sb.1).max(1) as f64) * tracks.len() as f64) as usize;
            self.top = self.top.min(tracks.len() - 1);
            return TrAction::Redraw;
        }
        if inside(self.rect("scroll down")) {
            self.top = (self.top + 1).min(tracks.len().saturating_sub(1));
            return TrAction::Redraw;
        }
        for k in 0..8 {
            if inside(self.rect(&format!("memory dot {k}"))) {
                // Option-click (or an empty dot) stores the current scrubber position.
                return match (self.mem[k], alt) {
                    (Some(t), false) => TrAction::Time(t),
                    _ => {
                        self.mem[k] = Some(f64::NAN);
                        TrAction::Redraw
                    }
                };
            }
        }
        for k in 0..8 {
            if inside(self.rect(&format!("velocity preset{k}"))) {
                return selected.map_or(TrAction::None, |s| TrAction::Ease(s, k));
            }
        }
        for k in 1..=8 {
            if inside(self.rect(&format!("drawer {k}"))) {
                self.drawer = if self.drawer == k { 0 } else { k };
                return TrAction::Redraw;
            }
        }
        for k in 0..7 {
            if inside(self.rect(&format!("time dot {k}"))) {
                // Time-scale presets: 1, 2, 5, 10, 30, 60 seconds visible, or the whole animation.
                let spans = [1.0, 2.0, 5.0, 10.0, 30.0, 60.0];
                let s = spans.get(k).copied().unwrap_or(dur.max(1.0));
                self.t1 = self.t0 + s;
                return TrAction::Redraw;
            }
        }
        if inside(self.rect("render preview")) {
            return TrAction::Preview(false);
        }
        if inside(self.rect("render selection")) {
            return TrAction::Preview(true);
        }
        let ts = self.rect("timescale bar");
        // Timescale arrows (nested at the ends of the timescale bar): shift the visible range.
        if inside((ts.0 - 20, ts.1, ts.0, ts.3)) {
            let d = span * 0.25;
            let d = d.min(self.t0);
            (self.t0, self.t1) = (self.t0 - d, self.t1 - d);
            return TrAction::Redraw;
        }
        if inside((ts.2, ts.1, ts.2 + 20, ts.3)) {
            (self.t0, self.t1) = (self.t0 + span * 0.25, self.t1 + span * 0.25);
            return TrAction::Redraw;
        }
        if inside(self.rect("scale indicator")) {
            // Scale indicator: cycle 1 s, 5 s, 10 s, 30 s and the whole animation.
            let spans = [1.0, 5.0, 10.0, 30.0, dur.max(1.0)];
            let k = spans.iter().position(|s| (s - span).abs() < 1e-6).map_or(0, |k| (k + 1) % spans.len());
            self.t1 = self.t0 + spans[k];
            return TrAction::Redraw;
        }
        // Drawer arrows step the scrubber one frame.
        if inside(self.rect("drawer arrow left")) {
            return TrAction::Step(-1);
        }
        if inside(self.rect("drawer arrow right")) {
            return TrAction::Step(1);
        }
        if inside(self.rect("drawer scrubber bar")) {
            let r = self.rect("drawer scrubber bar");
            return TrAction::Time((x - r.0) as f64 / (r.2 - r.0).max(1) as f64 * dur);
        }
        if inside(self.rect("smpte")) {
            return TrAction::SetupTime;
        }
        if inside(ts) {
            return TrAction::Time(self.t_of(x).max(0.0));
        }
        let a = self.line_area();
        if inside(a) {
            let r = self.top + ((y - a.1) / ROW) as usize;
            let Some(tr) = tracks.get(r) else { return TrAction::None };
            if x >= a.0 + NAME_W {
                if let Some(k) = tr.keys.iter().position(|&t| (self.x_of(t) - x).abs() <= 3) {
                    self.drag = Some((tr.obj, k));
                    return TrAction::Select(tr.obj, tr.keys[k]);
                }
                return TrAction::Select(tr.obj, self.t_of(x).max(0.0));
            }
            return TrAction::Select(tr.obj, f64::NAN);
        }
        TrAction::None
    }

    /// The scrubber stored by a memory dot press (`press` can't see the current time).
    pub fn store_mem(&mut self, now: f64) {
        for m in self.mem.iter_mut() {
            if m.is_some_and(|t| t.is_nan()) {
                *m = Some(now);
            }
        }
    }

    pub fn motion(&mut self, x: i32) -> TrAction {
        if let Some(px) = self.pan {
            let dt = (px - x) as f64 / 470.0 * (self.t1 - self.t0);
            let dt = dt.max(-self.t0);
            self.t0 += dt;
            self.t1 += dt;
            self.pan = Some(x);
            return TrAction::Redraw;
        }
        if let Some((obj, k)) = self.drag {
            return TrAction::MoveKey(obj, k, self.t_of(x).max(0.0));
        }
        TrAction::None
    }

    pub fn release(&mut self) {
        self.drag = None;
        self.pan = None;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn presets_run_from_0_to_1() {
        for k in 0..8 {
            assert!(super::ease(k, 0.0).abs() < 1e-9 && (super::ease(k, 1.0) - 1.0).abs() < 1e-9, "preset {k}");
        }
    }
}
