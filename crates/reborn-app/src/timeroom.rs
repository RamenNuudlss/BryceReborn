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
    /// A transport button: "start", "prev", "stop", "play", "next", "end".
    Transport(&'static str),
    /// The preview's zoom changed: redraw it.
    PreviewView,
    /// Open Animation Setup (current time and duration).
    SetupTime,
}

/// One row of the time line: object index, name, key times.
pub struct Track {
    pub obj: usize,
    pub name: String,
    pub keys: Vec<f64>,
    pub ease: usize,
    /// The camera's row (its markers are "timemarker red"; objects' are green).
    pub camera: bool,
    /// Keys read from the file only: shown, not draggable (indices are not session keys).
    pub fixed: bool,
    /// Has linked children folded under it: the row shows "bar label arrow closed".
    pub children: bool,
    /// Property sub-rows shown when the row is opened: (name, key times).
    pub props: Vec<(String, Vec<f64>)>,
}

/// The preview's view as a memory dot keeps it.
#[derive(Clone, Debug)]
pub struct Kept {
    zoom: f32,
    pan: (f32, f32),
    orbit: (f32, f32),
    fit: bool,
}

pub struct TimeRoom {
    background: Image,
    /// The original's rows, ruler, keys and curve (`lab`); None with REBORN_TR_ROWS_OLD.
    pub lab: Option<Box<crate::lab::Lab>>,
    pub ui: UiFile,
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
    /// REBORN_TR_OLD: the earlier stand-in look (dark panels, bitmap text, 16 px rows).
    old: bool,
    /// Animation length (the property curve's scales run 0 to this).
    dur: f64,
    /// Objects whose property rows are open, and the selected property row (object, index).
    open: Vec<usize>,
    pub prop_sel: Option<(usize, usize)>,
    /// The element lit by the cursor: its prelite image and where it goes.
    lit: Option<(String, i32, i32)>,
    /// The button held down: its "hilite" image and where it goes.
    held: Option<(String, i32, i32)>,
    /// The preview's zoom (the buttons beside it zoom the preview 1.5x about its centre:
    /// real/amb6, the blue box 19 -> 29 px and the grid's top 31 -> 47 px from the horizon).
    pub pzoom: f32,
    /// How far the preview has been panned, in preview pixels (right, down).
    pub ppan: (f32, f32),
    /// The "pan" button held: where it was pressed, where the cursor is, and the last tick.
    phold: Option<((i32, i32), (i32, i32), std::time::Instant)>,
    /// "render preview" pressed: the preview shows the camera's own view.
    pub pcam: bool,
    /// Dragging in the preview orbits it: the drag so far, preview pixels right and down.
    pub porbit: (f32, f32),
    /// "fit in view" pressed: the preview shows Bryce's fitted view (main.rs `tr_wire`).
    pub pfit: bool,
    odrag: Option<((i32, i32), (f32, f32))>,
    /// The preview moved under "pan" or a drag and the button is still down: real draws it in
    /// draft (real/pk s20 against s21, pj s18 and s19).
    pub pdraft: bool,
}

/// The control points of the eight velocity presets as real draws them in their 28 x 20 buttons
/// (real/amb1 s4: cyan points on x 1..26, y 18 (0) .. 1 (1), joined by a smooth blue curve).
/// Measured from the capture; the curve between points is taken to be Catmull-Rom (it leaves
/// the oscillating preset's peaks flat, as real draws them).
const PRESETS: [&[(f64, f64)]; 8] = [
    &[(1.0, 18.0), (26.0, 1.0)],
    &[(1.0, 18.0), (5.0, 12.0), (9.0, 18.0), (19.0, 2.0), (22.0, 8.0), (25.0, 2.0), (26.0, 1.0)],
    &[(1.0, 18.0), (4.0, 16.0), (7.0, 13.0), (10.0, 12.0), (15.0, 8.0), (17.0, 5.0), (21.0, 4.0), (24.0, 1.0), (26.0, 1.0)],
    &[(1.0, 18.0), (5.0, 1.0), (9.0, 18.0), (14.0, 1.0), (18.0, 18.0), (23.0, 1.0), (26.0, 18.0)],
    &[(1.0, 18.0), (5.0, 17.0), (14.0, 1.0), (24.0, 17.0), (25.0, 18.0), (26.0, 18.0)],
    &[(1.0, 18.0), (13.0, 5.0), (19.0, 1.0), (26.0, 1.0)],
    &[(1.0, 18.0), (7.0, 18.0), (11.0, 17.0), (16.0, 13.0), (26.0, 1.0)],
    &[(1.0, 18.0), (7.0, 18.0), (22.0, 1.0), (26.0, 1.0)],
];

/// Points along preset `k`'s curve in its 0..1 x 0..1 space (Catmull-Rom, ends doubled, clamped).
fn preset_curve(k: usize) -> Vec<(f64, f64)> {
    let p: Vec<(f64, f64)> = PRESETS[k.min(7)].iter().map(|&(x, y)| ((x - 1.0) / 25.0, (18.0 - y) / 17.0)).collect();
    let mut out = Vec::new();
    for i in 0..p.len() - 1 {
        let (p0, p1, p2, p3) = (p[i.saturating_sub(1)], p[i], p[i + 1], p[(i + 2).min(p.len() - 1)]);
        for s in 0..32 {
            let t = s as f64 / 32.0;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f64, b: f64, c: f64, d: f64| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3);
            // Kept inside the box: real's flat runs (presets 6, 7) do not dip below 0.
            out.push((f(p0.0, p1.0, p2.0, p3.0), f(p0.1, p1.1, p2.1, p3.1).clamp(0.0, 1.0)));
        }
    }
    out.push(*p.last().unwrap());
    out
}

/// Velocity presets (velocity preset0..7): maps 0..1 of a key interval to the motion's 0..1,
/// along the preset's drawn curve. REBORN_TR_OLD: the earlier stand-in easing functions.
pub fn ease(k: usize, u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    if !reborn_core::envflag::flag("REBORN_TR_OLD") {
        let c = preset_curve(k);
        for w in c.windows(2) {
            let ((x0, y0), (x1, y1)) = (w[0], w[1]);
            if u <= x1.max(x0) && u >= x0.min(x1) {
                let f = if (x1 - x0).abs() < 1e-12 { 1.0 } else { (u - x0) / (x1 - x0) };
                return y0 + (y1 - y0) * f;
            }
        }
        return c.last().map_or(u, |p| p.1);
    }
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
            // The seam's picture has a name of its own ("bk middle"); it was left grey.
            if let (Some(e), Some(i)) = (ui.elements.iter().find(|e| e.name == n), ui.images.get(n).or_else(|| ui.images.get("bk middle"))) {
                reborn_core::ui::copy_art(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top);
            }
        }
        let old = reborn_core::envflag::flag("REBORN_TR_OLD");
        // Real opens at 100 px a second whatever the animation's length: the duck (20 s) shows
        // 0.0 to 4.4 labelled every 40 px over the 463 px marker container (real/amb1 s4).
        let t1 = if old { dur.max(1.0) } else { 4.63 };
        Some(TimeRoom { background: bg, lab: None, ui, t0: 0.0, t1, top: 0, drawer: 0, mem: [None; 8], drag: None, pan: None, preview: None, old, dur: dur.max(1e-3), open: Vec::new(), prop_sel: None, lit: None, held: None, pzoom: 1.0, ppan: (0.0, 0.0), phold: None, pcam: false, porbit: (0.0, 0.0), odrag: None, pdraft: false, pfit: false })
    }

    pub fn kept(&self) -> Kept {
        Kept { zoom: self.pzoom, pan: self.ppan, orbit: self.porbit, fit: self.pfit }
    }

    pub fn take_kept(&mut self, k: &Kept) {
        (self.pzoom, self.ppan, self.porbit, self.pfit, self.pcam) = (k.zoom, k.pan, k.orbit, k.fit, false);
    }

    fn draw_preview(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32) {
        let p = self.rect("preview screen area");
        let Some(im) = &self.preview else { return };
        for y in 0..(p.3 - p.1) {
            for xx in 0..(p.2 - p.0) {
                let s = im.px[(y as usize * im.h / (p.3 - p.1) as usize) * im.w + xx as usize * im.w / (p.2 - p.0) as usize];
                let (dx, dy) = (ox + p.0 + xx, oy + p.1 + y);
                if dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h {
                    px[dy as usize * w + dx as usize] = s;
                }
            }
        }
    }

    /// The whole screen: black about the lab (the original takes its other windows away), the
    /// lab's own drawing and the button the pointer is on.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_lab(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, now: f64, fps: f64, frames: bool, menu: bool, ftext: crate::attrs::FText) {
        let Some(lab) = &self.lab else { return };
        px.fill([0, 0, 0, 255]);
        reborn_core::ui::copy_art(px, w, h, &self.background, ox, oy);
        self.draw_preview(px, w, h, ox, oy);
        lab.draw(&self.ui, px, w, h, ox, oy, now, fps, frames, menu, ftext);
        if let Some((n, x, y)) = self.held.as_ref().or(self.lit.as_ref()) {
            if let Some(i) = self.ui.images.get(n) {
                blit(px, w, h, i, ox + x, oy + y);
            }
        }
    }

    fn rect(&self, name: &str) -> (i32, i32, i32, i32) {
        self.ui.elements.iter().find(|e| e.name == name).map_or((0, 0, 0, 0), |e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    fn line_area(&self) -> (i32, i32, i32, i32) {
        self.rect("timeline area")
    }

    /// Left and right of the time span: the row template's "marker container" (119 + 463 in
    /// the 593 px "bar") inside the timeline area; the old look used a 110 px name column.
    fn span_x(&self) -> (i32, i32) {
        let a = self.line_area();
        if self.old {
            return (a.0 + NAME_W, a.2 - 4);
        }
        let m = self.rect("marker container");
        (a.0 + m.0, a.0 + m.2)
    }

    fn row_h(&self) -> i32 {
        if self.old {
            ROW
        } else {
            let b = self.rect("bar");
            (b.3 - b.1).max(1)
        }
    }

    fn x_of(&self, t: f64) -> i32 {
        let (x0, x1) = self.span_x();
        x0 + ((t - self.t0) / (self.t1 - self.t0).max(1e-9) * (x1 - x0) as f64).round() as i32
    }

    fn t_of(&self, x: i32) -> f64 {
        let (x0, x1) = self.span_x();
        self.t0 + (x - x0) as f64 / (x1 - x0).max(1) as f64 * (self.t1 - self.t0)
    }

    /// The rows as listed: each object, then its property rows when opened (new look only).
    fn flat(&self, tracks: &[Track]) -> Vec<(usize, Option<usize>)> {
        let mut v = Vec::new();
        for (i, t) in tracks.iter().enumerate() {
            v.push((i, None));
            if !self.old && self.open.contains(&t.obj) {
                v.extend((0..t.props.len()).map(|p| (i, Some(p))));
            }
        }
        v
    }

    fn rows(&self) -> usize {
        let a = self.line_area();
        ((a.3 - a.1) / self.row_h()).max(1) as usize
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, tracks: &[Track], selected: Option<usize>, now: f64, fps: f64, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ftext: crate::attrs::FText) {
        reborn_core::ui::copy_art(px, w, h, &self.background, ox, oy);
        if !self.old {
            self.draw_new(px, w, h, ox, oy, tracks, selected, now, fps, ftext);
            return;
        }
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

    /// The look measured on real/amb1 s4 (duck, nothing selected): the background art shows
    /// through the timeline; each object is a 20 px "bar" row (eye, arrow when it has linked children, name in
    /// "big bar font", "bar empty" groove, "bar green" from first to last key, a 2 px
    /// "timemarker" per key, red for the camera); white ruler ticks every 10 px (taller every
    /// 20 and 40) labelled every 40 px in "timescale font"; the scrubber a 2 px light line.
    #[allow(clippy::too_many_arguments)]
    fn draw_new(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, tracks: &[Track], selected: Option<usize>, now: f64, fps: f64, ftext: crate::attrs::FText) {
        let fill = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), c: [u8; 4]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    let d = &mut px[y as usize * w + x as usize];
                    let a = c[3] as u32;
                    for k in 0..3 {
                        d[k] = ((d[k] as u32 * (255 - a) + c[k] as u32 * a) / 255) as u8;
                    }
                }
            }
        };
        let img = |px: &mut [[u8; 4]], n: &str, x: i32, y: i32| {
            if let Some(i) = self.ui.images.get(n) {
                blit(px, w, h, i, ox + x, oy + y);
            }
        };
        let style = |n: &str| self.ui.styles.get(n).map(|st| (st.font.clone(), st.size, st.argb));
        const WHITE: [u8; 4] = [255, 255, 255, 255];
        let (sx0, sx1) = self.span_x();
        let pps = (sx1 - sx0) as f64 / (self.t1 - self.t0).max(1e-9);
        // Ruler: ticks 1 px right of a key's marker, every 10 px; 6 px tall every 40 (labelled
        // "0.0", "0.4", ... centred on it, digits on rows 272-279), 4 px every 20, else 2.
        let ts = self.rect("timescale bar");
        let step = 10.0 / pps;
        let ts_font = style("timescale font");
        let mut k = (self.t0 / step - 1e-6).ceil() as i64;
        let k0 = k;
        loop {
            let t = k as f64 * step;
            let x = sx0 + ((t - self.t0) * pps).round() as i32 + 1;
            if x > ts.0 + 478 || k > 100_000 {
                break;
            }
            // Counted from the line's first tick (15.4, 15.8, ... after playing to the end).
            let j = k - k0;
            let tall = if j % 4 == 0 { 6 } else if j % 2 == 0 { 4 } else { 2 };
            fill(px, (x, ts.3 - tall, x + 1, ts.3), WHITE);
            if j % 4 == 0 {
                if let Some((font, size, argb)) = &ts_font {
                    ftext(px, [ox + x - 20, oy + ts.1, ox + x + 21, oy + ts.3], &format!("{:.1}", t), font, *size, *argb, 0x80);
                }
            }
            k += 1;
        }
        // Rows.
        let a = self.line_area();
        let rh = self.row_h();
        let el = |n: &str| self.rect(n);
        let (eye, arrow, txt, back, color) = (el("bar show/hide"), el("bar arrow"), el("bar text"), el("bar back"), el("bar color"));
        let bar_font = style("big bar font");
        let small_font = style("small bar font");
        let flat = self.flat(tracks);
        for (r, &(ti, prop)) in flat.iter().skip(self.top).take(self.rows()).enumerate() {
            let tr = &tracks[ti];
            let y = a.1 + r as i32 * rh;
            let keys: &[f64] = match prop {
                None => &tr.keys,
                Some(p) => &tr.props[p].1,
            };
            match prop {
                None => {
                    img(px, "show", a.0 + eye.0, y + eye.1);
                    if tr.children {
                        img(px, "bar label arrow closed", a.0 + arrow.0, y + arrow.1);
                    }
                    if let Some((font, size, argb)) = &bar_font {
                        // Cap tops on row + 4, from x 37 (real "Mesh 1" 37-58, rows 296-304).
                        ftext(px, [ox + a.0 + txt.0, oy + y + 4, ox + a.0 + txt.2, oy + y + txt.3], &tr.name, font, *size, *argb, 0);
                    }
                }
                Some(p) => {
                    // Property rows (real/amb2 s2, s3): no eye, "small bar font" from x 42 with
                    // caps on row + 4; the selected one yellow.
                    if let Some((font, size, argb)) = &small_font {
                        // Tracks with a single key (no animation) are dark grey (72): real/amb3,
                        // Water Plane 1's rows.
                        let c = if self.prop_sel == Some((tr.obj, p)) { 0xffff_ff00 } else if tr.props[p].1.len() < 2 { 0xff48_4848 } else { *argb };
                        ftext(px, [ox + a.0 + txt.0 + 5, oy + y + 3, ox + a.0 + txt.2, oy + y + txt.3], &tr.props[p].0, font, *size, c, 0);
                    }
                }
            }
            img(px, "bar empty", a.0 + back.0, y + back.1);
            let (lo, hi) = (sx0, sx1);
            let cy = y + color.1;
            if let (Some(&f), Some(&l)) = (keys.first(), keys.last()) {
                let (x0, x1) = ((self.x_of(f) + 2).max(lo), self.x_of(l).min(hi));
                if let Some(b) = self.ui.images.get("bar green") {
                    for x in x0..x1 {
                        blit(px, w, h, b, ox + x, oy + cy);
                    }
                }
            }
            let marker = if tr.camera { "timemarker red" } else { "timemarker green" };
            for &k in keys {
                let x = self.x_of(k);
                if x >= lo && x + 2 <= hi {
                    img(px, marker, x, cy);
                }
            }
        }
        // Scroll bar, only when the rows overflow (real/amb2 s2).
        if flat.len() > self.rows() {
            let sb = self.rect("scroll bar");
            // The groove: "scroll bar top" / "middle" / "bottom" at the nested "scroll top",
            // "scroll middle" and "scroll bottom" rects, then the knob and the arrows.
            for (n, e) in [("scroll bar top", "scroll top"), ("scroll bar middle", "scroll middle"), ("scroll bar bottom", "scroll bottom"), ("scroll knob", "scroll knob"), ("scroll up", "scroll up"), ("scroll down", "scroll down")] {
                let r = self.rect(e);
                img(px, n, sb.0 + r.0, sb.1 + r.1);
            }
        }
        // Scrubber: 2 px, light (real lifts the background 179 -> 200 and 140 -> 174).
        let x = self.x_of(now);
        let sl = self.rect("scrubber line");
        if x >= sx0 && x < sx1 {
            fill(px, (x, a.1, x + 2, a.1 + (sl.3 - sl.1)), [255, 255, 255, 72]);
        }
        // Velocity presets: each button a 43 grey cell with its curve anti-aliased in blue (at
        // most (55, 89, 148) on the grey, so about half of (64, 128, 255)) and its control
        // points in cyan (0, 255, 242).
        for k in 0..8 {
            let r = self.rect(&format!("velocity preset{k}"));
            fill(px, r, [43, 43, 43, 255]);
            let mut cov = vec![0f32; ((r.2 - r.0) * (r.3 - r.1)).max(0) as usize];
            let (cw, chh) = (r.2 - r.0, r.3 - r.1);
            let c = preset_curve(k);
            for wnd in c.windows(2) {
                let (a, b) = (wnd[0], wnd[1]);
                let (ax, ay, bx, by) = (1.0 + a.0 * 25.0, 18.0 - a.1 * 17.0, 1.0 + b.0 * 25.0, 18.0 - b.1 * 17.0);
                let n = ((bx - ax).abs().max((by - ay).abs()) * 4.0).ceil().max(1.0) as i32;
                for s in 0..=n {
                    let t = s as f64 / n as f64;
                    let (x, y) = (ax + (bx - ax) * t, ay + (by - ay) * t);
                    let (xi, yi) = (x.round() as i32, y.round() as i32);
                    if xi >= 0 && yi >= 0 && xi < cw && yi < chh {
                        let d = ((x - xi as f64).abs().max((y - yi as f64).abs())) as f32;
                        let v = &mut cov[(yi * cw + xi) as usize];
                        *v = v.max(1.0 - d);
                    }
                }
            }
            for (i, &v) in cov.iter().enumerate() {
                if v > 0.0 {
                    let (x, y) = (i as i32 % cw, i as i32 / cw);
                    fill(px, (r.0 + x, r.1 + y, r.0 + x + 1, r.1 + y + 1), [64, 128, 255, (v * 128.0) as u8]);
                }
            }
            for &(x, y) in PRESETS[k] {
                fill(px, (r.0 + x as i32, r.1 + y as i32, r.0 + x as i32 + 1, r.1 + y as i32 + 1), [0, 255, 242, 255]);
            }
        }
        // Scale indicator and its arrow (at 15 px in for the opening 100 px a second; where it
        // sits at other scales is not measured).
        let si = self.rect("scale indicator");
        img(px, "scale indicator", si.0, si.1);
        let sa = self.rect("scale indicator arrow");
        img(px, "scale indicator arrow", si.0 + sa.0 + 15, si.1 + sa.1);
        // Velocity curve: the area is 43 grey; the curve is drawn once a property row is
        // selected (real/amb2 s3, Mesh 1 ▸ Rotation): purple axes on the left and bottom, a
        // 4-on-4-off dashed line (95 grey at half strength) across at each key's time on the
        // 0..length scale up the side, the preset's curve in anti-aliased blue from corner to
        // corner, and cyan corner marks.
        let c = self.rect("curve area");
        fill(px, c, [43, 43, 43, 255]);
        let sel_prop = self.prop_sel.and_then(|(o, p)| tracks.iter().find(|t| t.obj == o).and_then(|t| t.props.get(p).map(|pr| (t, pr))));
        if let Some((tr, (_, keys))) = sel_prop.filter(|_| !self.old) {
            let (x0, y0, x1, y1) = (c.0 + 2, c.3 - 2, c.2 - 2, c.1 + 1);
            for &k in keys {
                let y = y0 - ((k / self.dur).clamp(0.0, 1.0) * (y0 - y1) as f64).round() as i32;
                for x in x0..=x1 {
                    if (x - c.0) % 8 < 4 {
                        fill(px, (x, y, x + 1, y + 1), [95, 95, 95, 128]);
                    }
                }
            }
            fill(px, (x0, y1 + 3, x0 + 1, y0), [125, 110, 158, 255]);
            fill(px, (x0 + 1, y0, x1 - 2, y0 + 1), [125, 110, 158, 255]);
            let curve = preset_curve(tr.ease);
            for wnd in curve.windows(2) {
                let (a, b) = (wnd[0], wnd[1]);
                let (ax, ay) = (x0 as f64 + a.0 * (x1 - x0) as f64, y0 as f64 - a.1 * (y0 - y1) as f64);
                let (bx, by) = (x0 as f64 + b.0 * (x1 - x0) as f64, y0 as f64 - b.1 * (y0 - y1) as f64);
                let n = ((bx - ax).abs().max((by - ay).abs()) * 2.0).ceil().max(1.0) as i32;
                for s in 0..=n {
                    let t = s as f64 / n as f64;
                    let (x, y) = (ax + (bx - ax) * t, ay + (by - ay) * t);
                    fill(px, (x.round() as i32, y.round() as i32, x.round() as i32 + 1, y.round() as i32 + 1), [64, 128, 255, 100]);
                }
            }
            // Corner marks as real draws them (cyan 0, 208, 169).
            for (dx, dy) in [(-1, 1), (-1, 2), (0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)] {
                fill(px, (x0 + dx, y1 + dy, x0 + dx + 1, y1 + dy + 1), [0, 208, 169, 255]);
            }
            for (dx, dy) in [(-2, -2), (-2, -1), (-2, 0), (-1, -1), (-1, 0), (0, 0)] {
                fill(px, (x1 + dx, y0 + dy, x1 + dx + 1, y0 + dy + 1), [0, 208, 169, 255]);
            }
        } else if let Some(tr) = selected.and_then(|s| tracks.iter().find(|t| t.obj == s)).filter(|_| self.old) {
            let (cw, ch) = (c.2 - c.0, c.3 - c.1);
            for i in 0..cw {
                let v = ease(tr.ease, i as f64 / (cw - 1).max(1) as f64);
                let yy = c.3 - 1 - (v * (ch - 2) as f64) as i32;
                fill(px, (c.0 + i, yy, c.0 + i + 1, yy + 2), [120, 230, 120, 255]);
            }
        }
        // Curve scales: 25 ticks over 28..276 along the top (4 px every other, else 2; rows
        // 84-87) labelled every 4th, 17 down the right over 89..228 (5 / 3 px from x 278)
        // labelled every 4th, all "0.0" in "curve scale font" (real, nothing selected).
        let cs = style("curve scale font");
        let top = self.rect("curve scale area top");
        let right = self.rect("curve scale area right");
        for k in 0..=24 {
            let x = c.0 + 2 + (k as f64 * 248.0 / 24.0).round() as i32;
            let tall = if k % 2 == 0 { 4 } else { 2 };
            fill(px, (x, c.1 - tall, x + 1, c.1), WHITE);
            if k % 4 == 0 {
                if let Some((font, size, argb)) = &cs {
                    let v = if sel_prop.is_some() { format!("{:.1}", self.dur * (k / 4) as f64 / 6.0) } else { "0.0".into() };
                    ftext(px, [ox + x - 20, oy + top.1, ox + x + 21, oy + top.3], &v, font, *size, *argb, 0x80);
                }
            }
        }
        for k in 0..=16 {
            let y = c.1 + 1 + (k as f64 * 139.0 / 16.0).round() as i32;
            let long = if k % 2 == 0 { 5 } else { 3 };
            fill(px, (right.0, y, right.0 + long, y + 1), WHITE);
            if k % 4 == 0 {
                if let Some((font, size, argb)) = &cs {
                    let v = if sel_prop.is_some() { format!("{:.1}", self.dur * (4 - k / 4) as f64 / 4.0) } else { "0.0".into() };
                    ftext(px, [ox + right.0 + 7, oy + y - 3, ox + right.2, oy + y + 10], &v, font, *size, *argb, 0);
                }
            }
        }
        // Preview.
        let p = self.rect("preview screen area");
        if let Some(im) = &self.preview {
            for y in 0..(p.3 - p.1) {
                for xx in 0..(p.2 - p.0) {
                    let s = im.px[(y as usize * im.h / (p.3 - p.1) as usize) * im.w + xx as usize * im.w / (p.2 - p.0) as usize];
                    let (dx, dy) = (ox + p.0 + xx, oy + p.1 + y);
                    if dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h {
                        px[dy as usize * w + dx as usize] = s;
                    }
                }
            }
        }
        // Read-outs in "timescale font", white: the time code (real "00:00:00.00", digits on
        // rows 240-246 from x 127); the current object's name; the time line text stays empty.
        if let Some((font, size, argb)) = &ts_font {
            let secs = now.max(0.0);
            let tc = format!("{:02}:{:02}:{:02}.{:02}", (secs / 3600.0) as u32, (secs / 60.0) as u32 % 60, secs as u32 % 60, ((secs.fract()) * fps).round() as u32);
            let r = self.rect("smpte");
            ftext(px, [ox + r.0 + 1, oy + r.1, ox + r.2, oy + r.3], &tc, font, *size, *argb, 0);
            // With a property row selected: its name on the left, the object's on the right
            // (real/amb2 s3 "Rotation", "Mesh 1"); empty otherwise, even with an object selected (s2).
            if let Some((tr, (pn, _))) = sel_prop {
                let r = self.rect("curtimelinetext");
                ftext(px, [ox + r.0 + 1, oy + r.1, ox + r.2, oy + r.3], pn, font, *size, *argb, 0);
                let r = self.rect("curobjecttext");
                ftext(px, [ox + r.0 + 1, oy + r.1, ox + r.2, oy + r.3], &tr.name, font, *size, *argb, 0);
            }
        }
        if let Some((n, x, y)) = self.held.as_ref().or(self.lit.as_ref()) {
            img(px, n, *x, *y);
        }
        for k in 0..8 {
            if self.mem[k].is_some() {
                img(px, "memory dot full", self.rect(&format!("memory dot {k}")).0, self.rect(&format!("memory dot {k}")).1);
            }
        }
    }

    pub fn press(&mut self, x: i32, y: i32, tracks: &[Track], selected: Option<usize>, dur: f64, alt: bool) -> TrAction {
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
        if !self.old {
            // Buttons by their placed (nested) rectangles: real/amb6. The four beside the preview
            // act on the preview; "drawer 1".."drawer 8" under it are the transport.
            let placed = self.ui.tree(W, H);
            // The smallest element under the press: "top controls" spans the transport row and is
            // drawn after it.
            let hit = placed.iter().filter(|p| p.rect.contains(x, y) && self.ui.elements[p.elem].kind & 1 != 0).min_by_key(|p| p.rect.width() * p.rect.height()).map(|p| (self.ui.elements[p.elem].name.clone(), p.rect.left, p.rect.top));
            if let Some((name, ex, ey)) = hit {
                let e = self.ui.elements.iter().find(|e| e.name == name);
                let hl = match e.and_then(|e| e.states.get(1)) {
                    Some(n) if n.ends_with("hilite") => Some(n.clone()),
                    _ if name.starts_with("memory dot ") => Some("memory dot hilite".to_string()),
                    _ => None,
                };
                let act = match name.as_str() {
                    "ok" => Some(TrAction::Close),
                    "zoom in" => {
                        self.pzoom *= 1.5;
                        Some(TrAction::PreviewView)
                    }
                    "zoom out" => {
                        self.pzoom /= 1.5;
                        Some(TrAction::PreviewView)
                    }
                    // "fit in view" (Bryce 0x460c60, run from 0x459b22 only while the preview shows
                    // the lab's own camera, not the scene camera): the lab camera goes back to its
                    // default place and turns to face the middle of the scene; its zoom and pan
                    // reset. See main.rs `tr_wire`. REBORN_TR_OLDFIT: only the zoom resets.
                    "fit in view" if reborn_core::envflag::flag("REBORN_TR_OLDFIT") => {
                        self.pzoom = 1.0;
                        Some(TrAction::PreviewView)
                    }
                    "fit in view" => {
                        if !self.pcam {
                            (self.pfit, self.pzoom, self.ppan, self.porbit) = (true, 1.0, (0.0, 0.0), (0.0, 0.0));
                        }
                        Some(TrAction::PreviewView)
                    }
                    // Held, "pan" pans the preview at a rate: as many preview pixels a second as
                    // the cursor is from where it was pressed, the way it points (real/pi: held
                    // at (645, 470) with the cursor 10 px below, the horizon moves down 17.5 px
                    // every 1.75 s; 20 px below, 35 px). See `tick`. REBORN_TR_NOPAN: the old
                    // time-scale pan.
                    "pan" if !reborn_core::envflag::flag("REBORN_TR_NOPAN") => {
                        self.phold = Some(((x, y), (x, y), std::time::Instant::now()));
                        Some(TrAction::None)
                    }
                    // "render preview" turns the preview to the camera's own view, still as
                    // wireframe (real/pa: one press, no render). REBORN_TR_RENDERBTN: it renders.
                    // A drag in the preview orbits it (real/pj); see main.rs `tr_wire`.
                    // REBORN_TR_NOORBIT: it does nothing.
                    "preview screen area" if !reborn_core::envflag::flag("REBORN_TR_NOORBIT") => {
                        self.odrag = Some(((x, y), self.porbit));
                        Some(TrAction::None)
                    }
                    "render preview" if !reborn_core::envflag::flag("REBORN_TR_RENDERBTN") => {
                        // A second press goes back to the view before (real/pk s25, s27).
                        self.pcam = !self.pcam;
                        Some(TrAction::PreviewView)
                    }
                    // Transport, left to right under the preview: the end dots (1, 8) are not
                    // identified; then to start, frame back, stop, play, frame on, to end.
                    "drawer 2" => Some(TrAction::Transport("start")),
                    "drawer 3" => Some(TrAction::Transport("prev")),
                    "drawer 4" => Some(TrAction::Transport("stop")),
                    "drawer 5" => Some(TrAction::Transport("play")),
                    "drawer 6" => Some(TrAction::Transport("next")),
                    "drawer 7" => Some(TrAction::Transport("end")),
                    // Real duck capture (amb7): drawer 1 opens Animation Setup; drawer 8 changes nothing.
                    "drawer 1" if !reborn_core::envflag::flag("REBORN_TR_NOSETUP") => Some(TrAction::SetupTime),
                    "drawer 1" | "drawer 8" => Some(TrAction::Redraw),
                    _ => None,
                };
                // The lab sees to its transport itself.
                let act = act.filter(|_| self.lab.is_none() || !name.starts_with("drawer "));
                if let Some(h) = hl.filter(|h| self.ui.images.contains_key(h)) {
                    self.held = Some((h, ex, ey));
                }
                if let Some(a) = act {
                    return a;
                }
            }
        }
        if self.lab.is_some() {
            return TrAction::None;
        }
        if self.old && inside(self.rect("ok")) {
            return TrAction::Close;
        }
        let span = self.t1 - self.t0;
        if self.old && inside(self.rect("zoom in")) {
            let c = (self.t0 + self.t1) * 0.5;
            (self.t0, self.t1) = ((c - span * 0.25).max(0.0), c + span * 0.25);
            return TrAction::Redraw;
        }
        if self.old && inside(self.rect("zoom out")) {
            let c = (self.t0 + self.t1) * 0.5;
            (self.t0, self.t1) = ((c - span).max(0.0), c + span);
            return TrAction::Redraw;
        }
        if self.old && inside(self.rect("fit in view")) {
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
        let nrows = self.flat(tracks).len();
        if !self.old && inside(sb) && nrows > self.rows() {
            // Arrows and bar are nested in the scroll bar.
            let (u, d) = (self.rect("scroll up"), self.rect("scroll down"));
            let max_top = nrows - self.rows();
            if y < sb.1 + u.3 {
                self.top = self.top.saturating_sub(1);
            } else if y >= sb.1 + d.1 {
                self.top = (self.top + 1).min(max_top);
            } else {
                self.top = ((((y - sb.1 - u.3) as f64 / (d.1 - u.3).max(1) as f64) * (max_top + 1) as f64) as usize).min(max_top);
            }
            return TrAction::Redraw;
        }
        if self.old && inside(sb) && tracks.len() > 1 {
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
            if self.old && inside(self.rect(&format!("drawer {k}"))) {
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
            let r = self.top + ((y - a.1) / self.row_h()) as usize;
            let flat = self.flat(tracks);
            let Some(&(ti, prop)) = flat.get(r) else { return TrAction::None };
            let tr = &tracks[ti];
            if !self.old && x < self.span_x().0 {
                // The name opens or closes the property rows (real/amb2 s2); a property row's
                // name selects it (s3).
                match prop {
                    None => {
                        if let Some(k) = self.open.iter().position(|&o| o == tr.obj) {
                            self.open.remove(k);
                            if self.prop_sel.is_some_and(|(o, _)| o == tr.obj) {
                                self.prop_sel = None;
                            }
                        } else if !tr.props.is_empty() {
                            self.open.push(tr.obj);
                        }
                    }
                    Some(p) => self.prop_sel = Some((tr.obj, p)),
                }
                return TrAction::Select(tr.obj, f64::NAN);
            }
            if x >= self.span_x().0 {
                if let Some(k) = tr.keys.iter().position(|&t| (self.x_of(t) - x).abs() <= 3).filter(|_| !tr.fixed) {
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

    /// The cursor moved to (x, y): light the button under it with its "prelite" state, as real
    /// does for the zoom buttons and memory dots (real/amb4: no help text in the lab). Memory
    /// dots 1-7 list no states of their own and share "memory dot prelite". Returns whether the
    /// look changed. REBORN_TR_OLD: no hover.
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        if self.old {
            return false;
        }
        let placed = self.ui.tree(W, H);
        let lit = placed.iter().rev().find_map(|p| {
            let e = &self.ui.elements[p.elem];
            if !p.rect.contains(x, y) {
                return None;
            }
            let img = match e.states.first() {
                Some(n) if n.ends_with("prelite") => n.clone(),
                _ if e.name.starts_with("memory dot ") => "memory dot prelite".to_string(),
                _ => return None,
            };
            self.ui.images.contains_key(&img).then(|| (img, p.rect.left, p.rect.top))
        });
        let changed = lit != self.lit;
        self.lit = lit;
        changed
    }

    /// Keep the scrubber on the time line while playing: past the right end, the line moves so
    /// it ends at the scrubber, its start on a tenth of a second (real/amb6: after playing duck
    /// to 20.0 s the line reads 15.4 ... 19.8).
    pub fn follow(&mut self, now: f64) {
        if self.old {
            return;
        }
        let span = self.t1 - self.t0;
        if now > self.t1 || now < self.t0 {
            self.t0 = (((now - span) * 10.0).floor() / 10.0).max(0.0);
            self.t1 = self.t0 + span;
        }
    }

    /// The cursor while "pan" is held, or while dragging in the preview. Returns whether the
    /// preview's view changed.
    pub fn hold_motion(&mut self, x: i32, y: i32) -> bool {
        if let Some((_, c, _)) = &mut self.phold {
            *c = (x, y);
        }
        if let Some(((px, py), o)) = self.odrag {
            let n = (o.0 + (x - px) as f32, o.1 + (y - py) as f32);
            let moved = n != self.porbit;
            self.porbit = n;
            self.pdraft |= moved;
            return moved;
        }
        false
    }

    pub fn panning(&self) -> bool {
        self.phold.is_some()
    }

    /// While "pan" is held: move the preview by the cursor's offset from the press, per second
    /// since the last tick. Returns whether it moved.
    pub fn tick(&mut self) -> bool {
        let Some((_, _, t)) = &mut self.phold else { return false };
        let now = std::time::Instant::now();
        let dt = now.duration_since(*t).as_secs_f32();
        *t = now;
        self.advance(dt)
    }

    /// `tick` for `dt` seconds.
    pub fn advance(&mut self, dt: f32) -> bool {
        let Some((p, c, _)) = self.phold else { return false };
        let (dx, dy) = ((c.0 - p.0) as f32, (c.1 - p.1) as f32);
        if dx == 0.0 && dy == 0.0 {
            return false;
        }
        self.ppan.0 += dx * dt;
        self.ppan.1 += dy * dt;
        self.pdraft = true;
        true
    }

    /// Let go: returns whether the preview was in draft (and so needs drawing in full).
    pub fn release_preview(&mut self) -> bool {
        std::mem::take(&mut self.pdraft)
    }

    pub fn release(&mut self) {
        self.phold = None;
        self.odrag = None;
        self.held = None;
        self.drag = None;
        self.pan = None;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn presets_start_at_0() {
        for k in 0..8 {
            assert!(super::ease(k, 0.0).abs() < 1e-9, "preset {k}");
        }
        // The linear preset is the identity; the oscillating one ends back at 0.
        assert!((super::ease(0, 0.5) - 0.5).abs() < 1e-6);
        assert!(super::ease(3, 1.0).abs() < 1e-9);
    }
}
