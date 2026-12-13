//! Object Attributes dialog (Objects ▸ Attributes…): name and the numeric placement fields of
//! the General tab. Art and layout come from Data/editobjattrs.dat at runtime.

use crate::matlab::LabResult;
use crate::tabs::{LinkAnim, Tabs};
use reborn_core::glam::{EulerRot, Mat3, Quat, Vec3};
use reborn_core::picture::Image;
use reborn_core::ui::{blit, UiFile};

pub const W: i32 = 240;
pub const H: i32 = 320;
const ROLES: [&str; 4] = ["neutral check", "positive check", "negative check", "intersect check"];
const FIELDS: [&str; 12] = ["offset x", "offset y", "offset z", "rotate x", "rotate y", "rotate z", "size x", "size y", "size z", "origin x", "origin y", "origin z"];

pub struct Attrs {
    ui: UiFile,
    background: Image,
    pub name: String,
    /// offset (position), rotate (degrees, XYZ), size, origin.
    pub vals: [f32; 12],
    /// Boolean role: 0 neutral, 1 positive, 2 negative, 3 intersect.
    pub role: usize,
    /// Field being typed into (index, text so far); 12 = the name.
    editing: Option<(usize, String)>,
    /// General tab flags: hidden, locked, show as box, show origin.
    pub flags: [bool; 4],
    /// Linking and Animation tabs.
    pub tabs: Tabs,
    /// Transfer: the boolean role is passed to every member of the object's group.
    pub transfer: bool,
    /// The name is still selected, as the dialog opens (real: white on navy); typing replaces it.
    fresh: bool,
    /// When the dialog opened (the caret blinks from then).
    pub opened: std::time::Instant,
}

/// Bryce shows positions and sizes in its own units, 10.24 to one of ours: a new ellipsoid, 2 x 4
/// x 2 here and resting on the ground, reads Position 0 / 20.48 / 0 and Size 20.48 / 40.96 /
/// 20.48 in real Bryce 3D. REBORN_ATTR_RAWUNITS shows ours.
pub fn unit(k: usize) -> f32 {
    if (3..6).contains(&k) || reborn_core::envflag::flag("REBORN_ATTR_RAWUNITS") { 1.0 } else { 10.24 }
}

/// A value as the fields show it: two decimals, and a bare "0" for nothing. Real after drags on
/// the Edit tools reads 25.60, 15.00, -15.00, 30.72 and 0 (real/ed4-ed8).
/// REBORN_ATTR_TRIM: trailing zeros dropped ("15", "25.6"), as before.
fn shown(v: f32) -> String {
    let t = format!("{:.2}", v);
    if t == "0.00" || t == "-0.00" {
        return "0".into();
    }
    if !reborn_core::envflag::flag("REBORN_ATTR_TRIM") {
        return t;
    }
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" || t.is_empty() { "0".into() } else { t.to_string() }
}

/// Text drawn in one of Bryce's outline fonts: (pixels, [left, top, right, bottom], text, font,
/// size, argb, txel flags) -> drawn.
pub type FText<'a> = &'a dyn Fn(&mut [[u8; 4]], [i32; 4], &str, &str, f32, u32, u32) -> bool;

pub const FLAGS: [&str; 4] = ["hidden check", "locked check", "show as box check", "show origin check"];

/// Placement → (offset, rotate degrees, size): world = R · diag(size) · local (unit shapes) + t.
pub fn decompose(m: Mat3, t: Vec3) -> [f32; 9] {
    let size = Vec3::new(m.x_axis.length(), m.y_axis.length(), m.z_axis.length());
    let r = Mat3::from_cols(m.x_axis / size.x.max(1e-9), m.y_axis / size.y.max(1e-9), m.z_axis / size.z.max(1e-9));
    let (x, y, z) = Quat::from_mat3(&r).to_euler(EulerRot::XYZ);
    [t.x, t.y, t.z, x.to_degrees(), y.to_degrees(), z.to_degrees(), size.x, size.y, size.z]
}

pub fn compose(v: &[f32]) -> (Mat3, Vec3) {
    let r = Mat3::from_quat(Quat::from_euler(EulerRot::XYZ, v[3].to_radians(), v[4].to_radians(), v[5].to_radians()));
    (r * Mat3::from_diagonal(Vec3::new(v[6], v[7], v[8])), Vec3::new(v[0], v[1], v[2]))
}

impl Attrs {
    pub fn open(bryce: &std::path::Path, name: &str, m: Mat3, t: Vec3, role: usize, flags: [bool; 4], la: LinkAnim) -> Option<Attrs> {
        let ui = UiFile::load(&bryce.join("Data").join("editobjattrs.dat")).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        let mut bg = Image { w: W as usize, h: H as usize, px: vec![[80, 80, 80, 255]; (W * H) as usize] };
        for (n, x, y) in [("edit objattrs title", 0, 0), ("tab 1 back", 0, 20)] {
            if let Some(i) = ui.images.get(n) {
                reborn_core::ui::copy_art(&mut bg.px, bg.w, bg.h, i, x, y);
            }
        }
        // The strip beside the buttons takes its colour element (as the Light Lab's does).
        if let Some(c) = ui.colors.get("bottom color strip") {
            for y in 302..H {
                for x in 0..195 {
                    bg.px[(y * W + x) as usize] = [c[0], c[1], c[2], 255];
                }
            }
        }
        for (n, x, y) in [("cancel normal", 195, 302), ("ok normal", 215, 302)] {
            if let Some(i) = ui.images.get(n) {
                blit(&mut bg.px, bg.w, bg.h, i, x, y);
            }
        }
        let d = decompose(m, t);
        let mut vals = [0.0; 12];
        vals[..9].copy_from_slice(&d);
        vals[9..].copy_from_slice(&d[..3]);
        let tabs = Tabs::new(&ui, la);
        Some(Attrs { ui, background: bg, name: name.to_string(), vals, role, editing: None, flags, tabs, transfer: false, fresh: true, opened: std::time::Instant::now() })
    }

    fn rect(&self, name: &str) -> Option<(i32, i32, i32, i32)> {
        self.ui.elements.iter().find(|e| e.name == name).map(|e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ftext: FText) {
        reborn_core::ui::copy_art(px, w, h, &self.background, ox, oy);
        if self.tabs.draw(&self.ui, px, w, h, ox, oy, text, ftext) {
            return;
        }
        let fill = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), c: [u8; 4]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = c;
                }
            }
        };
        if let (true, Some(r)) = (self.transfer, self.rect("transfer check")) {
            fill(px, (r.0 + 3, r.1 + 3, r.0 + 9, r.1 + 9), [20, 20, 20, 255]);
        }
        for (k, n) in FLAGS.iter().enumerate() {
            if let (true, Some(r)) = (self.flags[k], self.rect(n)) {
                // Bryce's red tick (image "check on"), as on the Animation tab.
                match self.ui.images.get("check on").filter(|_| !reborn_core::envflag::flag("REBORN_ATTR_OLDTEXT")) {
                    Some(i) => blit(px, w, h, i, ox + r.0, oy + r.1),
                    None => fill(px, (r.0 + 3, r.1 + 3, r.0 + 9, r.1 + 9), [20, 20, 20, 255]),
                }
            }
        }
        // Selected boolean role: the radio's "on" dot over its check box.
        if let (Some(r), Some(dot)) = (self.rect(ROLES[self.role]), self.ui.images.get("radio on")) {
            blit(px, w, h, dot, ox + r.0, oy + r.1);
        }
        // "Transfer Material of Negative Boolean": its label is an image at half strength unless the
        // role is negative (element "transfer negative", opacity 0.5; real capture, neutral sphere).
        if let (Some(r), Some(i)) = (self.rect("transfer negative"), self.ui.images.get("transfer negative")) {
            reborn_core::ui::blit_alpha(px, w, h, i, ox + r.0, oy + r.1, if self.role == 2 { 256 } else { 128 });
        }
        let old = reborn_core::envflag::flag("REBORN_ATTR_OLDTEXT");
        // "Absolute Coordinates" beside the menu triangle, greyed (real: 114 px of bold text ending
        // at x 198 of the dialog). Its ink is 191: the 151 full-ink pixels of real/attr s2 are
        // 191 where the 200 used before put 200 (REBORN_ATTR_ABS200: 200).
        if let (false, Some(r)) = (old, self.rect("hierarchy text")) {
            ftext(px, [ox + r.0, oy + r.1, ox + 200, oy + r.3], "Absolute Coordinates", "helvetica bold", 11.0, if reborn_core::envflag::flag("REBORN_ATTR_ABS200") { 0xffc8c8c8 } else { 0xffbfbfbf }, 0x20);
        }
        // Fields are white with small centred text; the name is selected when the dialog opens.
        if let Some(r) = self.rect("object name") {
            let active = matches!(self.editing, Some((12, _)));
            fill(px, r, if active || !old { [255, 255, 255, 255] } else { [225, 225, 225, 255] });
            let s = match &self.editing {
                Some((12, t)) => format!("{t}_"),
                _ => self.name.clone(),
            };
            if old {
                text(px, ox + r.0 + 2, oy + r.1 + 2, &s, [0, 0, 0, 255]);
            } else {
                let sel = self.fresh && self.editing.is_none();
                if sel && reborn_core::envflag::flag("REBORN_ATTR_OLDSEL") {
                    fill(px, (r.0 + 1, r.1 + 1, r.0 + 3 + 5 * s.len() as i32, r.3 - 1), [0, 0, 128, 255]);
                } else if sel {
                    // Real (real/dlg1, dialog at (725,516)): the highlight is the text's own
                    // width, 9 rows from the field's top row (x 11..40, y 71..79 in the dialog
                    // for "Sphere 2"), and a black caret one pixel wide blinks in the column
                    // after it (x 41, the same rows; on in 12 of 22 frames). Its colour there
                    // is the system's highlight colour; navy as on the Windows of the time.
                    // The text's width is measured by drawing it: its last inked column.
                    // The caret is taken to blink at Windows' default 530 ms (not measured).
                    // REBORN_ATTR_OLDSEL: 5 px a letter and no caret, as before.
                    ftext(px, [ox + r.0 + 2, oy + r.1 + 1, ox + r.2, oy + r.3], &s, "helvetica", 8.0, 0xff000000, 0);
                    let mut right = r.0 + 2;
                    for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                        for x in (ox + r.0 + 2).max(0)..(ox + r.2).min(w as i32) {
                            if px[y as usize * w + x as usize][..3] != [255, 255, 255] {
                                right = right.max(x - ox + 1);
                            }
                        }
                    }
                    fill(px, (r.0 + 2, r.1, right, r.1 + 9), [0, 0, 128, 255]);
                    if (self.opened.elapsed().as_millis() / 530) % 2 == 0 {
                        fill(px, (right, r.1, right + 1, r.1 + 9), [0, 0, 0, 255]);
                    }
                }
                ftext(px, [ox + r.0 + 2, oy + r.1 + 1, ox + r.2, oy + r.3], &s, "helvetica", 8.0, if sel { 0xffffffff } else { 0xff000000 }, 0);
            }
        }
        for (i, f) in FIELDS.iter().enumerate() {
            let Some(r) = self.rect(f) else { continue };
            let active = matches!(&self.editing, Some((k, _)) if *k == i);
            fill(px, r, if active || !old { [255, 255, 255, 255] } else { [225, 225, 225, 255] });
            let s = match &self.editing {
                Some((k, t)) if *k == i => format!("{t}_"),
                _ if old => format!("{:.2}", self.vals[i]),
                _ => shown(self.vals[i] * unit(i)),
            };
            if old {
                text(px, ox + r.0 + 2, oy + r.1 + 2, &s, [0, 0, 0, 255]);
            } else {
                ftext(px, [ox + r.0, oy + r.1 + 1, ox + r.2, oy + r.3], &s, "helvetica", 8.0, 0xff000000, 0x80);
            }
        }
    }

    fn commit(&mut self) {
        if let Some((k, t)) = self.editing.take() {
            if k == 12 {
                if !t.trim().is_empty() {
                    self.name = t;
                }
            } else if let Ok(v) = t.trim().parse::<f32>() {
                self.set(k, v / unit(k));
            }
        }
    }

    /// Set a field; origin and offset move together (the origin is the object's centre here).
    pub fn set(&mut self, k: usize, v: f32) {
        let v = if (6..9).contains(&k) { v.max(1e-4) } else { v };
        self.vals[k] = v;
        if k < 3 {
            self.vals[k + 9] = v;
        } else if k >= 9 {
            self.vals[k - 9] = v;
        }
    }

    pub fn set_named(&mut self, name: &str, v: f32) {
        if let Some(k) = FIELDS.iter().position(|f| *f == name) {
            self.set(k, v);
        }
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        self.fresh = false;
        let inside = |r: Option<(i32, i32, i32, i32)>| r.is_some_and(|r| x >= r.0 && x < r.2 && y >= r.1 && y < r.3);
        self.commit();
        if inside(self.rect("ok")) {
            return LabResult::Ok;
        }
        if inside(self.rect("cancel")) {
            return LabResult::Cancel;
        }
        if self.tabs.press(&self.ui, x, y) {
            return LabResult::Redraw;
        }
        for (k, n) in FLAGS.iter().enumerate() {
            if inside(self.rect(n)) {
                self.flags[k] = !self.flags[k];
                return LabResult::Redraw;
            }
        }
        if inside(self.rect("transfer check")) {
            self.transfer = !self.transfer;
            return LabResult::Redraw;
        }
        for (k, n) in ROLES.iter().enumerate() {
            if inside(self.rect(n)) {
                self.role = k;
                return LabResult::Redraw;
            }
        }
        if inside(self.rect("object name")) {
            self.editing = Some((12, self.name.clone()));
            return LabResult::Redraw;
        }
        for (i, f) in FIELDS.iter().enumerate() {
            if inside(self.rect(f)) {
                self.editing = Some((i, String::new()));
                return LabResult::Redraw;
            }
        }
        LabResult::Redraw
    }

    /// Typed text: characters go into the active field; Tab moves on, Enter commits.
    pub fn key(&mut self, s: &str, enter: bool, tab: bool, backspace: bool) -> LabResult {
        if self.tabs.key(s, enter, backspace) {
            return LabResult::Redraw;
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
                Some((k, _)) if *k < 11 => k + 1,
                _ => 0,
            };
            self.commit();
            self.editing = Some((next, String::new()));
            return LabResult::Redraw;
        }
        if self.fresh && self.editing.is_none() && (backspace || !s.is_empty()) {
            // Typing over the selected name replaces it.
            self.editing = Some((12, String::new()));
        }
        self.fresh = false;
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

    pub fn placement(&self) -> (Mat3, Vec3) {
        compose(&self.vals[..9])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decompose_round_trip() {
        let (m, t) = compose(&[1.0, 2.0, 3.0, 10.0, 20.0, 30.0, 2.0, 3.0, 4.0]);
        let d = decompose(m, t);
        for (a, b) in d.iter().zip([1.0, 2.0, 3.0, 10.0, 20.0, 30.0, 2.0, 3.0, 4.0]) {
            assert!((a - b).abs() < 1e-3, "{d:?}");
        }
    }
}
