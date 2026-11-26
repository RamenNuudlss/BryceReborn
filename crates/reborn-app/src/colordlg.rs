//! Numeric colour dialog (colorpicker.dat): three bars in RGB, HSV, HLS or CMY with typed values
//! (0-255 per component), a colour box, OK and Cancel. Opened by double-clicking a colour dot in
//! the Materials Lab. Art and layout come from the user's own install at runtime.

use reborn_core::glam::Vec3;
use reborn_core::picture::Image;
use reborn_core::ui::{blit, UiFile};

pub const MODES: [&str; 4] = ["rgb button", "hsv button", "hls button", "cmy button"];

pub enum ColorResult {
    None,
    Redraw,
    Ok(Vec3),
    Cancel,
}

pub struct ColorDialog {
    ui: UiFile,
    background: Image,
    pub w: i32,
    pub h: i32,
    pub mode: usize,
    /// The colour, RGB 0..1.
    pub c: Vec3,
    drag: Option<usize>,
    editing: Option<(usize, String)>,
}

fn opaque(i: &Image) -> Image {
    Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() }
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
        let (w, h) = (bg_el.rect.right.max(1), bg_el.rect.bottom.max(1) + 1);
        let mut bg = Image { w: w as usize, h: h as usize, px: vec![[200, 200, 200, 255]; (w * h) as usize] };
        if let Some(i) = ui.images.get("color picker background") {
            blit(&mut bg.px, bg.w, bg.h, &opaque(i), 0, 0);
        }
        for (b, face) in [("ok", "ok normal"), ("cancel", "cancel normal")] {
            if let (Some(e), Some(i)) = (ui.elements.iter().find(|e| e.name == b), ui.images.get(face)) {
                blit(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top);
            }
        }
        Some(ColorDialog { ui, background: bg, w, h, mode: 0, c: c.clamp(Vec3::ZERO, Vec3::ONE), drag: None, editing: None })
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

    fn with(&self, k: usize, u: f32) -> Vec3 {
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
        blit(px, w, h, &self.background, ox, oy);
        let put = |px: &mut [[u8; 4]], x: i32, y: i32, c: [u8; 4]| {
            let (x, y) = (ox + x, oy + y);
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                px[y as usize * w + x as usize] = c;
            }
        };
        let to8 = |v: Vec3| [(v.x * 255.0) as u8, (v.y * 255.0) as u8, (v.z * 255.0) as u8, 255];
        // Mode buttons: the selected one in its "selected" art.
        for (k, n) in MODES.iter().enumerate() {
            let r = self.rect(n);
            let base = n.trim_end_matches(" button");
            if let Some(i) = self.ui.images.get(&format!("{base} {}", if k == self.mode { "selected" } else { "normal" })) {
                blit(px, w, h, i, ox + r.0, oy + r.1);
            }
        }
        // Component labels for the mode.
        let info = ["bar info rgb", "bar info hsv", "bar info hls", "bar info cmy"][self.mode];
        let r = self.rect("bar info");
        if let Some(i) = self.ui.images.get(info) {
            blit(px, w, h, i, ox + r.0, oy + r.1);
        }
        let v = self.comps();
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
            for y in r.1 - 2..r.3 + 2 {
                put(px, mx, y, [0, 0, 0, 255]);
                put(px, mx + 1, y, [255, 255, 255, 255]);
            }
            let t = self.rect(&format!("bar text {k}"));
            for y in t.1..t.3 {
                for x in t.0..t.2 {
                    put(px, x, y, [255, 255, 255, 255]);
                }
            }
            let s = match &self.editing {
                Some((e, s)) if *e == k => format!("{s}_"),
                _ => format!("{}", (v[k] * 255.0).round() as i32),
            };
            text(px, ox + t.0 + 2, oy + t.1 + 3, &s, [0, 0, 0, 255]);
        }
        let r = self.rect("color box");
        for y in r.1..r.3 {
            for x in r.0..r.2 {
                put(px, x, y, to8(self.c));
            }
        }
    }

    fn commit(&mut self) {
        if let Some((k, s)) = self.editing.take() {
            if let Ok(n) = s.trim().parse::<f32>() {
                let mut v = self.comps();
                v[k] = (n / 255.0).clamp(0.0, 1.0);
                self.set_comps(v);
            }
        }
    }

    pub fn press(&mut self, x: i32, y: i32) -> ColorResult {
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
        self.commit();
        if inside(self.rect("ok")) {
            return ColorResult::Ok(self.c);
        }
        if inside(self.rect("cancel")) {
            return ColorResult::Cancel;
        }
        for (k, n) in MODES.iter().enumerate() {
            if inside(self.rect(n)) {
                self.mode = k;
                return ColorResult::Redraw;
            }
        }
        for k in 0..3 {
            if inside(self.rect(&format!("bar text {k}"))) {
                self.editing = Some((k, String::new()));
                return ColorResult::Redraw;
            }
            let r = self.rect(&format!("bar image {k}"));
            if inside((r.0, r.1 - 2, r.2, r.3 + 2)) {
                self.drag = Some(k);
                return self.motion(x);
            }
        }
        ColorResult::None
    }

    pub fn motion(&mut self, x: i32) -> ColorResult {
        let Some(k) = self.drag else { return ColorResult::None };
        let r = self.rect(&format!("bar image {k}"));
        let mut v = self.comps();
        v[k] = ((x - r.0) as f32 / (r.2 - r.0 - 1).max(1) as f32).clamp(0.0, 1.0);
        self.set_comps(v);
        ColorResult::Redraw
    }

    pub fn release(&mut self) {
        self.drag = None;
    }

    pub fn key(&mut self, s: &str, enter: bool, backspace: bool) -> ColorResult {
        if enter {
            if self.editing.is_some() {
                self.commit();
                return ColorResult::Redraw;
            }
            return ColorResult::Ok(self.c);
        }
        if let Some((_, t)) = &mut self.editing {
            if backspace {
                t.pop();
            } else {
                t.push_str(s);
            }
            return ColorResult::Redraw;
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
