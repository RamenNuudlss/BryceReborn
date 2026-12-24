//! Quick texture editor (edit3dtexture.dat), opened by a Materials Lab tray's edit button: a
//! preview, the three colours of components A–C and of the result, turbulence and complexity
//! steps, randomize, and saving the texture as a named preset (with the save and replace
//! sub-dialogs of the same file). Art comes from the user's install at runtime.

use crate::numbox::{DlgKey, EditBox, Rule};
use crate::matlab::LabResult;
use reborn_core::bnoise::Perm;
use reborn_core::btexture::Texture;
use reborn_core::glam::Vec3;
use reborn_core::picture::Image;
use reborn_core::ui::{blit, UiFile};
use std::sync::Arc;

pub const W: i32 = 214;
pub const H: i32 = 225;

/// Which sub-dialog is up over the editor.
#[derive(Clone, PartialEq)]
pub enum Sub {
    None,
    /// Save: typing the preset name.
    Save(EditBox),
    /// Replace: a preset with this name exists.
    Replace(String),
}

pub struct QuickTex {
    ui: UiFile,
    background: Image,
    pub tex: Texture,
    perm: Arc<Perm>,
    preview: Option<Image>,
    pub name: String,
    pub sub: Sub,
    pub colordlg: Option<(usize, usize, crate::colordlg::ColorDialog)>,
    bryce: std::path::PathBuf,
    status: String,
}

impl QuickTex {
    pub fn open(bryce: &std::path::Path, tex: &Texture, perm: Arc<Perm>, name: &str) -> Option<QuickTex> {
        let ui = UiFile::load(&bryce.join("Data").join("edit3dtexture.dat")).ok()?;
        let mut bg = Image { w: W as usize, h: H as usize, px: vec![[150, 150, 150, 255]; (W * H) as usize] };
        for n in ["edit 3dtexture title", "edit 3dtexture preview bk", "controls background", "components background"] {
            if let (Some(e), Some(i)) = (ui.elements.iter().find(|e| e.name == n), ui.images.get(n)) {
                reborn_core::ui::copy_art(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top);
            }
        }
        for (b, face) in [("ok", "ok normal"), ("cancel", "cancel normal")] {
            if let (Some(e), Some(i)) = (ui.elements.iter().find(|e| e.name == b), ui.images.get(face)) {
                blit(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top);
            }
        }
        let mut q = QuickTex { ui, background: bg, tex: tex.clone(), perm, preview: None, name: name.to_string(), sub: Sub::None, colordlg: None, bryce: bryce.to_path_buf(), status: String::new() };
        q.update_preview();
        Some(q)
    }

    fn el(&self, n: &str) -> (i32, i32, i32, i32) {
        self.ui.elements.iter().find(|e| e.name == n).map_or((0, 0, 0, 0), |e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    /// Sub-dialogs sit centred over the editor; their elements are relative to their own corner.
    fn sub_origin(&self) -> (i32, i32) {
        match self.sub {
            Sub::Save(_) => ((W - 250) / 2, (H - 90) / 2),
            Sub::Replace(_) => ((W - 295) / 2, (H - 112) / 2),
            Sub::None => (0, 0),
        }
    }

    fn sub_el(&self, n: &str) -> (i32, i32, i32, i32) {
        let (dx, dy) = self.sub_origin();
        let r = self.el(n);
        (r.0 + dx, r.1 + dy, r.2 + dx, r.3 + dy)
    }

    pub fn update_preview(&mut self) {
        let r = self.el("texture preview");
        let n = (r.2 - r.0).max(8) as usize;
        let g = reborn_core::btexture::Globals { g358: 0.0, g500: 0.0, g388: 1.0 };
        let px = (0..n * n)
            .map(|i| {
                let (u, v) = ((i % n) as f64 / n as f64 * 4.0, (i / n) as f64 / n as f64 * 4.0);
                let (val, col) = self.tex.eval(&self.perm, [u, v, 0.37], &g);
                if self.tex.colour_known() {
                    [col[2], col[1], col[0], 255]
                } else {
                    let c = (val.clamp(0.0, 1.0) * 255.0) as u8;
                    [c, c, c, 255]
                }
            })
            .collect();
        self.preview = Some(Image { w: n, h: n, px });
    }

    /// Colour j of component k (0..2 = A..C, 3 = the result), [b, g, r] in the model.
    fn colour(&self, k: usize, j: usize) -> Option<[u8; 3]> {
        if k == 3 {
            Some(self.tex.colour.c[j])
        } else {
            self.tex.comps.get(k).filter(|_| k < self.tex.ncomp).map(|c| c.colour.c[j])
        }
    }

    pub fn set_colour(&mut self, k: usize, j: usize, c: Vec3) {
        let b = [(c.z * 255.0) as u8, (c.y * 255.0) as u8, (c.x * 255.0) as u8];
        if k == 3 {
            self.tex.colour.c[j] = b;
            if self.tex.colour.mode == 0 {
                self.tex.colour.mode = 4;
            }
        } else if k < self.tex.ncomp {
            self.tex.comps[k].colour.c[j] = b;
        }
        self.update_preview();
    }

    fn el_name(k: usize, j: usize) -> String {
        if k == 3 {
            format!("global component {j}")
        } else {
            format!("component {}{j}", ["a", "b", "c"][k])
        }
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4])) {
        reborn_core::ui::copy_art(px, w, h, &self.background, ox, oy);
        let fill = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), c: [u8; 4]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = c;
                }
            }
        };
        if let Some(p) = &self.preview {
            let r = self.el("texture preview");
            blit(px, w, h, p, ox + r.0, oy + r.1);
        }
        for k in 0..4 {
            for j in 0..3 {
                if let Some(c) = self.colour(k, j) {
                    let r = self.el(&Self::el_name(k, j));
                    fill(px, (r.0 + 2, r.1 + 2, r.2 - 2, r.3 - 2), [c[2], c[1], c[0], 255]);
                }
            }
        }
        let r = self.el("texture name");
        fill(px, (r.0 + 2, r.1 + 2, r.2 - 2, r.3 - 2), [235, 235, 235, 255]);
        text(px, ox + r.0 + 5, oy + r.1 + 5, &self.name.chars().take(19).collect::<String>(), [0, 0, 0, 255]);
        let r = self.el("controls background");
        let c0 = self.tex.comps.first();
        text(px, ox + r.0 + 3, oy + r.1 + 6, &format!("Turb {:.2}", c0.map_or(0.0, |c| c.turb)), [20, 20, 20, 255]);
        text(px, ox + r.0 + 3, oy + r.1 + 20, &format!("Oct {}", c0.map_or(0, |c| c.octaves)), [20, 20, 20, 255]);
        text(px, ox + 4, oy + 22, &self.status, [20, 20, 20, 255]);
        // Sub-dialogs.
        match &self.sub {
            Sub::None => {}
            Sub::Save(_) | Sub::Replace(_) => {
                let t = match &self.sub {
                    Sub::Save(b) => b.text(),
                    Sub::Replace(t) => t.clone(),
                    Sub::None => String::new(),
                };
                let replace = matches!(self.sub, Sub::Replace(_));
                let (dx, dy) = self.sub_origin();
                let (sw, sh) = if replace { (295, 112) } else { (250, 90) };
                fill(px, (dx, dy, dx + sw, dy + sh), [70, 70, 70, 255]);
                fill(px, (dx + 1, dy + 1, dx + sw - 1, dy + sh - 1), [228, 226, 220, 255]);
                let bar = self.sub_el(if replace { "replace color bar" } else { "save color bar" });
                fill(px, bar, [92, 96, 110, 255]);
                for (b, face) in [(if replace { "replace ok" } else { "save ok" }, "ok normal"), (if replace { "replace cancel" } else { "save cancel" }, "cancel normal")] {
                    let r = self.sub_el(b);
                    if let Some(i) = self.ui.images.get(face) {
                        blit(px, w, h, i, ox + r.0, oy + r.1);
                    }
                }
                if replace {
                    let r1 = self.sub_el("replace info text 1");
                    text(px, ox + r1.0, oy + r1.1 + 4, &format!("A texture named \"{}\"", t.chars().take(16).collect::<String>()), [0, 0, 0, 255]);
                    text(px, ox + r1.0, oy + r1.1 + 18, "already exists.", [0, 0, 0, 255]);
                    let r2 = self.sub_el("replace info text 2");
                    text(px, ox + r2.0, oy + r2.1 + 4, "Replace it?", [0, 0, 0, 255]);
                } else {
                    let ri = self.sub_el("save info text");
                    text(px, ox + ri.0, oy + ri.1 + 6, "Save texture as:", [0, 0, 0, 255]);
                    let rb = self.sub_el("save text border");
                    fill(px, rb, [40, 40, 40, 255]);
                    let rt = self.sub_el("save text edit");
                    fill(px, rt, [255, 255, 255, 255]);
                    text(px, ox + rt.0 + 2, oy + rt.1 + 2, &format!("{t}_"), [0, 0, 0, 255]);
                }
            }
        }
        if let Some((_, _, d)) = &self.colordlg {
            d.draw(px, w, h, ox + (W - d.w) / 2, oy + (H - d.h) / 2, text);
        }
    }

    fn step_all(&mut self, mut f: impl FnMut(&mut reborn_core::btexture::Component)) {
        let n = self.tex.ncomp;
        for c in self.tex.comps.iter_mut().take(n) {
            f(c);
        }
        self.update_preview();
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
        if let Some((_, _, d)) = &mut self.colordlg {
            let (dx, dy) = ((W - d.w) / 2, (H - d.h) / 2);
            let r = d.press(x - dx, y - dy);
            return self.color_result(r);
        }
        match self.sub.clone() {
            Sub::Save(t) => {
                if inside(self.sub_el("save ok")) {
                    return self.confirm_save(&t.text());
                }
                if inside(self.sub_el("save cancel")) {
                    self.sub = Sub::None;
                }
                return LabResult::Redraw;
            }
            Sub::Replace(t) => {
                if inside(self.sub_el("replace ok")) {
                    self.write(&t);
                } else if inside(self.sub_el("replace cancel")) {
                    self.sub = Sub::Save(EditBox::new(&t, Rule::Text).long(63));
                    return LabResult::Redraw;
                }
                self.sub = Sub::None;
                return LabResult::Redraw;
            }
            Sub::None => {}
        }
        if inside(self.el("ok")) {
            return LabResult::Ok;
        }
        if inside(self.el("cancel")) {
            return LabResult::Cancel;
        }
        if inside(self.el("texture name")) {
            self.sub = Sub::Save(EditBox::new("", Rule::Text).long(63));
            return LabResult::Redraw;
        }
        for k in 0..4 {
            for j in 0..3 {
                if inside(self.el(&Self::el_name(k, j))) {
                    if let Some(c) = self.colour(k, j) {
                        let col = Vec3::new(c[2] as f32, c[1] as f32, c[0] as f32) / 255.0;
                        self.colordlg = crate::colordlg::ColorDialog::open(&self.bryce, col).map(|d| (k, j, d));
                    }
                    return LabResult::Redraw;
                }
            }
        }
        if inside(self.el("turbulence +")) {
            self.step_all(|c| c.turb = (c.turb + 0.1).min(4.0));
        } else if inside(self.el("turbulence -")) {
            self.step_all(|c| c.turb = (c.turb - 0.1).max(0.0));
        } else if inside(self.el("complexity +")) {
            self.step_all(|c| c.octaves = (c.octaves + 1).min(12));
        } else if inside(self.el("complexity -")) {
            self.step_all(|c| c.octaves = c.octaves.saturating_sub(1).max(1));
        } else if inside(self.el("randomize")) {
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(5, |d| d.subsec_nanos() as u64);
            let mut r = reborn_core::noise::Rng::new(seed);
            self.step_all(|c| {
                let s = 1.0 + r.next_f32() as f64 * 6.0;
                c.m = [s, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, s];
                c.turb = r.next_f32() as f64 * 0.6;
                c.octaves = 1 + (r.next_u64() % 8) as u32;
            });
        } else {
            return LabResult::None;
        }
        LabResult::Redraw
    }

    fn confirm_save(&mut self, t: &str) -> LabResult {
        let name = crate::texio::safe_name(t);
        if name.is_empty() {
            return LabResult::Redraw;
        }
        if crate::texio::exists(&name) {
            self.sub = Sub::Replace(name);
        } else {
            self.write(&name);
            self.sub = Sub::None;
        }
        LabResult::Redraw
    }

    fn write(&mut self, name: &str) {
        match crate::texio::save(name, &self.tex) {
            Ok(()) => {
                self.name = name.to_string();
                self.status = format!("Saved {name}");
            }
            Err(e) => self.status = format!("Save failed: {e}"),
        }
    }

    fn color_result(&mut self, r: crate::colordlg::ColorResult) -> LabResult {
        use crate::colordlg::ColorResult;
        match r {
            ColorResult::None => LabResult::None,
            ColorResult::Redraw => LabResult::Redraw,
            ColorResult::Ok(c) => {
                if let Some((k, j, _)) = self.colordlg.take() {
                    self.set_colour(k, j, c);
                }
                LabResult::Redraw
            }
            ColorResult::Cancel => {
                self.colordlg = None;
                LabResult::Redraw
            }
        }
    }

    pub fn key(&mut self, key: DlgKey) -> LabResult {
        let enter = key == DlgKey::Enter;
        if let Some((_, _, d)) = &mut self.colordlg {
            let r = d.key(key);
            return self.color_result(r);
        }
        match &mut self.sub {
            Sub::Save(t) => {
                if enter {
                    let t = t.text();
                    return self.confirm_save(&t);
                }
                if let DlgKey::Edit(k) = key {
                    t.key(k);
                }
                LabResult::Redraw
            }
            Sub::Replace(t) => {
                if enter {
                    let t = t.clone();
                    self.write(&t);
                    self.sub = Sub::None;
                }
                LabResult::Redraw
            }
            Sub::None if enter => LabResult::Ok,
            Sub::None => LabResult::None,
        }
    }

    /// Scripts: click an element by name; sub-dialog elements are placed over the editor.
    pub fn click(&mut self, name: &str) -> LabResult {
        let r = if name.starts_with("save ") || name.starts_with("replace ") { self.sub_el(name) } else { self.el(name) };
        self.press((r.0 + r.2) / 2, (r.1 + r.3) / 2)
    }
}
