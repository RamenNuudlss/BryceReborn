//! Object Attributes dialog (Objects ▸ Attributes…): name and the numeric placement fields of
//! the General tab. Art and layout come from Data/editobjattrs.dat at runtime.

use crate::form::win_field_font;
use crate::matlab::LabResult;
use crate::numbox::{self, Did, DlgKey, EditBox, Place, Rule};
use crate::tabs::{LinkAnim, Tabs};
use reborn_core::glam::{EulerRot, Mat3, Quat, Vec3};
use reborn_core::picture::Image;
use reborn_core::ui::{blit, UiFile};

pub const W: i32 = 240;
pub const H: i32 = 320;
const ROLES: [&str; 4] = ["neutral check", "positive check", "negative check", "intersect check"];
/// The boxes in the order Tab takes them: the name (12), then as the dialog is built (0x4903af).
const ORDER: [usize; 13] = [12, 9, 10, 11, 0, 1, 2, 3, 4, 5, 6, 7, 8];
const FIELDS: [&str; 12] = ["offset x", "offset y", "offset z", "rotate x", "rotate y", "rotate z", "size x", "size y", "size z", "origin x", "origin y", "origin z"];

pub struct Attrs {
    ui: UiFile,
    /// OK or Cancel, while the button is held.
    pub held: Option<crate::form::Held>,
    background: Image,
    pub name: String,
    /// offset (position), rotate (degrees, XYZ), size, origin.
    pub vals: [f32; 12],
    /// Boolean role: 0 neutral, 1 positive, 2 negative, 3 intersect.
    pub role: usize,
    /// Field being typed into (index, text so far); 12 = the name.
    editing: Option<(usize, EditBox)>,
    /// What was typed in each box and the number it made: the box goes on showing it.
    kept: [Option<(String, f32)>; 12],
    /// The button is down in the edited box.
    marking: bool,
    last_press: Option<(std::time::Instant, usize)>,
    /// General tab flags: hidden, locked, show as box, show origin.
    pub flags: [bool; 4],
    /// Linking and Animation tabs.
    pub tabs: Tabs,
    /// Transfer: the boolean role is passed to every member of the object's group.
    pub transfer: bool,
    /// The name is still selected, as the dialog opens (real: white on navy); typing replaces it.
    fresh: bool,
    /// The shape's own box, which Size is counted in (`wire::own_size`).
    dims: Vec3,
    /// The fields as the dialog opened: nothing is placed anew when they are left alone.
    was: [f32; 12],
    /// The Linking and Animation tabs as it opened.
    pub was_tabs: LinkAnim,
    /// The file group it is for, if not an object.
    pub group: Option<u32>,
    /// Origin and Position are tied together: the red lock.
    pub tied: bool,
    /// When the dialog opened (the caret blinks from then).
    pub opened: std::time::Instant,
}

/// Bryce shows positions and sizes in its own units, 10.24 to one of ours: a new ellipsoid, 2 x 4
/// x 2 here and resting on the ground, reads Position 0 / 20.48 / 0 and Size 20.48 / 40.96 /
/// 20.48 in real Bryce 3D. REBORN_ATTR_RAWUNITS shows ours.
pub fn unit(k: usize) -> f32 {
    if (3..6).contains(&k) || reborn_core::envflag::flag("REBORN_ATTR_RAWUNITS") { 1.0 } else { 10.24 }
}

/// A value as the fields show it: with two decimals when it is more than 0.001 past the whole
/// number below it (towards 0), else that number alone (0x50b939..0x50b99a: 0x61fba0 cuts it off,
/// 0.001 at 0x626a78). So 15 is "15" and a hair less "15.00": real shows "15" and "-10" for a
/// group's angles (real/fg1 s2), 15.00 and -15.00 after drags on the Edit tools (real/ed4-ed8).
/// REBORN_ATTR_TWODEC: always two decimals but for 0, as before.
/// REBORN_ATTR_TRIM: trailing zeros dropped ("15", "25.6"), as before.
fn shown(v: f32) -> String {
    if !reborn_core::envflag::flag("REBORN_ATTR_TWODEC") && !reborn_core::envflag::flag("REBORN_ATTR_TRIM") && v.abs() < 1e9 {
        return if (v - v.trunc()).abs() > 0.001 { crate::numbox::two(v as f64) } else { format!("{}", v.trunc() as i64) };
    }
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

/// REBORN_ANGLES_XYZ: the turn about z first, about x last, as before.
fn old_order() -> bool {
    reborn_core::envflag::flag("REBORN_ANGLES_XYZ")
}

/// The turn that three angles (radians) make: about x first, then y, then z, all about the world's
/// axes. The dialog on real pendulum's Cylinder 1 reads 8.34, -81.06, 90.01 (real/ra3), on duck's
/// Sphere 1 68.43, 21.49, 0 (real/ra4) and on arrangingobjects' Group 4 15, 0, -10 (real/fg1):
/// Rz Ry Rx gives their records' rows to 1e-4 and no other order does for all three.
pub fn turned(x: f32, y: f32, z: f32) -> Mat3 {
    if old_order() { Mat3::from_euler(EulerRot::XYZ, x, y, z) } else { Mat3::from_euler(EulerRot::ZYX, z, y, x) }
}

/// The three angles of `turned` for a turn.
fn angles(r: Mat3) -> (f32, f32, f32) {
    let y = (-r.x_axis.z).clamp(-1.0, 1.0).asin();
    if r.x_axis.z.abs() > 0.999999 {
        return ((-r.z_axis.y).atan2(r.y_axis.y), y, 0.0);
    }
    (r.y_axis.z.atan2(r.z_axis.z), y, r.x_axis.y.atan2(r.x_axis.x))
}

/// Placement → (offset, rotate degrees, size): world = R · diag(size) · local (unit shapes) + t.
pub fn decompose(m: Mat3, t: Vec3) -> [f32; 9] {
    let size = Vec3::new(m.x_axis.length(), m.y_axis.length(), m.z_axis.length());
    let r = Mat3::from_cols(m.x_axis / size.x.max(1e-9), m.y_axis / size.y.max(1e-9), m.z_axis / size.z.max(1e-9));
    let (x, y, z) = if old_order() { Quat::from_mat3(&r).to_euler(EulerRot::XYZ) } else { angles(r) };
    [t.x, t.y, t.z, x.to_degrees(), y.to_degrees(), z.to_degrees(), size.x, size.y, size.z]
}

pub fn compose(v: &[f32]) -> (Mat3, Vec3) {
    let r = turned(v[3].to_radians(), v[4].to_radians(), v[5].to_radians());
    (r * Mat3::from_diagonal(Vec3::new(v[6], v[7], v[8])), Vec3::new(v[0], v[1], v[2]))
}

impl Attrs {
    pub fn open(bryce: &std::path::Path, name: &str, m: Mat3, t: Vec3, role: usize, flags: [bool; 4], la: LinkAnim, names: Vec<(String, reborn_core::links::Link)>, dims: Vec3) -> Option<Attrs> {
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
        (0..3).for_each(|k| vals[6 + k] *= dims[k]);
        vals[9..].copy_from_slice(&d[..3]);
        let tabs = Tabs::new(&ui, la, names);
        Some(Attrs { ui, background: bg, name: name.to_string(), vals, role, editing: None, kept: Default::default(), marking: false, last_press: None, flags, was_tabs: tabs.v.clone(), tabs, dims, was: vals, group: None, tied: false, transfer: false, fresh: true, opened: std::time::Instant::now(), held: None })
    }

    fn rect(&self, name: &str) -> Option<(i32, i32, i32, i32)> {
        self.ui.elements.iter().find(|e| e.name == name).map(|e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ftext: FText) {
        reborn_core::ui::copy_art(px, w, h, &self.background, ox, oy);
        if let Some(n) = self.held.as_ref().filter(|h| h.on).map(|h| h.name.as_str()) {
            if let (Some(r), Some(i)) = (self.rect(n), crate::form::lit(&self.ui, n)) {
                blit(px, w, h, i, ox + r.0, oy + r.1);
            }
        }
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
        // A group has no origin handle, and its origin is tied to its position (real/fg1 s2).
        for (n, art, on) in [("show origin grayed", "show origin grayed", self.group.is_some()), ("constrain lock", "constrain selected", self.tied)] {
            if let (true, Some(r), Some(i)) = (on, self.rect(n), self.ui.images.get(art)) {
                reborn_core::ui::copy_art(px, w, h, i, ox + r.0, oy + r.1);
            }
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
            // The name and the numbers are Windows' edit boxes, lettered alike typed in or not
            // (0x50b1a5; real/lg1..lg4). REBORN_ATTR_HELVBOXES: small Helvetica but where typed in.
            let win = !old && win_field_font().is_some();
            let all = win && !reborn_core::envflag::flag("REBORN_ATTR_HELVBOXES");
            let s = match &self.editing {
                Some((12, t)) => t.text(),
                _ => self.name.clone(),
            };
            if let Some((_, b)) = self.editing.as_ref().filter(|(k, _)| *k == 12 && win) {
                b.draw(px, w, h, self.place(12, ox, oy));
            } else if all && self.fresh && self.editing.is_none() {
                self.boxed(12).draw(px, w, h, self.place(12, ox, oy));
            } else if all {
                self.boxed(12).draw_idle(px, w, h, self.place(12, ox, oy));
            } else if old {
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
            if let Some((_, b)) = self.editing.as_ref().filter(|(k, _)| *k == i && !old && win_field_font().is_some()) {
                b.draw(px, w, h, self.place(i, ox, oy));
                continue;
            }
            if !old && win_field_font().is_some() && !reborn_core::envflag::flag("REBORN_ATTR_HELVBOXES") {
                self.boxed(i).draw_idle(px, w, h, self.place(i, ox, oy));
                continue;
            }
            let s = match &self.editing {
                Some((k, t)) if *k == i => format!("{}_", t.text()),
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
                if !t.text().trim().is_empty() {
                    self.name = t.text();
                }
            } else if t.text() != self.shown_in(k) {
                if !t.text().trim().is_empty() {
                    self.set(k, t.number() as f32 / unit(k));
                }
                // The box keeps what was typed, nothing too (real/lg3 s14, lg4 s25).
                // REBORN_BOX_REWRITE: the number written anew, as before.
                if !reborn_core::envflag::flag("REBORN_BOX_REWRITE") {
                    self.kept[k] = Some((t.text(), self.vals[k]));
                }
            }
        }
    }

    /// Box `k` (12: the name) as it stands.
    fn shown_in(&self, k: usize) -> String {
        match self.kept.get(k) {
            _ if k == 12 => self.name.clone(),
            Some(Some((t, v))) if *v == self.vals[k] => t.clone(),
            _ => shown(self.vals[k] * unit(k)),
        }
    }

    /// Box `k` as typing in it begins, all of it selected. Position and Size step by 5.12
    /// with Ctrl (0x498010); Rotate goes to 999 either way, the others to 99999 (0x497208,
    /// 0x49743a, 0x497640, 0x497772); the name takes 32 characters (0x4906fc).
    fn boxed(&self, k: usize) -> EditBox {
        let most = if (3..6).contains(&k) { 999.0 } else { 99999.0 };
        EditBox::new(&self.shown_in(k), if k == 12 { Rule::Text } else { Rule::Number }).big(k < 3 || (6..9).contains(&k)).within(-most, most)
    }

    /// Where box `k`'s text stands in the picture, the dialog at (ox, oy).
    fn place(&self, k: usize, ox: i32, oy: i32) -> Place {
        let r = self.rect(if k == 12 { "object name" } else { FIELDS[k] }).unwrap_or_default();
        Place { r: [ox + r.0 + if k == 12 { 2 } else { 0 }, oy + r.1, ox + r.2, oy + r.3], centre: k < 12 }
    }

    fn press_box(&mut self, k: usize, x: i32) {
        let mut b = match self.editing.take() {
            Some((e, b)) if e == k => b,
            _ => self.boxed(k),
        };
        let now = std::time::Instant::now();
        let twice = self.last_press.replace((now, k)).is_some_and(|(t, j)| j == k && now.duration_since(t).as_millis() < 500);
        b.press(self.place(k, 0, 0), x, twice);
        if numbox::old() && k < 12 {
            b.put("");
        }
        self.marking = !twice;
        self.editing = Some((k, b));
    }

    /// The pointer moved, the button perhaps held in a box: the selection follows it.
    pub fn motion(&mut self, x: i32) -> LabResult {
        let Some((k, mut b)) = self.editing.clone().filter(|_| self.marking) else { return LabResult::None };
        b.drag(self.place(k, 0, 0), x);
        self.editing = Some((k, b));
        LabResult::Redraw
    }

    pub fn release(&mut self) {
        self.marking = false;
    }

    /// The object's origin, when it is not its middle.
    pub fn set_origin(&mut self, o: Vec3) {
        self.vals[9..].copy_from_slice(&o.to_array());
        self.was = self.vals;
    }

    /// Set a field; the origin and the position move together while they are tied (the lock).
    /// REBORN_ATTRS_TIED: always, as before.
    pub fn set(&mut self, k: usize, v: f32) {
        let v = if (6..9).contains(&k) { v.max(1e-4) } else { v };
        self.vals[k] = v;
        if !self.tied && !reborn_core::envflag::flag("REBORN_ATTRS_TIED") {
            return;
        }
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

    /// Take what is being typed.
    pub fn settle(&mut self) {
        self.commit();
    }

    /// The pointer is on OK or Cancel.
    pub fn over(&self, name: &str, x: i32, y: i32) -> bool {
        self.rect(name).is_some_and(|r| crate::form::within(r, x, y))
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        // Outside it the dialog closes as with Cancel (real/lb1 s12, lb2 s7).
        // REBORN_ATTR_STAYS: nothing happened.
        if (x < 0 || y < 0 || x >= W || y >= H) && !reborn_core::envflag::flag("REBORN_ATTR_STAYS") {
            return LabResult::Cancel;
        }
        if std::mem::take(&mut self.fresh) && self.editing.is_none() {
            self.editing = Some((12, self.boxed(12)));
        }
        let inside = |r: Option<(i32, i32, i32, i32)>| r.is_some_and(|r| x >= r.0 && x < r.2 && y >= r.1 && y < r.3);
        let same = self.editing.clone().filter(|(k, _)| inside(self.rect(if *k == 12 { "object name" } else { FIELDS[*k] })));
        // The box being typed in stays as it is until the button does its work (real/ei4 s6).
        let held = [("ok", LabResult::Ok), ("cancel", LabResult::Cancel)].into_iter().find(|b| inside(self.rect(b.0)));
        if let Some((_, r)) = held.filter(|_| !reborn_core::envflag::flag("REBORN_OK_ONPRESS")) {
            return r;
        }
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
            if inside(self.rect(n)) && !(k == 3 && self.group.is_some()) {
                self.flags[k] = !self.flags[k];
                return LabResult::Redraw;
            }
        }
        // The lock between Origin and Position; a group's stays shut.
        if inside(self.rect("constrain lock")) && !reborn_core::envflag::flag("REBORN_ATTRS_TIED") {
            self.tied = self.group.is_some() || !self.tied;
            return LabResult::Redraw;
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
            self.editing = same;
            self.press_box(12, x);
            return LabResult::Redraw;
        }
        for (i, f) in FIELDS.iter().enumerate() {
            if inside(self.rect(f)) {
                self.editing = same;
                self.press_box(i, x);
                return LabResult::Redraw;
            }
        }
        LabResult::Redraw
    }

    /// A key: into the box being typed in; Tab goes to the next one, with Shift the one before
    /// (0x4aa810), the name's among them; Return closes with OK.
    pub fn key(&mut self, key: DlgKey) -> LabResult {
        // Return takes what is being typed and closes with OK at once (real/lb7 s5, lb8 s8).
        // REBORN_RETURN_COMMITS: the first Return only took it.
        let at_once = !reborn_core::envflag::flag("REBORN_RETURN_COMMITS");
        let enter = key == DlgKey::Enter;
        if self.tabs.key(key) && !(enter && at_once) {
            return LabResult::Redraw;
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
        // The dialog opens with the name in its box, selected.
        if std::mem::take(&mut self.fresh) && self.editing.is_none() {
            self.editing = Some((12, self.boxed(12)));
        }
        if key == DlgKey::Tab {
            let back = numbox::MODS.with(|m| m.get()).shift && !numbox::old();
            let Some(k) = self.editing.as_ref().map(|e| e.0) else { return LabResult::None };
            self.commit();
            let at = ORDER.iter().position(|o| *o == k).unwrap_or(0);
            let next = ORDER[(at + if back { ORDER.len() - 1 } else { 1 }) % ORDER.len()];
            self.editing = Some((next, self.boxed(next)));
            return LabResult::Redraw;
        }
        if let (DlgKey::Edit(e), Some((_, b))) = (key, &mut self.editing) {
            return if b.key(e) == Did::Nothing { LabResult::None } else { LabResult::Redraw };
        }
        LabResult::None
    }

    pub fn placement(&self) -> (Mat3, Vec3) {
        let mut v = self.vals;
        (0..3).for_each(|k| v[6 + k] /= self.dims[k]);
        compose(&v[..9])
    }

    /// How far the Origin and the Position were moved, when they were not moved as one.
    pub fn shifts(&self) -> Option<(Vec3, Vec3)> {
        let d = |k: usize| Vec3::new(self.vals[k] - self.was[k], self.vals[k + 1] - self.was[k + 1], self.vals[k + 2] - self.was[k + 2]);
        let (p, o) = (d(0), d(9));
        ((p - o).abs().max_element() > 1e-6 * (1.0 + p.abs().max_element())).then_some((o, p))
    }

    /// Whether the turn or the size was changed.
    pub fn turned(&self) -> bool {
        self.vals[3..9] != self.was[3..9]
    }

    /// Whether a number was changed. Composing a place anew from the fields loses a shear.
    pub fn moved(&self) -> bool {
        self.vals != self.was || reborn_core::envflag::flag("REBORN_ATTRS_REBUILD")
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
