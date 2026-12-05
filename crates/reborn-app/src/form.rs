//! Generic dialog over one of Bryce's dialog .dat files (Document Setup, Animation Setup,
//! Multi-Replicate, Preferences): the art and every element's rectangle come from the user's
//! own install at runtime; this file only knows which elements are number fields, check boxes
//! and the OK / Cancel buttons.

use crate::matlab::LabResult;
use reborn_core::picture::Image;
use reborn_core::ui::{blit, UiFile};

pub struct Form {
    ui: UiFile,
    background: Image,
    pub w: i32,
    pub h: i32,
    /// Number fields: (element name, value).
    pub fields: Vec<(String, f32)>,
    /// Labels drawn inside elements whose text the original program generated: (element, text).
    pub labels: Vec<(String, String)>,
    /// Text fields: (element name, text).
    pub texts: Vec<(String, String)>,
    /// Check boxes / radio choices: (element name, on).
    pub checks: Vec<(String, bool)>,
    /// Groups of check names that act as radio buttons (one on at a time).
    radios: Vec<Vec<String>>,
    /// Clickable elements that are neither fields nor checks (presets); a click is left in `fired`.
    pub actions: Vec<String>,
    pub fired: Option<String>,
    /// Linking / Animation tabs (Camera dialog).
    pub tabs: Option<crate::tabs::Tabs>,
    ok: String,
    cancel: String,
    editing: Option<(usize, String)>,
}

fn opaque(i: &Image) -> Image {
    Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() }
}

impl Form {
    /// `fields` and `checks` name elements of `file`; `radios` lists exclusive check groups.
    pub fn open(bryce: &std::path::Path, file: &str, fields: &[(&str, f32)], checks: &[(&str, bool)], radios: &[&[&str]]) -> Option<Form> {
        Self::open_skipping(bryce, file, fields, checks, radios, &[])
    }

    /// As `open`, leaving out the art of elements whose names start with any of `skip` (the other
    /// tabs of a tabbed dialog).
    pub fn open_skipping(bryce: &std::path::Path, file: &str, fields: &[(&str, f32)], checks: &[(&str, bool)], radios: &[&[&str]], skip: &[&str]) -> Option<Form> {
        let ui = UiFile::load(&bryce.join("Data").join(file)).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        // Size: the union of every element's rectangle.
        let (mut w, mut h) = (40, 40);
        for e in ui.elements.iter().skip(1).filter(|e| !skip.iter().any(|p| e.name.starts_with(p))) {
            w = w.max(e.rect.right);
            h = h.max(e.rect.bottom);
        }
        let mut bg = Image { w: w as usize, h: h as usize, px: vec![[200, 200, 200, 255]; (w * h) as usize] };
        // Panels first (backgrounds, titles, strips), then button faces on top.
        let mut panels: Vec<_> = ui.elements.iter().skip(1).filter(|e| !skip.iter().any(|p| e.name.starts_with(p))).filter_map(|e| ui.images.get(&e.name).map(|i| (e, i))).collect();
        panels.sort_by_key(|(e, _)| -(e.rect.width() * e.rect.height()));
        for (e, i) in panels {
            blit(&mut bg.px, bg.w, bg.h, &opaque(i), e.rect.left, e.rect.top);
        }
        let find = |names: &[&str]| names.iter().find(|n| ui.elements.iter().any(|e| e.name == **n)).map(|s| s.to_string()).unwrap_or_default();
        let ok = find(&["ok", "ok button"]);
        let cancel = find(&["cancel", "cancel button"]);
        for (b, face) in [(&ok, "ok normal"), (&cancel, "cancel normal")] {
            if let (Some(e), Some(i)) = (ui.elements.iter().find(|e| &e.name == b), ui.images.get(face)) {
                if !ui.images.contains_key(b.as_str()) {
                    blit(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top);
                }
            }
        }
        Some(Form {
            ui,
            background: bg,
            w,
            h,
            fields: fields.iter().map(|(n, v)| (n.to_string(), *v)).collect(),
            texts: Vec::new(),
            labels: Vec::new(),
            checks: checks.iter().map(|(n, v)| (n.to_string(), *v)).collect(),
            radios: radios.iter().map(|g| g.iter().map(|s| s.to_string()).collect()).collect(),
            actions: Vec::new(),
            fired: None,
            tabs: None,
            ok,
            cancel,
            editing: None,
        })
    }

    fn rect(&self, name: &str) -> Option<(i32, i32, i32, i32)> {
        self.ui.elements.iter().find(|e| e.name == name).map(|e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    pub fn get(&self, name: &str) -> f32 {
        self.fields.iter().find(|(n, _)| n == name).map_or(0.0, |f| f.1)
    }

    pub fn set(&mut self, name: &str, v: f32) {
        if let Some(f) = self.fields.iter_mut().find(|(n, _)| n == name) {
            f.1 = v;
        }
    }

    pub fn check(&self, name: &str) -> bool {
        self.checks.iter().any(|(n, v)| n == name && *v)
    }

    /// Turn a check on or off (radio groups switch their other members off).
    pub fn set_check(&mut self, name: &str, on: bool) {
        if on {
            if let Some(g) = self.radios.iter().find(|g| g.iter().any(|n| n == name)).cloned() {
                for c in self.checks.iter_mut().filter(|(n, _)| g.contains(n)) {
                    c.1 = false;
                }
            }
        }
        if let Some(c) = self.checks.iter_mut().find(|(n, _)| n == name) {
            c.1 = on;
        }
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4])) {
        blit(px, w, h, &self.background, ox, oy);
        if let Some(t) = &self.tabs {
            if t.draw(&self.ui, px, w, h, ox, oy, text, &|p, r, s, _f, _size, argb, _flags| {
                text(p, r[0], r[1] + 2, s, [(argb >> 16) as u8, (argb >> 8) as u8, argb as u8, 255]);
                true
            }) {
                return;
            }
        }
        let fill = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), c: [u8; 4]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = c;
                }
            }
        };
        for (i, (n, v)) in self.fields.iter().enumerate() {
            let Some(r) = self.rect(n) else { continue };
            let active = matches!(&self.editing, Some((k, _)) if *k == i);
            fill(px, r, if active { [255, 255, 255, 255] } else { [225, 225, 225, 255] });
            let s = match &self.editing {
                Some((k, t)) if *k == i => format!("{t}_"),
                _ if v.fract() == 0.0 => format!("{v:.0}"),
                _ => format!("{v:.2}"),
            };
            text(px, ox + r.0 + 2, oy + r.1 + (r.3 - r.1 - 8) / 2, &s, [0, 0, 0, 255]);
        }
        for (k, (n, t)) in self.texts.iter().enumerate() {
            let Some(r) = self.rect(n) else { continue };
            let active = matches!(&self.editing, Some((e, _)) if *e == 1000 + k);
            fill(px, r, if active { [255, 255, 255, 255] } else { [225, 225, 225, 255] });
            let s = match &self.editing {
                Some((e, t)) if *e == 1000 + k => format!("{t}_"),
                _ => t.clone(),
            };
            text(px, ox + r.0 + 2, oy + r.1 + (r.3 - r.1 - 8) / 2, &s, [0, 0, 0, 255]);
        }
        for (n, l) in &self.labels {
            if let Some(r) = self.rect(n) {
                text(px, ox + r.0 + 16, oy + r.1 + (r.3 - r.1 - 8) / 2, l, [40, 40, 40, 255]);
            }
        }
        for (n, on) in &self.checks {
            let Some(r) = self.rect(n) else { continue };
            // The box sits at the element's left edge; the rest of the element is its label.
            let s = (r.3 - r.1).min(12);
            let b = (r.0, r.1 + (r.3 - r.1 - s) / 2, r.0 + s, r.1 + (r.3 - r.1 + s) / 2);
            if *on {
                fill(px, (b.0 + 2, b.1 + 2, b.2 - 2, b.3 - 2), [0, 0, 0, 255]);
            }
        }
    }

    pub fn text(&self, name: &str) -> String {
        self.texts.iter().find(|(n, _)| n == name).map(|t| t.1.clone()).unwrap_or_default()
    }

    pub fn set_text(&mut self, name: &str, v: &str) {
        if let Some(t) = self.texts.iter_mut().find(|(n, _)| n == name) {
            t.1 = v.to_string();
        }
    }

    fn commit(&mut self) {
        if let Some((k, t)) = self.editing.take() {
            if k >= 1000 {
                if let Some(x) = self.texts.get_mut(k - 1000) {
                    x.1 = t;
                }
            } else if let Ok(v) = t.trim().parse::<f32>() {
                self.fields[k].1 = v;
            }
        }
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        let inside = |r: Option<(i32, i32, i32, i32)>| r.is_some_and(|r| x >= r.0 && x < r.2 && y >= r.1 && y < r.3);
        self.commit();
        if inside(self.rect(&self.ok)) {
            return LabResult::Ok;
        }
        if inside(self.rect(&self.cancel)) {
            return LabResult::Cancel;
        }
        if let Some(t) = &mut self.tabs {
            if t.press(&self.ui, x, y) {
                return LabResult::Redraw;
            }
        }
        for i in 0..self.fields.len() {
            if inside(self.rect(&self.fields[i].0)) {
                self.editing = Some((i, String::new()));
                return LabResult::Redraw;
            }
        }
        for k in 0..self.texts.len() {
            if inside(self.rect(&self.texts[k].0)) {
                self.editing = Some((1000 + k, self.texts[k].1.clone()));
                return LabResult::Redraw;
            }
        }
        for a in &self.actions {
            if inside(self.rect(a)) {
                self.fired = Some(a.clone());
                return LabResult::Redraw;
            }
        }
        for i in 0..self.checks.len() {
            if inside(self.rect(&self.checks[i].0)) {
                let (n, on) = self.checks[i].clone();
                let radio = self.radios.iter().any(|g| g.contains(&n));
                self.set_check(&n, radio || !on);
                return LabResult::Redraw;
            }
        }
        LabResult::None
    }

    pub fn key(&mut self, s: &str, enter: bool, tab: bool, backspace: bool) -> LabResult {
        if let Some(t) = &mut self.tabs {
            if t.key(s, enter, backspace) {
                return LabResult::Redraw;
            }
        }
        if enter {
            if self.editing.is_some() {
                self.commit();
                return LabResult::Redraw;
            }
            return LabResult::Ok;
        }
        if tab {
            let next = match &self.editing {
                Some((k, _)) => (k + 1) % self.fields.len().max(1),
                _ => 0,
            };
            self.commit();
            if !self.fields.is_empty() {
                self.editing = Some((next, String::new()));
            }
            return LabResult::Redraw;
        }
        if let Some((_, t)) = &mut self.editing {
            if backspace {
                t.pop();
            } else {
                t.push_str(s);
            }
            return LabResult::Redraw;
        }
        LabResult::None
    }
}
