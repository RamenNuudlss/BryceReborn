//! The Terrain Editor (Edit Object on a terrain), after the original's code: heights are 16 bit
//! whole numbers and every tool is `reborn_core::hfops`' port of its routine. Art and layout come
//! from the user's Data/terraineditor.dat at run time. Addresses are those in "Bryce 3D.exe"; the
//! rules are gathered in docs/ui.md, "Terrain Editor".

use crate::matlab::LabResult;
use crate::pictedit::{resample, smooth as shrink};
use crate::tview::{self, Ground, View};
use reborn_core::hfops::{Heights, Plain, Rand, Shaped};
use reborn_core::picture::Image;
use reborn_core::terrain::HeightField;
use reborn_core::terrsave::{Keys, Now};
use reborn_core::ui::{blit, UiFile};

type Rect = (i32, i32, i32, i32);

/// The elevation, filtering and pictures panels' corner; the 2D view and its side; the 3D view.
const PANEL: (i32, i32) = (14, 0);
const VIEW2D: (i32, i32, i32) = (338, 7, 256);
const VIEW3D: (i32, i32) = (21, 242);
const OK: Rect = (605, 451, 627, 473);
const CANCEL: Rect = (568, 451, 590, 473);
/// The bracket and the ramp of the heights' colours ("bracket area").
const BRACKET: Rect = (594, 6, 622, 263);
/// Top of the embedded time controls (timecontrols.dat): the real oldcanyon capture's green
/// guide rows are 444..447 below the editor's top ("guide working" at guideline y + 1 = 31).
const TC_Y: i32 = 413;
/// The Pictures tab's three pictures.
const THUMB: usize = 70;
/// The colour map the editor starts with, greys (0x4ddf4b: [+0x674] = 0xe).
const GREYS: usize = 14;

/// Keys held, as they are at each event.
#[derive(Clone, Copy, Default)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub space: bool,
}

/// What the editor asks of the app around it.
pub enum Ask {
    /// A popup menu at the editor's (x, y).
    Menu { owner: &'static str, items: Vec<String>, ticks: Vec<usize>, x: i32, y: i32 },
    /// A picture for the Pictures tab's source 0 or 1, or (2) for the terrain itself.
    Load(usize),
    /// To the clipboard, and from there into a source.
    Copy(Image),
    Paste(usize),
    /// The 3D view over the whole window.
    Rip,
    /// A time control, and the scrubber dragged by so many pixels, as in the Materials Lab.
    Time(&'static str),
    Scrub(i32),
}

/// How a press on one of the Elevation tab's buttons goes on (0x4e4210's flags).
#[derive(Clone, Copy)]
struct How {
    /// Made anew for every place of the pointer (+0x684), not mixed.
    shape: Option<Shaped>,
    /// Seen at the press already (+0x687).
    at_once: bool,
    /// Repeats while held (+0x688).
    repeats: bool,
    /// Range of the pointer's way (+0x694), and what it counts times (+0x690).
    range: Option<(i32, i32)>,
    times: i32,
    /// Dampen Edges: a click alone is a quarter away from the target (+0x68b).
    dampen: bool,
}

const MIX: How = How { shape: None, at_once: false, repeats: false, range: None, times: 1, dampen: false };

/// What the held button does.
enum Hold {
    /// OK (true) or Cancel: lit, and done when the button comes up, wherever (real/ei5).
    Shut(bool),
    /// The scrubber, at the pointer's last x.
    Scrub { x: i32 },
    /// "next" or "prev".
    Step,
    /// `last` is the way across that is done (0x4e32b3: nothing is made anew at the same).
    Op { how: How, from: (i32, i32), last: Option<i32> },
    /// Painting: the pointer in the view at the last dab, there on the heights, and the line Shift
    /// keeps to.
    Paint { last: (i32, i32), at: (i32, i32), line: Option<u8> },
    /// The frame moved (1) or a corner of it (2 bottom right, 3 top right, 4 top left, 5 bottom
    /// left).
    Frame { part: u8, last: (i32, i32) },
    Turn { press: (i32, i32), last: (i32, i32) },
    /// Brush Size, Hard or Flow, from where the pointer last took a step.
    Dial { k: usize, x: i32 },
    Level { y: i32 },
    /// The bracket's top (1), bottom (2) or both (3).
    Bracket { part: u8, y: i32 },
    Ramp { y: i32 },
    /// The colour maps' strip: pixels along it.
    Strip { x: i32, at: i32 },
    Curve { last: (i32, i32) },
    Filtered,
    Amount { x: i32 },
    Smooth,
    Button,
}

/// Brush behaviour (0x192's order, [brush+0x50]).
const BEHAVIOURS: [&str; 6] = ["Elevation", "Paint Effect", "Unpaint Effect", "Erosion", "Minimum", "Maximum"];

/// 0x4e8xxx's object at +0x4e8.
struct Brush {
    mode: usize,
    /// The three dials' states: the images "size k", "hard k", "flow k".
    dials: [usize; 3],
    /// Half the brush's side in heights, and how much of the way a dab goes at each of its places.
    r: i32,
    falloff: Vec<u16>,
    /// 0 at the top of the control, and the height painted.
    level: f64,
    value: i32,
    /// Paint Effect's terrain, and Unpaint Effect's.
    effect: Option<Heights>,
    before: Option<Heights>,
}

impl Brush {
    /// 0x508180: a square of twice `r`, one column over. Hardness is 10 less the dial's state,
    /// flow a tenth for each of its states.
    fn shape(&mut self, r: i32) {
        self.r = r;
        let (flow, hard) = ((self.dials[2] + 1) as f64 * 0.1, 10.0 - self.dials[1] as f64);
        let most = (flow * hard * 0.25).clamp(0.01, 1.0);
        let side = 2 * r;
        self.falloff = vec![0; ((side + 1) * side + side + 1) as usize];
        for y in 0..=side {
            for x in 0..=side {
                let d = ((y - r) * (y - r) + (x - r) * (x - r)) as f64 / (r * r) as f64;
                let v = (d.powf(hard) * 65535.0).clamp(0.0, 65535.0);
                self.falloff[(y * side + x) as usize] = ((65535.0 - v) * most) as u16;
            }
        }
    }

    /// 0x5083a0: from (x, y) to (x0, y0), a dab every (r >> 3) + 1 steps along the longer way.
    fn stroke(&mut self, h: &mut Heights, alt: bool, (x, y): (i32, i32), (x0, y0): (i32, i32)) {
        let n = h.n as i32;
        for i in [&mut self.effect, &mut self.before].into_iter().flatten() {
            i.resize(h.n);
        }
        // Only to the image's heights, down to the value or up to it.
        let (goal, image, lower, raise) = match (self.mode, alt) {
            (0, false) => (self.value, None, true, true),
            (0, true) => (0xffff - self.value, None, true, true),
            (1, false) | (2, true) => (0, Some(&self.effect), true, true),
            (1, true) | (2, false) => (0, Some(&self.before), true, true),
            (4, false) | (5, true) => (self.value, None, true, false),
            (4, true) | (5, false) => (self.value, None, false, true),
            _ => return,
        };
        let image = match image {
            None => None,
            Some(Some(i)) => Some(i),
            Some(None) => return,
        };
        let (dx, dy) = (x - x0, y - y0);
        if (dx, dy) == (0, 0) {
            return;
        }
        let along = dx.abs() > dy.abs();
        // The place along the longer way, across it, and what each changes by a step.
        let (mut a, mut b, end, sa, sb) = if along {
            let s = ((dy as i64) << 16) / dx as i64;
            if x < x0 { (x << 16, y << 16, x0 << 16, 0x10000, s) } else { (x0 << 16, y0 << 16, x << 16, 0x10000, s) }
        } else {
            let s = -(((dx as i64) << 16) / dy as i64);
            if y > y0 { (y << 16, x << 16, y0 << 16, -0x10000, s) } else { (y0 << 16, x0 << 16, y << 16, -0x10000, s) }
        };
        let (r, side) = (self.r, 2 * self.r);
        loop {
            let (cx, cy) = if along { (a >> 16, (b + 0xffff) >> 16) } else { (b >> 16, a >> 16) };
            let (left, top) = (cx - r, cy - r);
            if left > n - 1 || top > n || left + side < 0 {
                return;
            }
            for i in 0.max(-top)..side.min(n - top) {
                for j in 0.max(-left)..=side.min(n - 1 - left) {
                    let at = ((top + i) * n + left + j) as usize;
                    let (v, f) = (h.v[at] as i32, self.falloff[(i * side + j) as usize] as i64);
                    let to = image.map_or(goal, |g| g.v[at] as i32);
                    if image.is_some() || (to < v && lower) || (to > v && raise) {
                        h.v[at] = (v + (((to - v) as i64 * f) >> 16) as i32) as u16;
                    }
                }
            }
            for _ in 0..=(r >> 3) {
                a += sa;
                b += sb as i32;
            }
            if (sa > 0 && a >= end) || (sa < 0 && a <= end) {
                return;
            }
        }
    }
}

/// The Filtering tab's curve: a height for each of 128 (0x50a700).
fn straight() -> [u16; 128] {
    std::array::from_fn(|i| (i as f64 * 516.0236220472441) as u16)
}

/// 0x50a730.
fn smooth(t: &mut [u16; 128]) {
    let old = *t;
    for i in 1..127 {
        t[i] = ((old[i - 1] as u32 + 2 * old[i] as u32 + old[i + 1] as u32) >> 2) as u16;
    }
}

pub struct TerrainEd {
    ui: UiFile,
    background: Image,
    /// The terrain as it was opened, before the last tool, that tool in full, and as it is
    /// (+0x94, +0x98, +0x9c, +0xa0).
    first: Heights,
    before: Heights,
    target: Heights,
    pub now: Heights,
    /// Undo has something to change places with (+0x646).
    undo: bool,
    /// Whether anything was made: the time controls' key lights.
    rand: Rand,
    pub mods: Mods,
    pub ask: Option<Ask>,
    hold: Option<Hold>,
    /// The element pressed, drawn in its pressed state.
    pressed: Option<String>,
    /// 0 Elevation, 1 Filtering, 2 Pictures; and the second set of the lower left buttons.
    tab: usize,
    second: bool,
    /// The bracket ([+0x650], [+0x658]).
    pub low: f64,
    pub high: f64,
    /// Heights' colours: which of the picture's columns, how far shifted ([0x6368fc]), the ramp
    /// from the top, and by a height's high byte.
    colours: usize,
    shift: i32,
    ramp: Vec<[u8; 3]>,
    /// The terrain's own gradient (column 15, 0x4ea2ab), and the one the edited terrain has: the
    /// colours last chosen (0x4eca55, 0x4ed022 -> 0x5587c0), from the lowest height up.
    own: Option<[[u8; 3]; 256]>,
    worn: Option<[[u8; 3]; 256]>,
    /// Auto-Key (doc +0x91c): what is changed gets a key at once and the key icon lights.
    pub auto_key: bool,
    /// The ramp's colours end for end (Ctrl+F).
    upside: bool,
    palette: [[u8; 3]; 256],
    strip: bool,
    brush: Brush,
    /// The pointer over the 2D view.
    over: Option<(i32, i32)>,
    /// Zoom Area: the frame (left, top, right, bottom) in the 2D view, and whether it shows.
    frame: Rect,
    framed: bool,
    curve: [u16; 128],
    tops: [usize; 128],
    /// The ramp's last row stays as it was at first (real/teb s15 and s27).
    foot: [u8; 3],
    /// The 2D view as it was when the Filtering tab last took it, half its size.
    taken: Vec<u8>,
    /// Pictures tab: the two as shown, as loaded, how they are put together (1 to 5, 0x194's
    /// order) and how much of each.
    sources: [Image; 2],
    loaded: [Option<Image>; 2],
    combine: usize,
    amount: i32,
    turning: bool,
    linked: bool,
    outline: bool,
    /// The tool taken for the brush.
    stuck: Option<String>,
    solid: bool,
    smoothed: bool,
    keep_gradient: bool,
    unify: bool,
    view: View,
    /// Frames of the opening turn still to come.
    opening: u32,
    last_turn: Option<std::time::Instant>,
    /// The 3D view: heights shown, their side, the bracket's range, and the picture of them.
    shown: (Vec<u16>, usize, i32, i32),
    shot: Image,
    /// Rip To Screen: the window's picture while it is up, and its size (0x4eb120).
    ripped: Option<Image>,
    /// The time controls at the bottom, and the animation duration and time for its guide.
    time: Option<crate::matlab::TimeControls>,
    pub guide: (f32, f64),
    pub clock: String,
    pub dots: [usize; 7],
    /// The terrain's keys; what is changed is keyed at `at`, the document's time (`terrsave`).
    pub keys: Keys,
    at: f64,
    /// What the keys were as it opened.
    had: Keys,
    /// The time control the pointer is on, or is held.
    lit: Option<(&'static str, u32)>,
}

/// A picture's brightness as heights (0x556360): brought to that side, (r + g + b) / 3 of 256
/// parts of 65535, its last row the terrain's first.
fn heights_of(img: &Image, n: usize) -> Heights {
    let p = resample(img, n, n);
    let v = (0..n * n)
        .map(|i| {
            let c = p.px[(n - 1 - i / n) * n + i % n];
            ((c[0] as f64 + c[1] as f64 + c[2] as f64) / 3.0 / 256.0 * 65535.0) as u16
        })
        .collect();
    Heights { n, v }
}

/// Axiom's DesaturateIVs (0x10064580).
fn grey(img: &mut Image) {
    for p in &mut img.px {
        let g = ((77 * p[0] as u32 + 151 * p[1] as u32 + 28 * p[2] as u32) >> 8) as u8;
        *p = [g, g, g, p[3]];
    }
}

/// Copy an opaque image exactly: an alpha blend of a 255-alpha image floors 255/256.
fn copy(px: &mut [[u8; 4]], w: usize, h: usize, img: &Image, x: i32, y: i32) {
    reborn_core::ui::blit_k(px, w, h, img, x, y, reborn_core::ui::OPAQUE, false);
}

fn opaque(i: &Image) -> Image {
    Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() }
}

fn heights(f: &HeightField) -> Heights {
    Heights { n: f.res, v: f.h.iter().map(|h| (h.clamp(0.0, 1.0) * 65535.0).round() as u16).collect() }
}

/// A bracket end as a terrain keeps it, in the f64 the file has (the usual ones are 1e-5 over).
fn whole(v: f32) -> f64 {
    match v {
        v if v == -0.00001 => -0.00001,
        v if v == 1.00001 => 1.00001,
        v => v as f64,
    }
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.0 && x < r.2 && y >= r.1 && y < r.3
}

impl TerrainEd {
    pub fn open(bryce: &std::path::Path, field: &HeightField, clip: (f32, f32), turn: bool) -> Option<TerrainEd> {
        let ui = UiFile::load(&bryce.join("Data").join("terraineditor.dat")).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        let mut background = Image { w: 640, h: 480, px: vec![[0, 0, 0, 255]; 640 * 480] };
        if let Some(i) = ui.images.get("terrain editor bk") {
            copy(&mut background.px, 640, 480, &opaque(i), 0, 0);
        }
        let h = heights(field);
        let white = Image { w: THUMB, h: THUMB, px: vec![[255; 4]; THUMB * THUMB] };
        let mut t = TerrainEd {
            ui,
            background,
            first: h.clone(),
            before: h.clone(),
            target: h.clone(),
            now: h,
            undo: false,
            rand: Rand::default(),
            mods: Mods::default(),
            ask: None,
            hold: None,
            pressed: None,
            tab: 0,
            second: false,
            // As the terrain has them, a little over both ends (0x4ef09a).
            low: whole(clip.0),
            high: whole(clip.1),
            colours: GREYS,
            shift: 0,
            ramp: Vec::new(),
            own: None,
            worn: None,
            auto_key: true,
            upside: false,
            palette: [[0; 3]; 256],
            strip: false,
            // 0x4ddf4b ff.: the dials at "size 2", "hard 9" and "flow 5", but the brush itself
            // still as it was made (0x507f2c): 20 heights, flow 0.6, hardness 1.
            brush: Brush { mode: 0, dials: [2, 9, 5], r: 20, falloff: Vec::new(), level: 0.0, value: 0xffff, effect: None, before: None },
            over: None,
            frame: (50, 50, 100, 100),
            framed: false,
            curve: straight(),
            tops: [0; 128],
            foot: [0; 3],
            taken: Vec::new(),
            sources: [white.clone(), white],
            loaded: [None, None],
            combine: 1,
            amount: 0x80,
            turning: false,
            linked: false,
            outline: true,
            stuck: None,
            solid: false,
            smoothed: false,
            keep_gradient: false,
            unify: true,
            view: View::default(),
            opening: if turn { 41 } else { 0 },
            last_turn: None,
            shown: (vec![0; 4], 2, 0, 0xffff),
            shot: Image { w: 1, h: 1, px: vec![[0; 4]] },
            ripped: None,
            time: crate::matlab::TimeControls::load(&bryce.join("Data")),
            guide: (0.0, 0.0),
            clock: "00:00:00.00".into(),
            dots: [0; 7],
            keys: Keys::default(),
            at: 0.0,
            had: Keys::default(),
            lit: None,
        };
        t.brush.shape(20);
        t.colour();
        t.foot = t.ramp[255];
        t.draw_curve();
        t.look(true);
        Some(t)
    }

    /// The bracket as heights: what the tools leave alone is outside it.
    fn range(&self) -> (i32, i32) {
        ((self.low.max(0.0) * 65535.0) as i32, (self.high.min(1.0) * 65535.0) as i32)
    }

    /// 0x4ea140 and 0x4ea3f0: the ramp's 258 colours from the top, out of the "gradients"
    /// picture's column, darker over and under the bracket, and the heights' palette from it.
    fn colour(&mut self) {
        let Some(g) = self.ui.images.get("gradients").cloned() else { return };
        // 0x4ee005 (Ctrl+F): the 256 colours end for end.
        let upside = self.upside;
        let at = |r: usize| {
            if self.colours > GREYS {
                if let Some(own) = &self.own {
                    // Over and under them pure blue and red (0x4ea33f: 0xff and 0xff0000).
                    return match r {
                        0 => [0, 0, 255],
                        257.. => [255, 0, 0],
                        _ if upside => own[r - 1],
                        _ => own[256 - r],
                    };
                }
            }
            let r = if upside { 257 - r.min(257) } else { r };
            let p = g.px[r.min(g.h - 1) * g.w + (self.colours.min(GREYS) * 18 + 4).min(g.w - 1)];
            [p[0], p[1], p[2]]
        };
        let scaled = |c: [u8; 3], k: i32| c.map(|v| ((v as i32 * k + 255) >> 8) as u8);
        let (over, under) = (((1.0 - self.high) * 256.0) as i32, ((1.0 - self.low) * 256.0) as i32);
        let s = if self.shift < 0 { 0x100 - (-self.shift & 0xff) } else { self.shift & 0xff };
        self.ramp = (0..258)
            .map(|r: i32| {
                let i = 0x101 - r;
                if r < over {
                    scaled(at(0), (0x5d + i - 0x32).min(255))
                } else if r > under + 2 {
                    scaled(at(257), (0x5d + i).min(255))
                } else {
                    at(((r + s) % 257).max(1) as usize)
                }
            })
            .collect();
        self.palette = std::array::from_fn(|h| self.ramp[256 - h]);
    }

    /// Draw the 3D view: `full` as at rest, else as while something is held (0x4e0f70: at most
    /// 128 across, without cast shadows). With the Zoom Area's frame, what is in it.
    fn look(&mut self, full: bool) {
        let h = self.coarse(full);
        self.look_at(h, full);
    }

    /// What is in view, with at most 128 heights across while not `full`, Ctrl is held or Realtime
    /// Linking on (0x4e0ff0).
    fn coarse(&self, full: bool) -> Heights {
        let fine = full && !self.follows();
        let h = self.framing(fine);
        if !fine && h.n > 128 { small(&h, 128) } else { h }
    }

    fn framing(&self, full: bool) -> Heights {
        let mut h = self.now.clone();
        if self.framed {
            // As many heights as all of it has (0x4e10b3).
            h = small(&part(&h, self.square()), if full { h.n } else { h.n.min(128) });
        }
        h
    }

    /// 0x4eb120, "Rip To Screen": the 3D view on a grey sheet of the window's size, half again as
    /// high, 4 : 3 and half the window's shorter side tall, until the next click.
    pub fn rip(&mut self, w: usize, h: usize) {
        let full = !self.turning;
        // With Ctrl still held after Ctrl+W, or Realtime Linking, 128 heights across (0x4e0ff0;
        // real/uf1 s11 against s7).
        let ground = self.coarse(full);
        let least = w.min(h) as f64;
        let (wide, tall) = ((least * (256.0 / 192.0) * 0.5) as usize, (least * 0.5) as usize);
        let view = View { wide, tall, height: self.view.height * 1.5, ..self.view };
        let (lo, hi) = self.range();
        let g = Ground { n: ground.n, map: &ground.v, lo, hi, palette: &self.palette };
        let mut sheet = Image { w, h, px: vec![[0x32, 0x32, 0x32, 255]; w * h] };
        let at = (w as i32 / 2 - wide as i32 / 2, h as i32 / 2 - tall as i32 / 2);
        tview::shadow(&mut sheet.px, w, h, at, &view, &g);
        let shot = tview::terrain(&view, &g, full);
        for (i, p) in shot.px.iter().enumerate().filter(|(_, p)| p[3] != 0) {
            let (x, y) = (at.0 + (i % wide) as i32, at.1 + (i / wide) as i32);
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                sheet.px[y as usize * w + x as usize] = *p;
            }
        }
        self.ripped = Some(sheet);
    }

    /// Whether Rip To Screen's picture is up.
    pub fn is_ripped(&self) -> bool {
        self.ripped.is_some()
    }

    /// The editor's keys (0x4ed9a0, table 0x4eef44): what was pressed with Ctrl, or Tab. Whether it
    /// was one of them.
    pub fn key(&mut self, c: &str) -> bool {
        if self.ripped.take().is_some() {
            return true;
        }
        if self.hold.is_some() {
            return false;
        }
        let (lo, hi) = self.range();
        // What the brush paints with afterwards: 0x4eee62, for those that change the heights.
        let mut effect = true;
        match (c, self.mods.ctrl) {
            ("tab", _) if self.mods.shift => {
                self.second = !self.second;
                return true;
            }
            ("tab", _) => {
                self.show_tab((self.tab + 1) % 3);
                return true;
            }
            ("a", true) => {
                (self.low, self.high) = (0.0, 1.0);
                self.colour();
                effect = false;
            }
            ("c", true) => {
                let n = self.now.n;
                let px = (0..n * n).map(|i| (self.now.v[(n - 1 - i / n) * n + i % n] >> 8) as u8).map(|g| [g, g, g, 255]).collect();
                self.ask = Some(Ask::Copy(Image { w: n, h: n, px }));
                return true;
            }
            ("e", true) => {
                self.snapshot();
                if self.mods.shift {
                    self.now.eroded(&mut self.rand, lo, hi);
                } else {
                    self.now.erode(&mut self.rand, None, 1500, 0x18, lo, hi);
                }
            }
            ("f", true) => {
                // 0x4ee005: the ramp's colours end for end.
                self.upside = !self.upside;
                self.colour();
                effect = false;
            }
            ("i", true) => {
                self.snapshot();
                self.now = self.before.plain(Plain::Invert);
            }
            ("l", true) => {
                self.set_level(if self.mods.shift { 68 } else { 0 });
                return true;
            }
            ("n", ctrl) => {
                self.snapshot();
                if self.mods.alt {
                    self.now = self.first.clone();
                } else if ctrl {
                    self.now = self.before.plain(Plain::Zero);
                }
            }
            ("o", true) => {
                self.ask = Some(Ask::Load(2));
                return true;
            }
            ("v", true) => {
                self.ask = Some(Ask::Paste(2));
                return true;
            }
            ("w", true) => {
                self.ask = Some(Ask::Rip);
                return true;
            }
            ("x", true) => {
                // 0x4ee999: all down by the level, or with Shift up.
                self.snapshot();
                let by = 256 + (self.brush.level * 65535.0 * 0.5) as i32;
                let by = if self.mods.shift { by } else { -by };
                self.now.v.iter_mut().for_each(|h| *h = (*h as i32 + by).clamp(0, 0xffff) as u16);
            }
            ("z", true) => {
                if self.undo {
                    std::mem::swap(&mut self.now, &mut self.before);
                }
                effect = false;
            }
            _ => return false,
        }
        if effect {
            self.brush.before = Some(self.before.clone());
            self.brush.effect = Some(self.target.clone());
        }
        // Every tab's small pictures follow here (0x4eedba, 0x4eedc7).
        self.take();
        if self.tab == 2 {
            self.sources[0] = shrink(&self.picture2d(), THUMB, THUMB);
        }
        self.made();
        true
    }

    fn look_at(&mut self, h: Heights, full: bool) {
        let h = if !full && h.n > 128 { small(&h, 128) } else { h };
        let (lo, hi) = self.range();
        self.shot = tview::terrain(&self.view, &Ground { n: h.n, map: &h.v, lo, hi, palette: &self.palette }, full);
        self.shown = (h.v, h.n, lo, hi);
    }

    /// The 3D view follows while something is held: with Ctrl, or Realtime Linking (0x4ed800).
    fn follows(&self) -> bool {
        self.mods.ctrl || self.linked
    }

    fn follow(&mut self) {
        if self.follows() {
            self.look(false);
        }
    }

    /// A new terrain there is to keep: a key can be made of it.
    fn made(&mut self) {
        self.key_all();
        self.look(true);
    }

    fn snapshot(&mut self) {
        self.before = self.now.clone();
        self.undo = true;
    }

    /// One of the Elevation tab's buttons pressed (0x4e4210): what it does in full, in `target`.
    fn aim(&mut self, name: &str) -> Option<How> {
        if name == "elev undo" {
            if self.undo {
                std::mem::swap(&mut self.now, &mut self.before);
                self.made();
            }
            return None;
        }
        self.snapshot();
        let (lo, hi) = self.range();
        let mut t = self.now.clone();
        let rand = &mut self.rand;
        let plain = |op, how| (self.before.plain(op), how);
        let shaped = |op, at_once| How { shape: Some(op), at_once, ..MIX };
        let to = |a, b| How { range: Some((a, b)), ..MIX };
        let (made, how) = match (name, self.second) {
            ("elev new", _) if self.mods.ctrl => (self.first.clone(), to(0, 256)),
            ("elev new", _) => plain(Plain::Zero, to(0, 256)),
            ("elev invert", _) => plain(Plain::Invert, to(0, 256)),
            ("elev erode", _) => {
                // Made and never used; the random numbers are.
                t.erode(rand, None, 1500, 0x18, lo, hi);
                (t, How { repeats: true, ..MIX })
            }
            ("elev fractal", _) => {
                t.fractal(rand);
                (t, to(-256, 256))
            }
            ("elev eroded", _) => {
                t.eroded(rand, lo, hi);
                (t, to(-256, 256))
            }
            ("elev raise lower", _) => plain(Plain::Zero, MIX),
            ("elev sharpening", _) => plain(Plain::Sharpen, How { times: -1, ..MIX }),
            ("elev smoothing", _) => plain(Plain::Smooth, to(0, 256)),
            ("elev gaussian edges", _) => plain(Plain::Gaussian, MIX),
            ("elev square edges", _) => (t, shaped(Shaped::SquareEdges, true)),
            ("elev round edges", _) => (t, shaped(Shaped::RoundEdges, true)),
            ("elev basic noise", _) => (t, shaped(Shaped::BasicNoise, false)),
            ("elev slope noise", _) => {
                t.slope_noise(rand, lo, hi);
                (t, MIX)
            }
            ("elev height noise", _) => {
                t.height_noise(rand);
                (t, MIX)
            }
            ("elev 2 spikes/blob maker", false) => {
                t.spikes(rand);
                (t, to(-0x200, 0x200))
            }
            ("elev 2 spikes/blob maker", true) => (t, shaped(Shaped::BlobMaker, true)),
            ("elev 2 mounds/relief noise", false) => {
                t.mounds(rand, lo, hi);
                (t, to(-256, 256))
            }
            ("elev 2 mounds/relief noise", true) => plain(Plain::Relief, MIX),
            ("elev 2 dampen/raise edges", false) => plain(Plain::Invert, How { times: -1, dampen: true, ..MIX }),
            ("elev 2 dampen/raise edges", true) => (t, shaped(Shaped::RaiseEdges, false)),
            ("elev 2 equalize/subplateaus", false) => plain(Plain::Equalize, MIX),
            ("elev 2 equalize/subplateaus", true) => {
                t.subplateaus(rand, lo, hi);
                (t, MIX)
            }
            ("elev 2 posterize/cross ridge", false) => (t, shaped(if self.mods.alt { Shaped::Mosaic } else { Shaped::Posterize }, false)),
            ("elev 2 posterize/cross ridge", true) => (t, shaped(Shaped::CrossRidge, true)),
            ("elev 2 sawtooth/cross ridge2", false) => {
                t.sawtooth(rand);
                (t, to(-256, 256))
            }
            ("elev 2 sawtooth/cross ridge2", true) => (t, shaped(Shaped::CrossRidge2, true)),
            ("elev 2 subcontours/bubble ridge", false) => {
                t.subcontours(lo, hi);
                (t, to(-64, 256))
            }
            ("elev 2 subcontours/bubble ridge", true) => (t, shaped(Shaped::BubbleRidge, true)),
            _ => return None,
        };
        self.target = made;
        // 0x4e4040: the shaped tools as at the press; with Space one of them needs a way to go.
        if let Some(s) = how.shape {
            let x = match s {
                _ if !self.mods.space => 0,
                Shaped::Posterize => 0x44c,
                Shaped::Mosaic => 10,
                _ => 1,
            };
            self.target = self.before.shaped(&mut self.rand, s, x, 0);
        }
        Some(how)
    }

    /// The target as a click alone makes it.
    fn in_full(&self, how: &How) -> Heights {
        if how.dampen {
            let (lo, hi) = self.range();
            Heights::blend(&self.before, &self.target, -0x40, lo, hi)
        } else {
            self.target.clone()
        }
    }

    fn press_op(&mut self, name: &str, x: i32, y: i32) {
        let Some(how) = self.aim(name) else { return };
        // Space: for the brush to paint, the terrain stays (0x4e2f..).
        if self.mods.space {
            self.brush.mode = 1;
            self.brush.effect = Some(self.in_full(&how));
            self.brush.before = Some(self.before.clone());
            // Its light stays on (real/uf6 s15 and on).
            self.stuck = Some(name.to_string());
            return;
        }
        if self.stuck.as_deref() == Some(name) {
            self.stuck = None;
        }
        if how.at_once {
            self.now = self.target.clone();
            self.follow();
        }
        self.hold = Some(Hold::Op { how, from: (x, y), last: None });
        if how.repeats {
            self.tick();
        }
    }

    fn drag_op(&mut self, how: How, dx: i32, dy: i32) {
        let (lo, hi) = self.range();
        let k = how.range.map_or(dx, |r| dx.clamp(r.0, r.1)) * how.times;
        self.now = match how.shape {
            Some(s) => self.before.shaped(&mut self.rand, s, dx, dy),
            None => Heights::blend(&self.before, &self.target, k, lo, hi),
        };
        self.follow();
    }

    /// The button is up again: a click alone does it in full, and it is the brush's effect now.
    fn end_op(&mut self, how: How, moved: bool) {
        if !moved && !how.repeats {
            self.now = self.in_full(&how);
        }
        self.brush.before = Some(self.before.clone());
        self.brush.effect = Some(self.now.clone());
        self.made();
    }

    /// Whether `tick` has something to do.
    pub fn ticks(&self) -> bool {
        self.opening > 0
            || self.turning
            || match &self.hold {
                Some(Hold::Op { how, .. }) => how.repeats,
                Some(Hold::Smooth) => true,
                Some(Hold::Turn { .. }) => self.mods.ctrl || self.mods.shift,
                _ => false,
            }
    }

    /// What goes on by itself: the opening turn (0x4dd890), Auto Rotate (0x4dd7e0: 0.15714 at most
    /// every five sixtieths of a second), and what repeats while the button is held.
    pub fn tick(&mut self) -> bool {
        if self.opening > 0 {
            self.opening -= 1;
            let done = 41.0 - self.opening as f64;
            let end = View::default();
            self.view = View { height: end.height * (done / 40.0).min(1.0), yaw: std::f64::consts::PI + (end.yaw - std::f64::consts::PI) * (done / 41.0), ..end };
            self.look(self.opening == 0);
            return true;
        }
        let (lo, hi) = self.range();
        match self.hold.take() {
            Some(Hold::Op { how, from, last }) if how.repeats => {
                self.now.erode(&mut self.rand, None, 500, 0x18, lo, hi);
                self.follow();
                self.hold = Some(Hold::Op { how, from, last });
            }
            Some(Hold::Smooth) => {
                smooth(&mut self.curve);
                self.draw_curve();
                self.curve_follows();
                self.hold = Some(Hold::Smooth);
            }
            Some(Hold::Turn { press, last }) => {
                self.turn(press, last, last);
                self.hold = Some(Hold::Turn { press, last });
            }
            h => {
                self.hold = h;
                if !self.turning || self.last_turn.is_some_and(|t| t.elapsed().as_millis() < 84) {
                    return false;
                }
                self.last_turn = Some(std::time::Instant::now());
                if let Some(s) = &self.ripped {
                    let (w, h) = (s.w, s.h);
                    self.view.yaw += 0.15714 * 0.5;
                    self.rip(w, h);
                } else {
                    self.view.yaw += 0.15714;
                    self.look(false);
                }
            }
        }
        true
    }

    /// 0x4e0c30: the pointer turns and tilts; with Ctrl it goes on turning, with Shift growing or
    /// shrinking, with both rising or sinking, for as long as it is held.
    fn turn(&mut self, press: (i32, i32), last: (i32, i32), now: (i32, i32)) {
        let (v, up) = (&mut self.view, now.1 <= press.1);
        match (self.mods.ctrl, self.mods.shift) {
            (true, true) => v.height = (v.height + if up { 0.5 } else { -0.5 }).max(0.1),
            (false, true) => v.size = (v.size + if up { -0.02 } else { 0.02 }).max(0.1),
            (ctrl, false) => {
                v.yaw += if ctrl { if now.0 > press.0 { 0.31428 } else { -0.31428 } } else { (now.0 - last.0) as f64 * 0.017495556f32 as f64 };
                let t = v.tilt + (now.1 - last.1) as f64 * 0.0174956 / 3.0;
                if (0.1..=1.4746).contains(&t) {
                    v.tilt = t;
                }
            }
        }
        self.look(false);
    }

    fn elem_at(&self, x: i32, y: i32) -> Option<String> {
        let own = ["elev ", "filter ", "pictures "];
        self.ui
            .elements
            .iter()
            .find(|e| {
                let n = e.name.as_str();
                let panel = own.iter().position(|p| n.starts_with(p)).or((n == "image dest").then_some(2));
                let d = if panel.is_some() { PANEL } else { (0, 0) };
                let not = n.ends_with("background") || n.ends_with("panel") || n.starts_with("terrain editor") || n.starts_with("gradients") || matches!(n, "crop item" | "time controls" | "image src0" | "image src1");
                !not && panel.is_none_or(|p| p == self.tab) && e.rect.contains(x - d.0, y - d.1)
            })
            .map(|e| e.name.clone())
    }

    /// The element's corner in the editor.
    fn corner(&self, name: &str) -> (i32, i32) {
        let d = if ["elev ", "filter ", "pictures ", "image "].iter().any(|p| name.starts_with(p)) { PANEL } else { (0, 0) };
        self.ui.elements.iter().find(|e| e.name == name).map_or((0, 0), |e| (d.0 + e.rect.left, d.1 + e.rect.top))
    }

    fn menu(&mut self, owner: &'static str, items: &[&str], ticks: Vec<usize>, x: i32, y: i32) {
        self.ask = Some(Ask::Menu { owner, items: items.iter().map(|s| s.to_string()).collect(), ticks, x, y });
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        if self.ripped.take().is_some() {
            self.look(true);
            return LabResult::Redraw;
        }
        for (r, ok) in [(OK, true), (CANCEL, false)] {
            if inside(r, x, y) || self.time.as_ref().and_then(|t| t.hit(x, y - TC_Y)) == Some(if ok { "ok" } else { "cancel" }) {
                if !reborn_core::envflag::flag("REBORN_OK_ONPRESS") {
                    self.lit = Some((if ok { "ok" } else { "cancel" }, 256));
                    self.hold = Some(Hold::Shut(ok));
                    return LabResult::Redraw;
                }
                return if ok { LabResult::Ok } else { LabResult::Cancel };
            }
        }
        if let Some(n) = self.time.as_ref().and_then(|t| t.hit(x, y - TC_Y)) {
            self.lit = None;
            match n {
                "time options" => self.menu("mat time", &["Animation Setup...", "-", "Ticker Marks>"], Vec::new(), x, y),
                "scrubber" | "guideline" => {
                    self.time.as_ref().map(|t| t.used("scrubber"));
                    self.hold = Some(Hold::Scrub { x });
                }
                n => {
                    self.lit = Some((n, 256));
                    self.time.as_ref().map(|t| t.used(n));
                    self.hold = Some(if matches!(n, "next" | "prev") { Hold::Step } else { Hold::Button });
                    self.ask = Some(Ask::Time(n));
                }
            }
            return LabResult::Redraw;
        }
        if self.opening > 0 {
            // A press ends the opening turn.
            self.opening = 0;
            self.view = View::default();
            self.look(true);
        }
        let Some(name) = self.elem_at(x, y) else { return LabResult::None };
        let at = self.corner(&name);
        let (ex, ey) = (x - at.0, y - at.1);
        self.pressed = Some(name.clone());
        self.hold = Some(Hold::Button);
        match name.as_str() {
            "2d preview" => self.press_view(ex, ey),
            "3d preview" => {
                // Nothing is drawn before the pointer moves (0x4e0d59; real/tec s5).
                self.hold = Some(Hold::Turn { press: (x, y), last: (x, y) });
            }
            "elev filtering tab" | "pictures filtering tab" => self.show_tab(1),
            "elev pictures tab" | "filter pictures tab" => self.show_tab(2),
            "filter elevation tab" | "pictures elevation tab" => self.show_tab(0),
            "elev switch" => self.second = !self.second,
            "elev picture" => self.ask = Some(Ask::Load(2)),
            n if n.starts_with("elev ") => self.press_op(n, x, y),
            "brush size" => self.hold = Some(Hold::Dial { k: 0, x }),
            "brush hard" => self.hold = Some(Hold::Dial { k: 1, x }),
            "brush flow" => self.hold = Some(Hold::Dial { k: 2, x }),
            "level control" => {
                // Only on its way (0x4ebe40): a click alone leaves it.
                self.hold = Some(Hold::Level { y: ey });
            }
            "bracket area" => self.press_bracket(ex, ey),
            "color map icon" => {
                // 0x4ec8d0: the ball back to greys, the rest the strip of colour maps.
                if (15..=26).contains(&ex) && (13..=24).contains(&ey) {
                    self.colours = GREYS;
                    self.colour();
                    self.wear();
                    self.look(true);
                } else {
                    // 0x4ecb00: the strip has no column for the terrain's own.
                    self.colours = self.colours.min(GREYS);
                    self.strip = true;
                    self.hold = Some(Hold::Strip { x, at: self.colours as i32 * 18 });
                }
            }
            "on" | "off" => {
                self.framed = name == "on";
                self.look(true);
            }
            "crop" | "fit" if self.framed => {
                self.snapshot();
                self.now = cropped(&self.before, self.square(), name == "fit");
                self.made();
            }
            "resolution popup" => {
                const SIZES: [&str; 7] = ["16 - very coarse", "32 - coarse", "64 - simple", "128 - normal", "256 - fine", "512 - ultra-fine", "1024 - massive resolution"];
                let mut items = SIZES.to_vec();
                items.extend(["-", "!Unify Timeline"]);
                let mut ticks: Vec<usize> = (0..7).filter(|k| 16 << k == self.now.n).collect();
                ticks.extend(self.unify.then_some(8));
                self.menu("terrain resolution", &items, ticks, x, y);
            }
            "terrain options" => {
                let ticks = [(self.turning, 0), (self.linked, 4), (self.outline, 5)].into_iter().filter_map(|(on, k)| on.then_some(k)).collect();
                self.menu("terrain view options", &["Auto Rotate", "-", "Rip To Screen  Ctrl+W", "-", "Realtime Linking", "Visible Brush"], ticks, x, y);
            }
            "brush behavior popup" | "brush behavior text" => self.menu("terrain brush", &BEHAVIOURS, vec![self.brush.mode], x, y),
            "hf options" => {
                let ticks = [(self.solid, 0), (self.smoothed, 1), (self.keep_gradient, 2)].into_iter().filter_map(|(on, k)| on.then_some(k)).collect();
                self.menu("terrain options", &["Solid", "Smooth", "Keep Gradient"], ticks, x, y);
            }
            "filter reset" => {
                self.curve = straight();
                self.draw_curve();
                self.curve_follows();
            }
            "filter smooth" => {
                self.hold = Some(Hold::Smooth);
                self.tick();
            }
            "filter apply" => {
                self.snapshot();
                // The second picture is made of the 2D view as it was before (0x4e69f8, then
                // 0x4e6a7a; real/uf8 s13).
                self.take();
                self.now = self.filtered(&self.before);
                self.made();
            }
            "filter options" => self.menu("terrain filter", &["Apply Vertical", "Apply Horizontal", "Apply Vertical Add", "Apply Horizontal Add"], vec![], x, y),
            "filter src image" => {
                self.hold = Some(Hold::Curve { last: (ex, ey) });
                self.bend((ex, ey), (ex + 1, ey + 1));
            }
            "filter dest image" => {
                self.hold = Some(Hold::Filtered);
                let mut h = self.now.clone();
                h.resize(128);
                let h = self.filtered(&h);
                self.look_at(h, false);
            }
            n if n.starts_with("filter ") => {
                if let Ok(k) = n[7..].parse() {
                    self.preset(k);
                }
            }
            "pictures load src0" => self.ask = Some(Ask::Load(0)),
            "pictures load src1" => self.ask = Some(Ask::Load(1)),
            "pictures copy src0" => self.ask = Some(Ask::Copy(self.sources[0].clone())),
            "pictures copy src1" => self.ask = Some(Ask::Copy(self.sources[1].clone())),
            "pictures paste src0" => self.ask = Some(Ask::Paste(0)),
            "pictures paste src1" => self.ask = Some(Ask::Paste(1)),
            "pictures options" => self.menu("terrain pictures", &["Blend", "Minimum", "Subtract", "Add", "Pict Blend"], vec![self.combine - 1], x, y),
            "pictures blend" | "image dest" => self.hold = Some(Hold::Amount { x }),
            "pictures apply" => {
                // 0x4e774b: no snapshot is taken here, Undo goes back to the one before.
                let n = self.now.n;
                // Smoothly made larger (0x4e7cc8; real/uf9 s17).
                let [a, b] = [0, 1].map(|k| shrink(self.loaded[k].as_ref().unwrap_or(&self.sources[k]), n, n));
                let mut p = self.combined(&a, &b);
                grey(&mut p);
                self.now = heights_of(&p, n);
                self.made();
            }
            _ => {}
        }
        LabResult::Redraw
    }

    fn show_tab(&mut self, k: usize) {
        self.tab = k;
        self.take();
        self.draw_curve();
        if k == 2 {
            // 0x4dff70: the 2D view for the first source, white for the second.
            self.sources = [shrink(&self.picture2d(), THUMB, THUMB), Image { w: THUMB, h: THUMB, px: vec![[255; 4]; THUMB * THUMB] }];
            self.loaded = [None, None];
        }
    }

    fn set_level(&mut self, y: i32) {
        self.brush.level = (y as f64 / 68.0).clamp(0.0, 1.0);
        self.brush.value = ((1.0 - self.brush.level) * 65535.0) as i32;
    }

    /// 0x4ebff0: right of x 12 the bracket (Alt: all heights again), left of it the ramp's colours
    /// shifted (Alt: back).
    fn press_bracket(&mut self, x: i32, y: i32) {
        let h = BRACKET.3 - BRACKET.1;
        self.hold = Some(if x > 12 {
            if self.mods.alt {
                (self.low, self.high) = (0.0, 1.0);
                Hold::Button
            } else {
                let (t, near) = ((1.0 - y as f64 / h as f64).clamp(0.0, 1.0), (self.high - self.low) * 0.1);
                Hold::Bracket { part: if t < self.low + near { 2 } else if t > self.high - near { 1 } else { 3 }, y }
            }
        } else if self.mods.alt {
            self.shift = 0;
            Hold::Button
        } else {
            Hold::Ramp { y }
        });
        self.colour();
        if matches!(self.hold, Some(Hold::Button)) {
            self.look(true);
        }
    }

    fn drag_bracket(&mut self, part: u8, dy: i32) {
        if dy == 0 {
            return;
        }
        // The share of a pixel is an f32 (0x4ec09c).
        let d = -dy as f64 * (1.0 / (BRACKET.3 - BRACKET.1) as f64) as f32 as f64;
        const LEAST: f64 = 0.069f32 as f64;
        match part {
            1 => self.high = (self.high + d).max(self.low + LEAST).min(1.0),
            2 => self.low = (self.low + d).max(0.0).min(self.high - LEAST),
            // Both, as far as the one in front can go (0x4ec3d8, 0x4ec446).
            _ if d > 0.0 => {
                let was = self.high;
                self.high = (self.high + d).min(1.0);
                self.low += self.high - was;
            }
            _ => {
                let was = self.low;
                self.low = (self.low + d).max(0.0);
                self.high += self.low - was;
            }
        }
    }

    /// The 2D view pressed (0x4e0220): the frame if it is hit, else the brush.
    fn press_view(&mut self, x: i32, y: i32) {
        if self.mods.space {
            // The height under it, painted at once around it (0x4e0220 does not ask for Space; the
            // dab in real/uf6's save).
            self.pick(x, y);
        }
        if let Some(part) = self.frame_part(x, y) {
            self.hold = Some(Hold::Frame { part, last: (x, y) });
            return;
        }
        self.snapshot();
        let n = self.now.n as i32;
        let (gx, gy) = (x * n / VIEW2D.2, y * n / VIEW2D.2);
        if self.brush.mode != 3 {
            let gy = n - gy;
            self.brush.stroke(&mut self.now, self.mods.alt, (gx, gy), ((gx + 1).min(n), gy));
            // The 3D view shows the first dab (real/te6 s9) and stands until the button is up;
            // where it follows, in the way it does that (0x4e043c; real/uf5 s21).
            self.look(!self.follows());
            self.hold = Some(Hold::Paint { last: (x, y), at: (gx, gy), line: None });
        } else {
            self.hold = Some(Hold::Paint { last: (x, y), at: (gx, gy), line: None });
        }
    }

    /// 0x4e04e1: a stroke on, once the pointer is more than 4 pixels away.
    fn paint_to(&mut self, last: (i32, i32), at: (i32, i32), mut line: Option<u8>, (mut x, mut y): (i32, i32)) {
        let (dx, dy) = (x - last.0, y - last.1);
        if dx * dx + dy * dy <= 16 {
            self.hold = Some(Hold::Paint { last, at, line });
            return;
        }
        if self.mods.shift {
            // 0x4e0100: along, across, or one of the two diagonals, as it began.
            let l = *line.get_or_insert(if dy.abs() < 3 { 0 } else if dx.abs() < 3 { 1 } else if (dx > 0) != (dy > 0) { 2 } else { 3 });
            match l {
                0 => y = last.1,
                1 => x = last.0,
                2 => y = last.1 + if dx > 0 { -dx.abs() } else { dx.abs() },
                _ => y = last.1 + dx,
            }
        } else {
            line = None;
        }
        let n = self.now.n as i32;
        let (gx, gy) = (x * n / VIEW2D.2, y * n / VIEW2D.2);
        let to = if self.brush.mode == 3 {
            let (lo, hi) = self.range();
            self.now.erode(&mut self.rand, Some((gx, gy)), 100, 0x18, lo, hi);
            (gx, gy)
        } else {
            self.brush.stroke(&mut self.now, self.mods.alt, (gx, n - gy), at);
            (gx, n - gy)
        };
        self.follow();
        self.hold = Some(Hold::Paint { last: (x, y), at: to, line });
    }

    /// Space over the 2D view (0x4dd004): the brush paints the height under the pointer.
    fn pick(&mut self, x: i32, y: i32) {
        let n = self.now.n as i32;
        let (gx, gy) = (x * n / VIEW2D.2, n - y * n / VIEW2D.2);
        let h = self.now.v[(gy.clamp(0, n - 1) * n + gx.clamp(0, n - 1)) as usize] as i32;
        self.brush.level = if self.mods.alt { h } else { 0xffff - h } as f64 / 65535.0;
        self.brush.value = ((1.0 - self.brush.level) * 65535.0) as i32;
    }

    /// The part of the frame there: 5 pixels along its edges (0x4dd299).
    fn frame_part(&self, x: i32, y: i32) -> Option<u8> {
        let (l, t, r, b) = self.frame;
        if !self.framed || x < l || x > r || y < t || y > b {
            return None;
        }
        match (x < l + 5, x > r - 5, y < t + 5, y > b - 5) {
            (true, _, true, _) => Some(4),
            (_, true, true, _) => Some(3),
            (true, _, _, true) => Some(5),
            (_, true, _, true) => Some(2),
            (false, false, false, false) => None,
            _ => Some(1),
        }
    }

    fn drag_frame(&mut self, part: u8, last: (i32, i32), (x, y): (i32, i32)) {
        let n = VIEW2D.2;
        let (mut l, mut t, mut r, mut b) = self.frame;
        if part == 1 {
            let (dx, dy) = ((x - last.0).clamp(-l, n - r), (y - last.1).clamp(-t, n - b));
            self.frame = (l + dx, t + dy, r + dx, b + dy);
            return;
        }
        let (x, y) = (x.clamp(0, n), y.clamp(0, n));
        let side = match part {
            2 => (x - l).min(y - t),
            3 => (x - l).min(b - y),
            4 => (r - x).min(b - y),
            _ => (r - x).min(y - t),
        };
        if side < 20 {
            return;
        }
        if part == 2 || part == 3 { r = l + side } else { l = r - side }
        if part == 2 || part == 5 { b = t + side } else { t = b - side }
        self.frame = (l, t, r, b);
    }

    /// The frame on the heights, made square (0x4e0040).
    fn square(&self) -> Rect {
        let n = self.now.n as i32;
        let on = |v: i32| v.clamp(0, VIEW2D.2) * n / VIEW2D.2;
        // Rows count from below.
        let (l, low, mut r, mut top) = (on(self.frame.0), n - on(self.frame.3), on(self.frame.2), n - on(self.frame.1));
        while r - l != top - low {
            if r - l > top - low { r -= 1 } else { top -= 1 }
        }
        (l, n - top, r, n - low)
    }

    fn filtered(&self, h: &Heights) -> Heights {
        let (lo, hi) = self.range();
        let mut out = h.clone();
        out.curve(&self.curve, 1, lo, hi);
        out
    }

    /// The curve was changed: with Ctrl or Realtime Linking the 3D view shows what it does.
    fn curve_follows(&mut self) {
        self.take();
        if self.follows() {
            let mut h = self.now.clone();
            h.resize(128);
            let h = self.filtered(&h);
            self.look_at(h, false);
        }
    }

    /// 0x50ad50: a curve from the "ramp k" picture, its rows up, twice smoothed.
    fn preset(&mut self, k: usize) {
        let Some(img) = self.ui.images.get(&format!("ramp {k}")).cloned() else { return };
        for y in 0..128 {
            // The pictures are 128 by 4: a curve lies along their first row.
            let p = if img.h >= 128 { img.px[y * img.w] } else { img.px[y.min(img.w - 1)] };
            self.curve[y] = (p[0] as u16) << 8;
        }
        smooth(&mut self.curve);
        smooth(&mut self.curve);
        self.draw_curve();
        self.curve_follows();
    }

    /// 0x4e5861: the curve drawn from the last place to this: every column from the left one up to
    /// but not with the right one.
    fn bend(&mut self, a: (i32, i32), b: (i32, i32)) {
        for x in a.0.min(b.0).clamp(0, 128)..a.0.max(b.0).clamp(0, 128) {
            let f = (x - a.0) as f64 / (b.0 - a.0) as f64;
            let y = (a.1 as f64 + (b.1 - a.1) as f64 * f).clamp(0.0, 127.0) as i32;
            self.curve[x as usize] = ((127 - y) << 9) as u16;
            self.tops[x as usize] = y as usize;
        }
        self.curve_follows();
    }

    /// Half the 2D view for the Filtering tab's second picture: when the tab opens and when the
    /// curve changes, and of what was there when Apply is pressed.
    fn take(&mut self) {
        let all = self.bytes();
        self.taken = (0..128 * 128).map(|i| all[i / 128 * 2 * 256 + i % 128 * 2]).collect();
    }

    /// The curve's picture anew (0x50a7b0): rows of grey over each column.
    fn draw_curve(&mut self) {
        self.tops = std::array::from_fn(|x| ((1.0 - self.curve[x * 127 / 128] as f64 * 1.0 / 65535.0) * 128.0) as usize);
    }

    /// 0x4e7d20: each colour of the first by `a`, of the second by `b`, 256 in all.
    fn combined(&self, s0: &Image, s1: &Image) -> Image {
        let k = self.amount;
        let (a, b) = ((256 - k) as f64 / 256.0, k as f64 / 256.0);
        let px = s0
            .px
            .iter()
            .zip(&s1.px)
            .map(|(p, q)| {
                let c = |i: usize| {
                    let (x, y) = (p[i] as f64, q[i] as f64);
                    match self.combine {
                        2 => (x.min(y) * b + y * a) as u8,
                        3 => ((y * b - x * a) as i32).clamp(0, 255) as u8,
                        4 => ((x * a + y * b) as i32).clamp(0, 255) as u8,
                        _ => ((p[i] as i32 * (256 - k) + q[i] as i32 * k) >> 8).min(255) as u8,
                    }
                };
                [c(0), c(1), c(2), 255]
            })
            .collect();
        Image { w: s0.w, h: s0.h, px }
    }

    pub fn motion(&mut self, x: i32, y: i32) -> LabResult {
        let view = (x - VIEW2D.0, y - VIEW2D.1);
        let over = (view.0 >= 0 && view.1 >= 0 && view.0 < VIEW2D.2 && view.1 < VIEW2D.2).then_some(view);
        let mut r = if over != self.over { LabResult::Redraw } else { LabResult::None };
        self.over = over;
        if self.hold.is_none() {
            let lit = self.time.as_ref().and_then(|t| t.hover_at(x, y - TC_Y)).map(|n| (n, 128));
            if lit != self.lit {
                self.lit = lit;
                r = LabResult::Redraw;
            }
        }
        let Some(hold) = self.hold.take() else {
            if let (true, Some(v)) = (self.mods.space, over) {
                self.pick(v.0, v.1);
            }
            return r;
        };
        let at = |t: &TerrainEd, n: &str| {
            let c = t.corner(n);
            (x - c.0, y - c.1)
        };
        match hold {
            Hold::Op { how, from, mut last } => {
                // The first two pixels do not count (0x4e3046).
                let d = x - from.0;
                if !how.repeats && last != Some(d) && (last.is_some() || d.abs() > 2) {
                    last = Some(d);
                    self.drag_op(how, d, y - from.1);
                    r = LabResult::Redraw;
                }
                self.hold = Some(Hold::Op { how, from, last });
            }
            Hold::Paint { last, at, line } => {
                self.paint_to(last, at, line, view);
                r = LabResult::Redraw;
            }
            Hold::Frame { part, last } => {
                self.drag_frame(part, last, view);
                self.follow();
                self.hold = Some(Hold::Frame { part, last: view });
                r = LabResult::Redraw;
            }
            Hold::Turn { press, last } => {
                self.turn(press, last, (x, y));
                self.hold = Some(Hold::Turn { press, last: (x, y) });
                r = LabResult::Redraw;
            }
            Hold::Dial { k, x: from } => {
                // One state for 5 pixels and more (0x4e8c78).
                let d = x - from;
                let most = [9, 9, 11][k];
                let step = if d <= -5 { -1 } else if d > 5 { 1 } else { 0 };
                if step != 0 {
                    self.brush.dials[k] = (self.brush.dials[k] as i32 + step).clamp(0, most) as usize;
                    r = LabResult::Redraw;
                }
                self.hold = Some(Hold::Dial { k, x: if step != 0 { x } else { from } });
            }
            Hold::Level { y: was } => {
                let y = at(self, "level control").1;
                if y != was {
                    self.set_level(y);
                    r = LabResult::Redraw;
                }
                self.hold = Some(Hold::Level { y });
            }
            Hold::Bracket { part, y: from } => {
                self.drag_bracket(part, y - BRACKET.1 - from);
                self.colour();
                self.follow();
                self.hold = Some(Hold::Bracket { part, y: y - BRACKET.1 });
                r = LabResult::Redraw;
            }
            Hold::Ramp { y: from } => {
                self.shift -= y - BRACKET.1 - from;
                self.colour();
                self.follow();
                self.hold = Some(Hold::Ramp { y: y - BRACKET.1 });
                r = LabResult::Redraw;
            }
            Hold::Strip { x: from, at } => {
                let at = (at + x - from).clamp(0, GREYS as i32 * 18);
                self.colours = (at / 18) as usize;
                self.hold = Some(Hold::Strip { x, at });
                r = LabResult::Redraw;
            }
            Hold::Scrub { x: from } => {
                if x != from {
                    self.ask = Some(Ask::Scrub(x - from));
                    r = LabResult::Redraw;
                }
                self.hold = Some(Hold::Scrub { x });
            }
            Hold::Curve { last } => {
                let to = at(self, "filter src image");
                self.bend(last, to);
                self.hold = Some(Hold::Curve { last: to });
                r = LabResult::Redraw;
            }
            Hold::Amount { x: from } => {
                self.amount = (((x - from) as f64 * 0.5 + self.amount as f64) as i32).clamp(0, 256);
                self.hold = Some(Hold::Amount { x });
                r = LabResult::Redraw;
            }
            h => self.hold = Some(h),
        }
        r
    }

    pub fn release(&mut self, _x: i32, _y: i32) -> LabResult {
        self.pressed = None;
        self.lit = None;
        match self.hold.take() {
            None => return LabResult::None,
            Some(Hold::Shut(ok)) => return if ok { LabResult::Ok } else { LabResult::Cancel },
            Some(Hold::Op { how, last, .. }) => self.end_op(how, last.is_some()),
            Some(Hold::Paint { .. }) => self.made(),
            Some(Hold::Frame { .. } | Hold::Turn { .. } | Hold::Filtered | Hold::Curve { .. } | Hold::Smooth) => self.look(true),
            // The time has moved: at rest again (0x4ef190, 7: 0x4dd790; real/uli s11, real/ulj s11).
            Some(Hold::Scrub { .. } | Hold::Step) => self.look(true),
            Some(Hold::Bracket { .. } | Hold::Ramp { .. }) => {
                self.key_all();
                self.look(true);
            }
            Some(Hold::Strip { .. }) => {
                self.strip = false;
                self.colour();
                self.wear();
                self.look(true);
            }
            Some(Hold::Dial { k, .. }) => {
                let r = if k == 0 { (self.brush.dials[0] as i32 + 1) * 5 } else { self.brush.r };
                self.brush.shape(r);
            }
            Some(_) => {}
        }
        LabResult::Redraw
    }

    /// An item of one of the editor's menus.
    pub fn choose(&mut self, owner: &str, item: &str) {
        match (owner, item) {
            ("terrain resolution", _) => {
                if let Some(n) = item.split(' ').next().and_then(|n| n.parse().ok()) {
                    // 0x5573e0; the frame as at first. There is no going back but to the terrain
                    // before the last tool.
                    self.now.resize(n);
                    self.frame = (50, 50, 100, 100);
                    // The key stays as it is (real/tea s7).
                    self.look(true);
                }
            }
            ("terrain brush", _) => self.brush.mode = BEHAVIOURS.iter().position(|b| *b == item).unwrap_or(0),
            ("terrain filter", _) => {
                let mode = ["Apply Vertical", "Apply Horizontal", "Apply Vertical Add", "Apply Horizontal Add"].iter().position(|i| *i == item).unwrap_or(0);
                self.snapshot();
                let (lo, hi) = self.range();
                self.now.curve(&self.curve, 5 + mode as i32, lo, hi);
                self.made();
            }
            ("terrain pictures", _) => self.combine = 1 + ["Blend", "Minimum", "Subtract", "Add", "Pict Blend"].iter().position(|i| *i == item).unwrap_or(0),
            (_, i) if i.starts_with("Rip To Screen") => self.ask = Some(Ask::Rip),
            (_, "Auto Rotate") => self.turning = !self.turning,
            (_, "Realtime Linking") => self.linked = !self.linked,
            (_, "Visible Brush") => self.outline = !self.outline,
            (_, "Solid") => self.solid = !self.solid,
            (_, "Smooth") => self.smoothed = !self.smoothed,
            (_, "Keep Gradient") => {
                self.keep_gradient = !self.keep_gradient;
                // 0x4ea93c: turned on with Auto-Key on, the gradient gets a key (real/ufa s7).
                if self.keep_gradient {
                    self.key_all();
                }
            }
            _ => {}
        }
    }

    /// The menus the editor opens.
    pub fn owns(owner: &str) -> bool {
        owner.starts_with("terrain ")
    }

    /// A picture for the Pictures tab's first or second, or (2) for the terrain itself (0x4deff0).
    pub fn set_source(&mut self, k: usize, img: &Image) {
        if k == 2 {
            self.snapshot();
            let mut p = img.clone();
            grey(&mut p);
            self.now = heights_of(&p, self.now.n);
            self.made();
        } else {
            self.sources[k.min(1)] = shrink(img, THUMB, THUMB);
            self.loaded[k.min(1)] = Some(img.clone());
        }
    }

    pub fn field(&self) -> HeightField {
        HeightField { res: self.now.n, h: self.now.v.iter().map(|&v| v as f32 / 65535.0).collect() }
    }

    /// The bracket as the terrain keeps it (0x4e1c60): a little over both ends when it is all.
    pub fn clip(&self) -> (f32, f32) {
        (if self.low.abs() < 1e-10 { -0.00001 } else { self.low as f32 }, if (self.high - 1.0).abs() < 1e-10 { 1.00001 } else { self.high as f32 })
    }

    /// The bracket is still what this terrain's was.
    pub fn untouched_clip(&self, was: (f32, f32)) -> bool {
        self.low == whole(was.0) && self.high == whole(was.1)
    }

    /// "Solid" and "Smooth" (0x4ea820).
    pub fn set_kind(&mut self, solid: bool, smooth: bool) {
        (self.solid, self.smoothed) = (solid, smooth);
    }

    pub fn kind(&self) -> (bool, bool) {
        (self.solid, self.smoothed)
    }

    /// The terrain's own gradient and its shift, as it opens (0x4e1923).
    pub fn set_gradient(&mut self, g: Option<&([[u8; 3]; 256], i32)>) {
        let Some((colours, shift)) = g else { return };
        (self.own, self.worn) = (Some(*colours), Some(*colours));
        (self.colours, self.shift, self.keep_gradient) = (GREYS + 1, *shift, true);
        // The ramp's last row stays as the opening grey left it (real/ufa s22).
        self.colour();
        self.look(true);
    }

    /// 0x5587c0: the edited terrain gets the colours chosen, and a key for them.
    fn wear(&mut self) {
        let Some(g) = self.ui.images.get("gradients") else { return };
        let (upside, x) = (self.upside, (self.colours.min(GREYS) * 18 + 4).min(g.w - 1));
        self.worn = Some(std::array::from_fn(|i| {
            let p = g.px[(if upside { 1 + i } else { 256 - i }).min(g.h - 1) * g.w + x];
            [p[0], p[1], p[2]]
        }));
        self.key_all();
    }

    /// The gradient it leaves the terrain with "Keep Gradient" on (0x4e1d89..0x4e1e02): its shift
    /// turned round, the low byte of its size with its sign.
    pub fn gradient(&self) -> Option<([[u8; 3]; 256], i32)> {
        let turned = -self.shift;
        self.keep_gradient.then_some(self.worn?).map(|g| (g, (turned.abs() & 0xff) * turned.signum()))
    }

    pub fn changed(&self) -> bool {
        self.now != self.first || self.keys != self.had
    }

    /// The terrain's keys and the document's time, as it opens.
    pub fn set_keys(&mut self, keys: Keys, at: f64) {
        (self.had, self.keys, self.at) = (keys.clone(), keys, at);
    }

    /// What is edited, as a key holds it: the ends as they are, 1 and not 1.00001 (real/uf2).
    fn all(&self) -> Now {
        Now { shift: self.shift, heights: self.now.clone(), gradient: self.worn, low: self.low, high: self.high }
    }

    /// With Auto-Key on a key for all of the terrain's own at this time (0x4ef480, 0x4f3050).
    fn key_all(&mut self) {
        if self.auto_key {
            self.keys.set(self.at, &self.all());
        }
    }

    /// The plus and minus buttons (0x4ef190): keys here, or, with the minus one, none here (Shift:
    /// none at all).
    pub fn key_button(&mut self, add: bool) {
        match add {
            true => self.keys.set(self.at, &self.all()),
            false if self.mods.shift => self.keys.clear(),
            false => self.keys.unset(self.at),
        }
    }

    /// The document's time has moved (0x4ef060): the terrain as its keys have it there, and the 3D
    /// view as while something is held (real/ulh s5).
    pub fn at_time(&mut self, t: f64) {
        self.at = t;
        if !self.keys.is_empty() {
            let n = self.keys.at(t, &self.all());
            (self.now, self.shift, self.worn) = (n.heights, n.shift, n.gradient);
            (self.low, self.high) = (n.low, n.high);
            self.colour();
        }
        self.look(false);
    }

    pub fn time(&self) -> f64 {
        self.at
    }

    /// Script hooks: a click on an element, a dab, and the frame's part cut out (hundredths of the
    /// view, up from its bottom).
    pub fn run(&mut self, name: &str) {
        let (x, y) = self.corner(name);
        if name == "crop" || name == "fit" {
            self.framed = true;
        }
        self.press(x + 1, y + 1);
        self.release(x + 1, y + 1);
    }

    pub fn paint(&mut self, u: f32, v: f32, other: bool) {
        self.mods.alt = other;
        let at = ((u * 256.0) as i32, 255 - (v * 256.0) as i32);
        self.press_view(at.0, at.1);
        self.release(0, 0);
        self.mods.alt = false;
    }

    pub fn crop_to(&mut self, u0: f32, v0: f32, u1: f32, v1: f32) {
        let on = |v: f32| (v * 256.0) as i32;
        self.frame = (on(u0), 256 - on(v1), on(u1), 256 - on(v0));
        self.run("crop");
        self.framed = false;
        self.look(true);
    }

    /// The 2D view's heights' high bytes (0x557720), from the last row down.
    fn bytes(&self) -> Vec<u8> {
        let (n, m, h) = (self.now.n, VIEW2D.2 as usize, &self.now.v);
        let mut out = Vec::with_capacity(m * m);
        if n >= m {
            let step = (n - 1) / (m - 1);
            for y in 0..m {
                out.extend((0..m).map(|x| (h[(n - 1 - y * step) * n + x * step] >> 8) as u8));
            }
        } else {
            let step = (n * 256 - 256) / 255;
            for y in 0..m {
                let v = (n - 1) * 256 - y * step;
                for x in 0..m {
                    let u = x * step;
                    let at = |c: usize, r: usize| h[r.min(n - 1) * n + c.min(n - 1)] as i32;
                    let (c, r, fu, fv) = (u >> 8, v >> 8, (u & 255) as i32, (v & 255) as i32);
                    let a = at(c, r) + (((at(c + 1, r) - at(c, r)) * fu) >> 8);
                    let b = at(c, r + 1) + (((at(c + 1, r + 1) - at(c, r + 1)) * fu) >> 8);
                    out.push(((a + (((b - a) * fv) >> 8)) >> 8) as u8);
                }
            }
        }
        out
    }

    fn picture2d(&self) -> Image {
        let px = self.bytes().iter().map(|&b| self.palette[b as usize]).map(|c| [c[0], c[1], c[2], 255]).collect();
        Image { w: VIEW2D.2 as usize, h: VIEW2D.2 as usize, px }
    }

    /// The Filtering tab's two pictures: the curve (0x50a7b0), and the terrain through it.
    fn curve_pictures(&self) -> [Image; 2] {
        let mut c = Image { w: 128, h: 128, px: vec![[0x7f, 0x7f, 0x7f, 255]; 128 * 128] };
        for x in 0..128 {
            let top = self.tops[x];
            let p = if self.colours == GREYS { [0; 3] } else { self.palette[x * 2] };
            for y in top..128 {
                c.px[y * 128 + x] = [p[0], p[1], p[2], 255];
            }
        }
        let px = self
            .taken
            .iter()
            .map(|&b| {
                let b = b as usize;
                let p = self.palette[(self.curve[b >> 1] >> 8) as usize];
                [p[0], p[1], p[2], 255]
            })
            .collect();
        [c, Image { w: 128, h: 128, px }]
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, ftext: &dyn Fn(&mut [[u8; 4]], [i32; 4], &str, &str, f32, u32, u32) -> bool) {
        if let Some(s) = &self.ripped {
            copy(px, w, h, s, 0, 0);
            return;
        }
        copy(px, w, h, &self.background, ox, oy);
        let img = |n: &str| self.ui.images.get(n);
        let panel = [if self.second { "elev background2" } else { "elev background" }, "filter background", "pictures background"][self.tab];
        if let Some(b) = img(panel) {
            copy(px, w, h, &opaque(b), ox + PANEL.0, oy + PANEL.1);
        }
        // The buttons as they are: their dots and pictures by state.
        for e in &self.ui.elements {
            let n = e.name.as_str();
            let on = (self.pressed.as_deref() == Some(n) || self.stuck.as_deref() == Some(n)) && !(self.strip && n == "color map icon");
            let own = ["elev ", "filter ", "pictures "].iter().position(|p| n.starts_with(p));
            if own.is_some_and(|p| p != self.tab) || matches!(n, "crop item" | "elev switch") || n.ends_with("tab") || n.ends_with("background") {
                continue;
            }
            let state = match n {
                "brush size" => self.brush.dials[0],
                "brush hard" => self.brush.dials[1],
                "brush flow" => self.brush.dials[2],
                "brush behavior text" => match (self.brush.mode, self.mods.alt && self.over.is_some()) {
                    (m @ (1 | 4), true) => m + 1,
                    (m @ (2 | 5), true) => m - 1,
                    (m, _) => m,
                },
                "on" => usize::from(self.framed),
                "off" => usize::from(!self.framed),
                _ => usize::from(on),
            };
            let dot = match n {
                "elev new" => Some(["new off", "new on"][state]),
                _ if n.starts_with("elev 2 ") => Some([["yellow off", "yellow on"], ["green off", "green on"]][usize::from(self.second)][state]),
                _ if own == Some(0) => Some(["blue off", "blue on"][state]),
                _ => None,
            };
            let art = match dot {
                Some(d) => img(d),
                None if e.states.is_empty() => None,
                None => e.states.get(state).and_then(|s| img(s)),
            };
            if let Some(i) = art {
                let d = if own.is_some() { PANEL } else { (0, 0) };
                blit(px, w, h, i, ox + d.0 + e.rect.left, oy + d.1 + e.rect.top);
            }
        }
        let mut put = |x: i32, y: i32, c: [u8; 3]| {
            let (x, y) = (ox + x, oy + y);
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                px[y as usize * w + x as usize] = [c[0], c[1], c[2], 255];
            }
        };
        // The ramp (0x4e9b80): the bracket pieces' grey, black 14 wide, its 12 columns 2 in and 1
        // down.
        let grey = img("bracket middle").map_or([130; 3], |i| [i.px[0][0], i.px[0][1], i.px[0][2]]);
        for y in BRACKET.1..BRACKET.3 {
            for x in 0..BRACKET.2 - BRACKET.0 {
                let r = y - BRACKET.1 - 1;
                let c = match x {
                    2..14 if r == 255 => self.foot,
                    2..14 if r >= 0 => self.ramp[r as usize],
                    1..15 => [0; 3],
                    _ => grey,
                };
                put(BRACKET.0 + x, y, c);
            }
        }
        // The level's mark (0x4e91d0): three by three, red.
        let at = self.corner("level control");
        // Alt turns the brush over, and the mark with it while it paints (real/uf5 s7 to s11).
        let over = self.mods.alt && self.brush.mode == 0 && matches!(self.hold, Some(Hold::Paint { .. }));
        let level = if over { 1.0 - self.brush.level } else { self.brush.level };
        let y = ((level * 68.0) as i32).clamp(0, 65);
        for i in 0..9 {
            put(at.0 + 15 + i % 3, at.1 + y + i / 3, [255, 0, 0]);
        }
        self.draw_bracket(px, w, h, ox + BRACKET.0 + 15, oy + BRACKET.1);
        match self.tab {
            1 => {
                let p = self.curve_pictures();
                for (n, i) in ["filter src image", "filter dest image"].iter().zip(&p) {
                    let c = self.corner(n);
                    copy(px, w, h, i, ox + c.0, oy + c.1);
                }
                // "Reset" is over the curve's last row (real/te7 s5).
                let on = usize::from(self.pressed.as_deref() == Some("filter reset"));
                if let Some(i) = self.ui.elements.iter().find(|e| e.name == "filter reset").and_then(|e| img(e.states.get(on)?)) {
                    let c = self.corner("filter reset");
                    copy(px, w, h, i, ox + c.0, oy + c.1);
                }
            }
            2 => {
                let d = self.combined(&self.sources[0], &self.sources[1]);
                for (n, i) in ["image src0", "image src1", "image dest"].iter().zip([&self.sources[0], &self.sources[1], &d]) {
                    let c = self.corner(n);
                    copy(px, w, h, i, ox + c.0, oy + c.1);
                }
            }
            _ => {}
        }
        let mut flat = self.picture2d();
        self.overlay(&mut flat);
        copy(px, w, h, &flat, ox + VIEW2D.0, oy + VIEW2D.1);
        if self.strip {
            self.draw_strip(px, w, h, ox, oy);
        }
        let (_, _, lo, hi) = self.shown;
        let at = (ox + VIEW3D.0, oy + VIEW3D.1);
        tview::shadow(px, w, h, at, &self.view, &Ground { n: self.shown.1, map: &self.shown.0, lo, hi, palette: &self.palette });
        for (i, p) in self.shot.px.iter().enumerate().filter(|(_, p)| p[3] != 0) {
            let (x, y) = (at.0 + (i % self.shot.w) as i32, at.1 + (i / self.shot.w) as i32);
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                px[y as usize * w + x as usize] = *p;
            }
        }
        if let Some(tc) = &self.time {
            // The key is for any of the terrain's own keys here (0x4f2ff0 -> 0x51f9d0).
            tc.draw_guide(px, w, h, ox, oy + TC_Y, self.guide, self.keys.has(self.at), matches!(self.hold, Some(Hold::Scrub { .. })));
            tc.draw_dots(px, w, h, ox, oy + TC_Y, &self.dots);
            // The clock sits 2 px higher than the guide's origin: at 413 + 45, as in the lab.
            tc.draw_clock(px, ox, oy + TC_Y, &self.clock, false, ftext);
            if let Some((n, k)) = self.lit {
                tc.draw_lit(px, w, h, ox, oy + TC_Y, n, k);
            }
        }
    }

    /// "bracket top" at the upper end, "bracket bottom" ending at the lower, "bracket middle"
    /// stretched between them and "bracket center" halfway (0x4e9b80).
    fn draw_bracket(&self, px: &mut [[u8; 4]], w: usize, h: usize, x: i32, y: i32) {
        let img = |n: &str| self.ui.images.get(n);
        let all = (BRACKET.3 - BRACKET.1 - 1) as f64;
        let (a, b) = ((all - self.high * all) as i32, (all - self.low * all) as i32);
        let (Some(top), Some(mid), Some(cen), Some(bot)) = (img("bracket top"), img("bracket middle"), img("bracket center"), img("bracket bottom")) else { return };
        // Only as wide as the element.
        let wide = (BRACKET.2 - BRACKET.0 - 15) as usize;
        let cut = |i: &Image| Image { w: wide.min(i.w), h: i.h, px: i.px.chunks_exact(i.w).flat_map(|r| r[..wide.min(i.w)].to_vec()).collect() };
        let (top, mid, cen, bot) = (&cut(top), &cut(mid), &cut(cen), &cut(bot));
        let rows = (b - a).max(1) as usize;
        let long = Image { w: mid.w, h: rows, px: (0..rows).flat_map(|r| mid.px[r * mid.h / rows * mid.w..][..mid.w].to_vec()).collect() };
        copy(px, w, h, &long, x, y + a);
        let c = cen.h as i32;
        copy(px, w, h, cen, x, y + a + (b - a) / 2 + c / 2 - c);
        copy(px, w, h, top, x, y + a);
        copy(px, w, h, bot, x, y + b - bot.h as i32);
    }

    /// 0x4e28f0: white, turned against what is there: the brush's outline and the frame.
    fn overlay(&self, img: &mut Image) {
        let n = VIEW2D.2;
        let mut turn = |x: i32, y: i32| {
            if x >= 0 && y >= 0 && x < n && y < n {
                for c in &mut img.px[(y * n + x) as usize][..3] {
                    *c ^= 255;
                }
            }
        };
        // The brush where the pointer is; its size alone while that is set, in the middle.
        let (n0, half) = (self.now.n as i32, n / 2);
        let at = match (&self.hold, self.over) {
            (Some(Hold::Dial { k: 0, .. }), _) => Some((half, half, (self.brush.dials[0] as i32 + 1) * 5)),
            (None, Some((x, y))) if !self.mods.space && self.frame_part(x, y).is_none() => Some((x, y, self.brush.r)),
            // On the line Shift keeps to (real/uf5 s37, s39).
            (Some(Hold::Paint { last, line: Some(_), .. }), _) => Some((last.0, last.1, self.brush.r)),
            (Some(Hold::Paint { .. }), Some((x, y))) => Some((x, y, self.brush.r)),
            _ => None,
        };
        if let Some((x, y, r)) = at.filter(|_| self.outline) {
            for (px, py) in ring(r * n / n0) {
                turn(x + px, y + py);
            }
        }
        if let (true, (l, t, r, b)) = (self.framed, self.frame) {
            for x in l..r {
                turn(x, t);
                turn(x, b - 1);
            }
            for y in t + 1..b - 1 {
                turn(l, y);
                turn(r - 1, y);
            }
        }
    }

    /// The colour maps while they are chosen from (0x4ecb1b): two white lines either side of one.
    fn draw_strip(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32) {
        let at = self.corner("gradients panel");
        // Its own grey over the brush's controls and the 2D view, which are away meanwhile
        // (0x4ecafa; real/teb s23).
        let Some(e) = self.ui.elements.iter().find(|e| e.name == "gradients panel") else { return };
        let grey = self.ui.images.get("bracket middle").map_or([130, 130, 130, 255], |i| [i.px[0][0], i.px[0][1], i.px[0][2], 255]);
        let sheet = Image { w: e.rect.width() as usize, h: e.rect.height() as usize, px: vec![grey; (e.rect.width() * e.rect.height()) as usize] };
        copy(px, w, h, &sheet, ox + at.0, oy + at.1);
        for n in ["gradients title", "gradients"] {
            let (Some(i), c) = (self.ui.images.get(n), self.corner(n)) else { continue };
            let mut i = opaque(i);
            if n == "gradients" {
                for y in 0..i.h {
                    for x in [0, 1, 10, 11] {
                        i.px[y * i.w + self.colours * 18 + x] = [255; 4];
                    }
                }
            }
            copy(px, w, h, &i, ox + at.0 + c.0, oy + at.1 + c.1);
        }
    }
}

/// A circle of one pixel, `r` about its middle, in a square of twice `r` (GDI's Ellipse, whose
/// steps are the usual whole-number ones for an ellipse in a box).
fn ring(r: i32) -> std::collections::BTreeSet<(i32, i32)> {
    let mut out = std::collections::BTreeSet::new();
    let a = (2 * r - 1).max(1) as i64;
    let (mut x0, mut x1, odd) = (0, a, a & 1);
    let (mut dx, mut dy) = (4 * (1 - a) * a * a, 4 * (odd + 1) * a * a);
    let mut err = dx + dy + odd * a * a;
    let mut y0 = (a + 1) / 2;
    let mut y1 = y0 - odd;
    let grow = 8 * a * a;
    while x0 <= x1 {
        for p in [(x1, y0), (x0, y0), (x0, y1), (x1, y1)] {
            out.insert((p.0 as i32 - r, p.1 as i32 - r));
        }
        let e = 2 * err;
        if e <= dy {
            (y0, y1) = (y0 + 1, y1 - 1);
            dy += grow;
            err += dy;
        }
        if e >= dx || 2 * err > dy {
            (x0, x1) = (x0 + 1, x1 - 1);
            dx += grow;
            err += dx;
        }
    }
    out
}

/// 0x557cc0: `m` across, between the heights with 8 bit fractions.
fn small(h: &Heights, m: usize) -> Heights {
    let n = h.n;
    let step = ((n - 1) << 8) / (m - 1);
    let at = |c: usize, r: usize| h.v[r.min(n - 1) * n + c.min(n - 1)] as i32;
    let v = (0..m * m)
        .map(|i| {
            let (u, v) = (i % m * step, i / m * step);
            let (c, r, fu, fv) = (u >> 8, v >> 8, (u & 255) as i32, (v & 255) as i32);
            let a = at(c, r) + (((at(c + 1, r) - at(c, r)) * fu) >> 8);
            let b = at(c, r + 1) + (((at(c + 1, r + 1) - at(c, r + 1)) * fu) >> 8);
            (a + (((b - a) * fv) >> 8)) as u16
        })
        .collect();
    Heights { n: m, v }
}

/// What the frame holds, as a terrain of its own.
fn part(h: &Heights, (l, t, r, _): Rect) -> Heights {
    let (n, m) = (h.n as i32, (r - l).max(2));
    let v = (0..m * m).map(|i| h.v[((n - t - m + i / m).clamp(0, n - 1) * n + (l + i % m).min(n - 1)) as usize]).collect();
    Heights { n: m as usize, v }
}

/// Crop (0x5071d0): the frame's part over all of the terrain, twice smoothed. Fit (0x5072c0): all
/// of the terrain into the frame, the rest 0.
fn cropped(h: &Heights, (l, t, r, b): Rect, fit: bool) -> Heights {
    let n = h.n as i32;
    let mut out = Heights::flat(h.n);
    if r - l < 1 {
        return h.clone();
    }
    if fit {
        let step = (n << 16) / (r - l);
        for y in t..b.min(n) {
            for x in l..r.min(n) {
                let row = (n - (((y - t) * step) >> 16)).min(n - 1);
                out.v[((n - y - 1) * n + x) as usize] = h.v[(row * n + (((x - l) * step) >> 16)) as usize];
            }
        }
    } else {
        let step = ((r - l) << 16) / n;
        for i in 0..n {
            let row = (n - ((i * step) >> 16) - t - 1).clamp(0, n - 1);
            for j in 0..n {
                out.v[((n - 1 - i) * n + j) as usize] = h.v[(row * n + (l + ((j * step) >> 16)).min(n - 1)) as usize];
            }
        }
        out.soften(0, 0xffff);
        out.soften(0, 0xffff);
    }
    out
}
