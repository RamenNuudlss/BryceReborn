//! Numeric colour dialog (colorpicker.dat): three bars in RGB, HSV, HLS or CMY with typed values
//! (0-255 per component), a colour box, OK and Cancel. Opened by double-clicking a colour dot in
//! the Materials Lab. Art and layout come from the user's own install at runtime.

use crate::numbox::{self, Did, DlgKey, EditBox, EditKey, Place, Rule};
use reborn_core::glam::Vec3;
use reborn_core::picture::Image;
use reborn_core::ui::{blit, UiFile};

thread_local! {
    /// The pointer's place on the screen, for the colour box's eyedropper.
    pub static POINTER: std::cell::Cell<(i32, i32)> = const { std::cell::Cell::new((0, 0)) };
    /// Alt held: a press on a bar or the colour box would open this very dialog, so it does
    /// nothing (0x403980; real/cp14).
    pub static ALT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn old() -> bool {
    reborn_core::envflag::flag("REBORN_COLORDLG_OLD")
}

pub const MODES: [&str; 4] = ["rgb button", "hsv button", "hls button", "cmy button"];

pub enum ColorResult {
    None,
    Redraw,
    Ok(Vec3),
    Cancel,
}

pub struct ColorDialog {
    ui: UiFile,
    /// OK or Cancel, while the button is held.
    held: Option<crate::form::Held>,
    background: Image,
    pub w: i32,
    pub h: i32,
    pub mode: usize,
    /// The colour, RGB 0..1.
    pub c: Vec3,
    /// The three numbers of the current model, 0..255, as the original keeps them (+0xa0): HSV in
    /// the order H, V, S, though its labels read H, S, V (0x402466; real/cp11 s6).
    v: [i32; 3],
    /// Where the pointer was when a bar was pressed: a press alone moves nothing (real/cp11 s8,
    /// cp12 s8), only a pointer that moves while held does (s9).
    from: Option<i32>,
    /// The spectrum the colour box opens under itself while pressed (0x403580; real/cp13 s6).
    strip: Option<std::sync::Arc<Image>>,
    drag: Option<usize>,
    editing: Option<(usize, EditBox)>,
    /// The button is down in the edited box.
    marking: bool,
    last_press: Option<(std::time::Instant, usize)>,
    /// A model's button was pressed: only then one is lit (real/bg3 s3: none as it opens).
    lit: bool,
    /// The colour it opened with: the left half of the colour box keeps it (0x402fc6; real/cp11
    /// s9, lf3 s18, s26).
    first: Vec3,
    /// The colour the box had when the eyedropper left it.
    pick: Option<Vec3>,
    /// The screen as last drawn with the dialog on it, and its width.
    screen: std::cell::RefCell<(Vec<[u8; 4]>, usize)>,
}

/// A component as the original hands it to its conversions.
fn unit(n: i32) -> f64 {
    (n as f64 * 0.003_921_568_627_450_98) as f32 as f64
}

fn byte(v: f64) -> i32 {
    ((v as f32) as f64 * 255.0) as i32
}

/// The numbers of a model to RGB (0x402430). HSV is given its second number as the value and its
/// third as the saturation; without saturation any hue but 0 gives black (0x5cc04d).
fn to_rgb(mode: usize, v: [i32; 3]) -> [i32; 3] {
    match mode {
        1 => hsv(v[0], unit(v[2]), unit(v[1])),
        2 => {
            let c = hls_rgb(Vec3::new(unit(v[0]) as f32, unit(v[1]) as f32, unit(v[2]) as f32));
            [byte(c.x as f64), byte(c.y as f64), byte(c.z as f64)]
        }
        3 => v.map(|n| 255 - n),
        _ => v,
    }
}

/// 0x5cc010, its hue out of 255.
fn hsv(h: i32, s: f64, v: f64) -> [i32; 3] {
    let deg = (((h * 360) as f64) * 0.003_921_568_627_450_98) as f32 as f64;
    if s == 0.0 {
        return if h == 0 { [byte(v); 3] } else { [0; 3] };
    }
    let h6 = if deg == 360.0 { 0.0 } else { deg / 60.0 };
    let k = h6 as i32;
    let f = h6 - k as f64;
    let (p, q, t) = ((1.0 - s) * v, (1.0 - s * f) * v, (1.0 - (1.0 - f) * s) * v);
    let c = match k {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    };
    c.map(byte)
}

/// RGB to the numbers of a model (0x402220).
fn from_rgb(mode: usize, c: [i32; 3]) -> [i32; 3] {
    let u = Vec3::new(unit(c[0]) as f32, unit(c[1]) as f32, unit(c[2]) as f32);
    match mode {
        1 => {
            let h = rgb_hsv(u);
            [((h.x * 360.0) as f64 * 0.708_333_333_333_333_4) as i32, byte(h.z as f64), byte(h.y as f64)]
        }
        2 => {
            let h = rgb_hls(u);
            [byte(h.x as f64), byte(h.y as f64), byte(h.z as f64)]
        }
        3 => c.map(|n| 255 - n),
        _ => c,
    }
}

fn to8(c: Vec3) -> [i32; 3] {
    [(c.x * 255.0 + 1e-3) as i32, (c.y * 255.0 + 1e-3) as i32, (c.z * 255.0 + 1e-3) as i32]
}

/// REBORN_COLORDLG_FREE: the models without the original's whole numbers and its HSV order, a
/// press on a bar moving it at once, a pressed model's button lit and no spectrum, as before.
fn free() -> bool {
    old() || reborn_core::envflag::flag("REBORN_COLORDLG_FREE")
}

/// RGB -> HSV, all 0..1.
pub fn rgb_hsv(c: Vec3) -> Vec3 {
    let (mx, mn) = (c.max_element(), c.min_element());
    let d = mx - mn;
    let h = hue(c, mx, d);
    Vec3::new(h, if mx > 0.0 { d / mx } else { 0.0 }, mx)
}

fn hue(c: Vec3, mx: f32, d: f32) -> f32 {
    if d <= 0.0 {
        return 0.0;
    }
    let h = if mx == c.x {
        ((c.y - c.z) / d).rem_euclid(6.0)
    } else if mx == c.y {
        (c.z - c.x) / d + 2.0
    } else {
        (c.x - c.y) / d + 4.0
    };
    h / 6.0
}

fn from_hue(h: f32, c: f32, m: f32) -> Vec3 {
    let h6 = (h.rem_euclid(1.0)) * 6.0;
    let x = c * (1.0 - (h6 % 2.0 - 1.0).abs());
    let (r, g, b) = match h6 as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Vec3::new(r + m, g + m, b + m)
}

pub fn hsv_rgb(v: Vec3) -> Vec3 {
    let c = v.z * v.y;
    from_hue(v.x, c, v.z - c)
}

/// RGB -> HLS (hue, lightness, saturation), all 0..1.
pub fn rgb_hls(c: Vec3) -> Vec3 {
    let (mx, mn) = (c.max_element(), c.min_element());
    let d = mx - mn;
    let l = (mx + mn) * 0.5;
    let s = if d <= 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-6) };
    Vec3::new(hue(c, mx, d), l, s.min(1.0))
}

pub fn hls_rgb(v: Vec3) -> Vec3 {
    let c = (1.0 - (2.0 * v.y - 1.0).abs()) * v.z;
    from_hue(v.x, c, v.y - c * 0.5)
}

impl ColorDialog {
    pub fn open(bryce: &std::path::Path, c: Vec3) -> Option<ColorDialog> {
        let ui = UiFile::load(&bryce.join("Data").join("colorpicker.dat")).ok()?;
        let bg_el = ui.elements.iter().find(|e| e.name == "color picker background")?;
        let (w, h) = (bg_el.rect.right.max(1), bg_el.rect.bottom.max(1) + old() as i32);
        let mut bg = Image { w: w as usize, h: h as usize, px: vec![[200, 200, 200, 255]; (w * h) as usize] };
        if let Some(i) = ui.images.get("color picker background") {
            reborn_core::ui::copy_art(&mut bg.px, bg.w, bg.h, i, 0, 0);
        }
        for (b, face) in [("ok", "ok normal"), ("cancel", "cancel normal")] {
            if let (Some(e), Some(i)) = (ui.elements.iter().find(|e| e.name == b), ui.images.get(face)) {
                blit(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top);
            }
        }
        let c = c.clamp(Vec3::ZERO, Vec3::ONE);
        let strip = ui.images.get("color picker image").cloned();
        Some(ColorDialog { ui, held: None, background: bg, w, h, mode: 0, v: to8(c), from: None, strip, c, drag: None, editing: None, marking: false, last_press: None, lit: old(), pick: None, first: c, screen: Default::default() })
    }

    fn rect(&self, name: &str) -> (i32, i32, i32, i32) {
        self.ui.elements.iter().find(|e| e.name == name).map_or((0, 0, 0, 0), |e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    /// The three components in the current mode, 0..1.
    pub fn comps(&self) -> Vec3 {
        match self.mode {
            1 => rgb_hsv(self.c),
            2 => rgb_hls(self.c),
            3 => Vec3::ONE - self.c,
            _ => self.c,
        }
    }

    pub fn set_comps(&mut self, v: Vec3) {
        let v = v.clamp(Vec3::ZERO, Vec3::ONE);
        self.c = match self.mode {
            1 => hsv_rgb(v),
            2 => hls_rgb(v),
            3 => Vec3::ONE - v,
            _ => v,
        }
        .clamp(Vec3::ZERO, Vec3::ONE);
    }

    /// The colours bar `k` runs through, each with its place on it (0x401820): the other two
    /// numbers held, but the hue's always the plain rainbow, the second one's from black and the
    /// third one's from the grey of the second to full saturation.
    fn stops(&self, k: usize) -> Vec<(f32, [i32; 3])> {
        let v = self.v;
        match (self.mode, k) {
            (1 | 2, 0) => [(0, [255, 0, 0]), (0x55, [255, 255, 0]), (0xaa, [0, 255, 0]), (0x100, [0, 255, 255]), (0x155, [0, 0, 255]), (0x1aa, [255, 0, 255]), (0x200, [255, 0, 0])]
                .map(|(p, c)| (p as f32 / 512.0, c))
                .to_vec(),
            (1, 1) => vec![(0.0, [0; 3]), (1.0, hsv(v[0], unit(v[2]), 1.0))],
            (1, _) => vec![(0.0, [v[1]; 3]), (1.0, hsv(v[0], 1.0, unit(v[1])))],
            (2, 1) => vec![(0.0, [0; 3]), (1.0, [255; 3])],
            (2, _) => vec![(0.0, [v[1]; 3]), (1.0, to_rgb(2, [v[0], v[1], 255]))],
            (m, _) => {
                let at = |n: i32| {
                    let mut w = v;
                    w[k] = n;
                    to_rgb(m, w)
                };
                vec![(0.0, at(0)), (1.0, at(255))]
            }
        }
    }

    fn with(&self, k: usize, u: f32) -> Vec3 {
        if !free() {
            let s = self.stops(k);
            let i = s.iter().rposition(|p| p.0 <= u).unwrap_or(0).min(s.len() - 2);
            let (a, b) = (s[i], s[i + 1]);
            let t = ((u - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
            let ch = |j: usize| (a.1[j] as f32 + (b.1[j] - a.1[j]) as f32 * t) / 255.0;
            return Vec3::new(ch(0), ch(1), ch(2));
        }
        let mut v = self.comps();
        v[k] = u;
        match self.mode {
            1 => hsv_rgb(v),
            2 => hls_rgb(v),
            3 => Vec3::ONE - v,
            _ => v,
        }
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4])) {
        reborn_core::ui::copy_art(px, w, h, &self.background, ox, oy);
        let put = |px: &mut [[u8; 4]], x: i32, y: i32, c: [u8; 4]| {
            let (x, y) = (ox + x, oy + y);
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                px[y as usize * w + x as usize] = c;
            }
        };
        if let Some(b) = self.held.as_ref().filter(|b| b.on) {
            let r = self.rect(&b.name);
            if let Some(i) = crate::form::lit(&self.ui, &b.name) {
                reborn_core::ui::blit_alpha(px, w, h, i, ox + r.0, oy + r.1, reborn_core::ui::OPAQUE);
            }
        }
        let to8 = |v: Vec3| [(v.x * 255.0) as u8, (v.y * 255.0) as u8, (v.z * 255.0) as u8, 255];
        // Mode buttons: the selected one in its "selected" art.
        for (k, n) in MODES.iter().enumerate() {
            let r = self.rect(n);
            let base = n.trim_end_matches(" button");
            if let Some(i) = self.ui.images.get(&format!("{base} {}", if k == self.mode && self.lit { "selected" } else { "normal" })) {
                blit(px, w, h, i, ox + r.0, oy + r.1);
            }
        }
        // Component labels for the mode.
        let info = ["bar info rgb", "bar info hsv", "bar info hls", "bar info cmy"][self.mode];
        let r = self.rect("bar info");
        if let Some(i) = self.ui.images.get(info) {
            blit(px, w, h, i, ox + r.0, oy + r.1);
        }
        let v = if free() { self.comps() } else { Vec3::new(self.v[0] as f32, self.v[1] as f32, self.v[2] as f32) / 255.0 };
        for k in 0..3 {
            // Each bar shows the colours that component would give, with a marker at its value.
            let r = self.rect(&format!("bar image {k}"));
            let bw = (r.2 - r.0).max(1);
            for x in 0..bw {
                let c = to8(self.with(k, x as f32 / (bw - 1).max(1) as f32));
                for y in r.1..r.3 {
                    put(px, r.0 + x, y, c);
                }
            }
            let mx = r.0 + (v[k] * (bw - 1) as f32) as i32;
            if old() {
                for y in r.1 - 2..r.3 + 2 {
                    put(px, mx, y, [0, 0, 0, 255]);
                    put(px, mx + 1, y, [255, 255, 255, 255]);
                }
            } else {
                // Its slider: three white columns between black ones from one before the value on,
                // and a shadow of four to their right (real/bg3 s3).
                let at = r.0 + self.value(v[k]) - 1;
                for (dx, c) in [0u8, 255, 255, 255, 0].into_iter().enumerate() {
                    for y in r.1..r.3 {
                        if (r.0..r.2).contains(&(at + dx as i32)) {
                            put(px, at + dx as i32, y, [c, c, c, 255]);
                        }
                    }
                }
                for dx in 0..4 {
                    let x = at + 5 + dx;
                    if x < r.2 {
                        let c = self.with(k, (x - r.0) as f32 / (bw - 1).max(1) as f32) * (0.5 + 0.125 * dx as f32);
                        for y in r.1..r.3 {
                            put(px, x, y, to8(c));
                        }
                    }
                }
            }
            let t = self.rect(&format!("bar text {k}"));
            for y in t.1..t.3 {
                for x in t.0..t.2 {
                    put(px, x, y, [255, 255, 255, 255]);
                }
            }
            let s = match &self.editing {
                Some((e, b)) if *e == k && !old() && crate::form::win_field_font().is_some() => {
                    b.draw(px, w, h, Place { r: [ox + t.0, oy + t.1, ox + t.2, oy + t.3], centre: true });
                    continue;
                }
                Some((e, s)) if *e == k => format!("{}_", s.text()),
                _ => format!("{}", self.value(v[k])),
            };
            // The system's own field, its number in the middle.
            if let Some(f) = crate::form::win_field_font().filter(|_| !old()) {
                let rr = [ox + t.0, oy + t.1, ox + t.2, oy + t.3];
                f.draw(px, w, h, rr[0] + (rr[2] - rr[0] - f.width(&s)) / 2, rr[1], &s, [0, 0, 0, 255], rr);
                continue;
            }
            text(px, ox + t.0 + 2, oy + t.1 + 3, &s, [0, 0, 0, 255]);
        }
        let r = self.rect("color box");
        for y in r.1..r.3 {
            for x in r.0..r.2 {
                let c = if old() {
                    if x < r.0 + (r.2 - r.0) / 2 { self.pick.unwrap_or(self.c) } else { self.c }
                } else if x < r.0 + (r.2 - r.0 + 1) / 2 {
                    self.first
                } else {
                    self.c
                };
                put(px, x, y, to8(c));
            }
        }
        if let Some((s, (x, y))) = self.strip.as_ref().filter(|_| self.pick.is_some()).map(|s| (s, self.strip_at(w as i32 - ox))) {
            reborn_core::ui::copy_art(px, w, h, s, ox + x, oy + y);
        }
        *self.screen.borrow_mut() = (px.to_vec(), w);
    }

    /// The spectrum hangs two pixels under the colour box, kept on the screen at the right, whose
    /// edge is `right` from the dialog's left (0x403728).
    fn strip_at(&self, right: i32) -> (i32, i32) {
        let r = self.rect("color box");
        (r.0.min(right - self.strip.as_ref().map_or(0, |s| s.w as i32)), r.3 + 2)
    }

    /// Number `k` set to `n`: the colour follows from the three (0x402430).
    fn set(&mut self, k: usize, n: i32) {
        self.v[k] = n.clamp(0, 255);
        self.colour(to_rgb(self.mode, self.v));
    }

    fn colour(&mut self, c: [i32; 3]) {
        self.c = Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) / 255.0;
    }

    /// A component as the number shown, cut off to a whole one (0x402220).
    fn value(&self, v: f32) -> i32 {
        if old() { (v * 255.0).round() as i32 } else { (v * 255.0 + 1e-3) as i32 }
    }

    fn commit(&mut self) {
        if let Some((k, s)) = self.editing.take() {
            if !free() {
                self.set(k, s.number() as i32);
                return;
            }
            if let Ok(n) = s.text().trim().parse::<f32>() {
                let mut v = self.comps();
                v[k] = (n / 255.0).clamp(0.0, 1.0);
                self.set_comps(v);
            }
        }
    }

    /// Box `k` as typing in it begins, all of it selected.
    fn boxed(&self, k: usize) -> EditBox {
        let v = if free() { self.comps()[k] } else { self.v[k] as f32 / 255.0 };
        EditBox::new(&self.value(v).to_string(), Rule::Number)
    }

    fn place(&self, k: usize) -> Place {
        let t = self.rect(&format!("bar text {k}"));
        Place { r: [t.0, t.1, t.2, t.3], centre: true }
    }

    fn press_box(&mut self, k: usize, same: Option<(usize, EditBox)>, x: i32) {
        let mut b = same.filter(|(e, _)| *e == k).map_or_else(|| self.boxed(k), |e| e.1);
        let now = std::time::Instant::now();
        let twice = self.last_press.replace((now, k)).is_some_and(|(t, j)| j == k && now.duration_since(t).as_millis() < 500);
        b.press(self.place(k), x, twice);
        if numbox::old() {
            b.put("");
        }
        self.marking = !twice;
        self.editing = Some((k, b));
    }

    /// The eyedropper is held.
    /// The first number selected for typing, as a lab's dialog opens (0x403a21).
    pub fn select_first(&mut self) {
        if !free() {
            self.editing = Some((0, self.boxed(0)));
        }
    }

    pub fn picking(&self) -> bool {
        self.pick.is_some()
    }

    pub fn press(&mut self, x: i32, y: i32) -> ColorResult {
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
        let same = self.editing.clone();
        if reborn_core::envflag::flag("REBORN_OK_ONPRESS") || !["ok", "cancel"].iter().any(|n| inside(self.rect(n))) {
            self.commit();
        }
        for n in ["ok", "cancel"] {
            if inside(self.rect(n)) {
                if !reborn_core::envflag::flag("REBORN_OK_ONPRESS") {
                    self.held = Some(crate::form::Held { name: n.into(), on: true });
                    return ColorResult::Redraw;
                }
                return if n == "ok" { ColorResult::Ok(self.c) } else { ColorResult::Cancel };
            }
        }
        for (k, n) in MODES.iter().enumerate() {
            if inside(self.rect(n)) {
                self.mode = k;
                if free() {
                    self.lit = true;
                } else {
                    self.v = from_rgb(k, to8(self.c));
                }
                return ColorResult::Redraw;
            }
        }
        let alt = ALT.with(|a| a.get()) && !free();
        for k in 0..3 {
            if inside(self.rect(&format!("bar text {k}"))) {
                self.press_box(k, same, x);
                return ColorResult::Redraw;
            }
            let r = self.rect(&format!("bar image {k}"));
            if inside((r.0, r.1 - 2, r.2, r.3 + 2)) {
                if alt {
                    return ColorResult::None;
                }
                self.drag = Some(k);
                if !free() {
                    self.from = Some(x);
                    return ColorResult::None;
                }
                return self.motion(x, y);
            }
        }
        // The colour box is an eyedropper: held, the colour under the pointer anywhere on the
        // screen (0x403580).
        if inside(self.rect("color box")) && !old() && !alt {
            self.pick = Some(self.c);
            return ColorResult::Redraw;
        }
        ColorResult::None
    }

    pub fn motion(&mut self, x: i32, y: i32) -> ColorResult {
        if let Some(h) = &mut self.held {
            let r = self.ui.elements.iter().find(|e| e.name == h.name).map(|e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom));
            let on = r.is_some_and(|r| crate::form::within(r, x, y));
            return if std::mem::replace(&mut h.on, on) == on { ColorResult::None } else { ColorResult::Redraw };
        }
        if self.pick.is_some() {
            let (x, y) = POINTER.with(|p| p.get());
            let s = self.screen.borrow();
            let Some(c) = (x >= 0 && y >= 0 && (x as usize) < s.1).then(|| s.0.get(y as usize * s.1 + x as usize).copied()).flatten() else { return ColorResult::None };
            drop(s);
            self.colour([c[0] as i32, c[1] as i32, c[2] as i32]);
            self.v = from_rgb(self.mode, to8(self.c));
            return ColorResult::Redraw;
        }
        if let Some((k, mut b)) = self.editing.clone().filter(|_| self.marking) {
            b.drag(self.place(k), x);
            self.editing = Some((k, b));
            return ColorResult::Redraw;
        }
        let Some(k) = self.drag else { return ColorResult::None };
        let r = self.rect(&format!("bar image {k}"));
        if !free() {
            if self.from == Some(x) {
                return ColorResult::None;
            }
            self.from = None;
            self.set(k, x - r.0);
            return ColorResult::Redraw;
        }
        let mut v = self.comps();
        v[k] = ((x - r.0) as f32 / (r.2 - r.0 - 1).max(1) as f32).clamp(0.0, 1.0);
        self.set_comps(v);
        ColorResult::Redraw
    }

    pub fn release(&mut self) -> ColorResult {
        if let Some(h) = self.held.take() {
            if h.on {
                self.commit();
            }
            return match (h.on, h.name == "ok") {
                (true, true) => ColorResult::Ok(self.c),
                (true, false) => ColorResult::Cancel,
                _ => ColorResult::Redraw,
            };
        }
        self.drag = None;
        // Let go, the eyedropper's colour fills the whole box (real/cp13 s10).
        // REBORN_COLORDLG_KEEPFIRST: the left half keeps the first one, as before.
        if self.pick.take().is_some() && !reborn_core::envflag::flag("REBORN_COLORDLG_KEEPFIRST") {
            self.first = self.c;
        }
        self.marking = false;
        ColorResult::Redraw
    }

    pub fn key(&mut self, key: DlgKey) -> ColorResult {
        match key {
            // Return takes the number and closes with OK at once (real/lf3 s26).
            // REBORN_RETURN_COMMITS: the first Return only took it.
            DlgKey::Enter if self.editing.is_some() => {
                self.commit();
                if reborn_core::envflag::flag("REBORN_RETURN_COMMITS") {
                    return ColorResult::Redraw;
                }
                return ColorResult::Ok(self.c);
            }
            DlgKey::Enter => return ColorResult::Ok(self.c),
            DlgKey::Tab => {
                let Some(k) = self.editing.as_ref().map(|e| e.0).filter(|_| !numbox::old()) else { return ColorResult::None };
                self.commit();
                let next = (k + if numbox::MODS.with(|m| m.get()).shift { 2 } else { 1 }) % 3;
                self.editing = Some((next, self.boxed(next)));
                return ColorResult::Redraw;
            }
            DlgKey::Edit(e) => {
                let Some((k, b)) = &mut self.editing else { return ColorResult::None };
                let k = *k;
                let did = b.key(e);
                // Each key counts at once (0x402d73), an empty box as 0; a number past the end is put
                // right in the box too, the caret before it, or after Up and Down all of it selected
                // (real/lf4 s8..s14, lf3 s14).
                if did == Did::Changed && !free() {
                    let n = (b.number() as i32).clamp(0, 255);
                    if !b.text().is_empty() && b.number() != n as f64 {
                        b.put(&n.to_string());
                        if matches!(e, EditKey::Up | EditKey::Down) {
                            b.select_all();
                        } else {
                            b.home();
                        }
                    }
                    self.set(k, n);
                }
                if did != Did::Nothing {
                    return ColorResult::Redraw;
                }
            }
        }
        ColorResult::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conversions_round_trip() {
        for c in [Vec3::new(0.2, 0.5, 0.9), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.3, 0.3, 0.3), Vec3::new(0.9, 0.8, 0.1)] {
            assert!((hsv_rgb(rgb_hsv(c)) - c).abs().max_element() < 1e-4, "hsv {c:?}");
            assert!((hls_rgb(rgb_hls(c)) - c).abs().max_element() < 1e-4, "hls {c:?}");
        }
    }
}
