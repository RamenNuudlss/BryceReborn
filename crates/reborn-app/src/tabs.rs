//! The Linking and Animation tabs shared by the Object Attributes and Camera dialogs
//! (editobjattrs.dat / editcamera.dat): parent and track object names, what a parent's motion
//! passes on, position on a motion path, trajectory display, alignment and playback mode.

use crate::numbox::{DlgKey, EditBox, Rule};
use reborn_core::links::{self, Link};
use reborn_core::picture::Image;
use reborn_core::ui::{blit, UiFile};

/// What propagates from a parent: offset, rotation, size, distance, and constrain.
pub const PROPS: [&str; 5] = ["link check prop offset", "link check prop rotation", "link check prop size", "link check prop distance", "link check constrain"];
pub const TRAJ: [&str; 3] = ["anim check traj hide", "anim check traj show select", "anim check traj show always"];
pub const SHOW: [&str; 3] = ["anim check show handles", "anim check show tangents", "anim check show as ribbon"];
pub const ALIGN: [&str; 2] = ["anim check align to none", "anim check align to traj"];
pub const PLAY: [&str; 4] = ["anim check one", "anim check repeat", "anim check pendulum", "anim check circular"];
pub const EXTRA: [&str; 3] = ["anim check align with twist", "anim check auto bank", "anim check camera up"];

/// Per-object linking and animation options (also kept by the app between dialog visits).
#[derive(Clone, Debug, PartialEq)]
pub struct LinkAnim {
    pub parent: Link,
    pub track: Link,
    /// Position on a motion path, percent.
    pub pos_on_path: f32,
    pub props: [bool; 5],
    pub traj: usize,
    pub show: [bool; 3],
    pub align: usize,
    pub play: usize,
    pub extra: [bool; 3],
    /// Which local axis faces the track object: +X, +Y, +Z, -X, -Y, -Z (real: +Z after a
    /// target drag, real/targ1); 6: none, as the original's oldest files have it.
    pub orient: usize,
}

impl LinkAnim {
    /// The play mode as a track holds it (`br3::PLAY_MODE`).
    pub fn play_word(&self) -> u32 {
        [0, 3, 2, 1][self.play.min(3)]
    }

    /// The options as a file's object has them.
    pub fn from_file(l: &links::ObjLink) -> LinkAnim {
        let on = |b: u32| l.word & b != 0;
        LinkAnim {
            parent: l.parent,
            track: l.track,
            props: [!on(links::NO_OFFSET), !on(links::NO_ROTATION), !on(links::NO_SIZE), !on(links::NO_DISTANCE), on(links::CONSTRAIN)],
            traj: if on(links::SHOW_ALWAYS) { 2 } else { on(links::SHOW_SELECTED) as usize },
            show: [!on(links::NO_HANDLES), on(links::TANGENTS), on(links::RIBBON)],
            align: on(links::ALIGN) as usize,
            play: [0, 3, 2, 1][l.play.min(3) as usize],
            orient: [links::AXIS_X, links::AXIS_Y, links::AXIS_Z].iter().position(|b| on(*b)).map_or(6, |k| if on(links::AXIS_NEG) { k + 3 } else { k }),
            ..Default::default()
        }
    }

    /// The record's options word (`links`).
    pub fn word(&self) -> u32 {
        let p = &self.props;
        let mut w = 0;
        for (on, b) in [
            (!p[0], links::NO_OFFSET),
            (!p[1], links::NO_ROTATION),
            (!p[2], links::NO_SIZE),
            (!p[3], links::NO_DISTANCE),
            (p[4], links::CONSTRAIN),
            (self.traj == 1, links::SHOW_SELECTED),
            (self.traj == 2, links::SHOW_ALWAYS),
            (!self.show[0], links::NO_HANDLES),
            (self.show[1], links::TANGENTS),
            (self.show[2], links::RIBBON),
            (self.align == 1, links::ALIGN),
            (self.orient < 6, [links::AXIS_X, links::AXIS_Y, links::AXIS_Z][self.orient % 3]),
            ((3..6).contains(&self.orient), links::AXIS_NEG),
        ] {
            if on {
                w |= b;
            }
        }
        w
    }
}

pub const ORIENT: [&str; 6] = ["link orient pos x", "link orient pos y", "link orient pos z", "link orient neg x", "link orient neg y", "link orient neg z"];

/// A new object's options as the real dialog shows them (duck scene, new ellipsoid): no parent or
/// track, Show When Selected, Show Handles ticked, Do Not Align, Make One-Shot. After a link drag
/// the real tab has Distance, Offset, Rotation and Size all ticked (real/link2).
impl Default for LinkAnim {
    fn default() -> Self {
        LinkAnim { parent: Link::None, track: Link::None, pos_on_path: 0.0, props: [true, true, true, true, false], traj: 1, show: [true, false, false], align: 0, play: 0, extra: [false; 3], orient: 2 }
    }
}

/// Tab strip state and the text field being typed in.
pub struct Tabs {
    pub tab: usize,
    pub v: LinkAnim,
    pages: [Option<Image>; 2],
    /// 2 position on path.
    editing: Option<(usize, EditBox)>,
    /// What the parent and track lists offer after "None", by name.
    pub names: Vec<(String, Link)>,
    /// The list just asked for by a click on its field: 0 parent, 1 track.
    pub menu: Option<usize>,
}

fn opaque(i: &Image) -> Image {
    Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() }
}

/// Element rectangle; the propagate checks sit in the "link parent back" panel and the position
/// field in the "link path back" panel, whose own rectangles give their offsets.
fn rect(ui: &UiFile, name: &str) -> Option<(i32, i32, i32, i32)> {
    let e = ui.elements.iter().find(|e| e.name == name)?;
    let (dx, dy) = if name.starts_with("link check") {
        ui.elements.iter().find(|e| e.name == "link parent back").map_or((0, 0), |p| (p.rect.left, p.rect.top))
    } else if name.starts_with("link orient") {
        ui.elements.iter().find(|e| e.name == "link track back").map_or((0, 0), |p| (p.rect.left, p.rect.top))
    } else if name.contains("pos on path") {
        ui.elements.iter().find(|e| e.name == "link path back").map_or((0, 0), |p| (p.rect.left, p.rect.top))
    } else {
        (0, 0)
    };
    Some((e.rect.left + dx, e.rect.top + dy, e.rect.right + dx, e.rect.bottom + dy))
}

impl Tabs {
    pub fn new(ui: &UiFile, v: LinkAnim, names: Vec<(String, Link)>) -> Tabs {
        let page = |n: &str| ui.images.get(n).map(|i| opaque(i));
        Tabs { tab: 0, v, pages: [page("tab 2 back"), page("tab 3 back")], editing: None, names, menu: None }
    }

    /// The parent or track object's name.
    fn name(&self, k: usize) -> String {
        let l = if k == 0 { self.v.parent } else { self.v.track };
        self.names.iter().find(|n| n.1 == l).map_or(String::new(), |n| n.0.clone())
    }

    /// The list of field `k` as real duck's Sphere 1 shows it (real/ul1 s6): "None", a line,
    /// "Perspective Camera", then the objects by name, a tick beside the one in force.
    pub fn menu_items(&self, k: usize) -> (Vec<String>, usize) {
        let l = if k == 0 { self.v.parent } else { self.v.track };
        let mut v = vec!["None".to_string(), "-".to_string()];
        v.extend(self.names.iter().map(|n| n.0.clone()));
        (v, self.names.iter().position(|n| n.1 == l).map_or(0, |i| i + 2))
    }

    /// Item `i` of that list was chosen.
    pub fn menu_choose(&mut self, k: usize, i: usize) {
        let l = if i < 2 { Link::None } else { self.names.get(i - 2).map_or(Link::None, |n| n.1) };
        *(if k == 0 { &mut self.v.parent } else { &mut self.v.track }) = l;
    }

    /// Draw tabs 2 and 3 (tab 1 is the dialog's own page). Returns false on tab 1.
    pub fn draw(&self, ui: &UiFile, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ftext: crate::attrs::FText) -> bool {
        if self.tab == 0 {
            return false;
        }
        if let Some(p) = &self.pages[self.tab - 1] {
            blit(px, w, h, p, ox, oy + 20);
        }
        let fill = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), c: [u8; 4]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = c;
                }
            }
        };
        // Set options carry Bryce's own marks: the red "radio on" dot for one-of-several, the red
        // "check on" tick for switches (real Animation tab). REBORN_ATTR_OLDTEXT: black squares.
        let old = reborn_core::envflag::flag("REBORN_ATTR_OLDTEXT");
        let mark = |px: &mut [[u8; 4]], name: &str, on: bool, img: &str| {
            if let (true, Some(r)) = (on, rect(ui, name)) {
                match ui.images.get(img).filter(|_| !old) {
                    Some(i) => blit(px, w, h, i, ox + r.0, oy + r.1),
                    None => {
                        let s = (r.3 - r.1).min(12);
                        fill(px, (r.0 + 3, r.1 + 3, r.0 + s - 3, r.1 + s - 3), [20, 20, 20, 255]);
                    }
                }
            }
        };
        let dot = |px: &mut [[u8; 4]], name: &str, on: bool| mark(px, name, on, "radio on");
        let tick = |px: &mut [[u8; 4]], name: &str, on: bool| mark(px, name, on, "check on");
        if self.tab == 1 {
            for (k, n) in ["link text parent", "link text track"].iter().enumerate() {
                let Some(r) = rect(ui, n) else { continue };
                let s = match &self.editing {
                    Some((e, t)) if *e == k => format!("{}_", t.text()),
                    _ => self.name(k),
                };
                if old {
                    fill(px, r, if matches!(self.editing, Some((e, _)) if e == k) { [255, 255, 255, 255] } else { [240, 240, 240, 255] });
                    text(px, ox + r.0 + 3, oy + r.1 + 2, &s, [0, 0, 0, 255]);
                } else {
                    // White field, bold grey text, "None" without a parent or track (real Linking tab).
                    fill(px, r, [255, 255, 255, 255]);
                    let s = if s.is_empty() { "None".to_string() } else { s };
                    ftext(px, [ox + r.0 + 5, oy + r.1, ox + r.2, oy + r.3], &s, "helvetica bold", 12.0, 0xff646464, 0);
                }
            }
            // Propagation options only matter with a parent, as in Bryce: the "link parent back"
            // panel (Propagate and its four switches) shows once there is one, and "link track
            // back" (Orientation and six axes) once there is a track object (real/link2, targ1).
            // REBORN_ATTR_OLDTEXT: the drawn labels.
            let panel = |px: &mut [[u8; 4]], n: &str| -> bool {
                match (ui.images.get(n).filter(|_| !old), ui.elements.iter().find(|e| e.name == n)) {
                    (Some(i), Some(e)) => {
                        blit(px, w, h, &opaque(i), ox + e.rect.left, oy + e.rect.top);
                        true
                    }
                    _ => false,
                }
            };
            if self.v.parent != Link::None {
                let img = panel(px, "link parent back");
                for (k, n) in PROPS.iter().enumerate().take(if img { 4 } else { 5 }) {
                    if let Some(r) = rect(ui, n).filter(|_| !img) {
                        fill(px, (r.0, r.1, r.0 + 11, r.3), [250, 250, 250, 255]);
                        let label = ["Offset", "Rotation", "Size", "Distance", "Constrain"][k];
                        text(px, ox + r.0 + 14, oy + r.1 + 2, label, [40, 40, 40, 255]);
                    }
                    tick(px, n, self.v.props[k]);
                }
            }
            if self.v.track != Link::None && panel(px, "link track back") {
                for (k, n) in ORIENT.iter().enumerate() {
                    dot(px, n, self.v.orient == k);
                }
            }
            // The position on a path shows only for an object on one (real, no path: nothing there).
            if let Some(r) = rect(ui, "link text pos on path").filter(|_| old || self.v.pos_on_path != 0.0 || matches!(self.editing, Some((2, _)))) {
                let s = match &self.editing {
                    Some((2, t)) => format!("{}_", t.text()),
                    _ => format!("{:.0}%", self.v.pos_on_path),
                };
                fill(px, r, [240, 240, 240, 255]);
                text(px, ox + r.0 + 2, oy + r.1 + 2, &s, [0, 0, 0, 255]);
            }
        } else {
            for (k, n) in TRAJ.iter().enumerate() {
                dot(px, n, self.v.traj == k);
            }
            for (k, n) in SHOW.iter().enumerate() {
                tick(px, n, self.v.show[k]);
            }
            for (k, n) in ALIGN.iter().enumerate() {
                dot(px, n, self.v.align == k);
            }
            for (k, n) in PLAY.iter().enumerate() {
                dot(px, n, self.v.play == k);
            }
            // Twist, Auto Bank and Camera Up are in the dialog's file but never shown: real's
            // Animation tab with Align on has none of them (real/oa3 s4). REBORN_ALIGN_EXTRAS: shown.
            if self.v.align == 1 && reborn_core::envflag::flag("REBORN_ALIGN_EXTRAS") {
                for (k, n) in EXTRA.iter().enumerate() {
                    if let Some(r) = rect(ui, n) {
                        fill(px, (r.0, r.1, r.0 + 11, r.3), [250, 250, 250, 255]);
                        text(px, ox + r.0 + 14, oy + r.1 + 2, ["Twist", "Auto Bank", "Camera Up"][k], [40, 40, 40, 255]);
                    }
                    tick(px, n, self.v.extra[k]);
                }
            }
        }
        true
    }

    fn commit(&mut self) {
        if let Some((k, t)) = self.editing.take() {
            match k {
                0 | 1 => {}
                _ => self.v.pos_on_path = (t.number() as f32).clamp(0.0, 100.0),
            }
        }
    }

    /// A click; true when the tabs used it.
    pub fn press(&mut self, ui: &UiFile, x: i32, y: i32) -> bool {
        let inside = |n: &str| rect(ui, n).is_some_and(|r| x >= r.0 && x < r.2 && y >= r.1 && y < r.3);
        for (k, n) in ["tab 1", "tab 2", "tab 3"].iter().enumerate() {
            if inside(n) {
                self.commit();
                self.tab = k;
                return true;
            }
        }
        if self.tab == 0 {
            return false;
        }
        self.commit();
        if self.tab == 1 {
            for (k, n) in ["link text parent", "link text track", "link text pos on path"].iter().enumerate() {
                if inside(n) {
                    if k < 2 {
                        self.menu = Some(k);
                    } else {
                        self.editing = Some((k, EditBox::new(&format!("{:.0}", self.v.pos_on_path), Rule::Number)));
                    }
                    return true;
                }
            }
            if self.v.parent != Link::None {
                for (k, n) in PROPS.iter().enumerate() {
                    if inside(n) {
                        self.v.props[k] = !self.v.props[k];
                        return true;
                    }
                }
            }
            if self.v.track != Link::None {
                for (k, n) in ORIENT.iter().enumerate() {
                    if inside(n) {
                        self.v.orient = k;
                        return true;
                    }
                }
            }
        } else {
            for (k, n) in TRAJ.iter().enumerate() {
                if inside(n) {
                    self.v.traj = k;
                    return true;
                }
            }
            for (k, n) in SHOW.iter().enumerate() {
                if inside(n) {
                    self.v.show[k] = !self.v.show[k];
                    return true;
                }
            }
            for (k, n) in ALIGN.iter().enumerate() {
                if inside(n) {
                    self.v.align = k;
                    return true;
                }
            }
            for (k, n) in PLAY.iter().enumerate() {
                if inside(n) {
                    self.v.play = k;
                    return true;
                }
            }
            if self.v.align == 1 && reborn_core::envflag::flag("REBORN_ALIGN_EXTRAS") {
                for (k, n) in EXTRA.iter().enumerate() {
                    if inside(n) {
                        self.v.extra[k] = !self.v.extra[k];
                        return true;
                    }
                }
            }
        }
        true
    }

    /// Typing into a text field on these tabs; true when used.
    pub fn key(&mut self, key: DlgKey) -> bool {
        let Some((_, b)) = &mut self.editing else { return false };
        match key {
            DlgKey::Enter => self.commit(),
            DlgKey::Tab => {}
            DlgKey::Edit(k) => {
                b.key(k);
            }
        }
        true
    }

    /// Scripts: set a value by element name ("link text parent", "anim check repeat", ...).
    pub fn set(&mut self, name: &str, val: &str) {
        match name {
            "link text parent" | "link text track" => {
                let i = self.names.iter().position(|n| n.0.eq_ignore_ascii_case(val.trim())).map_or(0, |i| i + 2);
                self.menu_choose((name == "link text track") as usize, i);
            }
            "link text pos on path" => self.v.pos_on_path = val.parse().unwrap_or(0.0),
            n => {
                if let Some(k) = ORIENT.iter().position(|p| *p == n) {
                    self.v.orient = k;
                } else if let Some(k) = PROPS.iter().position(|p| *p == n) {
                    self.v.props[k] = val != "0";
                } else if let Some(k) = TRAJ.iter().position(|p| *p == n) {
                    self.v.traj = k;
                } else if let Some(k) = SHOW.iter().position(|p| *p == n) {
                    self.v.show[k] = val != "0";
                } else if let Some(k) = ALIGN.iter().position(|p| *p == n) {
                    self.v.align = k;
                } else if let Some(k) = PLAY.iter().position(|p| *p == n) {
                    self.v.play = k;
                } else if let Some(k) = EXTRA.iter().position(|p| *p == n) {
                    self.v.extra[k] = val != "0";
                }
            }
        }
    }
}

/// Playback mode applied to a time within a key span [a, b]: one-shot clamps, repeat and
/// circular wrap, pendulum bounces.
pub fn play_time(mode: usize, t: f64, a: f64, b: f64) -> f64 {
    let len = (b - a).max(1e-9);
    if t <= b || mode == 0 {
        return t.clamp(a, b);
    }
    let u = (t - a) / len;
    match mode {
        2 => {
            let k = u.floor() as i64;
            let f = u - k as f64;
            a + if k % 2 == 0 { f } else { 1.0 - f } * len
        }
        _ => a + u.fract() * len,
    }
}

#[cfg(test)]
mod tests {
    use super::play_time;
    #[test]
    fn playback_modes() {
        assert_eq!(play_time(0, 5.0, 0.0, 2.0), 2.0);
        assert!((play_time(1, 2.5, 0.0, 2.0) - 0.5).abs() < 1e-9);
        assert!((play_time(2, 2.5, 0.0, 2.0) - 1.5).abs() < 1e-9);
    }
}
