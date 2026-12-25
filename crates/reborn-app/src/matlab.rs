//! The Materials Lab (Objects > Edit Material...). Its art and layout come from the user's own
//! Data/materialcomposer.dat, matlabedit.dat, timecontrols.dat and colorpicker.dat at runtime.
//! It edits the material as the original keeps it (`reborn_core::matrec`): thirteen channels with
//! three texture slots and a selector word each. Rules read from Bryce 3D.exe 0x4b2a00..0x4be500
//! (addresses at each function) and checked against real/li1..li3, lj1..lj5 and lh3.

use crate::numbox::{DlgKey, EditBox, Place, Rule};
use reborn_core::btexture::Mapping;
use reborn_core::glam::{DMat3, DQuat, Mat3, Vec3};
use reborn_core::material::{Material, TexRef};
use reborn_core::matsave::Step;
use reborn_core::matrec::{self, MatRec, Tex};
use reborn_core::picture::Image;
use reborn_core::render::RenderSettings;
use reborn_core::ui::{blit, blit_k, UiFile, OPAQUE};
use std::sync::Arc;

pub const LAB_W: i32 = 640;
pub const LAB_H: i32 = 480;

type R4 = (i32, i32, i32, i32);
type FText<'a> = &'a dyn Fn(&mut [[u8; 4]], [i32; 4], &str, &str, f32, u32, u32) -> bool;
type BText<'a> = &'a dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]);

// Element-group origins inside the 640 x 480 lab (child rects in the .dat are relative to these;
// the middle part starts at y 40).
const GRID_TOP: (i32, i32) = (295, 121);
const GRID_BOTTOM: (i32, i32) = (150, 235);
const SLIDERS: (i32, i32) = (108, 245);
const SCALES: (i32, i32) = (318, 55);
const PREVIEW: (i32, i32) = (40, 72);
/// Where a shown scale bar rests in its slot, and the slot's height (0x4b51f0, 0x4b4d70).
const SCALE_REST: i32 = 27;
const SCALE_H: i32 = 59;
/// Top of the time controls.
const TC_Y: i32 = 413;
/// Tray k is at TRAYS + 98 k ("tray 0" (11, 3) in the "tray area" at (447, 39)).
const TRAYS: (i32, i32) = (458, 42);
const TRAY_STEP: i32 = 98;
const THUMBS: [i32; 3] = [17, 65, 114];
const THUMB_Y: i32 = 23;

/// The colour rows' and value rows' elements with their channels (0x4b9630, 0x4b9af0).
const COLOUR_ROWS: [&str; 5] = ["diffuse color row", "ambient color row", "specular color row", "specular halo row", "transparent color row"];
const VALUE_ROWS: [(&str, usize); 8] = [
    ("diffusion row", matrec::V_DIFFUSION),
    ("ambience row", matrec::V_AMBIENCE),
    ("specularity row", matrec::V_SPECULARITY),
    ("metallicity row", matrec::V_METALLICITY),
    ("bump row", matrec::V_BUMP),
    ("transparency row", matrec::V_TRANSPARENCY),
    ("reflection row", matrec::V_REFLECTION),
    ("density row", matrec::V_DENSITY),
];

/// What a slider sets.
#[derive(Clone, Copy, PartialEq)]
enum Val {
    Ch(usize),
    Refraction,
    Edge,
    Fuzz,
    Quality,
}

const SLIDER: [(&str, Val); 12] = [
    ("diffusion slider", Val::Ch(matrec::V_DIFFUSION)),
    ("ambience slider", Val::Ch(matrec::V_AMBIENCE)),
    ("specularity slider", Val::Ch(matrec::V_SPECULARITY)),
    ("metallicity slider", Val::Ch(matrec::V_METALLICITY)),
    ("bump slider", Val::Ch(matrec::V_BUMP)),
    ("transparency slider", Val::Ch(matrec::V_TRANSPARENCY)),
    ("reflection slider", Val::Ch(matrec::V_REFLECTION)),
    ("refraction slider", Val::Refraction),
    ("density slider", Val::Ch(matrec::V_DENSITY)),
    ("edge soft slider", Val::Edge),
    ("fuzziness slider", Val::Fuzz),
    ("quality slider", Val::Quality),
];
const BUMP: usize = 4;
const REFRACTION: usize = 7;
const FUZZ: usize = 10;

/// The transform panel's number fields, by part (scale, rotate, offset) and axis.
const FIELDS: [[&str; 3]; 3] = [["scale x", "scale y", "scale z"], ["rotate x", "rotate y", "rotate z"], ["offset x", "offset y", "offset z"]];
const CONTROLS: [&str; 3] = ["scale control", "rotate control", "offset control"];

pub const MAPPINGS: [&str; 11] = ["Object Space", "World Space", "Parametric", "Parametric Scaled", "World Top", "Spherical", "Cylindrical", "Reflection Map", "Random", "Object Top", "Object Front"];

#[derive(PartialEq)]
pub enum LabResult {
    None,
    Redraw,
    Ok,
    Cancel,
}

/// What the lab asks of the app around it.
pub enum Ask {
    /// The deep editor on tray k's texture.
    Deep(usize),
    /// A popup menu at the lab's (x, y).
    Menu { owner: String, items: Vec<String>, ticks: Vec<usize>, x: i32, y: i32 },
    /// The Materials library, to choose the lab's material from.
    Materials,
    /// The Textures library, for tray k.
    Textures(usize),
    /// A picture for tray k, when the scene has none.
    Picture(usize),
    /// A time control: its element's name.
    Time(&'static str),
    /// The scrubber dragged by so many pixels.
    Scrub(i32),
}

/// What the held button does.
enum Hold {
    Sliders,
    /// Shift on a number: finer steps with the pointer's movement.
    Number { i: usize, x: i32 },
    Grid,
    Scale { k: usize, y: i32, start: [f64; 3], moved: bool },
    View { x: i32, y: i32 },
    Panel { x: i32, y: i32 },
    /// A part of the panel's scale, rotate or offset picture.
    Turn { what: usize, part: u8, x: i32 },
    /// Shift on one of the panel's numbers.
    Field { what: usize, axis: usize, x: i32 },
    Scrub { x: i32 },
    /// In the field being typed in.
    Mark(Field),
    Button,
    /// OK (true) or Cancel: lit, and done when the button comes up, wherever (real/ei3).
    Shut(bool),
}

/// What a number is typed for.
#[derive(Clone, Copy, PartialEq)]
pub enum Field {
    Slider(usize),
    Panel(usize, usize),
}

/// The "Edit Texture" panel (matlabedit.dat) over the trays.
struct Panel {
    k: usize,
    at: (i32, i32),
}

pub type Library = Vec<(String, Vec<(String, Tex)>)>;

pub struct MatLab {
    ui: UiFile,
    edit: UiFile,
    picker: UiFile,
    /// The empty lab in surface and in volume mode.
    backs: [Image; 2],
    pub rec: MatRec,
    /// The record as opened, and the material it came from: put back untouched by an OK that
    /// changed nothing.
    opened: MatRec,
    base: Material,
    /// Before the last change (0x563320 copies it to +0x7a8): Ctrl+Z swaps.
    undo: (MatRec, [Option<Tex>; 4]),
    /// What was done at the times left since, and where this one began.
    pub steps: Vec<Step>,
    pub start: MatRec,
    pub at_time: f64,
    /// The key buttons pressed at this time: a key for everything, or its keys away.
    pub key_all: bool,
    pub key_drop: bool,
    /// The times of the keys the material had in the file when the lab opened.
    pub key_times: Vec<f64>,
    /// Channels the surface and volume knob emptied, as it left them. It makes no keys (0x4b6b70),
    /// so with Auto Key on their tracks bring back what they were (real/mt5: the bump is still in
    /// the saved material).
    emptied: Vec<(usize, matrec::Channel)>,
    trays: [Option<Tex>; 4],
    thumbs: [Option<[Image; 3]>; 4],
    /// Where each scale bar is in its slot while it is dragged.
    bars: [i32; 4],
    /// A control is held, and the preview is behind it.
    busy: bool,
    stale: bool,
    preview: Option<Image>,
    hold: Option<Hold>,
    /// The colour strip is open for dot i (0 to 4 the channels, 5 the volume colour) at (x, y).
    picking: Option<(usize, i32, i32)>,
    /// The preview is held: drawn in lines (0x502940).
    turning: bool,
    pub colordlg: Option<(usize, crate::colordlg::ColorDialog)>,
    last_dot: Option<(usize, std::time::Instant)>,
    pub typing: Option<(Field, EditBox)>,
    panel: Option<Panel>,
    /// The status line at the top right: the number of its text in the list "multiplex text".
    note: Option<usize>,
    /// The control under the pointer that lights: its picture's place.
    lit: Option<Lit>,
    /// The colour the open strip gives, as last drawn.
    seen: std::cell::Cell<Option<[u8; 3]>>,
    /// Where the pointer is.
    at: (i32, i32),
    pub request: Option<Ask>,
    /// The button pressed opened a menu, and whether that is still up.
    by_menu: bool,
    pub menu_up: std::cell::Cell<bool>,
    library: Option<Library>,
    /// The scene's pictures, for the picture trays.
    pub pictures: Vec<(String, Tex)>,
    /// What the preview shows: 0 sphere, 1 box, 2 ground, 3 the selection, 4 cone, 5 cylinder,
    /// 6 terrain, 7 torus.
    pub preview_shape: usize,
    close_up: bool,
    /// Neutral sky and ground (ticked when the lab opens, 0x4ff212).
    neutral: [bool; 2],
    /// The preview camera's turn: yaw, pitch and distance (0x4ffd20), and its 2D pan.
    view: (f64, f64, f64, (f32, f32)),
    terrain: Option<reborn_core::scene::Shape>,
    /// The scene's own sky, for the preview without the neutral one.
    pub own_sky: Option<reborn_core::sky::Sky>,
    /// Its sun in the view's frame (right, up, forward) when it is linked to the view.
    pub own_sun: Option<Vec3>,
    /// The selected object's shape, for the "Current Selection" preview (preview_shape 3).
    pub sel_shape: Option<reborn_core::scene::Shape>,
    /// The selected object's world extents (x, y, z), for its proportions in that preview.
    pub sel_size: Vec3,
    bryce: std::path::PathBuf,
    /// timecontrols.dat: the guide, scrubber, key and clock drawn in the lab.
    pub time: Option<TimeControls>,
    /// Animation duration and current time, for the guide (the workspace's time guide rule).
    pub guide: (f32, f64),
    pub clock: String,
    /// The memory dots' states and whether the selection has a key at this time.
    pub dots: [usize; 7],
    pub key_here: bool,
    /// The tray the picture editor is open for.
    pub pict_tray: Option<usize>,
}

#[derive(Clone, PartialEq)]
struct Lit {
    /// 0 the lab's file, 1 the time controls'.
    file: u8,
    name: &'static str,
    x: i32,
    y: i32,
    /// How much of it shows, of 256.
    k: u32,
}

thread_local! {
    /// The lab's own clipboard (lab object +0x420), kept from one opening to the next.
    static CLIP: std::cell::RefCell<Option<(MatRec, [Option<Tex>; 4])>> = const { std::cell::RefCell::new(None) };
}

/// The time controls embedded at the bottom of the labs and editors (timecontrols.dat), placed at
/// (ox, top) with its elements at their own rects.
pub struct TimeControls {
    ui: UiFile,
    /// The clock text (txel "smpte"): font, size, argb, flags, rect.
    smpte: Option<(String, f32, u32, u32, [i32; 4])>,
    /// The time the guide starts at, and how far the scrubber was pushed over its end.
    start: std::cell::Cell<f64>,
    over: std::cell::Cell<i32>,
    /// After "next" or "prev" the guide stays as it was drawn: that code (0x4f2e20, 0x4f2c40) moves
    /// only the scrubber (real/ulh s11). REBORN_LAB_GUIDEFOLLOW: it goes along.
    still: std::cell::Cell<bool>,
}

impl TimeControls {
    /// Button `n` was pressed, or the scrubber: whether it goes from key to key.
    pub fn used(&self, n: &str) -> bool {
        let keys = matches!(n, "next" | "prev") && !crate::numbox::MODS.get().shift;
        self.still.set(keys && !reborn_core::envflag::flag("REBORN_LAB_GUIDEFOLLOW"));
        keys
    }

    pub fn load(data: &std::path::Path) -> Option<TimeControls> {
        let ui = UiFile::load(&data.join("timecontrols.dat")).ok()?;
        let smpte = (|| {
            let (_, style, flags) = ui.texts.get("smpte")?;
            let st = ui.styles.get(style)?;
            let e = ui.elements.iter().find(|e| e.name == "smpte")?;
            Some((st.font.clone(), st.size, st.argb, *flags, [e.rect.left, e.rect.top, e.rect.right, e.rect.bottom]))
        })();
        Some(TimeControls { ui, smpte, start: Default::default(), over: Default::default(), still: Default::default() })
    }

    /// The guide, the workspace's own kind (main.rs time_guide): 0.01 s a pixel from the "guideline"
    /// rect's left (20, 30, 600 wide); a time past its end moves the start (0x44e341), the recorded
    /// span and its cap go with it and so do the ticks, one every quarter second; the scrubber's
    /// centre is clamped to the line with what is over kept (0x4512e0), and it is lit while it is
    /// held (real/lj5 s10). REBORN_LAB_GUIDEFIT: always from 0, as before.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_guide(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, top: i32, (dur, now): (f32, f64), key: bool, held: bool) {
        use reborn_core::ui::{blit_k, OPAQUE};
        let t = &self.ui;
        let (gl, gt, len) = (20, 30, 600);
        let spp = 0.01f32 as f64;
        let span = len as f64 * spp;
        let mut start = self.start.get();
        if reborn_core::envflag::flag("REBORN_LAB_GUIDEFIT") {
            start = 0.0;
        } else if self.still.get() {
        } else if now > start + span {
            start = now - span;
        } else if now < start {
            start = now;
        }
        let start = start.max(0.0);
        self.start.set(start);
        let endpx = ((dur.max(0.0) as f64 - start) / spp) as i32;
        let end = gl + endpx.clamp(0, len);
        if let Some(g) = img_of(t, "guide working").filter(|g| g.w > 0 && g.h > 0 && end > gl) {
            let tw = (end - gl) as usize;
            let tile = Image { w: tw, h: g.h, px: (0..tw * g.h).map(|i| g.px[(i / tw) * g.w + (i % tw) % g.w]).collect() };
            blit_k(px, w, h, &tile, ox + gl, top + gt + 1, OPAQUE, false);
        }
        let tick = Image { w: 1, h: 5, px: vec![[255, 255, 255, 127]; 5] };
        // 0x4f3080, as the main window's (0x451c00).
        let step = (crate::tick_secs() / spp).max(1.0);
        let whole = step as i32;
        let mut c = (whole - (start / spp) as i32 % whole) as f64;
        while (c as i32) < len {
            blit_k(px, w, h, &tick, ox + gl + c as i32, top + gt, 256, true);
            c += step;
        }
        if (1..=len).contains(&endpx) {
            if let Some(i) = img_of(t, "guide working cap right") {
                blit_k(px, w, h, i, ox + end - 2, top + gt, 256, true);
            }
        }
        let mut c = gl + (now / spp) as i32 - self.over.get();
        if c > gl + len || c < gl {
            let lim = c.clamp(gl, gl + len);
            self.over.set(self.over.get() + c - lim);
            c = lim;
        }
        if let Some(i) = state_image(t, "scrubber", held as usize).or_else(|| img_of(t, "scrubber")) {
            blit_k(px, w, h, i, ox + c - 16, top + 29, 256, true);
        }
        if key {
            if let Some(i) = img_of(t, "key") {
                reborn_core::ui::blit_k(px, w, h, i, ox + 423, top + 46, 256, true);
            }
        }
    }

    /// The control at (x, y), the small ones before the guide they lie on.
    pub fn hit(&self, x: i32, y: i32) -> Option<&'static str> {
        const ALL: [&str; 21] = ["ok", "cancel", "add key", "del key", "key", "start", "prev", "stop", "play", "next", "end", "memory dot 1", "memory dot 2", "memory dot 3", "memory dot 4", "memory dot 5", "memory dot 6", "memory dot 7", "time options", "scrubber", "guideline"];
        ALL.into_iter().find(|n| *n != "key" && inside(el_of(&self.ui, n), x, y))
    }

    /// The number of the lab's status text for the control at (x, y), which its record has at 0x194.
    /// The control `name` lit by `k` 256ths.
    pub fn draw_lit(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, top: i32, name: &str, k: u32) {
        let r = el_of(&self.ui, name);
        if let Some(i) = lit_image(&self.ui, name) {
            reborn_core::ui::blit_k(px, w, h, i, ox + r.0, top + r.1, k, true);
        }
    }

    /// The control the pointer lights by half (real/li2 s8 to s28).
    pub fn hover_at(&self, x: i32, y: i32) -> Option<&'static str> {
        if inside(el_of(&self.ui, "scale right"), x, y) {
            return Some("scale right");
        }
        self.hit(x, y).filter(|n| matches!(*n, "add key" | "del key" | "start" | "prev" | "stop" | "play" | "next" | "end" | "time options"))
    }

    pub fn draw_dots(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, top: i32, dots: &[usize; 7]) {
        for (k, on) in dots.iter().enumerate().filter(|(_, on)| **on > 0) {
            let r = el_of(&self.ui, &format!("memory dot {}", k + 1));
            if let Some(i) = img_of(&self.ui, if *on == 2 { "mem dot active" } else { "mem dot recorded" }) {
                blit(px, w, h, i, ox + r.0, top + r.1);
            }
        }
    }

    pub fn note_at(&self, x: i32, y: i32) -> Option<usize> {
        let of = |n: &str| self.ui.elements.iter().find(|e| e.name == n).map(|e| e.pos[0] as usize).filter(|k| *k > 0);
        match self.hit(x, y) {
            // The recorded part wins over the scrubber and the line (real/li2 s13, s15).
            Some("scrubber" | "guideline") => of("guide recorded").or_else(|| of("guideline")),
            Some(n) => of(n),
            None => ["key", "smpte", "scale right"].into_iter().find(|n| inside(el_of(&self.ui, n), x, y)).and_then(of),
        }
    }

    /// The clock: txel "smpte" (helvetica 12, grey 165) in its rect (490, 45, 557, 58),
    /// left-aligned like the workspace's time readout whatever the txel flags say (real lab
    /// capture: the text starts at x 490); `txel_flags` keeps the txel's own alignment.
    /// False when the font is missing.
    pub fn draw_clock(&self, px: &mut [[u8; 4]], ox: i32, top: i32, s: &str, txel_flags: bool, ftext: &dyn Fn(&mut [[u8; 4]], [i32; 4], &str, &str, f32, u32, u32) -> bool) -> bool {
        self.smpte.as_ref().is_some_and(|(font, size, argb, flags, r)| ftext(px, [ox + r[0], top + r[1], ox + r[2], top + r[3]], s, font, *size, *argb, if txel_flags { *flags } else { *flags & !0xa0 }))
    }
}

/// A fraction's hundredfold cut to a whole number, as the lab counts it (float to double).
fn whole(v: f64) -> i32 {
    v as i32
}

/// "%.0f" for a number that is exactly whole, else "%.1f" (0x4ba16c, 0x4bcb8f).
fn shown(v: f64) -> String {
    if v == v.trunc() { format!("{v:.0}") } else { format!("{v:.1}") }
}

fn img_of<'a>(ui: &'a UiFile, name: &str) -> Option<&'a Image> {
    ui.images.get(name).map(|a| a.as_ref())
}

fn inside(r: R4, x: i32, y: i32) -> bool {
    x >= r.0 && x < r.2 && y >= r.1 && y < r.3
}

fn el_of(ui: &UiFile, name: &str) -> R4 {
    ui.elements.iter().find(|e| e.name == name).map_or((0, 0, 0, 0), |e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
}

fn moved_by(r: R4, x: i32, y: i32) -> R4 {
    (r.0 + x, r.1 + y, r.2 + x, r.3 + y)
}

/// The picture a control lights with: its first state, else its own.
fn lit_image<'a>(ui: &'a UiFile, name: &str) -> Option<&'a Image> {
    let e = ui.elements.iter().find(|e| e.name == name)?;
    state_image(ui, name, 0).or_else(|| ui.element_image(e, 0).map(|i| i.as_ref()))
}

fn differs(a: &MatRec, b: &MatRec) -> bool {
    a.flags != b.flags
        || a.ch.iter().zip(&b.ch).any(|(x, y)| !x.same_textures(y) || x.colour != y.colour || x.value != y.value)
        || a.volume_colour != b.volume_colour
        || (a.refraction, a.edge, a.fuzz, a.quality) != (b.refraction, b.edge, b.fuzz, b.quality)
}

/// A control's picture in state `k`; the states' names have a stray first byte in the files.
fn state_image<'a>(ui: &'a UiFile, name: &str, k: usize) -> Option<&'a Image> {
    let s = ui.elements.iter().find(|e| e.name == name)?.states.get(k)?;
    let mut rest = s.chars();
    rest.next();
    img_of(ui, s).or_else(|| img_of(ui, rest.as_str()))
}

/// The original's angles of a texture's rotation (0x514ef0), in degrees about x, y and z.
pub fn angles(q: [f64; 4]) -> [f64; 3] {
    if q[3] == 0.0 && q[..3].iter().all(|v| *v == 0.0) {
        return [0.0, -0.0, 0.0];
    }
    let m = DMat3::from_quat(DQuat::from_xyzw(q[0], q[1], q[2], q[3]));
    let at = |r: usize, c: usize| m.col(c)[r];
    let y = -at(0, 2);
    let v = if y.abs() - 1.0 > -1e-10 {
        [at(2, 1).atan2(at(1, 1)) * if y > 0.0 { 1.0 } else { -1.0 }, y.signum() * std::f64::consts::FRAC_PI_2, 0.0]
    } else {
        [at(1, 2).atan2(at(2, 2)), y.asin(), at(0, 1).atan2(at(0, 0))]
    };
    v.map(|a| a.to_degrees())
}

/// And back (0x514dc0).
pub fn turned(a: [f64; 3]) -> [f64; 4] {
    let r = a.map(f64::to_radians);
    let q = DQuat::from_rotation_x(-r[0]) * DQuat::from_rotation_y(-r[1]) * DQuat::from_rotation_z(-r[2]);
    [q.x, q.y, q.z, q.w]
}

/// The texture library's groups with their textures: the .brt files of the user's Presets.
pub fn texture_library(bryce: &std::path::Path) -> Library {
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(bryce.join("Presets")).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("brt"))).collect()).unwrap_or_default();
    files.sort();
    // In the order objmatpresets.dat names them, any others behind (real/pa8 s4: Basic, Bump, Clouds,
    // Rocks, Sand, Psychedelic).
    let order = crate::objlib::file_list(&std::fs::read(bryce.join("Data").join("objmatpresets.dat")).unwrap_or_default(), ".brt");
    files.sort_by_key(|f| f.file_name().and_then(|n| order.iter().position(|o| n.eq_ignore_ascii_case(o.as_str()))).unwrap_or(usize::MAX));
    let mut lib = Library::new();
    for f in files {
        let Some(c) = std::fs::read(&f).ok().and_then(|d| reborn_core::br3::Composite::parse(d).ok()) else { continue };
        let v: Vec<(String, Tex)> = c
            .objects()
            .into_iter()
            .filter(|o| o.class == "C3dTexture" && o.data.len() >= 4)
            .filter_map(|o| {
                let mut t = reborn_core::btexture::Texture::parse(&o.data, o.data[0] == 1)?;
                t.name = o.name.clone();
                t.raw = o.data.clone();
                Some((o.name.clone(), Tex::Proc(Arc::new(t))))
            })
            .collect();
        if !v.is_empty() {
            lib.push((f.file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned()), v));
        }
    }
    lib
}

/// The original's pick out of `n` (0x4cb0d6..0x4cb141): the generator's next value over `n`, what is
/// left. REBORN_LAB_PICKSCALED: a fraction of `n - 1`, as before.
fn pick(bryce: &std::path::Path, n: usize) -> usize {
    if !reborn_core::envflag::flag("REBORN_LAB_PICKSCALED") {
        return crate::axiom_step(bryce) as usize % n.max(1);
    }
    ((n.max(1) - 1) as f64 * (crate::axiom_step(bryce) as f64 / 4_294_967_296.0)) as usize
}

fn slot_textures(rec: &MatRec) -> [Option<Tex>; 4] {
    std::array::from_fn(|k| rec.tray(k).cloned())
}

impl MatLab {
    pub fn open(bryce: &std::path::Path, m: &Material) -> Option<MatLab> {
        let data = bryce.join("Data");
        let ui = UiFile::load(&data.join("materialcomposer.dat")).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        let empty = |_| UiFile::empty();
        let picker = UiFile::load(&data.join("colorpicker.dat")).unwrap_or_else(empty);
        let edit = UiFile::load(&data.join("matlabedit.dat")).unwrap_or_else(empty);
        // Top bar, middle panel, texture trays, time controls, and the value and optics panel, which
        // has a picture of its own for volume materials.
        let back = |panel: &str| {
            let mut bg = Image { w: LAB_W as usize, h: LAB_H as usize, px: vec![[0, 0, 0, 255]; (LAB_W * LAB_H) as usize] };
            for (name, x, y) in [("time controls top", 0, 0), ("time controls middle", 0, 40), ("time controls bottom", 0, 413), ("tray area", 447, 39), (panel, GRID_BOTTOM.0, GRID_BOTTOM.1)] {
                if let Some(i) = img_of(&ui, name) {
                    // Panel art is opaque: its alpha is a mask used elsewhere (the trays' cut-outs).
                    // Copied exactly: two alpha blends (here and onto the screen) each floor 255/256,
                    // which left the lab 2 levels darker than the real one everywhere.
                    let opaque = Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() };
                    blit_k(&mut bg.px, bg.w, bg.h, &opaque, x, y, OPAQUE, false);
                }
            }
            bg
        };
        // The state's name has a stray first byte in the file.
        let backs = [back("standard back"), back("hyper back")];
        let rec = MatRec::of(m);
        let trays = slot_textures(&rec);
        let thumbs = std::array::from_fn(|k| trays[k].as_ref().map(thumbnails));
        let mut lab = MatLab {
            ui,
            edit,
            picker,
            backs,
            opened: rec.clone(),
            undo: (rec.clone(), trays.clone()),
            steps: Vec::new(),
            start: rec.clone(),
            at_time: 0.0,
            key_all: false,
            key_drop: false,
            key_times: Vec::new(),
            emptied: Vec::new(),
            rec,
            base: m.clone(),
            trays,
            thumbs,
            bars: [SCALE_REST; 4],
            busy: false,
            stale: false,
            preview: None,
            hold: None,
            picking: None,
            turning: false,
            colordlg: None,
            last_dot: None,
            typing: None,
            panel: None,
            note: None,
            lit: None,
            seen: std::cell::Cell::new(None),
            at: (-1, -1),
            request: None,
            by_menu: false,
            menu_up: std::cell::Cell::new(false),
            library: None,
            pictures: Vec::new(),
            preview_shape: 3,
            close_up: false,
            neutral: [true; 2],
            view: Self::VIEW,
            terrain: None,
            own_sky: None,
            own_sun: None,
            sel_shape: None,
            sel_size: Vec3::ONE,
            bryce: bryce.to_path_buf(),
            time: TimeControls::load(&data),
            guide: (0.0, 0.0),
            clock: "00:00:00.00".into(),
            dots: [0; 7],
            key_here: false,
            pict_tray: None,
        };
        // REBORN_LAB_LOOKNEW: the selection from the first side each time, as before.
        if let (Ok(k), false) = (LAST_LOOK.lock(), reborn_core::envflag::flag("REBORN_LAB_LOOKNEW")) {
            if let Some(l) = k.clone() {
                (lab.preview_shape, lab.close_up, lab.neutral, lab.view) = (l.shape, l.close_up, l.neutral, l.view);
            }
        }
        lab.update_preview();
        Some(lab)
    }

    /// The camera of the stage (0x4ffd20): 1.25 up and 4.596 away, turned by 45 degrees.
    pub const VIEW: (f64, f64, f64, (f32, f32)) = (-std::f64::consts::FRAC_PI_4, 0.0, -4.596, (0.0, 0.0));

    /// The material as edited. One left alone comes back as it was.
    pub fn material(&self) -> Material {
        if !self.changed() {
            return self.base.clone();
        }
        let mut m = self.rec.material();
        // What the importer takes from the object rather than the material's record.
        if let (Some(a), Some(b)) = (m.volume.as_mut().and_then(|v| v.exact.as_mut()), self.base.volume.as_ref().and_then(|v| v.exact.as_ref())) {
            a.unit = b.unit;
        }
        m
    }

    pub fn changed(&self) -> bool {
        !self.steps.is_empty() || differs(&self.rec, &self.opened)
    }

    /// The time moves on, or the lab closes: what was done here is a step of its own. Without Auto
    /// Key a change goes with its time, as the tracks have it (0x4b773b and the others ask for it,
    /// document +0x91c, before they make a key).
    pub fn end_step(&mut self, auto: bool, closing: bool) {
        let changed = differs(&self.rec, &self.start);
        if self.key_all || self.key_drop || changed && (auto || closing) {
            let mut new = self.rec.clone();
            for (c, was) in std::mem::take(&mut self.emptied) {
                let n = &new.ch[c];
                if auto && !self.key_all && n.same_textures(&was) && n.value == was.value {
                    new.ch[c] = self.start.ch[c].clone();
                }
            }
            new.mark_textured();
            self.steps.push(Step { time: self.at_time, old: self.start.clone(), new, key: auto, all: self.key_all, drop: self.key_drop, still: false });
        }
        (self.key_all, self.key_drop) = (false, false);
        self.start = self.rec.clone();
    }

    /// Something was changed at this time.
    /// The lab material's key times with what was done here: one without any has keys at 0.
    pub fn keys_now(&self) -> Vec<f64> {
        let mut v = if self.key_times.is_empty() { vec![0.0] } else { self.key_times.clone() };
        for s in &self.steps {
            v.retain(|t| (t - s.time).abs() >= 1e-4);
            if !s.drop && (s.key || s.all) || !s.drop && self.key_times.iter().any(|t| (t - s.time).abs() < 1e-4) {
                v.push(s.time);
            }
        }
        v.sort_by(f64::total_cmp);
        v
    }

    pub fn touched(&self) -> bool {
        differs(&self.rec, &self.start)
    }

    /// The material as it is at time `t`.
    pub fn at_other_time(&mut self, t: f64, rec: Option<MatRec>) {
        self.at_time = t;
        if let Some(r) = rec {
            self.start = r.clone();
            if differs(&r, &self.rec) {
                self.rec = r;
                self.trays_from_rec();
                self.update_preview();
            }
        }
    }

    fn keep_undo(&mut self) {
        self.undo = (self.rec.clone(), self.trays.clone());
    }

    /// Ctrl+Z: the material before the last change, and back (0x4b5ff0).
    pub fn undo(&mut self) {
        std::mem::swap(&mut self.rec, &mut self.undo.0);
        std::mem::swap(&mut self.trays, &mut self.undo.1);
        self.fill_thumbs();
        self.update_preview();
    }

    fn fill_thumbs(&mut self) {
        self.thumbs = std::array::from_fn(|k| self.trays[k].as_ref().map(thumbnails));
    }

    /// Show the trays the material uses; the others stay as they are (real/lj4 s15: after Reset the
    /// trays are still there).
    fn trays_from_rec(&mut self) {
        for (k, t) in slot_textures(&self.rec).into_iter().enumerate() {
            if t.is_some() {
                self.trays[k] = t;
            }
        }
        self.fill_thumbs();
    }

    pub fn copy(&mut self) {
        CLIP.with(|c| *c.borrow_mut() = Some((self.rec.clone(), self.trays.clone())));
    }

    pub fn paste(&mut self) {
        let Some((rec, _)) = CLIP.with(|c| c.borrow().clone()) else { return };
        self.take(rec);
    }

    /// Another material altogether: pasted, from the library.
    pub fn take(&mut self, rec: MatRec) {
        self.keep_undo();
        self.rec = rec;
        self.trays = slot_textures(&self.rec);
        self.fill_thumbs();
        self.update_preview();
    }

    fn reset(&mut self) {
        self.keep_undo();
        self.rec = MatRec::default();
        self.trays_from_rec();
        self.update_preview();
    }

    /// The Randomize button (0x4be190, 0x5629a0). Colours from the C library's rand, values from
    /// the session's generator; its fraction is taken of the state as a signed number in the later
    /// ones, so they lie in -0.5..0.5 (real/lj4 s17: transparency -42.8, reflection -38.6).
    fn randomize(&mut self) {
        self.keep_undo();
        let c = || (crate::msvc_rand() as f64 * (1.0 / 32768.0)) as f32;
        let colour = || Vec3::new(c(), c(), c());
        let bryce = self.bryce.clone();
        let unit = || crate::axiom_step(&bryce) as f64 / 4_294_967_296.0;
        let signed = || crate::axiom_step(&bryce) as i32 as f64 / 4_294_967_296.0;
        let r = &mut self.rec;
        for (a, b) in [(matrec::DIFFUSE, matrec::V_DIFFUSION), (matrec::AMBIENT, matrec::V_AMBIENCE), (matrec::SPECULAR, matrec::V_SPECULARITY)] {
            r.ch[a].colour = colour();
            r.ch[b].value = unit() as f32;
        }
        if unit() < 0.3 {
            r.ch[matrec::HALO].colour = colour();
        }
        r.volume_colour = colour();
        if signed() < 0.2 {
            r.ch[matrec::V_TRANSPARENCY].value = signed() as f32;
        }
        if signed() < 0.2 {
            r.ch[matrec::V_BUMP].value = (2.0 * unit() - 1.0) as f32;
        }
        if signed() < 0.2 {
            r.ch[matrec::V_REFLECTION].value = signed() as f32;
        }
        self.trays = Default::default();
        for ch in 0..13 {
            if signed() < 0.5 {
                let k = crate::axiom_step(&bryce) % 5;
                self.route(ch, if k == 0 { matrec::SEL_NONE } else { matrec::SEL_ONE[k as usize - 1] });
            }
        }
        self.rec.mark_textured();
        self.fill_thumbs();
        self.update_preview();
    }

    fn library(&mut self) -> &Library {
        if self.library.is_none() {
            self.library = Some(texture_library(&self.bryce));
        }
        self.library.as_ref().unwrap()
    }

    /// A texture for a new tray (0x4caf10): any of the library's first group, by the session's
    /// generator. REBORN_LAB_CHECKBLUE: always "CheckBlue", as before.
    fn new_texture(&mut self) -> Option<Tex> {
        let fixed = reborn_core::envflag::flag("REBORN_LAB_CHECKBLUE");
        let bryce = self.bryce.clone();
        let v = &self.library().first()?.1;
        let k = if fixed { v.iter().position(|t| t.0 == "CheckBlue").unwrap_or(0) } else { pick(&bryce, v.len()) };
        v.get(k).map(|t| t.1.clone())
    }

    fn tray_or_new(&mut self, k: usize) -> Option<Tex> {
        if self.trays[k].is_none() {
            self.trays[k] = self.new_texture();
            self.thumbs[k] = self.trays[k].as_ref().map(thumbnails);
        }
        self.trays[k].clone()
    }

    /// Give channel `ch` the selector `sel` (0x4bb980): none empties its slots, else they take the
    /// trays', a hidden tray getting a new texture.
    fn route(&mut self, ch: usize, sel: u32) {
        let ks: &[usize] = match sel {
            matrec::SEL_AB => &[0, 1],
            matrec::SEL_ABC => &[0, 1, 2],
            s => match matrec::SEL_ONE.iter().position(|x| *x == s) {
                Some(k) => &[[0usize], [1], [2], [3]][k].clone(),
                None => &[],
            },
        };
        let mut slots: [Option<Tex>; 3] = Default::default();
        for (s, &k) in ks.iter().enumerate() {
            let fresh = self.trays[k].is_none();
            slots[s] = self.tray_or_new(k);
            // A new texture lies as the one it takes the place of in this channel did (0x4b8c70;
            // real/nc7, mt4). REBORN_LAB_NEWOWNMAP: as its preset says.
            if let (true, Some(Tex::Proc(old)), Some(t)) = (fresh && !reborn_core::envflag::flag("REBORN_LAB_NEWOWNMAP"), &self.rec.ch[ch].tex[s], &slots[s]) {
                let t = t.with_mapping(old.mapping.clone());
                self.trays[k] = Some(t.clone());
                slots[s] = Some(t);
            }
        }
        let c = &mut self.rec.ch[ch];
        c.sel = sel;
        c.tex = slots;
        self.rec.mark_textured();
    }

    /// Which dots of a row show: 0 its own value, 1 to 4 the trays (0x4b9940).
    fn columns(sel: u32) -> Vec<usize> {
        match sel {
            matrec::SEL_AB => vec![1, 2],
            matrec::SEL_ABC => vec![1, 2, 3],
            s => vec![matrec::SEL_ONE.iter().position(|x| *x == s).map_or(0, |k| k + 1)],
        }
    }

    // ---- values ----

    /// A slider's number as shown, in hundredths (0x4ba0b0).
    fn value(&self, i: usize) -> f64 {
        let r = &self.rec;
        match SLIDER[i].1 {
            Val::Ch(matrec::V_DENSITY) => (1.0 - r.ch[matrec::V_DENSITY].value as f64) * 100.0,
            Val::Ch(c) => r.ch[c].value as f64 * 100.0,
            Val::Refraction => r.refraction as f64 * 100.0,
            Val::Edge => r.edge as f64 * 100.0,
            Val::Fuzz => r.fuzz as f64 * 100.0,
            Val::Quality => (1.0 - r.quality as f64) * 100.0,
        }
    }

    /// Set slider i to a part of its range (0x4baa50).
    fn set_part(&mut self, i: usize, f: f64) {
        let f = if i == BUMP { f.clamp(-1.0, 1.0) } else { f.clamp(0.0, 1.0) };
        let r = &mut self.rec;
        match SLIDER[i].1 {
            Val::Ch(matrec::V_DENSITY) => r.ch[matrec::V_DENSITY].value = (1.0 - f) as f32,
            Val::Ch(c) => r.ch[c].value = f as f32,
            Val::Refraction => r.refraction = (3.0 * f) as f32,
            Val::Edge => r.edge = f as f32,
            Val::Fuzz => r.fuzz = (3.0 * f) as f32,
            Val::Quality => r.quality = (1.0 - f) as f32,
        }
    }

    fn part(&self, i: usize) -> f64 {
        self.value(i) / if matches!(i, REFRACTION | FUZZ) { 300.0 } else { 100.0 }
    }

    /// Visible sliders, by number.
    fn rows(&self) -> &'static [usize] {
        if self.rec.is_volume() { &[0, 1, 2, 8, 9, 10, 11] } else { &[0, 1, 2, 3, 4, 5, 6, 7] }
    }

    /// Visible value rows: (index in VALUE_ROWS).
    fn value_rows(&self) -> &'static [usize] {
        if self.rec.is_volume() { &[0, 1, 2, 7] } else { &[0, 1, 2, 3, 4, 5, 6] }
    }

    fn row_rect(&self, i: usize) -> R4 {
        moved_by(self.lab_el(SLIDER[i].0), SLIDERS.0, SLIDERS.1)
    }

    fn number_rect(&self, i: usize) -> R4 {
        let r = self.row_rect(i);
        moved_by(self.lab_el("slider text"), r.0, r.1)
    }

    /// The pointer is on the bars at (x, y): every slider whose row has y takes the place's value,
    /// wherever x is (0x4ba300).
    fn slide(&mut self, x: i32, y: i32) -> bool {
        let mut any = false;
        for &i in self.rows() {
            let r = self.row_rect(i);
            if y >= r.1 && y < r.3 {
                let old = self.value(i);
                self.set_part(i, 1.0 - (x - r.0) as f64 / 59.0);
                any |= self.value(i) != old;
            }
        }
        any
    }

    // ---- places ----

    /// A tray element (relative to tray k in materialcomposer.dat) in lab coordinates.
    fn tray_el(&self, k: usize, name: &str) -> R4 {
        moved_by(self.lab_el(name), TRAYS.0, TRAYS.1 + TRAY_STEP * k as i32)
    }

    fn tray_rect(&self, k: usize) -> R4 {
        let (x, y) = (TRAYS.0, TRAYS.1 + TRAY_STEP * k as i32);
        (x, y, x + 182, y + 100)
    }

    /// An element of the lab's middle part, below the title.
    fn mid_el(&self, name: &str) -> R4 {
        moved_by(self.lab_el(name), 0, 40)
    }

    fn lab_el(&self, name: &str) -> R4 {
        el_of(&self.ui, name)
    }

    fn edit_el(&self, name: &str) -> R4 {
        let at = self.panel.as_ref().map_or((0, 0), |p| p.at);
        moved_by(el_of(&self.edit, name), at.0, at.1)
    }

    /// Colour dot i: 0 to 4 the rows', 5 the volume colour's.
    fn dot_rect(&self, i: usize) -> R4 {
        if i == 5 {
            return moved_by(self.lab_el("volume color"), GRID_TOP.0, GRID_TOP.1);
        }
        let row = self.lab_el(COLOUR_ROWS[i]);
        moved_by(self.lab_el("color dot"), GRID_TOP.0 + row.0, GRID_TOP.1 + row.1)
    }

    /// Dot `col` of a row: 0 its own value, 1 to 4 the trays. Colour rows have the colour itself as 0.
    fn grid_rect(&self, colour: bool, row: usize, col: usize) -> R4 {
        if colour {
            if col == 0 {
                return self.dot_rect(row);
            }
            let r = self.lab_el(COLOUR_ROWS[row]);
            return moved_by(self.lab_el(["", "color grid dot 0", "color grid dot 1", "color grid dot 2", "color grid dot 3"][col]), GRID_TOP.0 + r.0, GRID_TOP.1 + r.1);
        }
        let r = self.lab_el(VALUE_ROWS[row].0);
        moved_by(self.lab_el(["value grid dot 0", "value grid dot 1", "value grid dot 2", "value grid dot 3", "value grid dot 4"][col]), GRID_BOTTOM.0 + r.0, GRID_BOTTOM.1 + r.1)
    }

    /// The grid's dot at (x, y): (its channel, its column).
    fn grid_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        for row in 0..5 {
            for col in 1..5 {
                if inside(self.grid_rect(true, row, col), x, y) {
                    return Some((row, col));
                }
            }
        }
        for &row in self.value_rows() {
            for col in 0..5 {
                if inside(self.grid_rect(false, row, col), x, y) {
                    return Some((VALUE_ROWS[row].1, col));
                }
            }
        }
        None
    }

    /// The button is down over the grid (0x4baf80, 0x4bb250): the dot under it drives its row.
    /// With Ctrl the first two trays are blended, or in the third column three.
    fn grid_set(&mut self, x: i32, y: i32) -> bool {
        let Some((ch, col)) = self.grid_at(x, y) else { return false };
        let sel = match col {
            0 => matrec::SEL_NONE,
            3 if crate::numbox::MODS.get().ctrl => matrec::SEL_ABC,
            _ if crate::numbox::MODS.get().ctrl => matrec::SEL_AB,
            k => matrec::SEL_ONE[k - 1],
        };
        let c = &self.rec.ch[ch];
        if c.sel == sel && (sel != 0 || c.tex.iter().all(|t| t.is_none())) {
            return false;
        }
        self.route(ch, sel);
        self.update_preview();
        true
    }

    fn scale_rect(&self, k: usize) -> R4 {
        let r = moved_by(self.lab_el(["scale slider1", "scale slider2", "scale slider3", "scale slider4"][k]), SCALES.0, SCALES.1);
        (r.0, r.1 + self.bars[k], r.2, r.1 + SCALE_H)
    }

    // ---- textures ----

    /// Slot k's procedural texture, if it has one.
    pub fn slot_tex(&self, k: usize) -> Option<TexRef> {
        match self.trays.get(k)?.as_ref()? {
            Tex::Proc(t) => Some((t.clone(), Arc::new(reborn_core::bnoise::Perm::shared()?.clone()), reborn_core::material::TexSpace::identity())),
            Tex::Pict(_) => None,
        }
    }

    pub fn tray(&self, k: usize) -> Option<&Tex> {
        self.trays.get(k)?.as_ref()
    }

    /// Put a texture into tray k and into every channel that uses it (0x4b8e90). `keep`: the
    /// placement of the one it replaces stays when both are of a kind.
    pub fn set_tray(&mut self, k: usize, t: Tex, keep: bool) {
        self.keep_undo();
        let t = match &self.trays[k] {
            Some(old) if keep && old.is_picture() == t.is_picture() => t.with_mapping(old.mapping().clone()),
            _ => t,
        };
        self.rec.put_in_tray(k, &t);
        self.thumbs[k] = Some(thumbnails(&t));
        self.trays[k] = Some(t);
        self.update_preview();
    }

    pub fn set_slot_tex(&mut self, k: usize, t: TexRef) {
        if k < 4 {
            self.set_tray(k, Tex::Proc(t.0), false);
        }
    }

    /// Place tray k's texture another way.
    fn map(&mut self, k: usize, f: impl FnOnce(&mut Mapping)) {
        let Some(t) = self.trays[k].clone() else { return };
        let mut m = t.mapping().clone();
        f(&mut m);
        let t = t.with_mapping(m);
        self.rec.put_in_tray(k, &t);
        self.trays[k] = Some(t);
        self.update_preview();
    }

    /// The T button (0x4b7ff0): a texture where a picture or nothing was.
    fn make_texture(&mut self, k: usize) {
        if matches!(self.trays[k], Some(Tex::Proc(_))) {
            return;
        }
        if let Some(t) = self.new_texture() {
            self.set_tray(k, t, false);
        }
    }

    /// The P button (0x4b80e0): any of the scene's pictures.
    fn make_picture(&mut self, k: usize) {
        if matches!(self.trays[k], Some(Tex::Pict(_))) {
            return;
        }
        if self.pictures.is_empty() {
            self.request = Some(Ask::Picture(k));
            return;
        }
        let t = self.pictures[pick(&self.bryce, self.pictures.len())].1.clone();
        self.set_tray(k, t, false);
    }

    // ---- menus ----

    fn menu(&mut self, owner: String, items: Vec<String>, ticks: Vec<usize>, x: i32, y: i32) {
        self.by_menu = true;
        self.request = Some(Ask::Menu { owner, items, ticks, x, y });
    }

    /// Menu 0x320 of the preview's arrow (0x501ff0; real/lj1 s4).
    fn preview_menu(&mut self, x: i32, y: i32) {
        let t = self.look().ticks();
        self.menu("mat preview".into(), PREVIEW_MENU.map(String::from).to_vec(), t, x, y);
    }

    /// Menus 0x2bf and 0x2c0 of the shading arrow (0x4bbd90; real/lj1 s10).
    fn material_menu(&mut self, x: i32, y: i32) {
        let f = self.rec.flags;
        let tail = [(0x2000, true), (0x80, false), (0x20, false)];
        let (first, rest): (&[&str], &[u32]) = if self.rec.is_volume() { (&["Flat Shading", "Full Shading", "Light Sensitive"], &[0x8000, 0x4000]) } else { (&["Normal", "Blend Transparency", "Fuzzy", "Light"], &[0x10, 0x8000, 0x4000]) };
        let mut items: Vec<String> = first.iter().map(|s| s.to_string()).collect();
        let on = if self.rec.is_volume() { [0x100, 0x200, 0x400].iter().position(|b| f & b != 0) } else { Some([8, 2, 4].iter().position(|b| f & b != 0).map_or(0, |k| k + 1)) };
        let mut ticks: Vec<usize> = on.into_iter().collect();
        items.push("-".into());
        for ((b, set), n) in tail.into_iter().zip(["Additive", "Cast Shadows", "Receive Shadows"]) {
            if (f & b != 0) == set {
                ticks.push(items.len());
            }
            items.push(n.into());
        }
        for &b in rest {
            if f & b != 0 {
                ticks.push(items.len());
            }
            items.push(match b { 0x10 => "Distance Blur", 0x8000 => "Volume Blend - Altitude", _ => "Volume Blend - Distance" }.into());
        }
        self.menu("mat options".into(), items, ticks, x, y);
    }

    /// Menu 0x2be of a tray's mapping mode (0x4b83f0).
    fn mapping_menu(&mut self, k: usize, x: i32, y: i32) {
        let Some(t) = &self.trays[k] else { return };
        let m = t.mapping();
        let mut ticks = vec![m.mode.clamp(0, 10) as usize];
        if m.flags & 1 != 0 {
            ticks.push(12);
        }
        let mut items: Vec<String> = MAPPINGS.map(String::from).to_vec();
        items.extend(["-".into(), "Symmetric tiling".into()]);
        self.menu(format!("mat map {k}"), items, ticks, x, y);
    }

    /// The menu of a tray's name (0x4b81d0): the scene's pictures, or the texture library's groups.
    fn name_menu(&mut self, k: usize, x: i32, y: i32) {
        let Some(t) = self.trays[k].clone() else { return };
        let mods = crate::numbox::MODS.get();
        if mods.ctrl {
            return;
        }
        if mods.shift && !t.is_picture() && !reborn_core::envflag::flag("REBORN_LAB_NOTEXLIB") {
            self.request = Some(Ask::Textures(k));
            return;
        }
        let items: Vec<String> = if t.is_picture() { self.pictures.iter().map(|p| p.0.clone()).collect() } else { self.library().iter().map(|g| format!("{}>", g.0)).collect() };
        if !items.is_empty() {
            self.menu(format!("mat name {k}"), items, Vec::new(), x, y);
        }
    }

    /// The textures of the library's group shown as "name>".
    pub fn submenu(&self, item: &str) -> Vec<String> {
        let n = item.trim_end_matches('>');
        self.library.iter().flatten().find(|g| g.0 == n).map_or(Vec::new(), |g| g.1.iter().map(|t| t.0.clone()).collect())
    }

    /// An item of one of the lab's menus: `group` and `row` for a texture out of a submenu.
    pub fn choose(&mut self, owner: &str, item: &str, row: Option<usize>, group: Option<usize>) {
        let owner = owner.trim_end_matches('>');
        if let Some(k) = owner.strip_prefix("mat map ").and_then(|k| k.parse::<usize>().ok()) {
            if item == "Symmetric tiling" {
                self.keep_undo();
                self.map(k, |m| m.flags ^= 1);
            } else if let Some(mode) = MAPPINGS.iter().position(|m| *m == item) {
                self.keep_undo();
                self.map(k, |m| m.mode = mode as i32);
            }
            return;
        }
        if let Some(k) = owner.strip_prefix("mat name ").and_then(|k| k.parse::<usize>().ok()) {
            let t = match group {
                Some(g) => self.library().get(g).and_then(|g| g.1.iter().find(|t| t.0 == item)).map(|t| t.1.clone()),
                None => row.and_then(|r| self.pictures.get(r)).or_else(|| self.pictures.iter().find(|p| p.0 == item)).map(|p| p.1.clone()),
            };
            if let Some(t) = t {
                self.set_tray(k, t, true);
            }
            return;
        }
        if owner == "mat preview" {
            let mut l = self.look();
            l.pick(item);
            (self.close_up, self.neutral, self.preview_shape) = (l.close_up, l.neutral, l.shape);
            self.update_preview();
            return;
        }
        // 0x4bbd90: the shading modes put each other out, the rest go on and off.
        self.keep_undo();
        let f = &mut self.rec.flags;
        match item {
            "Normal" => *f &= !0xf,
            "Blend Transparency" => *f = *f & !0xf | 8,
            "Fuzzy" => *f = *f & !0xf | 2,
            "Light" => *f = *f & !0xf | 4,
            "Flat Shading" => *f = *f & !0x700 | 0x100,
            "Full Shading" => *f = *f & !0x700 | 0x200,
            "Light Sensitive" => *f = *f & !0x700 | 0x400,
            "Additive" => *f ^= 0x2000,
            "Cast Shadows" => *f ^= 0x80,
            "Receive Shadows" => *f ^= 0x20,
            "Distance Blur" => *f ^= 0x10,
            "Volume Blend - Altitude" => *f ^= 0x8000,
            "Volume Blend - Distance" => *f ^= 0x4000,
            _ => {}
        }
        self.update_preview();
    }

    /// The surface and volume knob (0x4b6b70): turning to volume takes the textures and values of
    /// transparency, reflection and bump, turning back those of the density.
    fn toggle_volume(&mut self) {
        self.keep_undo();
        let none = |c: &mut matrec::Channel| {
            c.sel = 0;
            c.tex = Default::default();
            c.value = 0.0;
        };
        if self.rec.is_volume() {
            self.rec.flags &= !0x700;
            none(&mut self.rec.ch[matrec::V_DENSITY]);
            self.emptied = vec![(matrec::V_DENSITY, self.rec.ch[matrec::V_DENSITY].clone())];
        } else {
            self.rec.flags = self.rec.flags & !0x600 | 0x100;
            for c in [matrec::V_TRANSPARENCY, matrec::V_REFLECTION, matrec::V_BUMP] {
                none(&mut self.rec.ch[c]);
            }
            self.emptied = [matrec::V_TRANSPARENCY, matrec::V_REFLECTION, matrec::V_BUMP].map(|c| (c, self.rec.ch[c].clone())).into();
        }
        self.rec.mark_textured();
        self.update_preview();
    }

    // ---- colours ----

    fn colour(&self, i: usize) -> Vec3 {
        if i == 5 { self.rec.volume_colour } else { self.rec.ch[i].colour }
    }

    pub fn set_color(&mut self, i: usize, c: Vec3) {
        self.keep_undo();
        if i == 5 {
            self.rec.volume_colour = c;
        } else if i < 5 {
            self.rec.ch[i].colour = c;
        }
        self.update_preview();
    }

    /// Where the colour strip opens: under the dot, kept on the lab at the right.
    fn strip_at(&self, i: usize) -> Option<(i32, i32, &Image)> {
        let img = img_of(&self.picker, "color picker image")?;
        let r = self.dot_rect(i);
        Some((r.0, r.3 + 2, img))
    }

    /// Open the numeric colour dialog on colour i (Alt and a click, real/mt8; Ctrl and Shift are plain
    /// ones, mt7, mt9). It takes the colour off the screen (0x4039ca GetPixel), where the dot's
    /// picture shows 255 as 254, and its first number is selected. REBORN_LAB_DLGCOLOR: the colour
    /// itself, as before.
    pub fn open_color_dialog(&mut self, i: usize) {
        self.picking = None;
        let mut c = self.colour(i);
        if !reborn_core::envflag::flag("REBORN_LAB_DLGCOLOR") {
            c = c.to_array().map(|v| (((v.clamp(0.0, 1.0) * 255.0) as u32 * 255) >> 8) as f32 / 255.0).into();
        }
        self.colordlg = crate::colordlg::ColorDialog::open(&self.bryce, c).map(|d| (i, d));
        if let Some((_, d)) = &mut self.colordlg {
            d.select_first();
        }
    }

    fn dlg_origin(&self) -> (i32, i32) {
        self.colordlg.as_ref().map_or((0, 0), |(_, d)| ((LAB_W - d.w + 1) / 2, (LAB_H - d.h + 1) / 2))
    }

    fn dlg_result(&mut self, r: crate::colordlg::ColorResult) -> LabResult {
        use crate::colordlg::ColorResult;
        match r {
            ColorResult::None => return LabResult::None,
            ColorResult::Redraw => {}
            ColorResult::Ok(c) => {
                if let Some((i, _)) = self.colordlg.take() {
                    self.set_color(i, c);
                }
            }
            ColorResult::Cancel => self.colordlg = None,
        }
        LabResult::Redraw
    }

    // ---- typing ----

    fn field_value(&self, f: Field) -> f64 {
        match f {
            Field::Slider(i) => self.value(i),
            Field::Panel(what, axis) => {
                let Some(m) = self.panel.as_ref().and_then(|p| self.trays[p.k].as_ref()).map(|t| t.mapping()) else { return 0.0 };
                match what {
                    0 => m.scale[axis] * 100.0,
                    1 => angles(m.quat)[axis],
                    _ => m.offset[axis] * 100.0,
                }
            }
        }
    }

    fn field_text(&self, f: Field) -> String {
        match f {
            Field::Slider(i) if matches!(i, REFRACTION | FUZZ) => whole(self.value(i)).to_string(),
            f => shown(self.field_value(f)),
        }
    }

    /// A white field of 64 x 18 centred on the number (0x50c3b0; real/lh3 s5: 472..535, 518..535
    /// for the first).
    fn field_rect(&self, f: Field) -> R4 {
        let r = match f {
            Field::Slider(i) => self.number_rect(i),
            Field::Panel(what, axis) => self.edit_el(FIELDS[what][axis]),
        };
        let (x, y) = ((r.0 + r.2) / 2 - 32, (r.1 + r.3) / 2 - 9);
        (x, y, x + 64, y + 18)
    }

    /// The field over a number, all of it picked (0x50c3b0; real/lh3 s5).
    fn type_in(&mut self, f: Field) {
        let mut b = EditBox::new(&self.field_text(f), Rule::Number);
        b.select_all();
        self.typing = Some((f, b));
    }

    /// Take the number typed, or with `cancel` leave the value as it was.
    pub fn end_typing(&mut self, cancel: bool) {
        if cancel {
            self.typing = None;
        }
        self.commit_typing();
        self.note_now();
    }

    fn commit_typing(&mut self) {
        let Some((f, t)) = self.typing.take() else { return };
        if t.text().trim().is_empty() || t.text() == self.field_text(f) {
            return;
        }
        let v = t.number();
        self.keep_undo();
        match f {
            Field::Slider(i) => self.set_part(i, v / if matches!(i, REFRACTION | FUZZ) { 300.0 } else { 100.0 }),
            Field::Panel(what, axis) => {
                if let Some(k) = self.panel.as_ref().map(|p| p.k) {
                    self.map(k, |m| match what {
                        0 => m.scale[axis] = v / 100.0,
                        1 => {
                            let mut a = angles(m.quat);
                            a[axis] = v;
                            m.quat = turned(a);
                        }
                        _ => m.offset[axis] = v / 100.0,
                    });
                }
                return;
            }
        }
        self.update_preview();
    }

    /// The field after `f`: the next slider's, or with the panel open its next number (0x4b5752).
    fn next_field(&self, f: Option<Field>) -> Field {
        if self.panel.is_some() {
            return match f {
                Some(Field::Panel(w, a)) if (w, a) != (2, 2) => Field::Panel(w + (a + 1) / 3, (a + 1) % 3),
                _ => Field::Panel(0, 0),
            };
        }
        let rows = self.rows();
        match f {
            Some(Field::Slider(i)) => Field::Slider(rows[rows.iter().position(|r| *r == i).map_or(0, |k| (k + 1) % rows.len())]),
            _ => Field::Slider(rows[0]),
        }
    }

    /// Scripts: type a value into slider i.
    pub fn type_value(&mut self, i: usize, t: &str) {
        self.typing = Some((Field::Slider(i.min(11)), EditBox::new(t, Rule::Number)));
        self.commit_typing();
    }

    pub fn key(&mut self, key: DlgKey) -> LabResult {
        if let Some((f, t)) = &mut self.typing {
            let f = *f;
            match key {
                DlgKey::Enter => self.end_typing(false),
                // Takes the number and opens the next one's field, after the last the first's (0x50c210).
                DlgKey::Tab => {
                    self.commit_typing();
                    self.type_in(self.next_field(Some(f)));
                }
                DlgKey::Edit(k) => drop(t.key(k)),
            }
            return LabResult::Redraw;
        }
        if self.colordlg.is_none() && key == DlgKey::Tab {
            self.type_in(self.next_field(None));
            return LabResult::Redraw;
        }
        let Some((_, d)) = &mut self.colordlg else { return LabResult::None };
        let r = d.key(key);
        self.dlg_result(r)
    }

    /// Ctrl and a letter: Z undoes the last change, C and V copy and paste the material.
    pub fn hotkey(&mut self, c: &str) -> bool {
        match c.to_ascii_lowercase().as_str() {
            "z" => self.undo(),
            "c" => self.copy(),
            "v" => self.paste(),
            _ => return false,
        }
        true
    }
}

impl MatLab {
    // ---- the mouse ----

    /// What of the panel is at (x, y): the panel's own controls win over the trays under it.
    fn on_panel(&self, x: i32, y: i32) -> bool {
        let Some(img) = self.panel.as_ref().and_then(|_| img_of(&self.edit, "proc edit bk")) else { return false };
        let r = self.edit_el("proc edit bk");
        inside(r, x, y) && img.px.get(((y - r.1) as usize) * img.w + (x - r.0) as usize).is_some_and(|p| p[3] > 200)
    }

    /// The part of one of the panel's three pictures under the pointer: its mask's alpha is the
    /// part's number (0x4bd5a0).
    fn panel_part(&self, x: i32, y: i32) -> Option<(usize, u8)> {
        for (what, c) in CONTROLS.iter().enumerate() {
            let r = self.edit_el(c);
            if let Some(m) = state_image(&self.edit, c, 0).filter(|_| inside(r, x, y)) {
                let n = m.px.get((y - r.1) as usize * m.w + (x - r.0) as usize).map_or(0, |p| p[3]);
                return (n > 0 && n < 0x40).then_some((what, n));
            }
        }
        None
    }

    fn press_panel(&mut self, x: i32, y: i32) -> LabResult {
        if inside(self.edit_el("ok"), x, y) {
            self.panel = None;
            return LabResult::Redraw;
        }
        for (k, b) in ["a button", "b button", "c button", "d button"].into_iter().enumerate() {
            if inside(self.edit_el(b), x, y) {
                self.open_panel(k, (0, 0));
                return LabResult::Redraw;
            }
        }
        for (what, names) in FIELDS.iter().enumerate() {
            for (axis, n) in names.iter().enumerate() {
                if inside(self.edit_el(n), x, y) {
                    if crate::numbox::MODS.get().shift {
                        self.keep_undo();
                        self.hold = Some(Hold::Field { what, axis, x });
                    } else {
                        self.type_in(Field::Panel(what, axis));
                    }
                    return LabResult::Redraw;
                }
            }
        }
        if let Some((what, part)) = self.panel_part(x, y) {
            self.keep_undo();
            self.hold = Some(Hold::Turn { what, part, x });
            return LabResult::Redraw;
        }
        self.hold = Some(Hold::Panel { x, y });
        LabResult::Redraw
    }

    /// The edit button (0x4b68a2): the panel on tray k, its corner at the press unless it is open.
    pub fn open_panel(&mut self, k: usize, at: (i32, i32)) {
        if self.trays[k].is_none() {
            self.keep_undo();
            self.make_texture(k);
        }
        let at = self.panel.as_ref().map_or(at, |p| p.at);
        self.panel = Some(Panel { k, at });
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        self.by_menu = false;
        self.hold = None;
        self.busy = !reborn_core::envflag::flag("REBORN_LAB_LIVEPREVIEW");
        let r = self.pressed(x, y);
        if !matches!(self.hold, Some(Hold::Sliders | Hold::Number { .. } | Hold::Grid | Hold::Scale { .. } | Hold::Turn { .. } | Hold::Field { .. })) {
            self.flush_preview();
        }
        if self.hold.as_ref().is_none_or(|h| matches!(h, Hold::Button)) && self.picking.is_none() && self.typing.is_none() && self.colordlg.is_none() && self.panel.is_none() && self.lit.as_ref().is_none_or(|l| l.name != "standard mat") {
            self.lit = self.press_lit(x, y);
            self.hold = Some(Hold::Button);
        }
        r
    }

    fn flush_preview(&mut self) {
        self.busy = false;
        if std::mem::take(&mut self.stale) {
            self.update_preview();
        }
    }

    fn pressed(&mut self, x: i32, y: i32) -> LabResult {
        self.at = (x, y);
        if self.colordlg.is_some() {
            let (dx, dy) = self.dlg_origin();
            let r = self.colordlg.as_mut().unwrap().1.press(x - dx, y - dy);
            return self.dlg_result(r);
        }
        if let Some((f, r)) = self.typing.as_ref().map(|(f, _)| (*f, self.field_rect(self.typing.as_ref().unwrap().0))) {
            // In the field itself the press puts the caret there (real/li2 s35 to s39: 2 and 0 typed
            // into 100 after a second click).
            if inside(r, x, y) {
                let place = Place { r: [r.0, r.1, r.2, r.3], centre: true };
                self.typing.as_mut().unwrap().1.press(place, x, false);
                self.hold = Some(Hold::Mark(f));
                return LabResult::Redraw;
            }
            self.commit_typing();
        }
        if self.on_panel(x, y) {
            return self.press_panel(x, y);
        }
        for k in 0..4 {
            if !inside(self.tray_rect(k), x, y) || self.trays[k].is_none() {
                continue;
            }
            let hit = |n: &str| inside(self.tray_el(k, n), x, y);
            if hit("tray edit button") {
                self.open_panel(k, (x, y));
            } else if hit("tray deep edit") || reborn_core::envflag::flag("REBORN_LAB_THUMBEDIT") && ["tray color", "tray alpha", "tray bump"].into_iter().any(hit) {
                // The pictures do nothing (0x4b6946; real/mu2). REBORN_LAB_THUMBEDIT: the editor too.
                self.request = Some(Ask::Deep(k));
            } else if hit("tray name popup") || hit("tray name") {
                self.name_menu(k, x, y);
            } else if hit("tray map popup") || hit("tray mapping mode") {
                self.mapping_menu(k, x, y);
            } else if hit("tray texture sel") {
                self.make_texture(k);
            } else if hit("tray pict sel") {
                self.make_picture(k);
            } else {
                return LabResult::None;
            }
            return LabResult::Redraw;
        }
        if let Some(n) = self.time.as_ref().and_then(|t| t.hit(x, y - TC_Y)) {
            match n {
                "ok" | "cancel" if !reborn_core::envflag::flag("REBORN_OK_ONPRESS") => {
                    self.lit = Some(self.time_lit(n, 256));
                    self.hold = Some(Hold::Shut(n == "ok"));
                }
                "ok" => return LabResult::Ok,
                "cancel" => return LabResult::Cancel,
                "time options" => self.menu("mat time".into(), ["Animation Setup...", "-", "Ticker Marks>"].map(String::from).to_vec(), Vec::new(), x, y),
                "scrubber" | "guideline" => {
                    self.time.as_ref().map(|t| t.used("scrubber"));
                    self.hold = Some(Hold::Scrub { x });
                }
                n => {
                    self.time.as_ref().map(|t| t.used(n));
                    self.hold = Some(Hold::Button);
                    self.request = Some(Ask::Time(n));
                }
            }
            return LabResult::Redraw;
        }
        if inside((PREVIEW.0, PREVIEW.1, PREVIEW.0 + 96, PREVIEW.1 + 96), x, y) {
            if crate::numbox::MODS.get().alt {
                self.view = Self::VIEW;
                self.update_preview();
            } else {
                self.hold = Some(Hold::View { x, y });
                self.turning = true;
                self.update_preview();
            }
            return LabResult::Redraw;
        }
        let hit = |n: &str| inside(self.mid_el(n), x, y);
        if hit("down arrow") {
            self.preview_menu(x, y);
        } else if hit("shading mode") {
            self.material_menu(x, y);
        } else if hit("right arrow") {
            self.request = Some(Ask::Materials);
        } else if hit("copy") {
            self.copy();
        } else if hit("paste") {
            self.paste();
        } else if hit("reset") {
            self.reset();
        } else if hit("randomize") {
            self.randomize();
        } else if hit("standard mat") || hit("volume text") {
            self.toggle_volume();
        } else {
            return self.press_values(x, y);
        }
        LabResult::Redraw
    }

    /// The bars, numbers, dots and scale bars.
    fn press_values(&mut self, x: i32, y: i32) -> LabResult {
        for &i in self.rows() {
            if inside(self.number_rect(i), x, y) {
                // A click opens the number to type in (real/lh3 s5), Shift moves it finely (0x4ba6a0).
                if crate::numbox::MODS.get().shift {
                    self.keep_undo();
                    self.hold = Some(Hold::Number { i, x });
                } else {
                    self.type_in(Field::Slider(i));
                }
                return LabResult::Redraw;
            }
        }
        if self.rows().iter().any(|&i| inside(self.row_rect(i), x, y)) {
            self.keep_undo();
            self.hold = Some(Hold::Sliders);
            if self.slide(x, y) {
                self.update_preview();
            }
            return LabResult::Redraw;
        }
        for k in 0..4 {
            if self.trays[k].is_some() && inside(self.scale_rect(k), x, y) {
                self.keep_undo();
                let start = self.trays[k].as_ref().unwrap().mapping().scale;
                self.hold = Some(Hold::Scale { k, y, start, moved: false });
                return LabResult::Redraw;
            }
        }
        for i in 0..6 {
            if inside(self.dot_rect(i), x, y) {
                // The strip under the dot while the button is held (real/lj2 s8): a double click has
                // no dialog in the original (s13). REBORN_LAB_DBLCOLOR: it opens the numbers, as before.
                let twice = self.last_dot.is_some_and(|(k, t)| k == i && t.elapsed().as_millis() < 450);
                self.last_dot = Some((i, std::time::Instant::now()));
                if twice && reborn_core::envflag::flag("REBORN_LAB_DBLCOLOR") || crate::numbox::MODS.get().alt {
                    self.last_dot = None;
                    self.open_color_dialog(i);
                } else {
                    self.picking = Some((i, x, y));
                }
                return LabResult::Redraw;
            }
        }
        if self.grid_at(x, y).is_some() {
            self.keep_undo();
            self.hold = Some(Hold::Grid);
            self.grid_set(x, y);
            return LabResult::Redraw;
        }
        LabResult::None
    }

    /// The pointer moved: what is held, and the status line and the lit control with it unless a button is
    /// held or a number typed (real/lh3 s5: "Set Value" stays with the pointer away).
    /// Another window came over the lab: the button's release went to that.
    pub fn let_go(&mut self) {
        self.hold = None;
    }

    pub fn motion(&mut self, x: i32, y: i32) -> LabResult {
        // The menu is gone, and its button's release with it.
        if std::mem::take(&mut self.by_menu) {
            self.hold = None;
        }
        let r = self.moved(x, y);
        self.at = (x, y);
        let (note, lit) = (self.note, self.lit.clone());
        self.note_now();
        if r == LabResult::None && (note != self.note || lit != self.lit) { LabResult::Redraw } else { r }
    }

    /// The status line and the lit control for where the pointer is now.
    fn note_now(&mut self) {
        if self.hold.is_none() && self.typing.is_none() && self.colordlg.is_none() && self.picking.is_none() {
            self.note = self.note_at(self.at.0, self.at.1);
            self.lit = self.lit_at(self.at.0, self.at.1);
        }
    }

    fn moved(&mut self, x: i32, y: i32) -> LabResult {
        if self.colordlg.is_some() {
            let (dx, dy) = self.dlg_origin();
            let r = self.colordlg.as_mut().unwrap().1.motion(x - dx, y - dy);
            return self.dlg_result(r);
        }
        if let Some((_, px, py)) = &mut self.picking {
            (*px, *py) = (x, y);
            return LabResult::Redraw;
        }
        let shift = crate::numbox::MODS.get().shift;
        let Some(mut hold) = self.hold.take() else { return LabResult::None };
        let mut r = LabResult::None;
        match &mut hold {
            Hold::Sliders => {
                if self.slide(x, y) {
                    self.update_preview();
                    r = LabResult::Redraw;
                }
            }
            // A thousandth a pixel, less to the right (0x4ba7b0); refraction and fuzziness a unit.
            Hold::Mark(f) => {
                let q = self.field_rect(*f);
                if let Some((_, t)) = &mut self.typing {
                    t.drag(Place { r: [q.0, q.1, q.2, q.3], centre: true }, x);
                    r = LabResult::Redraw;
                }
            }
            Hold::Number { i, x: from } if x != *from => {
                let whole = matches!(*i, REFRACTION | FUZZ);
                let step = if whole { 0.01 / 3.0 } else { 0.001 };
                let f = self.part(*i) - (x - *from) as f64 * step;
                self.set_part(*i, f);
                *from = x;
                self.update_preview();
                r = LabResult::Redraw;
            }
            Hold::Grid => {
                if self.grid_set(x, y) {
                    r = LabResult::Redraw;
                }
            }
            // 0x4b4d70: the bar's place gives the scale, with Shift by itself, else against the one
            // at the press.
            Hold::Scale { k, y: from, start, moved } if y != *from => {
                let k = *k;
                self.bars[k] = (self.bars[k] + y - *from).clamp(0, SCALE_H);
                *from = y;
                *moved = true;
                let f = self.bars[k] as f64 / SCALE_H as f64;
                let to = if shift {
                    [1.0 - f; 3]
                } else {
                    // Downwards is smaller: real/lj4 s8, ten pixels down, is 1 / 1.127.
                    let g = 0.5 + f;
                    start.map(|s| if g > 1.0 && s == 0.0 { 0.1 } else { s } / g)
                };
                self.map(k, |m| m.scale = to);
                r = LabResult::Redraw;
            }
            Hold::View { x: fx, y: fy } if (x, y) != (*fx, *fy) => {
                let (dx, dy) = ((x - *fx) as f64, (y - *fy) as f64);
                (*fx, *fy) = (x, y);
                turn_view(&mut self.view, dx, dy);
                self.update_preview();
                r = LabResult::Redraw;
            }
            Hold::Panel { x: fx, y: fy } if (x, y) != (*fx, *fy) => {
                if let Some(p) = &mut self.panel {
                    p.at = (p.at.0 + x - *fx, p.at.1 + y - *fy);
                }
                (*fx, *fy) = (x, y);
                r = LabResult::Redraw;
            }
            Hold::Turn { what, part, x: from } if x != *from => {
                let d = (x - *from) as f64;
                *from = x;
                // The numbers of the parts: scale 1 is the middle, all three (0x4bd9b0, 0x4bdda0).
                let axes: &[usize] = match (*what, *part) {
                    (0, 1) => &[0, 1, 2],
                    (0, p) => [&[0usize][..], &[1], &[2]][(p as usize - 2).min(2)],
                    (1, p) => [&[0usize][..], &[1], &[2]][(p as usize - 1).min(2)],
                    (_, 1 | 2) => &[1],
                    (_, 3 | 4) => &[0],
                    _ => &[2],
                };
                for &a in axes {
                    self.nudge(*what, a, d, shift);
                }
                r = LabResult::Redraw;
            }
            Hold::Field { what, axis, x: from } if x != *from => {
                let d = (x - *from) as f64;
                *from = x;
                self.nudge(*what, *axis, d, shift);
                r = LabResult::Redraw;
            }
            Hold::Scrub { x: from } if x != *from => {
                self.request = Some(Ask::Scrub(x - *from));
                *from = x;
                r = LabResult::Redraw;
            }
            _ => {}
        }
        self.hold = Some(hold);
        r
    }

    /// Move one of the panel's numbers by `d` pixels (0x4bcd30): a hundredth each, with Shift a
    /// thousandth; an angle by a degree, within 179.9 either way.
    fn nudge(&mut self, what: usize, axis: usize, d: f64, shift: bool) {
        let Some(k) = self.panel.as_ref().map(|p| p.k) else { return };
        let step = if shift { 0.001 } else { 0.01 };
        self.map(k, |m| match what {
            0 => m.scale[axis] += d * step,
            1 => {
                let mut a = angles(m.quat);
                a[axis] = (a[axis] + d).clamp(-179.9, 179.9);
                m.quat = turned(a);
            }
            _ => m.offset[axis] += d * step,
        });
    }

    pub fn release(&mut self, x: i32, y: i32) -> LabResult {
        self.at = (x, y);
        if let Some((_, d)) = &mut self.colordlg {
            let r = d.release();
            return self.dlg_result(r);
        }
        if let Some((i, _, _)) = self.picking.take() {
            if let Some(c) = self.seen.take() {
                self.set_color(i, Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) / 255.0);
            }
            self.note_now();
            return LabResult::Redraw;
        }
        let hold = self.hold.take();
        if let Some(Hold::Shut(ok)) = hold {
            return if ok { LabResult::Ok } else { LabResult::Cancel };
        }
        let held = hold.is_some();
        self.flush_preview();
        if std::mem::take(&mut self.turning) {
            self.update_preview();
        }
        if !held {
            return LabResult::None;
        }
        self.bars = [SCALE_REST; 4];
        self.note_now();
        LabResult::Redraw
    }

    /// Which text the status line has for the place (x, y): each element's record names one, at
    /// 0x194 (0x4b2b00). REBORN_LAB_NOSTATUS: none, as before.
    fn note_at(&self, x: i32, y: i32) -> Option<usize> {
        if reborn_core::envflag::flag("REBORN_LAB_NOSTATUS") {
            return None;
        }
        let of = |ui: &UiFile, n: &str| ui.elements.iter().find(|e| e.name == n).map(|e| e.pos[0] as usize).filter(|k| *k > 0);
        if self.on_panel(x, y) {
            let e = self.edit.elements.iter().filter(|e| e.name != "proc edit bk").find(|e| inside(self.edit_el(&e.name), x, y));
            return e.and_then(|e| of(&self.edit, &e.name)).or_else(|| of(&self.ui, "proc edit"));
        }
        for k in 0..4 {
            if !inside(self.tray_rect(k), x, y) {
                continue;
            }
            // An empty place names itself (real/li1 s41, li3 s36).
            if self.trays[k].is_none() {
                return of(&self.ui, &format!("tray {k}"));
            }
            for n in ["tray edit button", "tray deep edit", "tray name popup", "tray name", "tray color", "tray alpha", "tray bump", "tray texture sel", "tray pict sel", "tray map popup", "tray mapping mode"] {
                if inside(self.tray_el(k, n), x, y) {
                    return of(&self.ui, n);
                }
            }
            return of(&self.ui, &format!("tray {k}"));
        }
        for n in ["copy", "paste", "down arrow", "right arrow", "shading mode", "preview", "reset", "randomize", "standard mat", "volume text"] {
            if inside(self.mid_el(n), x, y)  {
                return of(&self.ui, n);
            }
        }
        for &i in self.rows() {
            if inside(self.row_rect(i), x, y) {
                return of(&self.ui, SLIDER[i].0);
            }
        }
        for i in 0..6 {
            if inside(self.dot_rect(i), x, y) {
                return of(&self.ui, if i == 5 { "volume color" } else { "color dot" });
            }
        }
        if let Some((ch, col)) = self.grid_at(x, y) {
            return of(&self.ui, &if ch < 5 { format!("color grid dot {}", col - 1) } else { format!("value grid dot {col}") });
        }
        for k in 0..4 {
            if self.trays[k].is_some() && inside(self.scale_rect(k), x, y) {
                return of(&self.ui, ["scale slider1", "scale slider2", "scale slider3", "scale slider4"][k]);
            }
        }
        self.time.as_ref().and_then(|t| t.note_at(x, y - TC_Y))
    }

    fn time_lit(&self, name: &'static str, k: u32) -> Lit {
        let r = moved_by(self.time.as_ref().map_or((0, 0, 0, 0), |t| el_of(&t.ui, name)), 0, TC_Y);
        Lit { file: 1, name, x: r.0, y: r.1, k }
    }

    /// The one pressed, or whose menu is open, lights fully (real/lj1 s4, s8, s10).
    fn press_lit(&self, x: i32, y: i32) -> Option<Lit> {
        if reborn_core::envflag::flag("REBORN_LAB_NOLIT") {
            return None;
        }
        for k in (0..4).filter(|k| self.trays[*k].is_some()) {
            for n in ["tray edit button", "tray deep edit", "tray name popup", "tray map popup", "tray texture sel", "tray pict sel"] {
                let r = self.tray_el(k, n);
                if inside(r, x, y) {
                    return Some(Lit { file: 0, name: n, x: r.0, y: r.1, k: 256 });
                }
            }
        }
        for n in ["copy", "paste", "down arrow", "right arrow", "shading mode", "reset", "randomize"] {
            let r = self.mid_el(n);
            if inside(r, x, y) {
                return Some(Lit { file: 0, name: n, x: r.0, y: r.1, k: 256 });
            }
        }
        let n = self.time.as_ref()?.hit(x, y - TC_Y).filter(|n| !matches!(*n, "guideline" | "scrubber"))?;
        Some(self.time_lit(n, 256))
    }

    /// The control that lights under the pointer: the knob (real/li1 s20) and, by half, the
    /// time controls (li2 s8 to s28; the previous, stop, next and end buttons by their likeness)
    /// and a tray's edit buttons (li3 s4, s6). OK, Cancel, the memory dots and the rest of the lab's
    /// buttons do not (li1 to li3).
    /// REBORN_LAB_NOLIT: none, as before.
    fn lit_at(&self, x: i32, y: i32) -> Option<Lit> {
        if reborn_core::envflag::flag("REBORN_LAB_NOLIT") {
            return None;
        }
        if self.on_panel(x, y) {
            return None;
        }
        for k in (0..4).filter(|k| self.trays[*k].is_some()) {
            for n in ["tray edit button", "tray deep edit"] {
                let r = self.tray_el(k, n);
                if inside(r, x, y) {
                    return Some(Lit { file: 0, name: n, x: r.0, y: r.1, k: 128 });
                }
            }
        }
        let r = self.mid_el("standard mat");
        if inside(r, x, y) {
            return Some(Lit { file: 0, name: "standard mat", x: r.0, y: r.1, k: 256 });
        }
        let t = self.time.as_ref()?;
        t.hover_at(x, y - TC_Y).map(|n| self.time_lit(n, 128))
    }

    // ---- scripts ----

    /// labmenu:<map|name|preview|material>,<tray>,<item>
    pub fn choose_nth(&mut self, kind: &str, k: usize, item: usize) {
        self.request = None;
        match kind {
            "map" => self.mapping_menu(k.min(3), 0, 0),
            "preview" => self.preview_menu(0, 0),
            "material" => self.material_menu(0, 0),
            _ => self.name_menu(k.min(3), 0, 0),
        }
        let Some(Ask::Menu { owner, items, .. }) = self.request.take() else { return };
        let Some(s) = items.get(item).cloned() else { return };
        if s.ends_with('>') {
            if let Some(t) = self.submenu(&s).first().cloned() {
                self.choose(&owner, &t, None, Some(item));
            }
        } else {
            self.choose(&owner, &s, Some(item), None);
        }
    }

    /// Route row (0 to 4 colours, 5 the volume colour, 6 on the value rows) to tray k.
    pub fn set_source(&mut self, row: usize, k: Option<usize>) {
        let ch = if row < 5 { row } else { VALUE_ROWS[row.saturating_sub(6).min(7)].1 };
        self.keep_undo();
        self.route(ch, k.map_or(0, |k| matrec::SEL_ONE[k.min(3)]));
        self.update_preview();
    }

    pub fn set_volume(&mut self, on: bool) {
        if on != self.rec.is_volume() {
            self.toggle_volume();
        }
    }

    pub fn set_value(&mut self, i: usize, v: f32) {
        self.keep_undo();
        self.set_part(i.min(11), v as f64 / if matches!(i, REFRACTION | FUZZ) { 300.0 } else { 100.0 });
        self.update_preview();
    }

    // ---- the look ----

    /// A text element's font, size, colour and layout flags from materialcomposer.dat (txel +
    /// fost); text elements without a style of their own use helvetica 12, grey 164 (the tray name and
    /// mapping mode in the real oldcanyon capture).
    fn text_style(&self, elem: &str) -> (String, f32, u32, u32) {
        let Some((_, style, flags)) = self.ui.texts.get(elem) else { return ("helvetica".into(), 12.0, 0xffa4a4a4, 0) };
        match self.ui.styles.get(style) {
            Some(st) => (st.font.clone(), st.size, st.argb, *flags),
            None => ("helvetica".into(), 12.0, 0xffa4a4a4, *flags),
        }
    }

    /// Draw the lab into a w x h buffer at (ox, oy). `ftext(px, [left, top, right, bottom], text, font,
    /// size, argb, flags)` draws with Bryce's outline fonts (false when the font is missing; the
    /// bitmap `text` is used then).
    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: BText, ftext: FText) {
        let styled = |px: &mut [[u8; 4]], elem: &str, r: R4, s: &str| {
            let (font, size, argb, flags) = self.text_style(elem);
            if !ftext(px, [ox + r.0, oy + r.1, ox + r.2, oy + r.3], s, &font, size, argb, flags) {
                text(px, ox + r.0, oy + r.1 + 3, s, [230, 230, 230, 255]);
            }
        };
        let volume = self.rec.is_volume();
        blit_k(px, w, h, &self.backs[volume as usize], ox, oy, OPAQUE, false);
        // The preview shows the render's own bytes (real/labcube2: 50 and 151 on the cube's faces).
        if let Some(p) = &self.preview {
            blit_k(px, w, h, p, ox + PREVIEW.0, oy + PREVIEW.1, OPAQUE, false);
        }
        // Each tray's scale bar, cut off at the grid's edge (real oldcanyon: rows 82 to 112).
        if let Some(bar) = img_of(&self.ui, "blue scale bar") {
            for k in (0..4).filter(|k| self.trays[*k].is_some()) {
                let r = self.scale_rect(k);
                let rows = (SCALES.1 + 59 - r.1).clamp(0, bar.h as i32) as usize;
                let cut = Image { w: bar.w, h: rows, px: bar.px[..rows * bar.w].to_vec() };
                blit_k(px, w, h, &cut, ox + r.0, oy + r.1, 256, true);
            }
        }
        for i in 0..6 {
            // A colour that a texture drives has no dot: the black hole shows (real/li3 s2, lj4 s2).
            // REBORN_LAB_BLACKDOT: a black dot, as before.
            if i < 5 && self.rec.ch[i].sel != 0 && !reborn_core::envflag::flag("REBORN_LAB_BLACKDOT") {
                continue;
            }
            // The one held shows what the strip gives instead.
            if self.picking.is_some_and(|p| p.0 == i) {
                continue;
            }
            let c = self.colour(i);
            self.draw_dot(px, w, h, ox, oy, i, [c.x, c.y, c.z].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8));
        }
        self.draw_sliders(px, w, h, ox, oy, &styled);
        // The dots: a blue one in the column that drives the row; colour rows have none for their own colour.
        for row in 0..5 {
            for col in Self::columns(self.rec.ch[row].sel).into_iter().filter(|c| *c > 0) {
                self.draw_grid(px, w, h, ox, oy, self.grid_rect(true, row, col));
            }
        }
        for &row in self.value_rows() {
            for col in Self::columns(self.rec.ch[VALUE_ROWS[row].1].sel) {
                self.draw_grid(px, w, h, ox, oy, self.grid_rect(false, row, col));
            }
        }
        if volume {
            let r = self.mid_el("standard mat");
            if let Some(i) = self.ui.images_by_id.get(&22) {
                blit(px, w, h, i, ox + r.0, oy + r.1);
            }
            let r = self.mid_el("volume text");
            if let Some(i) = self.ui.images_by_id.get(&23) {
                blit(px, w, h, i, ox + r.0, oy + r.1);
            }
            // The gauge's needle, from slow to fast (0x4b9e60).
            let r = moved_by(self.lab_el("quality gauge"), GRID_BOTTOM.0, GRID_BOTTOM.1);
            if let Some(i) = img_of(&self.ui, "gas gauge") {
                blit(px, w, h, i, ox + r.0 + ((r.2 - r.0 - i.w as i32) as f32 * self.rec.quality) as i32, oy + r.1);
            }
        }
        self.draw_trays(px, w, h, ox, oy, &styled);
        if let Some(tc) = &self.time {
            tc.draw_guide(px, w, h, ox, oy + TC_Y, self.guide, self.key_here, matches!(self.hold, Some(Hold::Scrub { .. })));
            tc.draw_dots(px, w, h, ox, oy + TC_Y, &self.dots);
            if !tc.draw_clock(px, ox, oy + TC_Y, &self.clock, false, ftext) {
                text(px, ox + 498, oy + 452, &self.clock, [230, 230, 230, 255]);
            }
        }
        // The medium Bryce names for the index, cut to a whole number, and for these five only (the
        // table at 0x4b9dcc; names from the file's own list).
        if !volume {
            let k = [100, 133, 152, 189, 242].iter().position(|v| *v == whole(self.value(REFRACTION)));
            if let Some(s) = k.and_then(|k| self.ui.help.get("refraction text")?.get(k)) {
                styled(px, "refraction text", moved_by(self.lab_el("refraction text"), GRID_BOTTOM.0, GRID_BOTTOM.1), s);
            }
        }
        if let Some(l) = self.lit.as_ref().filter(|_| !self.by_menu || self.menu_up.get()) {
            self.draw_lit(px, w, h, ox, oy, l);
        }
        // The status line: "mat comp mptxt", at the left, its ink's top at the rectangle's
        // (real/lh3 s5: from (776, 290)).
        if let Some(t) = self.note.and_then(|k| self.ui.help.get("multiplex text")?.get(k)) {
            let r = self.lab_el("statustext");
            let st = self.ui.styles.get("mat comp mptxt");
            let (font, size, argb) = st.map_or(("helvetica", 15.0, 0xffa5a5a5), |s| (s.font.as_str(), s.size, s.argb));
            ftext(px, [ox + r.0, oy + r.1, ox + LAB_W, (oy + r.1) * 16], t, font, size, argb, crate::lab::BASE);
        }
        self.draw_panel(px, w, h, ox, oy, ftext);
        self.draw_strip(px, w, h, ox, oy);
        if let Some((f, t)) = &self.typing {
            let r = self.field_rect(*f);
            let (x0, y0) = (ox + r.0, oy + r.1);
            for y in y0.max(0)..(y0 + 18).min(h as i32) {
                for x in x0.max(0)..(x0 + 64).min(w as i32) {
                    px[y as usize * w + x as usize] = [255, 255, 255, 255];
                }
            }
            t.draw(px, w, h, Place { r: [x0, y0, x0 + 64, y0 + 18], centre: true });
        }
        if let Some((_, d)) = &self.colordlg {
            let (x, y) = (ox + (LAB_W - d.w + 1) / 2, oy + (LAB_H - d.h + 1) / 2);
            crate::drop_shadow(&self.bryce, px, w, h, (x, y, d.w, d.h));
            d.draw(px, w, h, x, y, text);
        }
    }

    /// Colour dot i through the lab's "color dot" mask: its alpha alone counts, its shade does not
    /// (real/lg11 s1: white over a pixel of shade 191 and alpha 160 gives 162 where the shaded colour gave 122).
    fn draw_dot(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, i: usize, c: [u8; 3]) {
        if let Some(m) = img_of(&self.ui, "color dot") {
            let r = self.dot_rect(i);
            let dot = Image { w: m.w, h: m.h, px: m.px.iter().map(|p| [c[0], c[1], c[2], p[3]]).collect() };
            blit(px, w, h, &dot, ox + r.0, oy + r.1);
        }
    }

    /// Every dot is the first of the file's twelve (real/lj4 s17, all columns).
    fn draw_grid(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, r: R4) {
        if let Some(d) = img_of(&self.ui, "grid dot 1") {
            blit(px, w, h, d, ox + r.0, oy + r.1);
        }
    }

    /// The bars slide out from under the numbers: their first columns show, ending at the box (real
    /// oldcanyon: 0 shows just the cap, 100 the whole bar).
    fn draw_sliders(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, styled: &dyn Fn(&mut [[u8; 4]], &str, R4, &str)) {
        for &i in self.rows() {
            let r = self.row_rect(i);
            let f = self.part(i);
            let bar = img_of(&self.ui, if i >= 5 { "green side bar" } else if i == BUMP && f < 0.0 { "neg orange side bar" } else { "orange side bar" });
            if let Some(b) = bar {
                // What is left out is cut to whole pixels, not what shows (0x4ba0b0; real/lg11 s1:
                // ambience 19.7 shows 22 of 59 columns, refraction 100 of 300 28).
                let skip = ((1.0 - f.abs()) * 59.0 * 0.8).clamp(0.0, b.w as f64) as usize;
                let vis = b.w - skip;
                // Cut off at the slider's own 18 rows, the last two of its shadow missing (real/lg11 s1).
                let bh = b.h.min(18);
                let part = Image { w: vis, h: bh, px: (0..bh).flat_map(|y| (0..vis).map(move |x| y * b.w + x)).map(|k| b.px[k]).collect() };
                blit(px, w, h, &part, ox + r.0 + skip as i32, oy + r.1);
            }
            styled(px, "slider text", self.number_rect(i), &self.field_text(Field::Slider(i)));
        }
    }

    fn draw_trays(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, styled: &dyn Fn(&mut [[u8; 4]], &str, R4, &str)) {
        if let Some(tray) = img_of(&self.ui, "tray") {
            for k in 0..4 {
                let (Some(t), Some(th)) = (&self.trays[k], &self.thumbs[k]) else { continue };
                let (tx, ty) = (ox + TRAYS.0, oy + TRAYS.1 + TRAY_STEP * k as i32);
                blit(px, w, h, tray, tx, ty);
                for (j, im) in th.iter().enumerate() {
                    blit(px, w, h, im, tx + THUMBS[j], ty + THUMB_Y);
                }
                let name = match t.name() {
                    "" if t.is_picture() => "Picture",
                    "" => "Texture",
                    n => n,
                };
                styled(px, "tray name", self.tray_el(k, "tray name"), name);
                // The kind lights its button: T for a texture, P for a picture.
                let el = if t.is_picture() { "tray pict sel" } else { "tray texture sel" };
                if let Some(i) = img_of(&self.ui, el) {
                    let r = self.tray_el(k, el);
                    blit(px, w, h, i, ox + r.0, oy + r.1);
                }
                if let Some(m) = MAPPINGS.get(t.mapping().mode.max(0) as usize) {
                    styled(px, "tray mapping mode", self.tray_el(k, "tray mapping mode"), m);
                }
            }
        }
        // The tray well's shadow: "tray area mask" over the area and the trays in it, each pixel
        // moved toward the mask's colour by its alpha (real oldcanyon: the tray tops darken by
        // exactly (1 - a/255), e.g. 126 -> 79 at a = 94).
        if let Some(m) = img_of(&self.ui, "tray area mask") {
            for (i, q) in m.px.iter().enumerate().filter(|(_, q)| q[3] != 0) {
                let (sx, sy) = (ox + 447 + (i % m.w) as i32, oy + 39 + (i / m.w) as i32);
                if sx < 0 || sy < 0 || sx as usize >= w || sy as usize >= h {
                    continue;
                }
                let a = q[3] as u32;
                let d = &mut px[sy as usize * w + sx as usize];
                for c in 0..3 {
                    d[c] = ((d[c] as u32 * (255 - a) + q[c] as u32 * a + 127) / 255) as u8;
                }
            }
        }
    }

    fn draw_lit(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, l: &Lit) {
        // The knob: its lit picture for surfaces, the cloud for volumes (0x4b46f0).
        let img = match (l.file, l.name) {
            (0, "standard mat") if !self.rec.is_volume() => img_of(&self.ui, "surface pre"),
            (0, "standard mat") => img_of(&self.ui, "volume pre"),
            (0, n) => lit_image(&self.ui, n),
            (_, n) => self.time.as_ref().and_then(|t| lit_image(&t.ui, n)),
        };
        if let Some(i) = img {
            blit_k(px, w, h, i, ox + l.x, oy + l.y, l.k, true);
        }
    }

    /// The "Edit Texture" panel (0x4bc9d0; real/lj3 s5).
    fn draw_panel(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, ftext: FText) {
        let Some(p) = &self.panel else { return };
        if let Some(i) = img_of(&self.edit, "proc edit bk") {
            blit(px, w, h, i, ox + p.at.0, oy + p.at.1);
        }
        let b = ["a button", "b button", "c button", "d button"][p.k];
        let r = self.edit_el(b);
        if let Some(i) = state_image(&self.edit, b, 0) {
            blit(px, w, h, i, ox + r.0, oy + r.1);
        }
        // The part held, or under the pointer, shows its lit picture.
        let part = match &self.hold {
            Some(Hold::Turn { what, part, .. }) => Some((*what, *part, true)),
            None if self.typing.is_none() => self.panel_part(self.at.0, self.at.1).map(|(a, b)| (a, b, false)),
            _ => None,
        };
        if let Some((what, part, held)) = part {
            let (c, n) = (CONTROLS[what], if what == 0 { 4 } else if what == 1 { 3 } else { 6 });
            if let Some(i) = state_image(&self.edit, c, part as usize + if held { n } else { 0 }) {
                let r = self.edit_el(c);
                blit(px, w, h, i, ox + r.0, oy + r.1);
            }
        }
        let st = self.edit.styles.get("values");
        let (font, size, argb) = st.map_or(("helvetica", 10.0, 0xffffffff), |s| (s.font.as_str(), s.size, s.argb));
        for (what, names) in FIELDS.iter().enumerate() {
            for (axis, n) in names.iter().enumerate() {
                let r = self.edit_el(n);
                let flags = self.edit.texts.get(*n).map_or(0x23, |t| t.2);
                ftext(px, [ox + r.0, oy + r.1, ox + r.2, oy + r.3], &self.field_text(Field::Panel(what, axis)), font, size, argb, flags);
            }
        }
    }

    /// The colour strip under a held dot, which takes the colour under the pointer, on the strip or
    /// anywhere on the screen (0x403580; real/lj2 s8, s10).
    fn draw_strip(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32) {
        let Some((i, x, y)) = self.picking else { return };
        let Some((sx, sy, img)) = self.strip_at(i) else { return };
        let (sx, sy) = ((ox + sx).min(w as i32 - img.w as i32), oy + sy);
        let (x, y) = (ox + x, oy + y);
        blit_k(px, w, h, img, sx, sy, OPAQUE, false);
        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
            let mut p = px[y as usize * w + x as usize];
            // On the dot itself: the colour it has.
            if inside(self.dot_rect(i), x - ox, y - oy) {
                let c = self.colour(i);
                p = [c.x, c.y, c.z, 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8);
            }
            self.seen.set(Some([p[0], p[1], p[2]]));
            self.draw_dot(px, w, h, ox, oy, i, [p[0], p[1], p[2]]);
        }
    }

    // ---- the preview ----

    /// The preview's stage (0x4fee20, 0x4ffd20, 0x4ffa70, 0x501720): a floor, the lab's sky and camera, and
    /// one of its own shapes, or for "Current Selection" the one that stands for the selected
    /// object's kind (0x5010c0; gdb dumps labp, labball, labcyl, labcube2, labcone, labpyr, labtorus,
    /// labstone).
    /// Dragging a value leaves it as it is until the button is up: the original starts it (0x601d70)
    /// after each control's loop (0x4ba300, 0x4b4d70; real/li2 s43 to s47, lj4 s6).
    /// REBORN_LAB_LIVEPREVIEW: with every step, as before.
    pub fn update_preview(&mut self) {
        if self.busy {
            self.stale = true;
            return;
        }
        if let Ok(mut k) = LAST_LOOK.lock() {
            *k = Some(self.look());
        }
        let sc = self.stage();
        self.preview = Some(if self.turning && !reborn_core::envflag::flag("REBORN_LAB_DRAGSHADED") {
            stage_wire(&sc, 96, 96, false, &[])
        } else {
            let rgb = sc.adaptive_render(&RenderSettings { width: 96, height: 96, aa: 1, max_depth: 4 });
            Image { w: 96, h: 96, px: rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() }
        });
    }

    fn look(&self) -> Look {
        Look { shape: self.preview_shape, close_up: self.close_up, neutral: self.neutral, view: self.view }
    }

    /// The preview's own small scene.
    fn stage(&mut self) -> reborn_core::scene::Scene {
        let own = Own { shape: self.sel_shape.clone(), sky: self.own_sky.clone(), sun: self.own_sun };
        self.look().stage(self.rec.material(), &own, &mut self.terrain)
    }

    /// The lab world's own sky (C3dBaseSky 0x233f0a0 in labp/labdump.bin, real Bryce), as the
    /// exact Bryce dome: flags 0x3e000083 (mode 3, Soft; no clouds, sun not linked), base colour
    /// (record 368, memory +0x1d8) (0.2, 0.2, 1.0), horizon, cirrus, haze and fog colours white,
    /// haze amount 0.4 (record 456, memory +0x238), shadow 0.1 (record 416), haze-path scale
    /// (record 0x110, memory +0x168) 36.1328, sun sizes / halo / tint the record defaults
    /// (1, 4, 1, 5, 2.5 and 1, 1), no stars. Slot pairing in docs/re-notes/lab-preview.md.
    /// Used by the lab's Current Selection preview and the Materials library preview.
    pub fn lab_sky(sky: &mut reborn_core::sky::Sky) {
        use reborn_core::sky::{BryceDome, SkyMode};
        sky.bryce = Some(BryceDome {
            mode: SkyMode::Soft,
            sky_color: Vec3::new(0.2, 0.2, 1.0),
            horizon_color: Vec3::ONE,
            haze_amount: 0.4,
            cloud_color: Vec3::ONE,
            flags: 0x3e00_0083,
            scale: 36.132_812_5,
            sizes: [1.0, 4.0, 1.0, 5.0, 2.5],
            stars: (0, 0, 0),
            tint_k: (1.0, 1.0),
            phase: [0.0; 4],
            bow: [0.0; 7],
        });
        sky.bryce_clouds = None;
        sky.flags = 0x3e00_0083;
        sky.haze_color = Vec3::ONE;
        sky.fog_color = Vec3::ONE;
        sky.fog_density = 0.0;
        sky.fog_density_raw = 0.0;
        sky.diffuse_floor = 0.1;
        // The lab sun's colour (1, 1, 1) at the sky set-up's sun intensity 287/255 (0x5901e0, as
        // br3.rs applies to scene suns): the real library preview's lit floor 151 =
        // (0.499 · 1.1255 · cos 45° + 0.1965) · 255. REBORN_LAB_SUN1 keeps intensity 1.
        if !reborn_core::envflag::flag("REBORN_LAB_SUN1") {
            sky.sun_color = Vec3::splat(287.0 / 255.0);
        }
        // Ambient colour (record 424, memory +0x210) white at intensity 1.0 (record 436, memory
        // +0x220, the scene sky's 1.0 sits there too); fill rule as br3.rs reads flags (no 0x100).
        // REBORN_LAB_PRESETAMB keeps the preset ambient.
        if !reborn_core::envflag::flag("REBORN_LAB_PRESETAMB") {
            sky.ambient = Vec3::ONE;
            sky.exact_fill = true;
        }
        sky.cloud_cover = 0.0;
        sky.night = 0.0;
    }

    /// The lab world's floor material (C3dBaseMaterial 0x23145e8, the lab plane's +0x88c, in
    /// labp/labdump.bin): colour blocks 0x2c apart in record order from +0x178 (diffuse colour
    /// 0.499 grey, ambient / specular colours white, spec exp 0.8, transparency colour white),
    /// then values 0x1c apart from +0x254 (diffusion 1.0, ambience 0.1965, the rest 0).
    pub fn lab_floor() -> Material {
        Self::lab_floor_coloured(0.499)
    }

    fn lab_floor_coloured(grey: f32) -> Material {
        let mut m = Material::matte(Vec3::splat(grey));
        m.diffuse = 1.0;
        m.ambient = 0.1965;
        m.ambient_color = Some(Vec3::ONE);
        // Its specular halo is 0.8 grey (the record above, and real/lg11 s1's swatch).
        m.spec_exp = Some(Vec3::splat(0.8));
        m.specular = 0.0;
        m
    }

    /// Bryce's default material, which new objects and a selected group open with: the floor's
    /// values with a diffuse colour of 127/255 (0.49803924 as the float read from labgrp/labdump.bin,
    /// material 0x22b3f58 +0x178; the floor's is 0.499). The group preview's terrain walls were a level
    /// brighter than real at 0.499 (preview error 0.14 -> 0.00).
    /// REBORN_DEFMAT_499 keeps the floor's 0.499.
    pub fn lab_default() -> Material {
        let c = if !reborn_core::envflag::flag("REBORN_DEFMAT_499") { 127.0 / 255.0 } else { 0.499 };
        Self::lab_floor_coloured(c)
    }
}

/// A preview camera's yaw, pitch and distance, and its 2D pan.
pub type View = (f64, f64, f64, (f32, f32));

/// A drag in a preview by so much turns its camera (0x5025f0), with Ctrl brings it nearer.
pub fn turn_view(v: &mut View, dx: f64, dy: f64) {
    // With Alt, pressed on the way too, it is back as it was (0x502706; real/pd5 s11).
    if crate::numbox::MODS.get().alt {
        *v = MatLab::VIEW;
    } else if crate::numbox::SPACE.get() {
        // With the space bar the picture slides (0x5027e0).
        v.3 .0 += dx as f32 * 0.001;
        v.3 .1 += dy as f32 * 0.001;
    } else if crate::numbox::MODS.get().ctrl {
        v.2 += dy * 0.02;
        v.0 += dx * 0.01;
    } else {
        v.0 += dx * 0.01;
        v.1 += dy * 0.01;
    }
}

/// That view's camera, turned by the pitch, then the yaw, about the floor's middle (0x52e6d0).
pub fn view_camera((yaw, pitch, far, pan): View, fov: f32) -> reborn_core::scene::Camera {
    let turn = Mat3::from_rotation_y(yaw as f32) * Mat3::from_rotation_x(pitch as f32);
    let eye = turn * Vec3::new(0.0, 1.25, far as f32);
    let mut c = reborn_core::scene::Camera::look(eye, eye + turn * Vec3::Z * 4.596, fov);
    if pitch != 0.0 {
        c.up = Some(turn * Vec3::Y);
    }
    c.pan = pan;
    c
}

/// How the lab's preview was last set, kept while the program runs, also when the lab was left by
/// Escape (real/mm7 s12: the cone again; ll1 s22: near and turned as before).
static LAST_LOOK: std::sync::Mutex<Option<Look>> = std::sync::Mutex::new(None);

/// What the preview of the Materials Lab and of the libraries shows, and how: their menu.
#[derive(Clone)]
pub struct Look {
    /// 0 sphere, 1 box, 2 ground, 3 the selection, 4 cone, 5 cylinder, 6 terrain, 7 torus.
    pub shape: usize,
    pub close_up: bool,
    /// Neutral sky and ground.
    pub neutral: [bool; 2],
    /// The camera's turn: yaw, pitch and distance (0x4ffd20), and its 2D pan.
    pub view: View,
}

/// The document's part in that preview: the selection's shape, its sky and a sun linked to the view.
#[derive(Clone, Default)]
pub struct Own {
    pub shape: Option<reborn_core::scene::Shape>,
    pub sky: Option<reborn_core::sky::Sky>,
    pub sun: Option<Vec3>,
}

/// The preview's menu.
pub const PREVIEW_MENU: [&str; 14] = ["Normal View", "Up Close", "-", "Render With Neutral Sky", "Render With Neutral Ground", "-", "Current Selection", "Box", "Sphere", "Cone", "Cylinder", "Terrain", "Ground", "Torus"];

impl Look {
    /// The camera back as it was: a click with Alt (0x502520).
    pub fn straight(&mut self) {
        self.view = MatLab::VIEW;
    }

    /// As it is when a lab or a library opens (0x4ff212).
    pub fn new(shape: usize) -> Look {
        Look { shape, close_up: false, neutral: [true; 2], view: MatLab::VIEW }
    }

    /// The menu's ticks. The view itself has none, normal or close (real/lj1 s4).
    pub fn ticks(&self) -> Vec<usize> {
        let mut t: Vec<usize> = (0..2).filter(|k| self.neutral[*k]).map(|k| 3 + k).collect();
        t.push(match self.shape {
            3 => 6,
            1 => 7,
            0 => 8,
            4 => 9,
            5 => 10,
            6 => 11,
            2 => 12,
            _ => 13,
        });
        t
    }

    pub fn pick(&mut self, item: &str) {
        match item {
            "Normal View" => self.close_up = false,
            "Up Close" => self.close_up = true,
            "Render With Neutral Sky" => self.neutral[0] ^= true,
            "Render With Neutral Ground" => self.neutral[1] ^= true,
            _ => self.shape = ["Sphere", "Box", "Ground", "Current Selection", "Cone", "Cylinder", "Terrain", "Torus"].iter().position(|s| *s == item).unwrap_or(3),
        }
    }

    /// The small scene, its thing wearing `mat`; `terrain`: the new terrain it may need, kept.
    pub fn stage(&self, mat: Material, own: &Own, terrain: &mut Option<reborn_core::scene::Shape>) -> reborn_core::scene::Scene {
        use reborn_core::scene::{Object, Shape, Xform};
        let mut sc = reborn_core::presets::classic();
        sc.lights.clear();
        let object = |name: &str, shape: Shape, material: Material, m: Mat3, at: Vec3| Object { csg: None, name: name.into(), shape, material, xform: Xform::from_world(m, at), light_box: false, unrendered: false, wire: None };
        let ground = self.shape == 2;
        // Without the neutral ground, and for the ground alone, the floor has the material itself (0x501f4e).
        let floor = if ground || !self.neutral[1] { mat.clone() } else { MatLab::lab_floor() };
        sc.objects = vec![object("floor", Shape::Plane { y: 0.0 }, floor, Mat3::IDENTITY, Vec3::ZERO)];
        if ground || !self.neutral[1] {
            sc.objects[0].place_textures();
        }
        let cube = || Shape::Cube { min: Vec3::splat(-0.5), max: Vec3::splat(0.5) };
        let ball = || Shape::Sphere { center: Vec3::ZERO, radius: 0.5 };
        let whole = Mat3::from_diagonal(Vec3::splat(2.5));
        let up = Vec3::new(0.0, 1.26, 0.0);
        // A torus and a disk stand upright in the xy plane: m2 rows (0.3125, 0, 0), (0, 0, -0.375),
        // (0, 0.3125, 0) and (1.25, 0, 0), (0, 0, -1), (0, 1.25, 0). Ours: ring 1.5, tube 0.5, so
        // twice m2, and a disk of radius 0.5.
        let torus = || (Shape::Torus { ring: 1.5, tube: 0.5 }, Mat3::from_cols(Vec3::new(0.625, 0.0, 0.0), Vec3::new(0.0, 0.0, -0.75), Vec3::new(0.0, 0.625, 0.0)), Vec3::new(0.0, 1.25, 0.0));
        let disk = || (Shape::Disk, Mat3::from_cols(Vec3::new(2.5, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 2.5, 0.0)), up);
        let (shape, m, at) = match self.shape {
            1 => (cube(), whole, up),
            4 => (Shape::Cone, whole, up),
            5 => (Shape::Cylinder, whole, up),
            // 0x500850: a new terrain 8 x 2 x 8.
            6 => (terrain.get_or_insert_with(crate::new_terrain_shape).clone(), Mat3::from_diagonal(Vec3::new(8.0, 2.0, 8.0)), Vec3::new(0.0, 1.25, 0.0)),
            7 => torus(),
            3 => match &own.shape {
                Some(s @ Shape::Terrain(t)) if t.mirror => (s.clone(), Mat3::from_diagonal(Vec3::splat(3.0)), up),
                Some(s @ Shape::Terrain(_)) => (s.clone(), Mat3::from_diagonal(Vec3::new(6.0, 1.5, 6.0)), Vec3::new(0.0, 0.91, 0.0)),
                Some(Shape::Cylinder) => (Shape::Cylinder, whole, up),
                Some(Shape::Cube { .. }) => (cube(), whole, up),
                // A cone and a pyramid show the upright disk, a mesh the ball.
                Some(Shape::Cone) => disk(),
                Some(Shape::Mesh(m)) if m.primitive == Some("C3dPyramid") => disk(),
                Some(Shape::Torus { .. }) => torus(),
                _ => (ball(), whole, up),
            },
            _ => (ball(), whole, up),
        };
        if !ground {
            let mut o = object("ball", shape, mat, m, at);
            o.place_textures();
            sc.objects.push(o);
        }
        sc.sky.haze_density = 0.0;
        sc.sky.cloud_cover = 0.0;
        sc.sky.bryce = None;
        sc.sky.bryce_clouds = None;
        sc.sky.night = 0.0;
        // The lab's sun as dumped (sky +0x348, white): the library preview uses the same.
        sc.sky.sun_dir = Vec3::new(1.0, 1.0, 0.0).normalize();
        sc.sky.sun_color = Vec3::ONE;
        match own.sky.as_ref().filter(|_| !self.neutral[0]) {
            Some(s) => {
                sc.sky = s.clone();
                // A sun linked to the view goes with the lab's own (real/mu3 s14).
                if let Some(v) = own.sun {
                    let (yaw, pitch, ..) = self.view;
                    sc.sky.sun_dir = Mat3::from_rotation_y(yaw as f32) * Mat3::from_rotation_x(pitch as f32) * v;
                }
            }
            None => MatLab::lab_sky(&mut sc.sky),
        }
        sc.camera = view_camera(self.view, 48.0);
        // Up Close halves the 2D zoom (0x5021f0).
        if self.close_up {
            sc.camera.zoom = (0.5, 0.5);
        }
        // The preview's one sample per pixel goes through the pixel's corner, and it is drawn by
        // Bryce's adaptive renderer (gdb labprobe9.sh, labgrp3/). Preview error against real captures: sphere
        // 0.00, cone 0.00, pyramid 0.00, torus 0.02, cylinder 0.09, group 0.14, oldcanyon terrain 0.14, cube 0.28.
        sc.sample_corner = true;
        sc.jitter_grid = false;
        sc
    }
}

/// A lab's stage in lines, as a drag in its preview shows it from the press to the release (0x502940;
/// real/mu2 s8 to s12, na3 s29): on the view's plain grey, the light in the selection's red.
/// REBORN_LAB_DRAGSHADED: the finished picture all the while.
pub fn stage_wire(sc: &reborn_core::scene::Scene, w: usize, h: usize, light: bool, sel: &[usize]) -> Image {
    let st = reborn_core::wire::WireStyle {
        paper: true,
        paper_bg: Some(std::sync::Arc::new(vec![[202, 202, 202, 255]; w * h])),
        // As the document while a tool drags (0x502b4f: 0x5d3620 told so).
        dragging: true,
        depth_cue: false,
        near: 0.5,
        shadow_alpha: 0.1,
        no_handles: true,
        sel_light: light.then_some(0),
        ..Default::default()
    };
    // The stage's things are bare new ones, black, and its floor a plane at twice its size
    // (0x4ff620; real/mu2 s8).
    let mut sc = sc.clone();
    for o in &mut sc.objects {
        o.wire = Some([0; 3]);
        if matches!(o.shape, reborn_core::scene::Shape::Plane { .. }) {
            o.xform = reborn_core::scene::Xform::from_world(Mat3::from_diagonal(Vec3::splat(2.0)), Vec3::ZERO);
        }
    }
    Image { w, h, px: reborn_core::wire::draw_with(&sc, w, h, &st, sel, &[], &[]) }
}

/// Colour, alpha and bump thumbnails (44×44) of a slot, sampled over one unit of texture space.
fn thumbnails(sl: &Tex) -> [Image; 3] {
    let n = 44usize;
    // Bryce's own tray thumbnails (reborn_core::labthumbs, 0x5b0b30): oldcanyon's WAVE60 matches
    // the capture (value and bump exactly). REBORN_OLDTHUMBS keeps the sampling below.
    let perm = reborn_core::bnoise::Perm::shared();
    // A picture's: the picture stretched over the square, its alpha the other way round, and that
    // again for the bump (0x4b349b, 0x4b3660; real/pa3 s4). REBORN_OLDTHUMBS keeps the sampling below.
    if let (Tex::Pict(p), true) = (sl, reborn_core::labthumbs::enabled()) {
        let c = crate::pictedit::resample(&p.image, reborn_core::labthumbs::SIZE, reborn_core::labthumbs::SIZE);
        let of = |f: &dyn Fn(&[u8; 4]) -> [u8; 4]| Image { w: c.w, h: c.h, px: c.px.iter().map(f).collect() };
        let clear = of(&|p| [255 - p[3], 255 - p[3], 255 - p[3], 255]);
        return [of(&|p| [p[0], p[1], p[2], 255]), clear.clone(), clear];
    }
    if let (Tex::Proc(tex), Some(perm)) = (sl, perm) {
        if reborn_core::labthumbs::enabled() {
            return reborn_core::labthumbs::tray_thumbnails(tex, perm).map(|px| Image { w: reborn_core::labthumbs::SIZE, h: reborn_core::labthumbs::SIZE, px });
        }
    }
    let mut out = [0, 1, 2].map(|_| Image { w: n, h: n, px: vec![[0, 0, 0, 255]; n * n] });
    let g = reborn_core::btexture::Globals { g358: 0.0, g500: 0.0, g388: 1.0 };
    let mut vals = vec![0.0f64; n * n];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f64 / n as f64, y as f64 / n as f64);
            let (val, rgb) = match sl {
                Tex::Proc(tex) => {
                    let Some(perm) = perm else { continue };
                    let f = tex.mapping.freq();
                    tex.eval(perm, [u * f[0], v * f[1], 0.5 * f[2]], &g)
                }
                Tex::Pict(p) => {
                    let c = p.image.sample(u, v);
                    let l = (c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11) as f64;
                    (l, [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8])
                }
            };
            vals[y * n + x] = val.clamp(0.0, 1.0);
            out[0].px[y * n + x] = [rgb[0], rgb[1], rgb[2], 255];
            let a = (val.clamp(0.0, 1.0) * 255.0) as u8;
            out[1].px[y * n + x] = [a, a, a, 255];
        }
    }
    // Bump: the value lit from the upper left.
    for y in 0..n {
        for x in 0..n {
            let at = |xx: usize, yy: usize| vals[yy.min(n - 1) * n + xx.min(n - 1)];
            let d = (at(x + 1, y) - vals[y * n + x]) + (at(x, y + 1) - vals[y * n + x]);
            let b = (128.0 - d * 600.0).clamp(0.0, 255.0) as u8;
            out[2].px[y * n + x] = [b, b, b, 255];
        }
    }
    out
}
