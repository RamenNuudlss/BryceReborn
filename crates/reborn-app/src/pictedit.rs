//! The Pictures window (picttextures.dat; Bryce 3D.exe 0x4cbbd0-0x4d1200, its object at
//! [0x6363e8]): the document's own list of pictures ([0x637974]) in a grid of 30 cells, the chosen
//! one above it as picture, alpha and both together. What is done to the list stays when the window
//! is cancelled; OK hands the chosen picture to whoever opened it. Art comes from the user's
//! install at runtime.

use crate::matlab::LabResult;
use crate::numbox::DlgKey;
use reborn_core::picture::Image;
use reborn_core::ui::UiFile;
use std::sync::Arc;

pub const W: i32 = 640;
pub const H: i32 = 480;
const GRID: (i32, i32) = (70, 242);
const SCROLL: (i32, i32) = (575, 233);
/// Cells in the grid, and how far one click on an arrow scrolls (0x4d0350).
const CELLS: usize = 30;
const STEP: usize = 10;

/// The buttons that show their pressed picture while held (0x50eaa0).
const BUTTONS: [&str; 14] = [
    "pict load", "pict copy", "pict paste", "pict black", "pict white", "alpha load", "alpha copy", "alpha paste", "alpha invert", "alpha black", "alpha white", "total load", "total copy", "total paste",
];
/// The ones that are seen only while held (0x50e880), and what is shown.
const HIDDEN: [(&str, &str); 8] = [
    ("ok", "ok selected"),
    ("cancel", "cancel selected"),
    ("open list", "open list"),
    ("save list", "save list"),
    ("rename pict", "rename pict"),
    ("delete pict", "delete pict"),
    ("scroll up arrow", "scroll up hilite"),
    ("scroll down arrow", "scroll down hilite"),
];

/// One of the document's pictures; its alpha is 255 where it is opaque, as in the file.
#[derive(Clone)]
pub struct Pict {
    pub name: String,
    pub image: Arc<Image>,
}

/// What the window asks the app for.
#[derive(Clone, PartialEq, Debug)]
pub enum Want {
    /// A picture file for "pict", "alpha" or "total".
    Load(&'static str),
    /// The question before this button's work is done (0x4cdb60).
    Ask(&'static str),
    /// The dialog for the chosen picture's name.
    Rename(String),
    OpenList,
    SaveList,
}

pub struct PictEdit {
    ui: UiFile,
    background: Image,
    pub list: Vec<Pict>,
    /// Pictures the window changed: what they were when it opened, and what they are.
    pub changed: Vec<(Arc<Image>, Arc<Image>)>,
    /// The chosen one ([0x6363ec]).
    pub sel: Option<usize>,
    /// The first one in the grid (+0x160), and the next number for a name (+0x164).
    top: usize,
    counter: usize,
    /// The alpha preview after Black or White: that grey whatever the picture's alpha is.
    alpha_shown: Option<u8>,
    pub want: Option<Want>,
    held: Option<(&'static str, bool)>,
    hover: Option<String>,
    status: String,
}

/// The picture every new document starts with, "leo" (0x4211a0): this window file's "four legged
/// dude". A saved document has 255 on the figure and 0 round it (real/pa1), the other way round
/// than the window file's own.
pub fn default_picture(bryce: &std::path::Path) -> Option<Pict> {
    let ui = UiFile::load(&bryce.join("Data").join("picttextures.dat")).ok()?;
    let d = ui.images.get("four legged dude")?;
    let px = d.px.iter().map(|p| [p[0], p[1], p[2], 255 - p[3]]).collect();
    Some(Pict { name: "leo".into(), image: Arc::new(Image { w: d.w, h: d.h, px }) })
}

/// Where a picture of `w` x `h` lies in a square of `n`: as large as it goes in its own
/// proportions, in the middle (0x4d0780).
fn fit(w: usize, h: usize, n: usize) -> (usize, usize, usize, usize) {
    let m = w.max(h).max(1) as f64;
    let (fw, fh) = ((w as f64 / m * n as f64) as usize, (h as f64 / m * n as f64) as usize);
    (n / 2 - fw / 2, n / 2 - fh / 2, fw, fh)
}

/// The library's own resizing without smoothing (Axiom.dll 0x10076f40 smaller, 0x10077070 larger;
/// see `drop_shadow`).
pub fn resample(i: &Image, w: usize, h: usize) -> Image {
    let col: Vec<usize> = (0..w)
        .scan(0, |k, x| {
            if w <= i.w {
                return Some(x * i.w / w.max(1));
            }
            while *k + 1 < i.w && (*k + 1) * w / i.w <= x {
                *k += 1;
            }
            Some(*k)
        })
        .collect();
    let row = |y: usize| if h <= i.h { y * i.h / h.max(1) } else { y * (i.h - 1) / (h - 1).max(1) };
    let px = (0..h).flat_map(|y| { let r = row(y).min(i.h - 1) * i.w; col.iter().map(move |c| r + c).collect::<Vec<_>>() }).map(|k| i.px[k]).collect();
    Image { w, h, px }
}

/// The library's smooth resizing (CImage::Resample with 1). Half the size and less: the mean of
/// whole squares of pixels, evenly spread (Axiom.dll 0x100771e0; exact on real/te8 s5). Else
/// between the pixels, across and then down, in 256ths (0x10077440).
pub fn smooth(i: &Image, w: usize, h: usize) -> Image {
    if w < 2 || h < 2 || i.w < 2 || i.h < 2 {
        return resample(i, w, h);
    }
    let (fx, fy) = (i.w / w, i.h / h);
    let mut px = Vec::with_capacity(w * h);
    if fx.min(fy) > 1 {
        let spread = |n: usize, f: usize, m: usize| (((n - f) << 16) / (m - 1)) as u32;
        let (sx, sy, k) = (spread(i.w, fx, w), spread(i.h, fy, h), 0x0101_0101 / (fx * fy) as u32);
        for y in 0..h {
            let y0 = (y as u32 * sy >> 16) as usize;
            for x in 0..w {
                let x0 = (x as u32 * sx >> 16) as usize;
                let mut sum = [0u32; 4];
                for r in y0..y0 + fy {
                    for p in &i.px[r * i.w + x0..][..fx] {
                        (0..4).for_each(|c| sum[c] += p[c] as u32);
                    }
                }
                px.push(sum.map(|s| (s.wrapping_mul(k) >> 24) as u8));
            }
        }
    } else {
        let spread = |n: usize, m: usize| ((n << 16) - 0x10001) / (m - 1);
        let (sx, sy) = (spread(i.w, w), spread(i.h, h));
        let mix = |a: [u8; 4], b: [u8; 4], k: i32| -> [u8; 4] { std::array::from_fn(|c| (a[c] as i32 + (((b[c] as i32 - a[c] as i32) * k) >> 8)) as u8) };
        for y in 0..h {
            let (r, fy) = (y * sy >> 16, (y * sy >> 8 & 255) as i32);
            let s = (r + 1).min(i.h - 1);
            for x in 0..w {
                let (c, fx) = (x * sx >> 16, (x * sx >> 8 & 255) as i32);
                let d = (c + 1).min(i.w - 1);
                px.push(mix(mix(i.px[r * i.w + c], i.px[r * i.w + d], fx), mix(i.px[s * i.w + c], i.px[s * i.w + d], fx), fy));
            }
        }
    }
    Image { w, h, px }
}

/// A picture in its place in a square of `n`, nothing round it.
fn fitted(i: &Image, n: usize) -> Image {
    let (x, y, w, h) = fit(i.w, i.h, n);
    let mut out = Image { w: n, h: n, px: vec![[0; 4]; n * n] };
    if i.w == 0 || i.h == 0 || i.px.len() < i.w * i.h {
        return out;
    }
    let s = resample(i, w, h);
    for k in 0..h {
        for j in 0..w {
            out.px[(y + k) * n + x + j] = s.px[k * w + j];
        }
    }
    out
}

/// Brightness as the original makes a colour picture grey (Axiom.dll 0x10064580).
fn grey(p: [u8; 4]) -> u8 {
    ((p[0] as u32 * 77 + p[1] as u32 * 151 + p[2] as u32 * 28) >> 8) as u8
}

/// `alpha` stretched over `i`: opaque where it is black (0x4ce250).
fn with_alpha(i: &Image, alpha: &Image) -> Image {
    let a = resample(alpha, i.w, i.h);
    Image { w: i.w, h: i.h, px: i.px.iter().zip(&a.px).map(|(p, a)| [p[0], p[1], p[2], 255 - grey(*a)]).collect() }
}

/// A loaded picture without any alpha at all is taken as opaque (0x4d1020 looks at 1000 places).
fn seen(mut i: Image) -> Image {
    if i.px.iter().all(|p| p[3] == 0) {
        i.px.iter_mut().for_each(|p| p[3] = 255);
    }
    i
}

/// Lay a square into the window the way the original shows its previews and cells: d + ((s - d) *
/// 255 >> 8), a level under the picture's own value wherever it is brighter than the window art
/// beneath, except in the last four columns, which carry the picture's values unchanged
/// (real/prims1 s7: the default picture's three previews, 128 px, and its cell, 48 px; the alpha
/// preview's white reads 254 and, in columns 124 to 127, 255). The same four-column tail shows in
/// the dialog shadows (see `drop_shadow`).
fn put(px: &mut [[u8; 4]], w: usize, h: usize, img: &Image, x: i32, y: i32) {
    for iy in 0..img.h {
        for ix in 0..img.w {
            let (dx, dy) = (x + ix as i32, y + iy as i32);
            if dx < 0 || dy < 0 || dx as usize >= w || dy as usize >= h {
                continue;
            }
            let (s, d) = (img.px[iy * img.w + ix], &mut px[dy as usize * w + dx as usize]);
            if s[3] == 0 {
                continue;
            }
            for c in 0..3 {
                d[c] = if ix + 4 >= img.w { s[c] } else { (d[c] as i32 + (((s[c] as i32 - d[c] as i32) * 255) >> 8)) as u8 };
            }
        }
    }
}

/// The line at the bottom has a shadow of its own, the only text in any window that has: its
/// element's (picttextures.dat "status text", +0xd8) 1 px left and 2 up, blurred by 2, three
/// quarters strong (Axiom.dll 0x100747f0). `write` writes the text in white. Fits real/pa2 s3
/// within a third of a level.
fn shadow(px: &mut [[u8; 4]], w: usize, h: usize, (x, y, tw, th): (i32, i32, i32, i32), write: &dyn Fn(&mut [[u8; 4]])) {
    let mut scratch = vec![[0u8, 0, 0, 255]; w * h];
    write(&mut scratch);
    let (bw, bh) = ((tw + 8) as usize, (th + 12) as usize);
    let (x0, y0) = (x - 4, y - 4);
    let at = |i: usize, j: usize| (i as i32 + x0, j as i32 + y0);
    let inside = |(a, b): (i32, i32)| (a >= 0 && b >= 0 && (a as usize) < w && (b as usize) < h).then(|| b as usize * w + a as usize);
    let mut v: Vec<u32> = (0..bw * bh).map(|k| inside(at(k % bw, k / bw)).map_or(0, |i| scratch[i][0] as u32 * 257)).collect();
    // 1 2 1 among every second, then among all (0x10075050), across and down.
    for (step, n, lines, next) in [(1, bw, bh, bw), (bw, bh, bw, 1)] {
        for gap in [2, 1] {
            let was = v.clone();
            for l in 0..lines {
                for k in 0..n {
                    let g = |k: usize| was[l * next + k * step];
                    v[l * next + k * step] = (g(k.saturating_sub(gap)) + 2 * g(k) + g((k + gap).min(n - 1)) + 2) >> 2;
                }
            }
        }
    }
    for k in 0..bw * bh {
        let (a, b) = at(k % bw, k / bw);
        if let (Some(i), s @ 1..) = (inside((a - 1, b - 2)), v[k] * 3 / 4 >> 8) {
            for c in 0..3 {
                px[i][c] = (px[i][c] as u32 * (255 - s) / 255) as u8;
            }
        }
    }
}

impl PictEdit {
    /// The window on `list`, with the picture `on` chosen, else the first (0x4cbe10).
    pub fn open(bryce: &std::path::Path, mut list: Vec<Pict>, on: Option<&Arc<Image>>) -> Option<PictEdit> {
        let ui = UiFile::load(&bryce.join("Data").join("picttextures.dat")).ok()?;
        let mut bg = Image { w: W as usize, h: H as usize, px: vec![[60, 60, 60, 255]; (W * H) as usize] };
        if let Some(i) = ui.images.get("picttextures background") {
            reborn_core::ui::copy_art(&mut bg.px, bg.w, bg.h, i, 0, 0);
        }
        let mut counter = list.len();
        for p in list.iter_mut().take(CELLS).filter(|p| p.name.is_empty()) {
            p.name = format!("Image{counter}");
            counter += 1;
        }
        let at = on.and_then(|i| list.iter().position(|p| Arc::ptr_eq(&p.image, i))).filter(|k| *k < CELLS);
        let sel = at.or((!list.is_empty()).then_some(0));
        // The line at the bottom is written only when the pointer goes on or off something, so it is
        // empty until then (0x4cb6c0). What the pointer was on is kept from one opening to the next.
        static USED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let status = if USED.swap(true, std::sync::atomic::Ordering::Relaxed) { Self::count(&ui, list.len()) } else { String::new() };
        Some(PictEdit { ui, background: bg, list, changed: Vec::new(), sel, top: 0, counter, alpha_shown: None, want: None, held: None, hover: None, status })
    }

    /// "1 Image", "2 Images" (0x4cb970).
    fn count(ui: &UiFile, n: usize) -> String {
        let s = ui.help.get("none").and_then(|h| h.get(usize::from(n != 1))).cloned().unwrap_or_else(|| "%ld Images".into());
        s.replace("%ld", &n.to_string())
    }

    fn el(&self, n: &str) -> (i32, i32, i32, i32) {
        let Some(e) = self.ui.elements.iter().find(|e| e.name == n) else { return (0, 0, 0, 0) };
        // Grid cells sit in the pict grid; scroll parts in the scroll bar.
        let (dx, dy) = if n.starts_with("grid ") {
            GRID
        } else if n.starts_with("scroll ") && n != "scroll bar" {
            SCROLL
        } else {
            (0, 0)
        };
        (e.rect.left + dx, e.rect.top + dy, e.rect.right + dx, e.rect.bottom + dy)
    }

    fn inside(&self, n: &str, x: i32, y: i32) -> bool {
        let r = self.el(n);
        x >= r.0 && x < r.2 && y >= r.1 && y < r.3
    }

    /// The scroll bar is there from 30 pictures on.
    fn scrolls(&self) -> bool {
        self.list.len() >= CELLS
    }

    /// Whether the button is there: without pictures only the whole picture's are (0x4cc0a0).
    fn there(&self, n: &str) -> bool {
        if n.starts_with("scroll") { self.scrolls() } else { !self.list.is_empty() || !(n.starts_with("pict ") || n.starts_with("alpha ")) }
    }

    fn button_at(&self, x: i32, y: i32) -> Option<&'static str> {
        BUTTONS.iter().copied().chain(HIDDEN.iter().map(|h| h.0)).find(|n| self.there(n) && self.inside(n, x, y))
    }

    fn cell_at(&self, x: i32, y: i32) -> Option<usize> {
        (0..CELLS).find(|k| self.inside(&format!("grid {k}"), x, y)).map(|k| self.top + k)
    }

    /// The chosen picture.
    pub fn chosen(&self) -> Option<Pict> {
        self.sel.and_then(|k| self.list.get(k)).cloned()
    }

    fn art(&self, n: &str) -> Option<&Arc<Image>> {
        self.ui.images.get(n)
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, ftext: crate::attrs::FText) {
        reborn_core::ui::copy_art(px, w, h, &self.background, ox, oy);
        for n in BUTTONS.iter().filter(|n| self.there(n)) {
            let (part, b) = n.split_once(' ').unwrap();
            let state = if self.held == Some((*n, true)) { "selected" } else { "normal" };
            let suffix = match part {
                "alpha" if b != "invert" => " a",
                "total" => " c",
                _ => "",
            };
            let r = self.el(n);
            if let Some(img) = self.art(&format!("{b} {state}{suffix}")) {
                // Their solid pixels are the pictures' own values, like the chiclets'.
                reborn_core::ui::blit_exact255(px, w, h, img, ox + r.0, oy + r.1);
            }
        }
        for (n, art) in HIDDEN {
            let over = n.starts_with("scroll") && self.hover.as_deref() == Some(n);
            let art = if self.held == Some((n, true)) {
                art
            } else if over {
                if n == "scroll up arrow" { "scroll up prelite" } else { "scroll down prelite" }
            } else {
                continue;
            };
            let r = self.el(n);
            if let (Some(img), true) = (self.art(art), self.there(n)) {
                reborn_core::ui::blit_exact255(px, w, h, img, ox + r.0, oy + r.1);
            }
        }
        if self.scrolls() {
            for n in ["scroll bar", "scroll knob"] {
                let r = self.el(n);
                if let Some(img) = self.art(n) {
                    reborn_core::ui::blit_exact255(px, w, h, img, ox + r.0, oy + r.1);
                }
            }
        }
        let side = |n: &str| {
            let r = self.el(n);
            ((r.2 - r.0) as usize, ox + r.0, oy + r.1)
        };
        if let Some(p) = self.sel.and_then(|k| self.list.get(k)) {
            let (n, x, y) = side("pict preview");
            let f = fitted(&p.image, n);
            let (fx, fy, fw, fh) = fit(p.image.w, p.image.h, n);
            let within = |i: usize| (fx..fx + fw).contains(&(i % n)) && (fy..fy + fh).contains(&(i / n));
            let show = |v: &dyn Fn(usize) -> [u8; 3]| Image { w: n, h: n, px: (0..n * n).map(|i| if within(i) { let c = v(i); [c[0], c[1], c[2], 255] } else { [0; 4] }).collect() };
            put(px, w, h, &show(&|i| [f.px[i][0], f.px[i][1], f.px[i][2]]), x, y);
            // The alpha shows white where the picture is clear (0x4cdfe0).
            let al = |i: usize| self.alpha_shown.unwrap_or(255 - f.px[i][3]);
            let (n, x, y) = side("alpha preview");
            put(px, w, h, &show(&|i| [al(i); 3]), x, y);
            // The result over a checkerboard of 8 px squares, 192 and 255, dark first (0x4cde20):
            // (p * (255 - a) + c * a + 255) >> 8 with a the alpha's brightness. Measured on the
            // default picture: 123 of the 16,384 pixels come out one level off along the figure's
            // soft edge, the rest exact.
            let (n, x, y) = side("total preview");
            put(
                px,
                w,
                h,
                &show(&|i| {
                    let a = al(i) as u32;
                    let c = if ((i % n) / 8 + (i / n) / 8) % 2 == 0 { 192 } else { 255 };
                    std::array::from_fn(|k| ((f.px[i][k] as u32 * (255 - a) + c * a + 255) >> 8) as u8)
                }),
                x,
                y,
            );
        }
        for k in 0..CELLS {
            let Some(p) = self.list.get(self.top + k) else { break };
            let (n, x, y) = side(&format!("grid {k}"));
            let mut cell = fitted(&p.image, n);
            cell.px.iter_mut().for_each(|p| p[3] = if p[3] == 0 && *p == [0; 4] { 0 } else { 255 });
            let (fx, fy, fw, fh) = fit(p.image.w, p.image.h, n);
            for i in 0..n * n {
                let (a, b) = (i % n, i / n);
                if (fx..fx + fw).contains(&a) && (fy..fy + fh).contains(&b) {
                    cell.px[i][3] = 255;
                }
                // A line round its edge, red on the chosen one, black on the others (0x4cf580).
                if a == 0 || b == 0 || a == n - 1 || b == n - 1 {
                    cell.px[i] = if self.sel == Some(self.top + k) { [255, 0, 0, 255] } else { [0, 0, 0, 255] };
                }
            }
            put(px, w, h, &cell, x, y);
        }
        let r = self.el("status text");
        if let Some(st) = self.ui.styles.get("status text") {
            shadow(px, w, h, (ox + r.0, oy + r.1, r.2 - r.0, r.3 - r.1), &|p| {
                ftext(p, [ox + r.0, oy + r.1, ox + r.2, oy + r.3], &self.status, &st.font, st.size, 0xffff_ffff, 0);
            });
            ftext(px, [ox + r.0, oy + r.1, ox + r.2, oy + r.3], &self.status, &st.font, st.size, st.argb, 0);
        }
    }

    /// The pointer is at (x, y): the line at the bottom says what it is on, a picture's name over its
    /// cell, how many there are over nothing (0x4cb6c0). A held button comes up off it.
    pub fn motion(&mut self, x: i32, y: i32) -> LabResult {
        let mut r = LabResult::None;
        if let Some((n, on)) = self.held {
            let now = self.inside(n, x, y);
            if now != on {
                self.held = Some((n, now));
                r = LabResult::Redraw;
            }
            return r;
        }
        let over = ["pict preview", "alpha preview", "total preview"].into_iter().filter(|n| !self.list.is_empty() && self.inside(n, x, y)).map(str::to_string).next();
        let over = over.or_else(|| self.button_at(x, y).map(str::to_string)).or_else(|| self.cell_at(x, y).filter(|k| *k < self.list.len()).map(|k| format!("grid {}", k - self.top)));
        if over != self.hover {
            self.status = match &over {
                None => Self::count(&self.ui, self.list.len()),
                Some(n) => match n.strip_prefix("grid ").and_then(|k| k.parse::<usize>().ok()) {
                    Some(k) => self.list.get(self.top + k).map_or(String::new(), |p| p.name.clone()),
                    None => self.ui.help.get(n).and_then(|h| h.first()).cloned().unwrap_or_default(),
                },
            };
            self.hover = over;
            r = LabResult::Redraw;
        }
        r
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        self.motion(x, y);
        if let Some(n) = self.button_at(x, y) {
            self.held = Some((n, true));
            return LabResult::Redraw;
        }
        // Only a picture is chosen, an empty cell does nothing (0x4cdc00).
        match self.cell_at(x, y).filter(|k| *k < self.list.len()) {
            Some(k) => {
                self.choose(Some(k));
                LabResult::Redraw
            }
            None => LabResult::None,
        }
    }

    pub fn release(&mut self) -> LabResult {
        match self.held.take() {
            Some((n, true)) => self.act(n),
            Some(_) => LabResult::Redraw,
            None => LabResult::None,
        }
    }

    fn choose(&mut self, k: Option<usize>) {
        self.sel = k;
        self.alpha_shown = None;
    }

    /// What a button does once it is let go (0x4ccd10-0x4cdb50).
    fn act(&mut self, n: &'static str) -> LabResult {
        match n {
            "ok" => return LabResult::Ok,
            "cancel" => return LabResult::Cancel,
            "open list" => self.want = Some(Want::OpenList),
            "save list" => self.want = Some(Want::SaveList),
            "pict load" | "alpha load" if self.sel.is_some() => self.want = Some(Want::Load(&n[..n.len() - 5])),
            "total load" => self.want = Some(Want::Load("total")),
            "rename pict" => self.want = self.chosen().map(|p| Want::Rename(p.name)),
            "pict copy" | "alpha copy" | "total copy" => {
                if let Some(p) = self.chosen() {
                    let f = |p: &[u8; 4]| match n {
                        "total copy" => *p,
                        "pict copy" => [p[0], p[1], p[2], 0],
                        _ => [255 - p[3], 255 - p[3], 255 - p[3], 0],
                    };
                    crate::clipboard::copy(Image { w: p.image.w, h: p.image.h, px: p.image.px.iter().map(f).collect() });
                }
            }
            "total paste" => {
                if let Some(i) = crate::clipboard::paste() {
                    let name = format!("Image{}", self.counter);
                    self.counter += 1;
                    self.add(name, i);
                }
            }
            "alpha invert" => {
                if let Some(v) = &mut self.alpha_shown {
                    *v = 255 - *v;
                }
                self.change(|i| Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255 - p[3]]).collect() });
            }
            // These ask first. Pasting a picture with none chosen goes straight on, which does nothing
            // without one (0x4cdb60, 0x4d09c0).
            "delete pict" | "pict paste" | "alpha paste" | "pict white" | "pict black" | "alpha white" | "alpha black" => {
                if self.sel.is_some() {
                    self.want = Some(Want::Ask(n));
                }
            }
            "scroll up arrow" => self.scroll(false),
            "scroll down arrow" => self.scroll(true),
            _ => {}
        }
        LabResult::Redraw
    }

    /// The question was answered with yes.
    pub fn agreed(&mut self, n: &str) {
        let flat = |v: u8| move |i: &Image| Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [v, v, v, p[3]]).collect() };
        match n {
            "delete pict" => {
                if let Some(k) = self.sel.filter(|k| *k < self.list.len()) {
                    self.list.remove(k);
                    // The window is filled afresh, from the first picture on (0x4cbe10).
                    self.top = 0;
                    self.choose((!self.list.is_empty()).then_some(0));
                }
            }
            "pict paste" => {
                if let Some(i) = crate::clipboard::paste() {
                    self.loaded("pict", "", i);
                }
            }
            "alpha paste" => {
                if let Some(i) = crate::clipboard::paste() {
                    self.loaded("alpha", "", i);
                }
            }
            "pict white" => self.change(flat(255)),
            "pict black" => self.change(flat(0)),
            // The preview turns white or black, and so does the alpha itself, though everywhere else
            // the preview is the alpha's opposite (0x4d0e60 against 0x4cdfe0).
            "alpha white" | "alpha black" => {
                let v = if n == "alpha white" { 255 } else { 0 };
                self.change(move |i| Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], v]).collect() });
                self.alpha_shown = self.sel.map(|_| v);
            }
            _ => {}
        }
    }

    /// Change the chosen picture itself, wherever it is used.
    fn change(&mut self, f: impl FnOnce(&Image) -> Image) {
        let Some(p) = self.sel.and_then(|k| self.list.get_mut(k)) else { return };
        let new = Arc::new(f(&p.image));
        match self.changed.iter_mut().find(|c| Arc::ptr_eq(&c.1, &p.image)) {
            Some(c) => c.1 = new.clone(),
            None => self.changed.push((p.image.clone(), new.clone())),
        }
        p.image = new;
    }

    /// A new picture at the end of the list, chosen and scrolled to (0x4d06e0).
    fn add(&mut self, name: String, i: Image) {
        self.list.push(Pict { name, image: Arc::new(seen(i)) });
        self.choose(Some(self.list.len() - 1));
        while self.list.len() - 1 - self.top >= CELLS {
            self.top += STEP;
        }
    }

    fn scroll(&mut self, down: bool) {
        if down && self.list.len() >= self.top + CELLS {
            self.top += STEP;
        } else if !down && self.top >= STEP {
            self.top -= STEP;
        }
    }

    /// A picture for `which` ("pict", "alpha", "total"), from a file called `name` or pasted.
    pub fn loaded(&mut self, which: &str, name: &str, img: Image) {
        if img.w == 0 || img.h == 0 {
            return;
        }
        match which {
            // The chosen picture takes the new one's size and keeps its alpha, stretched (0x4d09c0).
            "pict" => {
                self.alpha_shown = None;
                self.change(|i| {
                    let a = resample(i, img.w, img.h);
                    Image { w: img.w, h: img.h, px: img.px.iter().zip(&a.px).map(|(p, a)| [p[0], p[1], p[2], a[3]]).collect() }
                });
            }
            "alpha" => {
                self.alpha_shown = None;
                self.change(|i| with_alpha(i, &img));
            }
            _ => self.add(name.to_string(), img),
        }
    }

    /// Open List: its pictures go behind the ones there are (0x4cfa00).
    pub fn append(&mut self, more: Vec<Pict>) {
        self.list.extend(more);
        if self.sel.is_none() && !self.list.is_empty() {
            self.choose(Some(0));
        }
    }

    pub fn rename(&mut self, name: &str) {
        if let Some(p) = self.sel.and_then(|k| self.list.get_mut(k)).filter(|_| !name.is_empty()) {
            p.name = name.to_string();
        }
    }

    pub fn key(&mut self, key: DlgKey) -> LabResult {
        if key == DlgKey::Enter { LabResult::Ok } else { LabResult::None }
    }

    /// A button or cell by its name, for scripts.
    pub fn click(&mut self, name: &str) -> LabResult {
        let r = self.el(name);
        let p = self.press((r.0 + r.2) / 2, (r.1 + r.3) / 2);
        if self.held.is_some() { self.release() } else { p }
    }
}

