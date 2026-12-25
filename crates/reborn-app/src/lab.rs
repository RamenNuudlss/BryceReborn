//! The Advanced Motion Lab's rows, ruler, keys and velocity curve, after Bryce 3D.exe's own lab
//! (set up at 0x457850, its controls' presses at 0x458cf0, its keys at 0x458800). The screen's
//! art, buttons and preview are `timeroom`'s. Checked on real/la1..la9 and real/lc1..lc9.
//!
//! What is changed here goes into the scene file's own tracks (`reborn_core::tracks`) at once, so
//! it plays, saves and undoes as everything else does.
//!
//! REBORN_TR_ROWS_OLD: the look and presses from before (measured from pictures alone).
use super::*;
use reborn_core::tracks::{self, Pt, Track};
use reborn_core::ui::{blit, UiFile};
use std::collections::HashSet;

/// The rows' place in the lab: left end of the bars' colour, its width, a row's height, how many
/// fit ("marker container" in "timeline area").
const X0: i32 = 123;
const SPAN: i32 = 463;
const TOP: i32 = 292;
const ROW: i32 = 20;
const FIT: usize = 8;
/// The ruler: its left and top, its width.
const RULER: (i32, i32, i32) = (114, 272, 485);
/// The curve's window and the view it opens with (0x464a77: 0.98 about the middle).
const CURVE: (i32, i32, i32, i32) = (26, 88, 252, 142);
const WHOLE: View = View { s: 0.98, x: 0.5, y: 0.5 };
/// The scale control's arrow runs over this many pixels.
const SCALE: i32 = 33;
const MAX_LIVE: std::time::Duration = std::time::Duration::from_millis(150);

pub fn off() -> bool {
    reborn_core::envflag::flag("REBORN_TR_ROWS_OLD") || reborn_core::envflag::flag("REBORN_TR_OLD")
}

/// How much of the curve is seen: the zoom and what is in the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    s: f64,
    x: f64,
    y: f64,
}

impl View {
    fn px(&self, x: f64, y: f64) -> (f32, f32) {
        ((((x - self.x) * self.s + 0.5) * CURVE.2 as f64) as f32, (((1.0 - y - self.y) * self.s + 0.5) * CURVE.3 as f64) as f32)
    }

    /// The curve's place under a pixel of the window.
    fn at(&self, x: i32, y: i32) -> (f64, f64) {
        (((x as f64 / CURVE.2 as f64 - 0.5) / self.s + self.x).clamp(0.0, 1.0), (1.0 - ((y as f64 / CURVE.3 as f64 - 0.5) / self.s + self.y)).clamp(0.0, 1.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Object(usize),
    Light(usize),
    Path(usize),
    Group(u32),
    Camera,
    Sky,
    Sun,
    /// A material or texture, listed under what it is on.
    Part,
}

/// Something with a row, what it has and what hangs on it.
#[derive(Clone, Debug)]
pub struct Node {
    id: u64,
    what: What,
    name: String,
    colour: usize,
    sel: bool,
    shown: Option<bool>,
    props: Vec<tracks::Prop>,
    parts: Vec<Node>,
    kids: Vec<Node>,
}

impl Node {
    fn tracks<'a>(&'a self, out: &mut Vec<&'a tracks::Prop>) {
        out.extend(self.props.iter());
        self.parts.iter().for_each(|p| p.tracks(out));
    }

    fn all<'a>(&'a self, out: &mut Vec<&'a Node>) {
        out.push(self);
        self.kids.iter().for_each(|k| k.all(out));
    }

    fn find(&self, id: u64) -> Option<&Node> {
        if self.id == id {
            return Some(self);
        }
        self.parts.iter().chain(&self.kids).find_map(|n| n.find(id))
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    id: u64,
    what: What,
    name: String,
    indent: i32,
    colour: usize,
    sel: bool,
    shown: Option<bool>,
    /// The arrow, when things hang on it: whether they are listed.
    arrow: Option<bool>,
    /// A property's row.
    prop: Option<tracks::Prop>,
    span: Option<(f64, f64)>,
}

/// The selected track.
#[derive(Clone, Debug)]
pub struct Picked {
    pub block: u32,
    pub name: &'static str,
    pub owner: String,
    pub track: Track,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Knob {
    Now,
    Low,
    High,
}

enum Drag {
    /// The ruler moved by hand.
    Pan { x: i32 },
    Knob { which: Knob, x: i32, from: f64 },
    Scale { x: i32, from: i32 },
    /// The scroll bar's knob: where it was pressed, its place then and when it last moved the list.
    Scroll { y: i32, from: i32, moved: Option<std::time::Instant> },
    /// A scroll arrow held.
    Roll { down: bool, last: std::time::Instant },
    /// The scroll bar's trough held.
    Trough { left: f64 },
    /// Keys: where they were pressed, the tracks as they were, the pressed key and what is done.
    Keys { x: i32, was: Vec<(u32, Track)>, at: (u32, usize), copy: bool, stretch: bool, moved: bool },
    /// A frame round keys.
    Band { from: (i32, i32), to: (i32, i32) },
    Point { k: usize, grab: (i32, i32), moved: bool },
    Zoom { from: (i32, i32), to: (i32, i32) },
    CurvePan { at: (i32, i32), view: View },
    /// Previous or next key again and again.
    Step { on: bool, last: std::time::Instant },
    /// The presets go by.
    Presets { last: std::time::Instant },
    /// The arrow that leaves the lab, and whether the pointer is on it.
    Ok(bool),
}

pub struct Lab {
    pub spp: f64,
    place: i32,
    scroll: i32,
    top: usize,
    /// The scroll bar's knob left where it was dragged.
    slid: Option<i32>,
    sel_only: bool,
    /// What the eyes have shut.
    pub gone: Vec<What>,
    /// The camera's "not drawn" bit comes back when the lab is left.
    pub unseen: bool,
    /// What was selected when the list was last made from the selection.
    chosen: Option<Vec<u64>>,
    animated: bool,
    hierarchy: bool,
    snap: bool,
    live: bool,
    shift: usize,
    handles: bool,
    open: HashSet<u64>,
    kids: HashSet<u64>,
    nodes: Vec<Node>,
    rows: Vec<Row>,
    pub picked: Option<Picked>,
    keys: Vec<(u32, usize)>,
    view: View,
    views: Vec<View>,
    drag: Option<Drag>,
    presets: Vec<Vec<Pt>>,
    first: usize,
    /// Presets of Bryce's own.
    own: usize,
    items: Vec<tracks::Item>,
    items_of: (usize, usize),
    cleared: HashSet<u32>,
    /// Tracks as they are being dragged.
    draft: Vec<(u32, Track)>,
    slow: bool,
    clock: Option<f64>,
    dots: [Option<timeroom::Kept>; 8],
    /// Rows the popup menu is for.
    menu: u64,
    pub range: (f64, f64),
    pub time_dots: [usize; 7],
    pub dur: f64,
}

/// How far the scroll knob goes (0x46aa7f): its picture ends in four empty rows.
fn knob_room(ui: &UiFile) -> i32 {
    (111 - ui.images.get("scroll knob").map_or(0, |i| i.h as i32) + 4).max(1)
}

impl Lab {
    pub fn new(bryce: &std::path::Path, dur: f64) -> Lab {
        let dir = bryce.join("Presets");
        // The user's own file holds an empty list until a preset is added; Bryce's seven are in
        // the "Def" one. The straight line comes first (no curve).
        let read = |n: &str| std::fs::read(dir.join(n)).map(tracks::presets).unwrap_or_default();
        let mut presets = vec![Vec::new()];
        presets.extend(read("Def Accel Engine.tme"));
        let own = presets.len();
        presets.extend(read("Accel Engine.tme"));
        presets.push(Vec::new());
        Lab {
            spp: 0.01,
            place: 15,
            scroll: 0,
            top: 0,
            slid: None,
            sel_only: true,
            gone: Vec::new(),
            unseen: false,
            chosen: None,
            animated: true,
            hierarchy: true,
            snap: true,
            live: true,
            shift: 0,
            handles: false,
            open: HashSet::new(),
            kids: HashSet::new(),
            nodes: Vec::new(),
            rows: Vec::new(),
            picked: None,
            keys: Vec::new(),
            view: WHOLE,
            views: Vec::new(),
            drag: None,
            presets,
            first: 0,
            own,
            items: Vec::new(),
            items_of: (0, 0),
            cleared: HashSet::new(),
            draft: Vec::new(),
            slow: false,
            clock: None,
            dots: Default::default(),
            menu: 0,
            range: (0.0, dur),
            time_dots: [0; 7],
            dur,
        }
    }

    fn track_of(&self, block: u32) -> Option<&Track> {
        self.draft.iter().find(|d| d.0 == block).map(|d| &d.1)
    }

    /// Where time `t` is on the rows and, 9 px to the right of a knob's left, on the ruler.
    fn x_of(&self, t: f64) -> i32 {
        X0 + (t / self.spp + 0.5) as i32 - self.scroll
    }

    /// Move the ruler so that a knob at `t` is on it (0x45cff0).
    fn reveal(&mut self, t: f64) {
        let left = (t / self.spp + 0.5) as i32;
        if left - self.scroll + 21 > RULER.2 {
            self.scroll = left + 21 - RULER.2;
        } else if left - self.scroll < 0 {
            self.scroll = left;
        }
    }

    fn knob(&self, k: Knob, now: f64) -> (f64, i32, i32) {
        match k {
            Knob::Now => (now, 21, RULER.1),
            // In the knob's own row (real/lc1 s1 to the pixel). REBORN_LAB_KNOBTHIRD: one lower.
            Knob::Low => (self.range.0, 19, RULER.1 + reborn_core::envflag::flag("REBORN_LAB_KNOBTHIRD") as i32),
            Knob::High => (self.range.1, 19, RULER.1 + reborn_core::envflag::flag("REBORN_LAB_KNOBTHIRD") as i32),
        }
    }

    /// A knob's left edge, when all of it is on the ruler.
    fn knob_x(&self, k: Knob, now: f64) -> Option<i32> {
        let (t, w, _) = self.knob(k, now);
        let x = (t / self.spp + 0.5) as i32 - self.scroll;
        (x >= 0 && x + w <= RULER.2).then_some(RULER.0 + x)
    }

    /// The rows from the things: 0x46c2f0 and 0x46b850.
    fn list(&mut self) {
        let mut out = Vec::new();
        let nodes = std::mem::take(&mut self.nodes);
        // With something selected and Show Selected on, only that.
        fn chosen(n: &Node, out: &mut Vec<u64>) {
            if n.sel {
                out.push(n.id);
            }
            n.kids.iter().for_each(|k| chosen(k, out));
        }
        fn pick<'a>(n: &'a Node, ids: &[u64], out: &mut Vec<&'a Node>) {
            if ids.contains(&n.id) {
                out.push(n);
            } else {
                n.kids.iter().for_each(|k| pick(k, ids, out));
            }
        }
        let (view, things): (Vec<&Node>, Vec<&Node>) = nodes.iter().partition(|n| matches!(n.what, What::Sky | What::Sun));
        let mut picks = Vec::new();
        if self.sel_only {
            // The selection it was opened with: a name let go with Ctrl keeps its row
            // (real/lc9 s9).
            let ids = self.chosen.get_or_insert_with(|| {
                let mut v = Vec::new();
                things.iter().for_each(|n| chosen(n, &mut v));
                v
            });
            things.iter().for_each(|n| pick(n, ids, &mut picks));
        }
        let only = !picks.is_empty();
        if only {
            picks.iter().for_each(|n| self.walk(n, 0, true, &mut out));
        } else if self.hierarchy {
            things.iter().for_each(|n| self.walk(n, 0, false, &mut out));
        } else {
            let mut all = Vec::new();
            things.iter().for_each(|n| n.all(&mut all));
            // In the file's order, not each after what it hangs on.
            all.sort_by_key(|n| (n.what == What::Camera, n.id));
            all.iter().for_each(|n| self.walk(n, 0, false, &mut out));
        }
        view.iter().for_each(|n| self.walk(n, 0, false, &mut out));
        self.nodes = nodes;
        self.rows = out;
        self.top = self.top.min(self.rows.len().saturating_sub(FIT));
        self.slid = None;
        // What is selected may be gone.
        let blocks: HashSet<u32> = self.items.iter().flat_map(|i| i.props.iter().map(|p| p.block)).collect();
        self.keys.retain(|k| blocks.contains(&k.0));
        if self.picked.as_ref().is_some_and(|p| !blocks.contains(&p.block)) {
            self.unpick();
        }
    }

    pub fn draft_view(&self) -> bool {
        matches!(self.drag, Some(Drag::Knob { which: Knob::Now, .. } | Drag::Point { moved: true, .. } | Drag::Keys { .. }))
    }

    fn unpick(&mut self) {
        self.picked = None;
        self.view = WHOLE;
        self.views.clear();
    }

    fn walk(&self, n: &Node, indent: i32, only: bool, out: &mut Vec<Row>) {
        let mut all = Vec::new();
        n.tracks(&mut all);
        // A property without its keys is gone from the list (real/lg9 s15).
        let gone = |p: &tracks::Prop| self.cleared.contains(&p.block) && p.times.len() < 2;
        all.retain(|p| !gone(p));
        let kids: Vec<&Node> = n.kids.iter().filter(|k| !only || self.chosen.as_ref().is_some_and(|c| c.contains(&k.id))).collect();
        let nested = self.hierarchy && !kids.is_empty();
        if self.animated && (all.is_empty() || self.cleared.contains(&(n.id as u32)) && all.iter().all(|p| p.times.len() < 2)) {
            if nested {
                kids.iter().for_each(|k| self.walk(k, indent, only, out));
            }
            return;
        }
        // From the first key to the last of all it has, its material's too (real/lc1 s3).
        let times: Vec<f64> = all.iter().flat_map(|p| p.times.iter().copied()).collect();
        let span = times.iter().copied().reduce(f64::min).zip(times.iter().copied().reduce(f64::max));
        let listed = self.kids.contains(&n.id);
        out.push(Row { id: n.id, what: n.what, name: n.name.clone(), indent, colour: n.colour, sel: n.sel, shown: n.shown, arrow: nested.then_some(listed), prop: None, span });
        if self.open.contains(&n.id) {
            // The camera's have its red and a light's its yellow (real/lh5 s8), an object's are green
            // whatever it hangs on (real/lf8 s3, lc4 s5). REBORN_LAB_CAMGREEN: green too, as before.
            let camera = matches!(n.what, What::Camera | What::Light(_)) && !reborn_core::envflag::flag("REBORN_LAB_CAMGREEN");
            for p in n.props.iter().filter(|p| !gone(p)) {
                let p = tracks::Prop { times: self.track_of(p.block).map_or_else(|| p.times.clone(), |t| t.times()), ..p.clone() };
                let span = p.times.iter().copied().reduce(f64::min).zip(p.times.iter().copied().reduce(f64::max));
                out.push(Row { id: n.id, what: n.what, name: p.name.into(), indent: indent + 5, colour: if camera { n.colour } else { 1 }, sel: false, shown: None, arrow: None, prop: Some(p), span });
            }
            n.parts.iter().for_each(|p| self.walk(p, indent + 5, false, out));
        }
        if nested && listed {
            kids.iter().for_each(|k| self.walk(k, indent + 5, only, out));
        }
    }

    fn find(&self, id: u64) -> Option<&Node> {
        self.nodes.iter().find_map(|n| n.find(id))
    }

    /// Everything the lab shows of itself, over its background.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, ui: &UiFile, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, now: f64, fps: f64, frames: bool, menu: bool, ftext: crate::attrs::FText) {
        const COLOURS: [&str; 7] = ["turquoise", "green", "yellow", "orange", "red", "purple", "blue"];
        const WHITE: [u8; 4] = [255, 255, 255, 255];
        let fill = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), c: [u8; 4]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    let d = &mut px[y as usize * w + x as usize];
                    let a = c[3] as u32;
                    for k in 0..3 {
                        d[k] = ((d[k] as u32 * (255 - a) + c[k] as u32 * a) / 255) as u8;
                    }
                }
            }
        };
        let img = |px: &mut [[u8; 4]], n: &str, x: i32, y: i32| {
            if let Some(i) = ui.images.get(n) {
                blit(px, w, h, i, ox + x, oy + y);
            }
        };
        let places = places(ui);
        let rect = |name: &str| places.get(name).copied().unwrap_or_default();
        let style = |n: &str| ui.styles.get(n).map(|st| (st.font.clone(), st.size, st.argb));
        let small = style("timescale font");
        // The ruler: a tick every 10 px from the marks' left, 6, 2, 4, 2 high, a time over each high
        // one, whatever that comes to (real/la5 s16: 5.0, 10.5, 16.1).
        for j in 0..=46 {
            let x = X0 + 1 + 10 * j;
            let tall = [6, 2, 4, 2][j as usize % 4];
            fill(px, (x, TOP - tall, x + 1, TOP), WHITE);
            if j % 4 == 0 {
                if let Some((font, size, argb)) = &small {
                    ftext(px, [ox + x - 7, oy + RULER.1, ox + x + 21, (oy + RULER.1) * 16], &format!("{:.1}", (self.scroll + 10 * j) as f64 * self.spp), font, *size, *argb, BASE);
                }
            }
        }
        // The rows.
        let (big, prop_font) = (style("big bar font"), style("small bar font"));
        for (r, row) in self.rows.iter().skip(self.top).take(FIT).enumerate() {
            let y = TOP + r as i32 * ROW;
            if let Some(on) = row.shown {
                img(px, if on { "show" } else { "hide" }, 4, y + 4);
            }
            if let Some(open) = row.arrow {
                img(px, if open { "bar label arrow open" } else { "bar label arrow closed" }, 22 + row.indent, y + 4);
            }
            let (font, argb, dy) = match &row.prop {
                None => (&big, if row.sel { 0xffff_0000 } else { 0xffff_ffff }, 56),
                Some(p) => (&prop_font, if self.picked.as_ref().is_some_and(|k| k.block == p.block) { 0xffff_ff00 } else if p.times.len() == 1 { 0xff48_4848 } else { 0xffff_ffff }, 56),
            };
            if let Some((font, size, _)) = font {
                ftext(px, [ox + 37 + row.indent, oy + y, ox + 114, (oy + y) * 16 + dy], &row.name, font, *size, argb, BASE);
            }
            img(px, "bar empty", 115, y);
            let colour = COLOURS[(row.colour + self.shift) % 7];
            let hidden = matches!(self.drag, Some(Drag::Scale { .. }));
            if let (Some((f, l)), Some(b)) = (row.span, ui.images.get(format!("bar {colour}").as_str())) {
                // 0x46b47f: from half a pixel to two and a half past the last key.
                let x = |t: f64, by: f64| X0 + (t / self.spp + by) as i32 - self.scroll;
                for xx in x(f, 0.5).max(X0)..x(l, 2.5).min(X0 + SPAN) {
                    blit(px, w, h, b, ox + xx, oy + y + 4);
                }
            }
            if let Some(p) = row.prop.as_ref().filter(|_| !hidden) {
                for (k, t) in p.times.iter().enumerate() {
                    let x = self.x_of(*t);
                    if x >= X0 && x + 2 <= X0 + SPAN {
                        let hi = if self.keys.contains(&(p.block, k)) { " hilite" } else { "" };
                        img(px, &format!("timemarker {colour}{hi}"), x, y + 4);
                    }
                }
            }
        }
        if self.rows.len() > FIT {
            for (n, e) in [("scroll bar top", "scroll top"), ("scroll bar middle", "scroll middle"), ("scroll bar bottom", "scroll bottom"), ("scroll up", "scroll up"), ("scroll down", "scroll down")] {
                let r = rect(e);
                img(px, n, r.0, r.1);
            }
            let k = rect("scroll knob");
            img(px, "scroll knob", k.0, k.1 + self.knob_y(ui));
        }
        // The knobs, the working range's under the current time's, and its line down the rows.
        for (k, n) in [(Knob::Low, "timescale arrow left"), (Knob::High, "timescale arrow right"), (Knob::Now, "timescale selection arrow")] {
            if let Some(x) = self.knob_x(k, now) {
                let held = matches!(self.drag, Some(Drag::Knob { which, .. }) if which == k);
                // Drawn at half strength while it is not held, all three (real/la8 s1, lc1 s1, lc8
                // s7, lh5 s2 against pictures without it: 128 of 256 fits every pixel).
                // REBORN_LAB_KNOBTHIRD: two thirds, as before.
                let i = ui.images.get(&if !held { n.to_string() } else if k == Knob::Now { format!("{n} hl") } else { format!("{n} hilite") });
                if let Some(i) = i {
                    reborn_core::ui::blit_alpha(px, w, h, i, ox + x, oy + self.knob(k, now).2, if held { 256 } else if reborn_core::envflag::flag("REBORN_LAB_KNOBTHIRD") { 171 } else { 128 });
                }
                if k == Knob::Now {
                    fill(px, (x + 9, TOP, x + 11, TOP + 153), [255, 255, 255, 76]);
                }
            }
        }
        let okr = rect("ok");
        img(px, if matches!(self.drag, Some(Drag::Ok(true))) { "ok hilite" } else { "ok prelite" }, okr.0, okr.1);
        let si = rect("scale indicator");
        let hot = matches!(self.drag, Some(Drag::Scale { .. }));
        // Both lit while it is held (real/la5 s13, lc6 s7), dark again after (s17, s11).
        img(px, if hot { "scale indicator hilite" } else { "scale indicator" }, si.0, si.1);
        if menu {
            let r = rect("render selection");
            img(px, "render selection hilite", r.0, r.1);
        }
        img(px, if hot { "scale indicator arrow hilite" } else { "scale indicator arrow" }, si.0 + self.place, si.1 + 11);
        // Presets (0x462ea0): curves at 0.1 of each segment, their points as single pixels, a
        // point nearer than 0.15 to the last one's start left out.
        for k in 0..8 {
            let r = rect(&format!("velocity preset{k}"));
            let mut p = Pane::new(28, 20);
            if let Some(c) = self.presets.get((self.first + k) % self.presets.len().max(1)).filter(|_| k < self.presets.len()) {
                // The empty one at the end keeps the strip's own picture (real/lc4 s13).
                if (self.first + k) % self.presets.len() >= self.own && c.is_empty() {
                    continue;
                }
                let dot = if (self.first + k) % self.presets.len() < self.own { [0, 255, 242, 255] } else { POINT };
                if c.len() < 2 {
                    p.line((0.0, 20.0), (28.0, 0.0), CURVE_LINE, 0);
                    p.dot(1, 18, dot);
                    p.dot(26, 1, dot);
                } else {
                    let at = |q: (f64, f64)| ((q.0 * 28.0).clamp(1.0, 26.0) as f32, ((1.0 - q.1) * 20.0).clamp(1.0, 18.0) as f32);
                    let mut from = at((c[0].x, c[0].y));
                    let mut last = 0;
                    // Each point goes over the segment that leaves it (0x4633c8), so none is dimmed
                    // by the next line; the first one's column is not rounded (0x463215).
                    let mut point = (from.0 as i32, (from.1 + 0.5) as i32);
                    for j in 0..c.len() - 1 {
                        if (c[j + 1].x - c[last].x).hypot(c[j + 1].y - c[last].y) < 0.15 {
                            continue;
                        }
                        last = j;
                        let b = tracks::segment(c, j);
                        for u in 1..=10 {
                            let to = at(bezier(&b, u as f64 / 10.0));
                            p.line(from, to, CURVE_LINE, 0);
                            from = to;
                        }
                        p.dot(point.0, point.1, dot);
                        point = ((from.0 + 0.5) as i32, (from.1 + 0.5) as i32);
                    }
                    p.dot(point.0, point.1, dot);
                }
            }
            p.show(px, w, h, ox + r.0, oy + r.1);
        }
        self.draw_curve(now).show(px, w, h, ox + CURVE.0, oy + CURVE.1);
        // The scales about the curve: the length across the top and up the side, whatever part of
        // the curve is seen (real/la8 s12).
        // From its first key to its last (real/lc4 s13: 5.04 s make 3.4 and 1.3 of the marks).
        let len = self.picked.as_ref().map_or(0.0, |p| p.track.keys.last().map_or(0.0, |k| k.0) - p.track.keys.first().map_or(0.0, |k| k.0));
        let cs = style("curve scale font");
        for k in 0..=24 {
            let x = CURVE.0 + 2 + (k as f64 * 248.0 / 24.0).round() as i32;
            fill(px, (x, CURVE.1 - [5, 2, 4, 2][k % 4], x + 1, CURVE.1), WHITE);
            if let (0, Some((font, size, argb))) = (k % 4, &cs) {
                ftext(px, [ox + CURVE.0 - 4 + (k as f64 * 10.3).round() as i32, oy + 75, ox + CURVE.0 + 12 + (k as f64 * 10.3).round() as i32, (oy + 75) * 16], &format!("{:.1}", len * (k / 4) as f64 / 6.0), font, *size, *argb, BASE);
            }
        }
        for k in 0..=16 {
            let y = CURVE.1 + 1 + (k as f64 * 139.0 / 16.0).round() as i32;
            fill(px, (278, y, 278 + [5, 2, 4, 2][k % 4], y + 1), WHITE);
            if let (0, Some((font, size, argb))) = (k % 4, &cs) {
                ftext(px, [ox + 284, oy + y - 3, ox + 308, (oy + 86) * 16 + k as i32 * 139], &format!("{:.1}", len * (4 - k / 4) as f64 / 4.0), font, *size, *argb, BASE);
            }
        }
        for (k, on) in self.time_dots.iter().enumerate().filter(|d| *d.1 > 0) {
            let r = rect(&format!("time dot {k}"));
            img(px, if *on == 2 { "memory dot selected" } else { "memory dot full" }, r.0, r.1);
        }
        for (k, _) in self.dots.iter().enumerate().filter(|d| d.1.is_some()) {
            let r = rect(&format!("memory dot {k}"));
            img(px, "memory dot hilite", r.0, r.1);
        }
        if let Some((font, size, argb)) = &small {
            let t = self.clock.unwrap_or(now).max(0.0);
            let s = if frames { format!("{}", (t * fps + 1e-6) as u64) } else { timecode(t, fps as f32) };
            let r = rect("smpte");
            ftext(px, [ox + r.0, oy + r.1, ox + r.2, (oy + r.1) * 16 + 8], &s, font, *size, *argb, BASE);
            if let Some(p) = &self.picked {
                for (e, s) in [("curtimelinetext", p.name), ("curobjecttext", p.owner.as_str())] {
                    let r = rect(e);
                    ftext(px, [ox + r.0, oy + r.1, ox + r.2, (oy + r.1) * 16 + 8], s, font, *size, *argb, BASE);
                }
            }
        }
        if let Some(Drag::Band { from, to }) = self.drag {
            let (x0, x1, y0, y1) = (from.0.min(to.0), from.0.max(to.0), from.1.min(to.1), from.1.max(to.1));
            for r in [(x0, y0, x1 + 1, y0 + 1), (x0, y1, x1 + 1, y1 + 1), (x0, y0, x0 + 1, y1 + 1), (x1, y0, x1 + 1, y1 + 1)] {
                fill(px, r, WHITE);
            }
        }
    }

    /// The scroll knob's place in its trough (0x46aa5e); one let go half a second or more after it
    /// last moved the list stays where it is (0x45de50; real/ld5 s15, s17).
    fn knob_y(&self, ui: &UiFile) -> i32 {
        let most = self.rows.len().saturating_sub(FIT).max(1);
        self.slid.unwrap_or(knob_room(ui) * self.top as i32 / most as i32)
    }

    /// The trough pressed: `d` rows toward the pointer, whole pages first (0x45dcd0). What is left.
    fn page(&mut self, d: f64) -> f64 {
        let pages = d / FIT as f64;
        let (by, left) = if pages.abs() > 1.0 { (pages.signum() * FIT as f64, d - pages.signum() * FIT as f64) } else { (d.trunc(), 0.0) };
        if by != 0.0 {
            let most = self.rows.len().saturating_sub(FIT) as i32;
            self.top = (self.top as i32 + by as i32).clamp(0, most) as usize;
            self.slid = None;
        }
        left
    }

    /// The curve's window (0x463490 and, for a track without one, 0x4640a0).
    fn draw_curve(&self, now: f64) -> Pane {
        let mut p = Pane::new(CURVE.2, CURVE.3);
        let Some(k) = self.picked.as_ref().filter(|k| k.track.keys.len() > 1) else { return p };
        let times = k.track.times();
        let (t0, t1) = (times[0], times[times.len() - 1]);
        let len = (t1 - t0).max(1e-9);
        let at = |x: f64, y: f64| self.view.px(x, y);
        for t in &times {
            let y = at(0.0, (t - t0) / len).1.trunc();
            // Once for each key (0x4636b2..0x463742), so that two on one row are darker (real/la8 s5).
            p.line((0.0, y), (252.0, y), [95, 95, 95, 255], 4);
        }
        let frac = (now - t0) / len;
        let shown = match &k.track.curve {
            None => {
                p.line((0.0, CURVE.3 as f32), (CURVE.2 as f32, 0.0), CURVE_LINE, 0);
                (now.clamp(t0, t1) - t0) / len
            }
            Some(c) => {
                if self.handles {
                    for j in (0..c.len() - 1).filter(|&j| c[j].f & 2 != 0) {
                        let b = tracks::segment(c, j).map(|q| at(q.0, q.1));
                        p.line(b[0], b[1], [0, 0x77, 0x66, 255], 0);
                        p.line(b[1], b[2], [0x77, 0x66, 0, 255], 0);
                        p.line(b[2], b[3], [0, 0x77, 0x66, 255], 0);
                    }
                }
                p.curve(c, 0.04, at, CURVE_LINE);
                for q in c {
                    let (x, y) = at(q.x, q.y);
                    let (x, y) = (x as i32, y as i32);
                    p.plain((x - 1, y - 1), (x + 1, y - 1), POINT);
                    p.plain((x - 1, y + 1), (x + 1, y + 1), POINT);
                    p.plain((x - 1, y - 1), (x - 1, y + 1), POINT);
                    p.plain((x + 1, y - 1), (x + 1, y + 1), POINT);
                }
                tracks::eval(&k.track.curve, frac.clamp(0.0, 1.0))
            }
        };
        // The current time: lines from the edges to its place and a small arrow on each edge.
        let (w, h) = (CURVE.2, CURVE.3);
        let (x, y) = at(frac, shown);
        let (x, y) = (x as i32, y as i32);
        const NOW: [u8; 4] = [0x7d, 0x6e, 0x9e, 255];
        const EDGE: [u8; 4] = [0, 0xd0, 0xa9, 255];
        p.plain((0, y), (x - 1, y), NOW);
        p.plain((x + 1, y), (w, y), NOW);
        p.plain((x, y + 1), (x, h), NOW);
        p.plain((x, 0), (x, y - 1), NOW);
        p.plain((x, 1), (x, 2), EDGE);
        p.plain((x - 1, 2), (x + 1, 2), EDGE);
        p.plain((x - 2, 3), (x + 2, 3), EDGE);
        p.plain((w - 2, y), (w - 3, y), EDGE);
        p.plain((w - 3, y - 1), (w - 3, y + 1), EDGE);
        p.plain((w - 4, y - 2), (w - 4, y + 2), EDGE);
        if let Some(Drag::Zoom { from, to }) = self.drag {
            if from != to {
                let (hw, hh) = zoom_half(from, to);
                let (l, r, t, b) = (from.0 - hw, from.0 + hw, from.1 - hh, from.1 + hh);
                for (a, b) in [((l, t), (r, t)), ((r, t), (r, b)), ((l, b), (r, b)), ((l, t), (l, b))] {
                    p.plain(a, b, [255; 4]);
                }
            }
        }
        p
    }

    /// The curve point under a place in the window (4 px about it).
    fn point_at(&self, x: i32, y: i32) -> Option<usize> {
        let c = self.picked.as_ref()?.track.curve.as_ref()?;
        c.iter().position(|q| {
            let p = self.view.px(q.x, q.y);
            (p.0 as i32 - x).abs() <= 4 && (p.1 as i32 - y).abs() <= 4
        })
    }

    /// Whether the curve itself is there (0x466340: 0.03 of the window at the opening's scale).
    fn on_curve(&self, x: i32, y: i32) -> bool {
        let Some(p) = &self.picked else { return false };
        let at = self.view.at(x, y);
        let near = 0.03 / self.view.s;
        let c = p.track.curve.clone().unwrap_or_else(straight);
        (0..c.len() - 1).any(|k| {
            let b = tracks::segment(&c, k);
            (0..=25).any(|j| {
                let q = bezier(&b, j as f64 / 25.0);
                (q.0 - at.0).abs() < near && (q.1 - at.1).abs() < near
            })
        })
    }

    fn row_at(&self, y: i32) -> Option<&Row> {
        (y >= TOP).then(|| self.rows.get(self.top + ((y - TOP) / ROW) as usize).filter(|_| y < TOP + ROW * FIT as i32)).flatten()
    }

    fn key_at(&self, x: i32, y: i32) -> Option<(u32, usize)> {
        let p = self.row_at(y)?.prop.as_ref()?;
        // The marker's own two pixels (real/lc6 s17: a press one to its left did not take it).
        p.times.iter().enumerate().filter(|(_, t)| (self.x_of(**t)..self.x_of(**t) + 2).contains(&x)).min_by_key(|(_, t)| (self.x_of(**t) - x).abs()).map(|(k, _)| (p.block, k))
    }
}

/// Every element's place in the lab, those within others too.
fn places(ui: &UiFile) -> std::collections::HashMap<String, (i32, i32, i32, i32)> {
    // The presets, dots and others the lab makes itself are not in the tree; theirs are the lab's own.
    let r = |r: &reborn_core::ui::Rect| (r.left, r.top, r.right, r.bottom);
    let mut all: std::collections::HashMap<_, _> = ui.elements.iter().map(|e| (e.name.clone(), r(&e.rect))).collect();
    all.extend(ui.tree(timeroom::W, timeroom::H).iter().map(|p| (ui.elements[p.elem].name.clone(), r(&p.rect))));
    if let Some(b) = all.get("time room background bottom").copied() {
        for n in (0..7).map(|k| format!("time dot {k}")).chain(["ok".to_string()]) {
            all.entry(n).and_modify(|d| {
                if d.1 < b.1 {
                    *d = (d.0 + b.0, d.1 + b.1, d.2 + b.0, d.3 + b.1);
                }
            });
        }
    }
    if let Some(b) = all.get("scroll bar").copied() {
        for n in ["scroll top", "scroll middle", "scroll bottom", "scroll up", "scroll down", "scroll knob"] {
            all.entry(n.to_string()).and_modify(|d| {
                if d.0 < b.0 {
                    *d = (d.0 + b.0, d.1 + b.1, d.2 + b.0, d.3 + b.1);
                }
            });
        }
    }
    all
}

/// `ftext`: by the top of the ink.
pub const BASE: u32 = 0x2000_0000;

/// The curves' line, read by the original from the third pixel of a colour strip (0x458006); worked
/// out here from real/la8 s5 and lc8 s1, where it leaves no pixel more than a level off.
const CURVE_LINE: [u8; 4] = [66, 135, 254, 255];
const POINT: [u8; 4] = [0xff, 0xf8, 0, 255];

/// A track's curve once it is touched (0x51bb60): from corner to corner, both ends rounded.
fn straight() -> Vec<Pt> {
    vec![Pt { x: 0.0, y: 0.0, f: 2 }, Pt { x: 1.0, y: 1.0, f: 2 }]
}

fn bezier(b: &[(f64, f64); 4], u: f64) -> (f64, f64) {
    let v = 1.0 - u;
    let k = [v * v * v, 3.0 * v * v * u, 3.0 * v * u * u, u * u * u];
    (0..4).fold((0.0, 0.0), |a, i| (a.0 + k[i] * b[i].0, a.1 + k[i] * b[i].1))
}

/// Half the zoom frame's size about its press (real/la8 s9: 20 px across, 10 by 5).
fn zoom_half(from: (i32, i32), to: (i32, i32)) -> (i32, i32) {
    let w = (to.0 - from.0).abs() / 2;
    (w, w * CURVE.3 / CURVE.2)
}

/// A little picture drawn with the original's lines: nothing in its outermost pixels.
struct Pane {
    w: i32,
    h: i32,
    px: Vec<[u8; 4]>,
}

impl Pane {
    fn new(w: i32, h: i32) -> Pane {
        Pane { w, h, px: vec![[43, 43, 43, 255]; (w * h) as usize] }
    }

    fn dot(&mut self, x: i32, y: i32, c: [u8; 4]) {
        if x >= 1 && y >= 1 && x <= self.w - 2 && y <= self.h - 2 {
            self.px[(y * self.w + x) as usize] = c;
        }
    }

    fn line(&mut self, a: (f32, f32), b: (f32, f32), c: [u8; 4], dash: u8) {
        reborn_core::wire::smooth_line(&mut self.px, self.w as usize, self.h as usize, a, b, c, dash);
    }

    /// A line along a row or a column (0x5e1620); one no longer than a pixel is not drawn.
    fn plain(&mut self, a: (i32, i32), b: (i32, i32), c: [u8; 4]) {
        let (x0, x1) = (a.0.min(b.0).max(1), a.0.max(b.0).min(self.w - 2));
        let (y0, y1) = (a.1.min(b.1).max(1), a.1.max(b.1).min(self.h - 2));
        if (x1 - x0).max(y1 - y0) < 1 {
            return;
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.dot(x, y, c);
            }
        }
    }

    fn curve(&mut self, c: &[Pt], step: f64, at: impl Fn(f64, f64) -> (f32, f32), colour: [u8; 4]) {
        if c.is_empty() {
            return self.line(at(0.0, 0.0), at(1.0, 1.0), colour, 0);
        }
        for k in 0..c.len() - 1 {
            let b = tracks::segment(c, k);
            let mut from = at(c[k].x, c[k].y);
            let n = (1.0 / step).round() as i32;
            for j in 1..=n {
                let q = bezier(&b, j as f64 / n as f64);
                let to = at(q.0.clamp(0.0, 1.0), q.1.clamp(0.0, 1.0));
                self.line(from, to, colour, 0);
                from = to;
            }
        }
    }

    fn show(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32) {
        for y in 0..self.h {
            for x in 0..self.w {
                let (dx, dy) = (ox + x, oy + y);
                if dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h {
                    px[dy as usize * w + dx as usize] = self.px[(y * self.w + x) as usize];
                }
            }
        }
    }
}

impl App {
    fn lab(&mut self) -> Option<&mut Lab> {
        self.timeroom.as_mut()?.lab.as_deref_mut()
    }

    pub fn lab_up(&self) -> bool {
        self.timeroom.as_ref().is_some_and(|t| t.lab.is_some())
    }

    /// Put what stands and moves here into the file's records, for the lab to work on them.
    fn lab_commit(&mut self) {
        self.commit_keys(true);
        self.commit_cameras();
        if !self.cam_edits.is_empty() {
            if let Some((b, _)) = &self.source {
                let b = self.with_cameras(b.clone(), self.file_view_ptrs);
                let edits = std::mem::take(&mut self.cam_edits);
                if self.lab_rebase(b).is_none() {
                    self.cam_edits = edits;
                }
            }
        }
        let objects = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
        let new: Vec<usize> = (0..objects).filter(|&i| !self.is_glow(i)).collect();
        let lit: Vec<usize> = (0..self.scene_data.as_ref().map_or(0, |s| s.lights.len())).collect();
        self.give_records(&new, &lit);
        let keyed: Vec<usize> = self.keys.keys().copied().collect();
        if !keyed.is_empty() {
            self.commit_objects(&keyed);
        }
    }

    /// The file put in place of the open one while everything stays where it is.
    fn lab_rebase(&mut self, bytes: Vec<u8>) -> Option<()> {
        self.read_file_pose();
        let pose = self.file_pose.take();
        let stood: std::collections::HashMap<u32, _> = self.source.iter().flat_map(|s| s.1.iter().flatten()).map(|s| (s.block, s.loaded)).collect();
        let done = self.rebase_source(bytes).is_some();
        for s in self.source.iter_mut().flat_map(|s| s.1.iter_mut().flatten()) {
            if let Some(l) = stood.get(&s.block) {
                s.loaded = *l;
            }
        }
        self.file_pose = pose;
        done.then_some(())
    }

    /// Put these tracks in the file and everything where they have it now.
    fn lab_put(&mut self, change: &[(u32, Track)]) {
        let Some(bytes) = self.source.as_ref().and_then(|(b, _)| tracks::put(b, change)) else { return };
        if self.lab_rebase(bytes).is_none() {
            return;
        }
        if let Some(l) = self.lab() {
            l.items_of = (0, 0);
            for (b, t) in change {
                if let Some(p) = l.picked.as_mut().filter(|p| p.block == *b) {
                    p.track = t.clone();
                }
            }
        }
        // From no pose known at this time, so that the new ones are taken.
        let t = self.time;
        self.set_time(t);
        self.tr_wire();
    }

    /// Open the lab's rows (0x457690): the current time is on the ruler.
    pub fn lab_open(&mut self) {
        self.wake();
        self.lab_commit();
        let (now, dur) = (self.time, self.anim[0].max(1e-3) as f64);
        let mut l = Lab::new(&self.bryce, dur);
        // Looked through, the camera carries the "not drawn" bit; the lab's own view takes its place
        // and it loses it until the lab is left (real/lc7 s1: its eye is open; the file saved
        // afterwards, lc5, has the bit again).
        l.unseen = self.camera_hidden && !self.director;
        if l.unseen {
            self.camera_hidden = false;
        }
        l.reveal(now);
        if let Some(t) = &mut self.timeroom {
            t.lab = Some(Box::new(l));
        }
        self.lab_rows();
    }

    /// The rows anew.
    pub fn lab_rows(&mut self) {
        if !self.lab_up() {
            return;
        }
        let key = self.source.as_ref().map_or((0, 0), |s| (s.0.as_ptr() as usize, self.loaded_at as usize));
        let items = {
            let l = self.timeroom.as_mut().unwrap().lab.as_mut().unwrap();
            if l.items_of == key { std::mem::take(&mut l.items) } else { self.source.as_ref().map_or(Vec::new(), |s| tracks::items(&s.0)) }
        };
        let nodes = self.lab_nodes(&items);
        let (range, dur) = (self.working_range(), self.anim[0].max(1e-3) as f64);
        let dots = self.time_dots.shown();
        let cleared = self.lab_cleared.clone();
        let picked = self.lab().and_then(|l| l.picked.as_ref().map(|p| p.block));
        let track = picked.filter(|_| self.lab().is_some_and(|l| l.items_of != key && l.draft.is_empty())).and_then(|b| tracks::get(&self.source.as_ref()?.0, b));
        let Some(l) = self.lab() else { return };
        (l.items, l.items_of, l.nodes, l.range, l.dur, l.time_dots, l.cleared) = (items, key, nodes, range, dur, dots, cleared);
        if let (Some(p), Some(t)) = (&mut l.picked, track) {
            p.track = t;
        }
        l.list();
    }

    fn lab_nodes(&self, items: &[tracks::Item]) -> Vec<Node> {
        let Some(sc) = &self.scene_data else { return Vec::new() };
        let by_block: std::collections::HashMap<u32, &tracks::Item> = items.iter().map(|i| (i.block, i)).collect();
        let by_ptr: std::collections::HashMap<u32, &tracks::Item> = items.iter().map(|i| (i.ptr, i)).collect();
        fn part(i: &tracks::Item, by: &std::collections::HashMap<u32, &tracks::Item>, depth: usize) -> Node {
            let parts = if depth < 3 { i.parts.iter().filter_map(|p| by.get(p)).map(|p| part(p, by, depth + 1)).collect() } else { Vec::new() };
            Node { id: i.block as u64, what: What::Part, name: i.name.clone(), colour: 0, sel: false, shown: None, props: i.props.clone(), parts, kids: Vec::new() }
        }
        let block = |i: usize| self.source.as_ref().and_then(|(_, s)| s.get(self.links.get(i).copied().flatten()?)?.as_ref()).map(|s| s.block);
        // Bouncingbal has its path twice, both under one pointer: the one its row has.
        let ptr_block = |p: u32| self.path_lines.iter().take(self.path_base).find(|l| l.ptr == p).map(|l| l.id).or_else(|| self.group_blocks.get(&p).copied()).or_else(|| by_ptr.get(&p).map(|i| i.block));
        // Each thing, its record and the record it hangs on.
        let mut things: Vec<(What, Option<u32>, Option<u32>, String, bool, Option<bool>)> = Vec::new();
        let sel = self.sel_all();
        let mut groups: Vec<u32> = Vec::new();
        let on = |l: reborn_core::links::Link| match l {
            reborn_core::links::Link::Obj(j) => block(j),
            reborn_core::links::Link::Light(k) => self.light_file.get(k).copied().flatten(),
            reborn_core::links::Link::Camera => self.file_view_ptrs[0].and_then(ptr_block),
            reborn_core::links::Link::File(p) => ptr_block(p),
            reborn_core::links::Link::None => None,
        };
        for (i, o) in sc.objects.iter().enumerate() {
            if self.is_glow(i) {
                continue;
            }
            let chain: Vec<u32> = self.file_chains.get(i).map_or(Vec::new(), |c| c.iter().copied().filter(|g| self.group_names.contains_key(g) && !self.ungrouped.contains(g)).collect());
            for g in &chain {
                if !groups.contains(g) {
                    groups.push(*g);
                }
            }
            // (What rides a path hangs on it: real/la2 s11, bouncingbal's ball is in the purple of
            // things with a parent.)
            if reborn_core::envflag::flag("REBORN_LABDEBUG") {
                eprintln!("lab: {} link {:?} chain {chain:?} up {:?} paths {:?}", o.name, self.parent_link(i), on(self.parent_link(i)), self.path_lines.iter().map(|l| (l.ptr, l.id)).collect::<Vec<_>>());
            }
            let up = on(self.parent_link(i)).or_else(|| chain.last().and_then(|g| ptr_block(*g)));
            things.push((What::Object(i), block(i), up, o.name.clone(), sel.contains(&i), Some(true)));
        }
        let lit = self.lights_selected();
        for (k, l) in sc.lights.iter().enumerate() {
            let b = self.light_file.get(k).copied().flatten();
            let link = b.and_then(|b| self.file_light_links.get(&b)).map_or(reborn_core::links::Link::None, |l| l.parent);
            if let reborn_core::links::Link::File(p) = link {
                if self.group_names.contains_key(&p) && !groups.contains(&p) {
                    groups.push(p);
                }
            }
            things.push((What::Light(k), b, on(link), l.name.clone(), lit.contains(&k), Some(true)));
        }
        let paths = self.paths_selected();
        for (k, p) in self.path_lines.iter().enumerate() {
            things.push((What::Path(k), (k < self.path_base).then_some(p.id), None, p.name.clone(), paths.contains(&k), Some(true)));
        }
        for g in groups {
            let up = self.carrier(g).and_then(block).or_else(|| self.file_chains.iter().find_map(|c| c.iter().position(|x| *x == g).and_then(|k| c.get(k.checked_sub(1)?))).and_then(|p| ptr_block(*p)));
            let whole = self.file_chains.iter().enumerate().any(|(i, c)| c.contains(&g) && sel.contains(&i)) && self.file_chains.iter().enumerate().all(|(i, c)| !c.contains(&g) || sel.contains(&i) || self.is_glow(i));
            things.push((What::Group(g), self.group_blocks.get(&g).copied(), up, self.group_names.get(&g).cloned().unwrap_or_default(), whole, Some(true)));
        }
        if self.seen_camera().is_some() || !self.director {
            things.push((What::Camera, self.file_view_ptrs[0].and_then(ptr_block), None, "Camera".into(), self.sel_cam, Some(!self.camera_hidden)));
        }
        // In the records' order, what was made here last, the camera after all the file had.
        things.sort_by_key(|t| (t.0 == What::Camera, t.1.is_none(), t.1.unwrap_or(0)));
        let known: HashSet<u32> = things.iter().filter_map(|t| t.1).collect();
        let gone = self.timeroom.as_ref().and_then(|t| t.lab.as_ref()).map_or(Vec::new(), |l| l.gone.clone());
        let node = |k: usize| -> Node {
            let (what, b, up, name, sel, shown) = &things[k];
            let item = b.and_then(|b| by_block.get(&b));
            let colour = match what {
                What::Camera => 4,
                What::Light(_) => 2,
                _ if up.is_some_and(|u| known.contains(&u)) => 5,
                _ => 1,
            };
            let mut props = item.map_or(Vec::new(), |i| i.props.clone());
            // The camera always has a row for its banking, without a key when the file has no such
            // track (duck, real/lf8 s3; its save has none either). REBORN_LAB_NOBANKING: as the file.
            if let (What::Camera, Some(at), false) = (what, props.iter().rposition(|p| p.name == "Rotation"), props.iter().any(|p| p.name == "Banking") || reborn_core::envflag::flag("REBORN_LAB_NOBANKING")) {
                props.insert(at + 1, tracks::Prop { name: "Banking", block: 0, times: Vec::new(), mode: 0 });
            }
            Node {
                id: b.map_or(1 << 40 | k as u64, u64::from),
                what: *what,
                name: name.clone(),
                colour,
                sel: *sel,
                shown: shown.map(|s| s && !gone.contains(what)),
                props,
                parts: item.map_or(Vec::new(), |i| i.parts.iter().filter_map(|p| by_ptr.get(p)).map(|p| part(p, &by_ptr, 0)).filter(|n| !n.props.is_empty() || n.parts.iter().any(|p| !p.props.is_empty())).collect()),
                kids: Vec::new(),
            }
        };
        let place: std::collections::HashMap<u32, usize> = items.iter().filter_map(|i| Some((ptr_block(i.ptr)?, i.place?))).collect();
        if reborn_core::envflag::flag("REBORN_LABDEBUG") {
            things.iter().for_each(|t| eprintln!("lab: {:?} block {:?} on {:?} {} place {:?}", t.0, t.1, t.2, t.3, t.1.and_then(|b| place.get(&b))));
        }
        fn hang(k: usize, things: &[(What, Option<u32>, Option<u32>, String, bool, Option<bool>)], place: &std::collections::HashMap<u32, usize>, node: &dyn Fn(usize) -> Node, depth: usize) -> Node {
            let mut n = node(k);
            if let (Some(b), true) = (things[k].1, depth < 32) {
                let mut kids: Vec<usize> = (0..things.len()).filter(|&j| j != k && things[j].2 == Some(b)).collect();
                // In the order of its own list, not of the records (real/lc3 s1).
                kids.sort_by_key(|j| things[*j].1.and_then(|b| place.get(&b)).copied().unwrap_or(usize::MAX));
                n.kids = kids.into_iter().map(|j| hang(j, things, place, node, depth + 1)).collect();
            }
            n
        }
        let mut v: Vec<Node> = (0..things.len()).filter(|&k| !things[k].2.is_some_and(|u| known.contains(&u))).map(|k| hang(k, &things, &place, &node, 0)).collect();
        for (class, what, name, colour) in [("C3dBaseSky", What::Sky, "Sky", 6), ("C3dSunLight", What::Sun, "Sun", 2)] {
            if let Some(i) = items.iter().find(|i| i.class == class) {
                v.push(Node { id: i.block as u64, what, name: name.into(), colour, sel: false, shown: None, props: i.props.clone(), parts: Vec::new(), kids: Vec::new() });
            }
        }
        v
    }

    fn lab_mods(&self) -> (bool, bool, bool) {
        (self.modifiers.shift_key(), self.modifiers.control_key(), self.modifiers.alt_key())
    }

    fn lab_time(&mut self, t: f64) {
        self.set_time_past(t);
        let now = self.time;
        if let Some(l) = self.lab() {
            l.reveal(now);
        }
        self.tr_wire();
        self.lab_rows();
    }

    /// The left button down at lab (x, y). False: not the lab's own, but one of the screen's
    /// buttons (`timeroom`).
    pub fn lab_press(&mut self, x: i32, y: i32) -> bool {
        let (_, ctrl, alt) = self.lab_mods();
        let (space, now) = (self.space, self.time);
        let Some(t) = &self.timeroom else { return false };
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
        let places = places(&t.ui);
        let rect = |n: &str| places.get(n).copied().unwrap_or_default();
        let on = |n: &str| inside(rect(n));
        if on("ok") {
            self.lab().unwrap().drag = Some(Drag::Ok(true));
            return true;
        }
        // The transport (0x458cf0): 1 and 8 ask for the time like the clock.
        if on("drawer 1") || on("drawer 8") || on("smpte") {
            self.command_core("aset");
            return true;
        }
        for (n, k) in [("drawer 2", 2), ("drawer 3", 3), ("drawer 4", 4), ("drawer 5", 5), ("drawer 6", 6), ("drawer 7", 7)] {
            if on(n) {
                self.lab_transport(k, alt);
                // Its lit picture.
                return false;
            }
        }
        if let Some(k) = (0..7).find(|k| on(&format!("time dot {k}"))) {
            self.press_time_dot(k, alt);
            let now = self.time;
            self.lab().unwrap().reveal(now);
            self.tr_wire();
            self.lab_rows();
            return true;
        }
        if let Some(k) = (0..8).find(|k| on(&format!("memory dot {k}"))) {
            // The preview's own views, as the view dots of the main window.
            let t = self.timeroom.as_mut().unwrap();
            let (now, held) = (t.kept(), t.lab.as_ref().and_then(|l| l.dots[k].clone()));
            let to = match (held, alt) {
                (Some(_), true) => None,
                (Some(v), false) => {
                    t.take_kept(&v);
                    Some(v)
                }
                (None, _) => Some(now),
            };
            t.lab.as_mut().unwrap().dots[k] = to;
            self.tr_wire();
            return false;
        }
        if on("render selection") {
            self.lab_menu();
            return true;
        }
        if let Some(k) = (0..8).find(|k| on(&format!("velocity preset{k}"))) {
            self.lab_preset(k, ctrl && alt);
            return true;
        }
        if on("velocity preset") {
            let l = self.lab().unwrap();
            // With Alt Bryce's own set again, from its start (0x462bb4; real/ld4 s8).
            if alt {
                l.presets.truncate(l.own);
                l.presets.push(Vec::new());
                l.first = 0;
            } else {
                l.first = (l.first + 1) % l.presets.len();
            }
            l.drag = Some(Drag::Presets { last: std::time::Instant::now() });
            return true;
        }
        if on("scale indicator") {
            let l = self.lab().unwrap();
            if alt {
                l.set_scale(15);
            } else {
                l.drag = Some(Drag::Scale { x, from: l.place });
            }
            l.reveal(now);
            self.lab_rows();
            return true;
        }
        let sb = rect("scroll bar");
        if inside(sb) {
            let (up, down) = (rect("scroll up"), rect("scroll down"));
            let trough = rect("scroll knob");
            let at = t.lab.as_ref().map_or(0, |l| l.knob_y(&t.ui));
            let knob = trough.1 + at;
            let tall = t.ui.images.get("scroll knob").map_or(20, |i| i.h as i32);
            let l = self.lab().unwrap();
            let most = l.rows.len().saturating_sub(FIT);
            let within = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
            if within(up) || within(down) {
                // One row, again and again while it is held (0x459220, 0x4592d4).
                l.top = if within(up) { l.top.saturating_sub(1) } else { (l.top + 1).min(most) };
                l.slid = None;
                l.drag = Some(Drag::Roll { down: within(down), last: std::time::Instant::now() });
            } else if within(trough) && y >= knob && y < knob + tall - 4 {
                l.drag = Some(Drag::Scroll { y, from: at, moved: None });
            } else if within(trough) && most > 0 {
                let d = (y - trough.1) as f64 / (trough.3 - trough.1 - tall / 2 + 4) as f64 * most as f64 - l.top as f64;
                let left = l.page(d);
                l.drag = Some(Drag::Trough { left });
            }
            return true;
        }
        let l = self.lab().unwrap();
        // The ruler: its knobs, or itself by hand (0x45cca0).
        if inside((RULER.0, RULER.1, RULER.0 + RULER.2, TOP)) {
            let hit = [Knob::Now, Knob::High, Knob::Low].into_iter().find(|k| l.knob_x(*k, now).is_some_and(|kx| x >= kx && x < kx + l.knob(*k, now).1 && !space));
            match hit {
                Some(Knob::Low) if alt => self.lab_range(Some(0.0), None),
                Some(Knob::High) if alt => {
                    let d = self.anim[0] as f64;
                    self.lab_range(None, Some(d));
                }
                Some(which) => {
                    let from = l.knob(which, now).0;
                    l.clock = Some(from);
                    l.drag = Some(Drag::Knob { which, x, from });
                }
                None => l.drag = Some(Drag::Pan { x }),
            }
            return true;
        }
        if inside((CURVE.0, CURVE.1, CURVE.0 + CURVE.2, CURVE.1 + CURVE.3)) {
            self.lab_curve_press(x - CURVE.0, y - CURVE.1);
            return true;
        }
        if inside((4, TOP, 597, TOP + ROW * FIT as i32)) {
            self.lab_row_press(x, y);
            return true;
        }
        false
    }

    fn lab_row_press(&mut self, x: i32, y: i32) {
        let (shift, ctrl, alt) = self.lab_mods();
        let space = self.space;
        let l = self.lab().unwrap();
        let Some(row) = l.row_at(y).cloned() else {
            l.drag = Some(if space { Drag::Pan { x } } else { Drag::Band { from: (x, y), to: (x, y) } });
            return;
        };
        if x >= 115 {
            if space {
                l.drag = Some(Drag::Pan { x });
                return;
            }
            // Its track is picked first, wherever on the bar the press is, the curve's window as it
            // stood (0x4619a0 calls 0x45cb10; real/ld1 s9, s14, s15).
            if let Some(p) = row.prop.clone().filter(|p| l.picked.as_ref().is_none_or(|q| q.block != p.block)) {
                l.picked = None;
                if p.times.len() > 1 {
                    let owner = l.find(row.id).map_or(String::new(), |n| n.name.clone());
                    if let Some(track) = self.source.as_ref().and_then(|(b, _)| tracks::get(b, p.block)) {
                        self.lab().unwrap().picked = Some(Picked { block: p.block, name: p.name, owner, track });
                    }
                }
            }
            let l = self.lab().unwrap();
            let Some(k) = l.key_at(x, y) else {
                if !shift {
                    l.keys.clear();
                }
                l.drag = Some(Drag::Band { from: (x, y), to: (x, y) });
                return;
            };
            // 0x4676a0: Shift takes a key up or lets it go; one not taken up is taken alone.
            let had = l.keys.contains(&k);
            if shift {
                if had {
                    l.keys.retain(|q| *q != k);
                    return;
                }
                l.keys.push(k);
            } else if !had {
                l.keys = vec![k];
            }
            let stretch = alt && l.keys.len() > 1;
            let blocks: HashSet<u32> = l.keys.iter().map(|k| k.0).collect();
            let Some((bytes, _)) = &self.source else { return };
            let was: Vec<(u32, Track)> = blocks.iter().filter_map(|b| Some((*b, tracks::get(bytes, *b)?))).collect();
            let at = was.iter().find(|t| t.0 == k.0).and_then(|t| t.1.keys.get(k.1)).map(|k| k.0);
            let l = self.lab().unwrap();
            l.clock = at;
            l.drag = Some(Drag::Keys { x, was, at: k, copy: ctrl, stretch, moved: false });
            // In draft while they are held (real/ld1 s9, ld2 s9).
            self.tr_wire();
            return;
        }
        // The eye (0x45b780): with Alt, all that hangs on it too.
        if x < 22 && row.shown.is_some() {
            let to = row.shown == Some(true);
            let l = self.lab().unwrap();
            let mut who = Vec::new();
            if let Some(n) = l.find(row.id) {
                if alt { n.all(&mut who) } else { who.push(n) }
            }
            let who: Vec<What> = who.iter().map(|n| n.what).collect();
            who.iter().for_each(|w| self.lab_show(*w, !to));
            self.tr_wire();
            self.lab_rows();
            return;
        }
        // The arrow (0x45bad0): with Alt all below it as well.
        if let Some(open) = row.arrow.filter(|_| x >= 22 + row.indent && x < 37 + row.indent) {
            let mut who = Vec::new();
            if let Some(n) = l.find(row.id) {
                if alt { n.all(&mut who) } else { who.push(n) }
            }
            let ids: Vec<u64> = who.iter().map(|n| n.id).collect();
            for id in ids {
                if open { l.kids.remove(&id); } else { l.kids.insert(id); }
            }
            l.list();
            return;
        }
        if x < 33 {
            return;
        }
        if shift {
            self.lab_track_menu(x, y);
            return;
        }
        match row.prop {
            // A property (0x45c1f0): one with a single key takes the selection away.
            Some(p) => {
                l.unpick();
                l.shown_now();
                if p.times.len() > 1 {
                    let owner = l.find(row.id).map_or(String::new(), |n| n.name.clone());
                    if let Some(track) = self.source.as_ref().and_then(|(b, _)| tracks::get(b, p.block)) {
                        self.lab().unwrap().picked = Some(Picked { block: p.block, name: p.name, owner, track });
                    }
                }
            }
            // A name (0x45c040): its properties, with Alt those of all below it; with Ctrl it is
            // selected in the document or let go.
            None if ctrl => {
                self.lab_select(row.what, !row.sel);
                self.lab_rows();
            }
            None => {
                let open = l.open.contains(&row.id);
                let mut who = Vec::new();
                if let Some(n) = l.find(row.id) {
                    if alt { n.all(&mut who) } else { who.push(n) }
                }
                let ids: Vec<u64> = who.iter().map(|n| n.id).collect();
                for id in ids {
                    if open { l.open.remove(&id); } else { l.open.insert(id); }
                }
                l.list();
            }
        }
    }

    fn lab_show(&mut self, w: What, on: bool) {
        let l = self.lab().unwrap();
        l.gone.retain(|x| *x != w);
        if !on {
            l.gone.push(w);
        }
    }

    fn lab_select(&mut self, w: What, on: bool) {
        let (mut objs, mut lights, mut paths, mut cam) = (self.sel_all(), self.lights_selected(), self.paths_selected(), self.sel_cam);
        let put = |v: &mut Vec<usize>, k: usize| {
            v.retain(|x| *x != k);
            if on {
                v.push(k);
            }
        };
        match w {
            What::Object(i) => put(&mut objs, i),
            What::Light(k) => put(&mut lights, k),
            What::Path(k) => put(&mut paths, k),
            What::Camera => cam = on,
            What::Group(g) => (0..self.file_chains.len()).filter(|&i| self.file_chains[i].contains(&g)).collect::<Vec<_>>().into_iter().for_each(|i| put(&mut objs, i)),
            _ => return,
        }
        // The status text keeps what it showed (as `tab_walk`).
        let info = std::mem::take(&mut self.ws.info);
        self.select_mixed(objs, lights);
        self.add_paths(paths);
        self.sel_cam = cam;
        self.refresh();
        self.ws.info = info;
        self.tr_wire();
    }

    /// The transport's buttons 2 to 7.
    fn lab_transport(&mut self, k: usize, alt: bool) {
        let (lo, hi) = self.working_range();
        match k {
            2 => {
                self.playing = None;
                self.lab_time(lo);
            }
            7 => {
                self.playing = None;
                let d = self.anim[0] as f64;
                self.lab_time(d);
            }
            4 => {
                self.playing = None;
                let t = self.time;
                self.lab_time(t);
            }
            5 => {
                if self.playing.is_some() {
                    self.playing = None;
                } else {
                    let from = if self.time < lo || self.time > hi || self.time >= hi && self.play_mode == 0 { lo } else { self.time };
                    self.playing = Some((std::time::Instant::now(), from));
                }
            }
            _ => {
                self.playing = None;
                self.lab_step(k == 6, alt);
                self.lab().unwrap().drag = Some(Drag::Step { on: k == 6, last: std::time::Instant::now() });
            }
        }
    }

    /// The next or the previous key of what is listed (0x45b460, 0x45b0e0); with Alt a frame.
    fn lab_step(&mut self, on: bool, alt: bool) {
        let (now, fps, dur) = (self.time, self.anim[1].max(1.0) as f64, self.anim[0] as f64);
        let to = if alt {
            let f = (now * fps + 1e-6).floor();
            ((if on { f + 1.0 } else { f - 1.0 }).max(0.0) / fps).min(dur)
        } else {
            let l = self.lab().unwrap();
            let mut times: Vec<f64> = l.rows.iter().filter(|r| r.prop.is_none()).filter_map(|r| l.find(r.id)).flat_map(|n| {
                let mut v = Vec::new();
                n.tracks(&mut v);
                v.into_iter().flat_map(|p| p.times.iter().copied()).collect::<Vec<_>>()
            }).collect();
            times.sort_by(f64::total_cmp);
            let next = if on { times.iter().find(|t| **t > now + 1e-4) } else { times.iter().rev().find(|t| **t < now - 1e-4) };
            next.copied().unwrap_or(now).min(dur.max(now))
        };
        if to != now {
            self.lab_time(to);
        }
    }

    fn lab_range(&mut self, lo: Option<f64>, hi: Option<f64>) {
        let (l, h) = self.working_range();
        self.set_range(lo.unwrap_or(l), hi.unwrap_or(h));
        self.lab_rows();
    }

    fn lab_menu(&mut self) {
        let (x, y) = self.ws_cursor();
        let l = self.lab().unwrap();
        let mut items: Vec<String> = ["Show Selected", "Show Animated", "Display Hierarchy", "-", "Snap to Frames", "Realtime Linking", "-", "Expand All Timelines", "Collapse All Timelines"].map(String::from).to_vec();
        if l.hierarchy {
            items.extend(["Expand All Hierarchies", "Collapse All Hierarchies"].map(String::from));
        }
        let ticks = [(0, l.sel_only), (1, l.animated), (2, l.hierarchy), (4, l.snap), (5, l.live)].iter().filter(|t| t.1).map(|t| t.0).collect();
        self.lab_popup("lab options", items, ticks, x, y);
    }

    fn lab_popup(&mut self, owner: &str, items: Vec<String>, ticks: Vec<usize>, x: i32, y: i32) {
        self.popup = Some((owner.into(), items, x, y));
        self.popup_ticks = ticks;
        self.popup_sub = None;
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Shift and a press on a name (0x45c740, 0x45c910; real/le1 s24): the tracks' play mode and clearing them.
    fn lab_track_menu(&mut self, x: i32, y: i32) {
        let (wx, wy) = self.ws_cursor();
        let Some(row) = self.lab().and_then(|l| l.row_at(y).cloned()).filter(|_| (33..115).contains(&x)) else { return };
        let modes = ["Make One-Shot", "Make Repeat", "Make Pendulum", "Make Circular"];
        let (items, ticks, id) = match &row.prop {
            None => (["Make All One-Shot", "Make All Repeat", "Make All Pendulum", "Make All Circular", "-", "Delete All Keyframes"].to_vec(), Vec::new(), row.id),
            Some(p) if p.times.last() > p.times.first() => ([&modes[..], &["-", "Delete All Keyframes"]].concat(), vec![[0, 3, 2, 1][p.mode.min(3) as usize]], 1 << 41 | p.block as u64),
            Some(p) => (vec!["Delete All Keyframes"], Vec::new(), 1 << 41 | p.block as u64),
        };
        self.lab().unwrap().menu = id;
        self.lab_popup("lab track", items.into_iter().map(String::from).collect(), ticks, wx, wy);
    }

    /// An item of the lab's menus. The caller has closed the menu.
    pub fn lab_choose(&mut self, owner: &str, item: &str) {
        if !self.lab_up() {
            return;
        }
        if owner == "lab track" {
            let l = self.lab().unwrap();
            let id = l.menu;
            let blocks: Vec<u32> = if id >> 41 & 1 == 1 {
                vec![id as u32]
            } else {
                let mut v = Vec::new();
                if let Some(n) = l.find(id) {
                    n.tracks(&mut v);
                }
                v.iter().filter(|p| p.times.len() > 1).map(|p| p.block).collect()
            };
            let mode = ["One-Shot", "Circular", "Pendulum", "Repeat"].iter().position(|m| item.ends_with(m)).map(|m| m as u32);
            let Some((bytes, _)) = &self.source else { return };
            let now = self.time;
            let change: Vec<(u32, Track)> = blocks
                .iter()
                .filter_map(|b| {
                    let mut t = tracks::get(bytes, *b)?;
                    match mode {
                        Some(m) => t.mode = m,
                        // What stands at the moment is what is left (0x45bc20): the key at or before it.
                        None => {
                            let k = t.keys.iter().rposition(|k| k.0 <= now + 1e-6).unwrap_or(0);
                            t.keys = vec![(0.0, 2, t.keys[k].2.clone())];
                            t.curve = None;
                        }
                    }
                    Some((*b, t))
                })
                .collect();
            if mode.is_none() && !reborn_core::envflag::flag("REBORN_LAB_KEEPROW") {
                // The object is without keys, so Show Animated has it no longer: the list is made
                // anew (0x45bfc6..0x45bff0; real/lf2 s21); a property's row goes as well. REBORN_LAB_KEEPROW: its row stays.
                self.lab_cleared.insert(id as u32);
                self.lab().unwrap().chosen = None;
            }
            if !change.is_empty() {
                self.checkpoint();
                self.lab_put(&change);
                self.lab_rows();
            }
            return;
        }
        let l = self.lab().unwrap();
        match item {
            "Show Selected" => {
                l.sel_only = !l.sel_only;
                l.chosen = None;
            }
            "Show Animated" => l.animated = !l.animated,
            "Display Hierarchy" => l.hierarchy = !l.hierarchy,
            "Snap to Frames" => l.snap = !l.snap,
            "Realtime Linking" => l.live = !l.live,
            _ => {
                let mut all = Vec::new();
                l.nodes.iter().for_each(|n| n.all(&mut all));
                let ids: HashSet<u64> = all.iter().flat_map(|n| std::iter::once(n.id).chain(n.parts.iter().map(|p| p.id))).collect();
                match item {
                    "Expand All Timelines" => l.open = ids,
                    "Collapse All Timelines" => l.open.clear(),
                    "Expand All Hierarchies" => l.kids = ids,
                    "Collapse All Hierarchies" => l.kids.clear(),
                    _ => return,
                }
            }
        }
        l.list();
    }

    /// The lab's keys (0x458800). True: it was one of its own; the others do nothing here
    /// (real/la7: space, Right).
    pub fn lab_key(&mut self, name: &str) {
        let (shift, ctrl, _) = self.lab_mods();
        let l = self.lab().unwrap();
        let all = |open: &HashSet<u64>, a: &str, b: &str| if open.is_empty() { a.to_string() } else { b.to_string() };
        let item = match name {
            "s" if ctrl => "Show Selected".to_string(),
            "a" if ctrl => "Show Animated".to_string(),
            "h" if ctrl => "Display Hierarchy".to_string(),
            // Ctrl+Q would open and close all timelines (0x458a5f), but the program's own Quit takes
            // it first and does nothing here (real/lc7 s13, s15).
            "q" if ctrl => return,
            "e" if ctrl => all(&l.kids, "Expand All Hierarchies", "Collapse All Hierarchies"),
            "z" if ctrl => {
                self.undo();
                let l = self.lab().unwrap();
                l.draft.clear();
                l.items_of = (0, 0);
                self.tr_wire();
                self.lab_rows();
                return;
            }
            "c" if !ctrl => {
                l.unpick();
                l.shift = (l.shift + if shift { 6 } else { 1 }) % 7;
                return;
            }
            "delete" | "backspace" => return self.lab_delete_keys(),
            // Like its arrow (real/la7 s13).
            "escape" => return self.tr_action(timeroom::TrAction::Close),
            _ => return,
        };
        self.lab_choose("lab options", &item);
    }

    /// The selected keys go; a track keeps one.
    fn lab_delete_keys(&mut self) {
        let keys = std::mem::take(&mut self.lab().unwrap().keys);
        let blocks: HashSet<u32> = keys.iter().map(|k| k.0).collect();
        let Some((bytes, _)) = &self.source else { return };
        let change: Vec<(u32, Track)> = blocks
            .iter()
            .filter_map(|b| {
                let mut t = tracks::get(bytes, *b)?;
                let mut k = 0;
                let was = t.keys.clone();
                t.keys.retain(|_| {
                    k += 1;
                    !keys.contains(&(*b, k - 1))
                });
                if t.keys.is_empty() {
                    t.keys.push(was[0].clone());
                }
                if t.keys.len() < 2 {
                    t.curve = None;
                }
                (t.keys.len() != was.len()).then_some((*b, t))
            })
            .collect();
        if !change.is_empty() {
            self.checkpoint();
            self.lab_put(&change);
            self.lab_rows();
        }
    }

    /// Preset `k` of those shown for the selected track (0x45a150); an empty one takes its curve.
    fn lab_preset(&mut self, k: usize, drop: bool) {
        let l = self.lab().unwrap();
        let n = l.presets.len();
        let slot = (l.first + k) % n;
        if k >= n {
            return;
        }
        let empty = |l: &Lab, s: usize| s >= l.own && l.presets[s].is_empty();
        if drop && !empty(l, slot) {
            // 0x45a1bb: Bryce's own stay; another's place becomes the empty one, the old empty one goes.
            if slot >= l.own {
                let old = (0..n).find(|s| empty(l, *s));
                l.presets[slot] = Vec::new();
                if let Some(old) = old.filter(|_| n > 8) {
                    l.presets.remove(old);
                    if if slot >= l.first { old < slot } else { old > slot } {
                        l.first = l.first.saturating_sub(1);
                    }
                }
                l.first = l.first.min(l.presets.len() - 1);
            }
            return;
        }
        let Some(p) = &mut l.picked else { return };
        if slot >= l.own && l.presets[slot].is_empty() {
            // The curve it has, if it has one, and another empty one after the last shown
            // (0x45a4e8..0x45a912).
            let Some(c) = p.track.curve.clone() else { return };
            l.presets[slot] = c;
            if !(0..n).any(|s| empty(l, s)) {
                let at = (l.first + 7) % n + 1;
                l.presets.insert(at, Vec::new());
                if l.first >= at {
                    l.first = (l.first + 1) % l.presets.len();
                }
            }
            return;
        }
        let c = l.presets[slot].clone();
        p.track.curve = (!c.is_empty()).then_some(c);
        let change = [(p.block, p.track.clone())];
        (l.view, l.views) = (WHOLE, Vec::new());
        self.checkpoint();
        self.lab_put(&change);
        self.lab_rows();
    }

    /// A press in the curve's window (0x4648d0).
    fn lab_curve_press(&mut self, x: i32, y: i32) {
        let (shift, ctrl, alt) = self.lab_mods();
        let space = self.space;
        let l = self.lab().unwrap();
        if l.picked.as_ref().is_none_or(|p| p.track.keys.len() < 2) {
            return;
        }
        // Any press gives the track a curve of its own: real duck saved after one holds it
        // (real/la8: two rounded points, 0 to 1).
        let p = l.picked.as_mut().unwrap();
        let fresh = p.track.curve.is_none();
        p.track.curve.get_or_insert_with(straight);
        if alt && !ctrl {
            if shift {
                p.track.curve = None;
                (l.view, l.views) = (WHOLE, Vec::new());
                if !fresh {
                    self.checkpoint();
                    self.lab_curve_put();
                }
            } else {
                l.handles = !l.handles;
                if fresh {
                    self.lab_curve_put();
                }
            }
            return;
        }
        if let Some(k) = l.point_at(x, y) {
            let c = l.picked.as_mut().unwrap().track.curve.as_mut().unwrap();
            if ctrl {
                if k > 0 && k + 1 < c.len() {
                    c.remove(k);
                    self.checkpoint();
                    self.lab_curve_put();
                }
            } else if shift {
                c[k].f ^= 2;
                self.checkpoint();
                self.lab_curve_put();
            } else {
                let at = l.view.px(c[k].x, c[k].y);
                l.drag = Some(Drag::Point { k, grab: (x - at.0 as i32, y - at.1 as i32), moved: false });
            }
            return;
        }
        if space {
            l.drag = Some(Drag::CurvePan { at: (x, y), view: l.view });
        } else if shift {
            l.view = l.views.pop().unwrap_or(WHOLE);
        } else if l.on_curve(x, y) {
            let at = l.view.at(x, y);
            let c = l.picked.as_mut().unwrap().track.curve.as_mut().unwrap();
            let k = tracks::add_point(c, at.0, at.1);
            // Written now, so not again unless it goes on (the picture stays a full one: real/lc5 s7).
            l.drag = Some(Drag::Point { k, grab: (0, 0), moved: false });
            self.checkpoint();
            self.lab_curve_put();
            return;
        } else {
            l.drag = Some(Drag::Zoom { from: (x, y), to: (x, y) });
        }
        if fresh {
            self.lab_curve_put();
        }
    }

    fn lab_curve_put(&mut self) {
        let Some(change) = self.lab().and_then(|l| l.picked.as_ref()).map(|p| [(p.block, p.track.clone())]) else { return };
        self.lab_put(&change);
        self.lab_rows();
    }

    /// The pointer moved with the button down, or without.
    pub fn lab_move(&mut self, x: i32, y: i32) -> bool {
        let (shift, ..) = self.lab_mods();
        let (now, fps, dur) = (self.time, self.anim[1].max(1.0) as f64, self.anim[0] as f64);
        let (lo, hi) = self.working_range();
        let ok = self.timeroom.as_ref().and_then(|t| places(&t.ui).get("ok").copied()).is_some_and(|r| x >= r.0 && x < r.2 && y >= r.1 && y < r.3);
        let room = self.timeroom.as_ref().map_or(0, |t| knob_room(&t.ui));
        let Some(l) = self.lab() else { return false };
        let Some(mut d) = l.drag.take() else { return false };
        match &mut d {
            Drag::Ok(on) => *on = ok,
            Drag::Pan { x: at } => {
                l.scroll = (l.scroll - (x - *at)).max(0);
                *at = x;
            }
            Drag::Scale { x: at, from } => {
                let to = *from + x - *at;
                l.set_scale(to);
                l.reveal(now);
            }
            Drag::Scroll { y: at, from, moved } => {
                let most = l.rows.len().saturating_sub(FIT);
                let slid = (*from + y - *at).clamp(0, room);
                l.slid = Some(slid);
                let top = (f64::from(slid) * most as f64 / f64::from(room.max(1)) + 0.5) as usize;
                if top != l.top {
                    l.top = top;
                    *moved = Some(std::time::Instant::now());
                }
            }
            Drag::Band { to, .. } => *to = (x, y),
            Drag::Zoom { to, .. } => *to = (x - CURVE.0, y - CURVE.1),
            Drag::CurvePan { at, view } => {
                let by = (x - CURVE.0 - at.0, y - CURVE.1 - at.1);
                l.view = View { s: view.s, x: view.x - by.0 as f64 / CURVE.2 as f64 / view.s, y: view.y - by.1 as f64 / CURVE.3 as f64 / view.s };
            }
            Drag::Knob { which, x: at, from } => {
                let mut t = *from + (x - *at) as f64 * f64::from(l.spp as f32);
                // 0x45d140: to whole frames, or with Shift freely; the other way round without
                // Snap to Frames.
                if l.snap != shift {
                    // Cut off, the scale a float (real/lc8 s5: 100 px of 0.01 s make 14 frames
                    // of 15; s10: 157 more of them 37).
                    t = (t * fps).floor() / fps;
                }
                let which = *which;
                let live = l.live && !l.slow;
                match which {
                    Knob::Now => {
                        let t = t.max(0.0);
                        l.clock = Some(t);
                        l.drag = Some(d);
                        if live && t != now {
                            let start = std::time::Instant::now();
                            self.lab_time(t);
                            let l = self.lab().unwrap();
                            l.slow = start.elapsed() > MAX_LIVE;
                        }
                    }
                    Knob::Low | Knob::High => {
                        let t = if which == Knob::Low { t.clamp(0.0, hi) } else { t.clamp(lo, dur) };
                        l.clock = Some(t);
                        l.drag = Some(d);
                        self.lab_range((which == Knob::Low).then_some(t), (which == Knob::High).then_some(t));
                    }
                }
                return true;
            }
            Drag::Keys { x: at, was, at: key, copy, stretch, moved } => {
                let by = (x - *at) as f64 * l.spp;
                if x == *at && !*moved {
                    l.drag = Some(d);
                    return false;
                }
                *moved = true;
                let picked = l.keys.clone();
                let times: Vec<f64> = picked.iter().filter_map(|k| was.iter().find(|w| w.0 == k.0)?.1.keys.get(k.1).map(|q| q.0)).collect();
                let (a, b) = (times.iter().copied().fold(f64::MAX, f64::min), times.iter().copied().fold(0.0, f64::max));
                let from = was.iter().find(|w| w.0 == key.0).and_then(|w| w.1.keys.get(key.1)).map_or(0.0, |k| k.0);
                // Alt (0x468e90): in proportion, about the end away from the one pulled.
                let to = |t: f64| -> f64 {
                    if *stretch && b > a {
                        let pin = if (from - a).abs() < (b - from).abs() { b } else { a };
                        let r = (from + by - pin) / (from - pin);
                        (pin + (t - pin) * r.max(0.0)).max(0.0)
                    } else {
                        (t + by).max(0.0)
                    }
                };
                l.draft = was
                    .iter()
                    .map(|(b, t)| {
                        let mut t = t.clone();
                        let n = t.keys.len();
                        for k in 0..n {
                            if picked.contains(&(*b, k)) {
                                let at = to(t.keys[k].0);
                                if *copy {
                                    let new = (at, t.keys[k].1, t.keys[k].2.clone());
                                    t.keys.push(new);
                                } else {
                                    t.keys[k].0 = at;
                                }
                            }
                        }
                        (*b, t)
                    })
                    .collect();
                l.clock = Some(to(from));
                l.drag = Some(d);
                l.list();
                return true;
            }
            Drag::Point { k, grab, moved } => {
                let at = l.view.at(x - CURVE.0 - grab.0, y - CURVE.1 - grab.1);
                let c = l.picked.as_mut().and_then(|p| p.track.curve.as_mut());
                if let Some(c) = c.filter(|c| *k < c.len()) {
                    // The ends keep to their sides.
                    let x = if *k == 0 { 0.0 } else if *k + 1 == c.len() { 1.0 } else { at.0 };
                    if (c[*k].x, c[*k].y) != (x, at.1) {
                        let first = !*moved;
                        *k = tracks::move_point(c, *k, x, at.1);
                        *moved = true;
                        let live = l.live && !l.slow;
                        l.drag = Some(d);
                        if first {
                            // The step to undo has the curve from before.
                            self.checkpoint();
                        }
                        if live {
                            let start = std::time::Instant::now();
                            self.lab_curve_put();
                            self.lab().unwrap().slow = start.elapsed() > MAX_LIVE;
                        }
                        return true;
                    }
                }
            }
            Drag::Step { .. } | Drag::Presets { .. } | Drag::Roll { .. } | Drag::Trough { .. } => {
                l.drag = Some(d);
                return false;
            }
        }
        l.drag = Some(d);
        true
    }

    pub fn lab_release(&mut self) -> bool {
        let shift = self.modifiers.shift_key();
        let now = self.time;
        let range = self.working_range();
        let playing = self.playing.is_some();
        let Some(l) = self.lab() else { return false };
        let clock = l.clock.take();
        l.slow = false;
        let Some(d) = l.drag.take() else { return false };
        match d {
            Drag::Ok(on) => {
                if on {
                    self.tr_action(timeroom::TrAction::Close);
                }
            }
            Drag::Knob { which: Knob::Now, .. } => {
                if let Some(t) = clock {
                    let t = if playing { t.clamp(range.0, range.1) } else { t };
                    if t != now {
                        self.lab_time(t);
                    } else {
                        self.tr_wire();
                    }
                }
            }
            Drag::Zoom { from, to } => {
                // 0x4655a0: bigger than 2 px, it fills the window.
                let (hw, _) = zoom_half(from, to);
                if (to.0 - from.0).abs() > 2 && hw > 0 {
                    let (mid, a, b) = (l.view.at(from.0, from.1), l.view.at(from.0 - hw, from.1), l.view.at(from.0 + hw, from.1));
                    if b.0 > a.0 {
                        l.views.push(l.view);
                        l.view = View { s: 1.0 / (b.0 - a.0), x: mid.0, y: 1.0 - mid.1 };
                    }
                }
            }
            Drag::Band { from, to } => {
                // 0x468db0: the keys whose middle it holds.
                let (x0, x1, y0, y1) = (from.0.min(to.0), from.0.max(to.0), from.1.min(to.1), from.1.max(to.1));
                let mut got = if shift { l.keys.clone() } else { Vec::new() };
                for (r, row) in l.rows.iter().skip(l.top).take(FIT).enumerate() {
                    let y = TOP + r as i32 * ROW + 10;
                    let Some(p) = row.prop.as_ref().filter(|_| y > y0 && y < y1) else { continue };
                    for (k, t) in p.times.iter().enumerate() {
                        let x = l.x_of(*t) + 1;
                        if x > x0 && x < x1 && !got.contains(&(p.block, k)) {
                            got.push((p.block, k));
                        }
                    }
                }
                l.keys = got;
            }
            Drag::Scroll { moved, .. } => {
                if moved.is_some_and(|m| m.elapsed().as_millis() <= 500) {
                    l.slid = None;
                }
            }
            Drag::Keys { moved: false, .. } => self.tr_wire(),
            Drag::Keys { moved: true, .. } => {
                // In order again; the keys stay selected where they went (0x461bc0).
                let mut change = std::mem::take(&mut l.draft);
                let mut keys = Vec::new();
                for (b, t) in &mut change {
                    let n = t.keys.len();
                    let was = l.items.iter().flat_map(|i| &i.props).find(|p| p.block == *b).map_or(n, |p| p.times.len());
                    let chosen: Vec<bool> = (0..n).map(|k| if n > was { k >= was } else { l.keys.contains(&(*b, k)) }).collect();
                    let mut order: Vec<usize> = (0..n).collect();
                    order.sort_by(|a, b| t.keys[*a].0.total_cmp(&t.keys[*b].0));
                    t.keys = order.iter().map(|k| t.keys[*k].clone()).collect();
                    keys.extend(order.iter().enumerate().filter(|(_, k)| chosen[**k]).map(|(j, _)| (*b, j)));
                }
                l.keys = keys;
                self.checkpoint();
                self.lab_put(&change);
                self.lab_rows();
            }
            Drag::Point { moved: true, .. } => self.lab_curve_put(),
            _ => {}
        }
        true
    }

    /// A button held: the next step. When to look again, if one is.
    pub fn lab_tick(&mut self) -> Option<std::time::Duration> {
        let alt = self.modifiers.alt_key();
        // Ten ticks of 3/50 a millisecond (0x45b46b).
        const EVERY: std::time::Duration = std::time::Duration::from_millis(167);
        let l = self.lab()?;
        let step = match &mut l.drag {
            Some(Drag::Step { on, last }) => {
                if last.elapsed() < EVERY {
                    return Some(EVERY - last.elapsed());
                }
                *last = std::time::Instant::now();
                Some(*on)
            }
            Some(Drag::Presets { last }) => {
                if last.elapsed() < EVERY {
                    return Some(EVERY - last.elapsed());
                }
                *last = std::time::Instant::now();
                l.first = (l.first + 1) % l.presets.len();
                None
            }
            // The original goes on as fast as it draws (0x459220, 0x4592d4).
            Some(Drag::Roll { down, last }) => {
                const ROLL: std::time::Duration = std::time::Duration::from_millis(40);
                if last.elapsed() < ROLL {
                    return Some(ROLL - last.elapsed());
                }
                *last = std::time::Instant::now();
                let most = l.rows.len().saturating_sub(FIT);
                l.top = if *down { (l.top + 1).min(most) } else { l.top.saturating_sub(1) };
                None
            }
            Some(Drag::Trough { left }) if left.abs() >= 1.0 => {
                let left = *left;
                let left = l.page(left);
                l.drag = Some(Drag::Trough { left });
                None
            }
            _ => return None,
        };
        if let Some(on) = step {
            self.lab_step(on, alt);
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
        Some(EVERY)
    }
}

impl Lab {
    /// The scale control's arrow at `p` (0x45e7e0): a pixel is 0.002 and 0.2 of the fourth power of
    /// how far along it is, in seconds. It opens at 0.01 with the arrow at 15.
    fn set_scale(&mut self, p: i32) {
        self.place = p.clamp(0, SCALE);
        let f = self.place as f64 / SCALE as f64;
        self.spp = 0.002 + 0.2 * f.powi(4);
    }

    fn shown_now(&mut self) {
        self.keys.clear();
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_is_the_originals() {
        let mut l = Lab::new(std::path::Path::new("."), 5.0);
        l.set_scale(30);
        // Real bouncingbal, the arrow pulled from 15 to 30: 66.0 at the 440th pixel past 36
        // (real/la5 s16).
        assert!(((36 + 440) as f64 * l.spp - 66.0).abs() < 0.05, "{}", l.spp);
        assert!((36.0 * l.spp - 5.0).abs() < 0.05);
    }

    #[test]
    fn the_ruler_shows_the_time() {
        // Real bouncingbal opens at 5.04 with 0.4 at the left (real/la2).
        let mut l = Lab::new(std::path::Path::new("."), 5.0);
        l.reveal(5.04);
        assert_eq!(l.scroll, 40);
        assert_eq!(l.knob_x(Knob::Now, 5.04), Some(578));
    }
}
