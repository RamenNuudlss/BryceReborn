//! Generic dialog over one of Bryce's dialog .dat files (Document Setup, Animation Setup,
//! Multi-Replicate, Preferences): the art and every element's rectangle come from the user's
//! own install at runtime; this file only knows which elements are number fields, check boxes
//! and the OK / Cancel buttons.

use crate::numbox::{self, Did, DlgKey, EditBox, Place, Rule};
use crate::matlab::LabResult;
use reborn_core::picture::Image;
use reborn_core::ui::{blit, UiFile};

/// A colour swatch held down: the strip opens under it and the colour under the pointer is taken,
/// on the strip or anywhere on the screen (0x403580).
pub struct Pick {
    /// The swatch's element.
    pub elem: String,
    pub strip: Image,
    /// The pointer.
    pub at: (i32, i32),
    /// The colour it had, and the one under the pointer as last drawn.
    pub was: [u8; 3],
    pub seen: std::cell::Cell<Option<[u8; 3]>>,
}

impl Pick {
    /// The strip's colour under the pointer.
    pub fn on_strip(&self, f: &Form) -> Option<[u8; 3]> {
        let r = f.elem_rect(&self.elem)?;
        let (x, y) = (self.at.0 - r.0, self.at.1 - r.3 - 2);
        let there = x >= 0 && y >= 0 && x < self.strip.w as i32 && y < self.strip.h as i32;
        there.then(|| self.strip.px[y as usize * self.strip.w + x as usize][..3].try_into().unwrap())
    }
}

/// A window's OK or Cancel lit, as it is while the button is held on it.
pub fn lit<'a>(ui: &'a UiFile, name: &str) -> Option<&'a Image> {
    let n = name.trim_end_matches(" button").trim_start_matches("save ");
    ["pre", "selected", "sel"].iter().find_map(|s| ui.images.get(&format!("{n} {s}"))).map(|i| &**i)
}

/// OK, Cancel or another button with a lit picture that the mouse button went down on. It is lit
/// while the pointer is on it and does its work when the button comes up there (real/ei1, ei2, ei4,
/// ei6, ei8, ei10, ej3 to ej6, ek2, ek3); in some windows wherever the pointer is (`App::shut_loose`).
#[derive(Clone)]
pub struct Held {
    pub name: String,
    pub on: bool,
}

pub fn within(r: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    x >= r.0 && x < r.2 && y >= r.1 && y < r.3
}

pub struct Form {
    ui: UiFile,
    pub held: Option<Held>,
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
    /// Disabled fields that keep their number, in 128 grey (the camera dialog's Origin, real/cd1).
    pub faint: Vec<String>,
    /// Text fields drawn in the file's own style until they are typed into, with the place of the
    /// ink from the field's left (the camera's name, real/cd1).
    pub styled: Vec<(String, i32)>,
    /// An element's picture drawn over the checks under it, which take no clicks then.
    pub grey_art: Vec<String>,
    /// Labels placed by the program rather than by their ixtx flags: (element, `ftext` flags,
    /// px the text moves right). The Render Report centres its title and time and right-aligns
    /// its numbers, though every one of its text elements has the flags 0x63.
    pub label_flags: Vec<(String, u32, i32)>,
    ok: String,
    cancel: String,
    editing: Option<(usize, EditBox)>,
    /// What was typed in number boxes and the number it made: they go on showing it.
    kept: std::collections::HashMap<usize, (String, f32)>,
    /// The button is down in the edited field.
    marking: bool,
    /// The last press on a field: when, and which.
    last_press: Option<(std::time::Instant, usize)>,
    /// Time boxes that follow one another as they are typed in (`tie`): each row's name prefix
    /// ("text cur") and its frame number box, the rate's box, and the rate where there is none.
    ties: Vec<(String, Option<String>)>,
    /// Document Setup: the render sizes' multiples of the document's, one for each row.
    pub sizes: Vec<(usize, usize)>,
    /// The row whose frame number was typed last, and the time it made.
    pub numbered: Option<(String, [f32; 4])>,
    /// Render to Disk: the aspect ratio its sizes keep.
    pub disk: Option<[f32; 2]>,
    rate: (Option<String>, f64),
    /// Edit Mesh or Edit Torus: its controls.
    pub shape: Option<crate::shapeed::ShapeEd>,
    /// Pictures at a place of their own, over everything else (Cloud Cover's wind knob).
    pub placed: Vec<(i32, i32, Image)>,
    /// A held colour swatch with its strip under it.
    pub pick: Option<Pick>,
    /// (field, lowest, highest): what a box takes, looked at with every key.
    pub limits: Vec<(String, f64, f64)>,
}

/// A time as the setup dialogs show it: hours, minutes, seconds, frames, and the whole number of
/// frames (0x4a9c70). The frame is what is left of that number, the rest the time's own.
pub fn split_time(t: f64, fps: f64) -> ([f32; 4], f32) {
    let rate = (fps as u32).max(1);
    let n = (rate as f64 * t) as u32;
    let h = (t * 0.0002777777777777778).trunc();
    let t = t - h * 3600.0;
    let m = (t * 0.016666666666666666).trunc();
    ([h as f32, m as f32, (t - m * 60.0).trunc() as f32, (n % rate) as f32], n as f32)
}

/// The time four boxes hold (0x4a9c30).
pub fn join_time(v: [f32; 4], fps: f64) -> f64 {
    let v = v.map(|x| x as f64);
    v[2] + v[1] * 60.0 + v[0] * 3600.0 + v[3] / fps
}

const PARTS: [&str; 4] = ["hour", "minute", "second", "frame"];

/// A field's whole number: minutes, seconds and frames show two digits ("00"), as the original;
/// Render Animation's hours too (real/mk11 s2), Animation Setup's one.
fn whole(n: &str, v: f32) -> String {
    let two = n.ends_with(" minute") || n.ends_with(" second") || n.ends_with(" frame") || n == "text start hour" || n == "text end hour";
    if two { format!("{v:02.0}") } else { format!("{v:.0}") }
}

impl Form {
    /// `fields` and `checks` name elements of `file`; `radios` lists exclusive check groups.
    pub fn open(bryce: &std::path::Path, file: &str, fields: &[(&str, f32)], checks: &[(&str, bool)], radios: &[&[&str]]) -> Option<Form> {
        Self::open_skipping(bryce, file, fields, checks, radios, &[])
    }

    /// As `open`, leaving out the art of elements whose names start with any of `skip` (the other
    /// tabs of a tabbed dialog).
    /// OK's or Cancel's name in the file.
    pub fn shut_name(&self, ok: bool) -> &str {
        if ok { &self.ok } else { &self.cancel }
    }

    fn settle_unless_held(&mut self) {
        if reborn_core::envflag::flag("REBORN_OK_ONPRESS") {
            self.commit();
        }
    }

    /// Take what is being typed.
    pub fn settle(&mut self) {
        self.commit();
    }

    /// The pointer is on the button.
    pub fn over(&self, name: &str, x: i32, y: i32) -> bool {
        self.rect(name).is_some_and(|r| within(r, x, y))
    }

    /// What was just pressed waits for the button to come up if the file has a lit picture for it.
    pub fn hold_fired(&mut self) {
        if let Some(a) = self.fired.take_if(|a| lit(&self.ui, a).is_some()) {
            self.held = Some(Held { name: a, on: true });
        }
    }

    pub fn open_skipping(bryce: &std::path::Path, file: &str, fields: &[(&str, f32)], checks: &[(&str, bool)], radios: &[&[&str]], skip: &[&str]) -> Option<Form> {
        Self::open_on(bryce, file, fields, checks, radios, skip, [200, 200, 200, 255])
    }

    /// As `open_skipping`, the area no art covers painted `paper` (the preset libraries' white).
    pub fn open_on(bryce: &std::path::Path, file: &str, fields: &[(&str, f32)], checks: &[(&str, bool)], radios: &[&[&str]], skip: &[&str], paper: [u8; 4]) -> Option<Form> {
        let ui = UiFile::load(&bryce.join("Data").join(file)).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        // Size: the union of every element's rectangle.
        let (mut w, mut h) = (40, 40);
        // A file with its own picture for the whole window is as big as that (prefs.dat's 227 x 205).
        let back = ui.images.get("prefs back").filter(|_| skip.contains(&"percent"));
        if let Some(i) = back {
            (w, h) = (i.w as i32, i.h as i32);
        }
        for e in ui.elements.iter().skip(1).filter(|e| back.is_none() && !skip.iter().any(|p| e.name.starts_with(p))) {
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
            kept: Default::default(),
            sizes: Vec::new(),
            disk: None,
            marking: false,
            last_press: None,
            ties: Vec::new(),
            numbered: None,
            rate: (None, 15.0),
            shape: None,
            held: None,
            placed: Vec::new(),
            pick: None,
            limits: Vec::new(),
            text_left: Vec::new(),
            faint: Vec::new(),
            styled: Vec::new(),
            grey_art: Vec::new(),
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

    /// The width that style breaks its lines at, 0 for none.
    pub fn wrap(&self, name: &str) -> f32 {
        self.ui.styles.get(name).map_or(0.0, |s| s.wrap as f32)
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

    /// Whether one of `grey_art` lies over an element.
    pub fn covered(&self, n: &str) -> bool {
        let Some(r) = self.rect(n) else { return false };
        self.grey_art.iter().filter_map(|g| self.rect(g)).any(|g| r.0 >= g.0 && r.1 >= g.1 && r.2 <= g.2 && r.3 <= g.3)
    }

    /// Put `grey_art`'s pictures into the background.
    pub fn grey(&mut self, names: &[&str]) {
        for n in names {
            self.grey_art.push(n.to_string());
            if let (Some(r), Some(i)) = (self.rect(n), self.ui.images.get(*n)) {
                let bg = &mut self.background;
                reborn_core::ui::blit_alpha(&mut bg.px, bg.w, bg.h, i, r.0, r.1, reborn_core::ui::OPAQUE);
            }
        }
    }

    fn is_disabled(&self, n: &str) -> bool {
        self.disabled.iter().any(|d| d == n) || self.enables.iter().any(|(f, c)| f == n && !self.check(c))
    }

    /// Draw the file's picture `image` at element `elem`'s corner.
    pub fn overlay_own(&mut self, elem: &str, image: &str) {
        self.overlay_part(elem, image, 1.0);
    }

    /// Element `elem`'s own picture at another place.
    pub fn put_own(&mut self, elem: &str, x: i32, y: i32) {
        if let Some(i) = self.ui.images.get(elem) {
            self.placed.push((x, y, (**i).clone()));
        }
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
    /// (0..255) at picture pixel (x, y), drawn at `opacity` / 255 (the moon phase shadow). Round the
    /// picture it darkens the art's rim (real/ef3 s5: every pixel). REBORN_SKYEDIT_STILL: not so.
    pub fn overlay_masked(&mut self, elem: &str, image: &str, mask: impl Fn(usize, usize) -> u32, opacity: u32, disc: Option<f32>) {
        if let Some(i) = self.ui.images.get(image) {
            let (cx, cy) = (i.w as f32 / 2.0, i.h as f32 / 2.0);
            let px = i.px.iter().enumerate().map(|(j, p)| {
                let (x, y) = (j % i.w, j / i.w);
                let inside = disc.is_none_or(|r| {
                    let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                    dx * dx + dy * dy <= r * r
                });
                let old = reborn_core::envflag::flag("REBORN_SKYEDIT_STILL");
                let a = mask(x, y).min(255) * opacity.min(255);
                let a = if old { a / 255 } else { a >> 8 };
                if !inside && !old {
                    return [0, 0, 0, a as u8];
                }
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

    /// With `ft` (outline-font text: rect, string, font, size, argb, flags) the fields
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
                Some((k, t)) if *k == i => format!("{}_", t.text()),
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
                Some((e, t)) if *e == 1000 + k => format!("{}_", t.text()),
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
        if let Some(s) = &self.shape {
            s.draw(px, w, h, ox, oy, ft);
        }
        for (n, i) in &self.pictures {
            if let Some(r) = self.rect(n) {
                reborn_core::ui::blit_alpha(px, w, h, i, ox + r.0, oy + r.1, reborn_core::ui::OPAQUE);
            }
        }
        for (n, i) in &self.overlays {
            if let Some(r) = self.rect(n) {
                // No wider than its element: the 107 px "materials title" in 105 (real/mlib s1).
                // REBORN_FORM_OVERWIDE: all of it, as before.
                let i = &if i.w as i32 > r.2 - r.0 && n == "preset title" && !reborn_core::envflag::flag("REBORN_FORM_OVERWIDE") {
                    let k = (r.2 - r.0) as usize;
                    Image { w: k, h: i.h, px: i.px.chunks_exact(i.w).flat_map(|l| l[..k].to_vec()).collect() }
                } else {
                    i.clone()
                };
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
            // The first line's ink begins at the element's corner, the others follow it a line apart
            // (real/nb4 s7). REBORN_FORM_LINESLEFT: a pixel to the left and by the fitted rule, as before.
            if !reborn_core::envflag::flag("REBORN_FORM_LINESLEFT") {
                ft(px, [ox + r.0, oy + r.1, ox + r.2, (oy + r.1) * 16], &ls.join("\n"), &st.font, st.size, st.argb, crate::lab::BASE);
                continue;
            }
            for (i, l) in ls.iter().enumerate() {
                let y = oy + r.1 + (i as f32 * step).round() as i32;
                {
                    // 1 px left of the rect: real Sky&Fog and Objects library names (fitted 4.8 -> 2.0).
                    ft(px, [ox + r.0 - 1, y, ox + r.2, y + r.3 - r.1], l, &st.font, st.size, st.argb, 0);
                }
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
        // The box being typed in; without the font its text and an underline.
        let edited = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), t: &EditBox, flags: u32, lx: i32| {
            if win.is_some() {
                t.draw(px, w, h, Place { r: win_rect(r, lx), centre: flags & 0x80 != 0 });
            } else {
                field_al(px, r, &format!("{}_", t.text()), flags, lx);
            }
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
                if self.faint.contains(n) {
                    let s = if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.2}") };
                    match win {
                        Some(f) => {
                            let rr = win_rect(r, 0);
                            f.draw(px, w, h, win_x(f, rr, &s, 0x80), rr[1], &s, [128, 128, 128, 255], rr);
                        }
                        None => {
                            ft(px, [ox + r.0, oy + r.1 + dy, ox + r.2, oy + r.3 + dy], &s, "helvetica", 8.0, 0xff80_8080, 0x8000_0080);
                        }
                    }
                }
                continue;
            }
            white(px, r);
            let s = match &self.editing {
                Some((k, t)) if *k == i => {
                    edited(px, r, t, 0x80, 0);
                    continue;
                }
                _ => self.shown(i),
            };
            field(px, r, &s);
        }
        let lx: i32 = std::env::var("REBORN_FORM_TEXTX").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
        for (k, (n, t)) in self.texts.iter().enumerate() {
            let Some(r) = self.rect(n) else { continue };
            let (flags, x) = if self.text_left.contains(n) { (0, lx) } else { (0x80, 0) };
            white(px, r);
            if let Some((_, x)) = self.styled.iter().find(|(m, _)| m == n).filter(|_| !matches!(&self.editing, Some((e, _)) if *e == 1000 + k)) {
                if let Some(st) = self.ui.texts.get(n.as_str()).and_then(|t| self.ui.styles.get(&t.1)) {
                    ft(px, [ox + r.0 + x, oy + r.1, ox + r.2, oy + r.3], t, &st.font, st.size, st.argb, 0);
                    continue;
                }
            }
            match &self.editing {
                Some((e, t)) if *e == 1000 + k => edited(px, r, t, flags, x),
                _ => field_al(px, r, t, flags, x),
            }
        }
        for (n, l) in &self.labels {
            let Some(r) = self.rect(n) else { continue };
            let rr = [ox + r.0, oy + r.1, ox + r.2, oy + r.3];
            let ixtx = self.ui.texts.get(n.as_str());
            // makemovie.dat's labels without a style of their own have its "info" (real/mk11 s2: 11 px
            // helvetica bold, 105 grey).
            let style = ixtx.and_then(|t| self.ui.styles.get(&t.1)).or_else(|| self.ui.styles.get(n.as_str())).or_else(|| self.ui.styles.get("info"));
            // A list row: its ixtx text on the left (6 px in), ours right-aligned (4 px in); the
            // on row is a bar of the row's colour element (black) over its rect with light text
            // (real Document Setup capture: bar x 20..247, y 210..224 for the element 20,210-248,225).
            if let Some(row) = n.strip_suffix(" title").filter(|row| self.rows.iter().any(|x| x == row)) {
                if l.is_empty() {
                    continue;
                }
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
        let bead = self.ui.images.get("microbead").or_else(|| self.ui.images.get("button on")).or_else(|| self.ui.images.get("radio on")).or_else(|| self.ui.images.get("radio high")).map(|i| &**i);
        // A lone check (not in a radio group) shows the red tick "check selected" where the file
        // has one (real Document Setup: Constrain Proportions).
        let tick = self.ui.images.get("check selected").or_else(|| self.ui.images.get("check on")).map(|i| &**i).or(self.tick.as_ref());
        let (bx, by): (i32, i32) = std::env::var("REBORN_FORM_BEAD").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((0, 0));
        for (n, on) in &self.checks {
            let Some(r) = self.rect(n) else { continue };
            // A lone check with an empty button of its own has it drawn (real/mk2 s2: Scale
            // Translation). REBORN_FORM_NOCHECKOFF: not, as before.
            let states = self.ui.elements.iter().find(|e| &e.name == n).map(|e| &e.states);
            let state = |s: &str| states.filter(|v| v.iter().any(|x| x == s)).and_then(|_| self.ui.images.get(s)).filter(|_| !reborn_core::envflag::flag("REBORN_FORM_NOCHECKOFF"));
            if let (Some(i), Some(_)) = (state(if *on { "check on" } else { "check off" }), state("check off")) {
                blit(px, w, h, i, ox + r.0 + bx, oy + r.1 + by);
                continue;
            }
            if *on && !self.rows.contains(n) && !self.covered(n) {
                let radio = self.radios.iter().any(|g| g.contains(n));
                if let Some(i) = if radio { bead } else { tick.or(bead) } {
                    blit(px, w, h, i, ox + r.0 + bx, oy + r.1 + by);
                }
            }
        }
        if let Some(n) = self.held.as_ref().filter(|h| h.on).map(|h| &h.name) {
            if let (Some(r), Some(i)) = (self.rect(n), lit(&self.ui, n)) {
                reborn_core::ui::blit_alpha(px, w, h, i, ox + r.0, oy + r.1, reborn_core::ui::OPAQUE);
            }
        }
        for (x, y, i) in &self.placed {
            reborn_core::ui::blit_exact255(px, w, h, i, ox + x, oy + y);
        }
        if let Some((p, r)) = self.pick.as_ref().and_then(|p| Some((p, self.rect(&p.elem)?))) {
            let (sx, sy) = ((ox + r.0).min(w as i32 - p.strip.w as i32), oy + r.3 + 2);
            reborn_core::ui::copy_art(px, w, h, &p.strip, sx, sy);
            let (x, y) = (ox + p.at.0, oy + p.at.1);
            let own = p.at.0 >= r.0 && p.at.0 < r.2 && p.at.1 >= r.1 && p.at.1 < r.3;
            let c = if own || x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { p.was } else { px[y as usize * w + x as usize][..3].try_into().unwrap() };
            p.seen.set(Some(c));
            // The old colour stays in the left half.
            for (x0, x1, c) in [(r.0, r.0 + (r.2 - r.0) / 2, p.was), (r.0 + (r.2 - r.0) / 2, r.2, c)] {
                for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                    for x in (ox + x0).max(0)..(ox + x1).min(w as i32) {
                        px[y as usize * w + x as usize] = [c[0], c[1], c[2], 255];
                    }
                }
            }
        }
    }

    /// Focus number field `i` with its text selected, as Document Setup opens (the real dialog
    /// shows the width "640" highlighted).
    pub fn focus(&mut self, i: usize) {
        if i < self.fields.len() {
            self.editing = Some((i, self.boxed(i)));
        }
    }

    /// `focus` by the field's name.
    pub fn focus_field(&mut self, name: &str) {
        if let Some(i) = self.fields.iter().position(|f| f.0 == name) {
            self.focus(i);
        }
    }

    /// Box `k` (1000 and up: the text fields) as typing in it begins, all of it selected.
    fn boxed(&self, k: usize) -> EditBox {
        if k >= 1000 {
            // The presets' name takes 63 characters, their description 256 (0x4d697c, 0x4d6a3e).
            let (n, t) = &self.texts[k - 1000];
            return EditBox::new(t, Rule::Text).long(if n == "preset name" { 63 } else if n == "preset description" { 256 } else { 32 });
        }
        // Animation Setup and Render Animation take whole numbers only (0x4a6add, 0x4b22a0).
        let n = &self.fields[k].0;
        let b = EditBox::new(&self.shown(k), if self.ties.is_empty() { Rule::Number } else { Rule::Whole }).big(n.starts_with("offset "));
        // The numbers each dialog takes: 3D Transformations 0x481f30..0x48228c, the camera's
        // 0x486510..0x487234, Multi-Replicate 0x4d343f..0x4d3a4f (a Size too small becomes 0).
        let first = n.split(' ').next().unwrap_or("");
        if let Some(l) = self.limits.iter().find(|l| &l.0 == n) {
            return b.within(l.1, l.2);
        }
        match first {
            // Nor do Render to Disk's step (real/eh6 s22..s24, s36..s38).
            _ if !self.sizes.is_empty() || self.disk.is_some() => b.still(),
            "quanity" => b.within(0.0, 999.0),
            "rotate" => b.within(-999.0, 999.0),
            "scale" if n == "scale" => b.within(1.0, 1000.0),
            "scale" if self.fields.iter().any(|f| f.0 == "quanity") => b.within(0.0, 9999.0),
            "offset" | "origin" | "pan" | "scale" => b.within(-99999.0, 99999.0),
            _ if n == "field of view" => b.within(1.0, 180.0),
            _ => b,
        }
    }

    /// Where box `k`'s text stands.
    fn place(&self, k: usize) -> Place {
        let n = if k >= 1000 { &self.texts[k - 1000].0 } else { &self.fields[k].0 };
        let left = k >= 1000 && self.text_left.contains(n);
        let r = self.rect(n).unwrap_or_default();
        Place { r: [r.0 + if left { 2 } else { 0 }, r.1, r.2, r.3], centre: !left }
    }

    /// Number field `i` as it stands in its box.
    fn shown(&self, i: usize) -> String {
        let (n, v) = &self.fields[i];
        if let Some((t, _)) = self.kept.get(&i).filter(|(_, w)| w == v) {
            return t.clone();
        }
        if self.disk.is_some() {
            return crate::numbox::written(*v as f64);
        }
        if v.fract() == 0.0 { whole(n, *v) } else { crate::numbox::two(*v as f64) }
    }

    /// Make rows of time boxes follow one another, as `retie` says.
    pub fn tie(&mut self, rows: &[(&str, Option<&str>)], rate_box: Option<&str>, fps: f64) {
        if !reborn_core::envflag::flag("REBORN_FORM_NOTIES") {
            self.ties = rows.iter().map(|(a, b)| (a.to_string(), b.map(String::from))).collect();
            self.rate = (rate_box.map(String::from), fps);
        }
    }

    pub fn time_of(&self, row: &str) -> f64 {
        join_time(PARTS.map(|p| self.get(&format!("{row} {p}"))), self.fps())
    }

    fn fps(&self) -> f64 {
        self.rate.0.as_ref().map_or(self.rate.1, |n| self.get(n) as f64)
    }

    /// After typing in box `k`: its number kept within its limits, the row's frame number made
    /// from its time or its time from its number, and both rows' numbers from a new rate (the
    /// original's handler 0x4a8c9c..0x4a97d5; real/as2 s4, s5, as4). A box with nothing in it
    /// counts 0. The frame box may hold the rate itself, and a new rate below either row's frame
    /// puts both at it (0x4a8eca..0x4a9129): the original's ways.
    fn retie(&mut self, k: usize) {
        let Some((_, t)) = self.editing.clone().filter(|(e, _)| *e == k && !self.ties.is_empty()) else { return };
        let Some(name) = self.fields.get(k).map(|f| f.0.clone()) else { return };
        let typed = t.number();
        let is_rate = self.rate.0.as_ref() == Some(&name);
        let row = self.ties.iter().find(|(p, n)| name.starts_with(p.as_str()) || n.as_ref() == Some(&name)).cloned();
        if !is_rate && row.is_none() {
            return;
        }
        let number = row.as_ref().is_some_and(|r| r.1.as_ref() == Some(&name));
        let fps = self.fps();
        let (lo, hi) = match &name {
            _ if is_rate => (1.0, 999.0),
            _ if number => (0.0, 99999.0),
            n if n.ends_with("hour") => (0.0, 99.0),
            n if n.ends_with("frame") => (0.0, fps),
            _ => (0.0, 59.0),
        };
        let v = typed.clamp(lo, hi).trunc();
        self.fields[k].1 = v as f32;
        if v != typed {
            let s = self.shown(k);
            if let Some((_, b)) = &mut self.editing {
                b.put(&s);
                // One put right is all selected (real/lg6 s13, s16).
                b.select_all();
            }
        }
        let trunc = |t: f64, fps: f64| (t * fps).trunc() as f32;
        if is_rate {
            let rows = self.ties.clone();
            for (p, n) in &rows {
                if let Some(n) = n {
                    let t = trunc(self.time_of(p), v);
                    self.set(n, t);
                }
            }
            if rows.iter().any(|(p, _)| self.get(&format!("{p} frame")) as f64 > v) {
                for (p, _) in &rows {
                    self.set(&format!("{p} frame"), v as f32);
                }
            }
        } else if let Some((p, n)) = row {
            if number {
                let t = split_time(v / fps, fps).0;
                self.numbered = Some((p.clone(), t));
                for (part, x) in PARTS.iter().zip(t) {
                    self.set(&format!("{p} {part}"), x);
                }
            } else if let Some(n) = n {
                let t = trunc(self.time_of(&p), fps);
                self.set(&n, t);
            }
        }
    }

    /// No field picked, what was typed taken.
    pub fn unfocus(&mut self) {
        self.commit();
        self.editing = None;
        self.marking = false;
    }

    /// Focus text field `name` with its text selected (real Add Preset opens so).
    pub fn focus_text(&mut self, name: &str) {
        if let Some(k) = self.texts.iter().position(|(n, _)| n == name) {
            self.editing = Some((1000 + k, self.boxed(1000 + k)));
        }
    }

    /// A press on field `k` (1000 and up: the text fields) holding `s`: the caret at the nearest
    /// place between two characters, or on a second press soon after the whole text selected, as
    /// a Windows edit box does (real/as2 s3). REBORN_FORM_PRESSCLEAR: a number emptied, as before.
    fn put_caret(&mut self, k: usize, x: i32) {
        let mut b = match self.editing.take() {
            Some((e, b)) if e == k => b,
            _ => self.boxed(k),
        };
        if reborn_core::envflag::flag("REBORN_FORM_PRESSCLEAR") && k < 1000 {
            b.put("");
        }
        let now = std::time::Instant::now();
        let twice = self.last_press.replace((now, k)).is_some_and(|(t, j)| j == k && now.duration_since(t).as_millis() < 500);
        b.press(self.place(k), x, twice);
        self.marking = !twice;
        self.editing = Some((k, b));
    }

    /// The pointer moved, the button perhaps held in a box: the selection follows it.
    pub fn motion(&mut self, x: i32) -> LabResult {
        let Some((k, mut b)) = self.editing.clone().filter(|_| self.marking) else { return LabResult::None };
        b.drag(self.place(k), x);
        self.editing = Some((k, b));
        LabResult::Redraw
    }

    /// A field's number changed by a drag beside it: a box being typed in shows it, the caret
    /// behind it (real/ef2 s6).
    pub fn slide_to(&mut self, name: &str, v: f32) {
        self.set(name, v);
        let Some(k) = self.fields.iter().position(|(n, _)| n == name) else { return };
        self.kept.remove(&k);
        if let Some((j, b)) = &mut self.editing {
            if *j == k {
                b.put(&numbox::written(v as f64));
            }
        }
    }

    /// The drag is over: the box being typed in is all selected again (real/ef2 s9).
    pub fn slid(&mut self) {
        if let Some((_, b)) = &mut self.editing {
            b.select_all();
        }
    }

    /// The pointer moved over Edit Mesh or Edit Torus.
    pub fn shape_motion(&mut self, x: i32, y: i32) -> bool {
        let Some(s) = &mut self.shape else { return false };
        if s.motion(x, y) == crate::shapeed::Ask::Nothing {
            return false;
        }
        if let Some(t) = s.tube() {
            self.editing = None;
            self.kept.clear();
            self.set("text radius", t as f32);
        }
        true
    }

    /// Edit Torus's number as it is typed is the tube's radius, 1 .. 512 (0x4abf24).
    fn typed_radius(&mut self) {
        let (Some(s), Some((_, b))) = (&mut self.shape, &mut self.editing) else { return };
        s.set_tube(b.number(), true);
        if let Some(t) = s.tube().filter(|t| *t != b.number()) {
            // Selected, so that the next digit replaces it (real/to2 s17, s18).
            b.put(&numbox::written(t));
            b.select_all();
        }
    }

    pub fn release(&mut self) {
        if let Some(s) = &mut self.shape {
            s.release();
        }
        self.marking = false;
    }

    pub fn text(&self, name: &str) -> String {
        self.texts.iter().find(|(n, _)| n == name).map(|t| t.1.clone()).unwrap_or_default()
    }

    /// The text field's current text, including an edit in progress.
    pub fn text_now(&self, name: &str) -> String {
        let k = self.texts.iter().position(|(n, _)| n == name);
        match (&self.editing, k) {
            (Some((e, t)), Some(k)) if *e == 1000 + k => t.text(),
            _ => self.text(name),
        }
    }

    pub fn set_text(&mut self, name: &str, v: &str) {
        if let Some(t) = self.texts.iter_mut().find(|(n, _)| n == name) {
            t.1 = v.to_string();
        }
    }

    /// Take what is being typed as the field's value.
    pub fn finish(&mut self) {
        self.commit();
    }

    fn commit(&mut self) {
        if let Some((k, t)) = self.editing.take() {
            if k >= 1000 {
                if let Some(x) = self.texts.get_mut(k - 1000) {
                    x.1 = t.text();
                }
            } else {
                if t.text() == self.shown(k) {
                    return;
                }
                // Document Setup's was counted as it was typed (`resize`).
                if self.disk.is_some() {
                    // Its text stays until a number changes: 75.5 dots, 75 counted (real/eh6 s18).
                    self.kept.insert(k, (t.text(), self.fields[k].1));
                    return;
                }
                if !t.text().trim().is_empty() && self.sizes.is_empty() {
                    self.fields[k].1 = t.number() as f32;
                }
                // As in Object Attributes (real/lg3 s14, lg4 s25). REBORN_BOX_REWRITE.
                if self.ties.is_empty() && !reborn_core::envflag::flag("REBORN_BOX_REWRITE") {
                    self.kept.insert(k, (t.text(), self.fields[k].1));
                }
            }
        }
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        let was = self.editing.clone();
        let r = self.press_on(x, y);
        // One on nothing leaves the field being typed in as it was (real/lb6: after it Tab goes to
        // the second). REBORN_FORM_LETGO: it let go of it.
        if r == LabResult::None && !reborn_core::envflag::flag("REBORN_FORM_LETGO") {
            self.editing = was;
        }
        r
    }

    fn press_on(&mut self, x: i32, y: i32) -> LabResult {
        let inside = |r: Option<(i32, i32, i32, i32)>| r.is_some_and(|r| x >= r.0 && x < r.2 && y >= r.1 && y < r.3);
        // The box being typed in keeps its caret and its undo when pressed again.
        let same = self.editing.clone().filter(|(k, _)| {
            let p = self.place(*k).r;
            inside(Some((p[0], p[1], p[2], p[3])))
        });
        let was = self.editing.clone();
        // The box being typed in stays as it is until the button does its work (real/ei1 s5).
        if inside(self.rect(&self.ok)) || inside(self.rect(&self.cancel)) {
            self.settle_unless_held();
        } else {
            self.commit();
        }
        if inside(self.rect(&self.ok)) {
            return LabResult::Ok;
        }
        if inside(self.rect(&self.cancel)) {
            return LabResult::Cancel;
        }
        if let Some(s) = &mut self.shape {
            use crate::shapeed::Ask;
            match s.press(x, y) {
                Ask::Nothing => {}
                Ask::Redraw => return LabResult::Redraw,
                Ask::Smooth(a) => {
                    self.fired = Some(a.map_or("unsmooth".into(), |a| format!("smooth {a}")));
                    return LabResult::Redraw;
                }
            }
        }
        if let Some(t) = &mut self.tabs {
            if t.press(&self.ui, x, y) {
                return LabResult::Redraw;
            }
        }
        self.editing = same;
        for i in 0..self.fields.len() {
            if inside(self.rect(&self.fields[i].0)) && !self.is_disabled(&self.fields[i].0) {
                self.put_caret(i, x);
                return LabResult::Redraw;
            }
        }
        for k in 0..self.texts.len() {
            if inside(self.rect(&self.texts[k].0)) {
                self.put_caret(1000 + k, x);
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
            if inside(self.rect(&self.checks[i].0)) && !self.covered(&self.checks[i].0) {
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
                // The box being typed in keeps its caret (real/rte2 s16, Render to Disk's one check).
                // REBORN_FORM_CHECKLETGO: it lets go of it.
                if !reborn_core::envflag::flag("REBORN_FORM_CHECKLETGO") {
                    self.editing = was;
                }
                return LabResult::Redraw;
            }
        }
        LabResult::None
    }

    /// A number typed in Document Setup (0x4719e0): at most 4000 wide and 32000 high, the other of
    /// the two by the aspect ratio, or, with Constrain Proportions off, the aspect ratio by them;
    /// the list then shows the new sizes and is back at 1 : 1.00, whatever was chosen before
    /// (real/lg5 s3, s21). REBORN_DSET_ATOK: all of it only with OK, as before.
    fn resize(&mut self, k: usize) {
        let Some(typed) = self.editing.as_ref().map(|e| e.1.number() as f32) else { return };
        let at = |f: &Self, i: usize| f.fields[i].1;
        // Rounded so (0x623040).
        let near = |v: f32| (v as f64 + 0.49).trunc() as f32;
        let mut v = typed;
        let most = [4000.0, 32000.0][k.min(1)];
        if k < 2 && (v > most || v <= 0.0) {
            v = v.trunc().clamp(1.0, most);
        } else if v <= 0.0 {
            v = 0.01;
        }
        if v != typed {
            if let Some((_, b)) = &mut self.editing {
                b.put(&crate::numbox::written(v as f64));
                b.select_all();
            }
        }
        self.fields[k].1 = if k < 2 { v.trunc() } else { v };
        let r = at(self, 2) / at(self, 3);
        let mut own = false;
        match k {
            0 | 1 if !self.check("constrain prop") => {
                let q = at(self, 0) / at(self, 1);
                let n = (1..100).find(|n| {
                    let x = (*n as f32 * q) as f64;
                    x - x.floor() < 0.001
                });
                let n = n.unwrap_or(1) as f32;
                (self.fields[2].1, self.fields[3].1) = (q * n, n);
            }
            0 => {
                self.fields[1].1 = near(at(self, 0) / r);
                if at(self, 1) > 32000.0 {
                    self.fields[1].1 = 32000.0;
                    self.fields[0].1 = near(32000.0 * r);
                    own = true;
                }
            }
            1 => {
                self.fields[0].1 = near(at(self, 1) * r);
                if at(self, 0) > 4000.0 {
                    self.fields[0].1 = 4000.0;
                    self.fields[1].1 = near(4000.0 / r);
                    own = true;
                }
            }
            2 => self.fields[0].1 = near(at(self, 1) * r).min(4000.0),
            _ => self.fields[1].1 = near(at(self, 0) / r).min(32000.0),
        }
        if own {
            let t = self.shown(k);
            if let Some((_, b)) = &mut self.editing {
                b.put(&t);
                b.select_all();
            }
        }
        self.list_sizes();
    }

    /// A number typed in Render to Disk (0x4ad520): the sizes in points and in inches, and the dots
    /// per inch between them, follow one another at once, the aspect ratio kept; a number past its
    /// limits is put right in its box and selected (real/rte2, rte3).
    fn disk_sizes(&mut self, k: usize) {
        let Some([ax, ay]) = self.disk else { return };
        self.kept.clear();
        let Some(typed) = self.editing.as_ref().map(|e| e.1.number() as f32) else { return };
        let whole = |v: f32, most: f32| v.trunc().clamp(1.0, most);
        let most = if k < 2 { 65535.0 } else { 9999.0 };
        let mut put = typed < 1.0 || typed > most;
        let v = if put || k < 3 { whole(typed, most) } else { typed };
        self.fields[k].1 = v;
        if k < 2 {
            // The other size; one past its limits is put right and this one made from it.
            let (own, other) = if k == 0 { (ax, ay) } else { (ay, ax) };
            // Held in doubles, the inches kept as floats: 5 high is 499 wide at 75 (0x4adb19; real/eh6 s29).
            let (other, own_) = (other as f64, own as f64);
            let n = (other / own_ * v as f64).trunc() as f32;
            self.fields[1 - k].1 = whole(n, 65535.0);
            if !(1.0..=65535.0).contains(&n) {
                let back = (own_ / other * self.fields[1 - k].1 as f64).trunc() as f32;
                self.fields[k].1 = back;
                put |= back > own;
            }
        } else if k > 2 {
            self.fields[7 - k].1 = (if k == 3 { ay as f64 / ax as f64 } else { ax as f64 / ay as f64 } * v as f64) as f32;
        }
        let dpi = self.fields[2].1;
        for i in 0..2 {
            if k < 3 {
                self.fields[3 + i].1 = self.fields[i].1 / dpi;
            } else {
                self.fields[i].1 = whole((self.fields[3 + i].1 as f64 * dpi as f64).trunc() as f32, 65535.0);
            }
        }
        if put {
            let s = self.shown(k);
            if let Some((_, b)) = &mut self.editing {
                b.put(&s);
                b.select_all();
            }
        }
        self.disk_text();
    }

    /// The two lines under them (0x4aead0).
    pub fn disk_text(&mut self) {
        let Some([ax, ay]) = self.disk else { return };
        // In 32 bits, so 65535 x 65535 is 4.29 Gigabytes (real/eh7 s25).
        let n = (self.fields[0].1 as u32).wrapping_mul(self.fields[1].1 as u32).wrapping_mul(4) as f64;
        let size = if n > 1e9 {
            format!("{:.2} Gigabytes", n * 1e-9)
        } else if n > 1e6 {
            format!("{:.2} Megabytes", n * 1e-6)
        } else if n > 10000.0 {
            format!("{} Kilobytes", (n * 0.001) as u64)
        } else {
            format!("{n} Bytes")
        };
        let ratio = if (ay - ay.trunc()).abs() > 0.001 { format!("{}:", ax as i64) } else { format!("{}:{}", ax as i64, ay as i64) };
        for (e, s) in [("info text 1", format!("Aspect ratio constrained at {ratio}")), ("info text 2", format!("Estimated size on disk:  {size}"))] {
            self.labels.retain(|l| l.0 != e);
            self.labels.push((e.into(), s));
        }
    }

    /// The list of render sizes for the document's size, 1 : 1.00 chosen; one more than 4000 wide
    /// or 32000 high is left out (0x4722e0).
    pub fn list_sizes(&mut self) {
        let (w, h) = (self.fields[0].1, self.fields[1].1);
        for (i, (num, den)) in self.sizes.clone().into_iter().enumerate() {
            let m = num as f32 / den as f32;
            let (w, h) = ((w * m).trunc(), (h * m).trunc());
            let n = format!("render res {i} title");
            if let Some(l) = self.labels.iter_mut().find(|l| l.0 == n) {
                l.1 = if w > 4000.0 || h > 32000.0 { String::new() } else { format!("{w:.0} x {h:.0}") };
            }
        }
        if let Some(i) = self.sizes.iter().position(|s| s.0 == s.1) {
            self.set_check(&format!("render res {i}"), true);
        }
    }

    pub fn key(&mut self, key: DlgKey) -> LabResult {
        // Return takes the number being typed and closes with OK at once (real/uc8 s7 Edit Sky &
        // Fog, lb6 s7 Document Setup). REBORN_RETURN_COMMITS: the first Return only took it.
        let at_once = !reborn_core::envflag::flag("REBORN_RETURN_COMMITS");
        let enter = key == DlgKey::Enter;
        if let Some(t) = &mut self.tabs {
            if t.key(key) && !(enter && at_once) {
                return LabResult::Redraw;
            }
        }
        if enter {
            if self.editing.is_some() {
                self.commit();
                if !at_once {
                    return LabResult::Redraw;
                }
            }
            return LabResult::Ok;
        }
        if key == DlgKey::Tab {
            // With no box being typed in Tab does nothing (real/ld9 s3..s15, Animation Setup).
            // REBORN_FORM_TABIN: it begins at the first.
            if self.editing.is_none() && !reborn_core::envflag::flag("REBORN_FORM_TABIN") {
                return LabResult::None;
            }
            // Shift goes to the box before (0x4aa810).
            let n = self.fields.len().max(1);
            let back = numbox::MODS.with(|m| m.get()).shift && !numbox::old();
            let next = match &self.editing {
                Some((k, _)) if back => (k + n - 1) % n,
                Some((k, _)) => (k + 1) % n,
                _ => 0,
            };
            // Leaving a frame number makes its row's time from it once more (real/lg6 s21).
            if let Some(k) = self.editing.as_ref().map(|e| e.0).filter(|k| self.fields.get(*k).is_some_and(|f| self.ties.iter().any(|t| t.1.as_ref() == Some(&f.0)))) {
                self.retie(k);
            }
            self.commit();
            // The next box's number, selected (real/as2 s6, as4 s9).
            self.focus(next);
            return LabResult::Redraw;
        }
        let DlgKey::Edit(e) = key else { return LabResult::None };
        let Some((k, b)) = &mut self.editing else { return LabResult::None };
        let k = *k;
        // Every key in Document Setup counts anew, one that changes nothing too (0x472b23).
        if !self.sizes.is_empty() {
            b.key(e);
            self.resize(k);
            return LabResult::Redraw;
        }
        match b.key(e) {
            Did::Nothing => LabResult::None,
            Did::Moved => LabResult::Redraw,
            Did::Changed => {
                self.typed_radius();
                let Some((k, _)) = self.editing.as_ref().map(|e| (e.0, ())) else { return LabResult::Redraw };
                self.retie(k);
                self.disk_sizes(k);
                LabResult::Redraw
            }
        }
    }
}

/// MS Sans Serif for the edit fields (see Form::draw), loaded once; None with REBORN_FIELD_OLDFONT
/// or when the font file is missing.
pub fn win_field_font() -> Option<&'static reborn_core::winfont::Strike> {
    static F: std::sync::OnceLock<Option<reborn_core::winfont::Strike>> = std::sync::OnceLock::new();
    if reborn_core::envflag::flag("REBORN_FIELD_OLDFONT") {
        return None;
    }
    F.get_or_init(reborn_core::winfont::ms_sans_serif).as_ref()
}
