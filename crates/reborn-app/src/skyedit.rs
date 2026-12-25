//! Environmental Attributes (Sky & Fog palette menu > "Edit Sky&Fog..."): editskyfog.dat's three
//! tabs (Sun & Moon, Cloud Cover, Atmosphere). The art, every element's rectangle and the tab
//! pictures ("tab N back", 370 x 315 at 0,20, each with its own tab raised) come from the user's
//! install; this file knows which elements are fields and checks and where their values live.
//!
//! Real captures (duck, oldcanyon, watertest, thelight, torusballet, asteroidcloud;
//! workdata-only) settle:
//! - Sun X / Y / Z: the sun record's direction (860) ×100, truncated; Shadow and the Atmosphere
//!   values: the palette's integers (Sky::env_values).
//! - Cloud density / height: the palette's cloud cover / height; amplitude, scale, speed and
//!   turbulence: sky record 328, 336, 848, 856 ×100, truncated (Sky::cloud_motion).
//! - The checks are sky flags (268): see SKY_FLAGS in reborn-core's br3.rs. Secondary Ring
//!   shows only with Rings on (duck has its bit with Rings off and shows it off).
//! - Earthshine, Softness, Illusion and Ring values: Sky::sun_moon.
//! - The moon disc is the file's "moon image" picture with Use Moon Image on (thelight,
//!   torusballet), its "moon" picture otherwise.
//! - A feature's fields are window grey with no text while its check is off.
//! - The dialog opens on the first field that takes input, its text selected.
//! - The cloud swatches are the textures' own three colours.
//!
//! - Starfield and Comets: the sun record's word 268 (Sky::sun_word).
//!
//! Everything in it works as in the original (real/ef1..ef9, eg1..eg5; docs/ui.md): bars, sliders, the
//! moon, the wind knob, the cloud buttons and colours, the small pictures, the limits while typing.
//! `SkyEdit::press`, `motion` and `release` have the controls that are neither boxes nor checks.
//! REBORN_SKYEDIT_OLD: the menu item only logs, as before.

use crate::form::Form;
use reborn_core::btexture::Texture;
use reborn_core::picture::Image;
use reborn_core::sky::Sky;
use reborn_core::skyrec::Pal;

/// Element-name prefixes of each tab's own parts; a tab skips the others' art.
const TAB1_PARTS: [&str; 15] = ["illusion", "ring", "moon", "disable", "link to view", "stars", "comets", "phase", "position", "shadow", "rings", "secondary rings", "softness", "earthshine", "tab 1 back"];
const TAB_FIELDS: [&[&str]; 3] = [
    &["illusion a text", "ring a text", "ring r text", "phase e text", "phase s text", "position x text", "position y text", "position z text", "shadow text"],
    &["cloud text speed", "cloud text turbulence", "cloud text density", "cloud text height", "cloud text scale", "cloud text amp"],
    &["atmos text radius", "atmos text opacity", "atmos text density", "atmos text color", "atmos text luminance", "atmos text fog", "atmos text height", "atmos text haze"],
];
const TAB_CHECKS: [&[&str]; 3] = [
    &["illusion check", "rings check", "secondary rings check", "phase check", "moon image check", "disable check", "link to view check", "stars check", "comets check"],
    &["cloud check stratus", "cloud check cumulus", "cloud check shadows", "cloud check link", "cloud check fixed"],
    &["atmos check rainbows", "atmos check secondary", "atmos check vol", "atmos check vol fine", "atmos check vol rough", "atmos check blend", "atmos check haze", "atmos check fog"],
];
/// (field, check): the field takes input only with the check on.
const ENABLES: [(&str, &str); 10] = [
    ("illusion a text", "illusion check"),
    ("ring a text", "rings check"),
    ("ring r text", "rings check"),
    ("phase e text", "phase check"),
    ("phase s text", "phase check"),
    ("atmos text radius", "atmos check rainbows"),
    ("atmos text opacity", "atmos check rainbows"),
    ("atmos text density", "atmos check vol"),
    ("atmos text color", "atmos check blend"),
    ("atmos text luminance", "atmos check blend"),
];
/// Sky flag bits behind the checks (real captures of five scenes, see SKY_FLAGS in br3.rs).
const FLAG_CHECKS: [(u32, &str); 8] = [
    (0x200, "link to view check"),
    (0x20, "cloud check stratus"),
    (0x40, "cloud check cumulus"),
    (0x10000, "rings check"),
    (0x20000, "moon image check"),
    (0x40000, "phase check"),
    (0x100000, "illusion check"),
    (0x2000000, "secondary rings check"),
];
/// Sun record word 268 behind Starfield and Comets (Sky::sun_word; the pairing of bit and
/// check is a guess, as the two are only seen together).
const SUN_CHECKS: [(u32, &str); 2] = [(0x40, "stars check"), (0x0800_0000, "comets check")];
/// The Sun & Moon fields of Sky::sun_moon and their scale; rounded (real thelight earthshine
/// 0.99 reads 99, where the cloud values truncate).
const SUN_MOON: [(&str, f64); 5] = [("phase e text", 100.0), ("phase s text", 100.0), ("illusion a text", 10.0), ("ring a text", 100.0), ("ring r text", 10.0)];
const SWATCHES: [[u8; 4]; 3] = [[0, 36, 255, 255], [125, 255, 255, 255], [255, 255, 255, 255]];

/// trunc(100·x) as the original's x87 code gets it: the product is not rounded to a double first
/// (only without the palette's numbers, REBORN_SKYPAL_OLD).
fn trunc100(x: f64) -> i64 {
    trunc_k(x, 100.0)
}

/// trunc(k·x) in the same extended precision.
fn trunc_k(x: f64, k: f64) -> i64 {
    let t = (x * k).trunc();
    // The exact remainder of k·x − t (fused, so not rounded away).
    let e = x.mul_add(k, -t);
    (if x > 0.0 && e < 0.0 {
        t - 1.0
    } else if x < 0.0 && e > 0.0 {
        t + 1.0
    } else {
        t
    }) as i64
}

/// The fields that are the palette's integers, where each lives and its limits, as the handler
/// holds them (0x49fb3c..0x4a2210).
type Slot = fn(&mut Pal) -> &mut i64;
const PAL_FIELDS: [(&str, Slot, (i64, i64)); 20] = [
    ("illusion a text", |p| &mut p.ill, (1, 100)),
    ("ring a text", |p| &mut p.ring[0], (0, 100)),
    ("ring r text", |p| &mut p.ring[1], (1, 100)),
    ("phase e text", |p| &mut p.earth, (0, 100)),
    ("phase s text", |p| &mut p.soft, (1, 100)),
    ("shadow text", |p| &mut p.env[0], (0, 100)),
    ("cloud text speed", |p| &mut p.wind[1], (0, 100)),
    ("cloud text turbulence", |p| &mut p.wind[2], (0, 100)),
    ("cloud text density", |p| &mut p.env[1], (0, 100)),
    ("cloud text height", |p| &mut p.env[2], (0, 100)),
    ("cloud text scale", |p| &mut p.freq, (0, 200)),
    ("cloud text amp", |p| &mut p.amp, (-500, 500)),
    ("atmos text radius", |p| &mut p.bow[0], (0, 100)),
    ("atmos text opacity", |p| &mut p.bow[1], (0, 100)),
    ("atmos text density", |p| &mut p.vol, (1, 100)),
    ("atmos text color", |p| &mut p.blend[0], (0, 100)),
    ("atmos text luminance", |p| &mut p.blend[1], (0, 100)),
    ("atmos text fog", |p| &mut p.env[3], (0, 100)),
    ("atmos text height", |p| &mut p.env[4], (0, 100)),
    ("atmos text haze", |p| &mut p.env[5], (0, 100)),
];
/// Flag bits behind the checks, as the apply routine sets them (0x44a078..0x44a1e0).
const PAL_CHECKS: [(u32, &str); 17] = [
    (0x200, "link to view check"),
    (0x20, "cloud check stratus"),
    (0x40, "cloud check cumulus"),
    (0x1000, "cloud check shadows"),
    (0x80000, "cloud check link"),
    (0x400000, "cloud check fixed"),
    (0x10000, "rings check"),
    (0x2000000, "secondary rings check"),
    (0x20000, "moon image check"),
    (0x40000, "phase check"),
    (0x100000, "illusion check"),
    (0x4000, "atmos check rainbows"),
    (0x8000000, "atmos check secondary"),
    (0x800000, "atmos check vol rough"),
    (0x1000000, "atmos check vol fine"),
    (0x2000, "atmos check haze"),
    (0x200000, "atmos check fog"),
];

/// A check as the dialog opens with it: the second ring and rainbow show only with the first on.
fn pal_check(p: &Pal, n: &str) -> bool {
    match n {
        "stars check" => p.stars,
        "comets check" => p.comets,
        "disable check" => p.no_sun,
        "atmos check vol" => p.flags & 0x180_0000 != 0,
        "atmos check blend" => p.flags & 0x20_2000 != 0,
        "secondary rings check" => p.flags & 0x201_0000 == 0x201_0000,
        "atmos check secondary" => p.flags & 0x800_4000 == 0x800_4000,
        _ => PAL_CHECKS.iter().any(|(bit, c)| *c == n && p.flags & bit != 0),
    }
}

/// One of the sky's two cloud textures: as the window opened with it, as it is now, whether it was
/// changed (+0x169c, +0x169d) and its picture.
#[derive(Default)]
struct Cloud {
    old: Option<Texture>,
    now: Option<Texture>,
    changed: bool,
    preview: Option<Image>,
}

const LAYERS: [&str; 2] = ["stratus", "cumulus"];

/// What the button is held on, with the pointer's last place.
enum Hold {
    /// A bar or a slider: its place in BARS.
    Bar(usize, i32),
    Knob,
    Ball(i32, i32),
    /// Layer, colour, whether it was changed yet.
    Colour(usize, usize, bool),
    /// One of the small pictures: its place in PICTURES.
    Pic(usize, i32, i32),
    /// One of BUTTONS.
    Button(usize),
    /// The ball in the wind dial's middle.
    Calm,
}

/// Cloud Cover's buttons with their lit pictures: lit while held, wherever the pointer goes, and the
/// work is done when the button comes up (real/eg1 s6..s17).
const BUTTONS: [(&str, &str); 7] = [
    ("cloud plus turbulence", "plus hilite"),
    ("cloud minus turbulence", "minus hilite"),
    ("cloud plus complexity", "plus hilite"),
    ("cloud minus complexity", "minus hilite"),
    ("cloud randomize", "button hilite"),
    ("cloud editor", "button hilite"),
    ("cloud reset", "button hilite"),
];

/// The small pictures beside the checks: held, they set the numbers, a pixel across one of the first
/// and a pixel up one of the second (0x4a3930, 0x4a3b00, 0x4a4110, 0x4a4340, 0x4a44c0), with the
/// check on only.
const PICTURES: [(&str, usize, &str, &str, Option<&str>); 5] = [
    ("illusion item", 0, "illusion check", "illusion a text", None),
    ("ring item", 0, "rings check", "ring a text", Some("ring r text")),
    ("atmos item rainbows", 2, "atmos check rainbows", "atmos text radius", Some("atmos text opacity")),
    ("atmos item vol", 2, "atmos check vol", "atmos text density", None),
    ("atmos item blend", 2, "atmos check blend", "atmos text color", Some("atmos text luminance")),
];

/// Checks that hang on another, with their bits: shown only while it is on, and with it off a press
/// does nothing; the window remembers them meanwhile (0x4a0415, 0x4a2430, 0x4a26e5, 0x4a2a0a).
const PAIRED: [(&str, &str, u32); 6] = [
    ("rings check", "secondary rings check", 0x200_0000),
    ("atmos check rainbows", "atmos check secondary", 0x800_0000),
    ("atmos check vol", "atmos check vol rough", 0x80_0000),
    ("atmos check vol", "atmos check vol fine", 0x100_0000),
    ("atmos check blend", "atmos check fog", 0x20_0000),
    ("atmos check blend", "atmos check haze", 0x2000),
];

/// The numbers a box takes.
fn range(field: &str) -> (i64, i64) {
    PAL_FIELDS.iter().find(|f| f.0 == field).map_or((-99, 99), |f| f.2)
}

/// The bars and sliders, by element (0x4a4700, 0x4a4910, 0x4a3d30, 0x4a3ee0).
const BARS: [(&str, &str, f32); 4] = [
    ("cloud dir speed", "cloud text speed", 100.0),
    ("cloud dir turbulence", "cloud text turbulence", 100.0),
    ("earthshine slider", "phase e text", 100.0),
    ("softness slider", "phase s text", 99.0),
];

/// What a press asks of the program.
pub enum Ask {
    /// Not one of the window's own controls.
    No,
    Redraw,
    /// The Texture Editor on this cloud texture.
    Editor(Box<Texture>),
}

/// The new controls all off: REBORN_SKYEDIT_STILL.
fn still() -> bool {
    reborn_core::envflag::flag("REBORN_SKYEDIT_STILL")
}

/// The original has one such window for as long as it runs: opened again, whatever the document, it
/// shows the tab it was left on (+0xe4), the arrow (+0x1698) and the wind knob where it was put
/// (real/ef1 s17, ef2 s23).
#[derive(Clone, Copy)]
struct Left {
    tab: usize,
    layer: usize,
    knob: Option<(i32, i32)>,
}
static LEFT: std::sync::Mutex<Left> = std::sync::Mutex::new(Left { tab: 0, layer: 0, knob: None });

fn left() -> Left {
    LEFT.lock().map_or(Left { tab: 0, layer: 0, knob: None }, |l| *l)
}

pub struct SkyEdit {
    /// 0..=2.
    pub tab: usize,
    pub fields: Vec<(String, f32)>,
    pub checks: Vec<(String, bool)>,
    /// Cloud Cover's Stratus and Cumulus.
    clouds: [Cloud; 2],
    /// Which of them the buttons change (+0x1698), the dark arrow.
    layer: usize,
    /// The layer whose Texture Editor is open.
    pub deep: Option<usize>,
    perm: Option<reborn_core::bnoise::Perm>,
    /// The wind's direction in degrees (+0x158), and the knob's place once it was moved.
    wind: i64,
    knob: Option<(i32, i32)>,
    /// The moon phase light as a direction (dialog +0x1680), made from the sky's whole angles
    /// (Sky::moon_angles; +0x180, +0x184).
    moon: [f64; 3],
    /// Moon Phase and Use Moon Image as the moon was last drawn with them.
    moon_checks: Option<(bool, bool)>,
    hold: Option<Hold>,
    /// The checks of PAIRED as the window remembers them, and all checks as last looked at.
    pair: [bool; 6],
    were: Vec<(String, bool)>,
    /// What the four of BARS show: they and the moon stay as they are while numbers are typed, on
    /// other tabs too (real/ef8 s14, ef9 s11).
    shows: [f32; 4],
    /// The colour strip.
    strip: Option<Image>,
    /// The palette it was opened on, with the fields and checks shown then: only what was changed
    /// goes back. None with REBORN_SKYPAL_OLD.
    from: Option<(Pal, Vec<(String, f32)>, Vec<(String, bool)>)>,
}

/// floor(sqrt(v)), as CMath::isqrt.
fn isqrt(v: i64) -> i64 {
    if v <= 0 {
        return 0;
    }
    let mut r = (v as f64).sqrt() as i64;
    while r * r > v {
        r -= 1;
    }
    while (r + 1) * (r + 1) <= v {
        r += 1;
    }
    r
}

/// The moon phase's two angles after OK. The dialog holds them as a direction (0x4a5043) and takes
/// them out of it again (0x49f28a..0x49f320) with 57.29577951 for the degrees in a radian, cut off
/// to whole ones, so each OK takes one off both: 220 and -30 are saved as 219 and -29 (real/uc8).
/// REBORN_MOON_KEEP: they stay.
fn moon_again(ang: [i64; 2]) -> [i64; 2] {
    moon_angles(moon_dir(ang))
}

/// The direction of the two angles (0x4a5040).
fn moon_dir([a, b]: [i64; 2]) -> [f64; 3] {
    let rad = 0.01745329251994; // 0x624598
    let (a, b) = (a as f64 * rad, b as f64 * rad);
    [b.cos() * a.sin(), b.sin() * a.sin(), a.cos()]
}

fn moon_angles([x, y, z]: [f64; 3]) -> [i64; 2] {
    let mut turn = z.clamp(-1.0, 1.0).acos();
    if x < 0.0 {
        turn = std::f64::consts::TAU - turn;
    }
    let tilt = (y / turn.sin()).clamp(-1.0, 1.0).asin();
    [(turn * 57.29577951) as i64, (tilt * 57.29577951) as i64]
}

/// The moon's light turned by the pointer's way over the ball (0x4a4e60): a hundredth a pixel, the
/// other way round while the light is on the near side, and over the rim to the other side.
fn moon_turned([x, y, z]: [f64; 3], dx: &mut f64, dy: &mut f64) -> [f64; 3] {
    if z > 0.0 {
        (*dx, *dy) = (-*dx, -*dy);
    }
    let (x, y) = (x + *dx, y + *dy);
    let r = (x * x + y * y).sqrt();
    if r > 1.0 {
        let k = (2.0 - r) / r;
        let (x, y) = (x * k - *dx, y * k - *dy);
        let w = (1.0 - x * x - y * y).max(0.0).sqrt();
        [x, y, if z > 0.0 { -w } else { w }]
    } else {
        let w = (1.0 - r * r).max(0.0).sqrt();
        [x, y, if z < 0.0 { -w } else { w }]
    }
}

/// The moon phase shadow over the Sun & Moon tab's moon picture, as real Bryce draws it
/// (0x4a50a0, tables from 0x4a4b20, light from 0x4a5040; docs/ui.md "Moon phase"). For a control
/// `h` pixels high (R = h / 2), the light's direction and softness `hard` (0..100), returns
/// the black's alpha at control pixel (x, y): 255 on the dark side, the softness ramp past the
/// terminator, 0 outside the disc.
fn moon_mask(h: i32, [lx, ly, lz]: [f64; 3], hard: i32) -> Vec<u32> {
    let r = (h >> 1).max(9) as i64;
    let n = (2 * r) as usize;
    let mut out = vec![0u32; n * n];
    let step = 0x40000 / r;
    // z by r^2: isqrt(0xffdc0 - (k << 10)) (1023.9^2 for 1.0).
    let zt: Vec<i64> = (0..1024).map(|k| isqrt(0xffdc0 - (k << 10))).collect();
    let d = (((0x400 - (r >> 10)).pow(2) >> 10).pow(2)) >> 10;
    let kk = (0x600 - zt[(0x400 - d).clamp(0, 1023) as usize]) << 6;
    // Softness ramp: entry 255 - i holds trunc(i^s / 256^(s-1)), s = 11 - 0.1 * hard.
    let s = 11.0 - hard as f64 * 0.1f32 as f64;
    let c = 256f64.powf(s - 1.0);
    let mut ramp = [0u32; 256];
    for i in 0..256 {
        ramp[255 - i] = ((i as f64).powf(s) / c) as i64 as u32 & 0xff;
    }
    // The light's x and y scaled by (R - 8) / R into 1/1024 units.
    let m = r - 8;
    let sc = |v: f64| -> i64 { (((((v * 100.0) as i64 * m) as f64 * 0.01f32 as f64) as i64) << 10) / r };
    let (mut x1, mut y1) = (sc(lx), sc(ly));
    if x1 * x1 + y1 * y1 > 0xffdc0 {
        let len = isqrt(x1 * x1 + y1 * y1).max(1);
        x1 = x1 * 1000 / len;
        y1 = y1 * 1000 / len;
    }
    let sq = 0xffdc0 - y1 * y1 - x1 * x1;
    let q = isqrt(sq);
    let (l60, l5c) = ((q * y1) >> 9, (q * x1) >> 9);
    let mut l50 = (sq >> 9) - 0x400;
    if lz > 0.0 {
        l50 = -l50;
    }
    let mut put = |dx: i64, dy: i64, dot: i64| {
        let (x, y) = (r - 1 + dx, r - 1 + dy);
        if (0..n as i64).contains(&x) && (0..n as i64).contains(&y) {
            out[y as usize * n + x as usize] = if dot < 0 { ramp[((-dot) >> 12).min(255) as usize] } else { 255 };
        }
    };
    for row in (0..r).rev() {
        let yv = (row * step) >> 8;
        for col in 0..=row {
            let xv = (col * step) >> 8;
            let r2 = xv * xv + yv * yv;
            if r2 > 0x100000 {
                break;
            }
            let base = zt[(r2 >> 10).min(1023) as usize] * l50 + kk;
            // dot = base + L5c X - L60 Y over the eight symmetric pixels (y down).
            for (dx, dy, xs, ys) in [(-col, -row, -xv, -yv), (col, -row, xv, -yv), (-col, row, -xv, yv), (col, row, xv, yv), (-row, -col, -yv, -xv), (-row, col, -yv, xv), (row, -col, yv, -xv), (row, col, yv, xv)] {
                put(dx, dy, base + l5c * xs - l60 * ys);
            }
        }
    }
    out
}

/// A Cloud Cover preview: the scene's "high cloud texture" in the Stratus box and its "low
/// cloud texture" in the Cumulus box, each as the Materials Lab colour thumbnail at 92 x 92 with
/// scale 0.2 (labthumbs::thumbnails_scaled). Real duck and oldcanyon: all four boxes match pixel
/// for pixel. REBORN_SKYEDIT_NOPREVIEW: the art's grey boxes.
fn preview(t: &Texture, perm: &reborn_core::bnoise::Perm) -> Option<Image> {
    if reborn_core::envflag::flag("REBORN_SKYEDIT_NOPREVIEW") {
        return None;
    }
    let [px, _, _] = reborn_core::labthumbs::thumbnails_scaled(t, perm, 92, 0.2);
    Some(Image { w: 92, h: 92, px })
}

pub fn enabled() -> bool {
    !reborn_core::envflag::flag("REBORN_SKYEDIT_OLD")
}

impl SkyEdit {
    pub fn from_sky(sky: &Sky, pal: Option<&Pal>, doc: Option<&[u8]>) -> SkyEdit {
        let e = sky.env_values();
        let sun = sky.sun_record.unwrap_or(sky.sun_dir) * 100.0;
        let m = sky.cloud_motion.unwrap_or([1.0, 0.25, 0.0, 0.0]);
        let t = |x: f64| trunc100(x) as f32;
        let mut fields: Vec<(String, f32)> = TAB_FIELDS.iter().flat_map(|t| t.iter()).map(|n| (n.to_string(), 0.0)).collect();
        let mut set = |n: &str, v: f32| {
            if let Some(f) = fields.iter_mut().find(|f| f.0 == n) {
                f.1 = v;
            }
        };
        set("position x text", sun.x.trunc());
        set("position y text", sun.y.trunc());
        set("position z text", sun.z.trunc());
        set("shadow text", e[0] as f32);
        set("cloud text density", e[1] as f32);
        set("cloud text height", e[2] as f32);
        set("cloud text amp", t(m[0]));
        set("cloud text scale", t(m[1]));
        set("cloud text speed", t(m[2]));
        set("cloud text turbulence", t(m[3]));
        set("atmos text fog", e[3] as f32);
        set("atmos text height", e[4] as f32);
        set("atmos text haze", e[5] as f32);
        if let Some(s) = sky.sun_moon {
            for (k, (n, mul)) in SUN_MOON.iter().enumerate() {
                set(n, (s[k] * mul).round() as f32);
            }
        }
        for (n, v) in pal.iter().flat_map(|p| PAL_FIELDS.iter().map(|(n, get, _)| (*n, *get(&mut (*p).clone())))) {
            set(n, v as f32);
        }
        let flag = |n: &str| match FLAG_CHECKS.iter().find(|(_, c)| *c == n) {
            Some((bit, _)) => sky.flags & bit != 0 && (n != "secondary rings check" || sky.flags & 0x10000 != 0),
            None => SUN_CHECKS.iter().any(|(bit, c)| *c == n && sky.sun_word.is_some_and(|w| w & bit != 0)),
        };
        let checks = TAB_CHECKS.iter().flat_map(|t| t.iter()).map(|n| (n.to_string(), flag(n))).collect();
        let mut checks: Vec<(String, bool)> = checks;
        if let Some(p) = pal {
            for (n, on) in checks.iter_mut() {
                *on = pal_check(p, n);
            }
        }
        let from = pal.map(|p| (p.clone(), fields.clone(), checks.clone()));
        let ang = sky.moon_angles.map_or([220, -30], |m| [m[0] as i64, m[1] as i64]);
        let perm = reborn_core::bnoise::Perm::locate();
        let clouds = doc.map_or([None, None], reborn_core::skyrec::cloud_textures).map(|t| {
            let preview = t.as_ref().zip(perm.as_ref()).and_then(|(t, p)| preview(t, p));
            Cloud { old: t.clone(), now: t, changed: false, preview }
        });
        let get = |n: &str| fields.iter().find(|f| f.0 == n).map_or(0.0, |f| f.1);
        let shows = BARS.map(|b| get(b.1));
        let flags = pal.map_or(sky.flags, |p| p.flags);
        let pair = PAIRED.map(|p| flags & p.2 != 0);
        let left = if still() { Left { tab: 0, layer: 0, knob: None } } else { left() };
        SkyEdit { tab: left.tab, fields, checks, clouds, layer: left.layer, deep: None, perm, wind: pal.map_or(0, |p| p.wind[0]), knob: left.knob, moon: moon_dir(ang), moon_checks: None, hold: None, pair, were: Vec::new(), shows, strip: None, from }
    }

    /// The form for the current tab.
    pub fn open(&mut self, bryce: &std::path::Path) -> Option<Form> {
        if self.strip.is_none() {
            self.strip = reborn_core::ui::UiFile::load(&bryce.join("Data").join("colorpicker.dat")).ok().and_then(|u| u.images.get("color picker image").map(|i| (**i).clone()));
        }
        let tab = self.tab.min(2);
        let mut skip: Vec<&str> = Vec::new();
        if tab != 0 {
            skip.extend(TAB1_PARTS);
        }
        if tab != 1 {
            skip.extend(["cloud", "tab 2 back"]);
        } else {
            // Drawn below with their alpha and state instead of as solid panels.
            skip.extend(["cloud dir", "cloud arrow"]);
        }
        if tab != 2 {
            skip.extend(["atmos", "tab 3 back"]);
        }
        let get = |n: &str| self.fields.iter().find(|f| f.0 == n).map_or(0.0, |f| f.1);
        let on = |n: &str| self.checks.iter().any(|c| c.0 == n && c.1);
        let f: Vec<(&str, f32)> = TAB_FIELDS[tab].iter().map(|n| (*n, get(n))).collect();
        let c: Vec<(&str, bool)> = TAB_CHECKS[tab].iter().map(|n| (*n, on(n))).collect();
        let mut form = Form::open_skipping(bryce, "editskyfog.dat", &f, &c, &[], &skip)?;
        form.actions.extend(["tab 1", "tab 2", "tab 3"].iter().filter(|t| **t != ["tab 1", "tab 2", "tab 3"][tab]).map(|s| s.to_string()));
        form.enables = ENABLES.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        // The file has no red tick of its own: Document Setup's "check selected" is the same
        // picture pixel for pixel (real Link Sun to View on duck).
        form.tick = reborn_core::ui::UiFile::load(&bryce.join("Data").join("docsetup.dat")).ok().and_then(|u| u.images.get("check selected").map(|i| (**i).clone()));
        if !still() {
            form.limits = TAB_FIELDS[tab].iter().map(|n| (n.to_string(), range(n).0 as f64, range(n).1 as f64)).collect();
        }
        self.were = form.checks.clone();
        self.dress(&mut form);
        self.keep();
        if let Some(i) = form.first_enabled() {
            form.focus(i);
        }
        Some(form)
    }

    fn keep(&self) {
        if let Ok(mut l) = LEFT.lock() {
            *l = Left { tab: self.tab, layer: self.layer, knob: self.knob };
        }
    }

    /// The parts that follow the values: the moon, the bars, the knob, the clouds.
    fn dress(&self, form: &mut Form) {
        let tab = self.tab.min(2);
        form.overlays.clear();
        form.pictures.clear();
        form.fills.clear();
        form.placed.clear();
        let (fields, checks) = (form.fields.clone(), form.checks.clone());
        let get = |n: &str| match BARS.iter().position(|b| b.1 == n) {
            Some(k) if !still() => self.shows[k],
            _ => fields.iter().find(|f| f.0 == n).map_or(0.0, |f| f.1),
        };
        let on = |n: &str| checks.iter().any(|c| c.0 == n && c.1);
        if tab == 0 {
            // The moon disc over the art's dark disc: "moon image" with Use Moon Image on, else
            // "moon" (real duck, watertest; thelight, torusballet). With Moon Phase on the
            // picture is darkened by the earthshine (oldcanyon's 0: a dark disc).
            let pic = if on("moon image check") { "moon image" } else { "moon" };
            let k = if on("phase check") { get("phase e text").clamp(0.0, 100.0) / 100.0 } else { 1.0 };
            // Both pictures are opaque squares; the real disc shows the art's rim and corners
            // around a round face: the inscribed circle (radius 30 of 24..30 best on thelight, duck,
            // torusballet and oldcanyon; REBORN_SKYEDIT_MOONR).
            let r = std::env::var("REBORN_SKYEDIT_MOONR").ok().and_then(|v| v.parse().ok()).unwrap_or(30.0);
            // With Moon Phase on, real Bryce lays its phase shadow over the picture (0x4a50a0): a
            // black mask, opaque on the dark side, at (100 - earthshine) * 2.55. Real oldcanyon: a
            // dark disc with a thin crescent at the lower right. REBORN_SKYEDIT_MOONDARK keeps the
            // earlier picture darkened by the earthshine.
            let rect = form.elem_rect("moon phase control");
            if on("phase check") && rect.is_some() && !reborn_core::envflag::flag("REBORN_SKYEDIT_MOONDARK") {
                let (_, t, _, bt) = rect.unwrap();
                let mask = moon_mask(bt - t, self.moon, get("phase s text") as i32);
                let n = (((bt - t) >> 1).max(9) * 2) as usize;
                let op = ((100.0 - get("phase e text").clamp(0.0, 100.0)) as f64 * 2.55) as u32;
                form.overlay_masked("moon phase control", pic, |x, y| if x < n && y < n { mask[y * n + x] } else { 0 }, op, Some(r));
            } else {
                form.overlay_shaded("moon phase control", pic, k, Some(r));
            }
            // Its colours come through whole, not a step darker as those of parts with a soft edge
            // do (real/ef3 s3).
            if let (Some((l, t, ..)), false) = (rect, still()) {
                form.placed.extend(form.overlays.pop().map(|o| (l, t, o.1)));
            }
        }
        // A slider is lit while it is held (0x4a3d30; real/ef3 s10).
        if let Some(Hold::Bar(k @ 2.., _)) = self.hold {
            form.overlay_own(BARS[k].0, "value bead");
        }
        if tab == 1 {
            // Real duck: the wind knob over the dial (its own alpha), the Speed and Turbulence
            // bars coloured to their value (50 and 20 of 100), and the arrow of the layer being
            // edited (Stratus) dark, the other left as the art's light one.
            if !reborn_core::envflag::flag("REBORN_SKYEDIT_NOACTIVE") {
                form.overlay_own("cloud dir active", "cloud dir active");
            }
            // Moved, the knob stands where the wind comes from; before, at the art's place whatever
            // the wind is.
            match self.knob {
                Some((x, y)) => form.put_own("cloud dir scrubber", x, y),
                None => form.overlay_own("cloud dir scrubber", "cloud dir scrubber"),
            }
            // Whole columns of the bar's width (0x49d2f5, 0x4a4700): 28 of 57 at 50.
            // REBORN_SKYEDIT_STILL: the nearest, as before.
            for (n, f) in [("cloud dir speed", "cloud text speed"), ("cloud dir turbulence", "cloud text turbulence")] {
                let w = form.elem_rect(n).map_or(1, |r| (r.2 - r.0).max(1)) as f64;
                let v = get(f) as f64;
                form.overlay_part(n, n, if still() { v / 100.0 } else { (w * v * 0.01f32 as f64).trunc() / w } as f32);
            }
            if let Some(Hold::Button(k)) = self.hold {
                form.overlay_own(BUTTONS[k].0, BUTTONS[k].1);
            }
            let arrow = format!("cloud arrow {}", LAYERS[self.layer]);
            form.overlay_own(&arrow, &arrow);
            for (cloud, layer) in self.clouds.iter().zip(LAYERS) {
                // While a colour is chosen, a quarter of it each way (real/ef4 s6).
                let coarse = matches!(self.hold, Some(Hold::Colour(j, _, true)) if LAYERS[j] == layer);
                form.pictures.extend(cloud.preview.clone().map(|mut p| {
                    if coarse {
                        p.px = (0..p.w * p.h).map(|i| p.px[i / p.w / 4 * 4 * p.w + i % p.w / 4 * 4]).collect();
                    }
                    (format!("cloud preview {layer}"), p)
                }));
                // The texture's own colours (0x4a5d60), none with its colour mode off.
                // REBORN_SKYEDIT_STILL: the usual three.
                let c = match &cloud.now {
                    Some(t) if !still() && t.colour.mode == 0 => continue,
                    Some(t) if !still() => t.colour.c.map(|c| [c[2], c[1], c[0], 255]),
                    _ => SWATCHES,
                };
                form.fills.extend((0..3).map(|k| (format!("cloud color {k} {layer}"), c[k])));
            }
        }
    }

    /// The button went down at (x, y) of the window: one of the controls that are neither boxes
    /// nor checks. What is typed in a box stays as it is (real/ef1, ef2).
    pub fn press(&mut self, form: &mut Form, x: i32, y: i32) -> Ask {
        if still() {
            return Ask::No;
        }
        let over = |n: &str| form.elem_rect(n).is_some_and(|r| x >= r.0 && x < r.2 && y >= r.1 && y < r.3);
        for (k, (elem, _, _)) in BARS.iter().enumerate() {
            let there = if k < 2 { self.tab == 1 } else { self.tab == 0 && form.check("phase check") };
            if there && over(elem) {
                self.hold = Some(Hold::Bar(k, x));
                self.dress(form);
                return Ask::Redraw;
            }
        }
        for (k, (elem, tab, check, ..)) in PICTURES.iter().enumerate() {
            if self.tab == *tab && form.check(check) && over(elem) {
                self.hold = Some(Hold::Pic(k, x, y));
                return Ask::Redraw;
            }
        }
        if self.tab == 0 && form.check("phase check") {
            if let Some((l, t, r, b)) = form.elem_rect("moon phase control") {
                // Within the disc (0x4a4c90).
                let (dx, dy) = ((x - (l + r) / 2) as i64, (y - (t + b) / 2) as i64);
                if isqrt(dx * dx + dy * dy) <= ((r - l) / 2) as i64 {
                    self.hold = Some(Hold::Ball(x, y));
                    return Ask::Redraw;
                }
            }
        }
        if self.tab != 1 {
            return Ask::No;
        }
        if over("cloud dir scrubber") || self.knob.is_some_and(|(kx, ky)| (kx..kx + 18).contains(&x) && (ky..ky + 17).contains(&y)) {
            // It comes to the pointer at once (real/ef2 s13).
            self.hold = Some(Hold::Knob);
            self.motion(form, x, y);
            return Ask::Redraw;
        }
        if over("cloud dir active") {
            self.hold = Some(Hold::Calm);
            return Ask::Redraw;
        }
        if let Some(k) = LAYERS.iter().position(|l| over(&format!("cloud arrow {l}"))) {
            self.layer = k;
            self.keep();
            self.dress(form);
            return Ask::Redraw;
        }
        for (j, l) in LAYERS.iter().enumerate() {
            for k in 0..3 {
                let elem = format!("cloud color {k} {l}");
                let Some(c) = self.clouds[j].now.as_ref().filter(|t| t.colour.mode != 0 && over(&elem)).map(|t| t.colour.c[k]) else { continue };
                let Some(strip) = self.strip.clone() else { continue };
                // The box being typed in is left (real/ef4 s5).
                form.unfocus();
                form.pick = Some(crate::form::Pick { elem, strip, at: (x, y), was: [c[2], c[1], c[0]], seen: Default::default() });
                self.hold = Some(Hold::Colour(j, k, false));
                return Ask::Redraw;
            }
        }
        let Some(k) = BUTTONS.iter().position(|b| over(b.0)) else { return Ask::No };
        self.hold = Some(Hold::Button(k));
        self.dress(form);
        Ask::Redraw
    }

    /// Button `k` came up.
    fn button(&mut self, k: usize, form: &mut Form, step: &mut dyn FnMut() -> u32) -> Ask {
        let j = self.layer;
        self.dress(form);
        let Some(t) = self.clouds[j].now.as_mut() else { return Ask::Redraw };
        match BUTTONS[k].0 {
            "cloud plus turbulence" => t.more_turbulence(true),
            "cloud minus turbulence" => t.more_turbulence(false),
            "cloud plus complexity" => t.more_complexity(true),
            "cloud minus complexity" => t.more_complexity(false),
            "cloud randomize" => t.randomize(step),
            "cloud editor" => {
                let t = Box::new(t.clone());
                self.deep = Some(j);
                return Ask::Editor(t);
            }
            _ => {
                // The sky's own again (0x4a2f60).
                let c = &mut self.clouds[j];
                c.now = c.old.clone();
                self.shown(j, form);
                self.clouds[j].changed = false;
                return Ask::Redraw;
            }
        }
        self.shown(j, form);
        Ask::Redraw
    }

    /// Layer `j`'s texture was changed: its picture and colours anew (0x4a5d60).
    fn shown(&mut self, j: usize, form: &mut Form) {
        let c = &mut self.clouds[j];
        c.changed = true;
        c.preview = c.now.as_ref().zip(self.perm.as_ref()).and_then(|(t, p)| preview(t, p));
        self.dress(form);
    }

    /// The moon is drawn anew, with both its numbers (0x4a50a0).
    fn moon_shows(&mut self, form: &Form) {
        (self.shows[2], self.shows[3]) = (form.get(BARS[2].1), form.get(BARS[3].1));
    }

    /// The checks of PAIRED after a press.
    fn pairs(&mut self, form: &mut Form) {
        let was = |s: &Self, n: &str| s.were.iter().any(|c| c.0 == n && c.1);
        for main in ["rings check", "atmos check rainbows", "atmos check vol", "atmos check blend"] {
            let Some(on) = form.checks.iter().find(|c| c.0 == main).map(|c| c.1) else { continue };
            let its: Vec<usize> = (0..6).filter(|k| PAIRED[*k].0 == main).collect();
            if on && was(self, main) {
                if let Some(k) = its.iter().copied().find(|k| form.check(PAIRED[*k].1) != was(self, PAIRED[*k].1)) {
                    // Fine and Rough are one or the other, the rest for themselves.
                    if main == "atmos check vol" {
                        its.iter().for_each(|j| self.pair[*j] = *j == k);
                    } else {
                        self.pair[k] = form.check(PAIRED[k].1);
                    }
                }
            } else if on && its.len() == 2 && its.iter().all(|k| !self.pair[*k]) {
                // Turned on with neither: Rough, and Fog.
                self.pair[its[0]] = true;
            }
            for k in its {
                form.set_check(PAIRED[k].1, on && self.pair[k]);
            }
        }
        self.were = form.checks.clone();
    }

    /// A press on the form's own parts: checks that hang together, and the moon follows its two.
    pub fn pressed(&mut self, form: &mut Form) {
        if !still() {
            self.pairs(form);
        }
        let now = (form.check("phase check"), form.check("moon image check"));
        if self.tab == 0 && !still() && self.moon_checks.replace(now) != Some(now) {
            self.moon_shows(form);
            self.dress(form);
        }
    }

    /// The Texture Editor's OK (0x49f6e4).
    pub fn deep_done(&mut self, form: &mut Form, t: Option<Texture>) {
        // No box is being typed in any more (real/eh5 s18).
        form.unfocus();
        if let (Some(j), Some(t)) = (self.deep.take(), t) {
            self.clouds[j].now = Some(t);
            self.shown(j, form);
        }
    }

    /// The pointer moved with the button held on one of them.
    pub fn motion(&mut self, form: &mut Form, x: i32, y: i32) -> bool {
        match &mut self.hold {
            None => return false,
            Some(Hold::Button(_) | Hold::Calm) => return true,
            Some(Hold::Bar(k, was)) => {
                let k = *k;
                let (_, field, most) = BARS[k];
                let d = x - std::mem::replace(was, x);
                if d == 0 {
                    return true;
                }
                form.slide_to(field, (form.get(field) + d as f32).clamp(0.0, most));
                if k < 2 {
                    self.shows[k] = form.get(field);
                } else {
                    self.moon_shows(form);
                }
            }
            Some(Hold::Pic(k, wx, wy)) => {
                let (_, _, _, across, up) = PICTURES[*k];
                for (field, d) in [(Some(across), x - *wx), (up, *wy - y)] {
                    if let Some(f) = field.filter(|_| d != 0) {
                        let (lo, hi) = range(f);
                        form.slide_to(f, (form.get(f) + d as f32).clamp(lo as f32, hi as f32));
                    }
                }
                (*wx, *wy) = (x, y);
                return true;
            }
            Some(Hold::Knob) => {
                let Some((l, t, r, b)) = form.elem_rect("cloud dir active") else { return true };
                let (cx, cy) = ((l + r) / 2, (t + b) / 2);
                let (dx, dy) = ((x - cx) as f64, (y - cy) as f64);
                let len = (dx * dx + dy * dy).sqrt();
                if len == 0.0 {
                    return true;
                }
                // 0x4a63b0.
                let (ux, uy) = (dx / len, dy / len);
                let mut a = uy.clamp(-1.0, 1.0).acos() * 180.0 / std::f64::consts::PI;
                if ux < 0.0 {
                    a = 360.0 - a;
                }
                a -= 90.0;
                if a < 0.0 {
                    a += 360.0;
                }
                self.wind = a as i64;
                self.knob = Some((cx + (19.5 * ux) as i32 - 7, cy + (19.5 * uy) as i32 - 6));
                self.keep();
            }
            Some(Hold::Ball(wx, wy)) => {
                let (mut dx, mut dy) = ((x - *wx) as f64 * 0.01, (*wy - y) as f64 * 0.01);
                (*wx, *wy) = (x, y);
                self.moon = moon_turned(self.moon, &mut dx, &mut dy);
                self.moon_shows(form);
            }
            Some(Hold::Colour(j, k, _)) => {
                let (j, k) = (*j, *k);
                let Some(p) = &mut form.pick else { return true };
                p.at = (x, y);
                self.colour(j, k, form);
                return true;
            }
        }
        self.dress(form);
        true
    }

    /// The colour under the pointer goes to the texture while it is being chosen.
    fn colour(&mut self, j: usize, k: usize, form: &mut Form) {
        let Some(c) = form.pick.as_ref().and_then(|p| p.on_strip(form).or(p.seen.get())) else { return };
        if let Some(t) = self.clouds[j].now.as_mut().filter(|t| t.colour.c[k] != [c[2], c[1], c[0]]) {
            t.colour.c[k] = [c[2], c[1], c[0]];
            if let Some(Hold::Colour(_, _, on)) = &mut self.hold {
                *on = true;
            }
            self.shown(j, form);
        }
    }

    pub fn release(&mut self, form: &mut Form, step: &mut dyn FnMut() -> u32) -> Ask {
        match self.hold.take() {
            Some(Hold::Button(k)) => return self.button(k, form, step),
            Some(Hold::Calm) => {
                // It stops the clouds (0x4a1570), once it is let go (real/eh1 s13, s14).
                for n in ["cloud text speed", "cloud text turbulence"] {
                    form.slide_to(n, 0.0);
                }
                (self.shows[0], self.shows[1]) = (0.0, 0.0);
                form.slid();
                self.dress(form);
            }
            Some(Hold::Colour(j, k, _)) => {
                self.colour(j, k, form);
                form.pick = None;
                self.dress(form);
            }
            Some(Hold::Bar(..) | Hold::Pic(..)) => {
                form.slid();
                self.dress(form);
            }
            _ => {}
        }
        Ask::Redraw
    }

    /// The cloud textures that were changed.
    pub fn textures(&self) -> [Option<&Texture>; 2] {
        [0, 1].map(|k| self.clouds[k].now.as_ref().filter(|_| self.clouds[k].changed))
    }

    /// Keep the shown tab's values (before switching tabs or applying).
    pub fn take(&mut self, f: &Form) {
        for (n, v) in &f.fields {
            if let Some(x) = self.fields.iter_mut().find(|x| &x.0 == n) {
                x.1 = *v;
            }
        }
        for (n, v) in &f.checks {
            if let Some(x) = self.checks.iter_mut().find(|x| &x.0 == n) {
                x.1 = *v;
            }
        }
    }

    /// OK: the palette with what was changed here.
    pub fn pal(&self) -> Option<Pal> {
        let (p, fields, checks) = self.from.as_ref()?;
        let mut p = p.clone();
        // What is switched off goes back to what it was (0x49f1c5..0x49f240), rainbow and the rest
        // do not. REBORN_SKYEDIT_STILL: all of it is kept.
        let off = |n: &str| !still() && ENABLES[..5].iter().any(|(f, c)| *f == n && !self.checks.iter().any(|k| k.0 == *c && k.1));
        let new = |n: &str| self.fields.iter().zip(fields).find(|(a, b)| a.0 == n && a.1 != b.1 && !off(n)).map(|(a, _)| a.1);
        for (n, get, (lo, hi)) in PAL_FIELDS {
            if let Some(v) = new(n) {
                *get(&mut p) = (v as i64).clamp(lo, hi);
            }
        }
        p.wind[0] = self.wind;
        let pos = ["position x text", "position y text", "position z text"];
        // Always: OK alone makes the duck's sun 0.7428, 0.5571, -0.3714 into 0.7449, 0.5536, -0.3725,
        // the unit of its boxes' 74, 55 and -37 (0x49f110; real/ef5's file). REBORN_SKYEDIT_SUNKEEP:
        // only when a box was changed, as before.
        if !reborn_core::envflag::flag("REBORN_SKYEDIT_SUNKEEP") || pos.iter().any(|n| new(n).is_some()) {
            let at = |n: &str| self.fields.iter().find(|f| f.0 == n).map_or(0.0, |f| (f.1 as f64).clamp(-99.0, 99.0) * 0.01);
            let v = pos.map(at);
            // Made a unit at once: the palette's ball shows it so (real/uc8 s7, no pixel off).
            let len = v.iter().map(|c| c * c).sum::<f64>().sqrt();
            if len != 0.0 {
                p.sun = v.map(|c| c / len);
            }
        }
        if !reborn_core::envflag::flag("REBORN_MOON_KEEP") {
            p.moon = if self.moon == moon_dir(p.moon) { moon_again(p.moon) } else { moon_angles(self.moon) };
        }
        let on = |n: &str| self.checks.iter().any(|c| c.0 == n && c.1);
        let was = |n: &str| checks.iter().any(|c| c.0 == n && c.1);
        // OK writes the secondary ring as its box shows it, so off while the rings are (real/uc8's
        // file: 0x3e000283 became 0x3c000283).
        for (bit, n) in PAL_CHECKS.iter().filter(|(_, n)| on(n) != was(n) || *n == "secondary rings check") {
            p.flags = (p.flags & !bit) | if on(n) { *bit } else { 0 };
        }
        // Volumetric World with neither kind chosen is the rough one, Blend with neither fog alone
        // (0x4a27db, 0x4a2b25); off, neither is on.
        for (n, both, first) in [("atmos check vol", 0x180_0000, 0x80_0000), ("atmos check blend", 0x20_2000, 0x20_0000)] {
            if !on(n) {
                p.flags &= !both;
            } else if p.flags & both == 0 {
                p.flags |= first;
            }
        }
        if !still() {
            // Off, Rings, Volumetric World and Blend take theirs along; Secondary Bow is as the
            // window remembers it (0x49f1f2, 0x49f240..0x49f284).
            for (k, (main, _, bit)) in PAIRED.iter().enumerate() {
                let keep = self.pair[k] && (on(main) || *main == "atmos check rainbows");
                p.flags = (p.flags & !bit) | if keep { *bit } else { 0 };
            }
        }
        (p.stars, p.comets, p.no_sun) = (on("stars check"), on("comets check"), on("disable check"));
        Some(p)
    }

    /// OK: the values with a known home go back into the sky.
    pub fn apply(&self, sky: &mut Sky) {
        let get = |n: &str| self.fields.iter().find(|f| f.0 == n).map_or(0.0, |f| f.1) as f64;
        let i = |n: &str| get(n).round() as i64;
        sky.set_env([i("shadow text"), i("cloud text density"), i("cloud text height"), i("atmos text fog"), i("atmos text height"), i("atmos text haze")]);
        // Cloud motion: only a changed value replaces the record's own number.
        let mut m = sky.cloud_motion.unwrap_or([1.0, 0.25, 0.0, 0.0]);
        for (k, n) in ["cloud text amp", "cloud text scale", "cloud text speed", "cloud text turbulence"].iter().enumerate() {
            if trunc100(m[k]) != i(n) {
                m[k] = get(n) / 100.0;
            }
        }
        sky.cloud_motion = Some(m);
        let on = |n: &str| self.checks.iter().any(|c| c.0 == n && c.1);
        let link = on("link to view check");
        for (bit, n) in FLAG_CHECKS {
            sky.flags = (sky.flags & !bit) | if on(n) { bit } else { 0 };
        }
        let mut s = sky.sun_moon.unwrap_or([0.0, 1.0, 4.0, 1.0, 5.0]);
        for (k, (n, mul)) in SUN_MOON.iter().enumerate() {
            if (s[k] * mul).round() as i64 != i(n) {
                s[k] = get(n) / mul;
            }
        }
        sky.sun_moon = Some(s);
        let mut w = sky.sun_word.unwrap_or(4);
        for (bit, n) in SUN_CHECKS {
            w = (w & !bit) | if on(n) { bit } else { 0 };
        }
        sky.sun_word = Some(w);
        let old = sky.sun_record.unwrap_or(sky.sun_dir) * 100.0;
        let v = reborn_core::glam::Vec3::new(get("position x text") as f32, get("position y text") as f32, get("position z text") as f32);
        if v != old.map(f32::trunc) && v.length() > 0.5 {
            sky.sun_record = Some(v.normalize());
            // Unlinked, the record is the world direction; linked, it turns with the camera
            // (the scene importer's rule) and takes effect on the next load.
            if !link {
                sky.sun_dir = v.normalize();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn moon_loses_a_degree() {
        assert_eq!(super::moon_again([220, -30]), [219, -29]);
        assert_eq!(super::moon_again([0, 0]), [0, 0]);
    }

    #[test]
    fn trunc100_extended() {
        // Real dialog readings: oldcanyon -196, 10, duck 100, 25, 50, 20.
        assert_eq!(super::trunc100(-1.97), -196);
        assert_eq!(super::trunc100(0.1), 10);
        assert_eq!(super::trunc100(1.0), 100);
        assert_eq!(super::trunc100(0.25), 25);
        assert_eq!(super::trunc100(0.5), 50);
        assert_eq!(super::trunc100(0.2), 20);
    }
}
