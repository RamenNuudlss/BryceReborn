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
//! - The cloud swatches are (0, 36, 255), (125, 255, 255) and white on both scenes.
//!
//! - Starfield and Comets: the sun record's word 268 (Sky::sun_word).
//!
//! Not decoded: Disable Sunlight (off on every captured scene), and the rainbow,
//! volumetric and blend values (off on every captured scene). They start off and are kept for
//! the session only. The phase-shaded moon (oldcanyon: a dark disc with a thin crescent) is
//! real Bryce's phase mask over the picture (`moon_mask`, 0x4a50a0).
//! REBORN_SKYEDIT_OLD: the menu item only logs, as before.

use crate::form::Form;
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
/// (real oldcanyon amplitude -1.97 reads -196, where the double product is exactly -197).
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

pub struct SkyEdit {
    /// 0..=2.
    pub tab: usize,
    pub fields: Vec<(String, f32)>,
    pub checks: Vec<(String, bool)>,
    /// Cloud Cover's Stratus and Cumulus previews.
    previews: Vec<(String, reborn_core::picture::Image)>,
    /// The moon phase light's angles in whole degrees (Sky::moon_angles; dialog +0x180, +0x184).
    moon_ang: [i32; 2],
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
fn moon_again([a, b]: [i64; 2]) -> [i64; 2] {
    let rad = 0.01745329251994; // 0x624598
    let (a, b) = (a as f64 * rad, b as f64 * rad);
    let (x, y, z) = (b.cos() * a.sin(), b.sin() * a.sin(), a.cos());
    let mut turn = z.clamp(-1.0, 1.0).acos();
    if x < 0.0 {
        turn = std::f64::consts::TAU - turn;
    }
    let tilt = (y / turn.sin()).clamp(-1.0, 1.0).asin();
    [(turn * 57.29577951) as i64, (tilt * 57.29577951) as i64]
}

/// The moon phase shadow over the Sun & Moon tab's moon picture, as real Bryce draws it
/// (0x4a50a0, tables from 0x4a4b20, light from 0x4a5040; docs/ui.md "Moon phase"). For a control
/// `h` pixels high (R = h / 2), angles `a`, `b` in degrees and softness `hard` (0..100), returns
/// the black's alpha at control pixel (x, y): 255 on the dark side, the softness ramp past the
/// terminator, 0 outside the disc.
fn moon_mask(h: i32, a: i32, b: i32, hard: i32) -> Vec<u32> {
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
    // Light (sin A cos B, sin A sin B, cos A), its x and y scaled by (R - 8) / R into 1/1024 units.
    let rad = 0.01745329251994f64;
    let (fa, fb) = (a as f64 * rad, b as f64 * rad);
    let (lx, ly, lz) = (fa.sin() * fb.cos(), fa.sin() * fb.sin(), fa.cos());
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

/// The Cloud Cover previews: the scene's "high cloud texture" in the Stratus box and its "low
/// cloud texture" in the Cumulus box, each as the Materials Lab colour thumbnail at 92 x 92 with
/// scale 0.2 (labthumbs::thumbnails_scaled). Real duck and oldcanyon: all four boxes match pixel
/// for pixel. REBORN_SKYEDIT_NOPREVIEW: the art's grey boxes.
fn cloud_previews(scene: Option<&std::path::Path>) -> Vec<(String, reborn_core::picture::Image)> {
    if reborn_core::envflag::flag("REBORN_SKYEDIT_NOPREVIEW") {
        return Vec::new();
    }
    let Some(c) = scene.and_then(|p| std::fs::read(p).ok()).and_then(|d| reborn_core::br3::Composite::parse(d).ok()) else { return Vec::new() };
    let Some(perm) = reborn_core::bnoise::Perm::locate() else { return Vec::new() };
    let objs = c.objects();
    let mut out = Vec::new();
    for (tex, elem) in [("high cloud texture", "cloud preview stratus"), ("low cloud texture", "cloud preview cumulus")] {
        let Some(o) = objs.iter().find(|o| o.class == "C3dTexture" && o.name == tex) else { continue };
        let Some(t) = reborn_core::btexture::Texture::parse(&o.data, o.data[0] == 1) else { continue };
        let [px, _, _] = reborn_core::labthumbs::thumbnails_scaled(&t, &perm, 92, 0.2);
        out.push((elem.to_string(), reborn_core::picture::Image { w: 92, h: 92, px }));
    }
    out
}

pub fn enabled() -> bool {
    !reborn_core::envflag::flag("REBORN_SKYEDIT_OLD")
}

impl SkyEdit {
    pub fn from_sky(sky: &Sky, pal: Option<&Pal>, scene: Option<&std::path::Path>) -> SkyEdit {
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
        let moon_ang = sky.moon_angles.map_or([220, -30], |m| [m[0] as i32, m[1] as i32]);
        SkyEdit { tab: 0, fields, checks, previews: cloud_previews(scene), moon_ang, from }
    }

    /// The form for the current tab.
    pub fn open(&self, bryce: &std::path::Path) -> Option<Form> {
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
                let mask = moon_mask(bt - t, self.moon_ang[0], self.moon_ang[1], get("phase s text") as i32);
                let n = (((bt - t) >> 1).max(9) * 2) as usize;
                let op = ((100.0 - get("phase e text").clamp(0.0, 100.0)) as f64 * 2.55) as u32;
                form.overlay_masked("moon phase control", pic, |x, y| if x < n && y < n { mask[y * n + x] } else { 0 }, op, Some(r));
            } else {
                form.overlay_shaded("moon phase control", pic, k, Some(r));
            }
        }
        if tab == 1 {
            // Real duck: the wind knob over the dial (its own alpha), the Speed and Turbulence
            // bars coloured to their value (50 and 20 of 100), and the arrow of the layer being
            // edited (Stratus) dark, the other left as the art's light one.
            if !reborn_core::envflag::flag("REBORN_SKYEDIT_NOACTIVE") {
                form.overlay_own("cloud dir active", "cloud dir active");
            }
            form.overlay_own("cloud dir scrubber", "cloud dir scrubber");
            form.overlay_part("cloud dir speed", "cloud dir speed", get("cloud text speed") / 100.0);
            form.overlay_part("cloud dir turbulence", "cloud dir turbulence", get("cloud text turbulence") / 100.0);
            form.overlay_own("cloud arrow stratus", "cloud arrow stratus");
            form.pictures.extend(self.previews.iter().cloned());
            for (k, c) in SWATCHES.iter().enumerate() {
                for layer in ["stratus", "cumulus"] {
                    form.fills.push((format!("cloud color {k} {layer}"), *c));
                }
            }
        }
        if let Some(i) = form.first_enabled() {
            form.focus(i);
        }
        Some(form)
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
        let new = |n: &str| self.fields.iter().zip(fields).find(|(a, b)| a.0 == n && a.1 != b.1).map(|(a, _)| a.1);
        for (n, get, (lo, hi)) in PAL_FIELDS {
            if let Some(v) = new(n) {
                *get(&mut p) = (v as i64).clamp(lo, hi);
            }
        }
        let pos = ["position x text", "position y text", "position z text"];
        if pos.iter().any(|n| new(n).is_some()) {
            let at = |n: &str| self.fields.iter().find(|f| f.0 == n).map_or(0.0, |f| (f.1 as f64).clamp(-99.0, 99.0) * 0.01);
            let v = pos.map(at);
            // Made a unit at once: the palette's ball shows it so (real/uc8 s7, no pixel off).
            let len = v.iter().map(|c| c * c).sum::<f64>().sqrt();
            if len != 0.0 {
                p.sun = v.map(|c| c / len);
            }
        }
        if !reborn_core::envflag::flag("REBORN_MOON_KEEP") {
            p.moon = moon_again(p.moon);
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
