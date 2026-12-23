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
    /// A check that owns a radio group (Document Setup's AntiAliasing over Normal and Superfine):
    /// ticked, it picks the group's first choice; while it is off the group takes no clicks
    /// (real/aa1 s2, dsv s3). Unticked, the group is empty again, as it is in a new dialog.
    pub owner: Option<(String, Vec<String>)>,
    /// Clickable elements that are neither fields nor checks (presets); a click is left in `fired`.
    pub actions: Vec<String>,
    pub fired: Option<String>,
    /// Where in the fired element the click fell, as a share of its height (0 top .. 1 bottom).
    pub fired_y: f32,
    /// Checks drawn as list rows (Document Setup's render resolutions): the "<name> title" text
    /// element holds the row's ixtx text; the on row is inverted (black bar, white text).
    pub rows: Vec<String>,
    /// Linking / Animation tabs (Camera dialog).
    pub tabs: Option<crate::tabs::Tabs>,
    /// Number fields shown disabled: the window grey (212, 208, 200) over the field's rect, no
    /// text, clicks ignored (real Environmental Attributes: a feature's fields while its check
    /// is off).
    pub disabled: Vec<String>,
    /// (field, check): the field is disabled while the check is off.
    pub enables: Vec<(String, String)>,
    /// Pictures drawn at an element's corner over the art (the moon at "moon phase control").
    pub overlays: Vec<(String, Image)>,
    /// Pictures copied exactly at an element's corner (the cloud previews).
    pub pictures: Vec<(String, Image)>,
    /// Solid colours over an element's rect (the cloud colour swatches).
    pub fills: Vec<(String, [u8; 4])>,
    /// 1 px outlines (left, top, right, bottom inclusive, colour) over everything else (the
    /// preset library's red frame round the picked cell).
    pub boxes: Vec<((i32, i32, i32, i32), [u8; 4])>,
    /// List rows drawn right-aligned in their element's own text style: (element, text, on);
    /// the on row near black, the others light grey (the preset libraries' category list).
    pub right_labels: Vec<(String, String, bool)>,
    /// Text lines from an element's top-left, `step` px apart, in the style named after the
    /// element (the preset libraries' name and description: real/olib2 shows the name in
    /// "preset name"'s helvetica 20, not the ixtx's "category text" 14).
    pub lines: Vec<(String, Vec<String>, f32)>,
    /// The red tick for lone checks when the file has none (borrowed from docsetup.dat).
    pub tick: Option<Image>,
    /// Text fields whose text starts at the left (`REBORN_FORM_TEXTX` px in, default 2) instead
    /// of centred (real Add Preset: "preset name 42" from x 621 in the field at 619).
    pub text_left: Vec<String>,
    /// Labels placed by the program rather than by their ixtx flags: (element, `ftext` flags,
    /// px the text moves right). The Render Report centres its title and time and right-aligns
    /// its numbers, though every one of its text elements has the flags 0x63.
    pub label_flags: Vec<(String, u32, i32)>,
    ok: String,
    cancel: String,
    editing: Option<(usize, String)>,
    /// The edited field's text is selected (typing replaces it): Document Setup opens so.
    sel_all: bool,
}

impl Form {
    /// `fields` and `checks` name elements of `file`; `radios` lists exclusive check groups.
    pub fn open(bryce: &std::path::Path, file: &str, fields: &[(&str, f32)], checks: &[(&str, bool)], radios: &[&[&str]]) -> Option<Form> {
        Self::open_skipping(bryce, file, fields, checks, radios, &[])
    }

    /// As `open`, leaving out the art of elements whose names start with any of `skip` (the other
    /// tabs of a tabbed dialog).
    pub fn open_skipping(bryce: &std::path::Path, file: &str, fields: &[(&str, f32)], checks: &[(&str, bool)], radios: &[&[&str]], skip: &[&str]) -> Option<Form> {
        Self::open_on(bryce, file, fields, checks, radios, skip, [200, 200, 200, 255])
    }

    /// As `open_skipping`, the area no art covers painted `paper` (the preset libraries' white).
    pub fn open_on(bryce: &std::path::Path, file: &str, fields: &[(&str, f32)], checks: &[(&str, bool)], radios: &[&[&str]], skip: &[&str], paper: [u8; 4]) -> Option<Form> {
        let ui = UiFile::load(&bryce.join("Data").join(file)).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        // Size: the union of every element's rectangle.
        let (mut w, mut h) = (40, 40);
        for e in ui.elements.iter().skip(1).filter(|e| !skip.iter().any(|p| e.name.starts_with(p))) {
            // An element with art reaches as far as its art: edit3dtrans.dat's background claims
            // 20..1108 for a 116 px picture (REBORN_FORM_OLD: the rectangle).
            match ui.images.get(&e.name).filter(|_| !reborn_core::envflag::flag("REBORN_FORM_OLD")) {
                Some(i) => {
                    w = w.max(e.rect.left + (i.w as i32).min(e.rect.width()));
                    h = h.max(e.rect.top + (i.h as i32).min(e.rect.height()));
                }
                None => {
                    w = w.max(e.rect.right);
                    h = h.max(e.rect.bottom);
                }
            }
        }
        let mut bg = Image { w: w as usize, h: h as usize, px: vec![paper; (w * h) as usize] };
        // Panels first (backgrounds, titles, strips), then button faces on top.
        let mut panels: Vec<_> = ui.elements.iter().skip(1).filter(|e| !skip.iter().any(|p| e.name.starts_with(p))).filter_map(|e| ui.images.get(&e.name).map(|i| (e, i))).collect();
        panels.sort_by_key(|(e, _)| -(e.rect.width() * e.rect.height()));
        // Panels are copied exactly (REBORN_FORM_OLD: the alpha-255 blend, 1 level short).
        let old = reborn_core::envflag::flag("REBORN_FORM_OLD");
        // A file whose backdrop is not an element (prefs.dat's 227 x 205 "prefs back"): its
        // largest free image goes at the dialog's corner (it was left blank grey before).
        if !old && !panels.iter().any(|(e, _)| e.rect.left == 0 && e.rect.top == 0) {
            let free = ui.images.iter().filter(|(n, _)| !ui.elements.iter().any(|e| &e.name == *n)).max_by_key(|(_, i)| i.w * i.h);
            if let Some((_, i)) = free.filter(|(_, i)| i.w * 2 >= w as usize && i.h * 2 >= h as usize) {
                reborn_core::ui::blit_alpha(&mut bg.px, bg.w, bg.h, i, 0, 0, reborn_core::ui::OPAQUE);
            }
        }
        for (e, i) in panels {
            if old {
                reborn_core::ui::copy_art(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top);
            } else {
                reborn_core::ui::blit_alpha(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top, reborn_core::ui::OPAQUE);
            }
        }
        // Colour elements without art (Document Setup's "bottom color strip": the real dialog's
        // bar beside OK / Cancel is its 113 grey, as in the Light Lab).
        if !old {
            // A check's colour (the render-resolution rows' black) is its "on" bar, drawn later.
            for e in ui.elements.iter().skip(1).filter(|e| !ui.images.contains_key(&e.name) && !checks.iter().any(|c| c.0 == e.name)) {
                if let Some(c) = ui.colors.get(&e.name) {
                    for y in e.rect.top.max(0)..e.rect.bottom.min(h) {
                        for x in e.rect.left.max(0)..e.rect.right.min(w) {
                            bg.px[(y * w + x) as usize] = [c[0], c[1], c[2], 255];
                        }
                    }
                }
            }
        }
        // OK / Cancel sit on the bottom strip's colour (real Document Setup: 113 grey under the
        // tick and cross, where the art has nothing).
        if !old {
            if let Some(c) = ui.colors.get("bottom color strip") {
                for e in ui.elements.iter().filter(|e| e.name == "ok" || e.name == "cancel") {
                    if ui.images.contains_key(&e.name) {
                        continue;
                    }
                    for y in e.rect.top.max(0)..e.rect.bottom.min(h) {
                        for x in e.rect.left.max(0)..e.rect.right.min(w) {
                            bg.px[(y * w + x) as usize] = [c[0], c[1], c[2], 255];
                        }
                    }
                }
            }
        }
        let find = |names: &[&str]| names.iter().find(|n| ui.elements.iter().any(|e| e.name == **n)).map(|s| s.to_string()).unwrap_or_default();
        let ok = find(&["ok", "ok button"]);
        let cancel = find(&["cancel", "cancel button"]);
        for (b, face) in [(&ok, "ok normal"), (&cancel, "cancel normal")] {
            if let (Some(e), Some(i)) = (ui.elements.iter().find(|e| &e.name == b), ui.images.get(face)) {
                if !ui.images.contains_key(b.as_str()) {
                    // An imel at full opacity without UseAlpha (flags bit 8) copies its picture
                    // (Axiom BlendIVs, `ui::blit_k`): Document Setup's OK and Cancel (1.0, 0x7800)
                    // carry their own grey 113 under soft edges, and blending them by their alpha
                    // again thinned the edges (real 139 / 167 / 161 where ours had 123 / 163 /
                    // 151). Other files' buttons (Animation Setup: weight 0) are drawn as before,
                    // where they already match. REBORN_FORM_OKBLEND: blended always.
                    let copy = e.imel.is_some_and(|(o, f)| f & 0x100 == 0 && reborn_core::ui::opacity_weight(o) == 256) && !reborn_core::envflag::flag("REBORN_FORM_OKBLEND");
                    if copy {
                        reborn_core::ui::blit_alpha(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top, reborn_core::ui::OPAQUE);
                    } else {
                        blit(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top);
                    }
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
            owner: None,
            radios: radios.iter().map(|g| g.iter().map(|s| s.to_string()).collect()).collect(),
            actions: Vec::new(),
            fired: None,
            fired_y: 0.5,
            rows: Vec::new(),
            tabs: None,
            disabled: Vec::new(),
            enables: Vec::new(),
            overlays: Vec::new(),
            pictures: Vec::new(),
            fills: Vec::new(),
            boxes: Vec::new(),
            right_labels: Vec::new(),
            lines: Vec::new(),
            tick: None,
            ok,
            cancel,
            editing: None,
            sel_all: false,
            text_left: Vec::new(),
            label_flags: Vec::new(),
        })
    }

    /// Move the elements whose names start with `prefix` by `parent`'s corner: their rects are
    /// stored relative to it (skyfogpresets.dat's grid0..29 inside "preset grid"; the real
    /// library's first thumbnail sits at the grid's 20,136 plus grid0's 5,6).
    pub fn nest(&mut self, prefix: &str, parent: &str) {
        let Some((dx, dy)) = self.rect(parent).map(|r| (r.0, r.1)) else { return };
        for e in self.ui.elements.iter_mut().filter(|e| e.name.starts_with(prefix) && e.name != parent) {
            e.rect.left += dx;
            e.rect.right += dx;
            e.rect.top += dy;
            e.rect.bottom += dy;
        }
    }

    /// The file's picture `name`, if it has one.
    pub fn image(&self, name: &str) -> Option<&Image> {
        self.ui.images.get(name).map(|i| &**i)
    }

    /// The font and size of the style named after an element.
    pub fn own_style(&self, name: &str) -> Option<(String, f32)> {
        self.ui.styles.get(name).map(|s| (s.font.clone(), s.size))
    }

    /// Name the elements that confirm and dismiss the dialog, where the file does not call
    /// them "ok" and "cancel" (saverevert.dat: "save", "save cancel").
    pub fn set_buttons(&mut self, ok: &str, cancel: &str) {
        self.ok = ok.into();
        self.cancel = cancel.into();
    }

    /// An element's rect (left, top, right, bottom).
    pub fn elem_rect(&self, name: &str) -> Option<(i32, i32, i32, i32)> {
        self.rect(name)
    }

    fn is_disabled(&self, n: &str) -> bool {
        self.disabled.iter().any(|d| d == n) || self.enables.iter().any(|(f, c)| f == n && !self.check(c))
    }

    /// Draw the file's picture `image` at element `elem`'s corner.
    pub fn overlay_own(&mut self, elem: &str, image: &str) {
        self.overlay_part(elem, image, 1.0);
    }

    /// As `overlay_own`, the colour scaled by `k` (0 black, 1 as is), the alpha kept.
    /// With `disc`, only the pixels within that radius of the picture's centre are drawn.
    pub fn overlay_shaded(&mut self, elem: &str, image: &str, k: f32, disc: Option<f32>) {
        if let Some(i) = self.ui.images.get(image) {
            let k = k.clamp(0.0, 1.0);
            let (cx, cy) = (i.w as f32 / 2.0, i.h as f32 / 2.0);
            let inside = |j: usize| disc.is_none_or(|r| {
                let (x, y) = ((j % i.w) as f32 + 0.5 - cx, (j / i.w) as f32 + 0.5 - cy);
                x * x + y * y <= r * r
            });
            let px = i.px.iter().enumerate().map(|(j, p)| [(p[0] as f32 * k) as u8, (p[1] as f32 * k) as u8, (p[2] as f32 * k) as u8, if inside(j) { p[3] } else { 0 }]).collect();
            self.overlays.push((elem.to_string(), Image { w: i.w, h: i.h, px }));
        }
    }

    /// As `overlay_shaded` with a black mask over the picture: `mask(x, y)` is the black's alpha
    /// (0..255) at picture pixel (x, y), drawn at `opacity` / 255 (the moon phase shadow).
    pub fn overlay_masked(&mut self, elem: &str, image: &str, mask: impl Fn(usize, usize) -> u32, opacity: u32, disc: Option<f32>) {
        if let Some(i) = self.ui.images.get(image) {
            let (cx, cy) = (i.w as f32 / 2.0, i.h as f32 / 2.0);
            let px = i.px.iter().enumerate().map(|(j, p)| {
                let (x, y) = (j % i.w, j / i.w);
                let inside = disc.is_none_or(|r| {
                    let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                    dx * dx + dy * dy <= r * r
                });
                let a = mask(x, y).min(255) * opacity.min(255) / 255;
                let f = |c: u8| ((c as u32 * (255 - a) + 127) / 255) as u8;
                [f(p[0]), f(p[1]), f(p[2]), if inside { p[3] } else { 0 }]
            }).collect();
            self.overlays.push((elem.to_string(), Image { w: i.w, h: i.h, px }));
        }
    }

    /// As `overlay_own`, only the left `frac` of the picture (a slider's filled part).
    pub fn overlay_part(&mut self, elem: &str, image: &str, frac: f32) {
        if let Some(i) = self.ui.images.get(image) {
            let cw = ((i.w as f32 * frac.clamp(0.0, 1.0)).round() as usize).min(i.w);
            let px = (0..i.h).flat_map(|y| i.px[y * i.w..y * i.w + cw].iter().copied()).collect();
            self.overlays.push((elem.to_string(), Image { w: cw, h: i.h, px }));
        }
    }

    /// The first number field that takes input (the one the dialog opens focused on).
    pub fn first_enabled(&self) -> Option<usize> {
        self.fields.iter().position(|(n, _)| !self.is_disabled(n))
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
        self.draw_with(px, w, h, ox, oy, text, None);
    }

    /// As `draw`; with `ft` (outline-font text: rect, string, font, size, argb, flags) the fields
    /// and checks take the original's look: the background art already holds the white field
    /// boxes and grey radio balls, so values are drawn into them in helvetica 8, centred, black
    /// (real Animation Setup capture: digits 6 px tall from the box top + 1), "text mode" in its
    /// own ixtx style, and an on check is the file's "microbead" image (red dot) over its ball.
    /// REBORN_FORM_OLD keeps the flat grey boxes and black squares.
    pub fn draw_with(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ft: Option<&dyn Fn(&mut [[u8; 4]], [i32; 4], &str, &str, f32, u32, u32) -> bool>) {
        let ft = ft.filter(|_| !reborn_core::envflag::flag("REBORN_FORM_OLD"));
        if ft.is_some() {
            return self.draw_new(px, w, h, ox, oy, text, ft.unwrap());
        }
        reborn_core::ui::copy_art(px, w, h, &self.background, ox, oy);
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

    #[allow(clippy::too_many_arguments)]
    fn draw_new(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ft: &dyn Fn(&mut [[u8; 4]], [i32; 4], &str, &str, f32, u32, u32) -> bool) {
        // The dialog is a solid window: copied exactly (an alpha-255 blend lands 1-2 levels
        // short; real Animation Setup matches the "background" art pixel for pixel).
        reborn_core::ui::blit_alpha(px, w, h, &self.background, ox, oy, reborn_core::ui::OPAQUE);
        if let Some(t) = &self.tabs {
            if t.draw(&self.ui, px, w, h, ox, oy, text, &|p, r, s, f, size, argb, flags| ft(p, r, s, f, size, argb, flags)) {
                return;
            }
        }
        for (n, c) in &self.fills {
            let Some(r) = self.rect(n) else { continue };
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = *c;
                }
            }
        }
        for (n, i) in &self.pictures {
            if let Some(r) = self.rect(n) {
                reborn_core::ui::blit_alpha(px, w, h, i, ox + r.0, oy + r.1, reborn_core::ui::OPAQUE);
            }
        }
        for (n, i) in &self.overlays {
            if let Some(r) = self.rect(n) {
                reborn_core::ui::blit_alpha(px, w, h, i, ox + r.0, oy + r.1, 256);
            }
        }
        for (n, l, on) in &self.right_labels {
            let Some(r) = self.rect(n) else { continue };
            let style = self.ui.texts.get(n.as_str()).and_then(|t| self.ui.styles.get(&t.1));
            if let Some(st) = style {
                // Real objects library (real/olib): the open row's ink reaches 10, the others'
                // 150 (not the style's 105), and both end at the element's right edge (ftext's
                // right alignment stops 2 px in).
                let argb = if *on { 0xff0a_0a0a } else { 0xff96_9696 };
                let _ = st.argb;
                ft(px, [ox + r.0, oy + r.1, ox + r.2 + 2, oy + r.3], l, &st.font, st.size, argb, 0x20);
            }
        }
        for (n, ls, step) in &self.lines {
            let (Some(r), Some(st)) = (self.rect(n), self.ui.styles.get(n.as_str())) else { continue };
            for (i, l) in ls.iter().enumerate() {
                // 1 px left of the rect: real Sky&Fog and Objects library names (fitted 4.8 -> 2.0).
                let y = oy + r.1 + (i as f32 * step).round() as i32;
                ft(px, [ox + r.0 - 1, y, ox + r.2, y + r.3 - r.1], l, &st.font, st.size, st.argb, 0);
            }
        }
        for &((l, t, r, b), c) in &self.boxes {
            let mut put = |x: i32, y: i32| {
                let (x, y) = (ox + x, oy + y);
                if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                    px[y as usize * w + x as usize] = c;
                }
            };
            for x in l..=r {
                put(x, t);
                put(x, b);
            }
            for y in t..=b {
                put(l, y);
                put(r, y);
            }
        }
        // Field text sits 1 px lower than ftext's baseline rule (real capture: dialog diff 2.2 -> 2.0).
        let dy: i32 = std::env::var("REBORN_FORM_DY").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        // The fields are Windows EDIT controls drawn with ANSI_VAR_FONT (Bryce 3D.exe 0x50b1a5,
        // docs/ui.md): on Windows that is MS Sans Serif's 13 px bitmap strike, black, the text
        // cell's top on the control's top, centred / right-aligned / left by the field's flags,
        // no margins. Read from the user's sserife.fon; REBORN_FIELD_OLDFONT (or no font file):
        // the outline font as before.
        let win = win_field_font();
        let win_rect = |r: (i32, i32, i32, i32), lx: i32| [ox + r.0 + lx, oy + r.1, ox + r.2, oy + r.3];
        let win_x = |f: &reborn_core::winfont::Strike, rr: [i32; 4], s: &str, flags: u32| {
            let tw = f.width(s);
            if flags & 0x80 != 0 {
                rr[0] + (rr[2] - rr[0] - tw) / 2
            } else if flags & 0x20 != 0 {
                rr[2] - tw
            } else {
                rr[0]
            }
        };
        let field_al = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), s: &str, flags: u32, lx: i32| {
            if let Some(f) = win {
                let rr = win_rect(r, lx);
                f.draw(px, w, h, win_x(f, rr, s, flags), rr[1], s, [0, 0, 0, 255], rr);
                return;
            }
            let rr = [ox + r.0 + lx, oy + r.1 + dy, ox + r.2, oy + r.3 + dy];
            if !ft(px, rr, s, "helvetica", 8.0, 0xff00_0000, flags | 0x8000_0000) {
                text(px, rr[0] + 2, rr[1] + 2, s, [0, 0, 0, 255]);
            }
        };
        let field = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), s: &str| field_al(px, r, s, 0x80, 0);
        // Selected text: the Windows highlight (10, 36, 106) one pixel round the glyphs, the
        // text white (real capture: box 175..187 x 69..78 on "640").
        let selected = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), t: &str, flags: u32, lx: i32| {
            if let Some(f) = win {
                // The selection fills the selected characters' cells, the text in white.
                let rr = win_rect(r, lx);
                let x = win_x(f, rr, t, flags);
                for y in rr[1].max(0)..(rr[1] + f.pix_height as i32).min(rr[3]).min(h as i32) {
                    for xx in x.max(rr[0]).max(0)..(x + f.width(t)).min(rr[2]).min(w as i32) {
                        px[y as usize * w + xx as usize] = [10, 36, 106, 255];
                    }
                }
                f.draw(px, w, h, x, rr[1], t, [255, 255, 255, 255], rr);
                return;
            }
            let rr = [ox + r.0 + lx, oy + r.1 + dy, ox + r.2, oy + r.3 + dy];
            let mut probe = vec![[255u8, 255, 255, 255]; w * h];
            ft(&mut probe, rr, t, "helvetica", 8.0, 0xff00_0000, flags | 0x8000_0000);
            let (mut x0, mut x1) = (i32::MAX, i32::MIN);
            for y in rr[1].max(0)..rr[3].min(h as i32) {
                for x in rr[0].max(0)..rr[2].min(w as i32) {
                    if probe[y as usize * w + x as usize][0] < 200 {
                        x0 = x0.min(x);
                        x1 = x1.max(x);
                    }
                }
            }
            if x0 <= x1 {
                for y in (oy + r.1).max(0)..(oy + r.1 + 10).min(h as i32) {
                    for x in (x0 - 1).max(0)..(x1 + 2).min(w as i32) {
                        px[y as usize * w + x as usize] = [10, 36, 106, 255];
                    }
                }
            }
            ft(px, rr, t, "helvetica", 8.0, 0xffff_ffff, flags | 0x8000_0000);
        };
        // An EDIT control paints its whole client area in the window colour: on the real
        // Document Setup the four fields are pure white exactly over their element rects
        // (167,69-196,81 and so on; the art under them is 241 grey), and so are Animation
        // Setup's, whose art is white there already. REBORN_FIELD_NOWHITE: the art shows.
        let white = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32)| {
            if reborn_core::envflag::flag("REBORN_FIELD_NOWHITE") {
                return;
            }
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = [255, 255, 255, 255];
                }
            }
        };
        for (i, (n, v)) in self.fields.iter().enumerate() {
            let Some(r) = self.rect(n) else { continue };
            if self.is_disabled(n) {
                for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                    for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                        px[y as usize * w + x as usize] = [212, 208, 200, 255];
                    }
                }
                continue;
            }
            white(px, r);
            if let (true, Some((k, t))) = (self.sel_all, &self.editing) {
                if *k == i {
                    selected(px, r, t, 0x80, 0);
                    continue;
                }
            }
            let s = match &self.editing {
                Some((k, t)) if *k == i => format!("{t}_"),
                _ if v.fract() == 0.0 => {
                    // Minutes, seconds and frames show two digits ("00"), as the original.
                    let two = n.ends_with(" minute") || n.ends_with(" second") || n.ends_with(" frame");
                    if two { format!("{v:02.0}") } else { format!("{v:.0}") }
                }
                _ => format!("{v:.2}"),
            };
            field(px, r, &s);
        }
        let lx: i32 = std::env::var("REBORN_FORM_TEXTX").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
        for (k, (n, t)) in self.texts.iter().enumerate() {
            let Some(r) = self.rect(n) else { continue };
            let (flags, x) = if self.text_left.contains(n) { (0, lx) } else { (0x80, 0) };
            white(px, r);
            match &self.editing {
                Some((e, t)) if *e == 1000 + k && self.sel_all => selected(px, r, t, flags, x),
                Some((e, t)) if *e == 1000 + k => field_al(px, r, &format!("{t}_"), flags, x),
                _ => field_al(px, r, t, flags, x),
            }
        }
        for (n, l) in &self.labels {
            let Some(r) = self.rect(n) else { continue };
            let rr = [ox + r.0, oy + r.1, ox + r.2, oy + r.3];
            let ixtx = self.ui.texts.get(n.as_str());
            let style = ixtx.and_then(|t| self.ui.styles.get(&t.1)).or_else(|| self.ui.styles.get(n.as_str()));
            // A list row: its ixtx text on the left (6 px in), ours right-aligned (4 px in); the
            // on row is a bar of the row's colour element (black) over its rect with light text
            // (real Document Setup capture: bar x 20..247, y 210..224 for the element 20,210-248,225).
            if let Some(row) = n.strip_suffix(" title").filter(|row| self.rows.iter().any(|x| x == row)) {
                let on = self.check(row);
                if on {
                    let c = self.ui.colors.get(row.to_string().as_str()).copied().unwrap_or([0, 0, 0, 255]);
                    for y in rr[1].max(0)..rr[3].min(h as i32) {
                        for x in rr[0].max(0)..rr[2].min(w as i32) {
                            px[y as usize * w + x as usize] = [c[0], c[1], c[2], 255];
                        }
                    }
                }
                if let Some(st) = style {
                    // The on row's text is 149 grey on the black bar (real/dset_duck/s1.png, row
                    // "1 : 0.50": stems 149, 149, 149 on 0; the other rows 105 on 233). It was
                    // drawn ee grey here: REBORN_FORM_ROWWHITE=ffeeeeee.
                    let white = std::env::var("REBORN_FORM_ROWWHITE").ok().and_then(|v| u32::from_str_radix(&v, 16).ok()).unwrap_or(0xff95_9595);
                    let argb = if on { white } else { st.argb };
                    // Glyphs y 198..206 / x 26..241 on the real "render res 0" row (20,195-248,210).
                    // Right edge 3 px in: with ftext's ink-box placement (ink 3 px inside the
                    // rect) the sizes column fits real/dset_duck/s1.png best there (mean error over
                    // the column 11.8 -> 5.0; 4 px in fitted the old advance-width pen).
                    // REBORN_FORM_ROWRIGHT4 keeps 4.
                    let rin = if reborn_core::envflag::flag("REBORN_FORM_ROWRIGHT4") { 4 } else { 3 };
                    // The text's ink is centred in the row's height (`ftext` flag 0x4000_0000):
                    // on the real capture every row's ink sits 0.53 to 0.57 px
                    // below a whole-pixel top 2 px down (centroids of both columns, seven rows;
                    // the "1" stems cover 0.95 of their first row and 0.57 of their last, ours
                    // 0.44 and 0.07). REBORN_FORM_ROWTOP2: the ink's top 2 px down, as before.
                    let (t, v) = if reborn_core::envflag::flag("REBORN_FORM_ROWTOP2") { ([rr[0] + 5, rr[1] + 2, rr[2] - rin, rr[3] + 2], 0) } else { ([rr[0] + 5, rr[1], rr[2] - rin, rr[3]], 0x4000_0000) };
                    ft(px, t, ixtx.map_or("", |x| x.0.as_str()), &st.font, st.size, argb, v);
                    ft(px, t, l, &st.font, st.size, argb, 0x20 | v);
                }
                continue;
            }
            // Centred when the ixtx flags have 0x80 without 0x40: inferred from three real
            // labels (doc title 0xa3 centred; "text mode" 0xfc and the rows' 0x63 left).
            let centre = ixtx.map_or(0, |t| if t.2 & 0xc0 == 0x80 { 0x80 } else { 0 });
            let centre = if reborn_core::envflag::flag("REBORN_FORM_LEFTLABEL") { 0 } else { centre };
            // Centred in the rect's height as the rows are, where the ixtx flags have bits 0 and
            // 1 and none of 0x1c: the real Document Setup title (0xa3; baseline 13.48 px below
            // its rect's top, ours 12.0 with the ink's top on the rect's) and the rows (0x63)
            // are; Animation Setup's "Current" (0xfc) is exact with its ink's top on the rect's.
            // Inferred from those three. REBORN_FORM_LABELTOP: all as before.
            let mid = ixtx.is_some_and(|t| t.2 & 0x1f == 3) && !reborn_core::envflag::flag("REBORN_FORM_LABELTOP");
            let centre = centre | if mid { 0x4000_0000 } else { 0 };
            let (centre, rr) = match self.label_flags.iter().find(|(e, _, _)| e == n) {
                Some(f) => (f.1, [rr[0] + f.2, rr[1], rr[2] + f.2, rr[3]]),
                None => (centre, rr),
            };
            match style {
                Some(st) if ft(px, rr, l, &st.font, st.size, st.argb, centre) => {}
                _ => text(px, rr[0] + 16, rr[1] + (r.3 - r.1 - 8) / 2, l, [40, 40, 40, 255]),
            }
        }
        let bead = self.ui.images.get("microbead").or_else(|| self.ui.images.get("button on")).map(|i| &**i);
        // A lone check (not in a radio group) shows the red tick "check selected" where the file
        // has one (real Document Setup: Constrain Proportions).
        let tick = self.ui.images.get("check selected").or_else(|| self.ui.images.get("check on")).map(|i| &**i).or(self.tick.as_ref());
        let (bx, by): (i32, i32) = std::env::var("REBORN_FORM_BEAD").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((0, 0));
        for (n, on) in &self.checks {
            let Some(r) = self.rect(n) else { continue };
            if *on && !self.rows.contains(n) {
                let radio = self.radios.iter().any(|g| g.contains(n));
                if let Some(i) = if radio { bead } else { tick.or(bead) } {
                    blit(px, w, h, i, ox + r.0 + bx, oy + r.1 + by);
                }
            }
        }
    }

    /// Focus number field `i` with its text selected, as Document Setup opens (the real dialog
    /// shows the width "640" highlighted).
    pub fn focus(&mut self, i: usize) {
        if let Some((_, v)) = self.fields.get(i) {
            let s = if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.2}") };
            self.editing = Some((i, s));
            self.sel_all = true;
        }
    }

    /// Focus text field `name` with its text selected (real Add Preset opens so).
    pub fn focus_text(&mut self, name: &str) {
        if let Some(k) = self.texts.iter().position(|(n, _)| n == name) {
            self.editing = Some((1000 + k, self.texts[k].1.clone()));
            self.sel_all = true;
        }
    }

    pub fn text(&self, name: &str) -> String {
        self.texts.iter().find(|(n, _)| n == name).map(|t| t.1.clone()).unwrap_or_default()
    }

    /// The text field's current text, including an edit in progress.
    pub fn text_now(&self, name: &str) -> String {
        let k = self.texts.iter().position(|(n, _)| n == name);
        match (&self.editing, k) {
            (Some((e, t)), Some(k)) if *e == 1000 + k => t.clone(),
            _ => self.text(name),
        }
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
        self.sel_all = false;
        for i in 0..self.fields.len() {
            if inside(self.rect(&self.fields[i].0)) && !self.is_disabled(&self.fields[i].0) {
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
            if let Some(r) = self.rect(a).filter(|r| inside(Some(*r))) {
                self.fired_y = (y - r.1) as f32 / (r.3 - r.1).max(1) as f32;
                self.fired = Some(a.clone());
                return LabResult::Redraw;
            }
        }
        for i in 0..self.checks.len() {
            if inside(self.rect(&self.checks[i].0)) {
                let (n, on) = self.checks[i].clone();
                let radio = self.radios.iter().any(|g| g.contains(&n));
                if let Some((o, g)) = self.owner.clone() {
                    if g.contains(&n) && !self.check(&o) {
                        return LabResult::Redraw;
                    }
                    if n == o {
                        for m in &g {
                            self.set_check(m, false);
                        }
                        if let Some(m) = g.first().filter(|_| !on) {
                            self.set_check(m, true);
                        }
                    }
                }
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
            self.sel_all = false;
            if !self.fields.is_empty() {
                self.editing = Some((next, String::new()));
            }
            return LabResult::Redraw;
        }
        if let Some((_, t)) = &mut self.editing {
            if std::mem::take(&mut self.sel_all) {
                t.clear();
            }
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

/// MS Sans Serif for the edit fields (see Form::draw), loaded once; None with REBORN_FIELD_OLDFONT
/// or when the font file is missing.
fn win_field_font() -> Option<&'static reborn_core::winfont::Strike> {
    static F: std::sync::OnceLock<Option<reborn_core::winfont::Strike>> = std::sync::OnceLock::new();
    if reborn_core::envflag::flag("REBORN_FIELD_OLDFONT") {
        return None;
    }
    F.get_or_init(reborn_core::winfont::ms_sans_serif).as_ref()
}
