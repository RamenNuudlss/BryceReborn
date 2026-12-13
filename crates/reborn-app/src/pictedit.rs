//! 2D picture editor (Objects ▸ Edit 2d Pictures…, picttextures.dat): a picture, its alpha
//! and the combined result, each with load / copy / paste (black, white and invert for the
//! alpha), and a library grid of pictures kept in the user's Bryce Reborn settings folder
//! (Pictures/*.png) with open / save list, rename and delete. OK puts the result on the
//! selected object as a picture texture. Art comes from the user's install at runtime.

use crate::matlab::LabResult;
use reborn_core::picture::Image;
use reborn_core::ui::{blit, UiFile};

pub const W: i32 = 640;
pub const H: i32 = 480;
const GRID: (i32, i32) = (70, 242);
const SCROLL: (i32, i32) = (575, 233);
const COLS: usize = 10;
const ROWS: usize = 3;

pub struct PictEdit {
    ui: UiFile,
    background: Image,
    pub pict: Option<Image>,
    pub alpha: Option<Image>,
    pub library: Vec<(String, Image)>,
    pub selected: Option<usize>,
    top: usize,
    clip: Option<Image>,
    /// Asks the app for a file: "pict", "alpha", "total" or "list".
    pub want_load: Option<String>,
    renaming: Option<String>,
    status: String,
}

/// A picture's alpha plane as a grey picture.
fn mask(i: &Image) -> Image {
    Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[3], p[3], p[3], 255]).collect() }
}

fn opaque(i: &Image) -> Image {
    Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() }
}

pub fn folder() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("REBORN_PICTURES") {
        return p.into();
    }
    crate::texio::folder().parent().map(|p| p.join("Pictures")).unwrap_or_else(|| "Pictures".into())
}

fn scaled(img: &Image, n: usize) -> Image {
    let px = (0..n * n).map(|i| img.px[((i / n) * img.h / n).min(img.h - 1) * img.w + ((i % n) * img.w / n).min(img.w - 1)]).collect();
    Image { w: n, h: n, px }
}

fn solid(v: u8) -> Image {
    Image { w: 64, h: 64, px: vec![[v, v, v, 255]; 64 * 64] }
}

/// Lay an opaque square picture into the window the way the original shows its previews and
/// library cells: d + ((s - d) * 255 >> 8), a level under the picture's own value wherever
/// it is brighter than the window art beneath, except in the last four columns, which carry
/// the picture's values unchanged (real/prims1 s7: the default picture's three previews, 128
/// px, and its library cell, 48 px; the alpha preview's white reads 254 and, in columns 124
/// to 127, 255). The same four-column tail shows in the dialog shadows (see `drop_shadow`).
fn put(px: &mut [[u8; 4]], w: usize, h: usize, img: &Image, x: i32, y: i32) {
    for iy in 0..img.h {
        for ix in 0..img.w {
            let (dx, dy) = (x + ix as i32, y + iy as i32);
            if dx < 0 || dy < 0 || dx as usize >= w || dy as usize >= h {
                continue;
            }
            let (s, d) = (img.px[iy * img.w + ix], &mut px[dy as usize * w + dx as usize]);
            for c in 0..3 {
                d[c] = if ix + 4 >= img.w { s[c] } else { (d[c] as i32 + (((s[c] as i32 - d[c] as i32) * 255) >> 8)) as u8 };
            }
        }
    }
}

/// The picture where its alpha is black, nothing where it is white: in the original's default
/// picture the alpha is white around the figure and black on it, and the result shows the
/// figure over the checkerboard (real/prims1 s7). REBORN_PE_ALPHA_OLD: white keeps the
/// picture, as before.
pub fn combine(p: &Image, a: Option<&Image>) -> Image {
    let Some(a) = a else { return Image { w: p.w, h: p.h, px: p.px.clone() } };
    let px = (0..p.w * p.h)
        .map(|i| {
            let (x, y) = (i % p.w, i / p.w);
            let q = a.px[(y * a.h / p.h).min(a.h - 1) * a.w + (x * a.w / p.w).min(a.w - 1)];
            let k = (q[0] as u32 + q[1] as u32 + q[2] as u32) as f32 / 765.0;
            let k = if reborn_core::envflag::flag("REBORN_PE_ALPHA_OLD") { k } else { 1.0 - k };
            let c = p.px[i];
            [(c[0] as f32 * k) as u8, (c[1] as f32 * k) as u8, (c[2] as f32 * k) as u8, (k * 255.0) as u8]
        })
        .collect();
    Image { w: p.w, h: p.h, px }
}

impl PictEdit {
    pub fn open(bryce: &std::path::Path, pict: Option<Image>, load_image: &dyn Fn(&std::path::Path) -> Option<Image>) -> Option<PictEdit> {
        let ui = UiFile::load(&bryce.join("Data").join("picttextures.dat")).ok()?;
        let mut bg = Image { w: W as usize, h: H as usize, px: vec![[60, 60, 60, 255]; (W * H) as usize] };
        if let Some(i) = ui.images.get("picttextures background") {
            reborn_core::ui::copy_art(&mut bg.px, bg.w, bg.h, i, 0, 0);
        }
        let mut library: Vec<(String, Image)> = std::fs::read_dir(folder())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some((e.path().file_stem()?.to_string_lossy().into_owned(), load_image(&e.path())?)))
            .collect();
        library.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        // The original's list starts with its own picture, "four legged dude" of this file
        // (238 x 238, the gold figure of the Create palette's icon): opened from a new
        // document's 2D Picture icon it sits in the first cell, framed, and fills the three
        // previews (real/prims1 s7). It has no name here and is never written to the folder.
        // REBORN_PE_NODEFAULT: the folder's pictures only, as before.
        let (mut pict, mut alpha, mut selected) = (pict, None, None);
        if let Some(d) = ui.images.get("four legged dude").filter(|_| !reborn_core::envflag::flag("REBORN_PE_NODEFAULT")) {
            library.insert(0, (String::new(), (**d).clone()));
            if pict.is_none() {
                (pict, alpha, selected) = (Some(opaque(d)), Some(mask(d)), Some(0));
            }
        }
        // The line at the bottom left is empty the first time the window opens and reads
        // "1 Image" the second time (real/prims1 s7, real/pict_c_ok s1 against s4). The word
        // for other counts was not seen; "Images" is assumed. REBORN_PE_NOCOUNT: always empty.
        static OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let status = if OPENED.swap(true, std::sync::atomic::Ordering::Relaxed) && !reborn_core::envflag::flag("REBORN_PE_NOCOUNT") {
            format!("{} Image{}", library.len(), if library.len() == 1 { "" } else { "s" })
        } else {
            String::new()
        };
        Some(PictEdit { ui, background: bg, pict, alpha, library, selected, top: 0, clip: None, want_load: None, renaming: None, status })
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

    pub fn total(&self) -> Option<Image> {
        self.pict.as_ref().map(|p| combine(p, self.alpha.as_ref()))
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ftext: crate::attrs::FText) {
        reborn_core::ui::copy_art(px, w, h, &self.background, ox, oy);
        if reborn_core::envflag::flag("REBORN_PE_OLDDRAW") {
            self.draw_old(px, w, h, ox, oy);
        } else {
            // The buttons' resting pictures: Load, Copy and Paste for each of the three
            // (plain, "a" and "c" pictures), black and white dots for the picture and the
            // alpha, and the alpha's invert (real/prims1 s7; ours drew none of them).
            for (part, suffix) in [("pict", ""), ("alpha", " a"), ("total", " c")] {
                for b in ["load", "copy", "paste", "invert", "black", "white"] {
                    let name = if matches!(b, "load" | "copy" | "paste") { format!("{b} normal{suffix}") } else if part == "alpha" && b != "invert" { format!("{b} normal a") } else { format!("{b} normal") };
                    let r = self.el(&format!("{part} {b}"));
                    if let (Some(img), true) = (self.ui.images.get(&name), r.2 > r.0) {
                        // Their solid pixels are the pictures' own values, like the chiclets':
                        // blended at 255 of 256 the ink came out a level dim (928 + 991
                        // pixels). REBORN_PE_BTNBLEND: blended, as before.
                        if reborn_core::envflag::flag("REBORN_PE_BTNBLEND") {
                            blit(px, w, h, img, ox + r.0, oy + r.1);
                        } else {
                            reborn_core::ui::blit_exact255(px, w, h, img, ox + r.0, oy + r.1);
                        }
                    }
                }
            }
            let side = |n: &str| {
                let r = self.el(n);
                ((r.2 - r.0) as usize, ox + r.0, oy + r.1)
            };
            if let Some(p) = &self.pict {
                let (n, x, y) = side("pict preview");
                put(px, w, h, &opaque(&scaled(p, n)), x, y);
                // The result over a checkerboard of 8 px squares, 192 and 255, dark first:
                // (p * (255 - a) + c * a + 255) >> 8 with a the alpha's brightness. Measured
                // on the default picture: 123 of the 16,384 pixels come out one level off
                // along the figure's soft edge, the rest exact.
                let (n, x, y) = side("total preview");
                let (ps, al) = (scaled(p, n), self.alpha.as_ref().map(|a| scaled(a, n)));
                let t = Image {
                    w: n,
                    h: n,
                    px: (0..n * n)
                        .map(|i| {
                            let a = al.as_ref().map_or(0, |a| (a.px[i][0] as u32 + a.px[i][1] as u32 + a.px[i][2] as u32) / 3);
                            let c = if ((i % n) / 8 + (i / n) / 8) % 2 == 0 { 192 } else { 255 };
                            let v = |k: usize| ((ps.px[i][k] as u32 * (255 - a) + c * a + 255) >> 8) as u8;
                            [v(0), v(1), v(2), 255]
                        })
                        .collect(),
                };
                put(px, w, h, &t, x, y);
            }
            if let Some(a) = &self.alpha {
                let (n, x, y) = side("alpha preview");
                put(px, w, h, &opaque(&scaled(a, n)), x, y);
            }
            for k in 0..COLS * ROWS {
                let Some((_, img)) = self.library.get(self.top * COLS + k) else { break };
                let (n, x, y) = side(&format!("grid {k}"));
                let mut cell = opaque(&scaled(img, n));
                // The chosen cell has a red line round its edge.
                if self.selected == Some(self.top * COLS + k) {
                    for i in 0..n * n {
                        if i % n == 0 || i % n == n - 1 || i / n == 0 || i / n == n - 1 {
                            cell.px[i] = [255, 0, 0, 255];
                        }
                    }
                }
                put(px, w, h, &cell, x, y);
            }
        }
        let r = self.el("status text");
        let s = match &self.renaming {
            Some(t) => format!("Name: {t}_"),
            None => self.status.clone(),
        };
        // In the file's own style for the line where it has one (the original's "1 Image").
        // REBORN_PE_OLDTEXT: the plain text, as before.
        let (sx, sy) = std::env::var("REBORN_PE_TEXTSHIFT").ok().and_then(|v| v.split_once(',').map(|(a, b)| (a.parse().unwrap_or(0), b.parse().unwrap_or(0)))).unwrap_or((0, 0));
        match self.ui.styles.get("status text").filter(|_| self.renaming.is_none() && !reborn_core::envflag::flag("REBORN_PE_OLDTEXT")) {
            Some(st) => {
                ftext(px, [ox + r.0 + sx, oy + r.1 + sy, ox + r.2, oy + r.3], &s, &st.font, st.size, st.argb, 0);
            }
            None => text(px, ox + r.0, oy + r.1 + 4, &s, [230, 230, 230, 255]),
        }
    }

    /// The previews and cells as drawn before (REBORN_PE_OLDDRAW).
    fn draw_old(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32) {
        for (n, img) in [("pict preview", self.pict.clone()), ("alpha preview", self.alpha.clone()), ("total preview", self.total())] {
            if let Some(img) = img {
                let r = self.el(n);
                blit(px, w, h, &opaque(&scaled(&img, (r.2 - r.0) as usize)), ox + r.0, oy + r.1);
            }
        }
        for k in 0..COLS * ROWS {
            let Some((_, img)) = self.library.get(self.top * COLS + k) else { break };
            let r = self.el(&format!("grid {k}"));
            blit(px, w, h, &opaque(&scaled(img, (r.2 - r.0) as usize)), ox + r.0, oy + r.1);
            if self.selected == Some(self.top * COLS + k) {
                for x in r.0..r.2 {
                    for y in [r.1, r.3 - 1] {
                        let (dx, dy) = (ox + x, oy + y);
                        if dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h {
                            px[dy as usize * w + dx as usize] = [255, 200, 40, 255];
                        }
                    }
                }
            }
        }
    }

    fn rows(&self) -> usize {
        self.library.len().div_ceil(COLS)
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
        if self.renaming.is_some() {
            self.commit_rename();
        }
        if inside(self.el("ok")) {
            return LabResult::Ok;
        }
        if inside(self.el("cancel")) {
            return LabResult::Cancel;
        }
        let pressed = |n: &str| inside(self.el(n));
        if pressed("pict load") || pressed("alpha load") || pressed("total load") {
            self.want_load = Some(if pressed("pict load") { "pict" } else if pressed("alpha load") { "alpha" } else { "total" }.into());
        } else if pressed("pict copy") {
            self.clip = self.pict.clone();
        } else if pressed("alpha copy") {
            self.clip = self.alpha.clone();
        } else if pressed("total copy") {
            self.clip = self.total();
        } else if pressed("pict paste") || pressed("total paste") {
            if let Some(c) = self.clip.clone() {
                self.pict = Some(c);
            }
        } else if pressed("alpha paste") {
            self.alpha = self.clip.clone().or(self.alpha.take());
        } else if pressed("pict black") || pressed("pict white") {
            self.pict = Some(solid(if pressed("pict white") { 255 } else { 0 }));
        } else if pressed("alpha black") || pressed("alpha white") {
            self.alpha = Some(solid(if pressed("alpha white") { 255 } else { 0 }));
        } else if pressed("alpha invert") {
            let base = self.alpha.take().unwrap_or_else(|| solid(255));
            self.alpha = Some(Image { w: base.w, h: base.h, px: base.px.iter().map(|p| [255 - p[0], 255 - p[1], 255 - p[2], 255]).collect() });
        } else if pressed("open list") {
            self.want_load = Some("list".into());
        } else if pressed("save list") {
            self.save_list();
        } else if pressed("rename pict") {
            if self.selected.is_some() {
                self.renaming = Some(String::new());
            }
        } else if pressed("delete pict") {
            if let Some(k) = self.selected.take() {
                if k < self.library.len() {
                    let (n, _) = self.library.remove(k);
                    if !n.is_empty() {
                        std::fs::remove_file(folder().join(format!("{n}.png"))).ok();
                    }
                    self.status = format!("Deleted {n}");
                }
            }
        } else if pressed("scroll up arrow") {
            self.top = self.top.saturating_sub(1);
        } else if pressed("scroll down arrow") || pressed("scroll knob") || pressed("scroll bar") {
            self.top = (self.top + 1).min(self.rows().saturating_sub(ROWS));
        } else {
            for k in 0..COLS * ROWS {
                if inside(self.el(&format!("grid {k}"))) {
                    let i = self.top * COLS + k;
                    if let Some((n, img)) = self.library.get(i).cloned() {
                        // Pick: becomes the current picture (and is added on Save List).
                        self.selected = Some(i);
                        if n.is_empty() {
                            self.alpha = Some(mask(&img));
                        }
                        self.pict = Some(opaque(&img));
                        self.status = n;
                    } else if let Some(t) = self.total() {
                        // An empty cell stores the current result.
                        let n = format!("Picture {}", self.library.len() + 1);
                        self.library.push((n.clone(), t));
                        self.selected = Some(self.library.len() - 1);
                        self.status = format!("Added {n}");
                    }
                    return LabResult::Redraw;
                }
            }
            return LabResult::None;
        }
        LabResult::Redraw
    }

    fn save_list(&mut self) {
        let d = folder();
        if let Err(e) = std::fs::create_dir_all(&d) {
            self.status = format!("Save failed: {e}");
            return;
        }
        let mut n = 0;
        for (name, img) in self.library.iter().filter(|(n, _)| !n.is_empty()) {
            if crate::write_png(&d.join(format!("{}.png", crate::texio::safe_name(name))), img.w, img.h, &img.px.iter().flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<u8>>()).is_ok() {
                n += 1;
            }
        }
        self.status = format!("Saved {n} pictures");
    }

    fn commit_rename(&mut self) {
        let (Some(t), Some(k)) = (self.renaming.take(), self.selected) else { return };
        let t = crate::texio::safe_name(&t);
        if t.is_empty() || k >= self.library.len() || self.library[k].0.is_empty() {
            return;
        }
        let old = std::mem::replace(&mut self.library[k].0, t.clone());
        let (a, b) = (folder().join(format!("{old}.png")), folder().join(format!("{t}.png")));
        if a.exists() {
            std::fs::rename(a, b).ok();
        }
        self.status = format!("Renamed to {t}");
    }

    pub fn key(&mut self, s: &str, enter: bool, backspace: bool) -> LabResult {
        let Some(t) = &mut self.renaming else {
            return if enter { LabResult::Ok } else { LabResult::None };
        };
        if enter {
            self.commit_rename();
        } else if backspace {
            t.pop();
        } else {
            t.push_str(s);
        }
        LabResult::Redraw
    }

    /// An image the app loaded for `which` ("pict", "alpha", "total"; "list" adds every image
    /// of the chosen file's folder to the library).
    pub fn loaded(&mut self, which: &str, name: &str, img: Image) {
        match which {
            "alpha" => self.alpha = Some(img),
            "list" => self.library.push((name.to_string(), img)),
            _ => {
                self.pict = Some(img);
                if which == "total" {
                    self.alpha = None;
                }
            }
        }
    }

    pub fn click(&mut self, name: &str) -> LabResult {
        let r = self.el(name);
        self.press((r.0 + r.2) / 2, (r.1 + r.3) / 2)
    }

    pub fn type_name(&mut self, t: &str) {
        self.renaming = Some(t.to_string());
        self.commit_rename();
    }
}
