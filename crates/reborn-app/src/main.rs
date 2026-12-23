//! Bryce Reborn: the Bryce 3D workspace. The interface art and layout are read at runtime from the
//! user's own Bryce 3D install (REBORN_BRYCE/Data/*.dat); nothing from Bryce is embedded here.
//!
//! usage: bryce-reborn [scene.br3]

mod matlab;
mod tedit;
mod attrs;
mod family;
mod form;
mod browser;
mod timeroom;
mod tabs;
mod colordlg;
mod lightlab;
mod dte;
mod qtex;
mod pictedit;
mod texio;
mod native_menu;
mod skyedit;
mod skylib;
mod objlib;
mod userpresets;
mod assettest;

use reborn_core::picture::Image;
use reborn_core::glam::{Mat3, Vec2, Vec3};
use reborn_core::scene::Xform;
use reborn_core::render::RenderSettings;
use reborn_core::ui::{blit, UiFile};
use std::num::NonZeroU32;
use std::rc::Rc;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

/// Where the workspace sits on the screen. Measured on the original (Wine, 1024×768 desktop,
/// workdata/ui/open-*.png): Bryce fills the screen with black and centres a workspace of
/// (area + 160) × (area + 118), shifted 19 pixels down. The area is the document resolution,
/// at least 480×360 (kairock, a 360×360 document, gets a 480×360 area with paper either side;
/// calypsospacebase, 800×460, gets a 960×578 workspace at (32, 114)).
#[derive(Clone, Copy)]
struct Layout {
    /// Screen (frame buffer) size.
    sw: usize,
    sh: usize,
    /// Workspace origin on the screen.
    ox: i32,
    oy: i32,
    /// Document resolution.
    dw: usize,
    dh: usize,
    /// View area: the document resolution, at least 480×360.
    aw: usize,
    ah: usize,
}

static LAYOUT: std::sync::Mutex<Layout> = std::sync::Mutex::new(Layout { sw: 1024, sh: 768, ox: 192, oy: 164, dw: 480, dh: 360, aw: 480, ah: 360 });

fn lay() -> Layout {
    *LAYOUT.lock().unwrap()
}

/// Set the screen size and/or the document resolution and place the workspace.
fn set_layout(screen: Option<(usize, usize)>, doc: Option<(usize, usize)>) {
    let mut l = LAYOUT.lock().unwrap();
    if let Some((w, h)) = screen {
        (l.sw, l.sh) = (w.max(1), h.max(1));
    }
    if let Some((w, h)) = doc {
        (l.dw, l.dh) = (w.max(16), h.max(16));
    }
    (l.aw, l.ah) = (l.dw.max(480), l.dh.max(360));
    if modern() {
        // Modern interface: the frame is just the workspace; the window scales it to fit.
        (l.sw, l.sh, l.ox, l.oy) = (l.aw + 160, l.ah + 118, 0, 0);
        return;
    }
    // In a real window the view area takes the room the window has beyond the workspace, so the
    // interface reaches the window's edges instead of sitting between black bars (user report,
    // 16:9 screen); the document stays its own size, centred on the paper, as it is whenever the
    // area is larger than it. The original kept the area at the document's size. REBORN_NOFILL:
    // as the original.
    if FILL_AREA.load(std::sync::atomic::Ordering::Relaxed) || reborn_core::envflag::flag("REBORN_FILL") {
        l.aw = l.aw.max(l.sw.saturating_sub(160));
        // The workspace starts at the window's top edge: the menu bar drops over it when the
        // cursor reaches the top, as it does on the original at a screen its interface fills.
        // A 19-row strip left clear for the bar showed as a black band (user report).
        // REBORN_FILL_MENUGAP: keep the strip.
        let gap = if reborn_core::envflag::flag("REBORN_FILL_MENUGAP") { 19 } else { 0 };
        l.ah = l.ah.max(l.sh.saturating_sub(118 + gap));
        l.ox = ((l.sw as i32 - (l.aw as i32 + 160)) / 2).max(0);
        l.oy = (l.sh as i32 - (l.ah as i32 + 118)).clamp(0, gap as i32);
        return;
    }
    l.ox = ((l.sw as i32 - (l.aw as i32 + 160)) / 2).max(0);
    l.oy = ((l.sh as i32 - (l.ah as i32 + 118)) / 2 + 19).max(0);
}

/// The interface style. Classic (the default) is the original's: the whole screen, black
/// round the workspace, the menu bar only while the cursor is at the top edge. Modern is a
/// normal resizable window with the menu bar always shown, a dark neutral surround and the
/// workspace scaled smoothly to fit. Set by the "modern_ui" preference, REBORN_MODERN=1/0, or
/// F11 at run time.
static MODERN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Set when the save question before Quit was answered Save or Don't Save: the event loop ends.
static QUIT_ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Set by a save and cleared by whatever may change the document after it: while set, New, Open,
/// Quit and Revert go ahead without their question (see `ask_save`).
static UNCHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The document was made by File > New and has not been rendered: its picture is white.
static NEW_BLANK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The Pictures window is up for a 2D picture just made with the Create palette's icon.
/// Set while File > Open loads a scene in a running session.
static SESSION_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The selection a scene was opened with (usize::MAX: none).
static OPEN_SEL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);
/// The scene was opened in a session with no picture beside it: wireframe, white behind it.
static OPEN_WIRE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The next fresh document render was begun by the user (Ctrl+R or the Render button).
static WANT_REPORT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The picture shown came from the Render command (Ctrl+R), not the Render button or Escape.
static MENU_RENDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Set while File > New builds its document: the render menu's settings stay the session's.
static KEEP_OPTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Set while the start-up document is being built (see `App::new_document`).
static START_DOC: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PICT_NEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The highest number given to a new object of each name in the open document.
static NAME_SEQ: std::sync::Mutex<std::collections::BTreeMap<String, usize>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
/// A scene has been opened and nothing done since: the status text is empty.
static JUST_OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// How many times Document Setup has been opened.
static DSET_SHOWN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Whether the classic view area grows to fill the window (see set_layout); set when a real
/// window opens, never for snapshots or REBORN_SCREEN.
static FILL_AREA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn modern() -> bool {
    MODERN.load(std::sync::atomic::Ordering::Relaxed)
}

/// Window pixels -> interface pixels: (scale, x offset, y offset), set by redraw.
static VIEW: std::sync::Mutex<(f64, f64, f64)> = std::sync::Mutex::new((1.0, 0.0, 0.0));

/// A window position in interface (workspace frame) pixels.
/// The control palette's camera controls (Bryce 3D.exe enables and disables them together).
const CAMERA_CONTROLS: [&str; 4] = ["trackball control", "camera YZ control", "camera XY control", "camera XZ control"];

fn to_ws(x: f64, y: f64) -> (i32, i32) {
    let (k, dx, dy) = *VIEW.lock().unwrap();
    // A click hits the interface pixel drawn under it: redraw_modern samples window pixel x at
    // its centre x + 0.5, so the click does too. Without it, at a scale like 1.37 about a third of
    // the window columns clicked the neighbouring interface pixel (whole scales are unaffected).
    // REBORN_CLICK_FLOOR: the window pixel's corner.
    let c = if reborn_core::envflag::flag("REBORN_CLICK_FLOOR") { 0.0 } else { 0.5 };
    (((x + c - dx) / k).floor() as i32, ((y + c - dy) / k).floor() as i32 + native_menu::offset())
}

/// Window pixels per interface pixel in the classic interface: the scale at which the
/// workspace (the view area plus its 160 x 118 frame, and the 19 px the original leaves for the
/// menu bar above and below) just fills the window, whatever its size (user reports: the
/// 640 x 478 workspace sat small in the middle of a 2560 x 1440 screen at 1:1, and still did at a
/// whole 2x). A scale within 2% of a whole number is that number, drawn pixel for pixel; others
/// are drawn with sharp-edged filtering (scale_frame). Not the original's behaviour, which drew
/// 1:1 at the 640 x 480 to 1024 x 768 of its era. REBORN_PIXSCALE_WHOLE: the largest whole
/// multiple that fits. REBORN_PIXSCALE_DPI: the display scale factor, rounded (the first rule).
fn pixel_scale(win: &Window) -> f64 {
    if reborn_core::envflag::flag("REBORN_PIXSCALE_DPI") {
        return win.scale_factor().round().max(1.0);
    }
    let size = win.inner_size();
    let l = lay();
    // From the document's own area, not the filled one (set_layout), which depends on this scale.
    let (aw, ah) = (l.dw.max(480), l.dh.max(360));
    let k = (size.width as f64 / (aw + 160) as f64).min(size.height as f64 / (ah + 118 + 38) as f64);
    if reborn_core::envflag::flag("REBORN_PIXSCALE_WHOLE") {
        return k.floor().max(1.0);
    }
    let k = k.max(0.25);
    if k >= 1.0 && (k - k.round()).abs() < 0.02 { k.round() } else { k }
}

/// The classic frame drawn k window pixels per interface pixel for a k that is not whole: each
/// window pixel takes the interface pixel under its centre, blending with the neighbour only
/// within half a window pixel of the border between two (so the art keeps hard pixel edges
/// without the uneven columns of nearest sampling). `off` rows at the frame's top are skipped
/// (the native menu bar's).
fn scale_frame(frame: &[[u8; 4]], fw: usize, fh: usize, off: usize, buf: &mut [u32], ww: usize, k: f64) {
    use reborn_core::rayon::prelude::*;
    let tap = |d: usize, n: usize| {
        let f = ((d as f64 + 0.5) / k - 0.5).max(0.0);
        let i0 = (f as usize).min(n - 1);
        let t = ((f - f.floor() - 0.5) * k + 0.5).clamp(0.0, 1.0);
        (i0, (i0 + 1).min(n - 1), (t * 256.0) as u32)
    };
    let xs: Vec<(usize, usize, u32)> = (0..ww).map(|x| tap(x, fw)).collect();
    buf.par_chunks_mut(ww).enumerate().for_each(|(y, row)| {
        let (y0, y1, ty) = tap(y, fh.saturating_sub(off).max(1));
        let (r0, r1) = (&frame[(y0 + off).min(fh - 1) * fw..], &frame[(y1 + off).min(fh - 1) * fw..]);
        for (px, &(x0, x1, tx)) in row.iter_mut().zip(&xs) {
            let mut o = 0u32;
            for c in 0..3 {
                let a = r0[x0][c] as u32 * (256 - tx) + r0[x1][c] as u32 * tx;
                let b = r1[x0][c] as u32 * (256 - tx) + r1[x1][c] as u32 * tx;
                o = o << 8 | (a * (256 - ty) + b * ty + 32768) >> 16;
            }
            *px = o;
        }
    });
}

/// Whether the classic interface takes the whole screen with no title bar, as the original did.
/// Off by default: the window is a normal maximized one, so it can be minimized, resized and
/// closed (user report). Alt+Enter switches and saves the choice; REBORN_FULLSCREEN forces it.
fn classic_fullscreen(prefs: &Prefs) -> bool {
    prefs.fullscreen || reborn_core::envflag::flag("REBORN_FULLSCREEN")
}

/// Screen size: every drawing buffer is this big.
fn ws_w() -> usize {
    lay().sw
}
fn ws_h() -> usize {
    lay().sh
}

/// The document's rectangle on the screen, centred in the view area: (x, y, w, h).
/// The colour that stands for the full-window render in the interface frame: where the frame
/// still shows it after everything is drawn, redraw puts the render's own pixels.
const HIRES_KEY: [u8; 4] = [255, 0, 254, 255];

fn doc_rect() -> (i32, i32, i32, i32) {
    let l = lay();
    (l.ox + 140 + (l.aw - l.dw + 1) as i32 / 2, l.oy + 80 + (l.ah - l.dh + 1) as i32 / 2, l.dw as i32, l.dh as i32)
}

struct Palette {
    ui: UiFile,
    x: i32,
    y: i32,
    /// Root size when the palette is stretched (the time palette spans the view area).
    size: Option<(usize, usize)>,
    /// Each element's rectangle in palette coordinates from the element tree (None when the
    /// element is not placed: no eset reaches it, or the file has no esets).
    placed: Vec<Option<reborn_core::ui::Rect>>,
}

impl Palette {
    fn new(ui: UiFile) -> Palette {
        let mut p = Palette { ui, x: 0, y: 0, size: None, placed: Vec::new() };
        p.place();
        p
    }

    fn dims(&self) -> (usize, usize) {
        self.size.or_else(|| self.ui.size()).unwrap_or((1, 1))
    }

    /// Lay the element tree out for the current root size.
    fn place(&mut self) {
        self.placed = vec![None; self.ui.elements.len()];
        if self.ui.esets.is_empty() || reborn_core::envflag::flag("REBORN_UI_FLAT") {
            return;
        }
        let (w, h) = self.dims();
        for pl in self.ui.tree(w as i32, h as i32) {
            self.placed[pl.elem].get_or_insert(pl.rect);
        }
    }

    /// An element's rectangle in palette coordinates.
    fn rect(&self, ei: usize) -> reborn_core::ui::Rect {
        self.placed.get(ei).copied().flatten().unwrap_or(self.ui.elements[ei].rect)
    }
}

/// Draw 8×8 text (public-domain font8x8 glyphs) into the workspace buffer.
fn text(px: &mut [[u8; 4]], x: i32, y: i32, s: &str, c: [u8; 4]) {
    use font8x8::UnicodeFonts;
    let mut cx = x;
    for ch in s.chars() {
        if let Some(g) = font8x8::BASIC_FONTS.get(ch) {
            for (row, bits) in g.iter().enumerate() {
                for col in 0..8 {
                    if bits & (1 << col) != 0 {
                        let (xx, yy) = (cx + col, y + row as i32);
                        if xx >= 0 && yy >= 0 && (xx as usize) < ws_w() && (yy as usize) < ws_h() {
                            px[yy as usize * ws_w() + xx as usize] = c;
                        }
                    }
                }
            }
        }
        cx += 7;
    }
}

fn fill(px: &mut [[u8; 4]], x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 4]) {
    for y in y0.max(0)..y1.min(ws_h() as i32) {
        for x in x0.max(0)..x1.min(ws_w() as i32) {
            px[y as usize * ws_w() + x as usize] = c;
        }
    }
}

/// See `Workspace::hover_weight`.
fn hover_weight_at(ms: f32) -> u32 {
    let n = ((ms - 1043.0) / 51.3).floor();
    if n < 1.0 || reborn_core::envflag::flag("REBORN_HOVER_STILL") {
        return 140;
    }
    let n = n as u32;
    if n <= 7 {
        return 140 - 20 * n;
    }
    // Step 8 is the second 0; from there 26 steps a turn.
    let k = (n - 8) % 26;
    match k {
        0 => 0,
        1..=12 => 20 * k,
        13 => 256,
        _ => 256 - 20 * (k - 13),
    }
}

/// Weight (of 256) of the part of an edit tool under the cursor, `ms` after the cursor came
/// onto it. Real, cursor parked on Resize's X+ handle and the tool grabbed every 51 ms
/// (real/pul6, 70 frames, least-squares weight of "resize x+ normal" over the resting tool):
/// full until the frame at 0.94 s, then the same steps of 20 a tick as an icon's highlight
/// (`hover_weight_at`), from the top: 236 .. 16, 0, 20 .. 240, 256, 236 .. (0 at 1.60 s and
/// 2.90 s, full at 2.26 s and 3.59 s: 26 ticks, 1.30 s, a turn). With the first tick 896 ms
/// in, all 70 frames come within 5 of 256 (892 to 900: at most 2 off).
fn part_weight_at(ms: f32) -> u32 {
    let n = ((ms - 896.0) / 51.3).floor();
    if n < 1.0 || reborn_core::envflag::flag("REBORN_HOVER_STILL") {
        return 256;
    }
    let k = (n as u32 + 13) % 26;
    match k {
        0 => 0,
        1..=12 => 20 * k,
        13 => 256,
        _ => 256 - 20 * (k - 13),
    }
}

/// Menu bar layout: title x positions.
fn menu_titles(menus: &[reborn_core::ui::Menu]) -> Vec<(i32, i32)> {
    let mut x = 8;
    menus
        .iter()
        .map(|m| {
            let w = m.title.len() as i32 * 7 + 14;
            let r = (x, x + w);
            x += w;
            r
        })
        .collect()
}

/// An object's polygon count as Bryce's status text sums it (each class's vtable +0x180: spheres
/// and tori 256, cones and cylinders 32, cubes 6, planes and 2D faces 1, terrains 2·side², meshes
/// their triangles). A slab, a cube without end across x and z here, counts 2: the original's
/// new slab reads "Slab 1" / "2 polygons" (real/sv_wat, sv_gnd, sv_cld). REBORN_SLAB_POLYS6: 6,
/// as before.
/// A new object as the Create palette made it: its name and placement then, and the first
/// matrix and centre the original's own new object of the kind has in its saved record, in
/// full precision. While the object is still as it was made, its record is saved with these
/// (`br3::save_as_made`).
struct Made {
    name: String,
    to_local: reborn_core::glam::Mat3,
    origin: reborn_core::glam::Vec3,
    m1: [f64; 9],
    t2: [f64; 3],
    /// The preset it was given: the library file and the material record's block there.
    preset: Option<(std::path::PathBuf, u32)>,
}

/// Place a new object's preset material on it as the importer places a file's materials (the
/// shape's texture box and parametric kind). The original's small preview of a new water plane
/// is the same before and after saving and opening it again (real/pm_b_wat s1 against
/// pm_c_wat s0: 0 pixels); ours left the new plane's textures unplaced, so its preview was
/// 1,734 pixels from the original's where the reopened file's is 24.
/// REBORN_NEWPRESET_UNPLACED: unplaced, as before.
fn place_preset(o: &mut reborn_core::scene::Object) {
    if reborn_core::envflag::flag("REBORN_NEWPRESET_UNPLACED") {
        return;
    }
    use reborn_core::material::ParamShape as P;
    use reborn_core::scene::Shape as S;
    let (xm, xt) = o.xform.map_or((Mat3::IDENTITY, Vec3::ZERO), |x| (x.to_local.inverse(), x.origin));
    let (lo, hi) = reborn_core::br3::texture_box(&o.shape);
    let ps = match o.shape {
        S::Sphere { .. } => P::Sphere,
        S::Cube { .. } => P::Cube,
        S::Cylinder => P::Cylinder,
        S::Cone => P::Cone,
        S::Plane { .. } => P::Plane,
        _ => P::Other,
    };
    o.material.place_textures(xm, xt, lo, hi, ps);
}

fn glam_vec3(p: [f64; 3]) -> reborn_core::glam::Vec3 {
    reborn_core::glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}

/// A light's polygon count in the status text (see `info_lines`).
fn light_polys(l: &reborn_core::scene::Light) -> i64 {
    use reborn_core::scene::LightKind as K;
    match l.kind {
        K::Radial => 256,
        K::Spot => 32,
        K::SquareSpot | K::Parallel => 6,
    }
}

fn shape_polys(s: &reborn_core::scene::Shape) -> i64 {
    use reborn_core::scene::Shape;
    match s {
        Shape::Sphere { .. } | Shape::Torus { .. } => 256,
        Shape::Cone | Shape::Cylinder => 32,
        Shape::Cube { min, .. } if min.x <= -1000.0 && !reborn_core::envflag::flag("REBORN_SLAB_POLYS6") => 2,
        Shape::Cube { .. } => 6,
        Shape::Plane { .. } | Shape::Disk | Shape::Square => 1,
        Shape::Terrain(t) => 2 * (t.field.res as i64).pow(2),
        Shape::Mesh(m) => m.tris.len() as i64,
    }
}

struct Workspace {
    palettes: Vec<Palette>,
    menus: Vec<reborn_core::ui::Menu>,
    /// Menu bar visible (cursor at the top edge, as in Bryce) and the open menu.
    menubar: bool,
    open_menu: Option<usize>,
    menu_hover: Option<usize>,
    /// Create / Edit / Sky&Fog palettes share the top slot (palette index 1).
    tabs: Vec<UiFile>,
    doc: Option<Image>,
    /// The selection's chiclets (docwindow.dat "<name> chiclet") at screen positions, with the
    /// family colour for the family one.
    chiclets: Vec<(&'static str, i32, i32, [u8; 3])>,
    /// The selection rectangle being dragged in the document (screen x0, y0, x1, y1).
    marquee: Option<(i32, i32, i32, i32)>,
    /// Nano preview: a small render shown in the control palette's preview box.
    nano: Option<Image>,
    /// Status lines under the control palette ("5 objects", "2324 polygons", time).
    status: Vec<String>,
    /// Status lines when no help is up (App::info_lines).
    info: Vec<String>,
    hover: Option<(usize, usize)>,
    /// The cursor in workspace pixels, when known.
    pointer: Option<(i32, i32)>,
    /// The part of an edit tool the mouse went down on: (palette, element, part).
    pressed_part: Option<(usize, usize, usize)>,
    /// The element the mouse went down on and still holds: (palette, element).
    pressed: Option<(usize, usize)>,
    /// The help lines went blank when the cursor left an element with help: the object counts
    /// (`info`) as they were then. See `help_track`.
    help_gone: Option<Vec<String>>,
    /// The part of an edit tool under the cursor (palette, element, part) and since when.
    part_since: Option<((usize, usize, usize), std::time::Instant)>,
    /// Alt is held (an edit tool's handle then shows its both-ways state).
    alt: bool,
    /// The display palette's tools are showing: (the options above, zoom and pan at the foot).
    tools: (bool, bool),
    /// When the cursor came onto `hover` (the highlight pulses from then on).
    hover_since: Option<std::time::Instant>,
    /// The document's own status text was put up after the element's help: it shows until the
    /// pointer comes to another element.
    help_under: bool,
    /// Fixed age of the hover in milliseconds (scripts: `hover:x,y,ms`).
    hover_ms: Option<f32>,
    /// State image per element name in the top palette (Sky & Fog thumbnails follow the values).
    states: std::collections::HashMap<String, usize>,
    /// Display palette options that are on (their images show with the palette's tools).
    options_on: std::collections::HashSet<String>,
    /// Sky & Fog colour chips: picker element -> colours filling it in equal parts (Import::sky_chips).
    chips: Vec<(String, Vec<[u8; 3]>)>,
    /// Sky & Fog drawn widgets (reborn_core::skywidgets): element -> (width, pixels; alpha 0 =
    /// leave the palette image).
    widgets: Vec<(String, usize, Vec<[u8; 4]>)>,
    /// docwindow.dat: the view area's paper tile and the document's chiclets.
    docwin: Option<UiFile>,
    /// Animation duration and current time shown by the time guide.
    guide_time: (f32, f64),
    /// Pixels per second on the time guide (set by time_guide).
    guide_scale: f32,
    /// The time guide's scroll state as the original keeps it on the time palette: the start
    /// time of the visible span (+0x148) and the scrubber's pixel scroll (+0x1d8).
    guide_start: f64,
    guide_scrub: i32,
    /// Bryce's palette fonts from Data/system.dat, by name.
    fonts: std::collections::HashMap<String, reborn_core::font::OutlineFont>,
}

impl Workspace {
    fn load(bryce: &std::path::Path) -> Workspace {
        let data = bryce.join("Data");
        // Positions are set by relayout().
        let layout = [("controlpalette.dat", 0, 0), ("createpalette.dat", 0, 0), ("timepalette.dat", 0, 0), ("displaypalette.dat", 0, 0)];
        let mut palettes = Vec::new();
        for (f, x, y) in layout {
            match UiFile::load(&data.join(f)) {
                Ok(ui) => palettes.push(Palette { x, y, ..Palette::new(ui) }),
                Err(e) => eprintln!("bryce-reborn: {e}"),
            }
        }
        let tabs = ["editpalette.dat", "skyfogpalette.dat"].iter().filter_map(|f| UiFile::load(&data.join(f)).ok()).collect();
        let menus = reborn_core::ui::load_menus(&data.join("menus.dat")).unwrap_or_default();
        let docwin = UiFile::load(&data.join("docwindow.dat")).ok();
        let mut ws = Workspace { help_under: false, palettes, menus, menubar: false, open_menu: None, menu_hover: None, tabs, doc: None, chiclets: Vec::new(), marquee: None, nano: None, status: Vec::new(), info: Vec::new(), hover: None, pointer: None, pressed_part: None, pressed: None, help_gone: None, part_since: None, alt: false, tools: (false, false), hover_since: None, hover_ms: None, options_on: ["plop render mode".to_string(), "hide underground shadows".to_string()].into_iter().collect(), states: Default::default(), chips: Vec::new(), widgets: Vec::new(), docwin, guide_time: (0.0, 0.0), guide_scale: 100.0, guide_start: 0.0, guide_scrub: 0, fonts: Default::default() };
        for n in ["helvetica", "helvetica bold"] {
            if let Some(f) = reborn_core::font::OutlineFont::load(&data.join("system.dat"), n) {
                ws.fonts.insert(n.to_string(), f);
            }
        }
        ws.relayout();
        // REBORN_UIDUMP=<n>: print palette n's element tree (esets, flags, placed rectangles).
        if let Some(n) = std::env::var("REBORN_UIDUMP").ok().and_then(|v| v.parse::<usize>().ok()) {
            if let Some(p) = ws.palettes.get(n) {
                for (k, e) in p.ui.elements.iter().enumerate() {
                    eprintln!("elem {k} {:?} kind {} flags {:#x} rect {:?} placed {:?} states {:?} image {:?} rest {:?} layer {} imel {:?}", e.name, e.kind, e.flags, e.rect, p.placed.get(k).copied().flatten(), e.states, e.image, e.rest, e.layer, e.imel);
                }
                let mut ks: Vec<&String> = p.ui.esets.keys().collect();
                ks.sort();
                for k in ks {
                    eprintln!("eset {k:?}: {:?}", p.ui.esets[k].iter().map(|c| format!("{}{} p{}", c.name, if c.create { "" } else { " (on demand)" }, c.priority)).collect::<Vec<_>>());
                }
                let mut ts: Vec<&String> = p.ui.texts.keys().collect();
                ts.sort();
                eprintln!("texts {ts:?}");
                let mut hs: Vec<(&String, &Vec<String>)> = p.ui.help.iter().collect();
                hs.sort();
                for (k, v) in hs {
                    eprintln!("help {k:?}: {v:?}");
                }
            }
        }
        ws
    }

    /// The Time/Selection Palette Toggle ("page flip", and the s key): the time palette's time
    /// and key controls give way to its selection and VCR containers, and back. In
    /// timepalette.dat the four are children of "palette container"; the two that start out
    /// hidden have bit 0 of their kind clear (0x2000147e against 0x2000147f), which is what
    /// keeps an element from being placed. Real duck (real/sp1 s1, pk3 s7): after a click on
    /// the toggle or the s key the object type icons and the arrows stand where the transport
    /// and key buttons were.
    fn flip_palette(&mut self) {
        if let Some(p) = self.palettes.get_mut(2) {
            for e in &mut p.ui.elements {
                if matches!(e.name.as_str(), "time controls" | "key controls" | "selection container" | "vcr container") {
                    e.kind ^= 1;
                }
            }
        }
        self.relayout();
    }

    /// The selection palette is up (see flip_palette).
    fn selection_palette(&self) -> bool {
        self.palettes.get(2).is_some_and(|p| p.ui.elements.iter().any(|e| e.name == "selection container" && e.kind & 1 != 0))
    }

    /// Place the palettes round the view area (measured on the original, workdata/ui/open-*.png):
    /// the control palette at the workspace's top-left, the create / edit / sky palette at
    /// (140, 0), the time palette right-aligned under the area and the display palette
    /// bottom-aligned on its right.
    fn relayout(&mut self) {
        let l = lay();
        let (aw, ah) = (l.aw as i32, l.ah as i32);
        // The time palette's root is stretched from the area's left edge to the workspace's
        // right edge (area width + 20); its own positioning options keep the controls at the
        // right and stretch the guide (open-calypsospacebase.png, an 800-wide area).
        let pos = [(0, 0), (140, 0), (140, 80 + ah), (140 + aw, 80 + ah - 360)];
        for (i, (p, (x, y))) in self.palettes.iter_mut().zip(pos).enumerate() {
            (p.x, p.y) = (l.ox + x, l.oy + y);
            // The control palette's root fills the workspace's height: its text container is
            // pinned to the bottom (the time readout sits 5 px above the workspace's bottom).
            if i == 0 && !reborn_core::envflag::flag("REBORN_UI_FLAT") {
                p.size = Some((140, (ah + 118) as usize));
            }
            if i == 2 && !reborn_core::envflag::flag("REBORN_UI_FLAT") {
                let h = p.ui.size().map_or(38, |s| s.1);
                p.size = Some(((aw + 20).max(1) as usize, h));
            }
            p.place();
        }
        self.time_guide();
    }

    /// The time guide as the original draws it (see docs/ui.md for the scrolling rules read from
    /// the exe; first measured on workdata/ui/open-calypsospacebase.png,
    /// 3.07 s, and open-earth.png, 10.04 s opened at 10 s): the guide line runs from 14 px into
    /// the guide to 34 px short of its right end; time maps at 100 px per second, or less when
    /// the animation would not fit (earth: 452 px for 10.04 s, 45 px/s); the recorded span is
    /// green from 0 to the duration with its 5 px end cap centred on the end; tick marks every
    /// 25 px from the line's left are white at alpha 127; the scrubber's left edge is 14 px left
    /// of the current time. (Earth's ticks sit 2 px further right; not explained yet.)
    /// REBORN_UI_FLAT leaves the guide as stored.
    fn time_guide(&mut self) {
        let (dur, t) = self.guide_time;
        let Some(p) = self.palettes.get_mut(2) else { return };
        let Some(tg) = p.ui.elements.iter().position(|e| e.name == "time guide").and_then(|i| p.placed.get(i).copied().flatten()) else { return };
        use reborn_core::ui::Rect;
        let r = |l: i32, t: i32, w: i32, h: i32| Rect { top: t, left: l, bottom: t + h, right: l + w };
        let (gl, gt, len) = (tg.left + 14, tg.top + 9, (tg.width() - 48).max(1));
        if reborn_core::envflag::flag("REBORN_GUIDE_FIT") {
            return self.time_guide_fit(dur, t, tg, gl, gt, len);
        }
        // Bryce 3D.exe keeps 0.01 s per pixel (float, +0x1d4, set at 0x44c5e2; only the zoom
        // handler 0x44fe70 changes it) and scrolls instead of fitting. 0x44e341: the visible span
        // is width * scale (+0x150); a current time past its end moves the start (+0x148) to
        // time - span, one before the start moves the start to it, never below 0. Read live on
        // statue (10 s, opened at 10 s): start 5.48, span 4.52, scale 0.0099999998.
        let spp = 0.01f32 as f64;
        let span = len as f64 * spp;
        let mut start = self.guide_start;
        if t > start + span {
            start = t - span;
        } else if t < start {
            start = t;
        }
        let start = start.max(0.0);
        self.guide_start = start;
        self.guide_scale = 100.0;
        let ftol = |v: f64| v as i32;
        // 0x451de0: recorded/working spans in pixels from the start, clamped to the line; the
        // right cap (left = right - ftol(5 * 0.5)) only when the duration's end is in view.
        let endpx = ftol((dur.max(0.0) as f64 - start) / spp);
        let right = endpx.clamp(0, len);
        let left = ftol((0.0 - start) / spp).clamp(0, len);
        // 0x4512e0: the scrubber's centre is ftol(time / scale + 16 - scroll), clamped to the
        // line (14..466 on the guide, read live) with the overflow added to the scroll (+0x1d8);
        // its left is the centre - 16.
        let (lo, hi) = (gl - tg.left, gl - tg.left + len);
        let mut c = ftol(t / spp + 16.0) - self.guide_scrub;
        if c > hi || c < lo {
            let lim = if c > hi { hi } else { lo };
            self.guide_scrub += c - lim;
            c = lim;
        }
        let Some(p) = self.palettes.get_mut(2) else { return };
        let o = &mut p.ui.overrides;
        o.insert("guide line".into(), r(gl, gt, len, 5));
        o.insert("guide recorded".into(), r(gl + left, gt + 1, right - left, 4));
        o.insert("guide working".into(), r(gl + left, gt + 1, right - left, 4));
        // Hidden by moving it off the palette (the overrides have no hide state).
        if endpx <= right - left {
            o.insert("guide working cap right".into(), r(gl + right - 2, gt, 5, 5));
        } else {
            o.insert("guide working cap right".into(), r(-100, -100, 0, 0));
        }
        o.insert("ticker mark".into(), r(gl, gt, len, 5));
        o.insert("scrubber".into(), r(tg.left + c - 16, tg.top + 7, 32, 13));
        // 0x451c00: tick spacing = tick seconds (0.25 in this mode, 0x515ac0) / scale; the first
        // tick at spacing - ftol(start / scale) mod spacing, then first + k * spacing (truncated).
        let step = 0.25 / spp;
        let istep = ftol(step).max(1);
        let first = istep - ftol(start / spp) % istep;
        let mut ticks = Image { w: len as usize, h: 5, px: vec![[0, 0, 0, 0]; len as usize * 5] };
        let mut pos = first as f64;
        while (pos as i32) < len {
            let c = pos as usize;
            for y in 0..5 {
                ticks.px[y * ticks.w + c] = [255, 255, 255, 127];
            }
            pos += step;
        }
        p.ui.images.insert("ticker mark".into(), std::sync::Arc::new(ticks));
        p.place();
    }

    /// REBORN_GUIDE_FIT: the earlier fitted guide (up to 100 px/s, the duration squeezed into
    /// the line, no scrolling).
    fn time_guide_fit(&mut self, dur: f32, t: f64, tg: reborn_core::ui::Rect, gl: i32, gt: i32, len: i32) {
        use reborn_core::ui::Rect;
        let r = |l: i32, t: i32, w: i32, h: i32| Rect { top: t, left: l, bottom: t + h, right: l + w };
        let s = if dur > 0.0 { (len as f32 / dur).min(100.0) } else { 100.0 };
        self.guide_scale = s;
        let Some(p) = self.palettes.get_mut(2) else { return };
        let x = |time: f32| gl + (time * s) as i32;
        let end = x(dur.max(0.0));
        let o = &mut p.ui.overrides;
        o.insert("guide line".into(), r(gl, gt, len, 5));
        o.insert("guide recorded".into(), r(gl, gt + 1, end - gl, 4));
        o.insert("guide working".into(), r(gl, gt + 1, end - gl, 4));
        o.insert("guide working cap right".into(), r(end - 2, gt, 5, 5));
        o.insert("ticker mark".into(), r(gl, gt, len, 5));
        o.insert("scrubber".into(), r(x(t as f32) - 14, tg.top + 7, 32, 13));
        let mut ticks = Image { w: len as usize, h: 5, px: vec![[0, 0, 0, 0]; len as usize * 5] };
        for c in (25..len as usize).step_by(25) {
            for y in 0..5 {
                ticks.px[y * ticks.w + c] = [255, 255, 255, 127];
            }
        }
        p.ui.images.insert("ticker mark".into(), std::sync::Arc::new(ticks));
        p.place();
    }

    /// Draw `s` in text element `elem` of palette `pi` in the element's font style at `size`
    /// px, inside `r` (palette coordinates): centred to a whole pixel when the txel flags have
    /// 0x80 (rounded; floor is 1 px left and an unrounded pen blurs, on st-hover-sphere.png), baseline
    /// ceil(0.75 size) below the rect's top. The baseline rule is fitted, not read: it puts
    /// the 12 px time readout 9 px down (open-calypsospacebase.png) and, with the rects from
    /// 0x4062F0, "Sphere" (12 px) and "Create" (22 px) on st-hover-sphere.png.
    fn draw_text(&self, px: &mut [[u8; 4]], pi: usize, elem: &str, s: &str, size: f32, r: reborn_core::ui::Rect) {
        self.draw_text_clip(px, pi, elem, s, size, r, i32::MAX)
    }

    /// As draw_text, with nothing drawn at or below the palette row `below`.
    fn draw_text_clip(&self, px: &mut [[u8; 4]], pi: usize, elem: &str, s: &str, size: f32, r: reborn_core::ui::Rect, below: i32) {
        let Some(p) = self.palettes.get(pi) else { return };
        let Some((_, style, flags)) = p.ui.texts.get(elem) else { return };
        let Some(st) = p.ui.styles.get(style) else { return };
        let Some(font) = self.fonts.get(&st.font) else { return };
        let w = font.width(s, size);
        let half = (r.width() as f32 - w) / 2.0;
        if reborn_core::envflag::flag("REBORN_TEXTDEBUG") {
            eprintln!("text {s:?} size {size} w {w} rect {} {} ink {:?} half {half}", r.left, r.width(), font.ink(s, size));
        }
        // REBORN_TEXT_CENTRE=ceil | floor | frac<offset> (unrounded): measuring alternatives.
        let half = match std::env::var("REBORN_TEXT_CENTRE").ok().as_deref() {
            Some("ceil") => half.ceil(),
            Some("floor") => half.floor(),
            Some(v) if v.starts_with("frac") => half + v[4..].parse::<f32>().unwrap_or(0.0),
            _ => half.round(),
        };
        // Axiom draws the string into its own image with the string's ink box at the image's
        // origin (gdb at 0x1008a1ff on real statue: pen = minus the ink box's left and top, e.g.
        // "32 polygons" (-0.369, 10.076) at 14 px), and that image lands on whole pixels: real's
        // ink left is rect left + floor((rect width - ink width) / 2) + 1/2 and its ink top rect
        // top + 1/2 in our pixel convention, fitted to the seven status lines of five scenes
        // (each within 0.1 px) where round-centring the advance width was up to 1 px out.
        // REBORN_TEXT_OLDPLACE: advance-width centring and the ceil(0.75 size) baseline.
        if flags & 0x80 != 0 && !reborn_core::envflag::flag("REBORN_TEXT_OLDPLACE") {
            let (il, it, ir, _) = font.ink_box(s, size);
            let left = (p.x + r.left) as f32 + ((r.width() as f32 - (ir - il)) / 2.0).floor() + 0.5;
            let top = (p.y + r.top) as f32 + 0.5;
            if reborn_core::envflag::flag("REBORN_TEXT_OLDRASTER") {
                font.draw(px, ws_w(), ws_h(), left - il, top - it, s, size, st.argb);
            } else {
                // Axiom's own scan conversion (pixel centres on whole numbers, so 1/2 less).
                font.draw_axiom(px, ws_w(), ws_h(), left - 0.5 - il, top - 0.5 - it, s, size, st.argb, [i32::MIN, i32::MIN, i32::MAX, if below == i32::MAX { i32::MAX } else { p.y + below }]);
            }
            return;
        }
        let x = if flags & 0x80 != 0 { (p.x + r.left) as f32 + half } else { (p.x + r.left) as f32 };
        // REBORN_TEXT_DY=<px>: measuring offset on the baseline.
        let base = (p.y + r.top) as f32 + (0.75 * size).ceil() + std::env::var("REBORN_TEXT_DY").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        font.draw(px, ws_w(), ws_h(), x, base, s, size, st.argb);
    }

    /// Draw `s` in Bryce's outline font `font` inside the screen rect [left, top, right, bottom]:
    /// centred with txel flag 0x80, right-aligned (2 px in) with 0x20, else from the left; baseline
    /// ceil(0.75 size) below the top (as draw_text). False when the font is not loaded.
    fn ftext(&self, px: &mut [[u8; 4]], r: [i32; 4], s: &str, font: &str, size: f32, argb: u32, flags: u32) -> bool {
        let Some(f) = self.fonts.get(font) else { return false };
        let w = f.width(s, size);
        // Axiom's scan conversion (OutlineFont::draw_axiom), the string's ink box placed at whole
        // pixels: its top on the rect's top, its left at the rect's left, centred in the rect, or
        // its right 3 px in. On the oldcanyon Materials Lab (real/labp/lab.png) this takes the
        // pixels more than 3 off from 3621 to 1753; value fields, tray name and mapping mode 0.1-0.5
        // mean error from 4-16. Which txel flags centre is inferred from those captures: 0x80 with
        // 0x10 or 0x40 ("refraction text" 0xb4 centred, "slider text" 0xa3 right-aligned in the
        // value boxes). REBORN_TEXT_OLDRASTER: the generic rasterizer and pen below;
        // REBORN_TEXT_CENTRE80: 0x80 alone centres.
        // Flag 0x8000_0000 (ours, not a txel bit): text that real does not draw through Axiom,
        // the dialogs' edit fields: on Animation Setup only "Current" reaches COutlineFont::Draw
        // (real/asetpen, breakpoint at Axiom 0x1008a1ff); their values do not. Those keep the
        // generic rasterizer and pen below.
        if !reborn_core::envflag::flag("REBORN_TEXT_OLDRASTER") && flags & 0x8000_0000 == 0 {
            let (il, it, ir, ib) = f.ink_box(s, size);
            let iw = ir - il;
            // Flag 0x4000_0000 (ours): the ink box centred in the rect's height, its height taken
            // up to a whole pixel (the dialogs' rows and titles, form.rs). Measured on
            // real/dset_duck/s1.png from the stems' first and last rows: the render-resolution
            // rows (rect 15 high, ink 8.78) have their ink's top 3.01 px below the rect's top,
            // the title (16 high, ink 11.8) 1.98: (15 - 9) / 2 and (16 - 12) / 2. draw_axiom's
            // baseline is half a pixel above the drawn one (the old rows: 10.55 given, 11.06
            // drawn), hence the 0.5.
            let top = if flags & 0x4000_0000 != 0 { r[1] as f32 + ((r[3] - r[1]) as f32 - (ib - it).ceil()) / 2.0 - 0.5 } else { r[1] as f32 };
            let centre = flags & 0x80 != 0 && (flags & 0x50 != 0 || flags & 0x20 == 0 || reborn_core::envflag::flag("REBORN_TEXT_CENTRE80"));
            let x0 = if centre {
                r[0] as f32 + ((r[2] - r[0]) as f32 - iw) / 2.0
            } else if flags & 0x20 != 0 {
                r[2] as f32 - 3.0 - iw
            } else {
                r[0] as f32
            }
            .floor();
            f.draw_axiom(px, ws_w(), ws_h(), x0 - il, top - it, s, size, argb, [i32::MIN, i32::MIN, i32::MAX, i32::MAX]);
            return true;
        }
        let x = if flags & 0x80 != 0 {
            r[0] as f32 + ((r[2] - r[0]) as f32 - w) / 2.0
        } else if flags & 0x20 != 0 {
            // 2 px in from the right edge: fitted on the Materials Lab tray name and mapping mode
            // (oldcanyon capture, mean error 15 -> 9).
            r[2] as f32 - 2.0 - w
        } else {
            r[0] as f32
        };
        f.draw(px, ws_w(), ws_h(), x.round(), r[1] as f32 + (0.75 * size).ceil(), s, size, argb);
        true
    }

    /// Lay out the help lines of the element under the cursor the way Bryce 3D.exe 0x4062F0
    /// does: each line is "<size><text>"; the size is atoi of the two digits, and anything
    /// over 23 becomes 22 (the exe also drops both to 9 when a value at [this+0x1C] is below
    /// 460; not modelled, that field is not identified). Rects are relative to the "smpte"
    /// readout (global 0x634F28): with two lines the bottom one spans smpte.top - size - 6 ..
    /// smpte.top - 4 and the top one ends 2 px into it and is its size + 1 tall; a lone top
    /// line sits at its own height above smpte.top - 4 (opts 0x500, then moved up by the
    /// readout's height + 4). Left and right stay the elements' own.
    fn help_lines(&self, lines: &[String]) -> Vec<(&'static str, String, f32, reborn_core::ui::Rect)> {
        let Some(p) = self.palettes.first() else { return Vec::new() };
        let find = |n: &str| p.ui.elements.iter().position(|e| e.name == n).map(|i| p.rect(i));
        let (Some(sm), Some(top), Some(bot)) = (find("smpte"), find("top multiplex text"), find("bottom multiplex text")) else { return Vec::new() };
        let parse = |l: &String| {
            let n: i32 = l.get(..2).and_then(|d| d.parse().ok()).unwrap_or(0);
            (if n > 23 { 22 } else { n }, l.get(2..).unwrap_or("").to_string())
        };
        let (t, mut b) = (lines.first().map(parse), lines.get(1).map(parse));
        // 0x4063c4 / 0x40646d: a line of two characters or fewer (just the size, "00") is
        // emptied, and an emptied bottom line (ebx = 0 at 0x4065a5) takes the lone-line path
        // at 0x4066c6. REBORN_HELP_OLDLONE: only a missing second line does, as before.
        let old = reborn_core::envflag::flag("REBORN_HELP_OLDLONE");
        if !old && lines.get(1).is_some_and(|l| l.len() <= 2) {
            b = None;
        }
        let mut out = Vec::new();
        match (t, b) {
            // The lone line's baseline does not move with its size: real has "Zoom Out" and
            // "Pan Tool" (12), "Sun Control" (21) and "Render" (22) on 808.3 to 809.1
            // (real/hov9 s2 s6 s11, real/hov8 s9, fitted in quarter pixels). The rect that
            // 0x4066c6 builds for it is not understood, so the baseline is fitted:
            // REBORN_HELP_LONE=<y above smpte.top>, default 7: summed mean error over
            // the four 36.3 -> 13.3 (8: 17.0; 8 less half a pixel: 13.0, no better for the blur).
            (Some((ts, tt)), None) if !old => {
                let up = std::env::var("REBORN_HELP_LONE").ok().and_then(|v| v.parse::<i32>().ok()).unwrap_or(7);
                // A line with a descender sits higher by the descender's depth: real's "Select
                // Options…" (12) has its ink on rows 797..808 where this rule alone gave 800..811,
                // row for row the same counts (real/sp1 s19); its ink box reaches 0.218 em = 2.6 px
                // under the baseline, the four above 0.3 px at most. So the ink box's foot, not the
                // baseline, is what stays put. REBORN_HELP_NODESC: the baseline, as before.
                let desc = if reborn_core::envflag::flag("REBORN_HELP_NODESC") {
                    0
                } else {
                    let font = p.ui.texts.get("top multiplex text").and_then(|(_, style, _)| p.ui.styles.get(style)).and_then(|st| self.fonts.get(&st.font));
                    font.map_or(0, |f| f.ink_box(&tt, ts as f32).3.round().max(0.0) as i32)
                };
                let t0 = sm.top - up - (0.75 * ts as f32).ceil() as i32 - desc;
                out.push(("top multiplex text", tt, ts as f32, reborn_core::ui::Rect { top: t0, bottom: t0 + ts + 1, ..top }));
            }
            (Some((ts, tt)), Some((bs, bt))) => {
                let br = reborn_core::ui::Rect { top: sm.top - bs - 6, bottom: sm.top - 4, ..bot };
                let tr = reborn_core::ui::Rect { bottom: br.top + 2, top: br.top + 2 - ts - 1, ..top };
                out.push(("top multiplex text", tt, ts as f32, tr));
                out.push(("bottom multiplex text", bt, bs as f32, br));
            }
            (Some((ts, tt)), None) => {
                let h = self.palettes[0].ui.elements.iter().find(|e| e.name == "top multiplex text").map_or(top.height(), |e| e.rect.height());
                out.push(("top multiplex text", tt, ts as f32, reborn_core::ui::Rect { top: sm.top - 4 - h, bottom: sm.top - 4, ..top }));
            }
            _ => {}
        }
        out
    }

    /// Show tab `t` (0 create, 1 edit, 2 sky&fog) in the top palette slot.
    fn switch_tab(&mut self, t: usize) {
        if self.palettes.len() < 2 {
            return;
        }
        // tabs[] holds the palettes not on screen; keep the three in a fixed order.
        let order = ["create palette", "edit palette root", "sky&fog palette"];
        let current = std::mem::replace(&mut self.palettes[1].ui, UiFile::empty());
        self.tabs.push(current);
        if let Some(i) = self.tabs.iter().position(|u| u.elements.first().is_some_and(|e| order.get(t).is_some_and(|n| e.name.starts_with(n.split(' ').next().unwrap_or(""))))) {
            self.palettes[1].ui = self.tabs.remove(i);
        } else if let Some(cur) = self.tabs.pop() {
            self.palettes[1].ui = cur;
        }
        self.palettes[1].place();
    }

    /// The element under a workspace point: one with states, a tab title, or any element that
    /// has help (real shows "Clouds / Frequency/Amplitude" and "Sun Control" over Sky & Fog
    /// controls that have no states; real/hov8). REBORN_HOVER_STATESONLY: without those.
    fn element_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        for (pi, p) in self.palettes.iter().enumerate().rev() {
            // Small buttons nested in a tool (align's) win over the tool itself.
            let mut order: Vec<(usize, &reborn_core::ui::Element)> = p.ui.elements.iter().enumerate().skip(1).collect();
            order.sort_by_key(|(_, e)| !(e.name.starts_with("align ") && e.name != "align options"));
            // The innermost element under the point wins: the time palette's "background blank"
            // (the scrubber's guide, 500 x 38, with states) comes before the transport buttons it
            // contains and took their clicks (live test: play did nothing, "clicked background
            // blank"). REBORN_HIT_FIRST: the first element in file order, as before.
            let first = reborn_core::envflag::flag("REBORN_HIT_FIRST");
            let mut best: Option<(i64, usize)> = None;
            // Of the elements under the point, the one drawn on top takes it: the highest
            // priority, then the last in the palette's order. Real Bryce 3D, the Create palette's
            // overlapping icons, told apart by the record the click makes (real/ns_*): (403, 290)
            // and (433, 290) make a cloud plane (priority 1) though they lie in the water and the
            // ground plane's rectangles too; (418, 297) the ground plane, not the water plane
            // before it; (633, 292) the brickoid, not the cube; (560, 287) the torus, not the
            // squashed sphere; (750, 290) the flat 2D face, not the picture before it; (725, 274)
            // and (730, 291) open the picture, not the 2D disks before it. Before, the smallest
            // rectangle won: the water plane, the ground plane and the standing disk at the
            // first, second and seventh of those. REBORN_HIT_SMALLEST: the smallest, as before.
            // What is on top is told by the priority an element has in its parent's child list
            // (the cloud plane 1 among the Create palette's 0s; the time palette's scrubber 1280
            // over its guides' 272 and 273), as the element tree draws them.
            let topmost = !reborn_core::envflag::flag("REBORN_HIT_SMALLEST");
            // Only siblings are compared this way; between an element and one inside another
            // (the view control and its perspective toggle), the smaller still wins.
            let cprio: std::collections::HashMap<&str, (&str, i32)> = p.ui.esets.iter().flat_map(|(par, v)| v.iter().map(move |c| (c.name.as_str(), (par.as_str(), c.priority)))).collect();
            let mut take = |ei: usize, r: &reborn_core::ui::Rect| -> bool {
                let area = (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
                let of = |k: usize| cprio.get(p.ui.elements[k].name.as_str()).copied().unwrap_or(("", 0));
                let better = match best {
                    None => true,
                    Some((a, bi)) => {
                        let ((pa, qa), (pb, qb)) = (of(ei), of(bi));
                        if topmost && pa == pb { (qa, ei) > (qb, bi) } else { area < a }
                    }
                };
                if better {
                    best = Some((area, ei));
                }
                first
            };
            // The time palette's containers that the Palette Toggle has put away, and what they
            // hold, take no pointer (see `flip_palette`).
            let away: std::collections::HashSet<&str> = p
                .ui
                .elements
                .iter()
                .filter(|c| c.kind & 1 == 0 && matches!(c.name.as_str(), "time controls" | "key controls" | "selection container" | "vcr container"))
                .flat_map(|c| p.ui.esets.get(&c.name).into_iter().flatten().map(|ch| ch.name.as_str()).chain(std::iter::once(c.name.as_str())))
                .collect();
            for (ei, e) in order {
                if away.contains(e.name.as_str()) {
                    continue;
                }
                // Placed by the element tree: the rectangle is already in palette coordinates.
                if p.placed.get(ei).copied().flatten().is_some() {
                    let helped = p.ui.help.contains_key(&e.name) && !reborn_core::envflag::flag("REBORN_HOVER_STATESONLY");
                    if (helped || (e.kind & 0xf != 0xe && (!e.states.is_empty() || e.name.ends_with(" text")))) && p.rect(ei).contains(x - p.x, y - p.y) {
                        if take(ei, &p.rect(ei)) {
                            break;
                        }
                    }
                    continue;
                }
                // Align's nine buttons are laid out relative to the align tool.
                let (ox, oy) = if e.name.starts_with("align ") && e.name != "align options" {
                    match p.ui.elements.iter().find(|a| a.name == "align") {
                        Some(a) => (a.rect.left, a.rect.top),
                        None => continue,
                    }
                } else {
                    (0, 0)
                };
                let helped = p.ui.help.contains_key(&e.name) && !reborn_core::envflag::flag("REBORN_HOVER_STATESONLY");
                if (helped || (e.kind & 0xf != 0xe && (!e.states.is_empty() || e.name.ends_with(" text")))) && e.rect.contains(x - p.x - ox, y - p.y - oy) {
                    // Align's buttons sort first and win outright.
                    if ox != 0 || oy != 0 {
                        best = Some((0, ei));
                        break;
                    }
                    if take(ei, &e.rect) {
                        break;
                    }
                }
            }
            if let Some((_, ei)) = best {
                return Some((pi, ei));
            }
        }
        None
    }

    /// Weight (of 256) of the highlight under the cursor, by the age of the hover.
    ///
    /// Measured on real Bryce with the cursor parked on the Create palette's sphere icon and the
    /// icon grabbed every 51 ms and every 256 ms (real/pul1, real/pul2; the weight is the least
    /// squares fit of real - idle on hilited - idle): 140 from the moment the cursor arrives, held
    /// for about 1.05 s, then one step of 20 every 51.3 ms (104 steps in 5.33 s), first down to 0
    /// (140, 120 .. 20, 0, 0), then bouncing between 0 and full: 20 .. 240, 256, 236 .. 16, 0,
    /// 20 .. — 26 steps, 1.33 s, a turn. REBORN_HOVER_STILL: stay at 140.
    fn hover_weight(&self) -> u32 {
        let ms = self.hover_ms.or(self.hover_since.map(|t| t.elapsed().as_secs_f32() * 1000.0)).unwrap_or(0.0);
        hover_weight_at(ms)
    }

    /// Whether the element under the cursor has a highlight that pulses (so needs redrawing).
    fn hover_pulses(&self) -> bool {
        self.hover.is_some_and(|(p, e)| {
            let e = &self.palettes[p].ui.elements[e];
            if self.part_since.is_some() && self.pressed_part.is_none() {
                return true;
            }
            !e.imel.is_some_and(|(o, _)| o == 0.0) && e.states.iter().filter(|n| n.ends_with(" normal")).count() <= 1 && e.states.iter().any(|s| s.ends_with("hilited") || s.ends_with("selected"))
        })
    }

    /// The part of a tool under workspace point (x, y), for tools made of parts.
    ///
    /// The alpha of the tool's resting image is a map of its parts: in "resize" it is 255 around
    /// the tool and 1..7 on the cube and its six handles, which are the indexes of the states
    /// "resize all normal", "resize x+ normal", "x-", "z+", "z-", "y+", "y-". Real, cursor parked
    /// on 80 points over the tool (real/grid_rs): the 29 points that change the picture show
    /// exactly the state the alpha under them names, at full weight, and the other 51 have 255.
    /// The alpha byte of an element's resting image under a workspace point (0 off the image).
    fn alpha_at(&self, pi: usize, ei: usize, x: i32, y: i32) -> u8 {
        let Some(p) = self.palettes.get(pi) else { return 0 };
        let Some(img) = p.ui.elements.get(ei).and_then(|e| e.rest.as_ref()).and_then(|n| p.ui.images.get(n)) else { return 0 };
        let r = p.rect(ei);
        let (lx, ly) = (x - p.x - r.left, y - p.y - r.top);
        if lx < 0 || ly < 0 || lx >= img.w as i32 || ly >= img.h as i32 {
            return 0;
        }
        img.px[ly as usize * img.w as usize + lx as usize][3]
    }

    fn part_at(&self, pi: usize, ei: usize, x: i32, y: i32) -> Option<usize> {
        let p = self.palettes.get(pi)?;
        let e = p.ui.elements.get(ei)?;
        let img = e.rest.as_ref().and_then(|n| p.ui.images.get(n))?;
        let r = p.rect(ei);
        let (lx, ly) = (x - p.x - r.left, y - p.y - r.top);
        if lx < 0 || ly < 0 || lx >= img.w as i32 || ly >= img.h as i32 {
            return None;
        }
        let a = img.px[ly as usize * img.w as usize + lx as usize][3] as usize;
        (a >= 1 && a < 255 && e.states.get(a).is_some_and(|n| n.ends_with(" normal"))).then_some(a)
    }

    /// What the help lines show once the cursor is off every element with help. Real, the
    /// cursor gliding 5 px at a time (real/hov11, real/hov12, 31 stops): leaving an element with
    /// help blanks both lines (Render to (300,700) on the control palette; Sun Control to
    /// (540,290) and on to (900,270), right of the Sky & Fog palette; (800,822) to (450,800)),
    /// and they stay blank until the cursor is over the view area, which brings the object
    /// counts back (Sphere to (600,330); (450,800) to (640,228) across it). Coming from the view
    /// area the counts stay over palette background ((370,760), (900,270), (1000,270),
    /// (699,797)). Called with the element last under the cursor still in `hover`.
    /// The 0x4062F0 branch for a message with no first line writes the empty string at
    /// 0x62f490 to both. A change of the counts shows them again (assumed: message 4 draws
    /// them). REBORN_HELP_NOBLANK: counts whenever no help shows, as before.
    fn help_track(&mut self, x: i32, y: i32) {
        let helped = |h: Option<(usize, usize)>| h.is_some_and(|(pi, ei)| self.palettes.get(pi).is_some_and(|p| p.ui.elements.get(ei).is_some_and(|e| p.ui.help.contains_key(&e.name))));
        let now = self.element_at(x, y);
        let l = lay();
        let (ax, ay) = (l.ox + 140, l.oy + 80);
        if helped(now) || (x >= ax && x < ax + l.aw as i32 && y >= ay && y < ay + l.ah as i32) {
            self.help_gone = None;
        } else if helped(self.hover) && !reborn_core::envflag::flag("REBORN_HELP_NOBLANK") {
            self.help_gone = Some(self.info.clone());
        }
    }

    /// The cursor is at (x, y): note it, and which parts of the display palette show their tools.
    ///
    /// Real (cursor jumped from point to point, real/hov4, hov5, hov7): the options show once the
    /// cursor is on the strip above its foot ((1029,600), (1029,710), (1029,440)), zoom and pan
    /// once it is on the foot or within 8 px of it ((1029,730), (1012,760), (1029,795) and
    /// (1045,760), where they stayed for 150 s). A part that shows stays while the cursor is on
    /// the other one ((1029,600) to (1029,762) and back: both show). Both go when the cursor is
    /// beside the palette: (1070,600), (1070,760), (1029,800). After a jump far away ((300,300),
    /// (1100,500), (1029,850)) real leaves them showing, which a mouse cannot do: it has to cross
    /// the band beside the palette, so here anywhere off the palette's 8 px surround hides both.
    fn point_at(&mut self, x: i32, y: i32) {
        self.pointer = Some((x, y));
        self.help_track(x, y);
        // The part of a tool under the cursor, and since when (its highlight pulses).
        let part = self.element_at(x, y).and_then(|(pi, ei)| self.part_at(pi, ei, x, y).map(|k| (pi, ei, k)));
        if part != self.part_since.map(|p| p.0) {
            self.part_since = part.map(|k| (k, std::time::Instant::now()));
        }
        for p in &self.palettes {
            let Some(k) = p.ui.elements.iter().position(|o| o.name == "display tools bottom") else { continue };
            let (all, foot) = (p.rect(0), p.rect(k));
            let (px, py) = (x - p.x, y - p.y);
            if px < all.left - 8 || px >= all.right + 8 || py < all.top - 8 || py >= all.bottom + 8 {
                self.tools = (false, false);
            } else if py >= foot.top {
                self.tools.1 = true;
            } else if px >= all.left && px < all.right && py >= all.top {
                self.tools.0 = true;
            }
        }
    }

    fn draw(&self) -> Vec<[u8; 4]> {
        // Backdrop, sampled on the original (workdata/ui/open-calypsospacebase.png): the screen
        // is black; the workspace is white under the control palette and under the view area,
        // flat grey (106) behind and beside the top palette and above the display palette, and
        // the view area is tiled with docwindow.dat's "paper" from its top-left corner.
        let l = lay();
        let (sw, sh) = (l.sw, l.sh);
        let mut px = vec![[0u8, 0, 0, 255]; sw * sh];
        let (aw, ah) = (l.aw as i32, l.ah as i32);
        let (wx, wy, ww, wh) = (l.ox, l.oy, aw + 160, ah + 118);
        const WHITE: [u8; 4] = [255, 255, 255, 255];
        const GREY: [u8; 4] = [106, 106, 106, 255];
        fill(&mut px, wx, wy, wx + 140, wy + wh, WHITE);
        fill(&mut px, wx + 140, wy + 80 + ah, wx + ww, wy + wh, WHITE);
        fill(&mut px, wx + 140, wy, wx + ww, wy + 80, GREY);
        fill(&mut px, wx + 140 + aw, wy + 80, wx + ww, wy + 80 + ah, GREY);
        let (ax, ay) = (wx + 140, wy + 80);
        match self.docwin.as_ref().and_then(|d| d.images.get("paper")) {
            Some(t) if t.w > 0 && t.h > 0 => {
                for y in 0..ah.min(sh as i32 - ay).max(0) {
                    for x in 0..aw.min(sw as i32 - ax).max(0) {
                        let c = t.px[(y as usize % t.h) * t.w + x as usize % t.w];
                        px[(ay + y) as usize * sw + (ax + x) as usize] = [c[0], c[1], c[2], 255];
                    }
                }
            }
            _ => fill(&mut px, ax, ay, ax + aw, ay + ah, [216, 216, 216, 255]),
        }
        if let Some(doc) = &self.doc {
            // Centred, rounding down-right (a 115-high render in a 460-high area starts at row
            // 173), inside a one-pixel mid-grey frame where it is smaller than the area.
            let (x, y) = (ax + (aw - doc.w as i32 + 1) / 2, ay + (ah - doc.h as i32 + 1) / 2);
            let (fx0, fy0, fx1, fy1) = ((x - 1).max(ax), (y - 1).max(ay), (x + doc.w as i32 + 1).min(ax + aw), (y + doc.h as i32 + 1).min(ay + ah));
            // Only the frame's edges: a wireframe document is transparent and the paper shows through.
            const MID: [u8; 4] = [128, 128, 128, 255];
            fill(&mut px, fx0, fy0, fx1, fy0 + 1, MID);
            fill(&mut px, fx0, fy1 - 1, fx1, fy1, MID);
            fill(&mut px, fx0, fy0, fx0 + 1, fy1, MID);
            fill(&mut px, fx1 - 1, fy0, fx1, fy1, MID);
            // The document is a window of its own: its paper is tiled from its own corner (real oldcanyon
            // wireframe: inside the frame the paper is the workspace's shifted by (8, -26), which puts the
            // tile origin on the document's top-left). REBORN_DOC_WSPAPER: continue the workspace tiling.
            if let (Some(t), None) = (self.docwin.as_ref().and_then(|d| d.images.get("paper")), std::env::var_os("REBORN_DOC_WSPAPER")) {
                if t.w > 0 && t.h > 0 && doc.px.iter().any(|c| c[3] < 255) {
                    for yy in 0..doc.h as i32 {
                        for xx in 0..doc.w as i32 {
                            let (sx, sy) = (x + xx, y + yy);
                            if sx < ax || sy < ay || sx >= ax + aw || sy >= ay + ah || sx as usize >= sw || sy as usize >= sh {
                                continue;
                            }
                            let c = t.px[(yy as usize % t.h) * t.w + xx as usize % t.w];
                            px[sy as usize * sw + sx as usize] = [c[0], c[1], c[2], 255];
                        }
                    }
                }
            }
            // An opaque document (a render, or the wireframe drawn on its paper) is copied: blending it
            // at alpha 255 gives d + (s - d) * 255 / 256 and took a level off the paper (real
            // oldcanyon's paper 222 showed as 221). REBORN_DOC_BLEND: blend as before.
            if doc.px.iter().all(|c| c[3] == 255) && !reborn_core::envflag::flag("REBORN_DOC_BLEND") {
                reborn_core::ui::blit_k(&mut px, sw, sh, doc, x, y, reborn_core::ui::OPAQUE, false);
            } else {
                blit(&mut px, sw, sh, doc, x, y);
            }
            for (name, cx, cy, fam) in &self.chiclets {
                if let Some(i) = self.docwin.as_ref().and_then(|d| d.images.get(&format!("{name} chiclet"))) {
                    // A chiclet's opaque pixels show the picture's own values: composing the five
                    // of a new ellipsoid in order over the view, the original's column (real/attr
                    // s1, 1,139 pixels) differs in 9 pixels this way and in 217 with the packed
                    // blend, which takes a level off wherever alpha is 255. REBORN_CHIC_BLEND: that.
                    if reborn_core::envflag::flag("REBORN_CHIC_BLEND") {
                        blit(&mut px, sw, sh, i, *cx, *cy);
                    } else {
                        reborn_core::ui::blit_exact255(&mut px, sw, sh, i, *cx, *cy);
                    }
                }
                if *name == "family" {
                    // The family colour fills the 8 x 8 swatch at (3, 3) (85 grey for the default
                    // family, (252, 239, 7) on a new radial light).
                    fill(&mut px, cx + 3, cy + 3, cx + 11, cy + 11, [fam[0], fam[1], fam[2], 255]);
                }
            }
            if let Some((x0, y0, x1, y1)) = self.marquee {
                let (x0, x1, y0, y1) = (x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1));
                // The rectangle inverts what is under it: real/marq s4 has 33 where the paper is
                // 222 and 45 where it is 210, one pixel wide on all four sides.
                let mut inv = |x: i32, y: i32| {
                    if x >= 0 && y >= 0 && (x as usize) < sw && (y as usize) < sh {
                        let c = &mut px[y as usize * sw + x as usize];
                        *c = [255 - c[0], 255 - c[1], 255 - c[2], c[3]];
                    }
                };
                for x in x0..=x1 {
                    inv(x, y0);
                    if y1 != y0 {
                        inv(x, y1);
                    }
                }
                for y in y0 + 1..y1 {
                    inv(x0, y);
                    if x1 != x0 {
                        inv(x1, y);
                    }
                }
            }
        }
        // The status (time readout) is drawn below with the palettes, in Bryce's font.
        for (pi, p) in self.palettes.iter().enumerate() {
            if reborn_core::envflag::flag("REBORN_BLEND_LEGACY") {
                let Some(base) = p.ui.compose() else { continue };
                blit(&mut px, ws_w(), ws_h(), &base, p.x, p.y);
            } else {
                let (w, h) = p.dims();
                p.ui.compose_onto_sized(&mut px, ws_w(), ws_h(), p.x, p.y, w, h);
            }
            // Value-driven state images (Sky & Fog thumbnails, the view control's current view),
            // drawn the way the element draws itself (copy or alpha blend, per its imel).
            {
                // The XZ cross goes down before the other two: its second picture carries the
                // neighbours' orange arrows in its upper corners, opaque, and real/views shows the
                // YZ and XY crosses' own grey lower arrows there in every orthographic view (in
                // the file's order XZ came last and painted them orange, 458 px a view).
                // REBORN_CAMCTL_STATE1: the file's order.
                let mut order: Vec<usize> = (0..p.ui.elements.len()).collect();
                if !reborn_core::envflag::flag("REBORN_CAMCTL_STATE1") {
                    order.sort_by_key(|&i| p.ui.elements[i].name != "camera XZ control");
                }
                let tree = p.placed.iter().any(|r| r.is_some());
                for ei in order {
                    let e = &p.ui.elements[ei];
                    // An element the tree does not place is not up (the Keyframe Indicator while
                    // the selection palette shows: real/sp1 s1 has no key there).
                    if tree && p.placed[ei].is_none() {
                        continue;
                    }
                    if let Some(&st) = self.states.get(&e.name) {
                        // An indicator without a state list (the time palette's "key") shows the image of
                        // its own name while set, and the palette's background otherwise.
                        // A lit memory dot shows "view dot full", the first dot's state image (the
                        // other dots have no state list).
                        let memdot = e.states.is_empty() && e.name.starts_with("view ") && e.name.ends_with(" dot");
                        let img = if memdot { (st > 0).then(|| p.ui.images.get("view dot full")).flatten() } else if e.states.is_empty() && e.name == "key" { (st > 0).then(|| p.ui.images.get(&e.name)).flatten() } else { p.ui.element_image(e, st) };
                        if let Some(img) = img {
                            let r = p.rect(ei);
                            reborn_core::ui::blit_k(&mut px, ws_w(), ws_h(), img, p.x + r.left, p.y + r.top, 256, e.blend().1);
                        }
                    }
                }
            }
            // Sky & Fog cloud graph (0x447EF0) and sun ball (0x4488D0), drawn by the exe into
            // their element rects.
            for (name, w, img) in &self.widgets {
                let Some(ei) = p.ui.elements.iter().position(|e| &e.name == name) else { continue };
                let r = p.rect(ei);
                for (k, c) in img.iter().enumerate() {
                    let (sx, sy) = (p.x + r.left + (k % w) as i32, p.y + r.top + (k / w) as i32);
                    if c[3] != 0 && sx >= 0 && sy >= 0 && (sx as usize) < ws_w() && (sy as usize) < ws_h() {
                        let d = &mut px[sy as usize * ws_w() + sx as usize];
                        d[0] = c[0];
                        d[1] = c[1];
                        d[2] = c[2];
                    }
                }
            }
            // Sky & Fog colour chips: each picker's rect filled opaque, split into equal parts
            // (the custom sky mode chip shows three colours, 16 px each, in the real Bryce).
            for (name, cols) in &self.chips {
                let Some(ei) = p.ui.elements.iter().position(|e| &e.name == name) else { continue };
                let r = p.rect(ei);
                let (w, n) = (r.width().max(0), cols.len().max(1) as i32);
                for (k, c) in cols.iter().enumerate() {
                    let (x0, x1) = (r.left + w * k as i32 / n, r.left + w * (k as i32 + 1) / n);
                    for y in r.top..r.bottom {
                        for x in x0..x1 {
                            let (sx, sy) = (p.x + x, p.y + y);
                            if sx >= 0 && sy >= 0 && (sx as usize) < ws_w() && (sy as usize) < ws_h() {
                                let d = &mut px[sy as usize * ws_w() + sx as usize];
                                d[0] = c[0];
                                d[1] = c[1];
                                d[2] = c[2];
                            }
                        }
                    }
                }
            }
            // The time readout: txel "smpte" in its font style (helvetica bold, 12 px, grey 103),
            // pen 0.875 px left of the element and baseline 9 px below its top, both fitted to
            // the capture (workdata/ui/open-calypsospacebase.png; examples/fontprobe.rs).
            if pi == 0 {
                let smpte = p.ui.elements.iter().position(|e| e.name == "smpte");
                let style = p.ui.texts.get("smpte").and_then(|t| p.ui.styles.get(&t.1));
                // Help for the element under the cursor in the multiplex lines above the readout
                // (st-hover-sphere.png: "Create" over "Sphere", both centred).
                let help = self.hover.filter(|_| !self.help_under).and_then(|(hp, he)| self.palettes[hp].ui.help.get(&self.palettes[hp].ui.elements[he].name).cloned());
                // The counts (message 4, 0x42ae09) land 1 px right of where hover help would put
                // the same text: fitted on all four lines of the oldcanyon and earth captures
                // (mean error 11-30 -> 6-11); REBORN_INFO_NOSHIFT drops it.
                // The link / target drag status sits there too (real/link1: best alignment with the shift).
                // Hover help takes the same pixel: over ten left-palette and display-palette
                // helps the two lines' mean error falls from 249 to 132 in sum (real/hov2; an
                // unrounded pen 1 px right scores the same 131, half a pixel either way worse),
                // and the Create palette's object names from 9 to 3-7 (real/hov1) while its
                // "Create" title ties (4.6 / 4.8). REBORN_HELP_NOSHIFT: help unshifted, as before.
                let shift = if reborn_core::envflag::flag("REBORN_INFO_NOSHIFT") || (help.is_some() && reborn_core::envflag::flag("REBORN_HELP_NOSHIFT")) { 0 } else { 1 };
                let blank = help.is_none() && self.help_gone.as_ref() == Some(&self.info);
                let none = Vec::new();
                // The top line stops where the bottom line's rect begins: real's "5 objects" and
                // "2 objects" lack the lowest row of the j's tail (y 796, the bottom rect's top;
                // real/marq s2, s5 and every wireframe capture of duck, 3 pixels each).
                // REBORN_INFO_NOCLIP: the whole glyph, as before.
                let lines = self.help_lines(if blank { &none } else { help.as_ref().unwrap_or(&self.info) });
                let cut = if lines.len() == 2 && !reborn_core::envflag::flag("REBORN_INFO_NOCLIP") { lines[1].3.top } else { i32::MAX };
                for (k, (elem, txt, size, r)) in lines.into_iter().enumerate() {
                    self.draw_text_clip(&mut px, 0, elem, &txt, size, reborn_core::ui::Rect { left: r.left + shift, right: r.right + shift, ..r }, if k == 0 { cut } else { i32::MAX });
                }
                match (smpte, style, style.and_then(|st| self.fonts.get(&st.font))) {
                    (Some(ei), Some(st), Some(font)) if !reborn_core::envflag::flag("REBORN_UI_FLAT") => {
                        let r = p.rect(ei);
                        for (k, line) in self.status.iter().enumerate() {
                            // Axiom's scan conversion with the string's ink box at whole pixel
                            // (left - 1, top): where the fitted pen (0.875 px left, baseline 9 down)
                            // put it to within 0.06 px. REBORN_TEXT_OLDRASTER: the fitted pen.
                            if !reborn_core::envflag::flag("REBORN_TEXT_OLDRASTER") {
                                let (il, it, _, _) = font.ink_box(line, st.size);
                                let (ox, oy) = ((p.x + r.left - 1) as f32, (p.y + r.top) as f32 + k as f32 * st.size);
                                font.draw_axiom(&mut px, ws_w(), ws_h(), ox - il, oy - it, line, st.size, st.argb, [i32::MIN, i32::MIN, i32::MAX, i32::MAX]);
                                continue;
                            }
                            let base = (p.y + r.top + 9) as f32 + k as f32 * st.size;
                            font.draw(&mut px, ws_w(), ws_h(), (p.x + r.left) as f32 - 0.875, base, line, st.size, st.argb);
                        }
                    }
                    _ => {
                        let (l, wh) = (lay(), lay().ah as i32 + 118);
                        for (k, line) in self.status.iter().enumerate() {
                            let x = l.ox + 70 - line.len() as i32 * 7 / 2;
                            text(&mut px, x, l.oy + wh - 34 + k as i32 * 11, line, [40, 40, 40, 255]);
                        }
                    }
                }
            }
            // Solo Selection on: its button is the picture of its own name, whole (the red
            // ball of real/sp8 s2 is that picture to the level, where the palette's background
            // has the green one).
            if pi == 2 && self.options_on.contains("solo mode") {
                let up = p.ui.elements.iter().any(|e| e.name == "vcr container" && e.kind & 1 != 0);
                if let (true, Some(ei), Some(img)) = (up, p.ui.elements.iter().position(|e| e.name == "solo mode"), p.ui.images.get("solo mode")) {
                    let r = p.rect(ei);
                    reborn_core::ui::blit_k(&mut px, ws_w(), ws_h(), img, p.x + r.left, p.y + r.top, 256, true);
                }
            }
            // Nano preview inside the control palette.
            if pi == 0 {
                if let (Some(n), Some(ei)) = (&self.nano, p.ui.elements.iter().position(|e| e.name == "nano preview")) {
                    let r = p.rect(ei);
                    blit(&mut px, ws_w(), ws_h(), n, p.x + r.left, p.y + r.top);
                }
            }
            // The display palette is a bare strip until the cursor comes to it: its tools are
            // elements of opacity 0. Real then shows them in two parts (real/hov4, hov5, hov7,
            // pul4, pul5; `Workspace::point_at` has the rule for when):
            // - the options above: the image "tools background" over the strip, and each hidden
            //   element's own image on it;
            // - zoom in, zoom out and pan at the foot ("display top", 20 x 66): the image
            //   "display tools bottom", the same rectangle with the three drawn bright, and the
            //   one under the cursor in its first ("prelite") state over it, clipped to the
            //   palette, whose left edge is one column right of the icons'. Steady, no pulse.
            // REBORN_HOVER_NOREVEAL: nothing, as before.
            if let (Some(k), None) = (p.ui.elements.iter().position(|o| o.name == "display tools bottom"), std::env::var_os("REBORN_HOVER_NOREVEAL")) {
                let hidden = |e: &reborn_core::ui::Element| e.imel.is_some_and(|(o, _)| o == 0.0);
                let r = p.rect(k);
                let clip = p.rect(0);
                // Blit clipped to the palette's own rectangle.
                let put = |px: &mut Vec<[u8; 4]>, img: &reborn_core::picture::Image, x: i32, y: i32, blend: bool| {
                    let keep: Vec<(usize, [u8; 4])> = (y..y + img.h as i32)
                        .flat_map(|yy| (x..x + img.w as i32).map(move |xx| (xx, yy)))
                        .filter(|&(xx, yy)| !clip.contains(xx, yy))
                        .filter_map(|(xx, yy)| {
                            let (xx, yy) = (p.x + xx, p.y + yy);
                            (xx >= 0 && yy >= 0 && xx < ws_w() as i32 && yy < ws_h() as i32).then(|| yy as usize * ws_w() as usize + xx as usize)
                        })
                        .map(|i| (i, px[i]))
                        .collect();
                    if blend {
                        reborn_core::ui::blit_k(px, ws_w(), ws_h(), img, p.x + x, p.y + y, 256, true);
                    } else {
                        blit(px, ws_w(), ws_h(), img, p.x + x, p.y + y);
                    }
                    for (i, c) in keep {
                        px[i] = c;
                    }
                };
                if self.tools.0 {
                    if let Some(img) = p.ui.images.get("tools background") {
                        put(&mut px, img, clip.left, clip.top, false);
                    }
                    if let (false, Some(img)) = (self.tools.1, p.ui.images.get("display top")) {
                        put(&mut px, img, r.left, r.top, false);
                    }
                    // An option's own image is its "on" look, drawn only while it is on: in the
                    // duck scene real has "plop render mode" and "hide underground shadows" on
                    // (their images to 0.43 levels) and the other seven as the background has
                    // them (0.0; real/hov7 s2). REBORN_TOOLS_ALLON draws every one.
                    for (ei, o) in p.ui.elements.iter().enumerate().filter(|(ei, o)| hidden(o) && o.states.is_empty() && p.rect(*ei).top < r.top) {
                        let on = self.options_on.contains(&o.name) || reborn_core::envflag::flag("REBORN_TOOLS_ALLON");
                        let er = p.rect(ei);
                        if let (true, Some(img)) = (on, p.ui.images.get(&o.name)) {
                            put(&mut px, img, er.left, er.top, true);
                        } else if let (true, Some(img)) = (self.hover == Some((pi, ei)), p.ui.images.get(&o.name)) {
                            // Under the cursor an option that is off shows its image at half
                            // weight: depth cue's face goes from 162 to 174, the image has 186
                            // (real/hov7 s1 against s2).
                            reborn_core::ui::blit_k(&mut px, ws_w(), ws_h(), img, p.x + er.left, p.y + er.top, 128, true);
                        }
                    }
                }
                if self.tools.1 {
                    if let Some(img) = p.ui.images.get("display tools bottom") {
                        put(&mut px, img, r.left, r.top, false);
                    }
                    let on = self.hover.filter(|&(hp, he)| hp == pi && hidden(&p.ui.elements[he]) && p.rect(he).top >= r.top).map(|(_, he)| he);
                    if let Some((he, img)) = on.and_then(|he| Some((he, p.ui.element_image(&p.ui.elements[he], 0)?))) {
                        let er = p.rect(he);
                        put(&mut px, img, er.left, er.top, true);
                    }
                }
            }
            if let Some((hp, he)) = self.hover {
                if hp == pi {
                    let e = &p.ui.elements[he];
                    // Hilited state image when the element has one.
                    let hil = e.states.iter().position(|s| s.ends_with("hilited")).or_else(|| e.states.iter().position(|s| s.ends_with("selected")));
                    if reborn_core::envflag::flag("REBORN_HOVERDEBUG") {
                        eprintln!("hover {} states {:?} rest {:?} image {:?} imel {:?}", e.name, e.states, e.rest, e.image, e.imel);
                        for o in &p.ui.elements {
                            eprintln!("  elem {:?} kind {:x} states {:?} rest {:?} image {:?} imel {:?} layer {:?}", o.name, o.kind, o.states, o.rest, o.image, o.imel, o.layer);
                        }
                        for (i, (n, img)) in p.ui.images.iter().enumerate() {
                            {
                                eprintln!("  image {i} {n} {}x{}", img.w, img.h);
                                if let Some(dir) = std::env::var_os("REBORN_HOVERDUMP") {
                                    let mut ppm = format!("P6 {} {} 255
", img.w * 2, img.h).into_bytes();
                                    for y in 0..img.h as usize {
                                        for half in 0..2 {
                                            for x in 0..img.w as usize {
                                                let c = img.px[y * img.w as usize + x];
                                                ppm.extend_from_slice(&if half == 0 { [c[0], c[1], c[2]] } else { [c[3], c[3], c[3]] });
                                            }
                                        }
                                    }
                                    let _ = std::fs::write(std::path::Path::new(&dir).join(format!("{}.ppm", n.replace(' ', "_"))), ppm);
                                }
                            }
                        }
                    }
                    // A tab title under the cursor is its own image at half weight over the faint
                    // title of the background: "Edit" in the Create palette then matches real to
                    // 0.07 levels on average, 1 at most (full weight 28 / 82; real/hov1). It does
                    // not pulse as the icons do (real/pul3: one picture for 2.6 s).
                    // REBORN_HOVER_TEXT=<weight of 256>; REBORN_HOVER_FULL: no change, as before.
                    if let (true, Some(img), None) = (e.states.is_empty() && e.name.ends_with(" text"), p.ui.element_image(e, 0), std::env::var_os("REBORN_HOVER_FULL")) {
                        let r = p.rect(he);
                        let k: u32 = std::env::var("REBORN_HOVER_TEXT").ok().and_then(|v| v.parse().ok()).unwrap_or(128);
                        reborn_core::ui::blit_k(&mut px, ws_w(), ws_h(), img, p.x + r.left, p.y + r.top, k, true);
                    }
                    // The selection palette's icons and arrows are elements of opacity 0 with a
                    // picture of their own name; under the cursor that picture lies over the
                    // background at half weight, steady. Real duck, the pointer on each in turn
                    // (real/sp1 s2..s24): least-squares weight 125..128 of 256 for all 20, mean
                    // residual 0.05..0.46 levels. The Palette Toggle shows "page flip prelite"
                    // whole (s25: weight 256, residual 0). REBORN_SELPAL_NOHOVER: neither.
                    if pi == 2 && !reborn_core::envflag::flag("REBORN_SELPAL_NOHOVER") {
                        let r = p.rect(he);
                        if e.states.is_empty() && (e.name.starts_with("sel ") || e.name == "solo mode") && e.imel.is_some_and(|(o, _)| o == 0.0) {
                            if let Some(img) = p.ui.images.get(&e.name) {
                                reborn_core::ui::blit_k(&mut px, ws_w(), ws_h(), img, p.x + r.left, p.y + r.top, 128, true);
                            }
                        } else if e.name == "page flip" {
                            if let Some(img) = p.ui.images.get("page flip prelite") {
                                reborn_core::ui::blit_k(&mut px, ws_w(), ws_h(), img, p.x + r.left, p.y + r.top, 256, true);
                            }
                        }
                    }
                    // A tool made of parts shows the part under the cursor in its "normal" state,
                    // pulsing (`part_weight_at`; REBORN_PART_STILL: whole and steady, as before),
                    // and the part the mouse is down on in its "selected" one, whole
                    // (`part_at`). REBORN_EDIT_WHOLE: the tool as one piece, as before.
                    let parts = e.states.iter().filter(|n| n.ends_with(" normal")).count();
                    let part = match self.pressed_part {
                        Some((pp, pe, k)) if (pp, pe) == (pi, he) => Some(k + e.states.iter().position(|n| n.ends_with(" selected")).unwrap_or(0) - 1),
                        Some(_) => None,
                        None => self.pointer.and_then(|(x, y)| self.part_at(pi, he, x, y)),
                    };
                    // With Alt held a handle shows the state of its axis both ways. Real, each of
                    // Resize's seven parts grabbed 0.45 s after the cursor arrives and again with
                    // the mouse down (real/alt2, least-squares weight 1.00, residual 0.10 on all
                    // 14): X+ and X- show "resize x normal" and pressed "resize x selected", so
                    // Y and Z, and the cube stays "all". REBORN_NOALTLOOK: the handle's own state.
                    let part = part.map(|k| {
                        let both = e.states.get(k).map(|n| n.replace(['+', '-'], ""));
                        match both.and_then(|b| e.states.iter().position(|n| *n == b)) {
                            Some(i) if self.alt && !reborn_core::envflag::flag("REBORN_NOALTLOOK") => i,
                            _ => k,
                        }
                    });
                    let whole = reborn_core::envflag::flag("REBORN_EDIT_WHOLE");
                    let hil = if parts > 1 && !whole { None } else { hil };
                    if let (true, false, Some(img)) = (parts > 1, whole, part.and_then(|k| p.ui.images.get(e.states.get(k)?))) {
                        let r = p.rect(he);
                        let ms = self.hover_ms.or(self.part_since.map(|t| t.1.elapsed().as_secs_f32() * 1000.0)).unwrap_or(0.0);
                        let k = if self.pressed_part.is_some() || reborn_core::envflag::flag("REBORN_PART_STILL") { 256 } else { part_weight_at(ms) };
                        reborn_core::ui::blit_k(&mut px, ws_w(), ws_h(), img, p.x + r.left, p.y + r.top, k, false);
                        // The tool's options triangle lies over it and stays as it is.
                        let opt = format!("{} options", e.name);
                        if let Some((k, o)) = p.ui.elements.iter().enumerate().find(|(_, o)| o.name == opt) {
                            if let Some(img) = p.ui.element_image(o, 0) {
                                let r = p.rect(k);
                                reborn_core::ui::blit_k(&mut px, ws_w(), ws_h(), img, p.x + r.left, p.y + r.top, o.blend().0, o.blend().1);
                            }
                        }
                    }
                    // With the mouse down on it an element is its "selected" image, whole: the
                    // sphere icon and the YZ camera control in real/prs1 (s3, s1).
                    // REBORN_NOPRESSLOOK: the hover look stays, as before.
                    let sel = e.states.iter().position(|s| s.ends_with("selected"));
                    let down = self.pressed == Some((pi, he)) && parts <= 1 && !reborn_core::envflag::flag("REBORN_NOPRESSLOOK");
                    if let (true, Some(img)) = (down, sel.and_then(|i| p.ui.element_image(e, i))) {
                        let r = p.rect(he);
                        reborn_core::ui::blit_k(&mut px, ws_w(), ws_h(), img, p.x + r.left, p.y + r.top, 256, e.blend().1);
                    }
                    let hil = if down && sel.is_some() { None } else { hil };
                    // (Elements of opacity 0 are the display tools, drawn above.)
                    if let Some(img) = hil.filter(|_| !e.imel.is_some_and(|(o, _)| o == 0.0)).and_then(|i| p.ui.element_image(e, i)) {
                        let r = p.rect(he);
                        // Under the cursor the hilited image pulses over the resting one (see
                        // `hover_weight`). REBORN_HOVER_K=<weight of 256>: a fixed weight;
                        // REBORN_HOVER_FULL: the whole image, as before.
                        if reborn_core::envflag::flag("REBORN_HOVER_FULL") {
                            blit(&mut px, ws_w(), ws_h(), img, p.x + r.left, p.y + r.top);
                        } else {
                            let k: u32 = std::env::var("REBORN_HOVER_K").ok().and_then(|v| v.parse().ok()).unwrap_or(self.hover_weight());
                            reborn_core::ui::blit_k(&mut px, ws_w(), ws_h(), img, p.x + r.left, p.y + r.top, k, e.blend().1);
                        }
                    }
                }
            }
        }
        // Menu bar (Bryce shows it when the cursor reaches the top edge).
        if self.menubar || self.open_menu.is_some() {
            fill(&mut px, 0, 0, ws_w() as i32, 14, [235, 235, 235, 255]);
            for (i, ((x0, _), m)) in menu_titles(&self.menus).iter().zip(&self.menus).enumerate() {
                let open = self.open_menu == Some(i);
                if open {
                    fill(&mut px, *x0, 0, x0 + m.title.len() as i32 * 7 + 14, 14, [40, 40, 40, 255]);
                }
                text(&mut px, x0 + 7, 3, &m.title, if open { [255, 255, 255, 255] } else { [0, 0, 0, 255] });
            }
            if let Some(i) = self.open_menu {
                let (x0, _) = menu_titles(&self.menus)[i];
                let m = &self.menus[i];
                let w = m.items.iter().map(|it| it.name.len()).max().unwrap_or(4) as i32 * 7 + 40;
                let h = m.items.len() as i32 * 14 + 4;
                fill(&mut px, x0, 14, x0 + w, 14 + h, [245, 245, 245, 255]);
                for (k, it) in m.items.iter().enumerate() {
                    let y = 16 + k as i32 * 14;
                    if it.command == "sepr" {
                        fill(&mut px, x0 + 4, y + 6, x0 + w - 4, y + 7, [160, 160, 160, 255]);
                        continue;
                    }
                    let hot = self.menu_hover == Some(k);
                    if hot {
                        fill(&mut px, x0, y, x0 + w, y + 14, [40, 40, 40, 255]);
                    }
                    let c = if hot { [255, 255, 255, 255] } else { [0, 0, 0, 255] };
                    text(&mut px, x0 + 8, y + 3, &it.name, c);
                    let sc = it.shortcut_text();
                    if !sc.is_empty() {
                        text(&mut px, x0 + w - 4 - sc.len() as i32 * 7, y + 3, &sc, c);
                    }
                }
            }
        }
        px
    }

    /// Menu item under (x, y) in the open menu.
    fn menu_item_at(&self, x: i32, y: i32) -> Option<usize> {
        let i = self.open_menu?;
        let (x0, _) = menu_titles(&self.menus)[i];
        let m = &self.menus[i];
        let w = m.items.iter().map(|it| it.name.len()).max().unwrap_or(4) as i32 * 7 + 40;
        if x < x0 || x >= x0 + w || y < 16 {
            return None;
        }
        let k = ((y - 16) / 14) as usize;
        (k < m.items.len() && m.items[k].command != "sepr").then_some(k)
    }
}

struct App {
    ws: Workspace,
    scene_data: Option<reborn_core::scene::Scene>,
    /// Original file bytes and per-object file locations, for saving edits back.
    source: Option<(Vec<u8>, Vec<Option<reborn_core::br3::SaveInfo>>)>,
    rendered: bool,
    selected: Option<usize>,
    /// View control: 0 camera, then top, bottom, front, back, left, right (orthographic), director.
    view: usize,
    /// The document camera, kept while an orthographic view is shown.
    doc_camera: Option<reborn_core::scene::Camera>,
    /// Element being dragged (palette, element) and the last workspace cursor position.
    drag: Option<((usize, usize), (i32, i32))>,
    scene: Option<String>,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    cursor: (f64, f64),
    /// Materials Lab, when open (modal, centred on the workspace).
    matlab: Option<matlab::MatLab>,
    /// Further selected objects besides `selected` (shift-click, groups, Select All).
    also: Vec<usize>,
    /// Group id per scene object (0 = not grouped); members select and move together.
    groups: Vec<u32>,
    /// Outermost file group per scene object (0 = none): a click on a member selects them all, as
    /// real Bryce does (arrangingobjectscompleted: a click on the umbrella selects its group).
    /// REBORN_NOFILEGROUPS: members pick on their own.
    file_groups: Vec<u32>,
    /// Group number of each group bounding box (Scene::wire_only's last group_boxes entries).
    box_groups: Vec<u32>,
    /// Per object and per group box: the file's groups around it, outermost first
    /// (br3::Import::object_chains / box_chains); ungrouping removes the first.
    file_chains: Vec<Vec<u32>>,
    box_chains: Vec<Vec<u32>>,
    /// File groups ungrouped since loading (runtime pointers), taken out of the file on save.
    ungrouped: Vec<u32>,
    /// Motion paths of the file's animated objects, sampled once per object (see motion_path);
    /// cleared on load and on every edit.
    motion_cache: std::cell::RefCell<std::collections::HashMap<usize, Option<(Vec<Vec3>, Vec<Vec3>)>>>,
    /// The file's group names by runtime pointer (br3::Import::group_names).
    group_names: std::collections::HashMap<u32, String>,
    /// A preset library under its Add Preset / Delete dialog (the open form is the dialog).
    form_under: Option<(String, form::Form)>,
    /// Objects merged in from a file (a preset or Merge Scene): drawn at the file resolution.
    merged: Vec<bool>,
    /// Animation: current time (s), duration, frames per second, and playback start (wall clock, time).
    time: f64,
    anim: [f32; 2],
    /// The open popup's ticked items.
    popup_ticks: Vec<usize>,
    /// The open popup's submenu: the row it hangs from and its items (see `popup_track`).
    popup_sub: Option<(usize, Vec<String>)>,
    /// A plane icon of the Create palette being held: its name, when it was pressed and where
    /// (see `plane_menu`).
    plane_hold: Option<(String, std::time::Instant, i32, i32)>,
    /// The plane icon whose menu is open: it stays drawn pressed until the menu closes, also
    /// once the button is let go (real/sl_hold s1, sl_wat s4).
    plane_menu_icon: Option<(usize, usize)>,
    /// Objects made from the Create palette, as they were made (see `Made`).
    made: Vec<Made>,
    /// States the palette option menus tick (real captures, docs/ui.md "Popup menus").
    opts: Opts,
    /// Animation Setup while open: current time, working range low and high, and which of them
    /// the "Current" menu shows in the fields.
    aset_vals: [f64; 3],
    aset_mode: usize,
    /// The working range (low, high) set in Animation Setup; None = the whole animation.
    work_range: Option<(f64, f64)>,
    /// The scene was read again at another time since the file was opened (`import_here`).
    timed: bool,
    /// Document Setup was accepted: the original then writes the antialiasing bit anew.
    aa_set: bool,
    /// Environmental Attributes values while the dialog is open (kept across its tabs).
    skyedit: Option<skyedit::SkyEdit>,
    skylib: Option<skylib::SkyLib>,
    objlib: Option<objlib::ObjLib>,
    /// Animation Setup's Play mode: 0 once, 1 repeat, 2 pendulum (kept with the document).
    playing: Option<(std::time::Instant, f64)>,
    play_mode: usize,
    /// Edit menu clipboards: objects, a material, a placement.
    clip: Vec<reborn_core::scene::Object>,
    clip_lights: Vec<reborn_core::scene::Light>,
    clip_mat: Option<reborn_core::material::Material>,
    clip_xform: Option<(reborn_core::glam::Mat3, reborn_core::glam::Vec3)>,
    /// Duplicates and the placement of the object they were made from (for Replicate).
    dup_src: std::collections::HashMap<usize, (reborn_core::glam::Mat3, reborn_core::glam::Vec3)>,
    /// Objects drawn as boxes in the wireframe (Show Object As Box / Lattice).
    as_box: Vec<usize>,
    /// Print size (Page Setup) and the overlay shown in the document (help / about).
    print_size: (usize, usize),
    overlay: Option<String>,
    /// Motion paths made with Objects ▸ Create Path, keyed by object index (world positions).
    paths: std::collections::HashMap<usize, Vec<Vec3>>,
    /// Flyaround: (start, current angle) while the view circles the scene.
    flyaround: Option<(std::time::Instant, f32)>,
    /// Options popup from a palette's triangle menu: (owner element, items, x, y).
    popup: Option<(String, Vec<String>, i32, i32)>,
    /// Control palette view memory dot and Sky & Fog memory dots.
    saved_view: Option<reborn_core::scene::Camera>,
    saved_skies: [Option<reborn_core::sky::Sky>; 6],
    /// Nano preview: textures shown, sky only.
    nano_textures: bool,
    nano_sky_only: bool,
    /// Display palette depth cueing (far wireframe lines fade).
    depth_cue: bool,
    /// The camera's name (camera dialog), shown in the status read-out.
    camera_name: String,
    /// Camera dialog mode: 0 trackball, 1 centre to selection, 2 tripod, 3 free.
    cam_mode: usize,
    /// The scene's camera tracks an object (Import::camera_tracks).
    camera_tracks: bool,
    /// The perspective view shown is Director's View (the file's "director" camera), and the
    /// camera of the other perspective view, swapped in by View ▸ Director's View / Camera View.
    director: bool,
    /// The file's camera object is hidden (`Import::camera_hidden`): no view draws it.
    camera_hidden: bool,
    /// The loaded camera's family number (see br3 `Import::camera_family`).
    camera_family: Option<u32>,
    /// The file's motion paths (`Import::path_lines`), drawn as ribbons in every wireframe view.
    path_lines: Vec<reborn_core::wire::PathLine>,
    /// The selected path (an index into `path_lines`), selected alone like a light.
    sel_path: Option<usize>,
    /// How many of `path_lines` came with the opened file; the rest were merged in since and
    /// add to the status counts.
    path_base: usize,
    /// Paths merged from preset files: (index in `path_lines`, preset file, its block range),
    /// written into the file on Save.
    merged_paths: Vec<(usize, std::path::PathBuf, (u32, u32))>,
    other_cam: Option<reborn_core::scene::Camera>,
    /// The full-window render (see start_hires): width, height and 0RGB pixels at the window's own
    /// resolution, once its background job has delivered it.
    hires: Option<(usize, usize, Vec<u32>)>,
    /// The running job's result channel: (generation, width, height, RGB bytes).
    hires_rx: Option<std::sync::mpsc::Receiver<(u64, usize, usize, Vec<u8>)>>,
    hires_gen: u64,
    hires_want: (usize, usize),
    /// When to start the job asked for (a moment after the last request, so a window still
    /// settling its size at launch does not start one per size: two ran side by side, a minute each).
    hires_due: Option<std::time::Instant>,
    /// The alpha byte of the camera control's image where the drag in progress was pressed.
    cam_zone: u8,
    /// A selection rectangle dragged from empty space in the wireframe: its start and whether
    /// the cursor has moved (marquee_move, marquee_drop).
    marquee: Option<((i32, i32), bool)>,
    /// Shift was down when the rectangle began: it toggles what it covers.
    marquee_xor: bool,
    /// The depth of the surface point an object drag began on (obj_press).
    drag_depth: Option<f32>,
    /// The status text as it stood when the button went down on the document: it stays
    /// through an object drag (info_lines).
    info_hold: Option<Vec<String>>,
    /// The last finished document render (width, height, pixels) and whether it is what the
    /// document shows now: Escape puts it back as it is (toggle_render).
    bitmap: Option<(usize, usize, Vec<[u8; 4]>)>,
    stale: bool,
    /// The camera a sky with Link Sun to View last had its sun turned to (link_sun).
    sun_link: Option<reborn_core::scene::Camera>,
    /// Where the pointer was pressed on a camera control (window pixels): it is hidden and put
    /// back there after every move for as long as the drag lasts.
    cam_anchor: Option<(f64, f64)>,
    /// The mouse's own movement during such a drag, not yet spent (device_event), and whether
    /// any has arrived in this drag.
    cam_raw: (f64, f64),
    cam_raw_seen: bool,
    /// The pointer reports absolute positions (a remote-control or tablet pointer): it cannot be
    /// held at the press point, so camera drags follow it as it travels (device_event).
    abs_pointer: bool,
    /// Where the pointer was (workspace) before it was last put back to the press point.
    cam_prewarp: Option<(i32, i32)>,
    /// The file's six orthographic view cameras (Import::view_cameras).
    view_cams: Vec<Option<reborn_core::scene::Camera>>,
    /// The status text's object and polygon counts (Import::info) less what the scene's own
    /// objects add (shape_polys), so edits update them: (objects, polygons).
    info_base: Option<(i64, i64)>,
    /// Time palette auto-key: edits record keyframes at the current time.
    auto_key: bool,
    /// Keyframes made here: object index -> (time, placement), sorted by time.
    keys: std::collections::HashMap<usize, reborn_core::objkeys::ObjKeys>,
    /// Attributes: per-object hidden / locked / show-as-box / show-origin flags and the Linking
    /// and Animation tab options; the camera's own Linking/Animation options.
    obj_flags: std::collections::HashMap<usize, [bool; 4]>,
    obj_la: std::collections::HashMap<usize, tabs::LinkAnim>,
    /// A drag from the link (false) or target (true) chiclet: the object under the cursor and
    /// whether the cursor has moved since the press.
    link_drag: Option<(bool, Option<usize>, bool, (i32, i32))>,
    /// The selection being dragged in the document: the last cursor position and whether it has
    /// moved since the press (real/drag1). REBORN_NOOBJDRAG: clicks only select.
    obj_drag: Option<((i32, i32), bool)>,
    /// The node of the selected path being dragged (`obj_press`).
    node_drag: Option<usize>,
    /// Pixels an Edit tool's part has been dragged since the mouse went down.
    edit_acc: i32,
    /// World matrix each tracking object had before it was turned to its track object: its
    /// selection box stays on that (real/targ1). REBORN_TRACKBOX: the box turns with the object.
    track_rest: std::collections::HashMap<usize, Mat3>,
    camera_la: tabs::LinkAnim,
    /// Light Lab while open (light index), and the light last created or picked.
    lightlab: Option<(usize, lightlab::LightLab)>,
    sel_light: Option<usize>,
    /// The lights of a selection of several things (two lights, or lights with objects).
    more_lights: Vec<usize>,
    /// The file's own placements (by its object index) and sun at a time, for `set_time`.
    /// Changes made at a time to objects the file animates, by object: the time and the change
    /// (matrix, vector) from the file's pose there (see `set_time`).
    time_edits: std::collections::HashMap<usize, (f64, Mat3, Vec3)>,
    file_pose: Option<(f64, Vec<Option<Xform>>, (Vec3, f32), Vec<Option<(Mat3, Vec3)>>)>,
    /// Terrain Editor Pictures tab: which source a picture is being loaded into.
    tpic_src: usize,
    /// Deep Texture Editor while open, and the Materials Lab slot it edits (None: the
    /// selection's material).
    dte: Option<dte::Dte>,
    dte_slot: Option<usize>,
    /// 2D picture editor while open.
    pictedit: Option<pictedit::PictEdit>,
    /// Quick texture editor (edit3dtexture.dat) on a Materials Lab slot.
    qtex: Option<(usize, qtex::QuickTex)>,
    /// The Time Room while open, and each object's velocity preset.
    timeroom: Option<timeroom::TimeRoom>,
    /// Key times of the file's objects by block id (Import::key_times; the camera's under u32::MAX).
    key_times: std::collections::HashMap<u32, Vec<f64>>,
    /// The same per track (Import::track_times).
    track_times: std::collections::HashMap<u32, Vec<(String, Vec<f64>)>>,
    /// Each loaded object's link parent (Import::link_parent; scene indices at load).
    link_parent: Vec<Option<usize>>,
    /// The Tab key's place among the objects (see tab_select).
    tab_cursor: usize,
    /// Alternate VCR Mode of the selection palette is ticked (see `step_all`).
    alt_vcr: bool,
    /// For each light made in this session, how many objects there were when it was made:
    /// its place among the objects in the scene's order (None for a file's lights, whose
    /// place is not read). See `tab_order`.
    light_pos: Vec<Option<usize>>,
    /// A file's light's record block (None for a light made in the session).
    light_file: Vec<Option<u32>>,
    /// Solo Selection is on: the objects that were selected when it was turned on, the only
    /// ones shown (see `toggle_solo`).
    solo: Option<Vec<usize>>,
    ease: std::collections::HashMap<usize, usize>,
    /// Randomize amount (randomize control drag).
    random_amount: f32,
    /// Open file chooser: (menu command that opened it, chooser).
    browse: Option<(String, browser::Browser)>,
    /// File ▸ Open Image: the picture being viewed.
    picture: Option<(String, Image)>,
    /// Open setup dialog: (menu command that opened it, dialog).
    form: Option<(String, form::Form)>,
    /// Document Setup: render resolution and antialiasing (0 none, 1 normal, 2 fine).
    doc_res: (usize, usize),
    doc_aa: u32,
    /// Document Setup: render resolution row (RENDER_RES) and Report Render Time.
    render_res: usize,
    report_time: bool,
    /// Animation Setup: show time as frame numbers instead of SMPTE time code.
    time_frames: bool,
    /// Preferences (persisted in prefs.txt in the Bryce Reborn settings folder).
    prefs: Prefs,
    /// Undo / redo stacks of whole-scene snapshots.
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Object Attributes dialog, when open.
    attrs: Option<attrs::Attrs>,
    /// Family dialog, when open, and where it hangs (its chiclet's top left).
    family: Option<(family::Family, i32, i32)>,
    /// Family numbers chosen in the Family dialog, by colour (for Save: an edited colour is not
    /// one of family::COLOURS).
    family_nums: std::collections::HashMap<[u8; 3], u32>,
    /// Terrain Editor, when open.
    tedit: Option<tedit::TerrainEd>,
    /// Loaded objects (file index) whose terrain grid was edited.
    terrain_edited: std::collections::HashSet<usize>,
    /// Materials as loaded and the objects whose material was edited (for saving).
    orig_materials: Vec<reborn_core::material::Material>,
    mat_edited: std::collections::HashSet<usize>,
    /// For each scene object, its index in the loaded file's objects (None = created here).
    links: Vec<Option<usize>>,
    /// Record blocks of loaded objects that were deleted.
    deleted: Vec<u32>,
    /// Sky record location and its values as loaded (for saving Sky & Fog edits).
    sky_save: Option<(usize, bool)>,
    orig_sky: Option<reborn_core::sky::SkyRaw>,
    orig_floor: f32,
    modifiers: winit::keyboard::ModifiersState,
    bryce: std::path::PathBuf,
}

/// Write RGB pixels as a PNG.
fn write_png(path: &std::path::Path, w: usize, h: usize, rgb: &[u8]) -> Result<(), String> {
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut wr| wr.write_image_data(rgb)).map_err(|e| e.to_string())
}

/// Bryce's time display: hours:minutes:seconds.frames.
fn timecode(t: f64, fps: f32) -> String {
    let t = t.max(0.0);
    let s = t.floor() as u64;
    let f = ((t - s as f64) * fps as f64).floor() as u64;
    format!("{:02}:{:02}:{:02}.{:02}", s / 3600, s / 60 % 60, s % 60, f)
}

/// Everything an edit can change, for undo.
struct Snapshot {
    light_pos: Vec<Option<usize>>,
    light_file: Vec<Option<u32>>,
    info_base: Option<(i64, i64)>,
    scene: Option<reborn_core::scene::Scene>,
    selected: Option<usize>,
    links: Vec<Option<usize>>,
    deleted: Vec<u32>,
    mat_edited: std::collections::HashSet<usize>,
    terrain_edited: std::collections::HashSet<usize>,
    keys: std::collections::HashMap<usize, reborn_core::objkeys::ObjKeys>,
    also: Vec<usize>,
    groups: Vec<u32>,
    file_groups: Vec<u32>,
    box_groups: Vec<u32>,
    file_chains: Vec<Vec<u32>>,
    box_chains: Vec<Vec<u32>>,
    ungrouped: Vec<u32>,
    merged: Vec<bool>,
    /// The paths, the merged ones' sources and the selected path: undoing a path preset's
    /// add or a path's delete puts them back. Before, they were not kept and the path stayed.
    /// REBORN_UNDO_NOPATHS: not kept, as before.
    paths: Option<(Vec<reborn_core::wire::PathLine>, Vec<(usize, std::path::PathBuf, (u32, u32))>, Option<usize>, usize)>,
}

thread_local! {
    /// Set when a window event asks for the program to end.
    static QUIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Where a script's own mouse is (`mouse:`), in interface pixels.
    static SCRIPT_MOUSE: std::cell::Cell<Option<(i32, i32)>> = const { std::cell::Cell::new(None) };
}

/// The times a motion path is drawn at: 20 even steps from each key to the next. Of 4 to 32 steps
/// only 20 puts real animatetutorcompleted's whole curve, the ball bouncing over six keys, on the
/// original's pixels (real/ap1 s0). REBORN_MOTION_64: 64 steps over the whole animation, as before.
fn motion_times(times: &[f64]) -> Vec<f64> {
    let mut ts = times.to_vec();
    ts.sort_by(f64::total_cmp);
    ts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let last = ts.last().copied().unwrap_or(0.0);
    if reborn_core::envflag::flag("REBORN_MOTION_64") {
        ts.extend((0..=64).map(|s| last * s as f64 / 64.0));
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        return ts;
    }
    let n = 20;
    let mut out: Vec<f64> = ts.windows(2).flat_map(|w| (0..n).map(move |s| w[0] + (w[1] - w[0]) * s as f64 / n as f64)).collect();
    out.extend(ts.last());
    out
}

/// What `App::file_pose` keeps of an import at `t`: the objects' places, the sun, the groups'.
fn file_pose_of(t: f64, imp: &reborn_core::br3::Import) -> (f64, Vec<Option<Xform>>, (Vec3, f32), Vec<Option<(Mat3, Vec3)>>) {
    (t, imp.scene.objects.iter().map(|o| o.xform).collect(), (imp.scene.sky.sun_dir, imp.scene.sky.night), imp.sources.iter().map(|s| s.as_ref().and_then(|s| s.group)).collect())
}

/// Where the Object Attributes dialog was opened from (its A chiclet's top left), if not the menu.
static ATTR_AT: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);

/// The Object Attributes dialog's place: opened from the A chiclet it hangs off the chiclet (real
/// duck scene, new ellipsoid: chiclet at (703, 504), dialog at (725, 516)), kept on the screen;
/// from the menu it is centred. REBORN_ATTR_CENTRE: always centred.
fn attr_xy() -> (i32, i32) {
    let at = ATTR_AT.lock().ok().and_then(|g| *g).filter(|_| !reborn_core::envflag::flag("REBORN_ATTR_CENTRE"));
    match at {
        Some((x, y)) => ((x + 22).clamp(0, (ws_w() as i32 - attrs::W).max(0)), (y + 12).clamp(0, (ws_h() as i32 - attrs::H).max(0))),
        None => ((ws_w() as i32 - attrs::W) / 2, (ws_h() as i32 - attrs::H) / 2),
    }
}
fn attr_x() -> i32 {
    attr_xy().0
}
fn attr_y() -> i32 {
    attr_xy().1
}
fn lab_x() -> i32 {
    (ws_w() as i32 - matlab::LAB_W) / 2
}
fn lab_y() -> i32 {
    (ws_h() as i32 - matlab::LAB_H) / 2
}

/// Where a ray meets a light as it is clicked and dragged: the front of its box, or of the ball in
/// a radial light's.
fn light_hit(l: &reborn_core::scene::Light, ray: &reborn_core::scene::Ray) -> Option<f32> {
    let c = reborn_core::wire::light_box(l);
    let (lo, hi) = c.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
    if l.kind == reborn_core::scene::LightKind::Radial {
        let (ctr, r) = ((lo + hi) * 0.5, (hi.x - lo.x) * 0.5);
        let oc = ray.o - ctr;
        let (a, b, cc) = (ray.d.length_squared(), oc.dot(ray.d), oc.length_squared() - r * r);
        let disc = b * b - a * cc;
        if disc < 0.0 { None } else { Some((-b - disc.sqrt()) / a).filter(|t| *t > 0.0) }
    } else {
        let (mut t0, mut t1) = (0.0f32, f32::MAX);
        for ax in 0..3 {
            if ray.d[ax].abs() < 1e-9 {
                if ray.o[ax] < lo[ax] || ray.o[ax] > hi[ax] {
                    t0 = f32::MAX;
                }
                continue;
            }
            let (a, b) = ((lo[ax] - ray.o[ax]) / ray.d[ax], (hi[ax] - ray.o[ax]) / ray.d[ax]);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
        (t0 <= t1).then_some(t0)
    }
}

impl App {
    fn load_scene(&mut self) {
        // A document just opened counts as changed: the original asks to save on New straight
        // after opening duck or lighttut (real/nd_clean, real/dirty_b).
        UNCHANGED.store(false, std::sync::atomic::Ordering::Relaxed);
        NEW_BLANK.store(false, std::sync::atomic::Ordering::Relaxed);
        NAME_SEQ.lock().unwrap().clear();
        MENU_RENDER.store(false, std::sync::atomic::Ordering::Relaxed);
        OPEN_WIRE.store(false, std::sync::atomic::Ordering::Relaxed);
        let Some(path) = self.scene.clone() else {
            START_DOC.store(!reborn_core::envflag::flag("REBORN_START_640") && !reborn_core::envflag::flag("REBORN_START_OLDWORDS"), std::sync::atomic::Ordering::Relaxed);
            self.new_document();
            START_DOC.store(false, std::sync::atomic::Ordering::Relaxed);
            // Report Render Time belongs to the session, not the file: ticked when the
            // original starts without a scene, and still after File > New and File > Open
            // (real/rmenu1, rmenu2, rmenu3); unticked when it starts with a scene (duck,
            // real/wrend2: the water file, whose words match the start-up document's).
            if !reborn_core::envflag::flag("REBORN_DOC_OPTS_OLD") {
                self.report_time = true;
            }
            // Started without a scene, the original's document is 480 x 360 on every screen
            // size tried (800 x 600, 1024 x 768, 1280 x 1024, 1600 x 1200: real/nofile*), is
            // white after Escape, and New and Open ask nothing (real/nofile s1, s3, s5): a
            // new, unchanged document. REBORN_START_640: 640 x 480, rendered by Escape and
            // counted as changed, as before.
            if !reborn_core::envflag::flag("REBORN_START_640") {
                self.doc_res = (480, 360);
                set_layout(None, Some(self.doc_res));
                self.ws.relayout();
                NEW_BLANK.store(true, std::sync::atomic::Ordering::Relaxed);
                UNCHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            return;
        };
        match std::fs::read(&path) {
            Ok(b) => {
                self.load_bytes(b);
                // The original renders a scene as soon as it opens it (workdata/ui/open-*.png:
                // the render-resolution image centred on the paper). REBORN_OPEN_WIREFRAME opens
                // in wireframe instead.
                self.rendered = self.scene_data.is_some() && !reborn_core::envflag::flag("REBORN_OPEN_WIREFRAME");
                JUST_OPENED.store(self.rendered, std::sync::atomic::Ordering::Relaxed);
                // What the picture is after opening goes by the scene's companion picture, the
                // .bmp of the same name beside it, and by word 8 of its document block (br3
                // `open_render_word`). Real duck opened four ways (real/e1..e4): no .bmp, the
                // picture is white whatever the word; a .bmp and word 0, the .bmp is shown,
                // pixel for pixel; a .bmp and the word set, the scene is rendered. The picture
                // behaves as a finished render: Escape swaps it with the wireframe, a render
                // button renders. The original then writes the word and a .bmp of what it
                // shows back beside the scene, so the same scene is rendered the next time.
                // Ours never writes beside a scene on opening: it keeps the list of scenes
                // opened in its own settings folder and shows white only the first time
                // (`open_seen`). REBORN_OPEN_RENDER: render every file, as before.
                if self.rendered && !reborn_core::envflag::flag("REBORN_OPEN_RENDER") {
                    let word = self.source.as_ref().and_then(|(b, _)| reborn_core::br3::Composite::parse(b.clone()).ok()).and_then(|c| c.open_render_word());
                    let (num, den) = RENDER_RES[self.render_res.min(RENDER_RES.len() - 1)];
                    let (w, h) = ((self.doc_res.0 * num / den).max(8), (self.doc_res.1 * num / den).max(8));
                    let bmp = std::path::Path::new(&path).with_extension("bmp");
                    // File > Open in a session goes by the .bmp alone (real/fo_b, fo_c, fo_d:
                    // the water scene beside a 480 x 360 gradient shows the gradient with word 8
                    // at 0x10 and at 0; with no .bmp it opens in wireframe with no status text,
                    // and Escape then shows white). The files are left as they were.
                    // REBORN_SESSIONOPEN_OLD: as a scene given at start.
                    let session = SESSION_OPEN.load(std::sync::atomic::Ordering::Relaxed) && !reborn_core::envflag::flag("REBORN_SESSIONOPEN_OLD");
                    let word = if session { Some(0) } else { word };
                    let kept = if bmp.is_file() {
                        match word {
                            Some(0) => std::fs::read(&bmp).ok().and_then(|d| reborn_core::import::decode_bmp(&d)).filter(|i| (i.w, i.h) == (w, h)).map(|i| i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect()),
                            _ => None,
                        }
                    } else if session {
                        OPEN_WIRE.store(true, std::sync::atomic::Ordering::Relaxed);
                        self.rendered = false;
                        Some(vec![[255, 255, 255, 255]; w * h])
                    } else if !open_seen(&path) {
                        Some(vec![[255, 255, 255, 255]; w * h])
                    } else {
                        None
                    };
                    if let Some(px) = kept {
                        self.bitmap = Some((w, h, px));
                        self.stale = true;
                    }
                }
                OPEN_SEL.store(self.selected.map_or(usize::MAX, |k| k), std::sync::atomic::Ordering::Relaxed);
        if self.prefs.last_scene.as_deref() != Some(path.as_str()) && std::env::var("REBORN_SNAPSHOT").is_err() {
                    self.prefs.last_scene = Some(path.clone());
                    self.prefs.save();
                }
            }
            Err(e) => eprintln!("bryce-reborn: {path}: {e}"),
        }
    }

    /// File ▸ New Document: one of the user's own scenes with every object stripped, so the new
    /// document has Bryce's camera, sky and settings and saves as a file Bryce opens.
    /// File > New, once confirmed: the open document gives way to a new one.
    fn make_new_document(&mut self) {
        self.checkpoint();
        self.scene_data = None;
        self.selected = None;
        self.also.clear();
        KEEP_OPTS.store(true, std::sync::atomic::Ordering::Relaxed);
        self.new_document();
        KEEP_OPTS.store(false, std::sync::atomic::Ordering::Relaxed);
        if self.scene_data.is_none() {
            self.create("ground plane");
            self.selected = None;
        }
        self.rendered = false;
        // A new document has no picture yet and is not a changed one: in the original, Escape
        // then shows the document white and Escape again the wireframe, and Ctrl+N goes
        // straight to Document Setup (real/newesc s4..s6). REBORN_NEW_ESC_RENDER: Escape
        // renders, as before.
        NEW_BLANK.store(true, std::sync::atomic::Ordering::Relaxed);
        UNCHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
        NAME_SEQ.lock().unwrap().clear();
        MENU_RENDER.store(false, std::sync::atomic::Ordering::Relaxed);
        OPEN_WIRE.store(false, std::sync::atomic::Ordering::Relaxed);
        self.refresh();
    }

    fn new_document(&mut self) {
        let lib = reborn_core::br3write::library(&self.bryce);
        let Some(t) = lib.iter().find(|l| l.has_class("C3dRootObjList") && l.has_class("C3dBaseSky")) else {
            eprintln!("bryce-reborn: no Bryce scenes found to start a new document from (set REBORN_TEMPLATES); using a built-in empty scene that can't be saved");
            return;
        };
        // REBORN_NEWDOC_STRIP: the template scene emptied, with its own sky and cameras, as
        // before (see `br3write::default_document`).
        let built = if reborn_core::envflag::flag("REBORN_NEWDOC_STRIP") { None } else { reborn_core::br3write::default_document(t) };
        let w = match built {
            // The start-up document's own settings (br3write::start_document).
            // REBORN_START_OLDWORDS: File > New's, as before.
            Some(mut w) => {
                if START_DOC.load(std::sync::atomic::Ordering::Relaxed) {
                    reborn_core::br3write::start_document(&mut w);
                }
                w
            }
            None => {
                let Some(mut w) = reborn_core::br3write::Writer::new(t.serialize()) else { return };
                reborn_core::br3write::strip_scene(&mut w);
                w
            }
        };
        self.scene = None;
        // REBORN_NEWDOC_DUMP=<path>: the new document's bytes, written there (measuring tool).
        if let Ok(p) = std::env::var("REBORN_NEWDOC_DUMP") {
            std::fs::write(p, w.serialize()).ok();
        }
        self.load_bytes(w.serialize());
        self.deleted.clear();
    }

    fn load_bytes(&mut self, bytes: Vec<u8>) {
        match reborn_core::br3::import(bytes.clone()) {
            Ok(imp) => {
                self.file_pose = None;
                self.time_edits.clear();
                self.keys.clear();
                self.source = Some((bytes, imp.sources.clone()));
                self.orig_materials = imp.scene.objects.iter().map(|o| o.material.clone()).collect();
                self.mat_edited.clear();
                self.links = (0..imp.scene.objects.len()).map(Some).collect();
                self.groups = vec![0; imp.scene.objects.len()];
                self.file_groups = if reborn_core::envflag::flag("REBORN_NOFILEGROUPS") { Vec::new() } else { imp.object_groups.clone() };
                self.box_groups = imp.box_groups.clone();
                self.file_chains = if self.file_groups.is_empty() { Vec::new() } else { imp.object_chains.clone() };
                self.box_chains = imp.box_chains.clone();
                self.ungrouped.clear();
                self.motion_cache.borrow_mut().clear();
                self.group_names = imp.group_names.clone();
                self.merged = Vec::new();
                self.camera_tracks = imp.camera_tracks;
                self.director = imp.in_director;
                // View memories stored in the file light their dots (Composite::memory_views;
                // dot 0 shows lit already in the palette art). REBORN_NOMEMDOTS: none lit.
                let mem = self.source.as_ref().and_then(|(b, _)| reborn_core::br3::Composite::parse(b.clone()).ok()).ok_or(()).map(|c| c.memory_views()).unwrap_or_default();
                for k in 1..8 {
                    let on = mem[k] && !reborn_core::envflag::flag("REBORN_NOMEMDOTS");
                    if on {
                        self.ws.states.insert(format!("view {k} dot"), 1);
                    } else {
                        self.ws.states.remove(&format!("view {k} dot"));
                    }
                }
                self.camera_hidden = imp.camera_hidden;
                self.camera_family = imp.camera_family;
                // The camera's trackball mode comes with the file (duck 0x28010044: Free).
                // REBORN_CAMCTL_OLD: Trackball whatever the file says, as before.
                self.sun_link = None;
                // The kept render belongs to the scene it was made from.
                self.bitmap = None;
                self.stale = false;
                if let (Some(f), false) = (imp.camera_flags, reborn_core::envflag::flag("REBORN_CAMCTL_OLD")) {
                    self.cam_mode = if f & 0x8000 != 0 { 2 } else if f & 0x10000 != 0 { 3 } else if f & 0x4000 != 0 { 1 } else { 0 };
                }
                self.path_lines = imp.path_lines.clone();
                self.path_base = self.path_lines.len();
                self.sel_path = None;
                self.merged_paths.clear();
                self.other_cam = imp.other_camera.clone();
                self.view_cams = imp.view_cameras.clone();
                self.key_times = imp.key_times.clone();
                self.track_times = imp.track_times.clone();
                self.link_parent = imp.link_parent.clone();
                self.tab_cursor = 0;
                self.solo = None;
                // A file's lights have their place too: real duck saved with a spotlight and a
                // square spotlight and opened again, Tab over and over: Sphere 1, Water Plane
                // 1, Mesh 2, Spotlight 1, Square Spotlight 1, Mesh 1 (real/fl1 s1..s6); Select
                // All reads "6 objects" / "2362 polygons" with both red (s10) and Delete then
                // leaves "1 objects" / "0 polygons" (s11). REBORN_FILELIGHTS_FIXED: a file's
                // lights are left out of Tab, Select All and Delete, as before.
                self.light_pos.clear();
                self.light_file.clear();
                if !reborn_core::envflag::flag("REBORN_FILELIGHTS_FIXED") {
                    self.light_pos = imp.light_order.iter().map(|&p| Some(p)).collect();
                    self.light_file = imp.light_blocks.iter().map(|&b| Some(b)).collect();
                }
                self.ws.options_on.remove("solo mode");
                self.info_base = imp.info.map(|(n, p)| (n as i64 - imp.scene.objects.len() as i64, p as i64 - imp.scene.objects.iter().map(|o| shape_polys(&o.shape)).sum::<i64>()));
                // Chip bytes as Bryce 3D.exe 0x449916.. makes them: _ftol(value * 255.0).
                self.ws.chips = if reborn_core::envflag::flag("REBORN_NOSKYCHIPS") {
                    Vec::new()
                } else {
                    imp.sky_chips.iter().map(|(n, cs)| (n.to_string(), cs.iter().map(|c| c.map(|v| (v as f64 * 255.0).clamp(0.0, 255.0) as u8)).collect())).collect()
                };
                self.ws.widgets = Vec::new();
                if let Some(inp) = &imp.sky_widgets {
                    let size = |n: &str| self.ws.tabs.iter().flat_map(|u| u.elements.iter()).find(|e| e.name == n).map(|e| (e.rect.width().max(0) as usize, e.rect.height().max(0) as usize));
                    if let Some((w, h)) = size("cloud freq & amp") {
                        self.ws.widgets.push(("cloud freq & amp".into(), w, reborn_core::skywidgets::cloud_graph(inp, w, h)));
                    }
                    if let Some((w, h)) = size("sun light control") {
                        self.ws.widgets.push(("sun light control".into(), w, reborn_core::skywidgets::sun_ball(inp.sun_vector, inp.sun_color, w, h)));
                    }
                }
                self.also.clear();
                self.sky_save = imp.sky_save;
                self.orig_sky = imp.scene.sky.raw;
                if let Some(a) = imp.anim {
                    self.time = a[2] as f64;
                    self.anim = [a[0], if a[1] > 0.0 { a[1] } else { 15.0 }];
                }
                self.orig_floor = imp.scene.sky.diffuse_floor;
                self.deleted.clear();
                self.timed = false;
                self.aa_set = false;
                // The render menu's AntiAliasing and Spatial Optimization ticks are the opened
                // document's words 20 and 21: the original's start-up document and the water
                // file saved from it have 1, 1 and show [Normal Quality] and Low, whether
                // started with the file or opened in a session (real/rmenu1, wrend2, rmenu3);
                // duck has 0, 0 and shows the two Offs. File > New keeps the session's (after
                // New the menu still shows Normal and Low, real/rmenu2, though New's own
                // document has 0 in word 20), so a new document does not take them. Ours
                // showed the Offs for every document. REBORN_DOC_OPTS_OLD: as before.
                if let Some(o) = imp.scene.render_opts.filter(|_| !reborn_core::envflag::flag("REBORN_DOC_OPTS_OLD") && !KEEP_OPTS.load(std::sync::atomic::Ordering::Relaxed)) {
                    self.doc_aa = o[0].min(2) + 1;
                    self.opts.spatial = o[1].min(2) as usize;
                }
                // Document and render resolution from the file's settings block.
                if let Some((w, h)) = imp.doc_size {
                    self.doc_res = (w as _, h as _);
                    self.render_res = RES_1X;
                    if let Some((rw, _, _)) = imp.scene.screen_render {
                        if let Some(k) = RENDER_RES.iter().position(|&(n, d)| (w as usize * n / d).abs_diff(rw) <= 1) {
                            self.render_res = k;
                        }
                    }
                }
                set_layout(None, Some(self.doc_res));
                self.ws.relayout();
                let fsel = imp.selected.clone();
                let flight = imp.selected_lights.first().copied();
                // Locked objects as saved (br3::locked_bit): drawn at half strength in the wireframe
                // and left out of Select All. REBORN_NOFILELOCK: none locked.
                self.obj_flags.clear();
                if !reborn_core::envflag::flag("REBORN_NOFILELOCK") {
                    for &i in &imp.locked {
                        self.obj_flags.entry(i).or_default()[1] = true;
                    }
                }
                self.scene_data = Some(imp.scene);
                // The selection the file was saved with (real opens animatetutorcompleted with
                // Beach Ball selected). REBORN_NOFILESEL: nothing selected.
                self.selected = None;
                if !reborn_core::envflag::flag("REBORN_NOFILESEL") && !fsel.is_empty() {
                    self.set_selection(fsel);
                }
                // A light saved selected opens selected when no object is (real statue: Spotlight 1,
                // its chiclets and status line). REBORN_NOFILELIGHTSEL: not.
                if !reborn_core::envflag::flag("REBORN_NOFILESEL") && !reborn_core::envflag::flag("REBORN_NOFILELIGHTSEL") && self.selected.is_none() {
                    if let Some(k) = flight {
                        self.sel_light = Some(k);
                    }
                }
                // A path saved selected opens selected when nothing else is: real opens its own
                // document whose "Path 2" record has bit 0 of 0x10c set with the path red, its
                // node squares and "Path 2" / "1 polygons" (real/fpdrag s0; gdb: one object
                // selected, real/kp_own). REBORN_NOFILEPATHSEL: not.
                if !reborn_core::envflag::flag("REBORN_NOFILESEL") && !reborn_core::envflag::flag("REBORN_NOFILEPATHSEL") && self.selected.is_none() && self.sel_light.is_none() {
                    self.sel_path = self.path_lines.iter().position(|p| p.selected);
                }
            }
            Err(e) => eprintln!("bryce-reborn: {e}"),
        }
    }

    /// The status lines shown when no help is up (Bryce 3D.exe 0x42ac0a..0x42ae11, strings from
    /// docwindow.dat's "image info" ixtx, all 14 px): "<n> objects" (or the one selected object's
    /// name) over "<n> polygons", for the selection when there is one, else the whole scene.
    fn info_lines(&self) -> Vec<String> {
        let (Some((bn, bp)), Some(scene)) = (self.info_base, &self.scene_data) else { return Vec::new() };
        // During a link or target drag: "Link to Parent" / "Track object" over the name of the
        // object under the cursor, "** None **" when there is none (real/link1, targ1). The
        // strings with their sizes are in Bryce 3D.exe at 0x22d3b0: "13%s", "13** None **",
        // "14Track object", "14Link to Parent".
        if let Some((track, hover, _, _)) = self.link_drag {
            let name = hover.and_then(|k| scene.objects.get(k)).map_or("** None **".to_string(), |o| o.name.clone());
            return vec![format!("14{}", if track { "Track object" } else { "Link to Parent" }), format!("13{name}")];
        }
        // While the render is showing: the document's name over its size, at 12 px ("12%s",
        // Bryce 3D.exe 0x22d7f0). Real duck opened as shot.br3 reads "5 objects" / "2324 polygons"
        // in wireframe and "shot" / "640 x 480" once rendered, from the camera view and from the
        // front view, where the picture itself is 320 x 240 (real/crender, real/orender).
        // REBORN_INFO_NORENDER: the counts as before.
        // Straight after opening a scene there is no text at all, whatever the picture shows
        // (real duck four ways and lighttut, left alone: only the time code; real/e1..e4,
        // real/ow_lighttut s0). The name and size come with the first Escape or render.
        // REBORN_OPEN_INFO: name and size at once, as before.
        // Opened in wireframe (File > Open, no .bmp): no text either, though the file's own
        // selection shows (real/fo_d s6: Plane 2 selected, nothing above the time code), until
        // the selection changes.
        let open_wire = !self.rendered && OPEN_WIRE.load(std::sync::atomic::Ordering::Relaxed) && self.selected.map_or(usize::MAX, |k| k) == OPEN_SEL.load(std::sync::atomic::Ordering::Relaxed) && self.also.is_empty();
        if (self.rendered || open_wire) && JUST_OPENED.load(std::sync::atomic::Ordering::Relaxed) && !reborn_core::envflag::flag("REBORN_OPEN_INFO") {
            return Vec::new();
        }
        // A render begun by Ctrl+R leaves no text either: duck and the start-up document,
        // at full and at half render resolution (real/crst2, crst3, erend1, wrend2), where
        // the Render button and Escape show the name and size (real/crender, wrend2 s7).
        // REBORN_KEYRENDER_INFO: name and size, as before.
        if self.rendered && MENU_RENDER.load(std::sync::atomic::Ordering::Relaxed) && !reborn_core::envflag::flag("REBORN_KEYRENDER_INFO") {
            return Vec::new();
        }
        if self.rendered && !reborn_core::envflag::flag("REBORN_INFO_NORENDER") {
            let title = self.scene.as_deref().and_then(|p| std::path::Path::new(p).file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_else(|| "Untitled".into());
            return vec![format!("12{title}"), format!("12{} x {}", self.doc_res.0, self.doc_res.1)];
        }
        // The status text is not brought up to date while an object is dragged: real duck's
        // skull pressed while nothing is selected and dragged still reads "5 objects" /
        // "2324 polygons" mid-drag, and "Mesh 2" / "1243 polygons" once let go (real/marq3 s9,
        // s10). REBORN_INFO_DRAGLIVE: the selection's text at once, as before.
        if let (Some(_), Some(h), false) = (self.obj_drag, &self.info_hold, reborn_core::envflag::flag("REBORN_INFO_DRAGLIVE")) {
            return h.clone();
        }
        let sel: Vec<usize> = self.sel_all().into_iter().filter(|&i| i < scene.objects.len()).collect();
        // One selected item's name is drawn at 13 px: 0x42ad85 takes "13%s" (0x62f9b0) with the item's
        // name when the selection count [+0x86c] is 1, else string 3 (the count). Real statue's
        // "Spotlight 1" is 65 px of ink, ours at 14 px was 69. REBORN_INFO_NAME14: 14 px as before.
        let nsz = if reborn_core::envflag::flag("REBORN_INFO_NAME14") { 14 } else { 13 };
        // A selected light: its name over its polygon count, the light classes' vtable +0x180 (the
        // count the status loop at 0x42ad34 sums): spotlight 32 (0x539aa0), radial light 256
        // (0x59b070), square spotlight and parallel light 6 (0x58a430). Real statue opens with
        // "Spotlight 1" / "32 polygons". REBORN_INFO_NOLIGHT: the scene's counts as before.
        // A selected path: its name over "1 polygons" (real/pathlib2 s6, pathlib3 s10: "Path 2").
        if sel.is_empty() {
            if let Some(pl) = self.sel_path.and_then(|k| self.path_lines.get(k)) {
                return vec![format!("{nsz}{}", pl.name), "141 polygons".to_string()];
            }
        }
        if sel.is_empty() && !reborn_core::envflag::flag("REBORN_INFO_NOLIGHT") {
            if let Some(l) = self.sel_light.and_then(|k| scene.lights.get(k)).filter(|l| !l.name.is_empty()) {
                let n = light_polys(l);
                return vec![format!("{nsz}{}", l.name), format!("14{n} polygons")];
            }
        }
        // The lights of a selection of several things count one each with their polygons:
        // two radial lights read "2 objects" / "512 polygons" (real/ml1 s4).
        let ml: Vec<i64> = self.more_lights.iter().filter_map(|&k| scene.lights.get(k)).map(light_polys).collect();
        let (first, polys) = if sel.is_empty() && ml.is_empty() {
            // Lights made in the session count like objects: real duck with a new radial
            // light reads "6 objects" / "2580 polygons", 1 and 256 more (real/sp14 s2). A
            // file's lights are in its own counts. REBORN_INFO_NOLIGHTCOUNT: not counted.
            let made: Vec<i64> = if reborn_core::envflag::flag("REBORN_INFO_NOLIGHTCOUNT") {
                Vec::new()
            } else {
                scene.lights.iter().enumerate().filter(|(k, _)| self.light_pos.get(*k).copied().flatten().is_some() && self.light_file.get(*k).copied().flatten().is_none()).map(|(_, l)| light_polys(l)).collect()
            };
            // Merged paths count one object and one polygon each: a new document reads
            // "2 objects" / "1 polygons", with a path preset added "3 objects" / "2 polygons"
            // (real/nd_save n1, real/pathlib3 s8).
            let mp = self.path_lines.len().saturating_sub(self.path_base) as i64;
            (format!("14{} objects", bn + scene.objects.len() as i64 + made.len() as i64 + mp), mp + bp + scene.objects.iter().map(|o| shape_polys(&o.shape)).sum::<i64>() + made.iter().sum::<i64>())
        } else {
            // A whole file group counts as one item, named when it is the only one (real/ugrp2:
            // the umbrella group shows "Group 4"; after Ungroup, Group 3 and Cone 3 "2 objects").
            // REBORN_INFO_PEROBJECT: every object counts.
            let mut units: Vec<(u8, u64)> = Vec::new();
            for &i in &sel {
                let fg = self.file_groups.get(i).copied().unwrap_or(0);
                let u = if reborn_core::envflag::flag("REBORN_INFO_PEROBJECT") {
                    (0, i as u64)
                } else if fg != 0 {
                    self.file_chains.get(i).and_then(|c| c.first()).map_or((1, fg as u64), |&p| (2, p as u64))
                } else if let Some(&g) = self.groups.get(i).filter(|g| **g != 0) {
                    (3, g as u64)
                } else {
                    (0, i as u64)
                };
                if !units.contains(&u) {
                    units.push(u);
                }
            }
            let first = match units.as_slice() {
                [(0, i)] => format!("{nsz}{}", scene.objects[*i as usize].name),
                [(2, p)] if self.group_names.contains_key(&(*p as u32)) => format!("{nsz}{}", self.group_names[&(*p as u32)]),
                _ if sel.len() == 1 => format!("{nsz}{}", scene.objects[sel[0]].name),
                u => format!("14{} objects", u.len()),
            };
            let first = if ml.is_empty() { first } else { format!("14{} objects", units.len() + ml.len()) };
            (first, sel.iter().map(|&i| shape_polys(&scene.objects[i].shape)).sum::<i64>() + ml.iter().sum::<i64>())
        };
        vec![first, format!("14{polys} polygons")]
    }

    /// Link Sun to View (sky flag 0x200): the sun keeps its place in the camera's frame, so it
    /// turns with whatever camera the view is drawn from. gdb at the dome call 0x5e4667 in real
    /// duck (real/skyray): the front view's ray from (0, 1, -500) along (-0.007, 0.009, 1.000)
    /// and the left view's from (-500, 1, 0) along (1.000, 0.009, 0.007) both come back
    /// (0.0421, 0.0491, 0.6565), the flat blue of all four side previews (real/views), which a
    /// sun fixed in the world cannot give. br3.rs turns the stored vector with the file's camera
    /// at import; this carries it on to the camera in use. REBORN_SUNLINK_WORLD: the sun stays
    /// where the import put it.
    fn link_sun(&mut self) {
        let Some(scene) = &mut self.scene_data else { return };
        if scene.sky.flags & 0x200 == 0 || reborn_core::envflag::flag("REBORN_SUNLINK_WORLD") {
            self.sun_link = None;
            return;
        }
        let frame = |c: &reborn_core::scene::Camera| {
            let f = (c.target - c.position).normalize();
            let r = c.up.unwrap_or(Vec3::Y).cross(f).normalize();
            (r, f.cross(r), f)
        };
        let (r1, u1, f1) = frame(&scene.camera);
        if let Some(prev) = &self.sun_link {
            let (r0, u0, f0) = frame(prev);
            let turned = (r0 - r1).length() + (u0 - u1).length() + (f0 - f1).length() > 1e-6;
            // At night sun_dir is the moon's, opposite the sun.
            let sun = if scene.sky.night > 0.0 { -scene.sky.sun_dir } else { scene.sky.sun_dir };
            let w = r1 * sun.dot(r0) + u1 * sun.dot(u0) + f1 * sun.dot(f0);
            if turned && w.is_finite() && w.length() > 0.1 {
                scene.sky.sun_dir = w.normalize();
                // A sun carried under the horizon brings the night with it, and back: gdb at the
                // light loop 0x5e28b9 in real duck (real/skylight.sh), the sun's colour is
                // (1, 1, 1) at 1.1255 in the top view and (0.1857, 0.1857, 0.2321) in the bottom
                // view, where the camera-space sun (0.743, 0.557, -0.371) points down.
                // REBORN_SUNLINK_NONIGHT: the day's light stays whatever the height.
                if let (Some(day), false) = (scene.sky.day_sun_color, reborn_core::envflag::flag("REBORN_SUNLINK_NONIGHT")) {
                    scene.sky.sun_color = day;
                    scene.sky.night = 0.0;
                    scene.sky.resolve_night();
                    scene.sky.resolve_fill();
                } else if scene.sky.night > 0.0 {
                    scene.sky.sun_dir = -scene.sky.sun_dir;
                }
            }
        }
        if r1.is_finite() && u1.is_finite() {
            self.sun_link = Some(scene.camera.clone());
        }
    }

    /// Escape in the main window switches between the wireframe and the render, both ways
    /// (real/esc, duck: render, Escape, wireframe, Escape, the same picture again, with or
    /// without a click on the picture in between). It is the finished bitmap that comes back,
    /// whatever has changed since: real duck rendered from the camera view, switched to the
    /// top view and then Escape shows the camera view's picture again (real/rview).
    /// REBORN_ESC_RERENDER: the scene is rendered afresh instead. REBORN_NOESCTOGGLE: Escape
    /// does nothing here, as before.
    fn toggle_render(&mut self) {
        MENU_RENDER.store(false, std::sync::atomic::Ordering::Relaxed);
        if self.scene_data.is_none() {
            return;
        }
        self.rendered = !self.rendered;
        JUST_OPENED.store(false, std::sync::atomic::Ordering::Relaxed);
        if self.rendered && self.bitmap.is_none() && NEW_BLANK.load(std::sync::atomic::Ordering::Relaxed) && !reborn_core::envflag::flag("REBORN_NEW_ESC_RENDER") {
            let (num, den) = RENDER_RES[self.render_res.min(RENDER_RES.len() - 1)];
            let (w, h) = ((self.doc_res.0 * num / den).max(8), (self.doc_res.1 * num / den).max(8));
            self.bitmap = Some((w, h, vec![[255, 255, 255, 255]; w * h]));
        }
        self.stale = self.rendered && self.bitmap.is_some() && !reborn_core::envflag::flag("REBORN_ESC_RERENDER");
        if !self.rendered || self.stale {
            self.drop_hires();
        }
        self.refresh();
    }

    /// The document: the render (as after opening a scene or pressing a render button) or the
    /// wireframe (after any edit).
    fn update_doc(&mut self) {
        self.link_sun();
        // The time palette's Keyframe Indicator ("key") is lit when a key sits at the current time
        // (within half a frame). Real's is dark in all five animated reference scenes, each with
        // multi-key tracks keyed at its saved time (calypso, duck, oldcanyon at 0 s, thelight at 0 s,
        // statue at 10 s), and grey in the two whose tracks hold one key each (arrangingobjectscompleted,
        // lighttut); reopened in one session (aklight/, akold/) each keeps its own. The selection's
        // part is not known (nothing is selected in six of them). REBORN_KEYIND_OFF: always grey.
        if !reborn_core::envflag::flag("REBORN_KEYIND_OFF") {
            let half = 0.5 / self.anim[1].max(1.0) as f64;
            let at = |t: f64| (t - self.time).abs() <= half;
            // Real's rule (0x452190): lit when the view is the camera's (doc +0x760 is view camera
            // 0) and a camera track has a key now; or, with a selection, when a selected object's
            // first six tracks have one (0x51f9d0); with none, when the sky's or the sun's tracks
            // have one (doc +0x76c, +0x770; 0x51f980). A track counts with any key (+0x60 is its
            // key count, track +0x58) within 0x6275f0 of the time (0x51dda0). gdb at open
            // (real/keyprobe.sh): duck in its camera view, camera keyed at 0, lit; lighttut in
            // Director's view, nothing selected, sky and sun with no tracks, grey; real's own new
            // document in Director's view, one object selected, sky keyed at 0, lit (kp_duck,
            // kp_tut, kp_own). REBORN_KEYIND_OLDRULE: any multi-key track keyed now, as before.
            let lit = if reborn_core::envflag::flag("REBORN_KEYIND_OLDRULE") {
                self.key_times.values().any(|v| v.len() >= 2 && v.iter().any(|&t| at(t)))
            } else {
                let keyed = |b: u32| self.key_times.get(&b).is_some_and(|v| v.iter().any(|&t| at(t)));
                let sel = self.sel_all();
                let blocks: Vec<Option<u32>> = self.source.as_ref().map_or(Vec::new(), |(_, s)| s.iter().map(|s| s.as_ref().map(|s| s.block)).collect());
                (self.view == 0 && !self.director && keyed(u32::MAX))
                    || if sel.is_empty() { keyed(u32::MAX - 1) || keyed(u32::MAX - 2) } else { sel.iter().any(|&i| blocks.get(i).copied().flatten().is_some_and(keyed)) }
            } || self.sel_all().iter().any(|i| self.keys.get(i).is_some_and(|v| v.times().iter().any(|&t| at(t))));
            // REBORN_KEYIND_LOG: the key times and the current time (measuring tool).
            if reborn_core::envflag::flag("REBORN_KEYIND_LOG") {
                let mut v: Vec<_> = self.key_times.iter().map(|(b, t)| (*b, t.clone())).collect();
                v.sort_by_key(|x| x.0);
                eprintln!("key indicator: time {} lit {lit} keys {v:?}", self.time);
            }
            // A document made by File > New shows it dark whatever the last one showed: real
            // lighttut (grey), then New: dark (real/keynew s0, s3; the same after duck,
            // real/newesc s3). Seen at time 0 only. REBORN_KEYIND_NEWGREY: grey, as before.
            let lit = lit || (NEW_BLANK.load(std::sync::atomic::Ordering::Relaxed) && at(0.0) && !reborn_core::envflag::flag("REBORN_KEYIND_NEWGREY"));
            self.ws.states.insert("key".into(), lit as usize);
        }
        self.sync_sky_states();
        // The importer keeps the file's camera in doubles (Camera::hi) and rays are cast from that.
        // Once the camera is moved in the app (trackball, crosses, centre on selection, ...) those
        // doubles are the old pose: the render kept showing the file's view whatever the wireframe
        // showed (user report: a new stone never appeared in the render). The doubles are dropped
        // as soon as they stop matching the camera. REBORN_CAM_KEEPHI: keep them, as before.
        if let Some(sc) = self.scene_data.as_mut().filter(|_| !reborn_core::envflag::flag("REBORN_CAM_KEEPHI")) {
            let c = &mut sc.camera;
            if let Some(h) = c.hi {
                let fwd = (c.target - c.position).normalize_or_zero();
                let stale = (h.pos.as_vec3() - c.position).length() > 1e-4 * (1.0 + c.position.length())
                    || h.fwd.as_vec3().dot(fwd) < 0.999_999
                    // The camera's own up from either (a level camera keeps the world's up): see br3's
                    // REBORN_CAMHI_UPSTRICT, which also restores the stored-vector test here.
                    || c.up.is_some_and(|u| {
                        let own = |v: Vec3| if reborn_core::envflag::flag("REBORN_CAMHI_UPSTRICT") { v.normalize_or_zero() } else { fwd.cross(v.cross(fwd)).normalize_or_zero() };
                        own(h.up.as_vec3()).dot(own(u)) < 0.999_999
                    })
                    || (h.fov.to_degrees() as f32 - c.fov_deg).abs() > 1e-3
                    // The zoom and 2D pan tools change only the camera's own fields (user report:
                    // after zooming the wireframe, the render still showed the unzoomed view).
                    || (h.zoom.0 as f32 - c.zoom.0).abs() > 1e-5 || (h.zoom.1 as f32 - c.zoom.1).abs() > 1e-5
                    || (h.pan.0 as f32 - c.pan.0).abs() > 1e-5 || (h.pan.1 as f32 - c.pan.1).abs() > 1e-5
                    || c.ortho.is_some();
                if stale {
                    if reborn_core::envflag::flag("REBORN_CAMDEBUG") {
                        eprintln!("bryce-reborn: camera moved, file doubles dropped");
                    }
                    c.hi = None;
                }
            }
        }
        // Objects carry their placement in doubles too (Xform::hi) and the tracer uses those. Moving
        // an object in the app changes only the single-precision placement, so the render put it
        // back where the file had it (user report: the skull dragged out of view came back in the
        // render). Dropped likewise once they stop matching. REBORN_XFORM_KEEPHI: kept, as before.
        if let Some(sc) = self.scene_data.as_mut().filter(|_| !reborn_core::envflag::flag("REBORN_XFORM_KEEPHI")) {
            for o in &mut sc.objects {
                let Some(x) = &mut o.xform else { continue };
                let Some((m, t)) = x.hi else { continue };
                let scale = x.to_local.to_cols_array().iter().fold(0.0f32, |a, v| a.max(v.abs()));
                let stale = (t.as_vec3() - x.origin).length() > 1e-4 * (1.0 + x.origin.length()) || !m.as_mat3().abs_diff_eq(x.to_local, 1e-4 * scale.max(1e-6));
                if stale {
                    if reborn_core::envflag::flag("REBORN_CAMDEBUG") {
                        eprintln!("bryce-reborn: {} moved, file doubles dropped", o.name);
                    }
                    x.hi = None;
                }
            }
        }
        let Some(scene) = &self.scene_data else { return };
        let _ = scene;
        // Real Bryce at rest shows the object and polygon counts above the time readout
        // (oldcanyon: "11 objects" / "4358144 polygons"); REBORN_NOINFO hides them.
        self.ws.info = self.info_lines();
        if self.ws.guide_time != (self.anim[0], self.time) {
            self.ws.guide_time = (self.anim[0], self.time);
            self.ws.time_guide();
        }
        self.ws.status = vec![if self.time_frames { format!("frame {}", (self.time * self.anim[1] as f64).round() as i64) } else { timecode(self.time, self.anim[1]) }];
        // The view control shows the current view: "view control 0" is the camera view (the
        // original's look right after opening a scene).
        if let Some(e) = self.ws.palettes.first().and_then(|p| p.ui.elements.iter().find(|e| e.name == "view control")) {
            // The control's pictures follow its own order (real/views: top, right, front, left, back,
            // bottom, then the director's chair). REBORN_VIEW_OLDCYCLE: our view number, as before.
            let shown = self.view_shown();
            let want = format!("view control {}", if reborn_core::envflag::flag("REBORN_VIEW_OLDCYCLE") { shown } else { [0, 1, 6, 3, 5, 4, 2, 7][shown] });
            if let Some(k) = e.states.iter().position(|s| *s == want) {
                self.ws.states.insert("view control".into(), k);
            }
        }
        // Camera controls inert, as Bryce 3D.exe 0x409410 does, in the orthographic views and in
        // camera view when the camera tracks an object. The exe sets state 1 or 2 on each; on
        // st-tab-create.png (earth) only the trackball changes look (ixim entry 1, "trackball
        // selected", grey) while the crosses stay as they rest, so only the trackball's image
        // changes here (why the crosses don't is not read yet). REBORN_CAMCTL_ALWAYS=1 keeps them live.
        if self.camera_controls_off() {
            self.ws.states.insert("trackball control".into(), 1);
        } else {
            self.ws.states.remove("trackball control");
        }
        // In the orthographic views the three crosses change too: real duck's show their second
        // image, the pale glass ones, in all six (real/views). REBORN_VIEW_OLDCYCLE: unchanged.
        // Bryce 3D.exe 0x409456..0x4095a6 sets the state of six controls in a row (+0x1094..
        // +0x10a8): 2 on one with three images (0x1bc's count), else 1. So the three crosses
        // and the banking and field of view buttons (two images each in the file) show their
        // second, the white balls for the two buttons (real/views: 646 px of the control palette
        // differed in every orthographic view before). REBORN_CAMCTL_STATE1: state 1 on the
        // crosses only.
        let st1 = reborn_core::envflag::flag("REBORN_CAMCTL_STATE1");
        for c in ["camera YZ control", "camera XY control", "camera XZ control", "banking button", "field of view button"] {
            let n = self.ws.palettes.iter().flat_map(|p| p.ui.elements.iter()).find(|e| e.name == c).map_or(0, |e| e.states.len());
            if st1 && !c.starts_with("camera") {
                continue;
            }
            if self.view >= 1 && !reborn_core::envflag::flag("REBORN_CAMCTL_ALWAYS") && !reborn_core::envflag::flag("REBORN_VIEW_OLDCYCLE") {
                self.ws.states.insert(c.into(), if n == 3 && !st1 { 2 } else { 1 });
            } else {
                self.ws.states.remove(c);
            }
        }
        // Nano preview: Bryce keeps an 80×60 render of the camera view up to date.
        // Nano preview options: sky only, and textures off (plain grey materials).
        // While an object or the camera is being dragged the old preview stays and is redone on
        // the release (obj_drop / the drag end refresh): ray tracing it on every mouse move made
        // dragging lag (user report). REBORN_NANO_LIVEDRAG: redo it on every move.
        let dragging = matches!(self.obj_drag, Some((_, true))) || self.drag.is_some();
        let nano_now = !dragging || self.ws.nano.is_none() || reborn_core::envflag::flag("REBORN_NANO_LIVEDRAG");
        // Solo Selection: only the objects it shows (see `toggle_solo`).
        let nsolo;
        let nbase = match &self.solo {
            Some(shown) => {
                let mut c = scene.clone();
                c.objects = c.objects.into_iter().enumerate().filter(|(i, _)| shown.contains(i)).map(|(_, o)| o).collect();
                nsolo = c;
                &nsolo
            }
            None if !self.path_lines.is_empty() && !reborn_core::envflag::flag("REBORN_PATH_NORENDER") => {
                // Real's nano preview shows the path too (real/rp_duck).
                let mut c = scene.clone();
                c.objects.extend(reborn_core::wire::path_render_objects(&self.path_lines));
                nsolo = c;
                &nsolo
            }
            None => scene,
        };
        let nscene;
        let nsrc = if self.nano_sky_only || !self.nano_textures {
            let mut c = nbase.clone();
            if self.nano_sky_only {
                c.objects.clear();
            } else {
                for o in &mut c.objects {
                    o.material = reborn_core::material::Material::matte(Vec3::splat(0.6));
                }
            }
            nscene = c;
            &nscene
        } else {
            nbase
        };
        // The orthographic views' preview has no haze (real/views, duck: the skull at full
        // contrast against a flat deep blue sky in the four side views, where a camera 500 units
        // out would see it through haze). REBORN_ORTHO_HAZE: haze kept.
        let nhz;
        let nsrc = if self.view >= 1 && !reborn_core::envflag::flag("REBORN_ORTHO_HAZE") {
            let mut c = nsrc.clone();
            c.sky.haze_density = 0.0;
            if let Some(d) = &mut c.sky.bryce {
                d.haze_amount = 0.0;
            }
            nhz = c;
            &nhz
        } else {
            nsrc
        };
        if nano_now {
            let nrgb = nsrc.nano_preview(80.0 / 60.0);
            self.ws.nano = Some(Image { w: 80, h: 60, px: nrgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() });
        }
        if !self.rendered {
            if self.hires.is_some() || self.hires_rx.is_some() {
                (self.hires, self.hires_rx) = (None, None);
                self.hires_gen += 1;
            }
            self.hires_due = None;
        } else if self.hires_on() {
            // The full-window render is in: the whole view area shows it (HIRES_KEY marks where).
            if let (Some((hw, hh, _)), Some(sz)) = (&self.hires, self.hires_size()) {
                if (*hw, *hh) == sz {
                    let l = lay();
                    self.ws.doc = Some(Image { w: l.aw, h: l.ah, px: vec![HIRES_KEY; l.aw * l.ah] });
                    self.ws.chiclets = self.chiclets();
                    return;
                }
                self.hires = None;
            }
        }
        // The wireframe fills the document; a render is the render resolution, centred.
        let (num, den) = RENDER_RES[self.render_res.min(RENDER_RES.len() - 1)];
        let (w, h) = if self.rendered { ((self.doc_res.0 * num / den).max(8), (self.doc_res.1 * num / den).max(8)) } else { self.doc_res };
        // While the full-window render runs, the document-size picture already shown stays (nothing
        // has changed since it was made: any change clears `rendered` and the job with it).
        if self.rendered && (self.hires_rx.is_some() || self.hires_due.is_some()) && self.ws.doc.as_ref().is_some_and(|d| (d.w, d.h) == (w, h)) {
            self.hires_due = Some(std::time::Instant::now() + std::time::Duration::from_millis(250));
            return;
        }
        if !self.rendered {
            self.stale = false;
        }
        let px = if self.rendered {
            match self.bitmap.as_ref().filter(|b| self.stale && (b.0, b.1) == (w, h)) {
                Some(b) => b.2.clone(),
                None => {
                    let Some(vis) = self.visible_scene() else { return };
                    // Report Render Time: the Render Report over the picture once a render the
                    // user began (Ctrl+R or the Render button) is done (real/erend1, rmenu1,
                    // wl1). REBORN_NOREPORT: none, as before.
                    let report = WANT_REPORT.swap(false, std::sync::atomic::Ordering::Relaxed) && self.report_time && !reborn_core::envflag::flag("REBORN_NOREPORT");
                    reborn_core::render::WANT_COUNTS.store(report, std::sync::atomic::Ordering::Relaxed);
                    let t0 = std::time::Instant::now();
                    let rgb = vis.render(&RenderSettings { width: w, height: h, aa: 1, max_depth: reborn_core::render::bryce_max_depth() });
                    if report {
                        self.open_report(t0.elapsed());
                    }
                    let px: Vec<[u8; 4]> = rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect();
                    self.stale = false;
                    self.bitmap = Some((w, h, px.clone()));
                    px
                }
            }
        } else {
            let paths = self.path_lines();
            // Drawn on the document's own paper (tiled from its corner, as the workspace shows it),
            // so each stroke blends into the paper in Bryce's integers (see reborn-core::wire `plot`).
            let mut style = self.wire_style();
            if style.paper && !reborn_core::envflag::flag("REBORN_DOC_WSPAPER") {
                if let Some(t) = self.ws.docwin.as_ref().and_then(|d| d.images.get("paper")).filter(|t| t.w > 0 && t.h > 0) {
                    style.paper_bg = Some(std::sync::Arc::new((0..w * h).map(|k| { let c = t.px[(k / w % t.h) * t.w + k % w % t.w]; [c[0], c[1], c[2], 255] }).collect()));
                }
            }
            match self.flyaround {
                // Flyaround: the wireframe seen from a camera circling the scene.
                Some((_, a)) => {
                    let mut sc = scene.clone();
                    let c = &mut sc.camera;
                    let centre = c.target;
                    let r = Mat3::from_rotation_y(a);
                    c.position = centre + r * (c.position - centre);
                    c.up = c.up.map(|u| r * u);
                    reborn_core::wire::draw_with(&sc, w, h, &style, &self.wire_sel(), &self.as_box, &paths)
                }
                None => reborn_core::wire::draw_with(scene, w, h, &style, &self.wire_sel(), &self.as_box, &paths),
            }
        };
        self.ws.doc = Some(Image { w, h, px });
        self.ws.chiclets = self.chiclets();
        if self.rendered && self.hires_on() {
            self.hires_due = Some(std::time::Instant::now() + std::time::Duration::from_millis(250));
        }
    }

    /// The column of small buttons Bryce puts beside the selection in the wireframe view.
    /// Real captures (duck with a new ellipsoid; arrangingobjectscompleted with the umbrella group):
    /// 17 x 15 images 13 apart, in the order attributes, family, link, target, material, then edit
    /// (seen on a light), ungroup (on the group) and land (objects off the ground). The column
    /// starts 6 right and 1 below the box's rightmost corner handle ((702, 503) for the handle at
    /// (696, 502); one capture, so the anchor corner is an assumption) and is kept inside the
    /// document: 3 px from its right edge and 2 from its bottom (umbrella group: column at 920 in a
    /// document ending at 940, last chiclet ending at 730 of 732). REBORN_NOCHICLETS: none.
    fn chiclets(&self) -> Vec<(&'static str, i32, i32, [u8; 3])> {
        use reborn_core::scene::Shape;
        let Some(scene) = &self.scene_data else { return Vec::new() };
        let sel = self.sel_all();
        if self.rendered || reborn_core::envflag::flag("REBORN_NOCHICLETS") || matches!(self.link_drag, Some((_, _, true, _))) || matches!(self.obj_drag, Some((_, true))) {
            return Vec::new();
        }
        // A selected light has the same column, with edit (its Light Lab) and the light family's yellow.
        let light = if sel.is_empty() { self.sel_light.and_then(|k| scene.lights.get(k)).filter(|l| l.parallel.is_none() || reborn_core::wire::square_lights()) } else { None };
        // The lights of a selection of several things: the column stands by the box round
        // everything. Two radial lights show A, the lights' yellow, link, target, M, E, G and
        // land (real/ml1 s4); with Mesh 1 added the swatch is black and the E gone (real/ml2
        // s11).
        let ml: Vec<&reborn_core::scene::Light> = self.more_lights.iter().filter_map(|&k| scene.lights.get(k)).collect();
        // A selected path: the column by its box (real/pathlib2 s6: A, family, link, target, M).
        let path = if sel.is_empty() && light.is_none() && ml.is_empty() { self.sel_path.and_then(|k| self.path_lines.get(k)) } else { None };
        let corners = match light {
            Some(l) => reborn_core::wire::light_box(l),
            None if path.is_some() => match path.and_then(reborn_core::wire::path_box) {
                Some(c) => c,
                None => return Vec::new(),
            },
            None => {
                if sel.is_empty() && ml.is_empty() {
                    return Vec::new();
                }
                let Some(c) = reborn_core::wire::selection_box_lights(scene, &self.wire_sel(), &self.as_box, &self.rest_boxes(), &self.more_lights) else { return Vec::new() };
                c
            }
        };
        let (dx, dy, dw, dh) = doc_rect();
        let st = self.wire_style();
        let pr = reborn_core::wire::Projector::new(&scene.camera, dw as usize, dh as usize).with_near(st.near.max(st.near_rel * scene.camera.position.length()));
        let pts: Vec<(i32, i32)> = corners.iter().filter_map(|c| pr.point(*c)).map(|(x, y)| (x.floor() as i32 + 1, y.floor() as i32 + 1)).collect();
        let Some(&(cx, cy)) = pts.iter().max_by_key(|p| (p.0, -p.1)) else { return Vec::new() };
        // A box wholly outside the view puts the column in the document's top left corner
        // (real/tab s1, s4: Sphere 1 and Mesh 1, both off the left edge at mid height, have it
        // 5 px in from the document's left and top). REBORN_CHIC_OFFVIEW: by the corner as for
        // any box.
        let off = !pts.is_empty() && !reborn_core::envflag::flag("REBORN_CHIC_OFFVIEW") && (pts.iter().all(|p| p.0 < 0) || pts.iter().all(|p| p.0 >= dw) || pts.iter().all(|p| p.1 < 0) || pts.iter().all(|p| p.1 >= dh));
        let (cx, cy) = (cx + dx, cy + dy);
        let mut names = vec!["attr", "family", "link", "target", "mat"];
        let first = sel.first().and_then(|&i| scene.objects.get(i));
        // Several meshes selected keep the edit chiclet: real duck's Mesh 2 and Mesh 1 together
        // show A, family, link, target, M, E, G, land (real/tab2 s4); with Sphere 1 added the E
        // is gone (s5). REBORN_EDIT_SINGLE: only for one object, as before.
        let meshes = sel.len() > 1 && !reborn_core::envflag::flag("REBORN_EDIT_SINGLE") && !reborn_core::envflag::flag("REBORN_NOMESHEDIT") && sel.iter().all(|&i| scene.objects.get(i).is_some_and(|o| matches!(o.shape, Shape::Mesh(_))));
        let meshes = (meshes && ml.is_empty()) || (sel.is_empty() && !ml.is_empty());
        if meshes || light.is_some() || (sel.len() == 1 && ml.is_empty() && first.is_some_and(|o| matches!(o.shape, Shape::Terrain(_) | Shape::Torus { .. }) || (matches!(&o.shape, Shape::Mesh(m) if m.primitive != Some("C3dPyramid") || reborn_core::envflag::flag("REBORN_PYR_EDIT")) && !reborn_core::envflag::flag("REBORN_NOMESHEDIT")))) {
            // (A pyramid has no Edit button: the duck with a new pyramid selected shows A,
            // the family, link, target and M only, real/nw_pyr s1. REBORN_PYR_EDIT: shown.)
            names.push("edit");
        }
        let g = sel.first().and_then(|&i| self.groups.get(i)).copied().unwrap_or(0);
        if sel.len() + ml.len() > 1 {
            let fg = sel.first().and_then(|&i| self.file_groups.get(i)).copied().unwrap_or(0);
            let whole = ml.is_empty() && ((g != 0 && sel.iter().all(|i| self.groups.get(*i) == Some(&g))) || (fg != 0 && sel.iter().all(|i| self.file_groups.get(*i) == Some(&fg))));
            // No group chiclet while a selected object is linked to a parent: real duck's
            // Sphere 1 (linked to Mesh 1) with the Water Plane, with the two meshes and with
            // everything shows none (real/tab s6, tab2 s5, keys s6), where Mesh 2 with the
            // Water Plane and Mesh 2 with Mesh 1, the parent, show it (real/marq s5, tab2 s4).
            // REBORN_GROUP_LINKED: shown all the same.
            let child = !reborn_core::envflag::flag("REBORN_GROUP_LINKED") && sel.iter().any(|&i| self.links.get(i).copied().flatten().and_then(|k| self.link_parent.get(k).copied().flatten()).is_some());
            if whole || !child {
                names.push(if whole { "ungroup" } else { "group" });
            }
        }
        let low = corners.iter().map(|c| c.y).fold(f32::MAX, f32::min);
        // With several objects selected the land chiclet goes by the first of them in the
        // scene's order, not by the lowest point of them all. Real duck: a new cube on the
        // ground with a second one raised four Page Ups has none, where the raised one alone
        // has it (real/sp11 s8, s6); both meshes, the sphere and two new cubes on the ground
        // have it (real/sp10 s5), the first being Mesh 1, off the ground.
        // REBORN_LAND_UNION: the lowest point of the whole selection, as before.
        let low = match (light.is_none() && sel.len() > 1 && !reborn_core::envflag::flag("REBORN_LAND_UNION")).then(|| sel.iter().copied().min()).flatten() {
            Some(first) => reborn_core::wire::selection_box_with(scene, &[first], &self.as_box, &self.rest_boxes()).map_or(low, |c| c.iter().map(|c| c.y).fold(f32::MAX, f32::min)),
            None => low,
        };
        // Real shows no land chiclet for new stones whose boxes reach 0.65, 0.85 and 1.37 Bryce
        // units under the ground (real/stone4, 7, 2), and one for two taller stones whose depth
        // was not read. The 1.5 unit tolerance is an assumption inside that evidence.
        // REBORN_LAND_EXACT: any depth.
        // Above the ground the same tolerance is assumed: real/olib2's Boolean Lesson #3 group box
        // stands 0.26 Bryce units up and has no land chiclet.
        let land_tol = if reborn_core::envflag::flag("REBORN_LAND_EXACT") { 1e-3 } else { 1.5 / 10.24 };
        if low > land_tol {
            names.push("land down");
        } else if low < -land_tol {
            names.push("land up");
        }
        let n = names.len() as i32;
        let x = if off { dx + 5 } else { (cx + 6).min(dx + dw - 20).max(dx + 3) };
        // Kept 5 px under the document's top: real duck's skull selected (real/selplain) has its
        // anchor corner 13 px above the view and the column's first chiclet at y 317, the
        // document's top + 5 (one capture). REBORN_CHIC_TOP2: 2 px, as before.
        let top = if reborn_core::envflag::flag("REBORN_CHIC_TOP2") { 2 } else { 5 };
        // The column is kept above the document's bottom as if it had seven buttons, however
        // few it shows: a new ground plane's five (real/ns_gn2) start 95 px above the bottom,
        // 28 px left under the last, where the corner would put them 9 px lower; raised by
        // Page Up the column follows the corner again, 17 px for the first half unit and 25 or
        // 26 for each one after (real/gp1, gp4). The umbrella group's seven end 2 px above the
        // bottom (above). Before, the room kept was that of the buttons shown.
        // REBORN_CHIC_CLAMPN: as before.
        let room = if reborn_core::envflag::flag("REBORN_CHIC_CLAMPN") { n } else { n.max(7) };
        let y = if off { dy + 5 } else { (cy + 1).min(dy + dh - 2 - 15 - (room - 1) * 13).max(dy + top) };
        let mut fam = if light.is_some() { [252, 239, 7] } else if let Some(p) = path { p.colour.unwrap_or([85, 85, 85]) } else { first.and_then(|o| o.wire).unwrap_or([85, 85, 85]) };
        // Objects of different families selected together: the swatch is (0, 1, 0) (real/marq s5,
        // the grey skull and the magenta water plane). REBORN_FAMILY_FIRST: the first one's.
        if light.is_none() && !reborn_core::envflag::flag("REBORN_FAMILY_FIRST") {
            let mut cols = sel.iter().filter_map(|&i| scene.objects.get(i)).map(|o| o.wire.unwrap_or([85, 85, 85])).chain(ml.iter().map(|l| l.wire.unwrap_or([252, 239, 7])));
            if sel.is_empty() {
                fam = ml.first().map_or(fam, |l| l.wire.unwrap_or([252, 239, 7]));
            }
            if let Some(c0) = cols.next() {
                if cols.any(|c| c != c0) {
                    fam = [0, 1, 0];
                }
            }
        }
        names.into_iter().enumerate().map(|(k, nm)| (nm, x, y + k as i32 * 13, fam)).collect()
    }

    /// Close the Family dialog on OK (every selected object takes the chosen family's colour) or
    /// Cancel; any other click just redraws.
    fn family_result(&mut self, r: matlab::LabResult) {
        match r {
            matlab::LabResult::Ok => {
                if let Some((f, _, _)) = self.family.take() {
                    self.checkpoint();
                    let c = f.colours[f.pick];
                    self.family_nums.insert(c, f.pick as u32);
                    for i in self.sel_all() {
                        if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) {
                            o.wire = Some(c);
                        }
                    }
                }
            }
            matlab::LabResult::Cancel => self.family = None,
            _ => {}
        }
        self.rendered = false;
        self.refresh();
    }

    /// A click on a chiclet: what Bryce opens or does for it.
    fn chiclet_click(&mut self, name: &str) {
        match name {
            // Link and target are dragged onto another object (real/link1, targ1): the press
            // alone only changes the status text. REBORN_NOLINKDRAG: inert, as before.
            "link" | "target" if !reborn_core::envflag::flag("REBORN_NOLINKDRAG") && !self.sel_all().is_empty() => {
                self.link_drag = Some((name == "target", None, false, (0, 0)));
            }
            "attr" => {
                let at = self.ws.chiclets.iter().find(|c| c.0 == "attr").map(|c| (c.1, c.2));
                self.open_attrs();
                if let Ok(mut g) = ATTR_AT.lock() {
                    *g = at;
                }
            }
            // The family chiclet opens the Family dialog beside it (real duck scene, new ellipsoid:
            // chiclet at (703, 517), dialog at (725, 529), the same offset as Object Attributes).
            "family" => {
                let at = self.ws.chiclets.iter().find(|c| c.0 == "family").map(|c| (c.1, c.2));
                let colour = self.selected.and_then(|i| self.scene_data.as_ref()?.objects.get(i)?.wire);
                if let (Some((x, y)), Some(f)) = (at, family::Family::open(&self.bryce, colour)) {
                    let (x, y) = ((x + 22).clamp(0, (ws_w() as i32 - family::W).max(0)), (y + 12).clamp(0, (ws_h() as i32 - family::H).max(0)));
                    self.family = Some((f, x, y));
                }
            }
            "mat" => {
                self.command_core("emat");
            }
            "edit" => {
                self.palette_action("edit object", 400, 300, false);
            }
            "group" => self.group_selected(true),
            "ungroup" => self.group_selected(false),
            "land down" | "land up" => self.land(),
            _ => {}
        }
        self.refresh();
    }

    fn ws_cursor(&self) -> (i32, i32) {
        if let Some(p) = SCRIPT_CURSOR.with(|c| c.get()) {
            return p;
        }
        if let Some(p) = SCRIPT_MOUSE.with(|c| c.get()) {
            return p;
        }
        let Some(win) = &self.window else { return (0, 0) };
        let _ = win;
        to_ws(self.cursor.0, self.cursor.1)
    }

    fn refresh(&mut self) {
        self.update_doc();
        // What a click changed puts the document's status text up over the button's help: real
        // duck, Next Keyframe clicked, reads "Mesh 2" / "1243 polygons" with the pointer still on
        // the button (real/kk4 s2). REBORN_HELP_STAYS: the help stays, as before.
        self.ws.help_under = !reborn_core::envflag::flag("REBORN_HELP_STAYS");
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Pick the object under a doc-view pixel.
    fn pick(&mut self, x: i32, y: i32) {
        self.pick_add(x, y, false, false)
    }

    /// Click in the document: select what's under the cursor; with `add` (shift) toggle it in the
    /// selection instead.
    fn pick_add(&mut self, x: i32, y: i32, add: bool, rect: bool) {
        let Some(scene) = &self.scene_data else { return };
        let (dx, dy, dw, dh) = doc_rect();
        let (u, v) = ((x - dx) as f32 / dw as f32 * 2.0 - 1.0, 1.0 - (y - dy) as f32 / dh as f32 * 2.0);
        let ray = scene.camera.ray(u, v, dw as f32 / dh as f32);
        let mut surf = scene.intersect(&ray);
        // In Solo mode what is not shown cannot be clicked: real duck with only a new sphere
        // shown, a click at (700, 400), on the hidden skull, deselects (real/sp12 s4).
        // REBORN_SOLO_PICKALL: everything can, as before.
        let shown = self.solo.as_ref().filter(|_| !reborn_core::envflag::flag("REBORN_SOLO_PICKALL"));
        if let Some(shown) = shown {
            let mut only = scene.clone();
            let keep: Vec<usize> = (0..scene.objects.len()).filter(|i| shown.contains(i)).collect();
            only.objects = keep.iter().map(|&i| scene.objects[i].clone()).collect();
            surf = only.intersect(&ray).map(|mut h| {
                h.obj = keep[h.obj];
                h
            });
        }
        let mut hit = surf.map(|h| h.obj);
        // A group is picked by its bounding box: real arrangingobjectscompleted, a click at screen
        // (760, 590), inside the umbrella group's box but 6 pixels off the pole and over the
        // terrain, selects the umbrella group. The nearest of the box and the surface under the
        // cursor wins. REBORN_NOBOXPICK: surfaces only.
        if !reborn_core::envflag::flag("REBORN_NOBOXPICK") {
            let mut best = surf.map_or(f32::MAX, |h| h.t);
            let first = scene.wire_only.len().saturating_sub(scene.group_boxes);
            for (b, &g) in scene.wire_only[first..].iter().zip(self.box_groups.iter()) {
                let (Some(x), true) = (&b.xform, g != 0) else { continue };
                let Some(member) = self.file_groups.iter().position(|&f| f == g) else { continue };
                if shown.is_some_and(|s| !s.contains(&member)) {
                    continue;
                }
                let (o, d) = (x.to_local * (ray.o - x.origin), x.to_local * ray.d);
                let (mut t0, mut t1) = (0.0f32, f32::MAX);
                for k in 0..3 {
                    if d[k].abs() < 1e-9 {
                        if o[k].abs() > 0.5 {
                            t0 = f32::MAX;
                        }
                        continue;
                    }
                    let (a, c) = ((-0.5 - o[k]) / d[k], (0.5 - o[k]) / d[k]);
                    t0 = t0.max(a.min(c));
                    t1 = t1.min(a.max(c));
                }
                if t0 <= t1 && t0 < best {
                    best = t0;
                    hit = Some(member);
                }
            }
        }
        if let Some(i) = hit {
            eprintln!("bryce-reborn: selected {}", scene.objects[i].name);
        }
        // A click on a path's line selects the path: real "Path 2", deselected, then clicked on
        // a node at (684, 477) shows it selected again (real/pathlib3 s10). Hit within 4 pixels
        // of its drawn centre line where no object is under the cursor: an assumption (one
        // capture, on the line). Not with Shift nor in Solo mode. REBORN_NOPATHPICK: paths
        // cannot be clicked.
        if hit.is_none() && !add && shown.is_none() && !self.rendered && !reborn_core::envflag::flag("REBORN_NOPATHPICK") && !self.path_lines.is_empty() {
            let st = self.wire_style();
            let pr = reborn_core::wire::Projector::new(&scene.camera, dw as usize, dh as usize).with_near(st.near.max(st.near_rel * scene.camera.position.length()));
            let (cx, cy) = ((x - dx) as f32, (y - dy) as f32);
            let near = |(ax, ay): (f32, f32), (bx, by): (f32, f32)| {
                let (vx, vy) = (bx - ax, by - ay);
                let l2 = vx * vx + vy * vy;
                let t = if l2 > 0.0 { (((cx - ax) * vx + (cy - ay) * vy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                let (px, py) = (ax + t * vx - cx, ay + t * vy - cy);
                px * px + py * py <= 16.0
            };
            let found = self.path_lines.iter().position(|pl| pl.points.windows(2).any(|s| pr.point(s[0]).zip(pr.point(s[1])).is_some_and(|(a, b)| near(a, b))));
            if let Some(k) = found {
                eprintln!("bryce-reborn: selected {}", self.path_lines[k].name);
                self.set_selection(Vec::new());
                self.sel_light = None;
                self.sel_path = Some(k);
                self.rendered = false;
                self.refresh();
                return;
            }
        }
        // A press on empty space starts a selection rectangle; the selection stays until the
        // button comes up (marquee_drop). REBORN_NOMARQUEE: it deselects at once, as before.
        if hit.is_none() && rect && !self.rendered && !reborn_core::envflag::flag("REBORN_NOMARQUEE") && (!add || !reborn_core::envflag::flag("REBORN_MARQUEE_NOSHIFT")) {
            self.marquee = Some(((x, y), false));
            self.marquee_xor = add;
            return;
        }
        // A click on a light selects it: real duck with two new radial lights in one place,
        // a click on them gives "Radial Light 1" (real/sp14 s10), the first. The light is hit
        // where the ray meets its box (a radial light: the ball in it), nearer than any object
        // under the cursor; that test is ours. Not with Shift (ours holds one selected light)
        // nor in Solo mode. REBORN_NOLIGHTPICK: lights cannot be clicked, as before.
        if !add && shown.is_none() && !self.rendered && !reborn_core::envflag::flag("REBORN_NOLIGHTPICK") {
            let mut best = surf.map_or(f32::MAX, |h| h.t);
            if hit.is_some() && surf.is_none() {
                best = 0.0;
            }
            let mut lit = None;
            for (k, l) in scene.lights.iter().enumerate() {
                if l.wire_hidden {
                    continue;
                }
                let t = light_hit(l, &ray);
                if let Some(t) = t.filter(|t| *t < best) {
                    best = t;
                    lit = Some(k);
                }
            }
            if let Some(k) = lit {
                self.select_light(k);
                self.rendered = false;
                return;
            }
        }
        let mut sel = if add { self.sel_all() } else { Vec::new() };
        match hit {
            Some(i) if sel.contains(&i) => sel.retain(|&k| k != i),
            Some(i) => sel.insert(0, i),
            None => {}
        }
        self.set_selection(sel);
        self.rendered = false;
        self.refresh();
    }

    fn marquee_move(&mut self, x: i32, y: i32) {
        let Some(((sx, sy), _)) = self.marquee else { return };
        let (dx, dy, dw, dh) = doc_rect();
        let (x, y) = (x.clamp(dx, dx + dw - 1), y.clamp(dy, dy + dh - 1));
        self.marquee = Some(((sx, sy), true));
        self.ws.marquee = Some((sx, sy, x, y));
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// The button comes up on a selection rectangle: the objects whose centres lie inside it
    /// become the selection; without a drag the click on empty space selects nothing. Real duck
    /// (real/marq, marq2), rectangles dragged from (400, 330): to (900, 700) selects the skull
    /// and the water plane ("2 objects"), to (1000, 500) the skull alone, to (1000, 470),
    /// (470, 400) and (430, 780) nothing, though the last three cross or lie inside the
    /// skull's lines and none encloses it.
    fn marquee_drop(&mut self) {
        let Some(((sx, sy), moved)) = self.marquee.take() else { return };
        let rect = self.ws.marquee.take();
        let mut sel = Vec::new();
        if let (true, Some((_, _, ex, ey)), Some(scene)) = (moved, rect, &self.scene_data) {
            let (dx, dy, dw, dh) = doc_rect();
            let st = self.wire_style();
            let pr = reborn_core::wire::Projector::new(&scene.camera, dw as usize, dh as usize).with_near(st.near.max(st.near_rel * scene.camera.position.length()));
            let (x0, x1, y0, y1) = (sx.min(ex), sx.max(ex), sy.min(ey), sy.max(ey));
            for (i, o) in scene.objects.iter().enumerate() {
                if self.obj_flags.get(&i).is_some_and(|f| f[0]) {
                    continue;
                }
                // The centre is the middle of the object's box (the skull's pivot lies 6 units
                // under it and would project to y 805, outside every rectangle that selected it).
                let c = match reborn_core::wire::selection_box_with(scene, &[i], &self.as_box, &[]) {
                    Some(b) => b.iter().copied().sum::<Vec3>() / 8.0,
                    None => o.xform.map_or(Vec3::ZERO, |x| x.origin),
                };
                let p = pr.point(c).map(|(px, py)| (px.floor() as i32 + dx, py.floor() as i32 + dy));
                if reborn_core::envflag::flag("REBORN_MARQUEEDEBUG") {
                    eprintln!("marquee {} centre {c:?} at {p:?}", o.name);
                }
                if p.is_some_and(|(px, py)| (x0..=x1).contains(&px) && (y0..=y1).contains(&py)) {
                    sel.push(i);
                }
            }
        }
        // With Shift the rectangle toggles what it covers: real duck with the skull selected,
        // Shift-drag from (400, 330) to (1000, 720) over the skull's and the water plane's
        // centres leaves "Water Plane 1" alone selected (real/marq3). A Shift-click on empty
        // space keeps the selection. REBORN_MARQUEE_NOSHIFT: no rectangle with Shift, as before.
        if self.marquee_xor {
            let mut cur = self.sel_all();
            for i in sel {
                match cur.iter().position(|&k| k == i) {
                    Some(k) => {
                        cur.remove(k);
                    }
                    None => cur.push(i),
                }
            }
            sel = cur;
        }
        self.set_selection(sel);
        self.rendered = false;
        self.refresh();
    }

    /// Create palette: add a primitive at the origin, resting on the ground, as Bryce does.
    /// The Surface / Volume menu of a plane icon. The original opens it under the pointer when
    /// the water, cloud or ground plane icon is held (createpalette.dat holds the two items;
    /// real/sl_hold, sl_t: not after a 0.05 s press, open after 0.15 s and longer ones, and it
    /// stays open when the button is let go). "Surface" makes the plane a click makes;
    /// "Volume" a slab (`create`). It opens ten ticks after the press (`plane_hold_due`).
    /// REBORN_NOSLABMENU: a press makes the plane at once.
    /// A plane icon clicked (let go before its menu opened): see the release handler.
    fn plane_click(&mut self, name: &str) {
        if (self.ws.alt || self.modifiers.alt_key()) && !reborn_core::envflag::flag("REBORN_NOALTSLAB") {
            self.create(&name.replace(" plane", " slab"));
        } else {
            self.create(name);
        }
    }

    fn plane_menu(&mut self, name: &str, x: i32, y: i32) {
        self.popup = Some((format!("plane kind {name}"), vec!["Surface".into(), "Volume".into()], x, y));
        self.popup_ticks.clear();
        self.popup_sub = None;
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// When a plane icon pressed at `press` opens its menu. Bryce 3D.exe 0x40b910 (gdb: the
    /// menu's CreatePopupMenu at 0x4fc6ce is reached from 0x40b9cd, real/hbt) starts a tick
    /// timer at the press, ticks being timeGetTime() x 3 / 50 (sixtieths of a second, whole),
    /// and loops while fewer than 10 have passed (0x40b980, 0x40b9a5: cmp eax, 0xa): the
    /// button let go in the loop makes the plane (0x40ba28), the tenth tick opens the menu
    /// (0x40ba90). So between 150 and 167 ms, by where the press falls in a tick; the clock
    /// here counts from the program's start, the original's from the system's.
    /// REBORN_PLANE_HOLD_MS=<ms>: a fixed time (ours was 100).
    fn plane_hold_due(press: std::time::Instant) -> std::time::Instant {
        if let Some(ms) = std::env::var("REBORN_PLANE_HOLD_MS").ok().and_then(|v| v.parse().ok()) {
            return press + std::time::Duration::from_millis(ms);
        }
        static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let epoch = *EPOCH.get_or_init(|| press - std::time::Duration::from_millis(1000));
        let ms0 = press.saturating_duration_since(epoch).as_millis() as u64;
        let tick = ms0 * 3 / 50 + 10;
        epoch + std::time::Duration::from_millis((tick * 50).div_ceil(3))
    }

    fn create(&mut self, name: &str) -> bool {
        use reborn_core::glam::{Mat3, Vec3};
        use reborn_core::scene::{Object, Shape, Xform};
        // "Volume" from a plane icon's menu (`plane_menu`): the original makes a C3dSlab where
        // "Surface" makes a C3dPlane (Bryce 3D.exe 0x4148b7, 0x414918, 0x414979: the menu's
        // choice, the command's word 8, picks 0x419ad0 / 0x419c80 / 0x419e30 over the plane
        // routines; gdb with "Volume" chosen in the menu reads 1 there, real/sw_wat). The slab's
        // saved record is the plane's but for its class, its name "Slab 1" and its height: the
        // same first matrix, family, colour and material (real/sv_wat, sv_cld, sv_gnd against
        // ns_wa2, ns_cld, ns_gn2). It is 2 thick: the water slab's top is where the water
        // plane lies (centre 0), the ground slab's too (centre -0.9990234375, the constant at
        // 0x621858), and the cloud slab's bottom (centre 5); each raised by the same
        // rand() / 32767 thousandths as a plane.
        let slab = matches!(name, "water slab" | "cloud slab" | "ground slab");
        let name = match name {
            "water slab" => "water plane",
            "cloud slab" => "cloud plane",
            "ground slab" => "ground plane",
            n => n,
        };
        if matches!(name, "radial light" | "spotlight" | "square spotlight" | "parallel light") {
            if self.scene_data.is_none() {
                self.create("ground plane");
            }
            // The new light is the selection: real duck, a radial light made while a new stone
            // is selected, shows the light selected and the stone in its family colour
            // (real/sp13 s2). Ours left the stone selected. REBORN_LIGHT_KEEPSEL: as before.
            if !reborn_core::envflag::flag("REBORN_LIGHT_KEEPSEL") {
                self.set_selection(Vec::new());
            }
            let scene = self.scene_data.as_mut().unwrap();
            // Bryce places new lights above the origin, white, intensity 5.
            // Spotlights start pointing straight down, as in Bryce.
            let cone = matches!(name, "spotlight" | "square spotlight").then(|| (Mat3::IDENTITY, name == "square spotlight"));
            // Parallel lights shine straight down by default, like Bryce's. Real duck saved with a new one
            // (real/par_s): C3dCubeLight "Parallel Light 1", intensity 5, flags 0x1100 (falloff 1/(d + 1)),
            // matrix twice the identity at (0, 3.25, 0).
            let parallel = (name == "parallel light").then_some(Vec3::NEG_Y);
            let kind = match name {
                "radial light" => reborn_core::scene::LightKind::Radial,
                "spotlight" => reborn_core::scene::LightKind::Spot,
                "square spotlight" => reborn_core::scene::LightKind::SquareSpot,
                _ => reborn_core::scene::LightKind::Parallel,
            };
            // A new square spotlight or parallel light sits a quarter unit higher than the others: real
            // duck (fitprobe8.sh) has them at (0, 3.25, 0), radial and spotlights at (0, 3, 0).
            // REBORN_LIGHT_SAMEY: all at y 3, as before.
            let y = if matches!(kind, reborn_core::scene::LightKind::SquareSpot | reborn_core::scene::LightKind::Parallel) && !reborn_core::envflag::flag("REBORN_LIGHT_SAMEY") { 3.25 } else { 3.0 };
            // Every new light has the record flags 0x1100, which load as falloff 3: real duck
            // saved with a new radial light and with a new spotlight (real/rad_s, spot_s), as
            // with a parallel one (real/par_s). The saved radial scene opened in ours is the
            // original's screen to the pixel, where a radial light made in ours with falloff 1
            // left the small preview 352 pixels off (about 9 levels brighter on the skull).
            // REBORN_LIGHT_FALLOFF1: falloff 1 for all but parallel lights, as before.
            let new_falloff = if reborn_core::envflag::flag("REBORN_LIGHT_FALLOFF1") && !(parallel.is_some() && reborn_core::scene::parallel_columns()) { 1 } else { 3 };
            // A new spotlight's beam is shaped from its cone's apex, one unit above the light's
            // centre, as a spotlight read from a file is (br3.rs: the light at the record's
            // centre, the beam from centre + matrix * (0, 1, 0)). Real duck saved with a new
            // spotlight (real/spot_s) holds the identity at (0, 3, 0), softness 0, and opened in
            // ours it is the original's screen to the pixel; one made in ours, its beam shaped
            // from the centre, lit a smaller patch of the small preview (12 pixels off).
            // REBORN_SPOT_NOAPEX: from the centre, as before.
            let new_apex = (kind == reborn_core::scene::LightKind::Spot && !reborn_core::envflag::flag("REBORN_SPOT_NOAPEX")).then(|| Vec3::new(0.0, y + 1.0, 0.0));
            // A new square spotlight is held as one read from a file is: twice the identity at
            // its centre, the beam shaped from the pyramid's apex one unit above (real/sq_s, the
            // record the original saves for it; see br3.rs and `Light::beam_at`). Ours shaped
            // it from the centre, with a soft edge. REBORN_SQSPOT_CENTRE: as before.
            let sq_apex = kind == reborn_core::scene::LightKind::SquareSpot && reborn_core::wire::square_lights() && !reborn_core::envflag::flag("REBORN_SQSPOT_CENTRE");
            let cone = if sq_apex { Some((Mat3::from_diagonal(Vec3::splat(0.5)), true)) } else { cone };
            self.light_pos.resize(scene.lights.len(), None);
            self.light_pos.push(Some(scene.objects.len()));
            self.light_file.resize(scene.lights.len(), None);
            self.light_file.push(None);
            self.sel_light = Some(scene.lights.len());
            // Named as the original names it, numbered like new objects: a new radial light in
            // real duck reads "Radial Light 1" / "256 polygons" (real/sp13 s2); the other three
            // names are docwindow.dat's (scene.rs, LightKind). Ours left the name empty and
            // showed the scene's counts. REBORN_LIGHT_NONAME: empty, as before.
            let label = match kind {
                reborn_core::scene::LightKind::Radial => "Radial Light",
                reborn_core::scene::LightKind::Spot => "Spotlight",
                reborn_core::scene::LightKind::SquareSpot => "Square Spotlight",
                reborn_core::scene::LightKind::Parallel => "Parallel Light",
            };
            let lname = if reborn_core::envflag::flag("REBORN_LIGHT_NONAME") { String::new() } else { format!("{label} {}", scene.lights.iter().filter(|l| l.name.starts_with(label)).count() + 1) };
            scene.light_made.push((scene.lights.len(), scene.objects.len()));
            scene.lights.push(reborn_core::scene::Light { moved: None, relit: false, name: lname, off: false, no_shadow: false, position: Vec3::new(0.0, y, 0.0), color: Vec3::ONE, intensity: if parallel.is_some() && !reborn_core::scene::parallel_columns() { 0.5 } else { 5.0 }, cone, parallel, softness: 0.0, falloff: new_falloff, gel: None, visible: None, apex: if sq_apex { Some(Vec3::new(0.0, y + 1.0, 0.0)) } else { new_apex }, mat: None, mat_frame: if sq_apex { (Mat3::from_diagonal(Vec3::splat(2.0)), Vec3::new(0.0, y, 0.0)) } else { (reborn_core::glam::Mat3::IDENTITY, Vec3::ZERO) }, wire: None, wire_hidden: false, kind, edge: [0.0; 2] });
            self.rendered = false;
            self.refresh();
            return true;
        }
        let mut stone_at = None;
        // The session generator's four draws for a new stone's shape were taken where it was made.
        let mut stone_stepped = false;
        let (shape, scale) = match name {
            "sphere" => (Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, Vec3::splat(2.0)),
            // Upright, 1 x 2 x 1: real duck scene, the Create palette's ellipsoid selected right after the
            // click has a box 143 px across its diagonal (side 101) and 203 px tall, base on the ground.
            // REBORN_OLDELLIPSOID: lying along x, as before.
            "ellipsoid" => (Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, if reborn_core::envflag::flag("REBORN_OLDELLIPSOID") { Vec3::new(4.0, 2.0, 2.0) } else { Vec3::new(2.0, 4.0, 2.0) }),
            "squashed sphere" => (Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, Vec3::new(2.0, 1.0, 2.0)),
            // Bryce's cube spans ±0.25 of its record rows (see br3.rs): same world size as before.
            // A new cube is 2 x 2 x 2 resting on the ground like the other primitives (real duck scene:
            // its box sits on the grid; ours, a half-size cube scaled 4, hung one unit above it and
            // would have read Size 40.96). REBORN_OLDCUBE: as before.
            "cube" if !reborn_core::envflag::flag("REBORN_OLDCUBE") => (Shape::Cube { min: Vec3::splat(-0.5), max: Vec3::splat(0.5) }, Vec3::splat(2.0)),
            "brickoid" | "stretched cube" if !reborn_core::envflag::flag("REBORN_OLDCUBE") => (Shape::Cube { min: Vec3::splat(-0.5), max: Vec3::splat(0.5) }, Vec3::new(4.0, 2.0, 2.0)),
            "cube" => (Shape::Cube { min: Vec3::splat(-0.25), max: Vec3::splat(0.25) }, Vec3::splat(4.0)),
            "brickoid" | "stretched cube" => (Shape::Cube { min: Vec3::splat(-0.25), max: Vec3::splat(0.25) }, Vec3::new(8.0, 4.0, 4.0)),
            "cylinder" => (Shape::Cylinder, Vec3::splat(2.0)),
            "squashed cylinder" => (Shape::Cylinder, Vec3::new(2.0, 1.0, 2.0)),
            "stretched cylinder" => (Shape::Cylinder, Vec3::new(2.0, 4.0, 2.0)),
            "cone" => (Shape::Cone, Vec3::splat(2.0)),
            "squashed cone" => (Shape::Cone, Vec3::new(2.0, 1.0, 2.0)),
            "stretched cone" => (Shape::Cone, Vec3::new(2.0, 4.0, 2.0)),
            "torus" => {
                let t: Vec<f32> = std::env::var("REBORN_TORUS").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
                // A new torus stands on the ground with its hole along z, 2 x 2 x 0.5: ring 0.375 and
                // tube 0.125 of its unit box put all eight corner handles, the face handles and the
                // chiclets on the real ones (duck scene; document difference 15.4 lying flat as before,
                // 9.4 upright with the old 0.36 / 0.14, 6.7 now, the rest being wire density).
                // REBORN_TORUS=<ring>,<tube> and REBORN_TORUS_ROT=none|z for other shapes.
                (Shape::Torus { ring: t.first().copied().unwrap_or(0.375), tube: t.get(1).copied().unwrap_or(0.125) }, Vec3::splat(2.0))
            }
            // The palette's "tuboid" is a cylinder lying along x (real/ns_lcy: "Cylinder 1").
            "tuboid" if !reborn_core::envflag::flag("REBORN_NEW_OLDSHAPES") => (Shape::Cylinder, Vec3::splat(2.0)),
            "tuboid" => (Shape::Torus { ring: 0.4, tube: 0.1 }, Vec3::splat(2.0)),
            // (An infinite slab is a cube without end across x and z, as br3 reads a C3dSlab.)
            "ground plane" | "water plane" | "cloud plane" if slab => (Shape::Cube { min: Vec3::new(-1.0e4, -0.5, -1.0e4), max: Vec3::new(1.0e4, 0.5, 1.0e4) }, Vec3::ONE),
            "ground plane" | "water plane" | "cloud plane" => (Shape::Plane { y: 0.0 }, Vec3::ONE),
            "terrain" => {
                let seed = self.scene_data.as_ref().map_or(1, |s| s.objects.len() as u64 + 1);
                let mut field = reborn_core::terrain::HeightField::fractal(128, seed, 0.4, 3.0);
                // A new terrain in real Bryce is one massif rising from a flat base at the ground, in
                // a box 8 x 2 x 8 (duck scene: box corners (910, 602) / (910, 704) where our 3-high
                // box had (910, 554) / (910, 702)). The relief itself is random in both; ours is the
                // fractal faded to nothing toward the edges. REBORN_OLDTERRAIN: the old 8 x 3 x 8 slab.
                let old = reborn_core::envflag::flag("REBORN_OLDTERRAIN");
                // The relief is the original's own: its generator, ported
                // (terrain::HeightField::bryce_new), fed by the C library's rand() as the
                // session has it, so the first terrain of a session is the one the original
                // makes first (real/ns_ter: every height the same). Its record's matrix is
                // diag(7.998750195281986, 1.9999993896393107, 7.998750195281986) about
                // (0, 1, 0) and its clip range -0.00001..1.00001. Before, a fractal of ours
                // faded toward the edges. REBORN_TERRAIN_OURS: that one.
                let ours = old || reborn_core::envflag::flag("REBORN_TERRAIN_OURS");
                if !ours {
                    let h = reborn_core::terrain::HeightField::bryce_new(&mut msvc_rand);
                    field = reborn_core::terrain::HeightField { res: 128, h: h.iter().map(|&v| v as f32 / 65535.0).collect() };
                } else if !old {
                    let n = field.res;
                    let mut top = 1e-6f32;
                    for j in 0..n {
                        for i in 0..n {
                            let (u, v) = (i as f32 / (n - 1) as f32 * 2.0 - 1.0, j as f32 / (n - 1) as f32 * 2.0 - 1.0);
                            let r = (u * u + v * v).sqrt().min(1.0);
                            let fall = 1.0 - r * r * (3.0 - 2.0 * r);
                            let h = &mut field.h[j * n + i];
                            *h = (*h * fall * 1.5 - 0.2).max(0.0);
                            top = top.max(*h);
                        }
                    }
                    field.h.iter_mut().for_each(|h| *h /= top);
                }
                let mut ts = reborn_core::scene::TerrainShape::new(field, Vec3::splat(-0.5), Vec3::ONE);
                if ours {
                    (Shape::Terrain(ts), Vec3::new(8.0, if old { 3.0 } else { 2.0 }, 8.0))
                } else {
                    ts.clip = (-1e-5, 1.00001);
                    (Shape::Terrain(ts), Vec3::new(7.998_750_2, 1.999_999_4, 7.998_750_2))
                }
            }
            "2d Hdisk" => (Shape::Disk, Vec3::new(2.0, 1.0, 2.0)),
            "2d Hface" => (Shape::Square, Vec3::new(2.0, 1.0, 2.0)),
            "2d Vdisk" | "2d Vface" | "2d pict" => {
                // Standing faces: the flat shape turned up to face the default camera.
                let sh = if name == "2d Vdisk" { Shape::Disk } else { Shape::Square };
                (sh, Vec3::new(2.0, 1.0, 2.0))
            }
            "stone" => {
                let seed = self.scene_data.as_ref().map_or(1, |s| s.objects.len() as u64 * 7919 + 3);
                if reborn_core::envflag::flag("REBORN_OLDSTONE") {
                    (Shape::Mesh(std::sync::Arc::new(reborn_core::mesh::stone(seed))), Vec3::splat(2.0))
                } else {
                    // The original's own stone where its builder is ported (`mesh::bryce_stone`,
                    // docs/re-notes/stone.md): the session generator's four draws (the base
                    // type and the segment count) and the C library's rand() for the rest, so
                    // the first stone of a session whose generator starts as the original's
                    // did is the original's, vertex for vertex: both base types, the cube
                    // (real/ns_sto, st_2, st_3: 73 vertices, 142 faces) and the globe (real/st_1,
                    // st_4: 340 vertices, 676 faces), each a first stone of a session of the
                    // original. Ours' lump only where Axiom.dll or the noise table cannot be
                    // read. REBORN_STONE_OURS: always ours.
                    let mut made = None;
                    if !reborn_core::envflag::flag("REBORN_STONE_OURS") && !reborn_core::envflag::flag("REBORN_STONE_HASHPICK") {
                        let g = AXIOM.with(|a| {
                            let mut a = a.borrow_mut();
                            if a.is_none() {
                                *a = reborn_core::axiom_rng::AxiomRng::from_dll(&self.bryce.join("Axiom.dll"), *RNG_SEED.get_or_init(time_get_time));
                            }
                            a.as_mut().map(|r| [r.step(), r.step(), r.step(), r.step()])
                        });
                        if let (Some(g), Some(pm)) = (g, reborn_core::bnoise::Perm::shared()) {
                            stone_stepped = true;
                            // REBORN_STONE_SHAPE=<base type>,<segments>: those instead of the
                            // generator's (to replay a session whose start time is not known).
                            let forced: Option<(u32, i32)> = std::env::var("REBORN_STONE_SHAPE").ok().and_then(|v| { let mut i = v.split(','); Some((i.next()?.parse().ok()?, i.next()?.parse().ok()?)) });
                            made = match forced {
                                Some((ty, seg)) => reborn_core::mesh::bryce_stone_of(ty, seg, &mut msvc_rand, pm),
                                None => reborn_core::mesh::bryce_stone(g, &mut msvc_rand, pm),
                            };
                            if reborn_core::envflag::flag("REBORN_STONE_LOG") {
                                eprintln!("stone draws {g:?}: {}", made.as_ref().map_or("ours".to_string(), |m| format!("the original's, {} vertices {} faces", m.0.verts.len(), m.0.tris.len())));
                            }
                        }
                    }
                    let (mut m, size, at) = made.unwrap_or_else(|| reborn_core::mesh::stone_placed(seed));
                    // Marked as a stone for the selection palette (`sel_type_of`).
                    m.primitive = Some("stone");
                    stone_at = Some(at);
                    (Shape::Mesh(std::sync::Arc::new(m)), size)
                }
            }
            // The original's new lattice is its new terrain's height field (the same generator,
            // 0x41a3eb calls 0x555800) with the lattice word set and the lower clip altitude
            // 0.03 (0x41a3fc: the double 0x3f9eb851eb851eb8 at object +0xb50): the surface above
            // 0.03 and its mirror image below, in a 2 x 2 x 2 box about (0, 1, 0), named
            // "Lattice 1", 32768 polygons (real/ns_sym: M1 diag(1 / 64.01, 1 / 65535, 1 / 64.01),
            // M2 the identity). Before, a mesh of ours 8 x 3 x 8. REBORN_OLDLATTICE: that one.
            "sym lattice" if !reborn_core::envflag::flag("REBORN_OLDLATTICE") => {
                let h = reborn_core::terrain::HeightField::bryce_new(&mut msvc_rand);
                let field = reborn_core::terrain::HeightField { res: 128, h: h.iter().map(|&v| v as f32 / 65535.0).collect() };
                let k = (64.0f64 / 64.01) as f32;
                let ky = (0.5 * 65535.0 * reborn_core::br3::LATTICE_M1Y) as f32;
                let mut ts = reborn_core::scene::TerrainShape::new(field, Vec3::new(-0.5 * k, 0.0, -0.5 * k), Vec3::new(k, ky, k));
                ts.mirror = true;
                ts.clip = (0.03, 1.00001);
                (Shape::Terrain(ts), Vec3::splat(2.0))
            }
            "sym lattice" => {
                let seed = self.scene_data.as_ref().map_or(1, |s| s.objects.len() as u64 + 11);
                let field = reborn_core::terrain::HeightField::fractal(64, seed, 0.4, 3.0);
                (Shape::Mesh(std::sync::Arc::new(reborn_core::mesh::sym_lattice(&field))), Vec3::new(8.0, 3.0, 8.0))
            }
            "pyramid" | "squashed pyramid" | "stretched pyramid" => {
                // Square pyramid in the unit cube (`mesh::pyramid`).
                let sc = match name {
                    "squashed pyramid" => Vec3::new(2.0, 1.0, 2.0),
                    "stretched pyramid" => Vec3::new(2.0, 4.0, 2.0),
                    _ => Vec3::splat(2.0),
                };
                (Shape::Mesh(std::sync::Arc::new(reborn_core::mesh::pyramid(0.5))), sc)
            }
            _ => return false,
        };
        if self.scene_data.is_none() {
            // New document: Bryce's factory camera at (-10, 3, 10), level, facing the origin.
            let mut sc = reborn_core::presets::classic();
            sc.objects.clear();
            let pos = Vec3::new(-10.0, 3.0, 10.0);
            sc.camera = reborn_core::scene::Camera::look(pos, pos + Vec3::new(1.0, 0.0, -1.0).normalize(), 60.0);
            sc.camera.fov_horizontal = true;
            self.scene_data = Some(sc);
        }
        // The stretched, squashed and lying variants as the original makes them: the columns of
        // the new record's first matrix and its centre's height, read from the duck saved by
        // the original right after each Create click (real/ns_ssp, ns_lcy, ns_tcy, ns_scy,
        // ns_tcu, ns_scu, ns_tpy, ns_spy, ns_tco, ns_sco; the second matrix is the identity in
        // each). A sphere, cylinder or cone is 2 across at a unit matrix, a cube or pyramid 1.
        // So the squashed sphere is 2 x 1 x 2 with its poles along z, the "tuboid" a cylinder
        // 4 long along x and 0.5 thick, the stretched cylinder 2 x 4 x 1, the squashed one
        // 2 x 0.5 x 2, the stretched cube and pyramid 1 x 4 x 2, the brickoid 0.5 x 0.5 x 2,
        // the squashed pyramid 2 x 0.5 x 2, the stretched cone 1 x 4 x 2 and the squashed
        // cone 4 long lying along z, 1 across. Before, each was the plain shape scaled
        // (2, 1, 2) or (2, 4, 2) ((4, 2, 2) for the cubes) and the tuboid a thin torus.
        // REBORN_NEW_OLDSHAPES: as before.
        let exact: Option<([[f32; 3]; 3], f32)> = if reborn_core::envflag::flag("REBORN_NEW_OLDSHAPES") {
            None
        } else {
            let d = |x: f32, y: f32, z: f32| [[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]];
            match name {
                "squashed sphere" => Some(([[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 0.5, 0.0]], 0.5)),
                // (With the rounding the original's turn leaves in it: its box dips 2.07e-13
                // under the ground, which makes its lower handles rings; `wire.rs`.)
                "tuboid" => Some(([[-2.586_819_6e-14, 0.25, 0.0], [-2.0, -2.069_455_7e-13, 0.0], [0.0, 0.0, 0.25]], 0.25)),
                "stretched cylinder" => Some((d(1.0, 2.0, 0.5), 2.0)),
                "squashed cylinder" => Some((d(1.0, 0.25, 1.0), 0.25)),
                "stretched cube" => Some((d(1.0, 4.0, 2.0), 2.0)),
                "brickoid" => Some((d(0.5, 0.5, 2.0), 0.25)),
                "stretched pyramid" => Some((d(1.0, 4.0, 2.0), 2.0)),
                "squashed pyramid" => Some((d(2.0, 0.5, 2.0), 0.25)),
                "stretched cone" => Some((d(0.5, 2.0, 1.0), 2.0)),
                "squashed cone" => Some(([[0.5, 0.0, 0.0], [0.0, 0.0, -2.0], [0.0, 0.5, 0.0]], 0.5)),
                // Planes and 2D shapes likewise (real/ns_wa2, ns_gn2, ns_cld, ns_hdk, ns_hfa,
                // ns_vdk, ns_vfa): a water plane at height 1 and a cloud plane at 4, both
                // (0.4, 1, 0.4); a ground plane at 1/1024, (0.8, 1, 0.8); the flat disk and face
                // a unit matrix at 0.25; the standing ones turned up (local y to -z) at 1.
                // Before: the water plane at 0.2, the cloud plane at 12, the ground plane at 0,
                // all at a unit matrix; the flat shapes at 0.01.
                "water plane" => Some((d(0.4, 1.0, 0.4), 1.0)),
                "cloud plane" => Some((d(0.4, 1.0, 0.4), 4.0)),
                "ground plane" => Some((d(0.8, 1.0, 0.8), 1.0 / 1024.0)),
                "2d Hdisk" | "2d Hface" => Some((d(1.0, 1.0, 1.0), 0.25)),
                "2d Vdisk" | "2d Vface" => Some(([[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]], 1.0)),
                _ => None,
            }
        };
        let exact_m = exact.map(|(c, _)| {
            let f = if matches!(name, "stretched cube" | "brickoid" | "stretched pyramid" | "squashed pyramid") { 1.0 } else { 2.0 };
            Mat3::from_cols(Vec3::from(c[0]), Vec3::from(c[1]), Vec3::from(c[2])) * f
        });
        let scene = self.scene_data.as_mut().unwrap();
        let y = match name {
            "2d Hdisk" | "2d Hface" => 0.01,
            "2d Vdisk" | "2d Vface" | "2d pict" => 1.0,
            "sym lattice" if !reborn_core::envflag::flag("REBORN_OLDLATTICE") => 1.0,
            "sym lattice" => 1.5,
            "water plane" => 0.2,
            "cloud plane" => 12.0,
            _ if matches!(shape, Shape::Plane { .. }) => 0.0,
            // A stone's box sits where its lump puts it (mesh::stone_placed).
            "stone" if stone_at.is_some() => stone_at.map_or(0.0, |a: Vec3| a.y),
            // REBORN_OLDSTONE: resting on the ground on its own lowest point.
            "stone" => match reborn_core::wire::local_bounds(&shape) {
                Some((lo, _)) => -lo.y * scale.y,
                None => scale.y * 0.5,
            },
            // The original's new terrain is centred at height 1 exactly (real/ns_ter).
            "terrain" if !reborn_core::envflag::flag("REBORN_OLDTERRAIN") && !reborn_core::envflag::flag("REBORN_TERRAIN_OURS") => 1.0,
            _ => scale.y * 0.5,
        };
        let y = exact.map_or(y, |e| e.1);
        let y = match name {
            "water plane" if slab && exact.is_some() => 0.0,
            "cloud plane" if slab && exact.is_some() => 5.0,
            "ground plane" if slab && exact.is_some() => -0.9990234375,
            _ => y,
        };
        // A new plane is raised by rand() / 32767 thousandths of a unit, so that two of them
        // never lie in one another: Bryce 3D.exe 0x4196aa..0x4196d1 (the C library's rand()
        // times 3.0518509e-5 times -0.001, taken from the height). The first plane of a session
        // gets rand() = 41: the original's saved heights are 1.0000012512588885,
        // 4.0000012512588885 and 0.000977813758888516 = 1/1024 + 1.2512588885e-6 (real/ns_wa2,
        // ns_cld, ns_gn2). Ours keeps the same generator from the same start (seed 1); what
        // else in the original draws from it during a session is not known.
        // REBORN_PLANE_NOJITTER: the plain height.
        let mut y64 = y as f64;
        let y = if exact.is_some() && matches!(name, "water plane" | "cloud plane" | "ground plane") && !reborn_core::envflag::flag("REBORN_PLANE_NOJITTER") {
            y64 += msvc_rand() as f64 * 3.051850947599719e-05 * 0.001;
            y64 as f32
        } else {
            y
        };
        // The first matrix of the original's own new object of each kind, as its saved record
        // has it (real/ns_*, sv_*: the second matrix is the identity in all of them): the
        // table above in doubles, with the rounding the original's quarter turns leave in the
        // turned ones.
        let made_m1: Option<[f64; 9]> = {
            const E: f64 = -2.5868196473766147e-14;
            let dec = |v: f32| format!("{v}").parse::<f64>().unwrap_or(v as f64);
            match name {
                "squashed sphere" => Some([1.0, 0.0, 0.0, 0.0, 4.0 * E, -1.0, 0.0, 0.5, 2.0 * E]),
                "squashed cone" => Some([0.5, 0.0, 0.0, 0.0, 8.0 * E, -2.0, 0.0, 0.5, 2.0 * E]),
                "2d Vdisk" | "2d Vface" => Some([1.0, 0.0, 0.0, 0.0, 4.0 * E, -1.0, 0.0, 1.0, 4.0 * E]),
                "tuboid" => Some([E, 0.25, 0.0, -2.0, 8.0 * E, 0.0, -0.0, 0.0, 0.25]),
                "torus" => Some([0.25, 0.0, 0.0, 0.0, E, -0.25, 0.0, 0.25, E]),
                // (real/ns_sph2: a new sphere, centre (0, 1, 0).)
                "sphere" | "cone" | "cylinder" => Some([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]),
                // (real/famsave, ns_ell2: the duck with a new ellipsoid, centre (0, 2, 0).)
                "ellipsoid" => Some([1.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0]),
                "cube" | "pyramid" => Some([2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0]),
                _ => exact.map(|(c, _)| [dec(c[0][0]), dec(c[0][1]), dec(c[0][2]), dec(c[1][0]), dec(c[1][1]), dec(c[1][2]), dec(c[2][0]), dec(c[2][1]), dec(c[2][2])]),
            }
        };
        // Bryce names a new object after its class: a new ellipsoid in the duck scene, which has one
        // sphere, is "Sphere 2" (real Object Attributes capture). REBORN_OLDNAMES: the palette name.
        // Likewise "Pyramid 1", "Cone 1" and "Cylinder 1" (real captures real/new_*); the variants of
        // each palette class and Cube and Torus follow the same pattern but are not captured.
        let label = if reborn_core::envflag::flag("REBORN_OLDNAMES") {
            name
        } else {
            match name {
                "sphere" | "ellipsoid" | "squashed sphere" => "Sphere",
                "cylinder" | "squashed cylinder" | "stretched cylinder" => "Cylinder",
                "cone" | "squashed cone" | "stretched cone" => "Cone",
                "pyramid" | "squashed pyramid" | "stretched pyramid" => "Pyramid",
                "cube" | "brickoid" | "stretched cube" => "Cube",
                // "Plane 2" for any of the three planes in the duck, which has a Water Plane 1;
                // "2D Disk 1" and "2D Face 1" (real/nw_wat, nw_hdk, nw_hfa status lines and the
                // saved records' names). REBORN_NEW_OLDSHAPES: the palette names, as before.
                "ground plane" | "water plane" | "cloud plane" if exact.is_some() && slab => "Slab",
                "ground plane" | "water plane" | "cloud plane" if exact.is_some() => "Plane",
                "2d Hdisk" | "2d Vdisk" if exact.is_some() => "2D Disk",
                "2d Hface" | "2d Vface" if exact.is_some() => "2D Face",
                // The 2D Picture icon's object is "2D Face 1" too (real/pict_ok s2).
                // REBORN_2DPICT_OLDNAME: "2d pict", as before.
                "2d pict" if !reborn_core::envflag::flag("REBORN_2DPICT_OLDNAME") => "2D Face",
                "tuboid" if exact.is_some() => "Cylinder",
                "torus" | "tuboid" => "Torus",
                // "Stone 1" in the real status line and Object Attributes (real/stone2..8).
                "stone" => "Stone",
                // "Terrain 1" in the real status line and the saved record (real/ns_ter).
                // REBORN_TERRAIN_LOWER: "terrain", as before.
                "terrain" if !reborn_core::envflag::flag("REBORN_TERRAIN_LOWER") => "Terrain",
                // "Lattice 1" (real/ns_sym). REBORN_OLDLATTICE: "sym lattice".
                "sym lattice" if !reborn_core::envflag::flag("REBORN_OLDLATTICE") => "Lattice",
                n => n,
            }
        };
        let n = scene.objects.iter().filter(|o| o.name.starts_with(label)).count() + 1;
        // Planes count by kind, not by name: the duck's one plane is "Water Plane 1".
        let n = if label == "Plane" { scene.objects.iter().filter(|o| matches!(o.shape, Shape::Plane { .. })).count() + 1 } else { n };
        // Preferences ▸ Create objects in view: centre new objects where the camera looks.
        let n = if label == "Slab" { scene.objects.iter().filter(|o| matches!(o.shape, Shape::Cube { min, .. } if min.x <= -1000.0)).count() + 1 } else { n };
        // The number never goes back while the document is open: in a new document an
        // ellipsoid made, undone and made again is "Sphere 2", and after Sphere 1 and 2, with
        // Sphere 2 deleted, the next is "Sphere 3" and the one after "Sphere 4" (real/keyind2 s3,
        // real/names1). REBORN_NAME_COUNT: one more than the objects of that name, as before.
        let n = {
            let mut seq = NAME_SEQ.lock().unwrap();
            let e = seq.entry(label.to_string()).or_insert(0);
            let n = if reborn_core::envflag::flag("REBORN_NAME_COUNT") { n } else { n.max(*e + 1) };
            *e = n;
            n
        };
        let at = if self.prefs.create_in_view && !matches!(shape, Shape::Plane { .. }) && !slab {
            let c = &scene.camera;
            let d = (c.target - c.position).normalize_or_zero();
            let p = c.position + d * (c.target - c.position).length().clamp(5.0, 60.0);
            Vec3::new(p.x, y, p.z)
        } else {
            Vec3::new(0.0, y, 0.0)
        };
        let at = at + stone_at.map_or(Vec3::ZERO, |a| Vec3::new(a.x, 0.0, a.z));
        scene.objects.push(Object {
            csg: None, name: format!("{label} {n}"),
            shape,
            // Bryce's default material: the lab dumps of new Create-palette objects (real/labcyl,
            // labcube2: the selection's material 0.498 grey, diffusion 1, ambience 0.1965, white
            // colours) carry the same values as the lab floor (matlab::MatLab::lab_floor).
            // REBORN_NEWMAT_MATTE keeps the earlier matte 0.5.
            material: if reborn_core::envflag::flag("REBORN_NEWMAT_MATTE") { reborn_core::material::Material::matte(Vec3::splat(0.5)) } else { matlab::MatLab::lab_default() },
            xform: Xform::from_world(
                if let Some(m) = exact_m {
                    m
                } else if name.starts_with("2d V") || name == "2d pict" {
                    Mat3::from_rotation_x(std::f32::consts::FRAC_PI_2) * Mat3::from_diagonal(scale)
                } else if name == "torus" {
                    match std::env::var("REBORN_TORUS_ROT").as_deref() {
                        Ok("none") => Mat3::from_diagonal(scale),
                        Ok("z") => Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2) * Mat3::from_diagonal(scale),
                        Ok("x") => Mat3::from_rotation_x(std::f32::consts::FRAC_PI_2) * Mat3::from_diagonal(scale),
                        // Stood up the way the original's new torus is: its record's first
                        // matrix takes local y to -z and local z to +y (real/tor_s), so the
                        // saved second matrix is the identity as in the original's file. The
                        // other way round (REBORN_TORUS_ROT=x, as before) it was diag(1, -1, -1).
                        _ => Mat3::from_rotation_x(-std::f32::consts::FRAC_PI_2) * Mat3::from_diagonal(scale),
                    }
                } else {
                    Mat3::from_diagonal(scale)
                },
                at,
            ),
            // A new stone comes in the family colour (126, 0, 57), "Family 21", where every other
            // new object is the default grey (eight real captures, real/new_stone and stone2..8).
            // Anything else is in the Default Family, whose colour is (85, 85, 85), not the
            // (90, 90, 90) ours drew objects without a colour in: where two new cubes' lines
            // lie over the duck's paper, solving real's pixels for the line colour gives 85.1
            // in each channel (quartiles 84.7..86.2, about 1,500 pixels a channel; real/sp10
            // s8). REBORN_NEW_WIRE90: no colour, as before.
            light_box: false, wire: stone_at.map(|_| [126, 0, 57]).or((!reborn_core::envflag::flag("REBORN_NEW_WIRE90")).then_some([85, 85, 85])),
        });
        // A new stone wears a random material from Bryce's Rocks&Stones.mat library: two real stones
        // in one session (real/labstone, labstone3 lab dumps) carried the textures "Stormy19" and
        // "TurbulentMarble6", the textures of that file's presets 19 ("Marble, Blue and White") and
        // 6 ("Pitted Granite"), whole materials (diffusion 0.9686, ambience 0.2118 for the first).
        // Bryce's pick (0x41d1f0, called from the stone command 0x41a140 with library 2): an Axiom
        // generator step (state words s, i, j; s ^= T[i & 31] ^ T[32 + (j & 31)]; i += 1; j += s),
        // then index = trunc((count - 1) * s / 2^32) (gdb, real/matrng: count 33, s 2269790381 ->
        // 16, 2670210983 -> 19), so the last preset is never chosen. The generator had already
        // stepped 5 times before the first stone and the first picks differ between sessions
        // (16 here, 19 in real/labstone). The generator is seeded with timeGetTime() at start and
        // each new stone takes four steps before the pick (real/matrng: seed 5822586, picks at
        // steps 5 and 10 give 16 and 19), so ours runs the same generator (Axiom.dll's table, read
        // at run time) from our own start time: the same rule, and with REBORN_RNG_SEED the same
        // picks. REBORN_STONE_HASHPICK: our earlier pick by the stone's seed (also used when
        // Axiom.dll cannot be read). REBORN_STONE_ALLPRESETS lets the last preset be chosen too
        // (hash pick only). REBORN_STONE_GREY keeps the plain grey material.
        // The preset a new stone or plane wears: its library file and material record there.
        let mut preset_from: Option<(std::path::PathBuf, u32)> = None;
        if stone_at.is_some() && !reborn_core::envflag::flag("REBORN_STONE_GREY") {
            let lib = self.bryce.join("Presets").join("Rocks&Stones.mat");
            let seed = scene.objects.len() as usize * 7919 + 3;
            let all = reborn_core::envflag::flag("REBORN_STONE_ALLPRESETS");
            let axiom = !reborn_core::envflag::flag("REBORN_STONE_HASHPICK") && AXIOM.with(|a| {
                let mut a = a.borrow_mut();
                if a.is_none() {
                    *a = reborn_core::axiom_rng::AxiomRng::from_dll(&self.bryce.join("Axiom.dll"), *RNG_SEED.get_or_init(time_get_time));
                }
                if let (Some(r), false) = (a.as_mut(), stone_stepped) {
                    for _ in 0..4 {
                        r.step();
                    }
                }
                a.is_some()
            });
            let pick = |n: usize| {
                let k = if axiom {
                    AXIOM.with(|a| a.borrow_mut().as_mut().map_or(0, |r| r.pick(n)))
                } else {
                    seed % if all { n.max(1) } else { n.saturating_sub(1).max(1) }
                };
                if reborn_core::envflag::flag("REBORN_STONE_LOG") {
                    eprintln!("stone preset {k} of {n}");
                }
                k
            };
            if let Some((m, _, id)) = objlib::mat_file_preset(&lib, pick) {
                preset_from = Some((lib.clone(), id));
                if let Some(o) = scene.objects.last_mut() {
                    o.material = m;
                    place_preset(o);
                }
            }
        }
        // A new water plane wears a material from Bryce's Waters&Liquids.mat library and a new
        // cloud plane one from Clouds&Fogs.mat, picked as a stone's is (Bryce 3D.exe 0x419649
        // and 0x419805 call the pick 0x41d1f0 with libraries 3 and 4; a stone's call passes 2)
        // but without the stone's four steps first: gdb on the first plane of two sessions
        // (real/rng_wat, rng_cld) shows the generator at its seed (164387290, 1, 1), one step,
        // and index 23 of 30. They also join families: the water plane family 2, (217, 31, 255),
        // and the cloud plane family 8, (202, 208, 132) (record words 0x1dc and 0x1e0 of the
        // original's saves, real/ns_wa2 and ns_cld; the button column's swatch shows them). A
        // new ground plane has neither (real/ns_gn2: family 0, no texture). Before, all three
        // were the default grey in the default family. Without Axiom.dll's table the material
        // stays the default. REBORN_PLANE_GREY: as before.
        let plane_lib = match name {
            "water plane" => Some(("Waters&Liquids.mat", 2usize)),
            "cloud plane" => Some(("Clouds&Fogs.mat", 8)),
            _ => None,
        };
        if let Some((file, fam)) = plane_lib.filter(|_| exact.is_some() && !reborn_core::envflag::flag("REBORN_PLANE_GREY")) {
            let axiom = AXIOM.with(|a| {
                let mut a = a.borrow_mut();
                if a.is_none() {
                    *a = reborn_core::axiom_rng::AxiomRng::from_dll(&self.bryce.join("Axiom.dll"), *RNG_SEED.get_or_init(time_get_time));
                }
                a.is_some()
            });
            if axiom {
                let pick = |n: usize| {
                    let k = AXIOM.with(|a| a.borrow_mut().as_mut().map_or(0, |r| r.pick(n)));
                    // REBORN_PLANE_PICK=<k>: this entry of the library (measuring tool).
                    let k = std::env::var("REBORN_PLANE_PICK").ok().and_then(|v| v.parse::<usize>().ok()).filter(|&v| v < n).unwrap_or(k);
                    if reborn_core::envflag::flag("REBORN_STONE_LOG") {
                        eprintln!("plane preset {k} of {n}");
                    }
                    k
                };
                if let Some((m, _, id)) = objlib::mat_file_preset(&self.bryce.join("Presets").join(file), pick) {
                    preset_from = Some((self.bryce.join("Presets").join(file), id));
                    if let Some(o) = scene.objects.last_mut() {
                        o.material = m;
                        place_preset(o);
                        if reborn_core::envflag::flag("REBORN_STONE_LOG") {
                            let m = &o.material;
                            eprintln!("plane material: diffuse {:.3} ambient {:.3} spec {:.3} refl {:.3} trans {:.3} ior {:.2} spec_color {:.3?} amb_color {:.3?} shin {:.2} bump {:?} texture {:?}", m.diffuse, m.ambient, m.specular, m.reflection, m.transparency, m.ior, m.specular_color, m.ambient_color, m.shininess, m.bump.is_some(), std::mem::discriminant(&m.texture));
                        }
                    }
                }
            }
            if let Some(o) = scene.objects.last_mut() {
                o.wire = Some(family::COLOURS[fam]);
            }
        }
        if let (Some(m1), Some(o)) = (made_m1, scene.objects.last()) {
            if let Some(x) = o.xform.as_ref().filter(|x| x.origin.x == 0.0 && x.origin.z == 0.0 && x.origin.y == y) {
                self.made.push(Made { name: o.name.clone(), to_local: x.to_local, origin: x.origin, m1, t2: [0.0, y64, 0.0], preset: preset_from.clone() });
            }
        }
        // A new stone likewise: twice the identity and its builder's centre (real/ns_sto:
        // (0.01355021438596049, 0.6360870194882333, 0.055286382301805825), where ours wrote
        // (0.01355021446943283, 0.6360870003700256, 0.055286381393671036)).
        if let Some(o) = scene.objects.last() {
            if let (Shape::Mesh(m), Some(x)) = (&o.shape, &o.xform) {
                if let Some(t2) = m.place64.filter(|p| glam_vec3(*p) == x.origin) {
                    self.made.push(Made { name: o.name.clone(), to_local: x.to_local, origin: x.origin, m1: [2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0], t2, preset: preset_from.clone() });
                }
            }
        }
        self.selected = Some(scene.objects.len() - 1);
        self.also.clear();
        self.pad();
        self.rendered = false;
        self.refresh();
        true
    }

    /// Edit palette tools on the selected object: resize (drag up/right grows), rotate (about Y,
    /// or X with vertical drags), reposition (X/Z with horizontal/vertical drags; Y with shift-less
    /// vertical drags on the y arrows is not split out yet).
    /// Sky & Fog palette thumbnails: drag right/up to raise the value (fog: x intensity, y height);
    /// the sun control turns the sun about the vertical and horizontal axes.
    fn drag_sky(&mut self, el: &str, dx: i32, dy: i32) -> bool {
        let Some(scene) = &mut self.scene_data else { return false };
        let sky = &mut scene.sky;
        match el {
            "sun light control" => {
                use reborn_core::glam::{Mat3, Vec3};
                let d = Mat3::from_rotation_y(dx as f32 * 0.02) * sky.sun_dir;
                let axis = Vec3::Y.cross(d).normalize_or_zero();
                let d = if axis.length() > 0.5 { Mat3::from_axis_angle(axis, -dy as f32 * 0.02) * d } else { d };
                sky.sun_dir = d.normalize();
            }
            "fog height & intensity" => {
                let (i, h) = (sky.ui("fog intensity"), sky.ui("fog height"));
                sky.set_ui("fog intensity", i + dx as f32 * 0.5);
                sky.set_ui("fog height", h - dy as f32 * 0.5);
            }
            n if reborn_core::sky::SKY_CONTROLS.contains(&n) => {
                let v = sky.ui(n);
                sky.set_ui(n, v + (dx - dy) as f32 * 0.5);
            }
            _ => return false,
        }
        self.sync_sky_states();
        self.rendered = false;
        self.refresh();
        true
    }

    /// Pick each Sky & Fog thumbnail's state image from the current values.
    fn sync_sky_states(&mut self) {
        let Some(scene) = &self.scene_data else { return };
        let sky = &scene.sky;
        if reborn_core::envflag::flag("REBORN_OLDSKYSTATES") {
            let st = &mut self.ws.states;
            for n in ["shadow intensity", "haze intensity", "cloud cover", "cloud height"] {
                st.insert(n.to_string(), (sky.ui(n) / 5.0).round() as usize);
            }
            let (i, h) = (sky.ui("fog intensity"), sky.ui("fog height"));
            st.insert("fog height & intensity".into(), ((i / 100.0 * 11.0).round() as usize) * 6 + (h / 100.0 * 5.0).round() as usize);
        } else {
            // Bryce 3D.exe's own formulas (Sky::thumb_states); the state counts come from the ixim lists.
            let (pals, tabs) = (&self.ws.palettes, &self.ws.tabs);
            let count = |n: &str| pals.iter().map(|p| &p.ui).chain(tabs.iter()).flat_map(|u| u.elements.iter()).find(|e| e.name == n && !e.states.is_empty()).map_or(21, |e| e.states.len());
            for (n, s) in sky.thumb_states(count) {
                self.ws.states.insert(n.to_string(), s);
            }
        }
        let st = &mut self.ws.states;
        if let Some(d) = &sky.bryce {
            let m = match d.mode {
                reborn_core::sky::SkyMode::Soft => 0,
                reborn_core::sky::SkyMode::Darker => 1,
                reborn_core::sky::SkyMode::Custom => 2,
                _ => 3,
            };
            st.insert("sky mode".into(), m);
        }
    }

    /// Drag on an Edit palette tool by (dx, dy) pixels; `part` is the tool's part the mouse went
    /// down on (`Workspace::part_at`; 0: the tool as one piece, as before), `both` the modifier
    /// that works both ways.
    ///
    /// Real with a new sphere (size 20.48, origin 0, 10.24, 0), numbers read off Object
    /// Attributes after the drag (real/ed1-ed4):
    /// - Resize, X+ handle 30 px right: size X 26.62, origin X 3.07, so 1 % of the size a pixel
    ///   and the far side stays; 30 px up changes nothing; the X- handle 30 px right grows the
    ///   other side. The cube 20 px right: size 24.58 on all three, origin unmoved.
    /// - Rotate, Y ring 30 px right: rotate Y 15.00, half a degree a pixel; the X and Z rings
    ///   read -15.00 (real/ed5, ed6).
    /// - Reposition, X+, Y+ and Z+ arrows 30 px right: the wireframe moves along +X, +Y and +Z
    ///   (bounding boxes within 11 px of ours on a 130 px move); the X- arrow 30 px right reads
    ///   origin X 30.72 (real/ed7).
    /// - A drag up or down does nothing on a Y arrow or the Y ring (real/ed7), as on a handle.
    fn drag_edit(&mut self, el: &str, dx: i32, dy: i32, part: usize, both: bool) -> bool {
        use reborn_core::glam::{Mat3, Vec3};
        use reborn_core::scene::Xform;
        if !matches!(el, "resize" | "rotate" | "reposition") {
            return false;
        }
        // Locked objects (Attributes) don't move.
        let sel: Vec<usize> = self.sel_all().into_iter().filter(|i| !self.obj_flags.get(i).is_some_and(|f| f[1])).collect();
        // The boxes of whole groups in the selection (wire-only objects) take the same change as
        // their members; they stayed as the file had them (see obj_move). REBORN_DRAG_STATICBOX:
        // left as they are.
        let nobj = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
        let boxes: Vec<usize> = if reborn_core::envflag::flag("REBORN_DRAG_STATICBOX") { Vec::new() } else { self.wire_sel().into_iter().filter(|&i| i >= nobj).map(|i| i - nobj).collect() };
        let lit = self.lights_edited();
        let Some(scene) = &mut self.scene_data else { return false };
        // A light's matrix over the unit cube its box is drawn round (`wire::light_frame`), and centre.
        let lplace = |l: &reborn_core::scene::Light| {
            let (m, c) = reborn_core::wire::light_record(l);
            (if matches!(l.kind, reborn_core::scene::LightKind::Radial | reborn_core::scene::LightKind::Spot) { m * 2.0 } else { m }, c)
        };
        let place = |o: &reborn_core::scene::Object| match &o.xform {
            Some(x) => (x.to_local.inverse(), x.origin),
            None => (Mat3::IDENTITY, Vec3::ZERO),
        };
        let sel: Vec<usize> = sel.into_iter().filter(|&i| i < scene.objects.len()).collect();
        let before: Vec<(Mat3, Vec3)> = sel.iter().map(|&i| place(&scene.objects[i])).collect();
        if sel.is_empty() && lit.is_empty() {
            return false;
        }
        // Several objects turn and scale about their common centre.
        let c = sel.iter().map(|&i| place(&scene.objects[i]).1).chain(lit.iter().map(|&k| lplace(&scene.lights[k]).1)).sum::<Vec3>() / (sel.len() + lit.len()) as f32;
        let cam = scene.camera.clone();
        let acc = self.edit_acc;
        self.edit_acc += dx;
        let apply = |m: Mat3, t: Vec3| -> (Mat3, Vec3) {
            match el {
                "resize" if part >= 1 => {
                    // One hundredth of the size at mouse down a pixel (REBORN_EDIT_RATE).
                    let rate: f32 = std::env::var("REBORN_EDIT_RATE").ok().and_then(|v| v.parse().ok()).unwrap_or(0.01);
                    let k = ((1.0 + rate * (acc + dx) as f32).max(0.01) / (1.0 + rate * acc as f32).max(0.01)).clamp(0.05, 20.0);
                    if part == 1 {
                        (m * Mat3::from_diagonal(Vec3::splat(k)), c + (t - c) * k)
                    } else {
                        // States 2..7: x+, x-, z+, z-, y+, y-. The far side stays where it is.
                        let (axis, sign) = ([0, 0, 2, 2, 1, 1][(part - 2).min(5)], if part % 2 == 0 { 1.0 } else { -1.0 });
                        let mut d = Vec3::ONE;
                        d[axis] = k;
                        let shift = if both { Vec3::ZERO } else { m.col(axis) * (sign * (k - 1.0) * 0.5) };
                        (m * Mat3::from_diagonal(d), t + shift)
                    }
                }
                "resize" => {
                    let k = (1.0 + (dx - dy) as f32 * 0.01).clamp(0.5, 2.0);
                    (m * Mat3::from_diagonal(Vec3::splat(k)), c + (t - c) * k)
                }
                "rotate" if part >= 1 => {
                    // States 1..3: the rings about y, x and z; half a degree a pixel, and a drag
                    // to the right reads +Y, -X, -Z in Object Attributes (real/ed4, ed5, ed6).
                    let a = (dx as f32 * 0.5).to_radians();
                    let r = [Mat3::from_rotation_y(a), Mat3::from_rotation_x(-a), Mat3::from_rotation_z(-a)][(part - 1).min(2)];
                    (r * m, c + r * (t - c))
                }
                "rotate" => {
                    let r = Mat3::from_rotation_y(dx as f32 * 0.02) * Mat3::from_rotation_x(dy as f32 * 0.02);
                    (r * m, c + r * (t - c))
                }
                "reposition" if part >= 1 => {
                    // States 1..6: the arrows x+, x-, y+, y-, z+, z-. A drag to the right moves
                    // along + whichever end is taken: the X- arrow 30 px right reads origin X
                    // 30.72, so 1.024 Bryce units (a tenth of ours) a pixel (real/ed7).
                    let axis = [Vec3::X, Vec3::X, Vec3::Y, Vec3::Y, Vec3::Z, Vec3::Z][(part - 1).min(5)];
                    // REBORN_MOVE_RATE: Bryce units a pixel.
                    let k = std::env::var("REBORN_MOVE_RATE").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.024) / 10.24;
                    (m, t + axis * (dx as f32 * k))
                }
                _ => {
                    let fwd = (cam.target - cam.position).normalize();
                    let right = Vec3::Y.cross(fwd).normalize();
                    let flat = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
                    let k = 0.002 * (cam.position - c).length().max(1.0);
                    (m, t + right * (dx as f32 * k) - flat * (dy as f32 * k))
                }
            }
        };
        for &i in &sel {
            let obj = &mut scene.objects[i];
            let (m, t) = place(obj);
            let (m, t) = apply(m, t);
            if let Some(x) = Xform::from_world(m, t) {
                obj.xform = Some(x);
            }
        }
        for k in boxes {
            let Some(b) = scene.wire_only.get_mut(k) else { continue };
            let (m, t) = place(b);
            let (m, t) = apply(m, t);
            if let Some(x) = Xform::from_world(m, t) {
                b.xform = Some(x);
            }
        }
        let moved: Vec<(usize, Mat3, Vec3)> = lit
            .iter()
            .map(|&k| {
                let (m, t) = lplace(&scene.lights[k]);
                let (m2, t2) = apply(m, t);
                (k, m2 * m.inverse(), t2)
            })
            .collect();
        for (k, d, t) in moved {
            self.edit_light(k, d, t);
        }
        // Linked children follow their parents.
        for (k, &i) in sel.iter().enumerate() {
            let Some(x) = self.scene_data.as_ref().and_then(|s| s.objects.get(i)?.xform) else { continue };
            let (m0, t0) = before[k];
            self.propagate(i, m0, t0, x.to_local.inverse(), x.origin, 0);
        }
        self.apply_links();
        self.rendered = false;
        self.refresh();
        true
    }

    /// Bryce 3D.exe 0x409410: the camera controls are off in the orthographic views (its view
    /// indexes 2..7, ours 1..6) and in camera view when the camera tracks an object.
    fn camera_controls_off(&self) -> bool {
        !reborn_core::envflag::flag("REBORN_CAMCTL_ALWAYS") && (self.view >= 1 || self.camera_tracks)
    }

    /// Camera tools on the control palette: trackball orbits, the cross controls move the camera.
    /// The point the trackball turns the camera about, None for the camera's own place, and the
    /// angle a pixel. Bryce 3D.exe 0x41578b: on each press the pivot is set for the camera's mode
    /// (set by 0x418160): Trackball, the centre of the box around every object (0x416d90);
    /// Center to Selection, the centre of the selection's box (0x416af0); Tripod, the camera
    /// itself, at half the angle. Free keeps the pivot the camera has: its record's second
    /// translation, which is the camera's own place when the first is zero (duck); a free
    /// camera with an offset pivot turns in place here, which is not matched.
    fn trackball_pivot(&self) -> (Option<reborn_core::glam::Vec3>, f32) {
        use reborn_core::glam::Vec3;
        let Some(sc) = &self.scene_data else { return (None, 0.01) };
        let centre = |ids: &mut dyn Iterator<Item = usize>| -> Option<Vec3> {
            let (mut a, mut b) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for i in ids {
                let Some(o) = sc.objects.get(i) else { continue };
                let (lo, hi) = Self::world_box(o);
                a = a.min(lo);
                b = b.max(hi);
            }
            (a.is_finite() && b.is_finite()).then(|| (a + b) * 0.5)
        };
        match self.cam_mode {
            0 => (centre(&mut (0..sc.objects.len())), 0.01),
            1 => (centre(&mut self.sel_all().into_iter()).or_else(|| centre(&mut (0..sc.objects.len()))), 0.01),
            2 => (None, 0.005),
            _ => (None, 0.01),
        }
    }

    /// A camera control's drag as the original's loop passes it on (Bryce 3D.exe
    /// 0x40784f..0x407b92, jump table 0x407c6c): the alpha byte of the control's image under the
    /// press picks a zone, 1 drops dy, 2 and 4 drop dx, 3 and 0 keep both; on the trackball Alt
    /// drops dy and Alt+Ctrl drops dx (0x40796b); the YZ cross in zone 2 then takes
    /// (dx, dy) = (-dy, -dx) (0x407a05). REBORN_CAMCTL_NOZONE: both axes always, as before.
    fn camera_zone(&self, el: &str, mut dx: i32, mut dy: i32) -> (i32, i32) {
        if !CAMERA_CONTROLS.contains(&el) || reborn_core::envflag::flag("REBORN_CAMCTL_NOZONE") || reborn_core::envflag::flag("REBORN_CAMCTL_OLD") {
            return (dx, dy);
        }
        match self.cam_zone {
            1 => dy = 0,
            2 | 4 => dx = 0,
            _ => {}
        }
        if el == "trackball control" && self.modifiers.alt_key() {
            if self.modifiers.control_key() { dx = 0 } else { dy = 0 }
        }
        if el == "camera YZ control" && self.cam_zone == 2 {
            (dx, dy) = (-dy, -dx);
        }
        (dx, dy)
    }

    fn drag_camera(&mut self, el: &str, dx: i32, dy: i32) {
        self.drag_camera_f(el, dx as f32, dy as f32)
    }

    fn drag_camera_f(&mut self, el: &str, dx: f32, dy: f32) {
        use reborn_core::glam::{Mat3, Vec3};
        if CAMERA_CONTROLS.contains(&el) && self.camera_controls_off() {
            return;
        }
        // REBORN_CAMCTL_OLD: the earlier steps (an orbit about the target and moves scaled by the
        // target's distance, both the other way round).
        let old = reborn_core::envflag::flag("REBORN_CAMCTL_OLD");
        let (pivot, turn) = self.trackball_pivot();
        let Some(scene) = &mut self.scene_data else { return };
        let cam = &mut scene.camera;
        let fwd = (cam.target - cam.position).normalize();
        let right = Vec3::Y.cross(fwd).normalize();
        let up = fwd.cross(right);
        let k = 0.05 * (cam.target - cam.position).length().max(1.0);
        // Bryce 3D.exe 0x415510 (the document's handler for the drag messages the control loop
        // 0x407490 sends, one per poll, with the cursor's move since the last): a cross moves the
        // camera 0.02 units a pixel (the double at 0x6217b0) along its own axes, XZ by
        // -dx right + dy forward (0x415e89), XY by -dx right + dy up (0x41616d), YZ by
        // dy up - dx forward (0x416439); nothing of the scene's size or the camera's distance
        // enters. real/tball agrees on the directions (duck: XZ dragged right slides the scene
        // right, XY dragged down slides it down, YZ dragged right backs the camera off).
        let step = 0.02;
        match el {
            "trackball control" if !old => {
                // 0x415d3f: yaw += k dx, pitch += k dy with k = 0.01 (0x6217a8), 0.005 in tripod
                // mode (0x6217a0), no clamp; 0x52e6d0 rebuilds the camera's matrix and keeps its
                // pivot, so the whole camera turns about that point (see trackball_pivot).
                let p = pivot.unwrap_or(cam.position);
                let rot = Mat3::from_rotation_y(dx * turn) * Mat3::from_axis_angle(right, dy * turn);
                let (off, dir) = (cam.position - p, cam.target - cam.position);
                cam.position = p + rot * off;
                cam.target = cam.position + rot * dir;
                if let Some(u) = cam.up {
                    cam.up = Some(rot * u);
                }
            }
            "trackball control" => {
                // Orbit the camera around its target.
                let off = cam.position - cam.target;
                let rot = Mat3::from_rotation_y(-dx * 0.01) * Mat3::from_axis_angle(right, -dy * 0.01);
                cam.position = cam.target + rot * off;
            }
            "camera XY control" => {
                let d = if old { right * (dx * k * 0.05) - up * (dy * k * 0.05) } else { up * (dy * step) - right * (dx * step) };
                cam.position += d;
                cam.target += d;
            }
            "camera XZ control" => {
                let d = if old { right * (dx * k * 0.05) - fwd * (dy * k * 0.05) } else { fwd * (dy * step) - right * (dx * step) };
                cam.position += d;
                cam.target += d;
            }
            "banking button" => {
                // Bank: roll the camera's up vector about the view direction.
                let u = cam.up.unwrap_or(up);
                cam.up = Some(Mat3::from_axis_angle(fwd, dx * 0.01) * u);
            }
            "field of view button" => {
                cam.fov_deg = (cam.fov_deg + dx * 0.25).clamp(1.0, 179.0);
            }
            "fly through control" => {
                // Fly: up/down moves along the view, left/right turns.
                let d = -fwd * (dy * k * 0.05);
                let rot = Mat3::from_rotation_y(-dx * 0.005);
                let off = cam.target - cam.position;
                cam.position += d;
                cam.target = cam.position + rot * off;
            }
            "camera YZ control" => {
                let d = if old { fwd * (dx * k * 0.05) - Vec3::Y * (dy * k * 0.05) } else { up * (dy * step) - fwd * (dx * step) };
                cam.position += d;
                cam.target += d;
            }
            _ => return,
        }
        self.rendered = false;
        self.refresh();
    }

    /// The view shown: self.view, or 7 for Director's View.
    fn view_shown(&self) -> usize {
        if self.view == 0 && self.director { 7 } else { self.view.min(6) }
    }

    /// Show a view: 0 camera, 1..6 the orthographic ones (see next_view), 7 Director's View.
    /// Real duck (real/dir1): Director's View shows the file's "director" camera, the camera
    /// itself drawn in the wireframe. REBORN_NODIRECTOR: Director's View does nothing.
    fn show_view(&mut self, target: usize) {
        let persp = target == 0 || target == 7;
        if persp {
            for _ in 0..7 {
                if self.view == 0 {
                    break;
                }
                self.next_view();
            }
            let want = target == 7;
            if want != self.director && !reborn_core::envflag::flag("REBORN_NODIRECTOR") {
                if let (Some(sc), Some(other)) = (self.scene_data.as_mut(), self.other_cam.take()) {
                    self.other_cam = Some(std::mem::replace(&mut sc.camera, other));
                    if reborn_core::envflag::flag("REBORN_CAMDEBUG") {
                        let o = self.other_cam.as_ref().unwrap();
                        eprintln!("view camera {} {} {:?} {} / other {} {} {:?} {}", sc.camera.position, sc.camera.target, sc.camera.up, sc.camera.fov_deg, o.position, o.target, o.up, o.fov_deg);
                    }
                    self.director = want;
                    self.doc_camera = None;
                    self.rendered = false;
                    self.refresh();
                }
            }
            return;
        }
        for _ in 0..7 {
            if self.view == target {
                break;
            }
            self.next_view();
        }
    }

    /// Switch between the camera and the director (the other perspective view).
    fn set_director(&mut self, want: bool) {
        if want == self.director || reborn_core::envflag::flag("REBORN_NODIRECTOR") {
            return;
        }
        if let (Some(sc), Some(other)) = (self.scene_data.as_mut(), self.other_cam.take()) {
            self.other_cam = Some(std::mem::replace(&mut sc.camera, other));
            self.director = want;
            self.doc_camera = None;
            self.rendered = false;
            self.refresh();
        }
    }

    /// Cycle the view control as the original does (real/views, duck clicked seven times): camera
    /// view, top, right, front, left, back, bottom, Director's View, and round again. Each
    /// orthographic view is the file's own camera of that name (500 units out, a 10 degree field
    /// of view, its own pan and zoom: duck's top view shows the ground grid 98 px wide, the others
    /// 147 px), so it frames the scene as the original does. Without such a record: looking along
    /// the axis at the scene's extent, as before. REBORN_VIEW_OLDCYCLE: the earlier order (top,
    /// bottom, front, back, left, right, camera) with that fallback only.
    fn next_view(&mut self) {
        use reborn_core::glam::Vec3;
        let old = reborn_core::envflag::flag("REBORN_VIEW_OLDCYCLE");
        if !old && self.view == 0 && self.director {
            self.set_director(false);
            return;
        }
        let Some(scene) = &mut self.scene_data else { return };
        if self.doc_camera.is_none() {
            self.doc_camera = Some(scene.camera.clone());
        }
        // self.view: 0 camera, 1 top, 2 bottom, 3 front, 4 back, 5 left, 6 right.
        self.view = if old { (self.view + 1) % 7 } else { [1, 6, 0, 5, 2, 4, 3][self.view.min(6)] };
        let base = self.doc_camera.clone().unwrap();
        // Frame the scene: half-height from the extent of object origins.
        let ext = scene.objects.iter().filter_map(|o| o.xform.map(|x| x.origin.length())).fold(5.0f32, f32::max) * 1.2;
        let (dir, up, slot) = match self.view {
            1 => (Vec3::NEG_Y, Vec3::NEG_Z, 0),
            2 => (Vec3::Y, Vec3::Z, 5),
            3 => (Vec3::Z, Vec3::Y, 2),
            4 => (Vec3::NEG_Z, Vec3::Y, 4),
            5 => (Vec3::X, Vec3::Y, 3),
            6 => (Vec3::NEG_X, Vec3::Y, 1),
            _ => {
                scene.camera = base;
                self.rendered = false;
                if !old && !self.director && self.other_cam.is_some() && !reborn_core::envflag::flag("REBORN_NODIRECTOR") {
                    self.set_director(true);
                } else {
                    self.refresh();
                }
                return;
            }
        };
        let stored = if old { None } else { self.view_cams.get(slot).cloned().flatten() };
        scene.camera = stored.unwrap_or_else(|| {
            let mut cam = reborn_core::scene::Camera::look(-dir * 100.0, Vec3::ZERO, 60.0);
            cam.up = Some(up);
            cam.ortho = Some(ext);
            cam
        });
        self.rendered = false;
        self.refresh();
    }

    /// Save: write the edited placements into a copy of the opened .br3, next to the original as
    /// "<name> (Bryce Reborn).br3" (the original is never overwritten).
    /// The document as File ▸ Save writes it: its path and bytes (also kept by the preset
    /// libraries' Add, see userpresets).
    fn scene_bytes(&self) -> Option<(String, Vec<u8>)> {
        use reborn_core::br3;
        let Some(scene) = &self.scene_data else {
            eprintln!("bryce-reborn: nothing to save");
            return None;
        };
        // New documents start from one of the user's own scenes with its objects stripped out.
        let library = reborn_core::br3write::library(&self.bryce);
        // 2D disks and squares need a C3dDisk / C3dSquare to copy; without one in the file or the
        // library they are saved as a cylinder / cube flattened to the same face.
        let has = |c: &str| library.iter().any(|l| l.has_class(c)) || self.source.as_ref().is_some_and(|(b, _)| reborn_core::br3write::Writer::new(b.clone()).is_some_and(|w| w.has_class(c)));
        // (Either is now written from any plain primitive of the file, `br3write::add_primitive`.)
        let prim = !reborn_core::envflag::flag("REBORN_NOPRIMFROM") && ["C3dSphere", "C3dCube", "C3dCone", "C3dCylinder", "C3dPlane", "C3dSlab", "C3dPyramid", "C3dSquare", "C3dCircle"].iter().any(|c| has(c));
        let flat_disk = !has("C3dCircle") && !prim;
        let flat_square = !has("C3dSquare") && !prim;
        let mut flat = scene.clone();
        for o in &mut flat.objects {
            let to = match o.shape {
                reborn_core::scene::Shape::Disk if flat_disk => reborn_core::scene::Shape::Cylinder,
                reborn_core::scene::Shape::Square if flat_square => reborn_core::scene::Shape::Cube { min: Vec3::splat(-0.5), max: Vec3::splat(0.5) },
                _ => continue,
            };
            o.shape = to;
            if let Some(x) = o.xform {
                let m = x.to_local.inverse() * Mat3::from_diagonal(Vec3::new(1.0, 0.002, 1.0));
                o.xform = Xform::from_world(m, x.origin);
            }
        }
        let scene = &flat;
        let (path, bytes, sources, fresh): (String, Vec<u8>, Vec<Option<br3::SaveInfo>>, bool) = match (&self.scene, &self.source) {
            (p, Some((b, s))) => (p.clone().unwrap_or_else(|| "untitled.br3".into()), b.clone(), s.clone(), false),
            _ => {
                let Some(t) = library.iter().find(|l| l.has_class("C3dRootObjList") && l.has_class("C3dBaseSky")) else {
                    eprintln!("bryce-reborn: can't save a new scene: no Bryce scene files found to start from (set REBORN_TEMPLATES)");
                    return None;
                };
                let mut t = reborn_core::br3write::Writer::new(t.serialize())?;
                reborn_core::br3write::strip_scene(&mut t);
                let p = self.scene.clone().unwrap_or_else(|| "untitled.br3".into());
                (p, t.serialize(), Vec::new(), true)
            }
        };
        let _ = fresh;
        let n = scene.objects.len();
        let mut links = if fresh { Vec::new() } else { self.links.clone() };
        links.resize(n, None);
        // Structural edits first: drop deleted objects, clone records for created ones.
        let mut w = reborn_core::br3write::Writer::new(bytes.clone())?;
        for &b in self.deleted.iter().filter(|_| !fresh) {
            reborn_core::br3write::remove_object(&mut w, b);
        }
        // Ungrouped file groups leave the file (REBORN_NOUNGROUPSAVE: kept).
        if !fresh && !reborn_core::envflag::flag("REBORN_NOUNGROUPSAVE") {
            for &g in &self.ungrouped {
                if !reborn_core::br3write::ungroup(&mut w, g) {
                    eprintln!("bryce-reborn: ungroup {g:#x}: group not found in the file");
                }
            }
        }
        // A wholly selected file group is saved as its own record's bit, its members' clear
        // (real/gsel). REBORN_NOGROUPSEL: members' bits, as before.
        let sel_groups = self.selected_file_groups();
        if !fresh && !reborn_core::envflag::flag("REBORN_NOFILESEL") {
            reborn_core::br3write::set_groups_selected(&mut w, &sel_groups);
        }
        let mut added: Vec<(usize, u32)> = Vec::new();
        for (i, o) in scene.objects.iter().enumerate() {
            if links[i].is_some() {
                continue;
            }
            let add = |w: &mut reborn_core::br3write::Writer, c: &str| if c == "C3dSlab" { reborn_core::br3write::add_slab(w, Some(&library), &o.name) } else { reborn_core::br3write::add_primitive(w, Some(&library), c, &o.name) };
            match reborn_core::br3write::class_for(&o.shape).and_then(|c| add(&mut w, c)) {
                Some(ib) => {
                    // A new object's own material, not the template's, while it still has the
                    // one it was made with (`br3write::new_object_material`).
                    // REBORN_NEWREC_MATERIAL: the template's, as before.
                    let d = matlab::MatLab::lab_default();
                    let m = &o.material;
                    let solid = |t: &reborn_core::material::Texture| if let reborn_core::material::Texture::Solid(c) = t { Some(*c) } else { None };
                    let same = solid(&m.texture).is_some() && solid(&m.texture) == solid(&d.texture) && m.lab == d.lab && m.bump.is_none() && m.volume.is_none()
                        && (m.ambient, m.diffuse, m.specular, m.reflection, m.transparency, m.metallic) == (d.ambient, d.diffuse, d.specular, d.reflection, d.transparency, d.metallic);
                    // A new plane's or stone's preset goes in as the library has it, with its
                    // textures (`br3write::preset_material_into`); what the Materials Lab changed
                    // since is written over it as for any material. REBORN_NOPRESETSAVE: the
                    // template's material, as before.
                    let preset = self.made.iter().rev().find(|m| m.name == o.name).and_then(|m| m.preset.clone()).filter(|_| !reborn_core::envflag::flag("REBORN_NOPRESETSAVE"));
                    let log = reborn_core::envflag::flag("REBORN_PRESET_LOG");
                    if log {
                        eprintln!("{}: preset {:?}", o.name, preset);
                    }
                    let from_lib = preset.is_some_and(|(file, id)| std::fs::read(&file).ok().and_then(reborn_core::br3write::Writer::new).is_some_and(|src| reborn_core::br3write::preset_material_into(&mut w, ib, &src, id)));
                    if log {
                        eprintln!("{}: preset material written {from_lib}", o.name);
                    }
                    if !from_lib && same && !reborn_core::envflag::flag("REBORN_NEWREC_MATERIAL") {
                        reborn_core::br3write::new_object_material(&mut w, ib);
                    }
                    added.push((i, ib))
                }
                None => eprintln!("bryce-reborn: can't save {} yet (no object of its kind in the file to copy)", o.name),
            }
        }
        // A path that came with the file and was moved with the nudge keys: its record's
        // translation and position key follow, as for a merged path (real/fpgup: real's own
        // document, its path picked, two Page Ups and Save). REBORN_FILEPATH_SAVEUNMOVED: left.
        if !fresh && !reborn_core::envflag::flag("REBORN_FILEPATH_SAVEUNMOVED") {
            for pl in self.path_lines.iter().take(self.path_base) {
                if pl.moved != Vec3::ZERO {
                    let d = pl.moved.as_dvec3();
                    if !reborn_core::br3write::translate_record(&mut w, pl.id, [d.x, d.y, d.z]) {
                        eprintln!("bryce-reborn: {} moved, its position key not found", pl.name);
                    }
                }
                // Dragged nodes (REBORN_NONODEDRAG leaves none to save).
                for (j, d) in pl.node_moved.iter().enumerate().filter(|(_, d)| **d != Vec3::ZERO) {
                    let d = d.as_dvec3();
                    reborn_core::br3write::move_path_node(&mut w, pl.id, j, [d.x, d.y, d.z]);
                }
            }
        }
        // Paths merged from a preset: each its preset's own C3dPath record, with its tracks and
        // material, copied in as a new object (real Bryce saves an added Paths preset as "Path 2",
        // real/pathlib2 probe_path.br3). Before, they were left out of the file.
        // REBORN_NOPATHSAVE: left out, as before.
        if !reborn_core::envflag::flag("REBORN_NOPATHSAVE") {
            for (k, file, (lo, hi)) in &self.merged_paths {
                let Some(pl) = self.path_lines.get(*k) else { continue };
                let src = std::fs::read(file).ok().and_then(|b| reborn_core::br3::Composite::parse(b).ok()).map(|c| c.keep_objects(*lo, *hi)).and_then(reborn_core::br3write::Writer::new);
                let added_path = src.and_then(|s| reborn_core::br3write::add_object_from_library(&mut w, std::slice::from_ref(&s), "C3dPath", &pl.name, Some((*lo, *hi))));
                match added_path {
                    // Moved with the nudge keys: its translation and position key follow
                    // (`br3write::translate_record`). REBORN_PATH_SAVEUNMOVED: as added.
                    Some(ib) if pl.moved != Vec3::ZERO && !reborn_core::envflag::flag("REBORN_PATH_SAVEUNMOVED") => {
                        let d = pl.moved.as_dvec3();
                        if !reborn_core::br3write::translate_record(&mut w, ib, [d.x, d.y, d.z]) {
                            eprintln!("bryce-reborn: {} moved, its position key not found", pl.name);
                        }
                    }
                    Some(_) => {}
                    None => eprintln!("bryce-reborn: can't save {} yet (its preset record could not be copied)", pl.name),
                }
                if let Some(ib) = added_path.filter(|_| pl.node_moved.iter().any(|d| *d != Vec3::ZERO)) {
                    for (j, d) in pl.node_moved.iter().enumerate().filter(|(_, d)| **d != Vec3::ZERO) {
                        let d = d.as_dvec3();
                        reborn_core::br3write::move_path_node(&mut w, ib, j, [d.x, d.y, d.z]);
                    }
                }
            }
        }
        // Lights made in the session: each a copy of a light of its class from this file or
        // the library, filled in after the file is laid out (`br3::save_new_light`). Before,
        // they were left out of the file: the duck with a new radial light, saved and opened
        // again, had none. A square spotlight is class "C3dPyrLightType" in a file.
        // REBORN_NOLIGHTSAVE: left out, as before.
        let mut added_lights: Vec<(usize, u32)> = Vec::new();
        if !reborn_core::envflag::flag("REBORN_NOLIGHTSAVE") {
            for (k, l) in scene.lights.iter().enumerate() {
                let made = fresh || (self.light_file.get(k).copied().flatten().is_none() && self.light_pos.get(k).copied().flatten().is_some());
                if !made {
                    continue;
                }
                let class = match l.kind {
                    reborn_core::scene::LightKind::Radial => "C3dSphereLight",
                    reborn_core::scene::LightKind::Spot => "C3dConeLight",
                    reborn_core::scene::LightKind::SquareSpot => "C3dPyrLightType",
                    reborn_core::scene::LightKind::Parallel => "C3dCubeLight",
                };
                // A square spotlight with none to copy is written from a parallel light
                // (`br3write::add_square_spotlight`). REBORN_NOSQSAVE: not saved, as before.
                let made = reborn_core::br3write::add_object_from(&mut w, Some(&library), class, &l.name).or_else(|| {
                    (class == "C3dPyrLightType" && !reborn_core::envflag::flag("REBORN_NOSQSAVE")).then(|| reborn_core::br3write::add_square_spotlight(&mut w, Some(&library), &l.name)).flatten()
                });
                match made {
                    Some(ib) => {
                        reborn_core::br3write::new_light_material(&mut w, ib);
                        added_lights.push((k, ib));
                    }
                    None => eprintln!("bryce-reborn: can't save {} yet (no light of its kind in the file or library to copy)", l.name),
                }
            }
        }
        // Groups made in Bryce Reborn: each becomes a C3dGroupType with its own object list. Only
        // top-level members can move into one (objects already in a file group stay where they are).
        {
            let mut ids: Vec<u32> = self.groups.iter().copied().filter(|&g| g != 0).collect();
            ids.sort();
            ids.dedup();
            let mut gn = 1;
            for g in ids {
                let idx: Vec<usize> = (0..n).filter(|&i| self.groups.get(i) == Some(&g)).collect();
                let blocks: Vec<Option<u32>> = idx
                    .iter()
                    .map(|&i| match links[i] {
                        Some(k) => sources.get(k).cloned().flatten().filter(|s| s.group.is_none()).map(|s| s.block),
                        None => added.iter().find(|(j, _)| *j == i).map(|(_, ib)| *ib),
                    })
                    .collect();
                if idx.len() < 2 || blocks.iter().any(|b| b.is_none()) {
                    eprintln!("bryce-reborn: group of {} objects not saved (a member is already in a group from the file)", idx.len());
                    continue;
                }
                let names: std::collections::HashSet<String> = w.instances().get("C3dGroupType").into_iter().flatten().map(|i| String::from_utf8_lossy(&w.block(i.ib)[8..40]).trim_end_matches('\0').to_string()).collect();
                while names.contains(&format!("Group {gn}")) {
                    gn += 1;
                }
                let blocks: Vec<u32> = blocks.into_iter().flatten().collect();
                if reborn_core::br3write::make_group(&mut w, Some(&library), &format!("Group {gn}"), &blocks).is_none() {
                    eprintln!("bryce-reborn: couldn't write a group (no group in the file or library to copy)");
                }
                gn += 1;
            }
        }
        // New terrains (copies, replicas, new terrain objects): write their own grid into the copied record.
        for &(i, ib) in &added {
            if let (reborn_core::scene::Shape::Terrain(t), None) = (&scene.objects[i].shape, std::env::var_os("REBORN_NOHFREC")) {
                let old = w.block(ib).to_vec();
                if let Some(le) = br3::record_endian(&old) {
                    let rec = br3::heightfield_record_new(&old, le, t);
                    w.put_block(ib, &rec);
                }
            }
        }
        // New stones: their own mesh written into the copied mesh record.
        for &(i, ib) in &added {
            if let reborn_core::scene::Shape::Mesh(m) = &scene.objects[i].shape {
                if m.primitive == Some("stone") {
                    let old = w.block(ib).to_vec();
                    if let Some(rec) = br3::record_endian(&old).and_then(|le| br3::stone_record(&old, le, m)) {
                        w.put_block(ib, &rec);
                    }
                }
            }
        }
        // Edited terrains: rebuild their height-field records.
        for (i, o) in scene.objects.iter().enumerate() {
            let (Some(k), reborn_core::scene::Shape::Terrain(t)) = (links[i], &o.shape) else { continue };
            if !self.terrain_edited.contains(&k) {
                continue;
            }
            if let Some(Some(si)) = sources.get(k) {
                let old = w.block(si.block).to_vec();
                if let Some(le) = br3::record_endian(&old) {
                    let rec = br3::heightfield_record(&old, le, &t.field);
                    if reborn_core::envflag::flag("REBORN_HFDEBUG") {
                        eprintln!("terrain {} record {} -> {} bytes, size word {:02x?}", o.name, old.len(), rec.len(), &rec[0x2ec..0x2f0]);
                    }
                    w.put_block(si.block, &rec);
                }
            }
        }
        let mut data = w.serialize();
        let light_selected = |k: usize| (self.sel_light == Some(k) && self.selected.is_none()) || self.more_lights.contains(&k);
        if let Ok(comp) = br3::Composite::parse(data.clone()) {
            for &(k, ib) in &added_lights {
                if let Some((off, len)) = comp.block_range(ib) {
                    br3::save_new_light(&mut data, off, len, &scene.lights[k], light_selected(k) && !reborn_core::envflag::flag("REBORN_NOFILESEL"));
                }
            }
            // A file's light is saved selected or not as it is now (the same bit as an
            // object's). REBORN_NOFILESEL: left as read.
            if !fresh && !reborn_core::envflag::flag("REBORN_NOFILESEL") && !reborn_core::envflag::flag("REBORN_NOLIGHTSAVE") {
                for k in 0..scene.lights.len() {
                    let Some((off, len)) = self.light_file.get(k).copied().flatten().and_then(|b| comp.block_range(b)) else { continue };
                    if let Some(le) = data.get(off..off + len).and_then(br3::record_endian) {
                        br3::put_selected_bit(&mut data, off, le, light_selected(k));
                    }
                }
            }
        }
        // Re-import to locate the new records, then write every placement and material.
        // The scene stands at the document's time, so the file is read there too: read at 0, every
        // object the animation moves looked edited, and duck's sphere, which rides on Mesh 1, got
        // Mesh 1's own way at 20.05 s put into its keys. REBORN_SAVE_ATZERO: read at 0, as before.
        let posed = self.timed && self.time > 0.0 && !fresh && !reborn_core::envflag::flag("REBORN_SAVE_ATZERO");
        let imp = match if posed { br3::import_at(data.clone(), Some(self.time)) } else { br3::import(data.clone()) } {
            Ok(i) => i,
            Err(e) => {
                eprintln!("bryce-reborn: save failed: {e}");
                return None;
            }
        };
        let by_block: std::collections::HashMap<u32, usize> = imp.sources.iter().enumerate().filter_map(|(k, s)| s.as_ref().map(|s| (s.block, k))).collect();
        let mut srcs: Vec<Option<br3::SaveInfo>> = vec![None; n];
        let mut edits_old: Vec<(usize, reborn_core::material::Material)> = Vec::new();
        for i in 0..n {
            if let Some(k) = links[i] {
                // Offsets move when blocks change size: take the re-imported location of the same block.
                srcs[i] = sources.get(k).cloned().flatten().and_then(|s: br3::SaveInfo| by_block.get(&s.block).and_then(|&j| imp.sources[j].clone()));
                if self.mat_edited.contains(&k) {
                    if let Some(m) = self.orig_materials.get(k) {
                        edits_old.push((i, m.clone()));
                    }
                }
            }
        }
        for &(i, ib) in &added {
            if let Some(&k) = by_block.get(&ib) {
                srcs[i] = imp.sources[k].clone();
                // New records start as copies, so diff against the copied material.
                edits_old.push((i, imp.scene.objects[k].material.clone()));
            }
        }
        // A torus made here is a quarter-size shape (ring 0.375) under a scale of 2; its record
        // holds the original's torus, ring 3 under the 2-unit cube scale (1.5 once read): its
        // placement is written for that shape. REBORN_NEWTORUS_M1: as made, as before.
        let mut placed = None;
        if !reborn_core::envflag::flag("REBORN_NEWTORUS_M1") {
            for &(i, _) in &added {
                if let (reborn_core::scene::Shape::Torus { ring, .. }, Some(x)) = (&scene.objects[i].shape, &scene.objects[i].xform) {
                    let objs = placed.get_or_insert_with(|| scene.objects.clone());
                    objs[i].xform = reborn_core::scene::Xform::from_world(x.to_local.inverse() * (*ring / 1.5), x.origin);
                }
            }
        }
        // Likewise a cube or pyramid: made here it spans -0.5 .. 0.5 of its scale, read from a file -0.25 .. 0.25 of
        // its record's rows, so one resized or turned here was saved half its size (an untouched one
        // goes through `save_as_made`). REBORN_NEWCUBE_HALF: as made, as before.
        if !reborn_core::envflag::flag("REBORN_NEWCUBE_HALF") {
            for &(i, ib) in &added {
                let span = |s: &reborn_core::scene::Shape| match s {
                    reborn_core::scene::Shape::Cube { min, max } => Some(*max - *min),
                    reborn_core::scene::Shape::Mesh(m) if m.primitive == Some("C3dPyramid") => Some(m.bounds().1 - m.bounds().0),
                    _ => None,
                };
                let (Some(x), Some(&k)) = (&scene.objects[i].xform, by_block.get(&ib)) else { continue };
                let (Some(a), Some(b)) = (span(&scene.objects[i].shape), span(&imp.scene.objects[k].shape)) else { continue };
                let f = a / b;
                if f.is_finite() && !f.abs_diff_eq(Vec3::ONE, 1e-6) {
                    let objs = placed.get_or_insert_with(|| scene.objects.clone());
                    objs[i].xform = reborn_core::scene::Xform::from_world(x.to_local.inverse() * Mat3::from_diagonal(f), x.origin);
                }
            }
        }
        let mut out = br3::save_edits(&data, &srcs, placed.as_deref().unwrap_or(&scene.objects), posed);
        // A new object still as it was made gets the original's own split: all of its shape
        // in the first matrix, the second the identity, the centre in full precision.
        // REBORN_NEWREC_M2: the template's first matrix and the rest in the second, as before.
        if !reborn_core::envflag::flag("REBORN_NEWREC_M2") {
            for &(i, _) in &added {
                let o = &scene.objects[i];
                let (Some(s), Some(x)) = (srcs.get(i).and_then(|s| s.as_ref()), &o.xform) else { continue };
                if let Some(m) = self.made.iter().rev().find(|m| m.name == o.name && m.to_local == x.to_local && m.origin == x.origin) {
                    br3::save_as_made(&mut out, s, &m.m1, &m.t2);
                }
            }
        }
        for &(k, ib) in &added_lights {
            if let Some(tr) = imp.light_blocks.iter().position(|&b| b == ib).and_then(|j| imp.light_tracks.get(j)) {
                br3::save_light_keys(&mut out, tr, reborn_core::wire::light_record(&scene.lights[k]).1);
            }
        }
        // Light Lab changes, of new lights and of the file's. REBORN_LIGHT_NOLABSAVE: lost, as before.
        if let (false, Ok(comp)) = (reborn_core::envflag::flag("REBORN_LIGHT_NOLABSAVE"), br3::Composite::parse(out.clone())) {
            for (k, l) in scene.lights.iter().enumerate().filter(|(_, l)| l.relit) {
                let Some(b) = self.light_file.get(k).copied().flatten().filter(|_| !fresh).or_else(|| added_lights.iter().find(|a| a.0 == k).map(|a| a.1)) else { continue };
                let (Some((off, len)), Some(j)) = (comp.block_range(b), imp.light_blocks.iter().position(|&i| i == b)) else { continue };
                br3::save_light_lab(&mut out, off, len, &imp.scene.lights[j], l);
            }
        }
        // A file's light that was moved, turned or resized here goes back with its new place
        // (real saves it: real/lm1, real/lm4). REBORN_LIGHT_NOEDIT: only its selection is saved.
        if let (false, false, Ok(comp)) = (fresh, reborn_core::envflag::flag("REBORN_LIGHT_NOEDIT"), br3::Composite::parse(out.clone())) {
            for (k, l) in scene.lights.iter().enumerate() {
                let (Some(e), Some(b)) = (l.moved, self.light_file.get(k).copied().flatten()) else { continue };
                let (Some((off, len)), Some(j)) = (comp.block_range(b), imp.light_blocks.iter().position(|&i| i == b)) else { continue };
                br3::save_light_place(&mut out, off, len, &imp.light_tracks[j], reborn_core::wire::light_record(&imp.scene.lights[j]), e);
            }
        }
        let edits: Vec<_> = edits_old.iter().map(|(i, m)| (*i, m, &scene.objects[*i].material)).collect();
        br3::save_materials(&mut out, &data, &srcs, &edits);
        // Family colours that differ from the record's go back with their family number: the one
        // chosen in the dialog, else the palette's, else the record's own (REBORN_NOFAMILYSAVE: none).
        if !reborn_core::envflag::flag("REBORN_NOFAMILYSAVE") {
            let fams: Vec<(usize, u32, [u8; 3])> = (0..n)
                .filter_map(|i| {
                    let (s, c) = (srcs[i].as_ref()?, scene.objects[i].wire?);
                    let rec = out.get(s.record..s.record + 0x1e4)?;
                    if br3::family_colour(rec, s.le) == Some(c) {
                        return None;
                    }
                    let w = |o: usize| {
                        let b: [u8; 4] = rec[o..o + 4].try_into().unwrap();
                        if s.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
                    };
                    let num = self.family_nums.get(&c).copied().or_else(|| family::COLOURS.iter().position(|k| *k == c).map(|k| k as u32)).unwrap_or(w(0x1dc));
                    Some((i, num, c))
                })
                .collect();
            if reborn_core::envflag::flag("REBORN_FAMDEBUG") {
                eprintln!("families {fams:?}; wires {:?}", scene.objects.iter().enumerate().map(|(i, o)| (i, o.wire, srcs[i].is_some())).collect::<Vec<_>>());
            }
            br3::save_families(&mut out, &srcs, &fams);
        }
        // The selection goes into the file, as real Bryce saves it (REBORN_NOFILESEL: left as read).
        if !reborn_core::envflag::flag("REBORN_NOFILESEL") {
            let sel = self.sel_all();
            for (i, s) in srcs.iter().enumerate() {
                if let Some(s) = s {
                    let in_group = self.file_chains.get(i).and_then(|c| c.first()).is_some_and(|g| sel_groups.contains(g));
                    br3::put_selected_bit(&mut out, s.record, s.le, sel.contains(&i) && !in_group);
                }
            }
        }
        // Locked as set in Object Attributes (REBORN_NOFILELOCK: left as read).
        if !reborn_core::envflag::flag("REBORN_NOFILELOCK") {
            for (i, s) in srcs.iter().enumerate() {
                if let Some(s) = s {
                    br3::put_locked_bits(&mut out, s.record, s.le, self.obj_flags.get(&i).is_some_and(|f| f[1]));
                }
            }
        }
        if let (Some(old), Some(new)) = (self.orig_sky, scene.sky.raw) {
            // Block offsets move when the file is restructured: find the sky record again.
            br3::save_sky(&mut out, imp.sky_save, &old, &new, Some((self.orig_floor, scene.sky.diffuse_floor)));
        }
        // Document Setup, Animation Setup and the current time. REBORN_DOC_NOSAVE: as the file had
        // them, as before.
        if !reborn_core::envflag::flag("REBORN_DOC_NOSAVE") {
            let mut d = br3::DocSave::default();
            let size = (self.doc_res.0 as u32, self.doc_res.1 as u32);
            d.size = (imp.doc_size != Some(size)).then_some(size);
            let k = imp.scene.screen_render.and_then(|(rw, _, _)| RENDER_RES.iter().position(|&(n, d)| (size.0 as usize * n / d).abs_diff(rw as usize) <= 1));
            if d.size.is_some() || k.unwrap_or(RES_1X) != self.render_res {
                let (n, q) = RENDER_RES[self.render_res.min(RENDER_RES.len() - 1)];
                d.render = Some(((size.0 as usize * n / q) as u32, (size.1 as usize * n / q) as u32));
            }
            if let Some(o) = imp.scene.render_opts {
                d.aa = (o[0].min(2) + 1 != self.doc_aa || self.aa_set).then_some(self.doc_aa.saturating_sub(1));
                d.report = (o[2] == 0 && self.report_time).then_some(true);
            }
            if let Some(a) = imp.anim {
                let end = if (a[4] - a[0]).abs() < 1e-3 { self.anim[0] } else { a[4].min(self.anim[0]) };
                let range = self.work_range.map_or([a[3].min(end), end], |r| [r.0 as f32, r.1 as f32]);
                for (i, v) in [self.anim[0], self.anim[1], self.time as f32, range[0], range[1]].into_iter().enumerate() {
                    d.anim[i] = (v != a[i] && !(i == 1 && a[1] <= 0.0)).then_some(v);
                }
            }
            if d != br3::DocSave::default() {
                br3::save_doc(&mut out, &d);
            }
        }
        // The objects' own keys go into their tracks last: a longer track moves what follows it.
        // REBORN_NOKEYSAVE: not saved, as before.
        if self.keys.values().any(|k| k.animated()) && !reborn_core::envflag::flag("REBORN_NOKEYSAVE") {
            if let Some(mut w) = reborn_core::br3write::Writer::new(out.clone()) {
                for (&i, ks) in &self.keys {
                    let Some(s) = srcs.get(i).and_then(|s| s.as_ref()) else { continue };
                    let new = added.iter().any(|a| a.0 == i);
                    if new && !ks.animated() {
                        continue;
                    }
                    let made = if new {
                        let Some(x) = placed.as_deref().unwrap_or(&scene.objects)[i].xform else { continue };
                        Some((x.to_local.inverse(), s.k, matches!(scene.objects[i].shape, reborn_core::scene::Shape::Terrain(_)), self.time))
                    } else {
                        None
                    };
                    if !ks.write(&mut w, s.block, made) {
                        eprintln!("bryce-reborn: {}: its keys could not be saved", scene.objects[i].name);
                    }
                }
                out = w.serialize();
            }
        }
        Some((path, out))
    }

    fn save(&mut self) -> Option<std::path::PathBuf> {
        self.commit_keys(false);
        let (path, out) = self.scene_bytes()?;
        let p = std::path::Path::new(&path);
        let dest = p.with_file_name(format!("{} (Bryce Reborn).br3", p.file_stem()?.to_string_lossy()));
        match std::fs::write(&dest, out) {
            Ok(()) => {
                eprintln!("bryce-reborn: saved {}", dest.display());
                UNCHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
                // Preferences ▸ Save image with scene: a render alongside, named like the scene.
                if let (true, Some(scene)) = (self.prefs.image_with_scene, self.visible_scene()) {
                    let (w, h) = self.doc_res;
                    // Normal antialiasing is the tracer's own sweep (aa 1); only Fine Art
                    // supersamples. REBORN_AA_SUPER: 2 x 2 for Normal too, as before.
                    let aa = if self.doc_aa == 2 && !reborn_core::envflag::flag("REBORN_AA_SUPER") { 1 } else { self.doc_aa.max(1) as usize };
                    let rgb = scene.render(&RenderSettings { width: w, height: h, aa, max_depth: reborn_core::render::bryce_max_depth() });
                    write_png(&dest.with_extension("png"), w, h, &rgb).ok();
                }
                self.prefs.last_scene = Some(dest.display().to_string());
                self.prefs.save();
                Some(dest)
            }
            Err(e) => {
                eprintln!("bryce-reborn: save failed: {e}");
                None
            }
        }
    }

    /// Run a menu command (four-character codes from menus.dat).
    fn command(&mut self, el: &ActiveEventLoop, cmd: &str) {
        if self.command_core(cmd) {
            el.exit();
        }
    }

    /// `command` from the event handler, which leaves ending the program to its caller.
    fn command_here(&mut self, cmd: &str) {
        if self.command_core(cmd) {
            QUIT.with(|q| q.set(true));
        }
    }

    /// Put up "Do you want to save your changes?" (saverevert.dat's "save changes" elements on
    /// 236 grey, each button its "normal" picture); `next` is the command that follows Save or
    /// Don't Save. False when the dialog file is missing: the caller then goes straight on.
    ///
    /// Only a changed document asks (Bryce 3D.exe 0x43aa0f for New: bit 0 of the document's flag
    /// word picks between this dialog and Document Setup; the same test at 0x43ad88 for Revert).
    /// Real duck: Ctrl+S, then Ctrl+N opens Document Setup at once and Ctrl+O the file list
    /// (real/dirty_a). Which actions set the bit again is not read from the program: here any
    /// command other than these, any click in the window and any undo step does.
    /// REBORN_ASK_ALWAYS: ask whatever the state, as before.
    fn ask_save(&mut self, next: &str) -> bool {
        if UNCHANGED.load(std::sync::atomic::Ordering::Relaxed) && !reborn_core::envflag::flag("REBORN_ASK_ALWAYS") {
            return false;
        }
        self.form = form::Form::open_on(&self.bryce, "saverevert.dat", &[], &[], &[], &["revert"], [236, 236, 236, 255]).and_then(|mut f| {
            for (e, i) in [("save", "save normal"), ("save cancel", "cancel normal"), ("dont save", "dont save normal")] {
                f.pictures.push((e.into(), f.image(i)?.clone()));
            }
            f.set_buttons("save", "save cancel");
            f.actions.push("dont save".into());
            Some((format!("savechg {next}"), f))
        });
        if self.form.is_some() {
            self.refresh();
        }
        self.form.is_some()
    }

    /// Run a menu command; returns true when the app should quit.
    fn command_core(&mut self, cmd: &str) -> bool {
        eprintln!("bryce-reborn: menu command {cmd}");
        if !matches!(cmd, "save" | "svas" | "ndoc" | "ndoc2" | "open" | "open2" | "quit" | "quit2" | "rvrt" | "rvrt2") {
            UNCHANGED.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        match cmd {
            // Quit and Open ask the same question first (real/pr_open: Ctrl+O and Ctrl+Q on the
            // untouched duck both put up the 259 x 50 save question; Escape takes it down and
            // leaves the screen as it was). REBORN_QUIT_NOPROMPT, REBORN_OPEN_NOPROMPT: as before.
            "quit" if !reborn_core::envflag::flag("REBORN_QUIT_NOPROMPT") && self.ask_save("quit2") => {}
            "quit" | "quit2" => return true,
            "open" if !reborn_core::envflag::flag("REBORN_OPEN_NOPROMPT") && self.ask_save("open2") => {}
            "save" | "svas" => {
                self.save();
                // The status text is empty after a save in the wireframe view, as after the
                // other keys (real duck, Ctrl+S: the two lines gone, the time left, real/closebtn
                // s3); the render view's name and size stay (real/dirty_a s1 is s0).
                // REBORN_SAVE_INFO: the text kept.
                if !self.rendered && !reborn_core::envflag::flag("REBORN_SAVE_INFO") {
                    self.ws.info = Vec::new();
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            // File > New opens Document Setup over the document still open, titled "Untitled"
            // with the new document's 640 x 480 (real/nd_sph2); the new document is made when
            // it is confirmed (real/nd_sph3; `close_form`). REBORN_NEWDOC_NOSETUP: made at
            // once, as before.
            "ndoc" if reborn_core::envflag::flag("REBORN_NEWDOC_NOSETUP") => self.make_new_document(),
            // File > New first asks "Do you want to save your changes?": saverevert.dat's "save
            // changes" elements on 236 grey, centred, each button its "normal" picture (Save's is
            // the dark one)
            // (real/nd_sph/s1.png; it asks on a scene just opened and untouched too,
            // real/nd_clean). Cancel leaves everything as it was (real/nd_prompt/s2.png equals
            // s0), Save writes the scene and goes on to Document Setup (s4, saved.br3), Don't
            // Save goes on without (real/nd_sph2). "ndoc2" is the step after the question.
            // REBORN_NEWDOC_NOPROMPT: no question, as before.
            "ndoc" if !reborn_core::envflag::flag("REBORN_NEWDOC_NOPROMPT") && self.ask_save("ndoc2") => {}
            "rndr" | "crnd" => {
                self.rendered = true;
                MENU_RENDER.store(true, std::sync::atomic::Ordering::Relaxed);
                WANT_REPORT.store(true, std::sync::atomic::Ordering::Relaxed);
                self.render_doc();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            "undo" => self.undo(),
            "redo" => self.redo(),
            "cler" => self.delete_selected(),
            "grup" => self.group_selected(true),
            "ugrp" => self.group_selected(false),
            "sela" => {
                let n = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
                // The session's lights too: real duck with two new radial lights reads "6
                // objects" / "2836 polygons" and has both red (real/ml1 s7).
                // REBORN_SELA_NOLIGHTS: the objects only, as before.
                let nl = self.scene_data.as_ref().map_or(0, |s| s.lights.len());
                let ls: Vec<usize> = if reborn_core::envflag::flag("REBORN_SELA_NOLIGHTS") { Vec::new() } else { (0..nl).filter(|&k| self.light_pos.get(k).copied().flatten().is_some()).collect() };
                if ls.is_empty() {
                    self.set_selection((0..n).collect());
                    self.refresh();
                } else {
                    self.select_mixed((0..n).collect(), ls);
                }
            }
            "desa" => {
                self.set_selection(Vec::new());
                self.refresh();
            }
            "invs" => {
                let n = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
                let cur = self.sel_all();
                self.set_selection((0..n).filter(|i| !cur.contains(i)).collect());
                self.refresh();
            }
            "edit" => {
                self.open_tedit();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            "expt" | "drnd" => {
                let (num, den) = RENDER_RES[self.render_res.min(RENDER_RES.len() - 1)];
                let (w, h) = ((self.doc_res.0 * num / den).max(8), (self.doc_res.1 * num / den).max(8));
                let t0 = std::time::Instant::now();
                self.export_image(w, h);
                if self.report_time {
                    self.overlay = Some(format!("RENDER REPORT\n{w} x {h} rendered in {:.1} s", t0.elapsed().as_secs_f32()));
                }
            }
            "mrnd" => {
                self.render_animation(320, 240);
            }
            "attr" => {
                self.open_attrs();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            "emat" => {
                self.open_matlab();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            "dupl" => self.duplicate_selected(),
            "dset" | "ndoc" | "ndoc2" => {
                DSET_SHOWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let new = cmd != "dset";
                let cmd = if new { "ndoc" } else { cmd };
                // New's dialog starts from the open document's size, not from 640 x 480: real
                // lighttut (480 x 360), Ctrl+N: "480" x "360" with 1 : 1.00 at 480 x 360, and the
                // new document is that size (real/keynew s2, s3). REBORN_NEWDOC_640: 640 x 480.
                let doc_res = if new && reborn_core::envflag::flag("REBORN_NEWDOC_640") { (640, 480) } else { self.doc_res };
                let (w, h) = (doc_res.0 as f32, doc_res.1 as f32);
                let g = gcd(doc_res.0, doc_res.1).max(1) as f32;
                let aa = ["check aa", "check aa normal", "check aa fine"];
                let res: Vec<String> = (0..RENDER_RES.len()).map(|k| format!("render res {k}")).collect();
                let res_ref: Vec<&str> = res.iter().map(|s| s.as_str()).collect();
                // AntiAliasing is a check of its own with Normal / Superfine as its choice. Real
                // duck (flag word 0x23bf) and animatecamera (0x63bf) both open with all three off,
                // so it is not the document's 0x2000 / 0x4000 bit: shown on only after
                // "Antialiased Render" (doc_aa 2). REBORN_FORM_OLD keeps one radio group.
                let old = reborn_core::envflag::flag("REBORN_FORM_OLD");
                let aa_on = self.doc_aa >= 2 && !new;
                let fine = self.doc_aa == 3 && !reborn_core::envflag::flag("REBORN_DSET_AAOLD");
                let aa_checks: Vec<(&str, bool)> = if old {
                    aa.iter().enumerate().map(|(k, n)| (*n, k as u32 == self.doc_aa)).collect()
                } else {
                    vec![("check aa", aa_on), ("check aa normal", aa_on && !fine), ("check aa fine", aa_on && fine)]
                };
                let checks: Vec<(&str, bool)> = aa_checks
                    .into_iter()
                    .chain([("constrain prop", true), ("check report", self.report_time)])
                    .chain(res_ref.iter().enumerate().map(|(k, n)| (*n, k == if new { RES_1X } else { self.render_res })))
                    .collect();
                let (dw, dh) = doc_res;
                let aa_group: &[&str] = if old { &aa } else { &aa[1..] };
                let title = self.scene.as_deref().filter(|_| !new).and_then(|p| std::path::Path::new(p).file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_else(|| "Untitled".into());
                self.form = form::Form::open(&self.bryce, "docsetup.dat", &[("doc res x", w), ("doc res y", h), ("doc aspect x", w / g), ("doc aspect y", h / g)], &checks, &[aa_group, &res_ref]).map(|mut f| {
                    // Render resolution: a multiple of the document size, as Bryce lists it.
                    for (k, (num, den)) in RENDER_RES.iter().enumerate() {
                        let (rw, rh) = (dw * num / den, dh * num / den);
                        f.labels.push((format!("render res {k} title"), if old { format!("{num}:{den}  ({rw} x {rh})") } else { format!("{rw} x {rh}") }));
                    }
                    if !old {
                        // Rows with the ixtx ratio on the left; the document's name over the fields.
                        f.rows = res.clone();
                        // REBORN_DSET_AAOLD: three checks of their own, Superfine not kept.
                        if !reborn_core::envflag::flag("REBORN_DSET_AAOLD") {
                            f.owner = Some(("check aa".into(), vec!["check aa normal".into(), "check aa fine".into()]));
                        }
                        f.labels.push(("doc title".into(), title));
                        f.focus(0);
                    }
                    f.actions = (0..DOC_PRESETS.len()).map(|k| format!("doc size{k}")).collect();
                    (cmd.to_string(), f)
                });
            }
            "aset" => {
                let (d, fps) = (self.anim[0].max(0.0), self.anim[1].max(1.0));
                let ((c, cn), (dd, dn)) = (aset_split(self.time as f32, fps), aset_split(d, fps));
                // The "Current" menu's three times; the working range defaults to the whole
                // animation (real duck: Working Range Low reads 0).
                let (lo, hi) = self.work_range.unwrap_or((0.0, d as f64));
                self.aset_vals = [self.time, lo, hi];
                self.aset_mode = 0;
                let f: Vec<(&str, f32)> = vec![
                    ("text cur hour", c[0]), ("text cur minute", c[1]), ("text cur second", c[2]), ("text cur frame", c[3]),
                    ("text dur hour", dd[0]), ("text dur minute", dd[1]), ("text dur second", dd[2]), ("text dur frame", dd[3]),
                    ("text fps", fps), ("text cur number", cn), ("text dur number", dn),
                ];
                let modes = ["check once", "check repeat", "check pendulum"];
                let tf = self.time_frames;
                // Real Animation Setup on duck and oldcanyon opens with "Extend or Clip" set;
                // REBORN_ASET_SCALE keeps the old "Scale" default.
                let scale = reborn_core::envflag::flag("REBORN_ASET_SCALE");
                self.form = form::Form::open(&self.bryce, "edittime.dat", &f, &[("check once", self.play_mode == 0), ("check repeat", self.play_mode == 1), ("check pendulum", self.play_mode == 2), ("check time", !tf), ("check frames", tf), ("check scale", scale), ("check crop", !scale)], &[&modes, &["check time", "check frames"], &["check scale", "check crop"]]).map(|mut f| {
                    // "text mode" names the display mode; clicking it switches SMPTE / frames.
                    // Real capture (duck, oldcanyon): the label reads "Current" in its ixtx style.
                    let cur = if reborn_core::envflag::flag("REBORN_FORM_OLD") { if tf { "Frames" } else { "SMPTE" } } else { "Current" };
                    f.labels.push(("text mode".into(), cur.into()));
                    f.actions.push("text mode".into());
                    (cmd.to_string(), f)
                });
            }
            "mrep" => {
                if self.selected.is_some() {
                    let f = [("quanity", 3.0), ("offset x", 1.0), ("offset y", 0.0), ("offset z", 0.0), ("rotate x", 0.0), ("rotate y", 0.0), ("rotate z", 0.0), ("scale x", 100.0), ("scale y", 100.0), ("scale z", 100.0)];
                    self.form = form::Form::open(&self.bryce, "replicate.dat", &f, &[("scale translation check", false)], &[]).map(|f| (cmd.to_string(), f));
                }
            }
            "pref" => {
                let p = &self.prefs;
                let checks = [("def state", !p.reopen_last), ("prev state", p.reopen_last), ("image with scene", p.image_with_scene), ("objs in view", p.create_in_view), ("objs in world center", !p.create_in_view), ("copy sky", p.copy_sky)];
                // Memory section: Bryce Reborn shows the machine's cores and the share used for rendering.
                let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
                let share = p.render_share;
                self.form = form::Form::open(&self.bryce, "prefs.dat", &[("percent used", share as f32)], &checks, &[&["def state", "prev state"], &["objs in view", "objs in world center"]]).map(|mut f| {
                    f.texts.push(("total ram".into(), format!("{cores} cores")));
                    f.texts.push(("current ram".into(), format!("{} thr", render_threads(share))));
                    f.actions.push("percent arrows".into());
                    (cmd.to_string(), f)
                });
            }
            "crep" => self.create_path(),
            "objlib" | "matlib" => {
                let kind = if cmd == "objlib" { objlib::Kind::Objects } else { objlib::Kind::Materials };
                if let Some(mut l) = objlib::ObjLib::load(&self.bryce, kind) {
                    // With objects selected the preview shows them (real/oadd).
                    if !reborn_core::envflag::flag("REBORN_OBJLIB_NOSELPREV") {
                        l.current = self.scene_data.as_ref().and_then(|sc| objlib::selection_preview(kind, sc, &self.sel_all()));
                    }
                    let fonts = &self.ws.fonts;
                    self.form = l.open(&self.bryce, &|f, s, z| fonts.get(f).map_or(s.len() as f32 * z * 0.5, |x| x.width(s, z))).map(|f| (cmd.to_string(), f));
                    self.objlib = Some(l);
                }
            }
            "skylib" => {
                if let Some(mut l) = skylib::SkyLib::load(&self.bryce) {
                    l.current = self.scene_data.as_ref().map(|sc| skylib::sky_preview(sc));
                    self.form = l.open(&self.bryce).map(|f| (cmd.to_string(), f));
                    self.skylib = Some(l);
                }
            }
            "esky" => {
                let Some(sc) = &self.scene_data else { return true };
                let s = skyedit::SkyEdit::from_sky(&sc.sky, self.scene.as_deref().map(std::path::Path::new));
                self.form = s.open(&self.bryce).map(|f| (cmd.to_string(), f));
                self.skyedit = Some(s);
            }
            "e3tr" => {
                // 3D Transformations (edit3dtrans.dat): offset, rotate (degrees) and scale (%)
                // applied to the selection on OK.
                let f = [("offset x", 0.0), ("offset y", 0.0), ("offset z", 0.0), ("rotate x", 0.0), ("rotate y", 0.0), ("rotate z", 0.0), ("scale x", 100.0), ("scale y", 100.0), ("scale z", 100.0)];
                self.form = form::Form::open(&self.bryce, "edit3dtrans.dat", &f, &[], &[]).map(|f| (cmd.to_string(), f));
            }
            "e3dT" => self.open_dte(),
            "e2dP" => {
                PICT_NEW.store(false, std::sync::atomic::Ordering::Relaxed);
                // The selection's picture texture, if it has one, starts in the editor.
                let cur = self.selected.and_then(|i| self.scene_data.as_ref()?.objects.get(i)).and_then(|o| match &o.material.texture {
                    reborn_core::material::Texture::Picture { pict, .. } => Some((*pict.image).clone()),
                    _ => None,
                });
                self.pictedit = pictedit::PictEdit::open(&self.bryce, cur, &|p| load_image(p));
            }
            "flya" => {
                // Flyaround toggles; any click stops it.
                self.flyaround = match self.flyaround {
                    Some(_) => None,
                    None => Some((std::time::Instant::now(), 0.0)),
                };
                self.update_doc();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            "open" | "open2" | "mrge" | "impt" | "pict" | "2dpc" | "gelp" | "tpic" | "pe_pict" | "pe_alpha" | "pe_total" | "pe_list" => {
                let cmd = if cmd == "open2" { "open" } else { cmd };
                let start = self.scene.as_ref().and_then(|p| std::path::Path::new(p).parent().map(|d| d.to_path_buf())).filter(|d| d.is_dir()).unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
                let (title, exts): (&str, &[&str]) = match cmd {
                    "open" => ("Open Scene", &["br3"]),
                    "mrge" => ("Merge Scene", &["br3"]),
                    "impt" => ("Import Object", &["obj", "dxf"]),
                    "2dpc" => ("Picture for 2D Face", &["bmp", "png"]),
                    "gelp" => ("Picture Gel", &["bmp", "png"]),
                    "tpic" => ("Terrain Picture Source", &["bmp", "png"]),
                    "pe_list" => ("Open Picture List (any picture in the folder)", &["bmp", "png"]),
                    c if c.starts_with("pe_") => ("Load Picture", &["bmp", "png"]),
                    _ => ("Open Image", &["bmp", "png"]),
                };
                self.browse = Some((cmd.to_string(), browser::Browser::open(title, &start, exts)));
            }
            "copy" | "cut " => {
                let sel = self.sel_all();
                if let Some(sc) = &self.scene_data {
                    let lit = self.lights_edited();
                    if !sel.is_empty() || !lit.is_empty() {
                        self.clip = sel.iter().filter_map(|&i| sc.objects.get(i).cloned()).collect();
                        self.clip_lights = lit.iter().map(|&k| sc.lights[k].clone()).collect();
                    }
                }
                if cmd == "cut " {
                    self.delete_selected();
                }
            }
            "pste" => self.paste(),
            "cpmt" => {
                if let (Some(sc), Some(i)) = (&self.scene_data, self.selected) {
                    self.clip_mat = sc.objects.get(i).map(|o| o.material.clone());
                }
            }
            "pamt" => {
                if let Some(m) = self.clip_mat.clone() {
                    self.checkpoint();
                    for i in self.sel_all() {
                        if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) {
                            o.material = m.clone();
                        }
                        if let Some(Some(k)) = self.links.get(i) {
                            self.mat_edited.insert(*k);
                        }
                    }
                    self.rendered = false;
                    self.refresh();
                }
            }
            "cpma" => {
                if let (Some(sc), Some(i)) = (&self.scene_data, self.selected) {
                    self.clip_xform = sc.objects.get(i).and_then(|o| o.xform).map(|x| (x.to_local.inverse(), x.origin));
                }
            }
            "pama" => {
                if let Some((m, t)) = self.clip_xform {
                    self.checkpoint();
                    for i in self.sel_all() {
                        if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) {
                            o.xform = Xform::from_world(m, t);
                        }
                    }
                    self.rendered = false;
                    self.refresh();
                }
            }
            "repl" => self.replicate(1),
            "rese" => self.reset_objects(),
            // Revert to Saved asks first when the document has changed: saverevert.dat's "revert
            // changes" elements, its own dialog object in the original (Bryce 3D.exe 0x43ad88:
            // shown when bit 0 of the document's flag word is set, otherwise the file is read
            // again at once). Its look is from the dialog file alone: the original's was not
            // captured (its menu bar could not be driven in the test rig).
            // REBORN_REVERT_NOPROMPT: no question.
            "rvrt" if self.scene.is_some() && !reborn_core::envflag::flag("REBORN_REVERT_NOPROMPT") && !UNCHANGED.load(std::sync::atomic::Ordering::Relaxed) && {
                self.form = form::Form::open_on(&self.bryce, "saverevert.dat", &[], &[], &[], &["save", "dont save"], [236, 236, 236, 255]).and_then(|mut f| {
                    for (e, i) in [("revert", "revert normal"), ("revert cancel", "cancel normal")] {
                        f.pictures.push((e.into(), f.image(i)?.clone()));
                    }
                    f.set_buttons("revert", "revert cancel");
                    Some(("savechg rvrt2".to_string(), f))
                });
                self.form.is_some()
            } =>
            {
                self.refresh();
            }
            "rvrt" | "rvrt2" => {
                if self.scene.is_some() {
                    self.checkpoint();
                    self.scene_data = None;
                    self.load_scene();
                    self.selected = None;
                    self.also.clear();
                    self.as_box.clear();
                    self.rendered = false;
                    self.refresh();
                }
            }
            "obox" | "olat" => {
                for i in self.sel_all() {
                    self.as_box.retain(|&k| k != i);
                    if cmd == "obox" {
                        self.as_box.push(i);
                    }
                }
                self.refresh();
            }
            "resp" => {
                // Reset Palettes: Create palette, camera view, no menus or overlays.
                self.ws.switch_tab(0);
                self.ws.open_menu = None;
                self.overlay = None;
                for _ in 0..8 {
                    if self.view == 0 {
                        break;
                    }
                    self.next_view();
                }
                self.refresh();
            }
            "pgst" => {
                // Page Setup: cycle the print size.
                const SIZES: [(usize, usize); 4] = [(640, 480), (800, 600), (1024, 768), (1600, 1200)];
                let k = SIZES.iter().position(|&s| s == self.print_size).map_or(0, |k| (k + 1) % SIZES.len());
                self.print_size = SIZES[k];
                self.overlay = Some(format!("PAGE SETUP\nPrint size {} x {}\n(choose Page Setup again to change)", self.print_size.0, self.print_size.1));
            }
            "prnt" => {
                // Print: render at the page size to "<scene> print.png" for any printer or viewer.
                if let Some(scene) = self.visible_scene() {
                    let (w, h) = self.print_size;
                    let rgb = scene.render(&RenderSettings { width: w, height: h, aa: 2, max_depth: reborn_core::render::bryce_max_depth() });
                    let out = std::path::PathBuf::from(format!("{} print.png", self.export_base().display()));
                    self.overlay = Some(match write_png(&out, w, h, &rgb) {
                        Ok(()) => format!("PRINT\nPrinted to {}", out.display()),
                        Err(e) => format!("PRINT\nPrint failed: {e}"),
                    });
                    eprintln!("bryce-reborn: printed {}", out.display());
                }
            }
            "help" => {
                let hlp = self.bryce.join("Bryce 3D.hlp");
                self.overlay = Some(format!(
                    "HELP\nBryce's own help file: {}\nClick objects to select; shift-click adds.\nDrag the Edit tools to move, rotate, resize.\nCtrl+Z undo, Ctrl+S save as \"(Bryce Reborn)\".\nObjects > Attributes for exact values.\nClick anywhere to close.",
                    hlp.display()
                ));
            }
            "abot" => self.overlay = Some("ABOUT\nBryce Reborn - a fan-made native port of Bryce 3D (1997).\nArt and data come from your own Bryce install.\nClick anywhere to close.".into()),
            _ => {}
        }
        false
    }

    /// Objects ▸ Create Path: the selected objects' motion, sampled once per frame across the
    /// animation, becomes a path drawn in the wireframe (objects that don't move get none).
    fn create_path(&mut self) {
        let sel = self.sel_all();
        let Some((bytes, _)) = &self.source else { return };
        let (dur, fps) = (self.anim[0].max(0.0) as f64, self.anim[1].max(1.0) as f64);
        let n = ((dur * fps).round() as usize).clamp(1, 2000);
        let frames: Vec<_> = (0..=n).filter_map(|k| reborn_core::br3::import_at(bytes.clone(), Some(k as f64 / fps)).ok()).collect();
        for i in sel {
            let Some(Some(k)) = self.links.get(i).copied() else { continue };
            let pts: Vec<Vec3> = frames.iter().filter_map(|f| f.scene.objects.get(k).and_then(|o| o.xform).map(|x| x.origin)).collect();
            let moves = pts.windows(2).any(|w| (w[0] - w[1]).length() > 1e-4);
            if moves {
                eprintln!("bryce-reborn: path for object {i}: {} points", pts.len());
                self.paths.insert(i, pts);
            } else {
                self.paths.remove(&i);
            }
        }
        self.refresh();
    }

    /// Clicks on palette elements that aren't drags, creates or the time/align buttons.
    /// Returns true when handled. `alt` is the option key (store instead of recall on memory dots).
    fn palette_action(&mut self, name: &str, x: i32, y: i32, alt: bool) -> bool {
        if name == "sky&fog plopup" && skylib::enabled() {
            self.command_core("skylib");
            return true;
        }
        if name == "create plopup" && objlib::enabled() {
            self.command_core("objlib");
            return true;
        }
        if name == "edit plopup" && objlib::enabled() {
            self.command_core("matlib");
            return true;
        }
        if !reborn_core::envflag::flag("REBORN_POPUP_OLD") {
            if let Some((items, ticks)) = self.option_menu(name) {
                self.popup = Some((name.to_string(), items, x, y));
                self.popup_ticks = ticks;
                return true;
            }
        }
        let items: &[&str] = match name {
            "render options menu" => &["Fast Preview", "Normal Render", "Antialiased Render", "Render All"],
            "trackball options menu" => &["Free Rotation", "Center Selection", "Reset Camera"],
            "camera options menu" => &["Center to Selection", "Eye Level Camera", "Reset Camera", "Edit Current Camera..."],
            "view options menu" => &["Camera View", "Top View", "Bottom View", "Front View", "Back View", "Left View", "Right View"],
            "nano preview options menu" => &["Full Scene", "Sky Only", "Textures On", "Textures Off"],
            "materials options" => &["Copy Material", "Paste Material", "Edit Material..."],
            "resize options" => &["Reset Size", "Double Size", "Halve Size"],
            "rotate options" => &["Reset Rotation", "Turn 90 X", "Turn 90 Y", "Turn 90 Z"],
            "reposition options" => &["Land Object", "Center at Origin", "Reset to Defaults"],
            "randomize options" => &["Randomize Size", "Randomize Rotation", "Randomize Position", "Randomize All"],
            "convert object" => &["convert to sphere", "convert to cube", "convert to cylinder", "convert to cone", "convert to torus", "convert to pyramid"],
            "sky&fog menu" => &["Randomize Sky", "Reset Sky", "Save Sky to Dot 1"],
            "sky mode menu" => &["Soft Sky", "Darker Sky", "Custom Sky", "Atmosphere Off"],
            _ => &[],
        };
        if !items.is_empty() {
            self.popup = Some((name.to_string(), items.iter().map(|s| s.to_string()).collect(), x, y));
            self.popup_ticks = Vec::new();
            return true;
        }
        match name {
            "edit material" => self.command_core("emat"),
            "edit object" if self.selected.is_none() && self.sel_light.is_some() => {
                self.open_lightlab(self.sel_light.unwrap());
                false
            }
            "edit object" => {
                let terrain = self.selected.and_then(|i| self.scene_data.as_ref()?.objects.get(i)).is_some_and(|o| matches!(o.shape, reborn_core::scene::Shape::Terrain(_)));
                if terrain { self.open_tedit() } else { self.open_attrs() }
                false
            }
            "align all" => {
                for a in 0..3 {
                    self.align(a, 1);
                }
                false
            }
            "randomize control" => {
                self.randomize(self.random_amount);
                false
            }
            "textures on/off button" => {
                self.nano_textures = !self.nano_textures;
                self.update_doc();
                false
            }
            "preview mode button" => {
                self.nano_sky_only = !self.nano_sky_only;
                self.update_doc();
                false
            }
            "view 0 dot" => {
                // Memory dot: option-click stores the camera, click recalls it.
                if let Some(sc) = &mut self.scene_data {
                    match (&self.saved_view, alt) {
                        (Some(c), false) => sc.camera = c.clone(),
                        _ => self.saved_view = Some(sc.camera.clone()),
                    }
                }
                self.rendered = false;
                self.refresh();
                false
            }
            n if n.starts_with("sky ") && n.ends_with(" dot") => {
                let Some(k) = n[4..n.len() - 4].parse::<usize>().ok().filter(|k| *k < 6) else { return false };
                if let Some(sc) = &mut self.scene_data {
                    match (&self.saved_skies[k], alt) {
                        (Some(sky), false) => sc.sky = sky.clone(),
                        _ => self.saved_skies[k] = Some(sc.sky.clone()),
                    }
                }
                self.sync_sky_states();
                self.rendered = false;
                self.refresh();
                false
            }
            "randomize button" => {
                self.randomize_sky();
                false
            }
            "sun / moon" => {
                if let Some(sc) = &mut self.scene_data {
                    sc.sky.night = if sc.sky.night > 0.0 { 0.0 } else { 1.0 };
                    sc.sky.sun_dir.y = if sc.sky.night > 0.0 { -sc.sky.sun_dir.y.abs() } else { sc.sky.sun_dir.y.abs() };
                }
                self.rendered = false;
                self.refresh();
                false
            }
            // The square button. Its element is named "auto key", but its help label is "Stop"
            // and that is what it does. REBORN_STOP_AUTOKEY: turns auto-key on and off, as before.
            "auto key" if !reborn_core::envflag::flag("REBORN_STOP_AUTOKEY") => {
                self.playing = None;
                self.refresh();
                false
            }
            "add key" | "del key" => {
                self.key_selected(name == "add key" && !alt);
                false
            }
            "auto key" => {
                self.auto_key = !self.auto_key;
                self.ws.states.insert("auto key".into(), self.auto_key as usize);
                false
            }
            "key controls" => {
                // + adds a key for the selection at the current time; option-click removes it.
                self.key_selected(!alt);
                false
            }
            "time room button" => {
                self.open_timeroom();
                false
            }
            "page flip" if !reborn_core::envflag::flag("REBORN_NOPAGEFLIP") => {
                self.ws.flip_palette();
                false
            }
            // The selection palette (see `select_type`). REBORN_NOSELPAL: its icons and arrows
            // do nothing, as before.
            n if SEL_TYPES.contains(&n) && !reborn_core::envflag::flag("REBORN_NOSELPAL") => {
                self.select_type(SEL_TYPES.iter().position(|t| *t == n).unwrap_or(0));
                false
            }
            // Solo Selection (see `toggle_solo`). REBORN_NOSOLO: nothing, as before.
            "solo mode" if !reborn_core::envflag::flag("REBORN_NOSELPAL") && !reborn_core::envflag::flag("REBORN_NOSOLO") => {
                self.toggle_solo();
                false
            }
            // While Solo Selection is on the arrows do nothing: Next twice on a solo skull leaves
            // it as it is (real/sp8 s6, s7).
            "sel next object" | "sel prev object" | "sel last object" | "sel first object" if self.solo.is_some() => false,
            // Alternate VCR Mode: the large arrows step through the objects, the small ones
            // through the families (see `step_all`). REBORN_NOALTVCR: as without it.
            "sel next object" | "sel prev object" if self.alt_vcr && !reborn_core::envflag::flag("REBORN_NOSELPAL") && !reborn_core::envflag::flag("REBORN_NOALTVCR") => {
                self.step_all(if name == "sel next object" { 1 } else { -1 });
                false
            }
            "sel last object" | "sel first object" if self.alt_vcr && !reborn_core::envflag::flag("REBORN_NOSELPAL") && !reborn_core::envflag::flag("REBORN_NOALTVCR") => {
                self.step_family(if name == "sel last object" { 1 } else { -1 });
                false
            }
            "sel next object" | "sel prev object" if !reborn_core::envflag::flag("REBORN_NOSELPAL") => {
                self.step_type(if name == "sel next object" { 1 } else { -1 });
                false
            }
            "sel last object" | "sel first object" if !reborn_core::envflag::flag("REBORN_NOSELPAL") => {
                self.step_object(if name == "sel last object" { 1 } else { -1 });
                false
            }
            // Real oldcanyon (real/dcA, dcB): the camera nudged by the trackball redraws the wireframe
            // pixel for pixel the same with and without a click on Depth Cue first, and the button looks
            // the same, so the click changes nothing on screen. Ours does the same; the fading toggle is
            // kept for the modern UI and REBORN_DEPTHCUE.
            "depth cue control" if !self.prefs.modern_ui && !reborn_core::envflag::flag("REBORN_DEPTHCUE") => false,
            "depth cue control" => {
                self.depth_cue = !self.depth_cue;
                if self.depth_cue {
                    self.ws.options_on.insert("depth cue control".into());
                } else {
                    self.ws.options_on.remove("depth cue control");
                }
                self.update_doc();
                false
            }
            "zoom in" | "zoom out" => {
                // One zoom-in click scales the camera's 2D zoom by 2/3: real oldcanyon saved before and
                // after a click stores 0.60150 then 0.40100 (doubles at 0x5688/0x5858/0x6284/0x628c of
                // the saved file). REBORN_ZOOMK=<k> for another step (1.25 was the old one).
                let zk: f32 = std::env::var("REBORN_ZOOMK").ok().and_then(|v| v.parse().ok()).unwrap_or(1.5);
                let k = if name == "zoom in" { zk } else { 1.0 / zk };
                if let Some(sc) = &mut self.scene_data {
                    match &mut sc.camera.ortho {
                        Some(e) => *e /= k,
                        // The 2D zoom scales the image plane's half extent (wire::Projector), so zooming in
                        // divides it. REBORN_ZOOMBACK: multiplied, as before (which zoomed out).
                        None if reborn_core::envflag::flag("REBORN_ZOOMBACK") => sc.camera.zoom = (sc.camera.zoom.0 * k, sc.camera.zoom.1 * k),
                        None => sc.camera.zoom = (sc.camera.zoom.0 / k, sc.camera.zoom.1 / k),
                    }
                }
                self.rendered = false;
                self.refresh();
                false
            }
            _ => return false,
        };
        true
    }

    /// Objects ▸ Edit Current Camera (editcamera.dat): placement, target, field of view, 2D pan and
    /// zoom, and the camera's trackball mode.
    fn open_camera(&mut self) {
        let Some(sc) = &self.scene_data else { return };
        let c = &sc.camera;
        let f = (c.target - c.position).normalize_or_zero();
        let yaw = f.x.atan2(-f.z).to_degrees();
        let pitch = f.y.clamp(-1.0, 1.0).asin().to_degrees();
        let bank = c.up.map_or(0.0, |u| {
            let right = f.cross(Vec3::Y).normalize_or_zero();
            let up0 = right.cross(f);
            u.dot(right).atan2(u.dot(up0)).to_degrees()
        });
        let fields = [
            ("offset x", c.position.x), ("offset y", c.position.y), ("offset z", c.position.z),
            ("origin x", c.target.x), ("origin y", c.target.y), ("origin z", c.target.z),
            ("rotate x", pitch), ("rotate y", yaw), ("rotate z", bank),
            ("field of view", c.fov_deg), ("pan h", c.pan.0), ("pan v", c.pan.1), ("scale", c.zoom.0 * 100.0),
        ];
        let modes = ["trackball check", "center check", "tripod check", "free check"];
        let checks: Vec<(&str, bool)> = modes.iter().enumerate().map(|(k, n)| (*n, k == self.cam_mode)).chain([("hidden check", false), ("locked check", false), ("show as box check", false), ("show origin check", false)]).collect();
        self.form = form::Form::open_skipping(&self.bryce, "editcamera.dat", &fields, &checks, &[&modes], &["tab 2", "tab 3", "link", "anim", "flags grayed", "disabled", "single tab"]).map(|mut f| {
            f.texts.push(("object name".into(), self.camera_name.clone()));
            if let Ok(ui) = reborn_core::ui::UiFile::load(&self.bryce.join("Data").join("editcamera.dat")) {
                f.tabs = Some(tabs::Tabs::new(&ui, self.camera_la.clone()));
            }
            ("camera".to_string(), f)
        });
    }

    /// The native popup's box (x, y, width, height) opened by a click at (x, y): 3 px right of
    /// and below the click (real "Current" menu: click 520,456, menu 523,459), 42 px wider than
    /// its longest item (138 for "Working Range High"), 19 px a row, kept on the screen.
    fn popup_rect(&self, items: &[String], x: i32, y: i32) -> (i32, i32, i32, i32) {
        let tw = items.iter().map(|s| s.trim_start_matches('!').trim_end_matches('>').replace('&', "")).map(|s| self.ws.fonts.get("helvetica").map_or(s.len() as f32 * 6.0, |f| f.width(&s, POPUP_SIZE))).fold(0.0f32, f32::max);
        let (w, h) = (tw.round() as i32 + 42, items.len() as i32 * 19);
        // Too tall for the space below: moved up to end 3 px above the screen's bottom (real
        // render options menu, 418 px, clicked at y 638, at 603..1020 on a 1024 screen).
        ((x + 3).min(ws_w() as i32 - w).max(0), (y + 3).min(ws_h() as i32 - h - 3).max(0), w, h)
    }

    /// A submenu's rectangle: flush against the popup's right edge, its top the top of the row
    /// it hangs from. Real duck, Select Meshes of the selection palette's options (real/sp6
    /// s9): the popup is x 863..999, the row y 833..851, the submenu x 1000..1121, y 833..908.
    fn popup_sub_rect(&self, parent: (i32, i32, i32, i32), row: usize, items: &[String]) -> (i32, i32, i32, i32) {
        let (_, _, w, h) = self.popup_rect(items, 0, 0);
        (parent.0 + parent.2, parent.1 + 19 * row as i32, w, h)
    }

    /// The items of the submenu that `item` (ending in ">") of popup `owner` opens.
    fn submenu_items(&self, owner: &str, item: &str) -> Vec<String> {
        match (owner, item) {
            // Real duck (real/sp6 s9): "Select All Meshes", a line, "Mesh 1", "Mesh 2".
            ("sel pal options", "Select Meshes>") => {
                let mut v = vec!["Select All Meshes".to_string(), "-".to_string()];
                if let Some(sc) = &self.scene_data {
                    v.extend(sc.objects.iter().filter(|o| matches!(&o.shape, reborn_core::scene::Shape::Mesh(m) if m.primitive.is_none())).map(|o| o.name.clone()));
                }
                v
            }
            _ => Vec::new(),
        }
    }

    /// The pointer moved with a popup up: a row ending in ">" opens its submenu, another row
    /// of the popup closes it, and it stays while the pointer is in it or outside both.
    fn popup_track(&mut self, cx: i32, cy: i32) {
        let Some((owner, items, x, y)) = self.popup.clone().filter(|_| native_popup()) else {
            self.popup_sub = None;
            return;
        };
        let (x0, y0, w, h) = self.popup_rect(&items, x, y);
        if cx < x0 || cx >= x0 + w || cy < y0 || cy >= y0 + h {
            return;
        }
        let k = ((cy - y0) / 19) as usize;
        let want = items.get(k).filter(|s| s.ends_with('>')).map(|s| (k, self.submenu_items(&owner, s)));
        if self.popup_sub.as_ref().map(|s| s.0) != want.as_ref().map(|s| s.0) {
            self.popup_sub = want;
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
    }

    /// Animation Setup's "Current" menu: keep the shown time from the fields, then show the
    /// chosen one; the label reads Current / Low / High (real capture: "Low" after Working
    /// Range Low).
    fn aset_switch(&mut self, item: &str) {
        let Some(k) = ASET_MODES.iter().position(|m| *m == item) else { return };
        let Some((_, f)) = self.form.as_mut() else { return };
        let fps = f.get("text fps").clamp(1.0, 120.0);
        let cur = f.get("text cur hour") * 3600.0 + f.get("text cur minute") * 60.0 + f.get("text cur second") + f.get("text cur frame") / fps;
        self.aset_vals[self.aset_mode.min(2)] = cur as f64;
        let (c, n) = aset_split(self.aset_vals[k] as f32, fps);
        for (name, v) in ["hour", "minute", "second", "frame"].iter().zip(c) {
            f.set(&format!("text cur {name}"), v);
        }
        f.set("text cur number", n);
        if let Some(l) = f.labels.iter_mut().find(|l| l.0 == "text mode") {
            l.1 = ["Current", "Low", "High"][k].into();
        }
        self.aset_mode = k;
    }

    /// A palette option menu as the real program shows it (captures opts, opt_view, opt_cam,
    /// opt_edit, opt_sky on duck): items ("-" separator, "!" disabled) and the ticked rows.
    /// "convert object" opens no menu in real.
    fn option_menu(&self, name: &str) -> Option<(Vec<String>, Vec<usize>)> {
        let o = &self.opts;
        let space = |k: usize, undo: &str, extra: &[&str]| {
            let mut v: Vec<&str> = vec!["Object Space", "World Space", "Camera Space", "-", undo, "-"];
            v.extend_from_slice(extra);
            v.push("3D Transformations...");
            (v.into_iter().map(String::from).collect::<Vec<_>>(), vec![o.space[k]])
        };
        Some(match name {
            "nano preview options menu" => (
                NANO_MENU.iter().map(|s| s.to_string()).collect(),
                [Some(o.nano_mode), o.nano_auto.then_some(4), Some(6 + o.nano_view)].into_iter().flatten().collect(),
            ),
            "view options menu" => {
                // self.view: 0 camera, 1 top, 2 bottom, 3 front, 4 back, 5 left, 6 right.
                let row = [1, 2, 7, 4, 6, 5, 3, 0][self.view_shown()];
                (VIEW_MENU.iter().map(|s| s.to_string()).collect(), vec![row])
            }
            "camera options menu" => (CAMERA_MENU.iter().map(|s| s.to_string()).collect(), Vec::new()),
            "trackball options menu" => {
                // Real duck with nothing selected greys the three selection-based modes.
                let grey = if self.selected.is_none() { "!" } else { "" };
                (TRACKBALL_MENU.iter().enumerate().map(|(k, s)| if k < 3 { format!("{grey}{s}") } else { s.to_string() }).collect(), vec![self.cam_mode.min(3)])
            }
            "render options menu" => {
                let aa = match self.doc_aa {
                    3 => 2,
                    2 => 1,
                    _ => 0,
                };
                let mut t = vec![aa, 4 + o.spatial, 10 + o.render_kind];
                if self.report_time {
                    t.push(8);
                }
                (RENDER_MENU.iter().map(|s| s.to_string()).collect(), t)
            }
            "materials options" => (vec!["Edit 2D Pict Textures...".into(), "Edit 3D Solid Textures...".into()], Vec::new()),
            // The selection palette's triangle. Real duck (real/sp3 s4, real/sp6 s9): Select
            // Camera and Select Groups grey, Select Meshes with a submenu ("Select All Meshes",
            // a line, then each mesh by name; see `submenu_items`). Alternate VCR Mode is ticked
            // while it is on (real/sp10 s22; see `step_all`).
            "sel pal options" if !reborn_core::envflag::flag("REBORN_NOSELPAL") => (SELPAL_MENU.iter().map(|s| s.to_string()).collect(), if self.alt_vcr { vec![8] } else { Vec::new() }),
            // The selection palette's Families icon lists the families the scene's objects are
            // in, by number: real duck "Default Family", "Family 3", "Family 17" (real/sp3 s6).
            "sel families" if !reborn_core::envflag::flag("REBORN_NOSELPAL") => {
                let n = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
                // The camera counts too (duck's is in Family 17); ours cannot select it yet, so
                // choosing a family that holds only the camera changes nothing.
                let mut nums: Vec<u32> = (0..n).map(|i| self.family_num(i)).chain(self.camera_family).collect();
                nums.sort_unstable();
                nums.dedup();
                if nums.is_empty() {
                    return None;
                }
                (nums.into_iter().map(family_name).collect(), Vec::new())
            }
            "resize options" => space(0, "Unscale", &["Flip X", "Flip Y", "Flip Z", "-"]),
            "rotate options" => space(1, "Unrotate", &[]),
            "reposition options" => space(2, "Unreposition", &[]),
            "randomize options" => (DISPERSE_MENU.iter().map(|s| s.to_string()).collect(), vec![o.disperse]),
            "sky&fog menu" => (
                SKY_MENU.iter().map(|s| s.to_string()).collect(),
                [o.sky_auto.then_some(0), self.sky_flag(0x200, o.link_sun).then_some(1), self.sky_flag(0x20, o.stratus).then_some(3), self.sky_flag(0x40, o.cumulus).then_some(4)].into_iter().flatten().collect(),
            ),
            "sky mode menu" => {
                use reborn_core::sky::SkyMode;
                let m = self.scene_data.as_ref().and_then(|s| s.sky.bryce.as_ref()).map(|b| b.mode);
                let k = match m {
                    Some(SkyMode::Darker) => 1,
                    Some(SkyMode::Custom) => 2,
                    Some(SkyMode::AtmosphereOff) => 3,
                    _ => 0,
                };
                (vec!["Soft Sky".into(), "Darker Sky".into(), "Custom Sky".into(), "Atmosphere Off".into()], vec![k])
            }
            _ => return None,
        })
    }

    /// An item chosen from a real palette option menu; false when it is not one of theirs.
    fn option_choose(&mut self, owner: &str, item: &str) -> bool {
        let rows = |m: &[&str]| m.iter().position(|s| *s == item);
        match owner {
            "nano preview options menu" => match rows(&NANO_MENU) {
                Some(k @ 0..=2) => {
                    self.opts.nano_mode = k;
                    self.nano_sky_only = k == 0;
                }
                Some(4) => self.opts.nano_auto = !self.opts.nano_auto,
                Some(k) if k >= 6 => self.opts.nano_view = k - 6,
                _ => return false,
            },
            "view options menu" => {
                let target = match item {
                    "Camera View" | "Reset Views" => 0,
                    "From Top" => 1,
                    "From Bottom" => 2,
                    "From Front" => 3,
                    "From Back" => 4,
                    "From Left" => 5,
                    "From Right" => 6,
                    "Director's View" => 7,
                    _ => return false,
                };
                self.show_view(target);
            }
            "camera options menu" => match item {
                "Center Scene" => {
                    if let Some(sc) = &mut self.scene_data {
                        let pts: Vec<Vec3> = sc.objects.iter().filter_map(|o| o.xform.map(|x| x.origin)).collect();
                        if !pts.is_empty() {
                            sc.camera.target = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
                        }
                    }
                }
                "Center Selection" => self.popup_choose("", "Center Selection"),
                "Eye-Level Camera" => self.popup_choose("", "Eye Level Camera"),
                "Edit Current Camera..." => self.open_camera(),
                // Copy one view's camera onto the other (by the items' names; not captured).
                "Camera >> Director" | "Director >> Camera" => {
                    let to_director = item == "Camera >> Director";
                    if let (Some(sc), Some(other)) = (self.scene_data.as_mut(), self.other_cam.as_mut()) {
                        let shown_is_target = self.director == to_director;
                        if shown_is_target {
                            sc.camera = other.clone();
                        } else {
                            *other = sc.camera.clone();
                        }
                    }
                }
                _ => return false,
            },
            "trackball options menu" => match rows(&TRACKBALL_MENU) {
                Some(k) => self.cam_mode = k,
                None => return false,
            },
            "render options menu" => match rows(&RENDER_MENU) {
                Some(k @ 0..=2) => self.doc_aa = k as u32 + 1,
                Some(k @ 4..=6) => self.opts.spatial = k - 4,
                Some(8) => self.report_time = !self.report_time,
                Some(k @ 10..=14) => self.opts.render_kind = k - 10,
                Some(k @ 16..=21) => {
                    let (w, h) = RENDER_SIZES[k - 16];
                    self.doc_res = (w, h);
                    set_layout(None, Some(self.doc_res));
                    self.ws.relayout();
                }
                _ => return false,
            },
            "materials options" => match item {
                "Edit 2D Pict Textures..." => {
                    self.command_core("e2dP");
                }
                _ => {
                    self.command_core("e3dT");
                }
            },
            "resize options" | "rotate options" | "reposition options" => {
                let k = ["resize options", "rotate options", "reposition options"].iter().position(|n| *n == owner).unwrap_or(0);
                match item {
                    "Object Space" => self.opts.space[k] = 0,
                    "World Space" => self.opts.space[k] = 1,
                    "Camera Space" => self.opts.space[k] = 2,
                    "Unscale" => self.transform_selected("Reset Size"),
                    "Unrotate" => self.transform_selected("Reset Rotation"),
                    "Unreposition" => self.transform_selected("Center at Origin"),
                    "Flip X" | "Flip Y" | "Flip Z" => self.transform_selected(item),
                    "3D Transformations..." => {
                        self.command_core("e3tr");
                    }
                    _ => return false,
                }
            }
            "sel families" => {
                let n = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
                let v: Vec<usize> = (0..n).filter(|&i| family_name(self.family_num(i)) == item).collect();
                if !v.is_empty() {
                    self.set_selection(v);
                }
            }
            "sel pal options" => match item {
                "Alternate VCR Mode" => self.alt_vcr = !self.alt_vcr,
                "Select Inverse" => {
                    self.command_core("invs");
                }
                "Select All" => {
                    self.command_core("sela");
                }
                "Select None" => {
                    self.command_core("desa");
                }
                _ => {}
            },
            "randomize options" => match rows(&DISPERSE_MENU) {
                Some(k) => self.opts.disperse = k,
                None => return false,
            },
            "sky&fog menu" => match item {
                "Auto Update" => self.opts.sky_auto = !self.opts.sky_auto,
                "Link Sun to View" => self.opts.link_sun = self.toggle_sky_flag(0x200, self.opts.link_sun),
                "Stratus Clouds" => self.opts.stratus = self.toggle_sky_flag(0x20, self.opts.stratus),
                "Cumulus Clouds" => self.opts.cumulus = self.toggle_sky_flag(0x40, self.opts.cumulus),
                "Reset Sky" => return false,
                _ if skyedit::enabled() => {
                    self.command_core("esky");
                }
                _ => eprintln!("bryce-reborn: {owner}: {item} (REBORN_SKYEDIT_OLD: dialog off)"),
            },
            _ => return false,
        }
        true
    }

    /// An item chosen from a palette options popup.
    fn popup_choose(&mut self, owner: &str, item: &str) {
        self.popup = None;
        self.popup_ticks.clear();
        self.popup_sub = None;
        // Select Meshes' submenu: every mesh, or the one named.
        if owner == "sel pal options>" {
            let v: Vec<usize> = self.scene_data.as_ref().map_or(Vec::new(), |sc| {
                sc.objects.iter().enumerate().filter(|(_, o)| matches!(&o.shape, reborn_core::scene::Shape::Mesh(m) if m.primitive.is_none()) && (item == "Select All Meshes" || o.name == item)).map(|(i, _)| i).collect()
            });
            if !v.is_empty() {
                self.set_selection(v);
                self.refresh();
            }
            return;
        }
        if owner == "aset mode" {
            self.aset_switch(item);
            return;
        }
        if let Some(plane) = owner.strip_prefix("plane kind ") {
            let slab = plane.replace(" plane", " slab");
            self.create(if item == "Volume" { &slab } else { plane });
            return;
        }
        if owner.starts_with("dte ") {
            if let Some(d) = self.dte.as_mut() {
                d.menu_choose(owner, item);
            }
            return;
        }
        if !owner.is_empty() && !reborn_core::envflag::flag("REBORN_POPUP_OLD") && self.option_choose(owner, item) {
            self.sync_sky_states();
            self.rendered = false;
            self.refresh();
            return;
        }
        match item {
            "Fast Preview" => self.doc_aa = 0,
            "Normal Render" => self.doc_aa = 1,
            "Antialiased Render" => self.doc_aa = 2,
            "Render All" => {
                self.command_core("rndr");
            }
            "Free Rotation" => {}
            "Center Selection" | "Center to Selection" => {
                let c = self.selected.and_then(|i| self.scene_data.as_ref()?.objects.get(i)?.xform).map(|x| x.origin);
                if let (Some(c), Some(sc)) = (c, &mut self.scene_data) {
                    sc.camera.target = c;
                }
            }
            "Eye Level Camera" => {
                if let Some(sc) = &mut self.scene_data {
                    let d = sc.camera.target - sc.camera.position;
                    sc.camera.position.y = 1.7;
                    sc.camera.target = sc.camera.position + Vec3::new(d.x, 0.0, d.z);
                    sc.camera.up = None;
                }
            }
            "Reset Camera" => {
                if let Some(sc) = &mut self.scene_data {
                    let pos = Vec3::new(-10.0, 3.0, 10.0);
                    let fov = sc.camera.fov_deg;
                    sc.camera = reborn_core::scene::Camera::look(pos, pos + Vec3::new(1.0, 0.0, -1.0).normalize(), fov);
                    sc.camera.fov_horizontal = true;
                }
                self.view = 0;
                self.doc_camera = None;
            }
            "Edit Current Camera..." => self.open_camera(),
            v if v.ends_with(" View") => {
                let k = ["Camera View", "Top View", "Bottom View", "Front View", "Back View", "Left View", "Right View"].iter().position(|n| *n == v).unwrap_or(0);
                for _ in 0..7 {
                    if self.view == k {
                        break;
                    }
                    self.next_view();
                }
            }
            "Full Scene" => self.nano_sky_only = false,
            "Sky Only" => self.nano_sky_only = true,
            "Textures On" => self.nano_textures = true,
            "Textures Off" => self.nano_textures = false,
            "Copy Material" => {
                self.command_core("cpmt");
            }
            "Paste Material" => {
                self.command_core("pamt");
            }
            "Edit Material..." => {
                self.command_core("emat");
            }
            "Reset Size" | "Reset Rotation" | "Double Size" | "Halve Size" | "Turn 90 X" | "Turn 90 Y" | "Turn 90 Z" | "Center at Origin" => self.transform_selected(item),
            "Reset to Defaults" => {
                self.command_core("rese");
            }
            "Land Object" => self.land(),
            "Randomize Size" | "Randomize Rotation" | "Randomize Position" | "Randomize All" => {
                // Randomize the chosen channel only: keep the others from before.
                let before: Vec<_> = self.sel_all().iter().map(|&i| self.scene_data.as_ref().and_then(|s| s.objects.get(i)?.xform)).collect();
                self.randomize(self.random_amount);
                if item != "Randomize All" {
                    let sel = self.sel_all();
                    for (k, &i) in sel.iter().enumerate() {
                        let (Some(Some(b)), Some(o)) = (before.get(k), self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i))) else { continue };
                        let Some(a) = o.xform else { continue };
                        let (bm, am) = (b.to_local.inverse(), a.to_local.inverse());
                        let (bd, ad) = (attrs::decompose(bm, b.origin), attrs::decompose(am, a.origin));
                        let mut v = bd;
                        let r = match item {
                            "Randomize Size" => 6..9,
                            "Randomize Rotation" => 3..6,
                            _ => 0..3,
                        };
                        v[r.clone()].copy_from_slice(&ad[r]);
                        let (m, t) = attrs::compose(&v);
                        o.xform = Xform::from_world(m, t);
                    }
                }
            }
            c if c.starts_with("convert to ") => self.convert(c),
            "Randomize Sky" => self.randomize_sky(),
            "Reset Sky" => {
                if let Some(sc) = &mut self.scene_data {
                    let keep_raw = sc.sky.raw;
                    sc.sky = reborn_core::presets::classic().sky;
                    sc.sky.raw = keep_raw.and(sc.sky.raw);
                }
            }
            "Save Sky to Dot 1" => self.saved_skies[0] = self.scene_data.as_ref().map(|s| s.sky.clone()),
            "Soft Sky" | "Darker Sky" | "Custom Sky" | "Atmosphere Off" => {
                let mode = match item {
                    "Soft Sky" => reborn_core::sky::SkyMode::Soft,
                    "Darker Sky" => reborn_core::sky::SkyMode::Darker,
                    "Custom Sky" => reborn_core::sky::SkyMode::Custom,
                    _ => reborn_core::sky::SkyMode::AtmosphereOff,
                };
                if let Some(b) = self.scene_data.as_mut().and_then(|s| s.sky.bryce.as_mut()) {
                    b.mode = mode;
                }
            }
            _ => eprintln!("bryce-reborn: {owner}: {item}"),
        }
        self.sync_sky_states();
        self.rendered = false;
        self.refresh();
    }

    /// Resize / Rotate / Reposition options that set one channel of the selection's placement.
    fn transform_selected(&mut self, item: &str) {
        let sel = self.sel_all();
        if sel.is_empty() {
            return;
        }
        self.checkpoint();
        for i in sel {
            let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) else { continue };
            let Some(x) = o.xform else { continue };
            let mut v = attrs::decompose(x.to_local.inverse(), x.origin);
            match item {
                "Reset Size" => v[6..9].copy_from_slice(&[2.0; 3]),
                "Double Size" => v[6..9].iter_mut().for_each(|s| *s *= 2.0),
                "Halve Size" => v[6..9].iter_mut().for_each(|s| *s *= 0.5),
                "Reset Rotation" => v[3..6].copy_from_slice(&[0.0; 3]),
                "Center at Origin" => {
                    v[0] = 0.0;
                    v[2] = 0.0;
                }
                _ => {}
            }
            let (mut m, t) = attrs::compose(&v);
            let turn = match item {
                "Turn 90 X" => Some(Mat3::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                "Turn 90 Y" => Some(Mat3::from_rotation_y(std::f32::consts::FRAC_PI_2)),
                "Turn 90 Z" => Some(Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                _ => None,
            };
            if let Some(r) = turn {
                m = r * m;
            }
            // Resize options' Flip X / Y / Z mirror the object along its own axis.
            let flip = match item {
                "Flip X" => Some(Vec3::new(-1.0, 1.0, 1.0)),
                "Flip Y" => Some(Vec3::new(1.0, -1.0, 1.0)),
                "Flip Z" => Some(Vec3::new(1.0, 1.0, -1.0)),
                _ => None,
            };
            if let Some(f) = flip {
                m *= Mat3::from_diagonal(f);
            }
            o.xform = Xform::from_world(m, t);
        }
        self.rendered = false;
        self.refresh();
    }

    /// Light Lab on light `k`.
    fn open_lightlab(&mut self, k: usize) {
        let Some(l) = self.scene_data.as_ref().and_then(|s| s.lights.get(k)) else { return };
        self.lightlab = lightlab::LightLab::open(&self.bryce, l).map(|lab| (k, lab));
    }

    fn lightlab_result(&mut self, r: matlab::LabResult) {
        match r {
            matlab::LabResult::None => return,
            matlab::LabResult::Redraw => {
                if self.lightlab.as_ref().is_some_and(|l| l.1.want_picture) {
                    self.lightlab.as_mut().unwrap().1.want_picture = false;
                    self.command_core("gelp");
                }
            }
            matlab::LabResult::Ok => {
                if let Some((k, lab)) = self.lightlab.take() {
                    self.checkpoint();
                    if let Some(l) = self.scene_data.as_mut().and_then(|s| s.lights.get_mut(k)) {
                        let pos = (l.position, l.cone, l.parallel);
                        let (apex, frame, moved) = (l.apex, l.mat_frame, l.moved);
                        *l = lab.light;
                        (l.position, l.cone, l.parallel) = pos;
                        (l.apex, l.mat_frame, l.moved, l.relit) = (apex, frame, moved, true);
                    }
                    self.rendered = false;
                    self.refresh();
                }
            }
            matlab::LabResult::Cancel => self.lightlab = None,
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Objects ▸ Edit 3d Textures…: the Deep Texture Editor on the selection's procedural texture
    /// (a new one when it has none).
    fn open_dte(&mut self) {
        let Some(o) = self.selected.and_then(|i| self.scene_data.as_ref()?.objects.get(i)) else {
            self.overlay = Some("EDIT 3D TEXTURES\nSelect an object first.".into());
            return;
        };
        let (tex, perm) = match &o.material.texture {
            reborn_core::material::Texture::Bryce { tex, perm, .. } => ((**tex).clone(), perm.clone()),
            _ => match reborn_core::bnoise::Perm::locate() {
                Some(p) => (dte::new_texture(), std::sync::Arc::new(p)),
                None => {
                    self.overlay = Some("EDIT 3D TEXTURES\nBryce 3D.exe not found (set REBORN_BRYCE).".into());
                    return;
                }
            },
        };
        self.dte = dte::Dte::open(&self.bryce, &tex, perm);
    }

    fn dte_result(&mut self, r: matlab::LabResult) {
        match r {
            matlab::LabResult::None => return,
            matlab::LabResult::Redraw => {}
            matlab::LabResult::Ok if self.dte_slot.is_some() => {
                // Back into the Materials Lab slot it came from.
                if let (Some(d), Some(k)) = (self.dte.take(), self.dte_slot.take()) {
                    if let Some(l) = self.matlab.as_mut() {
                        let space = l.slot_tex(k).map_or(reborn_core::material::TexSpace::identity(), |t| t.2);
                        l.set_slot_tex(k, (std::sync::Arc::new(d.tex.clone()), std::sync::Arc::new(d.perm().clone()), space));
                    }
                }
            }
            matlab::LabResult::Ok => {
                if let (Some(d), Some(i)) = (self.dte.take(), self.selected) {
                    self.checkpoint();
                    let perm = std::sync::Arc::new(d.perm().clone());
                    if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) {
                        let fallback = match &o.material.texture {
                            reborn_core::material::Texture::Solid(c) => *c,
                            reborn_core::material::Texture::Bryce { fallback, .. } => *fallback,
                            _ => Vec3::splat(0.6),
                        };
                        let space = match &o.material.texture {
                            reborn_core::material::Texture::Bryce { space, .. } => *space,
                            _ => reborn_core::material::TexSpace::identity(),
                        };
                        o.material.texture = reborn_core::material::Texture::Bryce { tex: std::sync::Arc::new(d.tex.clone()), perm, fallback, space };
                        if let Some(x) = o.xform {
                            o.material.place_textures(x.to_local.inverse() * 0.5, x.origin, Vec3::splat(-1.0), Vec3::splat(1.0), reborn_core::material::ParamShape::Other);
                        }
                    }
                    if let Some(Some(k)) = self.links.get(i) {
                        self.mat_edited.insert(*k);
                    }
                    self.rendered = false;
                    self.refresh();
                }
            }
            matlab::LabResult::Cancel => {
                self.dte = None;
                self.dte_slot = None;
            }
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Timepalette ▸ Time Room.
    fn open_timeroom(&mut self) {
        let dur = self.anim[0].max(1.0) as f64;
        self.timeroom = timeroom::TimeRoom::open(&self.bryce, dur);
        self.tr_wire();
    }

    /// Time Room rows: objects keyed here, then objects animated in the file.
    fn tr_tracks(&self) -> Vec<timeroom::Track> {
        let Some(sc) = &self.scene_data else { return Vec::new() };
        let drawer = self.timeroom.as_ref().map_or(0, |t| t.drawer);
        let mut v: Vec<timeroom::Track> = Vec::new();
        let mut ids: Vec<usize> = self.keys.keys().copied().collect();
        ids.sort_unstable();
        for i in ids {
            let ok = &self.keys[&i];
            let ks: Vec<(f64, Mat3, Vec3)> = ok.times().into_iter().map(|t| (t, ok.at(t, None))).map(|(t, (m, p))| (t, m, p)).collect();
            let props = ["Position", "Rotation", "Scale"].iter().map(|n| n.to_string()).zip(ok.track_times()).collect();
            // Drawers 2-4 show only keys that change position / rotation-size.
            let keep = |k: usize| -> bool {
                if drawer == 0 || drawer == 1 || k == 0 {
                    return true;
                }
                let (a, b) = (&ks[k - 1], &ks[k]);
                match drawer {
                    2 => (a.2 - b.2).length() > 1e-5,
                    3 | 4 => (a.1 - b.1).abs_diff_eq(Mat3::ZERO, 1e-5) == false,
                    _ => true,
                }
            };
            let keys = (0..ks.len()).filter(|&k| keep(k)).map(|k| ks[k].0).collect();
            let name = sc.objects.get(i).map_or_else(|| format!("object {i}"), |o| o.name.clone());
            v.push(timeroom::Track { obj: i, name, keys, ease: self.ease.get(&i).copied().unwrap_or(0), camera: false, fixed: false, children: false, props });
        }
        if reborn_core::envflag::flag("REBORN_TR_OLD") {
            return v;
        }
        // Real lists every object in scene order, then the camera (real/amb1 s4: Mesh 1, Water
        // Plane 1, Mesh 2, Camera), each with its file keys unless keyed here.
        let blocks: Vec<Option<u32>> = self.source.as_ref().map_or(Vec::new(), |(_, s)| s.iter().map(|s| s.as_ref().map(|s| s.block)).collect());
        let mut all: Vec<timeroom::Track> = Vec::new();
        // Linked children sit folded under their parent (duck: Sphere 1 under Mesh 1, which
        // alone shows the arrow); only top-level rows are listed.
        // Property rows from the file's tracks, named as real lists them for objects (Position,
        // Rotation, Scale, Shear, Origin: real/amb2 s2); camera tracks by their class suffix (not
        // seen in real).
        let props = |b: u32| -> Vec<(String, Vec<f64>)> {
            self.track_times.get(&b).map_or(Vec::new(), |v| {
                v.iter()
                    .map(|(c, t)| {
                        let n = match c.as_str() {
                            "Obj_ePosition" => "Position",
                            "Obj_eOrient" => "Rotation",
                            "Obj_eScale" => "Scale",
                            "Obj_eShear" => "Shear",
                            "Obj_eOrigin" => "Origin",
                            c => c.trim_start_matches("Cam_e").trim_start_matches("Obj_e"),
                        };
                        (n.to_string(), t.clone())
                    })
                    .collect()
            })
        };
        let parent_of = |i: usize| -> Option<usize> { self.links.get(i).copied().flatten().and_then(|k| self.link_parent.get(k).copied().flatten()).and_then(|pk| self.links.iter().position(|l| *l == Some(pk))) };
        for (i, o) in sc.objects.iter().enumerate() {
            if parent_of(i).is_some() {
                v.retain(|t| t.obj != i);
                continue;
            }
            if let Some(k) = v.iter().position(|t| t.obj == i) {
                all.push(v.remove(k));
                continue;
            }
            let keys = if drawer <= 1 { blocks.get(i).copied().flatten().and_then(|b| self.key_times.get(&b)).cloned().unwrap_or_default() } else { Vec::new() };
            all.push(timeroom::Track { obj: i, name: o.name.clone(), keys, ease: self.ease.get(&i).copied().unwrap_or(0), camera: false, fixed: true, children: false, props: blocks.get(i).copied().flatten().map_or(Vec::new(), props) });
        }
        all.extend(v);
        for t in all.iter_mut() {
            t.children = (0..sc.objects.len()).any(|j| parent_of(j) == Some(t.obj));
        }
        let keys = if drawer <= 1 { self.key_times.get(&u32::MAX).cloned().unwrap_or_default() } else { Vec::new() };
        all.push(timeroom::Track { obj: usize::MAX, name: self.camera_name.clone(), keys, ease: 0, camera: true, fixed: true, children: false, props: props(u32::MAX) });
        all
    }

    /// The Motion Lab preview after a time or selection change: real shows the workspace's
    /// wireframe drawn at the screen's 232 x 176 (real/amb1 s4: paper, horizon, the linked sphere
    /// as a box), rendering only on its render buttons. REBORN_TR_OLD renders every time.
    fn tr_wire(&mut self) {
        if reborn_core::envflag::flag("REBORN_TR_OLD") {
            return self.tr_preview(false);
        }
        let Some(scene) = &self.scene_data else { return };
        let paths = self.path_lines();
        // The preview's own zoom (its buttons), about the centre.
        let z = self.timeroom.as_ref().map_or(1.0, |t| t.pzoom);
        let mut sc = scene.clone();
        sc.camera.zoom = (sc.camera.zoom.0 / z, sc.camera.zoom.1 / z);
        sc.camera.ortho = sc.camera.ortho.map(|o| o / z);
        sc.camera.hi = sc.camera.hi.map(|mut h| {
            h.zoom = (h.zoom.0 / z as f64, h.zoom.1 / z as f64);
            h
        });
        let mut style = self.wire_style();
        let (ppan, pcam, porbit, pfit) = self.timeroom.as_ref().map_or(((0.0, 0.0), false, (0.0, 0.0), false), |t| (t.ppan, t.pcam, t.porbit, t.pfit));
        // While "pan" or a preview drag moves it, the preview is drawn in draft, as a drag in the
        // workspace is (meshes every 9th triangle on duck: real/pk s20, drawn in full at s21 on
        // letting go). REBORN_TR_NODRAFT: always in full.
        style.dragging |= self.timeroom.as_ref().is_some_and(|t| t.pdraft) && !reborn_core::envflag::flag("REBORN_TR_NODRAFT");
        // Real's preview is not the camera's view (real/amb1 s4, duck): it looks back at the
        // camera from beyond the scene, the camera drawn as in Director's View (its body, an X
        // on the lens face, and dotted lines opening toward the viewer). Fitted on that capture
        // (dark-line F 0.68 for the camera's own view, 0.89 for this): the eye 30 units from the
        // camera at 187 degrees round from straight behind it, level, aimed at the camera, at
        // 0.906 of its zoom. The body sits 14 px left of ours in real (open).
        // REBORN_TR_VIEW=distance,azimuth,elevation,zoom[,aim right,aim up] overrides;
        // REBORN_TR_CAMVIEW: the camera's own view, as before.
        // That was a fit. Bryce's lab has its own camera (class 0x52e0d0 at lab+0xbc, shown while
        // the lab's flag +0x680 is set; "render preview" swaps in the scene camera). Read with gdb
        // on duck (probe $TEMP/ui/real/fitprobe.sh): on opening it sits at
        // (0, 3, -14.1421) in a frame turned -45 degrees about the vertical, so at world
        // (10, 3, -10), looking level along (-0.7071, 0, 0.7071); field of view 1.0471973 rad
        // (60 degrees), zoom 1, pan 0. That view on real/amb1 s4: dark-line F 0.946, against 0.89
        // for the fit. After "fit in view" (real/pk s23, F 0.84 against 0.22 before) the eye stays
        // put and the camera turns to the middle of the scene (`lab_fit_centre`).
        // REBORN_TR_OLDVIEW (or REBORN_TR_VIEW): the fitted view.
        // Bryce counts the camera object, which in Director's View is the other camera.
        let fit_cam = if self.director { self.other_cam.as_ref().unwrap_or(&scene.camera) } else { &scene.camera };
        let lab_cam = !pcam && !reborn_core::envflag::flag("REBORN_TR_OLDVIEW") && !reborn_core::envflag::flag("REBORN_TR_VIEW") && !reborn_core::envflag::flag("REBORN_TR_CAMVIEW");
        if lab_cam {
            let cam = sc.camera.clone();
            let eye = Vec3::new(10.0, 3.0, -10.0);
            sc.camera.position = eye;
            sc.camera.target = if pfit { lab_fit_centre(scene, fit_cam) } else { eye + Vec3::new(-std::f32::consts::FRAC_1_SQRT_2, 0.0, std::f32::consts::FRAC_1_SQRT_2) };
            sc.camera.up = Some(Vec3::Y);
            sc.camera.fov_deg = 60.0;
            sc.camera.fov_horizontal = true;
            sc.camera.zoom = (1.0 / z, 1.0 / z);
            sc.camera.pan = (0.0, 0.0);
            sc.camera.ortho = None;
            sc.camera.hi = None;
            style.camera_obj = Some(cam);
        }
        let view = std::env::var("REBORN_TR_VIEW").ok().map(|v| v.split(',').filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<_>>()).filter(|v| v.len() >= 4).unwrap_or_else(|| vec![30.0, 187.0, 0.0, 0.906]);
        if let Some(v) = Some(view).filter(|_| !lab_cam && !pcam && !reborn_core::envflag::flag("REBORN_TR_CAMVIEW")) {
            let cam = sc.camera.clone();
            let fwd = (cam.target - cam.position).normalize();
            let up0 = cam.up.unwrap_or(Vec3::Y);
            let right = up0.cross(fwd).normalize();
            let up = fwd.cross(right);
            // v: distance, azimuth and elevation (degrees) of the eye about the camera, from
            // straight behind it; it looks at the camera.
            let back = -Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
            let (az, el) = (v[1].to_radians(), v[2].to_radians());
            let dir = Vec3::new(back.x * az.cos() - back.z * az.sin(), 0.0, back.x * az.sin() + back.z * az.cos()) * el.cos() + Vec3::Y * el.sin();
            let eye = cam.position + dir * v[0];
            sc.camera.position = eye;
            // v[4], v[5]: where it aims, beside and above the camera (in its right / up axes).
            sc.camera.target = cam.position + right * v.get(4).copied().unwrap_or(0.0) + up * v.get(5).copied().unwrap_or(0.0);
            sc.camera.up = Some(Vec3::Y);
            sc.camera.zoom = (cam.zoom.0 * v[3], cam.zoom.1 * v[3]);
            sc.camera.hi = None;
            style.camera_obj = Some(cam);
        }
        // A drag in the preview orbits the eye round the world origin: right turns it about the
        // vertical at 1 degree a pixel, down raises it at half a degree a pixel (real/pj, duck:
        // 40 px right then 20 px down; dark-line F 0.89 and 0.87, best of 0.8-1.2 and
        // 0.25-2). REBORN_TR_ORBIT=degrees per px across,down[,pivot x,y,z].
        if porbit != (0.0, 0.0) {
            let o = std::env::var("REBORN_TR_ORBIT").ok().map(|v| v.split(',').filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<_>>()).filter(|v| v.len() >= 2).unwrap_or_else(|| vec![1.0, -0.5]);
            // The lab camera turns about its frame's origin: the world origin until "fit in
            // view" moves it to the middle of the scene (gdb, duck: the frame's translation
            // goes from 0 to the centre).
            let pivot = if o.len() >= 5 { Vec3::new(o[2], o[3], o[4]) } else if pfit && lab_cam { lab_fit_centre(scene, fit_cam) } else { Vec3::ZERO };
            let (eye, tgt) = (sc.camera.position, sc.camera.target);
            let yaw = reborn_core::glam::Quat::from_axis_angle(Vec3::Y, (porbit.0 * o[0]).to_radians());
            let (eye, tgt) = (pivot + yaw * (eye - pivot), pivot + yaw * (tgt - pivot));
            let right = (tgt - eye).cross(Vec3::Y).normalize_or_zero();
            let pitch = reborn_core::glam::Quat::from_axis_angle(right, (porbit.1 * o[1]).to_radians());
            sc.camera.position = pivot + pitch * (eye - pivot);
            sc.camera.target = pivot + pitch * (tgt - pivot);
            sc.camera.up = Some(Vec3::Y);
            sc.camera.hi = None;
        }
        // The "pan" button's offset, preview pixels right and down (the projector's screen x is
        // (x / z / hx - pan.0 + 1) * w / 2, pan = camera pan * pan_k).
        if ppan != (0.0, 0.0) {
            let (kx, ky) = reborn_core::scene::pan_k();
            let (dx, dy) = (-2.0 * ppan.0 / 232.0 / kx, 2.0 * ppan.1 / 176.0 / ky);
            sc.camera.pan = (sc.camera.pan.0 + dx, sc.camera.pan.1 + dy);
            sc.camera.hi = sc.camera.hi.map(|mut h| {
                h.pan = (h.pan.0 + dx as f64, h.pan.1 + dy as f64);
                h
            });
        }
        let wire = reborn_core::wire::draw_with(&sc, 232, 176, &style, &self.wire_sel(), &self.as_box, &paths);
        // Over docwindow.dat's "paper", tiled from the screen's corner.
        let mut px = vec![[216u8, 216, 216, 255]; 232 * 176];
        if let Some(t) = self.ws.docwin.as_ref().and_then(|d| d.images.get("paper")).filter(|t| t.w > 0 && t.h > 0) {
            for (k, p) in px.iter_mut().enumerate() {
                let c = t.px[(k / 232 % t.h) * t.w + k % 232 % t.w];
                *p = [c[0], c[1], c[2], 255];
            }
        }
        for (p, c) in px.iter_mut().zip(&wire) {
            let a = c[3] as u32;
            for k in 0..3 {
                p[k] = ((p[k] as u32 * (255 - a) + c[k] as u32 * a) / 255) as u8;
            }
        }
        if let Some(tr) = &mut self.timeroom {
            tr.preview = Some(Image { w: 232, h: 176, px });
        }
    }

    fn tr_preview(&mut self, selection_only: bool) {
        let Some(sc) = &self.scene_data else { return };
        let mut sc = sc.clone();
        if selection_only {
            let sel = self.sel_all();
            sc.objects = sc.objects.into_iter().enumerate().filter(|(i, _)| sel.contains(i)).map(|(_, o)| o).collect();
        }
        let rgb = sc.render(&RenderSettings { width: 232, height: 176, aa: 1, max_depth: 2 });
        if let Some(tr) = &mut self.timeroom {
            tr.preview = Some(Image { w: 232, h: 176, px: rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() });
        }
    }

    fn tr_action(&mut self, a: timeroom::TrAction) {
        use timeroom::TrAction;
        match a {
            TrAction::None | TrAction::Ease(usize::MAX, _) => return,
            TrAction::Redraw => {
                let now = self.time;
                if let Some(tr) = &mut self.timeroom {
                    tr.store_mem(now);
                }
            }
            TrAction::Close => {
                self.timeroom = None;
                self.refresh();
            }
            TrAction::Time(t) => {
                self.set_time(t);
                self.tr_wire();
            }
            TrAction::Select(i, t) => {
                // The camera's row (usize::MAX) only moves the time.
                if i != usize::MAX {
                    self.set_selection(vec![i]);
                }
                // Selecting a row leaves the preview as it was (real/amb2, amb3: no highlight);
                // moving the time redraws it. REBORN_TR_OLD redraws on every selection.
                if t.is_finite() {
                    self.set_time(t);
                    self.tr_wire();
                } else if reborn_core::envflag::flag("REBORN_TR_OLD") {
                    self.tr_wire();
                }
            }
            TrAction::MoveKey(i, k, t) => {
                if let Some(ks) = self.keys.get_mut(&i) {
                    // The first key stays at the start; the others keep their order.
                    let v = ks.times();
                    if k > 0 && k < v.len() {
                        let hi = v.get(k + 1).map_or(f64::MAX, |n| n - 1e-3);
                        ks.shift(v[k], t.clamp(v[k - 1] + 1e-3, hi.max(v[k - 1] + 1e-3)));
                    }
                }
            }
            TrAction::Ease(i, k) => {
                self.ease.insert(i, k);
                let t = self.time;
                self.set_time(t);
                self.tr_wire();
            }
            TrAction::Preview(sel) => self.tr_preview(sel),
            TrAction::Step(n) => {
                let t = self.time + n as f64 / self.anim[1].max(1.0) as f64;
                self.set_time(t);
                self.tr_wire();
            }
            TrAction::Transport(b) => {
                match b {
                    "stop" => self.playing = None,
                    "play" if self.playing.is_some() => self.playing = None,
                    b => {
                        self.time_button(b);
                    }
                }
                let now = self.time;
                if let Some(tr) = &mut self.timeroom {
                    tr.follow(now);
                }
                self.tr_wire();
            }
            TrAction::PreviewView => self.tr_wire(),
            TrAction::SetupTime => {
                self.command_core("aset");
            }
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// The combined placement of the file groups object `i` is in, at the current time.
    fn group_of(&self, i: usize) -> Option<(Mat3, Vec3)> {
        let k = self.links.get(i).copied().flatten()?;
        match &self.file_pose {
            Some(p) if p.0 == self.time => p.3.get(k).copied().flatten(),
            _ => self.source.as_ref()?.1.get(k)?.as_ref()?.group,
        }
    }

    /// Placement of object `i` at time `t` from its own keys (None: it has none here).
    fn keyed_at(&self, i: usize, t: f64) -> Option<(Mat3, Vec3)> {
        let ks = self.keys.get(&i)?;
        let v = ks.times();
        // Animation tab: one-shot / repeat / pendulum / circular past the last key.
        let mode = self.obj_la.get(&i).map_or(0, |v| v.play);
        let mut t = tabs::play_time(mode, t, *v.first()?, *v.last()?);
        // The Time Room's velocity curve, between two keys.
        if let (Some(&e), Some(w)) = (self.ease.get(&i).filter(|e| **e != 0), v.windows(2).find(|w| t > w[0] && t < w[1])) {
            t = w[0] + timeroom::ease(e, (t - w[0]) / (w[1] - w[0]).max(1e-9)) * (w[1] - w[0]);
        }
        Some(ks.at(t, self.group_of(i)))
    }

    /// Sky & Fog randomize: new sun angle, cloud cover, haze and fog within Bryce's ranges.
    fn randomize_sky(&mut self) {
        let Some(sc) = &mut self.scene_data else { return };
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64);
        let mut r = reborn_core::noise::Rng::new(seed);
        let sky = &mut sc.sky;
        let (az, el) = (r.next_f32() * std::f32::consts::TAU, 0.1 + r.next_f32() * 1.2);
        sky.sun_dir = Vec3::new(az.cos() * el.cos(), el.sin(), az.sin() * el.cos()).normalize();
        for n in reborn_core::sky::SKY_CONTROLS {
            let v = sky.ui(n);
            sky.set_ui(n, (v * (0.5 + r.next_f32())).max(r.next_f32() * 20.0));
        }
        self.sync_sky_states();
        self.rendered = false;
        self.refresh();
    }

    /// The file as the scene has it: as opened, or at the current time once that was changed. The
    /// two differ where the saved poses are not the keys' at the saved time (torusballet).
    fn import_here(&self, bytes: Vec<u8>) -> Result<reborn_core::br3::Import, String> {
        if self.timed { reborn_core::br3::import_at(bytes, Some(self.time)) } else { reborn_core::br3::import(bytes) }
    }

    /// The file's object poses at the current time, read once per time.
    fn read_file_pose(&mut self) {
        if self.file_pose.as_ref().is_some_and(|p| p.0 == self.time) {
            return;
        }
        let Some((bytes, _)) = &self.source else { return };
        self.file_pose = self.import_here(bytes.clone()).ok().map(|o| file_pose_of(self.time, &o));
    }

    /// Take what was moved, turned or resized at the current time into the objects' own keys, as
    /// the original does by itself (see `reborn_core::objkeys`): a new sphere moved up at the last
    /// frame stands at its first place at time 0 (real/kk5 s6, s7) and the file has a position key
    /// at each. An object made here gets its first keys when the time is left (`leaving`).
    /// Objects riding a parent, and ones with a keyed shear or origin, keep to `time_edits`.
    /// REBORN_NOOBJKEYS: none, as before.
    fn commit_keys(&mut self, leaving: bool) {
        if !self.auto_key || reborn_core::envflag::flag("REBORN_NOOBJKEYS") || reborn_core::envflag::flag("REBORN_TIME_RESET") {
            return;
        }
        self.read_file_pose();
        let t = self.time;
        let Some(sc) = &self.scene_data else { return };
        self.motion_cache.borrow_mut().clear();
        let mut writer: Option<Option<reborn_core::br3write::Writer>> = None;
        for (i, o) in sc.objects.iter().enumerate() {
            let Some(x) = &o.xform else { continue };
            if self.obj_la.get(&i).is_some_and(|la| !la.parent.is_empty() || !la.track.is_empty() || la.align == 1) || self.paths.contains_key(&i) {
                continue;
            }
            let (m, p) = (x.to_local.inverse(), x.origin);
            let link = self.links.get(i).copied().flatten();
            let group = link.and_then(|k| self.file_pose.as_ref().and_then(|f| f.3.get(k).copied().flatten()));
            if let Some(ks) = self.keys.get_mut(&i) {
                ks.set(t, m, p, group);
                continue;
            }
            let Some(k) = link else {
                if leaving {
                    self.keys.insert(i, reborn_core::objkeys::ObjKeys::new(m, p, matches!(o.shape, reborn_core::scene::Shape::Terrain(_))));
                }
                continue;
            };
            if self.link_parent.get(k).copied().flatten().is_some() || self.time_edits.contains_key(&i) {
                continue;
            }
            let near = |m1: Mat3, p1: Vec3| {
                let s = m1.to_cols_array().iter().fold(1e-6f32, |a, v| a.max(v.abs()));
                x.to_local.abs_diff_eq(m1, 1e-4 * s) && (x.origin - p1).length() <= 1e-4 * (1.0 + p1.length())
            };
            let Some(info) = self.source.as_ref().and_then(|(_, v)| v.get(k)).and_then(|s| s.as_ref()) else { continue };
            let file = self.file_pose.as_ref().and_then(|f| f.1.get(k).copied().flatten());
            if file.is_none_or(|f| near(f.to_local, f.origin)) || info.loaded.is_some_and(|(m1, p1)| near(m1, p1)) {
                continue;
            }
            let w = writer.get_or_insert_with(|| self.source.as_ref().and_then(|(b, _)| reborn_core::br3write::Writer::new(b.clone())));
            if let Some(mut ks) = w.as_ref().and_then(|w| reborn_core::objkeys::ObjKeys::from_file(w, info)) {
                ks.set(t, m, p, group);
                self.keys.insert(i, ks);
            }
        }
    }

    /// Time palette key button: add (or remove) a keyframe of the selection at the current time.
    fn key_selected(&mut self, add: bool) {
        self.commit_keys(false);
        let t = self.time;
        let sel = self.sel_all();
        let w = self.source.as_ref().and_then(|(b, _)| reborn_core::br3write::Writer::new(b.clone()));
        for i in sel {
            let Some((x, plain)) = self.scene_data.as_ref().and_then(|s| s.objects.get(i)).and_then(|o| Some((o.xform?, matches!(o.shape, reborn_core::scene::Shape::Terrain(_))))) else { continue };
            if !self.keys.contains_key(&i) {
                let ks = match self.links.get(i).copied().flatten() {
                    Some(k) => self.source.as_ref().and_then(|(_, v)| v.get(k)?.as_ref()).zip(w.as_ref()).and_then(|(s, w)| reborn_core::objkeys::ObjKeys::from_file(w, s)),
                    None => Some(reborn_core::objkeys::ObjKeys::new(x.to_local.inverse(), x.origin, plain)),
                };
                let Some(ks) = ks else { continue };
                self.keys.insert(i, ks);
            }
            if let Some(ks) = self.keys.get_mut(&i) {
                if add { ks.add(t) } else { ks.remove(t) }
            }
        }
        // A key past the end makes the animation longer.
        if let Some(end) = self.keys.values().flat_map(|k| k.times()).reduce(f64::max) {
            if end > self.anim[0] as f64 {
                self.anim[0] = end as f32;
            }
        }
        self.motion_cache.borrow_mut().clear();
        self.refresh();
    }

    /// The key times of the selected objects, in order.
    fn sel_key_times(&self) -> Vec<f64> {
        let mut v = Vec::new();
        for i in self.sel_all() {
            match self.keys.get(&i) {
                Some(k) => v.extend(k.times()),
                None => {
                    let b = self.links.get(i).copied().flatten().and_then(|k| self.source.as_ref()?.1.get(k)?.as_ref().map(|s| s.block));
                    v.extend(b.and_then(|b| self.key_times.get(&b)).cloned().unwrap_or_else(|| vec![0.0]));
                }
            }
        }
        v.sort_by(f64::total_cmp);
        v
    }

    fn browse_result(&mut self, r: browser::BrowseResult) {
        match r {
            browser::BrowseResult::None => return,
            browser::BrowseResult::Redraw => {}
            browser::BrowseResult::Cancel => self.browse = None,
            browser::BrowseResult::Chosen(p) => {
                let cmd = self.browse.take().map(|b| b.0).unwrap_or_default();
                self.file_chosen(&cmd, &p);
            }
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Act on a file picked in the chooser for File ▸ Open / Merge / Import Object / Open Image.
    fn file_chosen(&mut self, cmd: &str, p: &std::path::Path) {
        if let Some(lib) = cmd.strip_prefix("libexp ") {
            match self.lib_export(lib) {
                Some(_) if p.starts_with(&self.bryce) => eprintln!("bryce-reborn: export: not writing into the Bryce folder ({})", p.display()),
                Some(bytes) => match std::fs::write(p, bytes) {
                    Ok(()) => eprintln!("bryce-reborn: exported preset to {}", p.display()),
                    Err(e) => eprintln!("bryce-reborn: export failed: {e}"),
                },
                None => eprintln!("bryce-reborn: export: this preset cannot be exported yet"),
            }
            return;
        }
        if let Some(lib) = cmd.strip_prefix("libimp ") {
            let file = if lib == "skylib" { Some(skylib::FILE.to_string()) } else { self.objlib.as_ref().and_then(|l| l.file().map(str::to_string)) };
            if let Some(file) = file {
                match userpresets::import(&file, p) {
                    Ok(_) => eprintln!("bryce-reborn: imported {} into {file}", p.display()),
                    Err(e) => eprintln!("bryce-reborn: import failed: {e}"),
                }
                // The library is read again, shown from its top with nothing picked (real/limp3).
                if lib == "skylib" {
                    let current = self.skylib.as_ref().and_then(|l| l.current.clone());
                    if let Some(mut l) = skylib::SkyLib::load(&self.bryce) {
                        l.current = current;
                        self.skylib = Some(l);
                    }
                } else if let Some(l) = self.objlib.as_mut() {
                    l.deleted();
                    l.top = 0;
                }
                self.lib_reopen(lib);
            }
            return;
        }
        match cmd {
            "open" => {
                self.scene = Some(p.display().to_string());
                self.scene_data = None;
                self.source = None;
                self.selected = None;
                self.also.clear();
                self.as_box.clear();
                self.dup_src.clear();
                self.undo.clear();
                self.redo.clear();
                self.terrain_edited.clear();
                self.doc_camera = None;
                SESSION_OPEN.store(true, std::sync::atomic::Ordering::Relaxed);
                self.load_scene();
                SESSION_OPEN.store(false, std::sync::atomic::Ordering::Relaxed);
                self.refresh();
                eprintln!("bryce-reborn: opened {}", p.display());
            }
            "mrge" => {
                let Ok(bytes) = std::fs::read(p) else { return };
                let Ok(imp) = reborn_core::br3::import(bytes) else {
                    eprintln!("bryce-reborn: {} is not a scene Bryce Reborn can read", p.display());
                    return;
                };
                self.merge_import(imp, &p.display().to_string(), false);
            }
            "impt" => match reborn_core::import::import_mesh(p) {
                Ok(m) => {
                    self.checkpoint();
                    if self.scene_data.is_none() {
                        self.new_document();
                    }
                    self.pad();
                    let Some(sc) = &mut self.scene_data else { return };
                    let (lo, _) = m.bounds();
                    sc.objects.push(reborn_core::scene::Object {
                        csg: None,
                        name: p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "import".into()),
                        shape: reborn_core::scene::Shape::Mesh(std::sync::Arc::new(m)),
                        material: reborn_core::material::Material::matte(Vec3::splat(0.6)),
                        // Sit the object on the ground like new Bryce objects.
                        xform: Xform::from_world(Mat3::IDENTITY, Vec3::new(0.0, -lo.y, 0.0)),
                        light_box: false, wire: None,
                    });
                    self.links.push(None);
                    self.groups.push(0);
                    let n = sc.objects.len();
                    self.set_selection(vec![n - 1]);
                    self.rendered = false;
                    self.refresh();
                    eprintln!("bryce-reborn: imported {}", p.display());
                }
                Err(e) => self.overlay = Some(format!("IMPORT\n{e}")),
            },
            c if c.starts_with("pe_") => {
                let which = &c[3..];
                let Some(pe) = self.pictedit.as_mut() else { return };
                if which == "list" {
                    // Every picture in the chosen file's folder joins the library.
                    let dir = p.parent().map(|d| d.to_path_buf()).unwrap_or_default();
                    let mut files: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|f| f.extension().is_some_and(|x| x.eq_ignore_ascii_case("bmp") || x.eq_ignore_ascii_case("png"))).collect();
                    files.sort();
                    for f in files.into_iter().take(60) {
                        if let Some(img) = load_image(&f) {
                            pe.loaded("list", &f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), img);
                        }
                    }
                } else if let Some(img) = load_image(p) {
                    pe.loaded(which, "", img);
                }
            }
            "tpic" => {
                // Terrain Editor picture source: the image's brightness as heights.
                let img = std::fs::read(p).ok().and_then(|b| reborn_core::import::decode_bmp(&b).or_else(|| decode_png(&b)));
                let k = self.tpic_src;
                if let (Some(img), Some(ed)) = (img, self.tedit.as_mut()) {
                    let n = ed.field.res;
                    ed.set_source(k, tedit::heights_from_image(&img, n));
                }
            }
            "gelp" => {
                // Light Lab picture gel: the image the light projects.
                let img = std::fs::read(p).ok().and_then(|b| reborn_core::import::decode_bmp(&b).or_else(|| decode_png(&b)));
                if let (Some(img), Some((_, lab))) = (img, self.lightlab.as_mut()) {
                    lab.set_gel(1, Some(img));
                }
            }
            "2dpc" => {
                // Create ▸ 2D Picture: the chosen image becomes the face's colour, mapped across it.
                let img = std::fs::read(p).ok().and_then(|b| reborn_core::import::decode_bmp(&b).or_else(|| decode_png(&b)));
                let (Some(img), Some(i)) = (img, self.selected) else { return };
                let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) else { return };
                let Some(x) = o.xform else { return };
                let mapping = reborn_core::btexture::Mapping { mode: 2, flags: 0, scale: [0.0; 3], offset: [0.0; 3], quat: [0.0; 4], picture: true };
                let pict = std::sync::Arc::new(reborn_core::picture::PictTexture { mapping, image: std::sync::Arc::new(img) });
                let mut m = reborn_core::material::Material::matte(Vec3::ONE);
                // One copy of the picture across the face: (u, v) from the face's own [-1, 1] square.
                let mut space = reborn_core::material::TexSpace::identity();
                space.param = Some((reborn_core::material::ParamShape::Plane, (x.to_local * 2.0).as_dmat3(), x.origin.as_dvec3()));
                m.texture = reborn_core::material::Texture::Picture { pict, space };
                o.material = m;
                o.name = format!("2D picture {}", p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
                self.rendered = false;
                self.refresh();
            }
            "pict" => {
                let img = std::fs::read(p).ok().and_then(|b| reborn_core::import::decode_bmp(&b).or_else(|| decode_png(&b)));
                match img {
                    Some(i) => {
                        eprintln!("bryce-reborn: opened image {} ({}x{})", p.display(), i.w, i.h);
                        self.picture = Some((p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), i));
                    }
                    None => self.overlay = Some(format!("OPEN IMAGE\nCan't read {}", p.display())),
                }
            }
            _ => {}
        }
    }

    /// A Sky & Fog menu toggle as the scene's sky record holds it (flags 268: 0x20 Stratus,
    /// 0x40 Cumulus, 0x200 Link Sun to View; real menus: duck ticks only Link Sun, oldcanyon
    /// only the two cloud layers, watertest Link Sun and Cumulus though it has 0x10 too). Without a scene, or with REBORN_SKYMENU_OPTS, the session's
    /// own setting `own`.
    fn sky_flag(&self, bit: u32, own: bool) -> bool {
        match self.scene_data.as_ref().filter(|_| !reborn_core::envflag::flag("REBORN_SKYMENU_OPTS")) {
            Some(s) => s.sky.flags & bit != 0,
            None => own,
        }
    }

    /// Flip a Sky & Fog menu toggle (see `sky_flag`); returns the new state.
    fn toggle_sky_flag(&mut self, bit: u32, own: bool) -> bool {
        let on = !self.sky_flag(bit, own);
        if let Some(s) = self.scene_data.as_mut().filter(|_| !reborn_core::envflag::flag("REBORN_SKYMENU_OPTS")) {
            s.sky.flags = (s.sky.flags & !bit) | if on { bit } else { 0 };
        }
        on
    }

    /// Add another file's objects to the scene and select them (File > Merge Scene). With
    /// `group`, two or more objects become one new group, as an Objects library preset arrives
    /// in real Bryce (real/olib2: "Group 3" selected after OK).
    fn merge_import(&mut self, imp: reborn_core::br3::Import, from: &str, group: bool) {
        self.checkpoint();
        self.pad();
        if self.scene_data.is_none() {
            self.new_document();
        }
        self.pad();
        let Some(sc) = &mut self.scene_data else { return };
        let first = sc.objects.len();
        // A preset's own groups come in as file groups with their bounding boxes (real/olib2:
        // Boolean Lesson #3 lands inside a red group box that carries the handles). Their numbers
        // are moved above every group number in use. REBORN_OBJLIB_NOBOX: an in-app group, no box.
        let boxes = group && !reborn_core::envflag::flag("REBORN_OBJLIB_NOBOX") && imp.scene.group_boxes > 0 && imp.object_groups.iter().any(|&g| g != 0);
        let base = self.file_groups.iter().chain(self.box_groups.iter()).copied().max().unwrap_or(0) + 1;
        let shift = |g: u32| if g == 0 { 0 } else { base + g };
        if boxes {
            let nb = imp.scene.group_boxes.min(imp.scene.wire_only.len());
            let at = sc.wire_only.len();
            sc.wire_only.extend(imp.scene.wire_only[imp.scene.wire_only.len() - nb..].iter().cloned());
            sc.group_boxes += sc.wire_only.len() - at;
            let nt = imp.scene.group_ticks.len();
            sc.group_ticks.extend(imp.scene.group_ticks[nt - nb.min(nt)..].iter().copied());
            self.box_groups.extend(imp.box_groups.iter().map(|&g| shift(g)));
            // Merged groups ungroup in one go (their pointers belong to the other file).
            self.box_chains.resize(self.box_groups.len(), Vec::new());
        }
        let file_groups: Vec<u32> = imp.object_groups.iter().map(|&g| if boxes { shift(g) } else { 0 }).collect();
        for (k, mut o) in imp.scene.objects.into_iter().enumerate() {
            self.file_groups.push(file_groups.get(k).copied().unwrap_or(0));
            self.merged.push(true);
            // Group ids from the other file must not collide with ours.
            if let Some((g, r)) = o.csg {
                o.csg = Some((if g == 0 { 0 } else { g + 2_000_000 }, r));
            }
            sc.objects.push(o);
            self.links.push(None);
            self.groups.push(0);
        }
        // The merged file's paths are drawn with ours: a Paths.obp preset is a C3dPath alone
        // (real/pathlib2: File > New, Objects > Paths > the first preset, OK draws "Path 2" as a
        // ribbon), which added nothing before. They are drawn only; selecting, editing and saving
        // a path are not done yet. REBORN_MERGE_NOPATHS: left out, as before.
        let paths_added = if reborn_core::envflag::flag("REBORN_MERGE_NOPATHS") { 0 } else { imp.path_lines.len() };
        if paths_added > 0 {
            self.path_lines.extend(imp.path_lines.iter().cloned());
        }
        // Preferences ▸ Copy sky with merge.
        if self.prefs.copy_sky && !group {
            sc.sky = imp.scene.sky;
        }
        let n = sc.objects.len();
        if group && !boxes && n - first >= 2 {
            let id = self.groups.iter().copied().max().unwrap_or(0) + 1;
            for g in &mut self.groups[first..n] {
                *g = id;
            }
        }
        self.set_selection((first..n).collect());
        // A path preset comes in selected, as real Bryce shows "Path 2" (real/pathlib2 s6).
        // REBORN_MERGE_PATHNOSEL: not selected.
        if paths_added > 0 && n == first && !reborn_core::envflag::flag("REBORN_MERGE_PATHNOSEL") {
            self.sel_path = Some(self.path_lines.len() - 1);
        }
        self.rendered = false;
        self.refresh();
        eprintln!("bryce-reborn: merged {} objects and {paths_added} paths from {from}", n - first);
    }

    /// A preset library's Add / Delete / Import / Export.
    /// Add (real/ladd, madd, oadd): Add Preset (addpreset.dat) centred over the library, its
    /// name "preset name N" (the .dat's "preset name %ld", N the number of presets shown)
    /// selected, the description empty, the preview the library's own (the current sky, the
    /// selection's material on the ball, the selected objects). Delete (real/mdel): with a
    /// preset picked, deletepreset.dat ("Are you sure you want to delete ?", Cancel / Delete).
    /// REBORN_LIBEDIT_OFF: the buttons do nothing, as before.
    fn lib_button(&mut self, lib: &str, a: &str) {
        if reborn_core::envflag::flag("REBORN_LIBEDIT_OFF") {
            return;
        }
        let Some(sc) = self.scene_data.as_ref() else { return };
        let (count, picked, preview) = if lib == "skylib" {
            let Some(l) = self.skylib.as_ref() else { return };
            (l.presets.len(), l.sel.is_some(), skylib::sky_preview_sized(sc, 96, 96))
        } else {
            let Some(l) = self.objlib.as_ref() else { return };
            (l.presets.len(), l.sel.is_some(), l.current.clone().unwrap_or_else(|| objlib::empty_preview(l.kind)))
        };
        let f = match a {
            // Both on white paper (real/ladd: the fields and the strip left of the preview).
            "add" => form::Form::open_on(&self.bryce, "addpreset.dat", &[], &[], &[], &[], [255, 255, 255, 255]).map(|mut f| {
                f.texts.push(("preset name".into(), format!("preset name {count}")));
                f.texts.push(("preset description".into(), String::new()));
                f.text_left = vec!["preset name".into(), "preset description".into()];
                f.pictures.push(("preset preview".into(), preview));
                f.focus_text("preset name");
                (format!("addpreset {lib}"), f)
            }),
            // real/mdel: 236 grey, "Delete" the dark default face, "Cancel" the grey one.
            // Import (real/limp, limp3): a file chooser for the library's kind of preset file;
            // the chosen file's presets join the end of the library.
            "import" => {
                let ext = match lib {
                    "skylib" => "bsk",
                    "objlib" => "obp",
                    _ => "mat",
                };
                let start = self.bryce.join("Presets");
                self.browse = Some((format!("libimp {lib}"), browser::Browser::open("Import Presets", &start, &[ext])));
                None
            }
            // Export (real/lexp, lexp2): with a preset picked, a save chooser named like the
            // library's file ("Sky Presets.bsk"); the file written holds that preset alone
            // (reborn_core::presetfile). Ours starts in the overlay folder and never writes
            // into the Bryce folder.
            "export" if picked => {
                let file = if lib == "skylib" { Some(skylib::FILE.to_string()) } else { self.objlib.as_ref().and_then(|l| l.file().map(str::to_string)) };
                if let Some(file) = file {
                    let start = userpresets::dir();
                    std::fs::create_dir_all(&start).ok();
                    let ext = std::path::Path::new(&file).extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
                    self.browse = Some((format!("libexp {lib}"), browser::Browser::save_as("Export Presets", &start, &[&ext], &file)));
                }
                None
            }
            "delete" if picked => form::Form::open_on(&self.bryce, "deletepreset.dat", &[], &[], &[], &[], [236, 236, 236, 255]).map(|mut f| {
                f.overlay_own("delete", "delete normal");
                f.overlay_own("cancel", "cancel normal");
                (format!("delpreset {lib}"), f)
            }),
            _ => {
                eprintln!("bryce-reborn: preset library {a}: not done yet");
                None
            }
        };
        if let Some(f) = f {
            self.form_under = self.form.take();
            self.form = Some(f);
        }
    }

    /// The picked preset as a preset file of its own: sky and material presets of the Bryce
    /// file or of an imported file (object presets and ones added in Bryce Reborn: not yet).
    fn lib_export(&self, lib: &str) -> Option<Vec<u8>> {
        use objlib::Src;
        let (src, file, class) = if lib == "skylib" {
            let l = self.skylib.as_ref()?;
            (l.presets.get(l.sel?)?.src.clone(), skylib::FILE.to_string(), "skyprevcimage")
        } else {
            let l = self.objlib.as_ref()?;
            if l.kind != objlib::Kind::Materials {
                return None;
            }
            (l.presets.get(l.sel?)?.src.clone(), l.file()?.to_string(), "matprevcimage")
        };
        let (path, i) = match src {
            Src::File(i) => (self.bryce.join("Presets").join(&file), i),
            Src::Imp(id, i) => (userpresets::import_path(&file, id), i),
            Src::User(..) => return None,
        };
        reborn_core::presetfile::extract(&std::fs::read(path).ok()?, class, i)
    }

    /// Add Preset's OK: the document as saved, the selection's objects (or the sky) and the
    /// preview go into the user's preset overlay (userpresets), shown last in the library.
    fn lib_add(&mut self, lib: &str, f: &form::Form) {
        let name = f.text_now("preset name");
        let desc = f.text_now("preset description");
        let Some((_, bytes)) = self.scene_bytes() else { return };
        let Some(sc) = self.scene_data.as_ref() else { return };
        let sel: Vec<(usize, String)> = self.sel_all().into_iter().filter_map(|i| Some((i, sc.objects.get(i)?.name.clone()))).collect();
        let (file, prev, objs) = if lib == "skylib" {
            (skylib::FILE.to_string(), skylib::sky_preview(sc), Vec::new())
        } else {
            let Some(l) = self.objlib.as_ref() else { return };
            let Some(file) = l.file() else { return };
            let objs = if l.kind == objlib::Kind::Materials { sel.into_iter().take(1).collect() } else { sel };
            (file.to_string(), l.current.clone().unwrap_or_else(|| objlib::empty_preview(l.kind)), objs)
        };
        match userpresets::add(&file, &name, &desc, &prev, &bytes, &objs) {
            Ok(id) => eprintln!("bryce-reborn: preset {name:?} added to {file} ({id})"),
            Err(e) => {
                eprintln!("bryce-reborn: preset {name:?} not added: {e}");
                return;
            }
        }
        if lib == "skylib" {
            let current = self.skylib.as_ref().and_then(|l| l.current.clone());
            if let Some(mut l) = skylib::SkyLib::load(&self.bryce) {
                let n = l.presets.len();
                l.current = current;
                l.sel = n.checked_sub(1);
                l.framed = false;
                l.top = n.saturating_sub(skylib::CELLS);
                self.skylib = Some(l);
            }
        } else if let Some(l) = self.objlib.as_mut() {
            l.added();
        }
    }

    /// Delete's OK: the picked preset leaves the library (a Bryce preset is hidden, an added
    /// one dropped).
    fn lib_delete(&mut self, lib: &str) {
        let (file, src) = if lib == "skylib" {
            let Some(p) = self.skylib.as_ref().and_then(|l| l.presets.get(l.sel?)) else { return };
            (skylib::FILE.to_string(), p.src.clone())
        } else {
            let Some(l) = self.objlib.as_ref() else { return };
            let (Some(file), Some(p)) = (l.file(), l.sel.and_then(|k| l.presets.get(k))) else { return };
            (file.to_string(), p.src.clone())
        };
        let r = match src {
            objlib::Src::File(i) => userpresets::hide(&file, i),
            objlib::Src::User(id, _) => userpresets::drop(&file, id),
            objlib::Src::Imp(id, i) => userpresets::hide_imported(&file, id, i),
        };
        if let Err(e) = r {
            eprintln!("bryce-reborn: preset not deleted: {e}");
        }
        if lib == "skylib" {
            let (current, top) = self.skylib.as_ref().map_or((None, 0), |l| (l.current.clone(), l.top));
            if let Some(mut l) = skylib::SkyLib::load(&self.bryce) {
                l.current = current;
                l.top = top.min(l.presets.len().saturating_sub(1) / 6 * 6);
                self.skylib = Some(l);
            }
        } else if let Some(l) = self.objlib.as_mut() {
            l.deleted();
        }
    }

    /// Rebuild the open library's window from its state.
    fn lib_reopen(&mut self, lib: &str) {
        let nf = if lib == "skylib" {
            self.skylib.as_ref().and_then(|l| l.open(&self.bryce))
        } else {
            let fonts = &self.ws.fonts;
            self.objlib.as_ref().and_then(|l| l.open(&self.bryce, &|f, s, z| fonts.get(f).map_or(s.len() as f32 * z * 0.5, |x| x.width(s, z))))
        };
        if let (Some(nf), Some((cmd, f))) = (nf, self.form.as_mut()) {
            if cmd == lib {
                *f = nf;
            }
        }
    }

    /// Top-left of the open dialog: centred, except the preset library, which real Bryce puts
    /// at the top palette's corner + (15, 5) (duck: 395, 237 with the palette at 380, 232;
    /// oldcanyon: 475, 297 with it at 460, 292). REBORN_SKYLIB_CENTRE centres it too.
    fn form_xy(&self, cmd: &str, w: i32, h: i32) -> (i32, i32) {
        if (cmd == "skylib" || cmd == "objlib" || cmd == "matlib") && !reborn_core::envflag::flag("REBORN_SKYLIB_CENTRE") {
            if let Some(p) = self.ws.palettes.get(1) {
                return (p.x + 15, p.y + 5);
            }
        }
        // Document Setup opens centred the first time and 16 px up and left of that every time
        // after: real duck, Ctrl+Alt+N three times, panel at (443, 351), (427, 335), (427, 335)
        // (real/dset3; the same after File > New, real/newesc s2 and s6). Animation Setup and
        // the save question stay where they were (real/aset3). REBORN_DSET_NOSHIFT: centred.
        if (cmd == "dset" || cmd == "ndoc") && DSET_SHOWN.load(std::sync::atomic::Ordering::Relaxed) >= 2 && !reborn_core::envflag::flag("REBORN_DSET_NOSHIFT") {
            let (x, y) = form_origin(w, h);
            return (x - 16, y - 16);
        }
        form_origin(w, h)
    }

    /// A preset in a setup dialog was clicked (Document Setup's size list).
    fn form_fired(&mut self) {
        let Some((cmd, f)) = self.form.as_mut() else { return };
        let Some(a) = f.fired.take() else { return };
        let up = f.fired_y < 0.5;
        if let (Some(next), "dont save") = (cmd.strip_prefix("savechg "), a.as_str()) {
            let next = next.to_string();
            self.form = None;
            if self.command_core(&next) {
                QUIT_ASKED.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            return;
        }
        if matches!(cmd.as_str(), "objlib" | "matlib" | "skylib") && matches!(a.as_str(), "add" | "delete" | "import" | "export") {
            let lib = cmd.clone();
            self.lib_button(&lib, &a);
            return;
        }
        if cmd == "aset" && a == "text mode" && !reborn_core::envflag::flag("REBORN_FORM_OLD") {
            // Real: a menu of Current Time / Working Range Low / High at the click, the shown
            // one ticked (aset_cur, aset_low captures).
            let (cx, cy) = self.ws_cursor();
            self.popup = Some(("aset mode".into(), ASET_MODES.iter().map(|s| s.to_string()).collect(), cx, cy));
            self.popup_ticks = vec![self.aset_mode];
            return;
        }
        if cmd == "aset" && a == "text mode" {
            let frames = !f.check("check frames");
            f.set_check(if frames { "check frames" } else { "check time" }, true);
            if let Some(l) = f.labels.iter_mut().find(|l| l.0 == "text mode") {
                l.1 = if frames { "Frames".into() } else { "SMPTE".into() };
            }
            return;
        }
        if cmd == "objlib" || cmd == "matlib" {
            let fonts = &self.ws.fonts;
            if let Some(l) = self.objlib.as_mut() {
                if l.fired(&a, up) {
                    if let Some(nf) = l.open(&self.bryce, &|f, s, z| fonts.get(f).map_or(s.len() as f32 * z * 0.5, |x| x.width(s, z))) {
                        *f = nf;
                    }
                }
            }
            return;
        }
        if cmd == "skylib" {
            if let Some(l) = self.skylib.as_mut() {
                if l.fired(&a, up) {
                    if let Some(nf) = l.open(&self.bryce) {
                        *f = nf;
                    }
                }
            }
            return;
        }
        if cmd == "esky" {
            if let (Some(k), Some(s)) = (a.strip_prefix("tab ").and_then(|k| k.parse::<usize>().ok()), self.skyedit.as_mut()) {
                s.take(f);
                s.tab = k.saturating_sub(1).min(2);
                if let Some(nf) = s.open(&self.bryce) {
                    *f = nf;
                }
            }
            return;
        }
        if cmd == "pref" && a == "percent arrows" {
            let v = f.get("percent used") as i32;
            let v = if v >= 100 { 10 } else { (v / 10 + 1) * 10 };
            f.set("percent used", v as f32);
            f.set_text("current ram", &format!("{} thr", render_threads(v as u32)));
            return;
        }
        if cmd == "dset" {
            if let Some(k) = a.strip_prefix("doc size").and_then(|k| k.parse::<usize>().ok()) {
                if let Some(&(w, h)) = DOC_PRESETS.get(k) {
                    let g = gcd(w as usize, h as usize).max(1) as f32;
                    f.set("doc res x", w);
                    f.set("doc res y", h);
                    f.set("doc aspect x", w / g);
                    f.set("doc aspect y", h / g);
                }
            }
        }
    }

    /// OK / Cancel on a setup dialog.
    /// The Render Report (reportrender.dat): the document's name, the render time as mm:ss, and
    /// the render's counts (`reborn_core::render::RayCounts`), each with its share per pixel.
    /// Numbers of a million or more read "1.02 mil" and shares two decimals (real/wl1: primary
    /// 559711 / 3.24, total 1.02 mil / 5.92). Hits, misses and intersect attempts count each
    /// object a ray is tested against, as Bryce's tracer does (`Scene::test_counts`; attempts =
    /// hits + misses): the start-up ground with a sphere gives 102781 / 193377 / 296158 and with
    /// two 102781 / 213177 / 315958, as the original's (real/rp_sph2, rep_2sph); water and a
    /// light 2.73 / 9.10 / 11.83 per pixel as real/wl1. REBORN_REPORT_PERRAY: one per ray.
    fn open_report(&mut self, took: std::time::Duration) {
        let Some(c) = *reborn_core::render::LAST_COUNTS.lock().unwrap() else { return };
        // White where no art lies: the 13 rows between the art (280 high) and the bottom bar
        // at 293 are 255 in the original (real/erend1 s1).
        let Some(mut f) = form::Form::open_on(&self.bryce, "reportrender.dat", &[], &[], &[], &[], [255, 255, 255, 255]) else { return };
        let num = |n: u64| if n >= 1_000_000 { format!("{:.2} mil", n as f64 / 1e6) } else { n.to_string() };
        let per = |n: u64| format!("{:.2}", n as f64 / c.pixels.max(1) as f64);
        let title = self.scene.as_deref().and_then(|p| std::path::Path::new(p).file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_else(|| "Untitled".into());
        let secs = took.as_secs();
        // The numbers' ink ends 7 px inside the totals' rects and 6 inside the per-pixel
        // ones (real/erend1 s1, every row); `ftext`'s right alignment leaves 4 and 3, so they
        // move 3 px left. Title and time are centred (within 0.3 px).
        let mut put = |e: &str, t: String, flags: u32| {
            let dx = if flags & 0x20 != 0 { -3 } else { 0 };
            f.labels.push((e.to_string(), t));
            f.label_flags.push((e.to_string(), flags, dx));
        };
        const CENTRE: u32 = 0x80 | 0x4000_0000;
        const RIGHT: u32 = 0x20 | 0x4000_0000;
        put("report doc title", title, CENTRE);
        put("report time text", format!("{:02}:{:02}", secs / 60, secs % 60), CENTRE);
        put("report pixels rendered", num(c.pixels), RIGHT);
        put("report pixels antialiased", num(c.antialiased), RIGHT);
        let total = c.primary + c.shadow;
        let attempts = c.hits + c.misses;
        for (k, n) in [("primary rays", c.primary), ("shadow rays", c.shadow), ("total rays", total), ("ray hits", c.hits), ("ray misses", c.misses), ("intersects", attempts)] {
            put(&format!("{k} total"), num(n), RIGHT);
            put(&format!("{k} per pixel"), per(n), RIGHT);
        }
        self.form = Some(("rprt".into(), f));
    }

    fn close_form(&mut self, ok: bool) {
        let Some((cmd, f)) = self.form.take() else { return };
        if cmd == "rprt" {
            self.refresh();
            return;
        }
        // The save question before File > New (`command_core` "ndoc").
        if let Some(next) = cmd.strip_prefix("savechg ") {
            if ok {
                if next != "rvrt2" {
                    self.save();
                }
                if self.command_core(next) {
                    QUIT_ASKED.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            self.refresh();
            return;
        }
        // Add Preset / Delete over a library: back to the library, changed on OK.
        if let Some((kind, lib)) = cmd.split_once(' ').filter(|(k, _)| *k == "addpreset" || *k == "delpreset") {
            let lib = lib.to_string();
            self.form = self.form_under.take();
            if ok {
                if kind == "addpreset" {
                    self.lib_add(&lib, &f);
                } else {
                    self.lib_delete(&lib);
                }
            }
            self.lib_reopen(&lib);
            self.refresh();
            return;
        }
        let sky_edit = self.skyedit.take();
        if !ok {
            self.refresh();
            return;
        }
        match cmd.as_str() {
            "objlib" | "matlib" => {
                // OK with an object preset picked adds its objects, grouped and selected.
                // REBORN_OBJLIB_NOADD only logs the pick.
                let lib = self.objlib.take();
                let pick = lib.as_ref().and_then(|l| Some((l.files.get(l.cat)?.clone(), l.sel.and_then(|k| l.presets.get(k))?, l.kind)));
                match pick {
                    Some((file, p, objlib::Kind::Objects)) if !reborn_core::envflag::flag("REBORN_OBJLIB_NOADD") => match objlib::preset_scene(&self.bryce, &file, p) {
                        Some(imp) => {
                            let before = self.path_lines.len();
                            self.merge_import(imp, &format!("{file} / {}", p.name), true);
                            if matches!(p.src, objlib::Src::File(_) | objlib::Src::Imp(..)) {
                                for k in before..self.path_lines.len() {
                                    self.merged_paths.push((k, p.path.clone(), p.ids));
                                }
                            }
                        }
                        None => eprintln!("bryce-reborn: preset {:?} could not be read", p.name),
                    },
                    // A material preset goes on every selected object, placed as the Materials
                    // Lab places its material (real/mlib2: the duck's "Mesh 2" turns red).
                    Some((file, p, objlib::Kind::Materials)) if !reborn_core::envflag::flag("REBORN_OBJLIB_NOADD") => match objlib::preset_material(&self.bryce, &file, p) {
                        Some(m) => {
                            let sel = self.sel_all();
                            if !sel.is_empty() {
                                self.checkpoint();
                            }
                            if let Some(sc) = self.scene_data.as_mut() {
                                for &i in &sel {
                                    if let Some(o) = sc.objects.get_mut(i) {
                                        let mut m = m.clone();
                                        let (xm, xt) = o.xform.map_or((Mat3::IDENTITY, Vec3::ZERO), |x| (x.to_local.inverse(), x.origin));
                                        // Placed as the importer places a file's materials: the
                                        // shape's own texture box and parametric kind (Object Top /
                                        // Front normalise by the box). REBORN_PRESET_UNITBOX: +-1, as before.
                                        use reborn_core::material::ParamShape as P;
                                        use reborn_core::scene::Shape as S;
                                        let (lo, hi, ps) = if reborn_core::envflag::flag("REBORN_PRESET_UNITBOX") {
                                            (Vec3::splat(-1.0), Vec3::splat(1.0), P::Other)
                                        } else {
                                            let (lo, hi) = reborn_core::br3::texture_box(&o.shape);
                                            let ps = match o.shape {
                                                S::Sphere { .. } => P::Sphere,
                                                S::Cube { .. } => P::Cube,
                                                S::Cylinder => P::Cylinder,
                                                S::Cone => P::Cone,
                                                S::Plane { .. } => P::Plane,
                                                _ => P::Other,
                                            };
                                            (lo, hi, ps)
                                        };
                                        m.place_textures(xm, xt, lo, hi, ps);
                                        o.material = m;
                                        if let Some(Some(k)) = self.links.get(i) {
                                            self.mat_edited.insert(*k);
                                        }
                                    }
                                }
                            }
                            self.rendered = false;
                            eprintln!("bryce-reborn: material {:?} on {} objects", p.name, sel.len());
                        }
                        None => eprintln!("bryce-reborn: material {:?} could not be read", p.name),
                    },
                    Some((_, p, _)) => eprintln!("bryce-reborn: preset {:?} picked", p.name),
                    None => {}
                }
                self.refresh();
            }
            "skylib" => {
                // OK with a preset picked: its sky and sun replace the scene's.
                let lib = self.skylib.take();
                let pick = lib.as_ref().and_then(|l| l.sel.and_then(|k| l.presets.get(k)));
                if let (Some(p), Some(path)) = (pick, self.scene.clone().or_else(|| Some(String::new()))) {
                    // The open document as held (a new, unsaved one has no file to read: every
                    // preset failed there, "record sizes differ"; the asset test found it).
                    // REBORN_SKYLIB_FROMFILE: read the scene's file, as before.
                    let held = self.source.as_ref().map(|s| s.0.clone()).filter(|_| !reborn_core::envflag::flag("REBORN_SKYLIB_FROMFILE"));
                    let sky = match &p.src {
                        objlib::Src::User(id, _) => objlib::user_import(skylib::FILE, *id).map(|i| i.scene.sky),
                        _ => match held {
                            // The document keeps the preset's records, so Save writes them: before,
                            // only the live sky changed and Save wrote the sky the file was opened
                            // with (save_sky writes field edits against the opened sky). The opened
                            // sky becomes the preset's, the base for later Sky & Fog edits.
                            // REBORN_SKYLIB_NOKEEP: the document's bytes stay as opened.
                            Some(b) => skylib::apply_bytes(b, p).map(|(sky, bytes)| {
                                if !reborn_core::envflag::flag("REBORN_SKYLIB_NOKEEP") {
                                    if let Some(src) = self.source.as_mut() {
                                        src.0 = bytes;
                                    }
                                    self.orig_sky = sky.raw;
                                }
                                sky
                            }),
                            None => skylib::apply(std::path::Path::new(&path), p),
                        },
                    };
                    match sky {
                        Some(sky) => {
                            if let Some(sc) = self.scene_data.as_mut() {
                                sc.sky = sky;
                            }
                            eprintln!("bryce-reborn: sky preset {:?} applied", p.name);
                        }
                        None => eprintln!("bryce-reborn: sky preset {:?} not applied (record sizes differ)", p.name),
                    }
                    self.sync_sky_states();
                    self.rendered = false;
                }
                self.refresh();
            }
            "dset" | "ndoc" => {
                if cmd == "ndoc" {
                    self.make_new_document();
                }
                let (ax, ay) = (f.get("doc aspect x"), f.get("doc aspect y"));
                let mut h = f.get("doc res y");
                let w = f.get("doc res x").round().clamp(16.0, 4000.0);
                // Constrain Proportions: a changed aspect ratio sets the height from the width.
                let g = gcd(self.doc_res.0, self.doc_res.1).max(1) as f32;
                let old = (self.doc_res.0 as f32 / g, self.doc_res.1 as f32 / g);
                if f.check("constrain prop") && ax > 0.0 && ay > 0.0 && (ax, ay) != old {
                    h = w * ay / ax;
                }
                let h = h.round().clamp(16.0, 4000.0);
                self.doc_res = (w as usize, h as usize);
                set_layout(None, Some(self.doc_res));
                self.ws.relayout();
                if reborn_core::envflag::flag("REBORN_FORM_OLD") {
                    self.doc_aa = ["check aa", "check aa normal", "check aa fine"].iter().position(|n| f.check(n)).unwrap_or(1) as u32;
                } else {
                    // The AntiAliasing check is "Antialiased Render" (doc_aa 2); off keeps the
                    // normal render.
                    self.doc_aa = if f.check("check aa") { if f.check("check aa fine") && !reborn_core::envflag::flag("REBORN_DSET_AAOLD") { 3 } else { 2 } } else { self.doc_aa.min(1) };
                    self.aa_set = true;
                }
                self.render_res = (0..RENDER_RES.len()).position(|k| f.check(&format!("render res {k}"))).unwrap_or(RES_1X);
                self.report_time = f.check("check report");
                eprintln!("bryce-reborn: document {}x{} aa {}", w, h, self.doc_aa);
            }
            "esky" => {
                if let (Some(mut s), Some(sc)) = (sky_edit, self.scene_data.as_mut()) {
                    s.take(&f);
                    s.apply(&mut sc.sky);
                    eprintln!("bryce-reborn: environmental attributes set: {:?}", sc.sky.env_values());
                }
                self.sync_sky_states();
                self.rendered = false;
                self.refresh();
            }
            "e3tr" => {
                let off = Vec3::new(f.get("offset x"), f.get("offset y"), f.get("offset z"));
                let r = Vec3::new(f.get("rotate x"), f.get("rotate y"), f.get("rotate z")).map(f32::to_radians);
                let s = Vec3::new(f.get("scale x"), f.get("scale y"), f.get("scale z")) / 100.0;
                let rot = Mat3::from_euler(reborn_core::glam::EulerRot::XYZ, r.x, r.y, r.z);
                let sel = self.sel_all();
                if !sel.is_empty() {
                    self.checkpoint();
                }
                for i in sel {
                    let Some(o) = self.scene_data.as_mut().and_then(|sc| sc.objects.get_mut(i)) else { continue };
                    let Some(x) = o.xform else { continue };
                    let m = rot * Mat3::from_diagonal(s) * x.to_local.inverse();
                    o.xform = Xform::from_world(m, x.origin + off);
                }
                self.rendered = false;
                self.refresh();
            }
            "aset" => {
                let fps = f.get("text fps").clamp(1.0, 120.0);
                let t = |p: &str| f.get(&format!("text {p} hour")) * 3600.0 + f.get(&format!("text {p} minute")) * 60.0 + f.get(&format!("text {p} second")) + f.get(&format!("text {p} frame")) / fps;
                self.anim = [t("dur").max(0.0), fps];
                self.time_frames = f.check("check frames");
                self.play_mode = ["check once", "check repeat", "check pendulum"].iter().position(|n| f.check(n)).unwrap_or(0);
                eprintln!("bryce-reborn: animation {}s at {} fps", self.anim[0], fps);
                // The fields hold whichever time the "Current" menu shows.
                let mut v = self.aset_vals;
                v[self.aset_mode.min(2)] = t("cur") as f64;
                let d = self.anim[0] as f64;
                self.work_range = (v[1] > 1e-6 || (v[2] - d).abs() > 1e-6).then_some((v[1].max(0.0), v[2].max(v[1])));
                self.set_time(v[0]);
            }
            "mrep" => {
                let n = f.get("quanity").round().clamp(1.0, 500.0) as usize;
                let off = Vec3::new(f.get("offset x"), f.get("offset y"), f.get("offset z"));
                let rot = Mat3::from_euler(reborn_core::glam::EulerRot::XYZ, f.get("rotate x").to_radians(), f.get("rotate y").to_radians(), f.get("rotate z").to_radians());
                let sc = Vec3::new(f.get("scale x"), f.get("scale y"), f.get("scale z")) / 100.0;
                let scale_offsets = f.check("scale translation check");
                self.multi_replicate(n, off, rot, sc, scale_offsets);
            }
            "camera" => {
                if let Some(t) = &f.tabs {
                    self.camera_la = t.v.clone();
                }
                let n = f.text("object name");
                if !n.trim().is_empty() {
                    self.camera_name = n;
                }
                self.cam_mode = ["trackball check", "center check", "tripod check", "free check"].iter().position(|n| f.check(n)).unwrap_or(0);
                if let Some(sc) = &mut self.scene_data {
                    let c = &mut sc.camera;
                    let pos = Vec3::new(f.get("offset x"), f.get("offset y"), f.get("offset z"));
                    let tgt = Vec3::new(f.get("origin x"), f.get("origin y"), f.get("origin z"));
                    let (pitch, yaw, bank) = (f.get("rotate x").to_radians(), f.get("rotate y").to_radians(), f.get("rotate z").to_radians());
                    // The target moved: aim at it. Otherwise the angles decide the aim.
                    let moved_target = (tgt - c.target).length() > 1e-4;
                    let dist = (c.target - c.position).length().max(1.0);
                    let fwd = if moved_target { (tgt - pos).normalize_or_zero() } else { Vec3::new(yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos()) };
                    c.position = pos;
                    c.target = if moved_target { tgt } else { pos + fwd * dist };
                    let right = fwd.cross(Vec3::Y).normalize_or_zero();
                    let up0 = right.cross(fwd);
                    c.up = (bank.abs() > 1e-5).then(|| up0 * bank.cos() + right * bank.sin());
                    c.fov_deg = f.get("field of view").clamp(1.0, 179.0);
                    c.pan = (f.get("pan h"), f.get("pan v"));
                    let z = (f.get("scale") / 100.0).max(0.01);
                    c.zoom = (z, z);
                }
                self.doc_camera = None;
                self.view = 0;
            }
            "pref" => {
                self.prefs.reopen_last = f.check("prev state");
                self.prefs.image_with_scene = f.check("image with scene");
                self.prefs.create_in_view = f.check("objs in view");
                self.prefs.copy_sky = f.check("copy sky");
                self.prefs.render_share = (f.get("percent used").round() as u32).clamp(10, 100);
                self.prefs.save();
            }
            _ => {}
        }
        self.refresh();
    }

    /// Edit ▸ Multi-Replicate: `n` copies, each moved, rotated and sized from the one before.
    fn multi_replicate(&mut self, n: usize, off: Vec3, rot: Mat3, sc: Vec3, scale_offsets: bool) {
        let Some(i) = self.selected else { return };
        let Some(x0) = self.scene_data.as_ref().and_then(|s| s.objects.get(i)).and_then(|o| o.xform) else { return };
        self.checkpoint();
        self.pad();
        let (mut m, mut t) = (x0.to_local.inverse(), x0.origin);
        let mut step = off;
        let src = self.scene_data.as_ref().unwrap().objects[i].clone();
        let g = self.groups[i];
        let mut new = Vec::new();
        for k in 0..n {
            m = rot * Mat3::from_diagonal(sc) * m;
            t += step;
            if scale_offsets {
                step *= sc;
            }
            let mut o = src.clone();
            o.name = format!("{} {}", src.name, k + 2);
            o.xform = Xform::from_world(m, t);
            let sc_ = self.scene_data.as_mut().unwrap();
            sc_.objects.push(o);
            self.links.push(None);
            self.groups.push(if g != 0 { g } else { 0 });
            new.push(sc_.objects.len() - 1);
        }
        self.selected = new.last().copied();
        self.also.clear();
        self.rendered = false;
        self.refresh();
    }

    /// Edit ▸ Paste: the clipboard's objects, nudged so they don't sit exactly on the originals.
    fn paste(&mut self) {
        if self.clip.is_empty() && self.clip_lights.is_empty() {
            return;
        }
        self.checkpoint();
        self.pad();
        let lit = self.clip_lights.clone();
        let Some(sc) = &mut self.scene_data else { return };
        let mut new = Vec::new();
        for o in &self.clip {
            sc.objects.push(o.clone());
            self.links.push(None);
            self.groups.push(0);
            new.push(sc.objects.len() - 1);
        }
        let lit = self.add_light_copies(&lit);
        self.select_copies(new, lit);
        self.rendered = false;
        self.refresh();
        // The status text is empty after Paste (real/lm5 s6), as after Duplicate.
        if !reborn_core::envflag::flag("REBORN_DUP_INFO") {
            self.ws.info = Vec::new();
        }
    }

    /// Edit ▸ Replicate: duplicate, then apply the same move/rotate/size again that took the last
    /// duplicate away from its original (Bryce's "step and repeat").
    fn replicate(&mut self, n: usize) {
        for _ in 0..n {
            let sel = self.sel_all();
            let Some(sc) = &self.scene_data else { return };
            // The step: this object's placement relative to the object it was copied from.
            let steps: Vec<Option<(Mat3, Vec3)>> = sel
                .iter()
                .map(|&i| {
                    let x = sc.objects.get(i)?.xform?;
                    let (m1, t1) = (x.to_local.inverse(), x.origin);
                    let (m0, t0) = *self.dup_src.get(&i)?;
                    let d = m1 * m0.inverse();
                    Some((d, t1 - d * t0))
                })
                .collect();
            let before: Vec<(Mat3, Vec3)> = sel
                .iter()
                .map(|&i| sc.objects[i].xform.map_or((Mat3::IDENTITY, Vec3::ZERO), |x| (x.to_local.inverse(), x.origin)))
                .collect();
            self.duplicate_selected();
            let new = self.sel_all();
            for (k, &j) in new.iter().enumerate() {
                let (m1, t1) = before[k];
                self.dup_src.insert(j, (m1, t1));
                if let (Some(Some((d, dt))), Some(o)) = (steps.get(k), self.scene_data.as_mut().and_then(|s| s.objects.get_mut(j))) {
                    o.xform = Xform::from_world(*d * m1, *d * t1 + *dt);
                } else if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(j)) {
                    // No step yet: offset by one unit so the copy is visible.
                    o.xform = Xform::from_world(m1, t1 + Vec3::new(1.0, 0.0, 0.0));
                }
            }
        }
        self.rendered = false;
        self.refresh();
    }

    /// Objects ▸ Reset: undo rotation, size and shear, keeping each object where it is.
    fn reset_objects(&mut self) {
        let sel = self.sel_all();
        if sel.is_empty() {
            return;
        }
        self.checkpoint();
        for i in sel {
            if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) {
                if let Some(x) = o.xform {
                    let size = if matches!(o.shape, reborn_core::scene::Shape::Terrain(_)) { 20.0 } else { 2.0 };
                    o.xform = Xform::from_world(Mat3::from_diagonal(Vec3::splat(size)), x.origin);
                }
            }
        }
        self.rendered = false;
        self.refresh();
    }

    /// Objects ▸ Edit Material…: open the Materials Lab on the selected object.
    fn open_matlab(&mut self) {
        // Nothing selected: real Bryce still opens the lab (Ctrl+M), on its own sphere with its
        // default material (dockworld4, a click that selected nothing; real/labcube/labdump.bin:
        // the selection slot holds the lab sphere, identity m1, m2 1.25 at y 1.26, material 0.498
        // grey, diffusion 1, ambience 0.1965; lab.png shows 100 / 19.7). close_matlab applies
        // nothing without a selection. REBORN_LAB_NEEDSEL refuses as before.
        let need_sel = reborn_core::envflag::flag("REBORN_LAB_NEEDSEL");
        let (Some(sc), sel) = (&self.scene_data, self.selected) else {
            eprintln!("bryce-reborn: select an object to edit its material");
            return;
        };
        let Some(i) = sel.or_else(|| (!need_sel).then_some(usize::MAX)) else {
            eprintln!("bryce-reborn: select an object to edit its material");
            return;
        };
        if i == usize::MAX {
            self.matlab = matlab::MatLab::open(&self.bryce, &matlab::MatLab::lab_floor());
            if let Some(l) = self.matlab.as_mut() {
                l.guide = self.ws.guide_time;
            }
        }
        if let Some(o) = sc.objects.get(i) {
            // Several objects selected (a group): real Bryce opens the lab on its own default
            // material, not the first member's (lighttut, the lighthouse group selected; the lab
            // copy's material in labgrp/labdump.bin is 0.498 grey, diffusion 1, ambience 0.1965,
            // the lab default; the base's own is 0.953 white). Only checked with members whose
            // materials differ. REBORN_LAB_GROUPFIRST keeps the first member's material.
            let multi = self.sel_all().len() > 1 && !reborn_core::envflag::flag("REBORN_LAB_GROUPFIRST");
            let mat = if multi { matlab::MatLab::lab_default() } else { o.material.clone() };
            self.matlab = matlab::MatLab::open(&self.bryce, &mat);
            if let Some(l) = self.matlab.as_mut() {
                l.guide = self.ws.guide_time;
            }
            if let Some(l) = self.matlab.as_mut().filter(|_| !reborn_core::envflag::flag("REBORN_LAB_SPHEREPREVIEW")) {
                l.sel_shape = Some(o.shape.clone());
                if let Some(x) = &o.xform {
                    let w = x.to_local.inverse();
                    l.sel_size = reborn_core::glam::Vec3::new(w.x_axis.length(), w.y_axis.length(), w.z_axis.length());
                }
                l.preview_shape = 3;
                l.update_preview();
            }
        }
        // Tray name popup: saved presets, then the textures used in this scene.
        let mut lib: Vec<(String, reborn_core::material::TexRef)> = Vec::new();
        let perm = sc.objects.iter().find_map(|o| match &o.material.texture {
            reborn_core::material::Texture::Bryce { perm, .. } => Some(perm.clone()),
            _ => None,
        });
        let perm = perm.or_else(|| reborn_core::bnoise::Perm::locate().map(std::sync::Arc::new));
        if let Some(pm) = &perm {
            for (n, t) in texio::presets() {
                lib.push((n, (std::sync::Arc::new(t), pm.clone(), reborn_core::material::TexSpace::identity())));
            }
        }
        for o in &sc.objects {
            if let reborn_core::material::Texture::Bryce { tex, perm, space, .. } = &o.material.texture {
                if !lib.iter().any(|(_, t)| std::sync::Arc::ptr_eq(&t.0, tex)) && lib.len() < 30 {
                    lib.push((o.name.clone(), (tex.clone(), perm.clone(), *space)));
                }
            }
        }
        if let Some(l) = self.matlab.as_mut() {
            l.library = lib;
        }
    }

    fn pictedit_result(&mut self, r: matlab::LabResult) {
        if let Some(w) = self.pictedit.as_mut().and_then(|p| p.want_load.take()) {
            self.command_core(&format!("pe_{w}"));
        }
        match r {
            matlab::LabResult::None => return,
            matlab::LabResult::Redraw => {}
            matlab::LabResult::Ok => {
                // The result becomes the selection's picture texture, once across each face.
                // With the window opened by the 2D Picture icon the new object and its picture
                // are one undo step: Ctrl+Z after OK takes the object away (real/pict_c_ok s6).
                let fresh = PICT_NEW.swap(false, std::sync::atomic::Ordering::Relaxed);
                if let (Some(pe), Some(i)) = (self.pictedit.take(), self.selected) {
                    if let Some(img) = pe.total() {
                        if !fresh {
                            self.checkpoint();
                        }
                        if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) {
                            let mapping = reborn_core::btexture::Mapping { mode: 2, flags: 0, scale: [0.0; 3], offset: [0.0; 3], quat: [0.0; 4], picture: true };
                            let pict = std::sync::Arc::new(reborn_core::picture::PictTexture { mapping, image: std::sync::Arc::new(img) });
                            let mut space = reborn_core::material::TexSpace::identity();
                            if let Some(x) = o.xform {
                                let shape = match o.shape {
                                    reborn_core::scene::Shape::Sphere { .. } => reborn_core::material::ParamShape::Sphere,
                                    reborn_core::scene::Shape::Cylinder | reborn_core::scene::Shape::Cone => reborn_core::material::ParamShape::Cylinder,
                                    reborn_core::scene::Shape::Cube { .. } => reborn_core::material::ParamShape::Cube,
                                    _ => reborn_core::material::ParamShape::Plane,
                                };
                                space.param = Some((shape, (x.to_local * 2.0).as_dmat3(), x.origin.as_dvec3()));
                            }
                            o.material.texture = reborn_core::material::Texture::Picture { pict, space };
                        }
                        if let Some(Some(k)) = self.links.get(i) {
                            self.mat_edited.insert(*k);
                        }
                        self.rendered = false;
                        self.refresh();
                    }
                }
                self.pictedit = None;
            }
            matlab::LabResult::Cancel => {
                self.pictedit = None;
                // Cancelled after the 2D Picture icon, there is no new object: "2 objects"
                // again, Ctrl+Z changes nothing, and the next one made is still "2D Face 1"
                // (real/pict_cancel s2, real/pict_c_ok s2, s3, s5). REBORN_2DPICT_KEEP: the
                // object stays, as before.
                if PICT_NEW.swap(false, std::sync::atomic::Ordering::Relaxed) && !reborn_core::envflag::flag("REBORN_2DPICT_KEEP") {
                    if let Some(s) = self.undo.pop() {
                        self.restore(s);
                        if let Some(n) = NAME_SEQ.lock().unwrap().get_mut("2D Face") {
                            *n = n.saturating_sub(1);
                        }
                    }
                }
            }
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// The Materials Lab asked for an editor on one of its texture slots.
    fn lab_request(&mut self) {
        let Some((k, deep)) = self.matlab.as_mut().and_then(|l| l.request.take()) else { return };
        let Some((tex, perm, _)) = self.matlab.as_ref().and_then(|l| l.slot_tex(k)) else {
            self.overlay = Some("TEXTURE\nPicture slots are edited with Objects > Edit 2d Pictures.".into());
            return;
        };
        if deep {
            self.dte = dte::Dte::open(&self.bryce, &tex, perm);
            self.dte_slot = Some(k);
        } else {
            let name = format!("Texture {}", ["A", "B", "C", "D"][k.min(3)]);
            self.qtex = qtex::QuickTex::open(&self.bryce, &tex, perm, &name).map(|q| (k, q));
        }
    }

    fn qtex_result(&mut self, r: matlab::LabResult) {
        match r {
            matlab::LabResult::None => return,
            matlab::LabResult::Redraw => {}
            matlab::LabResult::Ok => {
                if let Some((k, q)) = self.qtex.take() {
                    let cur = self.matlab.as_ref().and_then(|l| l.slot_tex(k));
                    if let (Some(l), Some((_, perm, space))) = (self.matlab.as_mut(), cur) {
                        l.set_slot_tex(k, (std::sync::Arc::new(q.tex.clone()), perm, space));
                    }
                }
            }
            matlab::LabResult::Cancel => self.qtex = None,
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            paths: (!reborn_core::envflag::flag("REBORN_UNDO_NOPATHS")).then(|| (self.path_lines.clone(), self.merged_paths.clone(), self.sel_path, self.path_base)),
            light_pos: self.light_pos.clone(),
            light_file: self.light_file.clone(),
            info_base: self.info_base,
            scene: self.scene_data.clone(),
            selected: self.selected,
            links: self.links.clone(),
            deleted: self.deleted.clone(),
            mat_edited: self.mat_edited.clone(),
            terrain_edited: self.terrain_edited.clone(),
            keys: self.keys.clone(),
            also: self.also.clone(),
            groups: self.groups.clone(),
            file_groups: self.file_groups.clone(),
            box_groups: self.box_groups.clone(),
            file_chains: self.file_chains.clone(),
            box_chains: self.box_chains.clone(),
            ungrouped: self.ungrouped.clone(),
            merged: self.merged.clone(),
        }
    }

    /// Every selected object index: the primary first.
    /// File groups selected whole: the outermost group of a selected object, when every object
    /// under it is selected. REBORN_NOGROUPSEL: none.
    fn selected_file_groups(&self) -> Vec<u32> {
        if reborn_core::envflag::flag("REBORN_NOGROUPSEL") {
            return Vec::new();
        }
        let sel = self.sel_all();
        let mut out: Vec<u32> = Vec::new();
        for &i in &sel {
            let Some(&g) = self.file_chains.get(i).and_then(|c| c.first()) else { continue };
            if out.contains(&g) || !self.group_names.contains_key(&g) {
                continue;
            }
            if self.file_chains.iter().enumerate().all(|(j, c)| !c.contains(&g) || sel.contains(&j)) {
                out.push(g);
            }
        }
        out
    }

    fn sel_all(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.selected.into_iter().collect();
        for &i in &self.also {
            if !v.contains(&i) {
                v.push(i);
            }
        }
        v
    }

    /// Keep the per-object side tables as long as the object list.
    fn pad(&mut self) {
        let n = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
        self.links.resize(n, None);
        self.groups.resize(n, 0);
        self.file_groups.resize(n, 0);
        self.file_chains.resize(n, Vec::new());
        self.merged.resize(n, false);
    }

    /// The selection as the wireframe view takes it: with a whole file group selected, its
    /// bounding boxes too (numbered after the scene's objects), so they draw selected and carry
    /// the handles.
    /// Objects drawn at 16 wire steps instead of 32. Bryce's per-object wire pass (0x5d3ca0) hands
    /// the object's wire routine (vtable +0x190) the view's second count, 16 (view +4, set to 0x10
    /// at 0x5d21c8), when the object is selected (flag word 0x878 bit 0, 0x571f10) or is a selected
    /// group (vtable +0xa8, 0x56f9f0), and the first, 32 (0x20 at 0x5d21c2), otherwise; the camera
    /// always gets 32 (class 'camr', 0x5d40bb). Members of a selected group keep their own bit clear
    /// (real/ugrp2), so they stay at 32. REBORN_WIRE_HALFSESSION: the old rule, 16 for every object
    /// made in this session.
    fn wire_half(&self, merged_full: bool) -> Vec<usize> {
        if reborn_core::envflag::flag("REBORN_WIRE_HALFSESSION") {
            return (0..self.scene_data.as_ref().map_or(0, |s| s.objects.len())).filter(|&i| !matches!(self.links.get(i), Some(Some(_))) && !(merged_full && self.merged.get(i) == Some(&true))).collect();
        }
        let sel = self.sel_all();
        let whole = |g: u32| self.file_groups.iter().enumerate().all(|(i, f)| *f != g || sel.contains(&i));
        sel.iter().copied().filter(|&i| match self.file_groups.get(i).copied() {
            Some(g) if g != 0 => !whole(g),
            _ => true,
        }).collect()
    }

    fn wire_sel(&self) -> Vec<usize> {
        let mut sel = self.sel_all();
        let Some(scene) = &self.scene_data else { return sel };
        // Every file group whose members are all selected (real/ugrp2: after Ungroup, Group 3's
        // boxes stay in the selection colour beside Cone 3). REBORN_GROUPSEL_ONE: only when the
        // selection is one group.
        let whole: Vec<u32> = if reborn_core::envflag::flag("REBORN_GROUPSEL_ONE") {
            let g = sel.first().and_then(|&i| self.file_groups.get(i)).copied().unwrap_or(0);
            if g != 0 && sel.iter().all(|i| self.file_groups.get(*i) == Some(&g)) { vec![g] } else { Vec::new() }
        } else {
            let mut v: Vec<u32> = sel.iter().filter_map(|&i| self.file_groups.get(i).copied()).filter(|&g| g != 0).collect();
            v.sort_unstable();
            v.dedup();
            v.retain(|g| self.file_groups.iter().enumerate().all(|(i, f)| f != g || sel.contains(&i)));
            v
        };
        if !whole.is_empty() {
            let first = scene.objects.len() + scene.wire_only.len().saturating_sub(scene.group_boxes);
            sel.extend(self.box_groups.iter().enumerate().filter(|(_, b)| whole.contains(b)).map(|(k, _)| first + k));
        }
        sel
    }

    fn set_selection(&mut self, mut v: Vec<usize>) {
        self.pad();
        self.sel_path = None;
        // Grouped objects select together.
        let gs: Vec<u32> = v.iter().filter_map(|&i| self.groups.get(i).copied()).filter(|&g| g != 0).collect();
        for (i, g) in self.groups.iter().enumerate() {
            if gs.contains(g) && !v.contains(&i) {
                v.push(i);
            }
        }
        let fs: Vec<u32> = v.iter().filter_map(|&i| self.file_groups.get(i).copied()).filter(|&g| g != 0).collect();
        for (i, g) in self.file_groups.iter().enumerate() {
            if fs.contains(g) && !v.contains(&i) {
                v.push(i);
            }
        }
        self.selected = v.first().copied();
        self.also = v.into_iter().skip(1).collect();
        // Any change of selection drops a selected light: real, a new radial light and then
        // Next in the selection palette, which selects the water plane, leaves the light
        // yellow and stays so after (real/sp13 s10..s12). Ours kept it and showed it selected
        // again whenever no object was. REBORN_LIGHT_STICKY: kept, as before.
        if !reborn_core::envflag::flag("REBORN_LIGHT_STICKY") {
            self.sel_light = None;
        }
        self.more_lights.clear();
    }

    fn light_deletable(&self, k: usize) -> bool {
        let Some(sc) = &self.scene_data else { return false };
        let file = self.light_file.get(k).copied().flatten().is_some();
        !reborn_core::envflag::flag("REBORN_NOLIGHTDELETE") && k < sc.lights.len() && self.light_pos.get(k).copied().flatten().is_some() && !(file && sc.light_slots.iter().any(|&(l, _)| l == k))
    }

    /// Take light `k` out of the scene; a file's light also out of the file's own counts and,
    /// at the next save, out of the file.
    fn remove_light(&mut self, k: usize) {
        let Some(sc) = &mut self.scene_data else { return };
        let polys = light_polys(&sc.lights[k]);
        sc.lights.remove(k);
        sc.light_slots.retain(|&(l, _)| l != k);
        sc.light_slots.iter_mut().for_each(|(l, _)| if *l > k { *l -= 1 });
        sc.light_made.retain(|&(l, _)| l != k);
        sc.light_made.iter_mut().for_each(|(l, _)| if *l > k { *l -= 1 });
        self.light_pos.remove(k);
        if k < self.light_file.len() {
            if let Some(b) = self.light_file.remove(k) {
                self.deleted.push(b);
                if let Some((n, p)) = &mut self.info_base {
                    *n -= 1;
                    *p -= polys;
                }
            }
        }
    }

    fn delete_selected(&mut self) {
        let mut sel = self.sel_all();
        // A selected path merged from a preset is deleted like an object: it leaves the view,
        // the counts and the saved file. REBORN_NOPATHDELETE: none is deleted.
        // A path that came with the file goes too and leaves the file's object list on Save:
        // real Bryce, its own document with a plane and a path, the path clicked and Delete,
        // reads "2 objects" / "1 polygons" from "3 objects" / "2 polygons" and saves the file
        // without it (real/ownpdel s3, saved.br3). REBORN_NOFILEPATHDELETE: a file's path stays.
        if let (true, Some(k), false) = (sel.is_empty(), self.sel_path, reborn_core::envflag::flag("REBORN_NOPATHDELETE")) {
            let file_path = k < self.path_base && !reborn_core::envflag::flag("REBORN_NOFILEPATHDELETE");
            if (k >= self.path_base || file_path) && k < self.path_lines.len() {
                self.checkpoint();
                if file_path {
                    self.deleted.push(self.path_lines[k].id);
                    self.path_base -= 1;
                    if let Some((n, p)) = &mut self.info_base {
                        *n -= 1;
                        *p -= 1;
                    }
                }
                self.path_lines.remove(k);
                self.merged_paths.retain(|(i, _, _)| *i != k);
                self.merged_paths.iter_mut().for_each(|(i, _, _)| if *i > k { *i -= 1 });
                self.sel_path = None;
                self.rendered = false;
                self.refresh();
            }
            return;
        }
        // A selected light made in this session is deleted like an object: real, one of two
        // new radial lights selected, Delete leaves the other and "6 objects" / "2580
        // polygons" (real/sp14 s11). A file's light goes the same way and its record leaves
        // the file (real/fl1 s11); one with a lit volume object stays.
        // REBORN_NOLIGHTDELETE: no light is deleted, as before.
        if let (true, Some(k), false) = (sel.is_empty(), self.sel_light, reborn_core::envflag::flag("REBORN_NOLIGHTDELETE")) {
            if self.light_deletable(k) {
                self.checkpoint();
                self.remove_light(k);
                self.sel_light = None;
                self.rendered = false;
                self.refresh();
            }
            return;
        }
        if sel.is_empty() && self.more_lights.is_empty() {
            return;
        }
        self.checkpoint();
        self.pad();
        // The session's lights of a selection of several things go with it: real duck with
        // two new radial lights, Select All and Delete leave an empty document reading "1
        // objects" / "0 polygons" (real/ml1 s8).
        let mut ls = std::mem::take(&mut self.more_lights);
        ls.sort_unstable_by(|a, b| b.cmp(a));
        for k in ls {
            if self.light_deletable(k) {
                self.remove_light(k);
            }
        }
        sel.sort_unstable_by(|a, b| b.cmp(a));
        for i in sel {
            let Some(sc) = &mut self.scene_data else { break };
            if i >= sc.objects.len() {
                continue;
            }
            sc.objects.remove(i);
            self.time_edits = std::mem::take(&mut self.time_edits).into_iter().filter(|(k, _)| *k != i).map(|(k, v)| (if k > i { k - 1 } else { k }, v)).collect();
            self.keys = std::mem::take(&mut self.keys).into_iter().filter(|(k, _)| *k != i).map(|(k, v)| (if k > i { k - 1 } else { k }, v)).collect();
            self.light_pos.iter_mut().flatten().for_each(|p| if *p > i { *p -= 1 });
            // Solo mode stays on with what is left of its objects: real, both spheres shown,
            // one deleted, the other is still the only thing drawn (real/sp12 s10).
            if let Some(shown) = &mut self.solo {
                shown.retain(|&v| v != i);
                shown.iter_mut().for_each(|v| if *v > i { *v -= 1 });
            }
            sc.light_volumes.retain(|&v| v != i);
            sc.light_volumes.iter_mut().for_each(|v| if *v > i { *v -= 1 });
            sc.light_slots.retain(|&(_, v)| v != i);
            sc.light_slots.iter_mut().for_each(|(_, v)| if *v > i { *v -= 1 });
            sc.light_made.iter_mut().for_each(|(_, n)| if *n > i { *n -= 1 });
            sc.origin_lines.retain(|&(v, _)| v != i);
            sc.origin_lines.iter_mut().for_each(|(v, _)| if *v > i { *v -= 1 });
            self.groups.remove(i);
            if i < self.merged.len() {
                self.merged.remove(i);
            }
            if i < self.file_groups.len() {
                self.file_groups.remove(i);
            }
            if i < self.file_chains.len() {
                self.file_chains.remove(i);
            }
            if let Some(k) = self.links.remove(i) {
                if let Some(Some(si)) = self.source.as_ref().and_then(|(_, s)| s.get(k)) {
                    self.deleted.push(si.block);
                }
            }
        }
        self.selected = None;
        self.also.clear();
        self.rendered = false;
        self.refresh();
    }

    fn duplicate_selected(&mut self) {
        let sel = self.sel_all();
        let lit: Vec<_> = self.scene_data.as_ref().map_or(Vec::new(), |s| self.lights_edited().iter().map(|&k| s.lights[k].clone()).collect());
        if sel.is_empty() && lit.is_empty() {
            return;
        }
        self.checkpoint();
        self.pad();
        let Some(sc) = &mut self.scene_data else { return };
        // Copies of grouped objects form a new group of their own.
        let next = self.groups.iter().copied().max().unwrap_or(0) + 1;
        let mut new = Vec::new();
        for &i in &sel {
            let Some(o) = sc.objects.get(i) else { continue };
            let mut copy = o.clone();
            copy.name = format!("{} copy", o.name);
            if let Some(x) = o.xform {
                self.dup_src.insert(sc.objects.len(), (x.to_local.inverse(), x.origin));
            }
            sc.objects.push(copy);
            self.links.push(None);
            self.groups.push(if self.groups[i] != 0 { next } else { 0 });
            new.push(sc.objects.len() - 1);
        }
        let lit = self.add_light_copies(&lit);
        self.select_copies(new, lit);
        self.rendered = false;
        self.refresh();
        // Real leaves the status text empty after Duplicate (real/keys s7, Ctrl+D on all of
        // duck's objects). REBORN_DUP_INFO: the copies' text, as before.
        if !reborn_core::envflag::flag("REBORN_DUP_INFO") {
            self.ws.info = Vec::new();
        }
    }

    /// Objects ▸ Group Objects / UnGroup Objects.
    fn group_selected(&mut self, on: bool) {
        let sel = self.sel_all();
        if sel.len() < 2 && on {
            return;
        }
        self.checkpoint();
        self.pad();
        let id = if on { self.groups.iter().copied().max().unwrap_or(0) + 1 } else { 0 };
        // In-app groups live above any group ids from the file.
        let base = 1_000_000u32;
        // Ungrouping a file group removes only its outer level (real/ugrp2: Group 4 goes, Group 3
        // inside it stays a group and its box stays; Group 4's box goes). REBORN_UNGROUP_FLAT:
        // every level at once, as before.
        let peel = !on && !reborn_core::envflag::flag("REBORN_UNGROUP_FLAT");
        if peel {
            self.peel_file_groups(&sel);
        }
        for i in sel {
            if let Some(g) = self.groups.get_mut(i) {
                *g = id;
            }
            if let (false, false, Some(g)) = (on, peel, self.file_groups.get_mut(i)) {
                *g = 0;
            }
            if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) {
                if let Some((_, r)) = o.csg {
                    o.csg = Some((if id == 0 { 0 } else { base + id }, r));
                }
            }
        }
        self.rendered = false;
        self.refresh();
    }

    /// Take the outermost file group off the selected objects: objects and boxes inside it move
    /// to the next group in (a new group number) or to none, and the group's own box goes.
    /// Objects without a known chain (merged from another file) leave their file group outright.
    fn peel_file_groups(&mut self, sel: &[usize]) {
        let mut gone: Vec<u32> = Vec::new();
        for &i in sel {
            if self.file_groups.get(i).copied().unwrap_or(0) == 0 {
                continue;
            }
            match self.file_chains.get(i).and_then(|c| c.first()) {
                Some(&t) if !gone.contains(&t) => gone.push(t),
                Some(_) => {}
                None => self.file_groups[i] = 0,
            }
        }
        if gone.is_empty() {
            return;
        }
        let mut next = self.file_groups.iter().chain(self.box_groups.iter()).copied().max().unwrap_or(0) + 1;
        let mut ids: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut id_of = |p: u32| *ids.entry(p).or_insert_with(|| {
            next += 1;
            next - 1
        });
        for i in 0..self.file_chains.len().min(self.file_groups.len()) {
            if self.file_chains[i].first().is_some_and(|t| gone.contains(t)) {
                self.file_chains[i].remove(0);
                self.file_groups[i] = self.file_chains[i].first().map_or(0, |&p| id_of(p));
            }
        }
        if let Some(sc) = self.scene_data.as_mut() {
            let first = sc.wire_only.len().saturating_sub(sc.group_boxes);
            for k in (0..self.box_chains.len().min(self.box_groups.len())).rev() {
                if !self.box_chains[k].first().is_some_and(|t| gone.contains(t)) {
                    continue;
                }
                self.box_chains[k].remove(0);
                match self.box_chains[k].first() {
                    Some(&p) => self.box_groups[k] = id_of(p),
                    None => {
                        if first + k < sc.wire_only.len() {
                            sc.wire_only.remove(first + k);
                            sc.group_boxes -= 1;
                            if k < sc.group_ticks.len() {
                                sc.group_ticks.remove(k);
                            }
                        }
                        self.box_groups.remove(k);
                        self.box_chains.remove(k);
                    }
                }
            }
        }
        self.ungrouped.extend(gone);
    }

    /// Call before any edit: remembers the scene so Edit ▸ Undo can bring it back.
    fn checkpoint(&mut self) {
        UNCHANGED.store(false, std::sync::atomic::Ordering::Relaxed);
        JUST_OPENED.store(false, std::sync::atomic::Ordering::Relaxed);
        self.motion_cache.borrow_mut().clear();
        // Every object's place before the step is known, so a move at a later time finds a first
        // key to stand beside (real/kk5 s6: the path shows as soon as the sphere is moved).
        self.commit_keys(true);
        self.undo.push(self.snapshot());
        if self.undo.len() > 32 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn restore(&mut self, s: Snapshot) {
        self.scene_data = s.scene;
        self.light_pos = s.light_pos;
        self.light_file = s.light_file;
        // A selected light that the step takes away is no longer selected.
        let n = self.scene_data.as_ref().map_or(0, |s| s.lights.len());
        self.sel_light = self.sel_light.filter(|&k| k < n);
        self.more_lights.retain(|&k| k < n);
        self.info_base = s.info_base;
        self.selected = s.selected;
        self.links = s.links;
        self.deleted = s.deleted;
        self.mat_edited = s.mat_edited;
        self.terrain_edited = s.terrain_edited;
        self.keys = s.keys;
        self.also = s.also;
        self.groups = s.groups;
        self.file_groups = s.file_groups;
        self.box_groups = s.box_groups;
        self.file_chains = s.file_chains;
        self.box_chains = s.box_chains;
        self.ungrouped = s.ungrouped;
        self.merged = s.merged;
        if let Some((p, m, k, b)) = s.paths {
            self.path_lines = p;
            self.merged_paths = m;
            self.sel_path = k;
            self.path_base = b;
        }
        self.rendered = false;
        self.refresh();
    }

    fn undo(&mut self) {
        // The original has one level of undo and Ctrl+Z again takes the undo back: after a
        // new ellipsoid and a new cube, four Ctrl+Z show the cube gone, back, gone, back, and
        // the ellipsoid stays throughout (real/names2 s3..s6; real/names1 s5, s6). Ours went
        // back up to 32 steps. The modern interface keeps the 32 steps and its Redo.
        // REBORN_UNDO_MULTI: 32 steps in the classic interface too, as before.
        if !self.redo.is_empty() && !modern() && !reborn_core::envflag::flag("REBORN_UNDO_MULTI") {
            return self.redo();
        }
        if let Some(s) = self.undo.pop() {
            self.redo.push(self.snapshot());
            let count = |a: &App| a.scene_data.as_ref().map_or(0, |s| s.objects.len());
            let (before, sel, also) = (count(self), self.selected, self.also.clone());
            self.restore(s);
            // Taking back a new object leaves nothing selected, not what was selected before
            // it was made: with a new ellipsoid and then a new cube, Ctrl+Z shows the ellipsoid
            // unselected and "3 objects" (real/names2 s3). The selection is carried over the
            // undo and loses the objects that are gone. REBORN_UNDO_KEEPSEL: the selection of
            // before the step, as before.
            let after = count(self);
            if after < before && !reborn_core::envflag::flag("REBORN_UNDO_KEEPSEL") {
                self.also = also.into_iter().filter(|&i| i < after).collect();
                self.selected = sel.filter(|&i| i < after);
                self.refresh();
            }
        } else if !reborn_core::envflag::flag("REBORN_UNDO_NOINFO") {
            // With nothing to undo the status text still comes back: real duck's skull after
            // the role keys (no undo steps, text empty), Ctrl+Z shows "Mesh 2 / 1243 polygons"
            // again and changes nothing else (real/pk8 s7). REBORN_UNDO_NOINFO: nothing.
            self.refresh();
        }
    }

    fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(self.snapshot());
            self.restore(s);
        }
    }

    /// Move to animation time `t`: re-evaluate the file's tracks there and take the animated
    /// placements, camera, sun and lights. Objects created here and material edits stay as they are.
    fn set_time(&mut self, t: f64) {
        let dur = self.anim[0].max(0.0) as f64;
        let t = if dur > 0.0 { t.clamp(0.0, dur) } else { t.max(0.0) };
        let from = self.time;
        self.commit_keys(true);
        let was_timed = self.timed;
        self.time = t;
        if self.source.is_none() {
            self.pose_keyed(t);
            self.apply_links();
            self.rendered = false;
            self.refresh();
            return;
        }
        let Some((bytes, infos)) = &self.source else { return };
        let Ok(imp) = reborn_core::br3::import_at(bytes.clone(), Some(t)) else { return };
        // What was changed here and has no key of ours stays changed at the new time: the change
        // since the file's pose at the old time is made to its pose at the new one, so an object
        // the file does not animate stays where it was put. They went back to the file's places,
        // and lights made here went. REBORN_TIME_RESET: as before.
        let keep = !reborn_core::envflag::flag("REBORN_TIME_RESET");
        let old = self.file_pose.take().filter(|p| p.0 == from).or_else(|| {
            let o = keep.then(|| if was_timed { reborn_core::br3::import_at(bytes.clone(), Some(from)).ok() } else { reborn_core::br3::import(bytes.clone()).ok() }).flatten()?;
            Some(file_pose_of(from, &o))
        });
        let animated: Vec<Option<Vec<f64>>> = infos
            .iter()
            .map(|s| s.as_ref().filter(|s| s.position.is_none() || s.orient.is_none() || s.scale.is_none()).and_then(|s| imp.key_times.get(&s.block)).filter(|v| v.len() > 1).cloned())
            .collect();
        let loaded: Vec<Option<(Mat3, Vec3)>> = infos.iter().map(|s| s.as_ref().and_then(|s| s.loaded)).collect();
        self.timed = true;
        self.file_pose = keep.then(|| file_pose_of(t, &imp));
        if let Some(sc) = &mut self.scene_data {
            for (i, o) in sc.objects.iter_mut().enumerate() {
                if self.keys.contains_key(&i) {
                    continue;
                }
                if let Some(Some(k)) = self.links.get(i) {
                    if let Some(src) = imp.scene.objects.get(*k) {
                        let near = |x: &Xform, m: Mat3, p: Vec3| {
                            let s = m.to_cols_array().iter().fold(1e-6f32, |a, v| a.max(v.abs()));
                            x.to_local.abs_diff_eq(m, 1e-4 * s) && (x.origin - p).length() <= 1e-4 * (1.0 + p.length())
                        };
                        let was = old.as_ref().and_then(|p| p.1.get(*k).copied().flatten());
                        o.xform = match (o.xform, was, src.xform) {
                            (Some(x), Some(w), Some(n)) => {
                                // An object the file animates keeps the change at the key it was made at
                                // and is on its own way again at the next: real duck's skull moved at
                                // time 0 stands where the file has it at 20 s and moved again back at
                                // 0 (real/lm6 s6, s7). In between ours fades the change evenly (the
                                // original's own curve there is not captured).
                                let keys = animated.get(*k).and_then(|a| a.as_ref());
                                let part = |at: f64, now: f64| match keys {
                                    None => 1.0,
                                    Some(_) if (at - now).abs() < 1e-6 => 1.0,
                                    Some(v) if now > at => v.iter().filter(|q| **q > at + 1e-6).fold(None, |a: Option<f64>, q| Some(a.map_or(*q, |a| a.min(*q)))).map_or(1.0, |q| ((q - now) / (q - at)).max(0.0) as f32),
                                    Some(v) => v.iter().filter(|q| **q < at - 1e-6).fold(None, |a: Option<f64>, q| Some(a.map_or(*q, |a| a.max(*q)))).map_or(1.0, |q| ((now - q) / (at - q)).max(0.0) as f32),
                                };
                                let with = |p: &Xform, (at, m, v): (f64, Mat3, Vec3), now: f64| {
                                    let f = part(at, now);
                                    let m = Mat3::IDENTITY * (1.0 - f) + m * f;
                                    Xform::from_world(m * p.to_local.inverse(), p.origin + v * f)
                                };
                                let had = self.time_edits.get(&i).copied();
                                let expect = had.and_then(|e| with(&w, e, from)).unwrap_or(w);
                                if !near(&x, expect.to_local, expect.origin) && !loaded.get(*k).copied().flatten().is_some_and(|(m, p)| near(&x, m, p)) {
                                    self.time_edits.insert(i, (from, x.to_local.inverse() * w.to_local, x.origin - w.origin));
                                } else if had.is_some() && near(&x, w.to_local, w.origin) && had.is_some_and(|e| part(e.0, from) == 1.0) {
                                    self.time_edits.remove(&i);
                                }
                                match self.time_edits.get(&i) {
                                    Some(e) => with(&n, *e, t),
                                    None => src.xform,
                                }
                            }
                            _ => src.xform,
                        };
                    }
                }
            }
            if self.doc_camera.is_none() {
                sc.camera = imp.scene.camera.clone();
            }
            let was = old.as_ref().map(|p| p.2);
            if was.is_none_or(|(d, n)| (d - sc.sky.sun_dir).length() < 1e-4 && n == sc.sky.night) {
                sc.sky.sun_dir = imp.scene.sky.sun_dir;
                sc.sky.night = imp.scene.sky.night;
            }
            if keep {
                for (k, l) in sc.lights.iter_mut().enumerate() {
                    let Some(b) = self.light_file.get(k).copied().flatten() else { continue };
                    let Some(src) = imp.light_blocks.iter().position(|&i| i == b).and_then(|j| imp.scene.lights.get(j)) else { continue };
                    let mut n = src.clone();
                    if l.relit {
                        (n.color, n.intensity, n.softness, n.falloff, n.no_shadow, n.gel, n.visible, n.edge, n.off, n.relit) = (l.color, l.intensity, l.softness, l.falloff, l.no_shadow, l.gel.clone(), l.visible, l.edge, l.off, true);
                    }
                    if let Some((a, b)) = l.moved {
                        let c = reborn_core::wire::light_record(&n).1;
                        n.transform(a, a * c + b);
                    }
                    *l = n;
                }
            } else {
                sc.lights = imp.scene.lights.clone();
            }
        }
        self.pose_keyed(t);
        self.apply_links();
        self.rendered = false;
        self.refresh();
    }

    /// Put the objects with keys of their own where they are at `t`.
    fn pose_keyed(&mut self, t: f64) {
        let keyed: Vec<(usize, (Mat3, Vec3))> = self
            .keys
            .keys()
            .filter_map(|&i| {
                let (m, p) = self.keyed_at(i, t)?;
                // Animation tab, Align: face along the direction of travel (+Z forward).
                let la = self.obj_la.get(&i).cloned().unwrap_or_default();
                if la.align == 1 {
                    let dt = 1.0 / self.anim[1].max(1.0) as f64;
                    let (_, p0) = self.keyed_at(i, (t - dt).max(0.0))?;
                    let (_, p1) = self.keyed_at(i, t + dt)?;
                    let f = (p1 - p0).normalize_or_zero();
                    if f != Vec3::ZERO {
                        let d = attrs::decompose(m, p);
                        let right = Vec3::Y.cross(f).normalize_or_zero();
                        let right = if right == Vec3::ZERO { Vec3::X } else { right };
                        let mut r = Mat3::from_cols(right, f.cross(right), f);
                        // Auto bank: lean into turns (heading change per frame).
                        if la.extra[1] {
                            let (_, pa) = self.keyed_at(i, (t - 2.0 * dt).max(0.0))?;
                            let f0 = (p0 - pa).normalize_or_zero();
                            let turn = f0.cross(f).y.clamp(-0.5, 0.5);
                            r = Mat3::from_axis_angle(f, -turn * 3.0) * r;
                        }
                        return Some((i, (r * Mat3::from_diagonal(Vec3::new(d[6], d[7], d[8])), p)));
                    }
                }
                Some((i, (m, p)))
            })
            .collect();
        if let Some(sc) = &mut self.scene_data {
            for (i, (m, p)) in keyed {
                if let Some(o) = sc.objects.get_mut(i) {
                    // One that never moves keeps its place to the bit.
                    if o.xform.is_some_and(|x| (x.origin - p).length() <= 1e-5 * (1.0 + p.length()) && x.to_local.inverse().abs_diff_eq(m, 1e-5 * m.to_cols_array().iter().fold(1e-6f32, |a, v| a.max(v.abs())))) {
                        continue;
                    }
                    o.xform = Xform::from_world(m, p);
                }
            }
        }
    }

    /// Where exports go: next to the scene file (or the current folder for new scenes).
    fn export_base(&self) -> std::path::PathBuf {
        match &self.scene {
            Some(p) => {
                let p = std::path::Path::new(p);
                p.with_file_name(p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "untitled".into()))
            }
            None => std::path::PathBuf::from("untitled"),
        }
    }

    /// File ▸ Export Image / Render to Disk: a full-quality render of the camera view.
    fn export_image(&mut self, w: usize, h: usize) -> Option<std::path::PathBuf> {
        let scene = self.visible_scene()?;
        let rgb = scene.render(&RenderSettings { width: w, height: h, aa: 2, max_depth: reborn_core::render::bryce_max_depth() });
        let out = std::path::PathBuf::from(format!("{}.png", self.export_base().display()));
        match write_png(&out, w, h, &rgb) {
            Ok(()) => {
                eprintln!("bryce-reborn: wrote {}", out.display());
                Some(out)
            }
            Err(e) => {
                eprintln!("bryce-reborn: export failed: {e}");
                None
            }
        }
    }

    /// File ▸ Render Animation: every frame of the animation as numbered PNGs.
    fn render_animation(&mut self, w: usize, h: usize) -> usize {
        let fps = self.anim[1].max(1.0) as f64;
        let frames = (self.anim[0].max(0.0) as f64 * fps).round() as usize + 1;
        let keep = self.time;
        let dir = std::path::PathBuf::from(format!("{} frames", self.export_base().display()));
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("bryce-reborn: {e}");
            return 0;
        }
        let mut n = 0;
        for f in 0..frames {
            self.set_time(f as f64 / fps);
            let Some(scene) = self.visible_scene() else { break };
            let rgb = scene.render(&RenderSettings { width: w, height: h, aa: 1, max_depth: 4 });
            if write_png(&dir.join(format!("frame{f:04}.png")), w, h, &rgb).is_ok() {
                n += 1;
            }
        }
        self.set_time(keep);
        eprintln!("bryce-reborn: wrote {n} frames to {}", dir.display());
        n
    }

    /// Time palette buttons.
    fn time_button(&mut self, name: &str) -> bool {
        let frame = 1.0 / self.anim[1].max(1.0) as f64;
        match name {
            "start" => self.set_time(0.0),
            "end" => self.set_time(self.anim[0] as f64),
            // "Next Keyframe" (its help label): from key to key of the selection. Real duck with
            // Mesh 2 selected goes 0, 7.85, 20.05 and stays (real/kk4 s2..s4), a new sphere, with
            // no further key, to the end (real/kk5). With nothing selected the original stops with a
            // program error (real/kk6); ours does nothing. REBORN_VCR_FRAMES: a frame at a time, as before.
            "prev" | "next" if !reborn_core::envflag::flag("REBORN_VCR_FRAMES") => {
                if !self.sel_all().is_empty() {
                    self.commit_keys(true);
                    let (v, now) = (self.sel_key_times(), self.time);
                    let to = if name == "next" { v.into_iter().find(|&t| t > now + 1e-6).unwrap_or(self.anim[0] as f64) } else { v.into_iter().rev().find(|&t| t < now - 1e-6).unwrap_or(0.0) };
                    self.set_time(to);
                }
            }
            "prev" => self.set_time(self.time - frame),
            "next" => self.set_time(self.time + frame),
            "play" => {
                self.playing = match self.playing {
                    Some(_) => None,
                    None => Some((std::time::Instant::now(), if self.time >= self.anim[0] as f64 { 0.0 } else { self.time })),
                };
            }
            _ => return false,
        }
        true
    }

    /// World bounding box of an object (unit shapes span [-0.5, 0.5]; planes are flat).
    fn world_box(o: &reborn_core::scene::Object) -> (reborn_core::glam::Vec3, reborn_core::glam::Vec3) {
        use reborn_core::glam::Vec3;
        use reborn_core::scene::Shape;
        let (lo, hi) = match &o.shape {
            Shape::Mesh(m) => m.bounds(),
            Shape::Torus { ring, tube } => (Vec3::new(-ring - tube, -tube, -ring - tube), Vec3::new(ring + tube, *tube, ring + tube)),
            Shape::Plane { y } => (Vec3::new(-0.5, *y, -0.5), Vec3::new(0.5, *y, 0.5)),
            _ => (Vec3::splat(-0.5), Vec3::splat(0.5)),
        };
        let (m, t) = o.xform.map_or((reborn_core::glam::Mat3::IDENTITY, Vec3::ZERO), |x| (x.to_local.inverse(), x.origin));
        let (mut a, mut b) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for k in 0..8 {
            let c = Vec3::new(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z });
            let w = m * c + t;
            a = a.min(w);
            b = b.max(w);
        }
        (a, b)
    }

    fn move_by(&mut self, i: usize, d: reborn_core::glam::Vec3) {
        if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) {
            if let Some(x) = &mut o.xform {
                x.origin += d;
            }
        }
    }

    /// The selected lights an edit moves (REBORN_LIGHT_NOEDIT: none, as before).
    fn lights_edited(&self) -> Vec<usize> {
        let n = self.scene_data.as_ref().map_or(0, |s| s.lights.len());
        if reborn_core::envflag::flag("REBORN_LIGHT_NOEDIT") { Vec::new() } else { self.lights_selected().into_iter().filter(|&k| k < n).collect() }
    }

    /// Add copies of lights to the scene, numbered like new ones: real duck's Radial Light 1
    /// duplicated, then copied and pasted, saves "Radial Light 2" and "Radial Light 3", each in the
    /// place of the one it was made from (real/lm5). Returns their indices.
    fn add_light_copies(&mut self, src: &[reborn_core::scene::Light]) -> Vec<usize> {
        let Some(sc) = &mut self.scene_data else { return Vec::new() };
        let mut new = Vec::new();
        for l in src {
            let mut l = l.clone();
            let label = match l.kind {
                reborn_core::scene::LightKind::Radial => "Radial Light",
                reborn_core::scene::LightKind::Spot => "Spotlight",
                reborn_core::scene::LightKind::SquareSpot => "Square Spotlight",
                reborn_core::scene::LightKind::Parallel => "Parallel Light",
            };
            l.name = format!("{label} {}", sc.lights.iter().filter(|l| l.name.starts_with(label)).count() + 1);
            (l.moved, l.relit) = (None, true);
            let k = sc.lights.len();
            self.light_pos.resize(k, None);
            self.light_pos.push(Some(sc.objects.len()));
            self.light_file.resize(k, None);
            self.light_file.push(None);
            sc.light_made.push((k, sc.objects.len()));
            sc.lights.push(l);
            new.push(k);
        }
        new
    }

    /// Select the copies just made.
    fn select_copies(&mut self, objs: Vec<usize>, lights: Vec<usize>) {
        self.sel_light = None;
        self.selected = objs.first().copied();
        self.also = objs.into_iter().skip(1).collect();
        self.more_lights = lights;
        if self.selected.is_none() && self.more_lights.len() == 1 {
            self.sel_light = self.more_lights.pop();
        }
    }

    /// Change light `k`: `d` about its centre, which goes to `to`; its lit volume (an object of
    /// the scene) goes with it unless it is selected and moved itself.
    fn edit_light(&mut self, k: usize, d: Mat3, to: Vec3) {
        let sel = self.sel_all();
        let Some(sc) = &mut self.scene_data else { return };
        let Some(l) = sc.lights.get_mut(k) else { return };
        let c = reborn_core::wire::light_record(l).1;
        l.transform(d, to);
        for v in sc.light_slots.iter().filter(|&&(l, v)| l == k && sc.light_volumes.contains(&v) && !sel.contains(&v)).map(|&(_, v)| v).collect::<Vec<_>>() {
            if let Some(x) = sc.objects.get(v).and_then(|o| o.xform) {
                if let Some(n) = Xform::from_world(d * x.to_local.inverse(), to + d * (x.origin - c)) {
                    sc.objects[v].xform = Some(n);
                }
            }
        }
    }

    fn move_light(&mut self, k: usize, v: Vec3) {
        if let Some(c) = self.light_centre(k) {
            self.edit_light(k, Mat3::IDENTITY, c + v);
        }
    }

    fn light_centre(&self, k: usize) -> Option<Vec3> {
        self.scene_data.as_ref()?.lights.get(k).map(|l| reborn_core::wire::light_record(l).1)
    }

    /// The world box round a light, as its selection box shows it.
    fn light_world_box(l: &reborn_core::scene::Light) -> (Vec3, Vec3) {
        reborn_core::wire::light_box(l).iter().fold((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)), |(a, b), p| (a.min(*p), b.max(*p)))
    }

    /// Edit palette ▸ Align: line up the selection's boxes on one axis (min, centre or max)
    /// against the box around the whole selection.
    fn align(&mut self, axis: usize, how: usize) {
        let sel = self.sel_all();
        let lit = self.lights_edited();
        let Some(sc) = &self.scene_data else { return };
        if sel.len() + lit.len() < 2 {
            return;
        }
        let boxes: Vec<_> = sel.iter().map(|&i| Self::world_box(&sc.objects[i])).chain(lit.iter().map(|&k| Self::light_world_box(&sc.lights[k]))).collect();
        let lo = boxes.iter().map(|b| b.0[axis]).fold(f32::INFINITY, f32::min);
        let hi = boxes.iter().map(|b| b.1[axis]).fold(f32::NEG_INFINITY, f32::max);
        self.checkpoint();
        for (n, (a, b)) in boxes.into_iter().enumerate() {
            let d = match how {
                0 => lo - a[axis],
                1 => (lo + hi) * 0.5 - (a[axis] + b[axis]) * 0.5,
                _ => hi - b[axis],
            };
            let mut v = reborn_core::glam::Vec3::ZERO;
            v[axis] = d;
            match sel.get(n) {
                Some(&i) => self.move_by(i, v),
                None => self.move_light(lit[n - sel.len()], v),
            }
        }
        self.rendered = false;
        self.refresh();
    }

    /// Land: drop each selected object onto whatever is below it (the ground plane if nothing).
    fn land(&mut self) {
        use reborn_core::glam::Vec3;
        let sel = self.sel_all();
        let lit = self.lights_edited();
        if sel.is_empty() && lit.is_empty() {
            return;
        }
        self.checkpoint();
        for k in lit {
            let Some(sc) = &self.scene_data else { return };
            let (a, b) = Self::light_world_box(&sc.lights[k]);
            let c = (a + b) * 0.5;
            let floor = sc.intersect(&reborn_core::scene::Ray { o: Vec3::new(c.x, a.y + 1e-3, c.z), d: Vec3::NEG_Y }).map_or(0.0, |h| a.y - h.t);
            self.move_light(k, Vec3::new(0.0, floor - a.y, 0.0));
        }
        for i in sel {
            let Some(sc) = &self.scene_data else { return };
            let (a, b) = Self::world_box(&sc.objects[i]);
            let c = (a + b) * 0.5;
            // Cast down from the bottom centre against everything else.
            let mut others = sc.clone();
            others.objects.remove(i);
            let ray = reborn_core::scene::Ray { o: Vec3::new(c.x, a.y + 1e-3, c.z), d: Vec3::NEG_Y };
            let floor = others.intersect(&ray).map_or(0.0, |h| a.y - h.t);
            self.move_by(i, Vec3::new(0.0, floor - a.y, 0.0));
        }
        self.rendered = false;
        self.refresh();
    }

    /// Edit palette ▸ Randomize: jitter position, rotation and size of the selection.
    fn randomize(&mut self, amount: f32) {
        use reborn_core::glam::{Mat3, Vec3};
        let sel = self.sel_all();
        if sel.is_empty() {
            return;
        }
        self.checkpoint();
        let mut rng = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
        let mut r = move || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng >> 11) as f32 / (1u64 << 53) as f32 * 2.0 - 1.0
        };
        let Some(sc) = &mut self.scene_data else { return };
        for i in sel {
            let o = &mut sc.objects[i];
            let Some(x) = o.xform else { continue };
            let (m, t) = (x.to_local.inverse(), x.origin);
            let size = m.x_axis.length().max(m.y_axis.length()).max(m.z_axis.length());
            let rot = Mat3::from_rotation_y(r() * amount * 3.0) * Mat3::from_rotation_x(r() * amount) * Mat3::from_rotation_z(r() * amount);
            let k = 1.0 + r() * amount * 0.5;
            let t2 = t + Vec3::new(r(), 0.0, r()) * size * amount;
            if let Some(x2) = reborn_core::scene::Xform::from_world(rot * m * k.max(0.1), t2) {
                o.xform = Some(x2);
            }
        }
        self.rendered = false;
        self.refresh();
    }

    /// Edit palette ▸ Convert object: swap the selection's shape, keeping placement and material.
    fn convert(&mut self, name: &str) {
        use reborn_core::glam::Vec3;
        use reborn_core::scene::Shape;
        let shape = match name {
            "convert to sphere" => Shape::Sphere { center: Vec3::ZERO, radius: 0.5 },
            "convert to cube" => Shape::Cube { min: Vec3::splat(-0.5), max: Vec3::splat(0.5) },
            "convert to cylinder" => Shape::Cylinder,
            "convert to cone" => Shape::Cone,
            "convert to torus" => Shape::Torus { ring: 0.36, tube: 0.14 },
            "convert to plane" => Shape::Plane { y: 0.0 },
            _ => return,
        };
        let sel = self.sel_all();
        if sel.is_empty() {
            return;
        }
        self.checkpoint();
        if let Some(sc) = &mut self.scene_data {
            for i in sel {
                sc.objects[i].shape = shape.clone();
            }
        }
        self.rendered = false;
        self.refresh();
    }

    fn wire_style(&self) -> reborn_core::wire::WireStyle {
        let flagged = |k: usize| self.obj_flags.iter().filter(|(_, f)| f[k]).map(|(i, _)| *i).collect::<Vec<_>>();
        // Bryce's wireframe look (anti-aliased half-opacity strokes over the workspace paper);
        // REBORN_WIRE_SOLID: the old solid lines on flat grey.
        let paper = !reborn_core::envflag::flag("REBORN_WIRE_SOLID");
        // Objects merged from a file keep the file resolution, 32 steps (real/olib2: Boolean
        // Lesson #3's sphere; mean screen difference 0.76 at 16 steps, 0.63 at 32).
        // REBORN_WIRE_MERGEHALF: 16 like objects made in the session.
        let merged_full = !reborn_core::envflag::flag("REBORN_WIRE_MERGEHALF");
        let mut st = reborn_core::wire::WireStyle { depth_cue: self.depth_cue, locked: flagged(1), hidden: flagged(0), origins: flagged(3), paper, sel_light: self.sel_light.filter(|_| self.selected.is_none()), more_lights: self.more_lights.clone(), half_res: self.wire_half(merged_full), hide_underground: self.ws.options_on.contains("hide underground shadows"), ..Default::default() };
        if let Some(shown) = &self.solo {
            let n = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
            st.hidden.extend((0..n).filter(|i| !shown.contains(i)));
        }
        st.rest = self.rest_boxes();
        st.dragging = matches!(self.obj_drag, Some((_, true)));
        if let Some((_, hover, true, (cx, cy))) = self.link_drag {
            let (dx, dy, _, _) = doc_rect();
            st.link = Some((hover, ((cx - dx) as f32, (cy - dy) as f32)));
        }
        // Near clip 0.5 units in front of the eye: Bryce's line list (0x5d33c0) cuts each segment, once
        // in camera space (the view's matrix +0x148, rows of unit length: gdb on real oldcanyon), where
        // its depth crosses 0.5 (0x62c6b8), before the perspective divide. The near terrains real
        // oldcanyon leaves out are under the ground (see `WireStyle::hide_underground`), not near.
        // Blurred difference, the old quarter-distance plane -> this (with the ground cut): oldcanyon
        // 0.964 -> 0.845, thelight 8.052 -> 3.132, arrangingobjectscompleted 2.317 -> 2.351.
        // REBORN_WIRE_NEARREL=<fraction of the camera's distance from the origin> (0.25 was the old
        // fitted rule), REBORN_WIRE_NEAR=<units> for another fixed distance.
        st.near_rel = std::env::var("REBORN_WIRE_NEARREL").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        st.near = std::env::var("REBORN_WIRE_NEAR").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5);
        // Ground shadows (see reborn-core::wire). REBORN_WIRE_SHADOW=<alpha>[,<ground y>]; alpha 0 hides them.
        let sh: Vec<f32> = std::env::var("REBORN_WIRE_SHADOW").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
        st.shadow_alpha = sh.first().copied().unwrap_or(0.1);
        st.shadow_y = sh.get(1).copied().unwrap_or(0.0);
        // Director's View shows the camera (real/dir1), also when its record carries the "not
        // drawn" bits (real/views s7, duck: the camera's dotted view pyramid crosses the
        // document). REBORN_VIEW_OLDCYCLE: a hidden camera stays hidden here.
        if self.director && (!self.camera_hidden || !reborn_core::envflag::flag("REBORN_VIEW_OLDCYCLE")) && self.view == 0 {
            st.camera_obj = self.other_cam.clone();
        }
        // The orthographic views show the camera as well (real/views: the blue camera and its dotted
        // view pyramid in all six, though duck's camera record carries the "not drawn" bits
        // that hide it in its own view). REBORN_VIEW_OLDCYCLE: not drawn, as before.
        if self.view != 0 && !reborn_core::envflag::flag("REBORN_VIEW_OLDCYCLE") {
            st.camera_obj = if self.director { self.other_cam.clone() } else { self.doc_camera.clone() };
        }
        // The camera view draws its own camera too, unless the camera is hidden (see
        // `Import::camera_hidden`): its frame lies on the view's edges, so only its ground shadow
        // shows (real oldcanyon's dotted line across the bottom, real/camoc).  REBORN_WIRE_NOSELFCAM:
        // none.
        if !self.director && !self.camera_hidden && self.view == 0 && !reborn_core::envflag::flag("REBORN_WIRE_NOSELFCAM") {
            st.camera_obj = self.scene_data.as_ref().map(|s| s.camera.clone());
        }
        // Motion paths (C3dPath objects) are drawn as ribbons like any object (real statue's
        // camera path, real/ltstat). REBORN_WIRE_NOPATHS: none.
        if !reborn_core::envflag::flag("REBORN_WIRE_NOPATHS") {
            st.paths = self.path_lines.clone();
            st.sel_path = self.sel_path;
        }
        // A selected object animated in the file shows its motion path, unless its Animation tab
        // hides paths (real/sel_animatetutorcompleted). REBORN_NOMOTIONPATH: none.
        if !reborn_core::envflag::flag("REBORN_NOMOTIONPATH") {
            for i in self.sel_all() {
                if self.obj_la.get(&i).is_some_and(|la| la.traj == 0) || self.paths.contains_key(&i) {
                    continue;
                }
                if let Some(m) = self.motion_path(i) {
                    st.motion.push(self.motion_moved(i, m));
                    st.motion_of.push(i);
                }
            }
        }
        st
    }

    /// `motion_path` with the key the object was moved at moved along: real duck's skull moved half
    /// a unit up at time 0 brings its key's blue square up into view, and the square stays there on
    /// the last frame (real/lm6 s5, s6). The curve beside it fades as `set_time` does.
    /// REBORN_MOTION_FILEKEYS: the file's keys, as before.
    fn motion_moved(&self, i: usize, (mut curve, mut keys): (Vec<Vec3>, Vec<Vec3>)) -> (Vec<Vec3>, Vec<Vec3>) {
        let moved = (|| {
            if reborn_core::envflag::flag("REBORN_MOTION_FILEKEYS") || self.keys.contains_key(&i) {
                return None;
            }
            let k = self.links.get(i).copied().flatten()?;
            let info = self.source.as_ref()?.1.get(k)?.as_ref()?;
            let times = self.key_times.get(&info.block)?.clone();
            if times.len() != keys.len() {
                return None;
            }
            let at = |t: f64| times.iter().position(|q| (q - t).abs() < 1e-6);
            let here = at(self.time).and_then(|n| {
                let x = self.scene_data.as_ref()?.objects.get(i)?.xform?;
                let still = info.loaded.is_some_and(|(_, p)| (p - x.origin).length() <= 1e-4 * (1.0 + p.length()));
                let v = x.origin - keys[n];
                (!still && v.length() > 1e-4 * (1.0 + x.origin.length())).then_some((n, v))
            });
            let (n, v) = here.or_else(|| self.time_edits.get(&i).and_then(|e| Some((at(e.0)?, e.2))))?;
            Some((times, n, v))
        })();
        let Some((times, n, v)) = moved else { return (curve, keys) };
        keys[n] += v;
        let ts = motion_times(&times);
        if ts.len() == curve.len() {
            let (t0, prev, next) = (times[n], n.checked_sub(1).map(|j| times[j]), times.get(n + 1).copied());
            for (p, t) in curve.iter_mut().zip(&ts) {
                let f = match if *t > t0 { next } else { prev } {
                    _ if *t == t0 => 1.0,
                    Some(q) => (1.0 - (t - t0) / (q - t0)).max(0.0),
                    None => 1.0,
                };
                *p += v * f as f32;
            }
        }
        (curve, keys)
    }

    /// The motion path of a file object with keyed positions: its position sampled from the first
    /// to the last key (64 steps plus the keys themselves; one file import each, about 4 ms) and
    /// the positions at the keys. None when the object does not move.
    fn motion_path(&self, i: usize) -> Option<(Vec<Vec3>, Vec<Vec3>)> {
        if let Some(c) = self.motion_cache.borrow().get(&i) {
            return c.clone();
        }
        let r = (|| {
            if let Some(ks) = self.keys.get(&i) {
                let times = ks.track_times()[0].clone();
                times.last().filter(|t| **t > 0.0)?;
                let g = self.group_of(i);
                let at = |t: f64| ks.at(t, g).1;
                let ts = motion_times(&times);
                let curve: Vec<Vec3> = ts.into_iter().map(at).collect();
                let still = curve.iter().all(|p| (*p - curve[0]).length() <= 1e-4);
                return Some((if still { Vec::new() } else { curve }, times.into_iter().map(at).collect()));
            }
            let k = self.links.get(i).copied().flatten()?;
            let (bytes, srcs) = self.source.as_ref()?;
            let block = srcs.get(k)?.as_ref()?.block;
            let times = self.key_times.get(&block)?;
            let last = times.iter().copied().fold(0.0f64, f64::max);
            if times.len() < 2 || last <= 0.0 {
                return None;
            }
            let at = |t: f64| reborn_core::br3::import_at(bytes.clone(), Some(t)).ok().and_then(|imp| imp.scene.objects.get(k).and_then(|o| o.xform).map(|x| x.origin));
            let ts = motion_times(&times);
            let curve: Vec<Vec3> = ts.iter().filter_map(|&t| at(t)).collect();
            let keys: Vec<Vec3> = times.iter().filter_map(|&t| at(t)).collect();
            let spread = curve.iter().map(|p| (*p - curve[0]).length()).fold(0.0f32, f32::max);
            // A linked object that only rides its parent has no path of its own: real duck's
            // Sphere 1 (linked to Mesh 1, position keys at 0 and 10.08 s with the same place
            // on the mesh) selected shows no curve and no key squares (real/tab s1), where
            // ours drew the world curve its parent carries it along. Its place is taken in the
            // parent's frame, as far as it moves there. REBORN_MOTION_WORLD: the world curve.
            if let Some(Some(pk)) = self.link_parent.get(k).copied() {
                if !reborn_core::envflag::flag("REBORN_MOTION_WORLD") {
                    let rel = |t: f64| reborn_core::br3::import_at(bytes.clone(), Some(t)).ok().and_then(|imp| {
                        let c = imp.scene.objects.get(k)?.xform?.origin;
                        let px = imp.scene.objects.get(pk)?.xform?;
                        Some(px.to_local * (c - px.origin))
                    });
                    let r: Vec<Vec3> = times.iter().filter_map(|&t| rel(t)).collect();
                    let own = r.iter().map(|p| (*p - r[0]).length()).fold(0.0f32, f32::max);
                    if reborn_core::envflag::flag("REBORN_MOTIONDEBUG") {
                        eprintln!("motion obj {i} parent {pk} own spread {own} world {spread}");
                    }
                    if r.len() == times.len() && own <= 1e-3 {
                        return None;
                    }
                }
            }
            // Keys that do not move still show: real kairock's cube (position keys at 0 and
            // 6.66 s in one place) selected has a pure blue 3 x 3 square on its centre, drawn
            // by the key-node handle class (vtable 0x62cfc8, draw 0x602290: 0xff, blue)
            // (real/kair s0; deselected, real/kair1, none). REBORN_MOTION_NOSTILL: none.
            if spread <= 1e-4 {
                return (!reborn_core::envflag::flag("REBORN_MOTION_NOSTILL")).then(|| (Vec::new(), keys));
            }
            Some((curve, keys))
        })();
        self.motion_cache.borrow_mut().insert(i, r.clone());
        r
    }

    /// Motion paths to draw, by each object's Animation tab: hidden, shown when selected (the
    /// default) or always; handles mark every point, tangents add direction ticks, a ribbon
    /// doubles the line.
    fn path_lines(&self) -> Vec<Vec<Vec3>> {
        let sel = self.sel_all();
        let mut out = Vec::new();
        for (i, p) in &self.paths {
            let la = self.obj_la.get(i).cloned().unwrap_or_default();
            let show = match la.traj {
                0 => false,
                1 => sel.contains(i) || !self.obj_la.contains_key(i),
                _ => true,
            };
            if !show || p.len() < 2 {
                continue;
            }
            out.push(p.clone());
            if la.show[2] {
                out.push(p.iter().map(|q| *q + Vec3::Y * 0.15).collect());
            }
            if la.show[1] {
                for w in p.windows(2) {
                    let d = (w[1] - w[0]).normalize_or_zero() * 0.4;
                    out.push(vec![w[0] - d, w[0] + d]);
                }
            }
            if la.show[0] {
                for q in p {
                    out.push(vec![*q - Vec3::Z * 0.12, *q + Vec3::Z * 0.12]);
                }
            }
        }
        out
    }

    /// The scene as rendered: hidden objects left out.
    fn visible_scene(&self) -> Option<std::borrow::Cow<'_, reborn_core::scene::Scene>> {
        // Every caller renders: a document opened on its last frame renders at its saved time
        // (Scene::for_render).
        let base = self.scene_data.as_ref()?.for_render();
        // A render from an orthographic view has no haze, like its preview (update_doc): real
        // duck rendered from the front view (real/orender) shows the skull at full contrast on
        // the flat deep blue, where ours had it washed out. REBORN_ORTHO_HAZE: haze kept.
        let clear = self.view >= 1 && !reborn_core::envflag::flag("REBORN_ORTHO_HAZE");
        // Paths render as their ribbons (`wire::path_render_objects`).
        let ribbons = reborn_core::wire::path_render_objects(&self.path_lines);
        if !self.obj_flags.values().any(|f| f[0]) && !clear && self.solo.is_none() && ribbons.is_empty() {
            return Some(base);
        }
        let mut c = base.into_owned();
        if clear {
            c.sky.haze_density = 0.0;
            if let Some(d) = &mut c.sky.bryce {
                d.haze_amount = 0.0;
            }
        }
        c.objects = c
            .objects
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !self.obj_flags.get(i).is_some_and(|f| f[0]) && self.solo.as_ref().is_none_or(|shown| shown.contains(i)))
            .map(|(_, o)| o)
            .collect();
        if self.solo.is_none() {
            c.objects.extend(ribbons);
        }
        Some(std::borrow::Cow::Owned(c))
    }

    /// Objects ▸ Attributes…: numeric placement of the selected object.
    fn open_attrs(&mut self) {
        let (Some(sc), Some(i)) = (&self.scene_data, self.selected) else { return };
        let Some(o) = sc.objects.get(i) else { return };
        let (m, t) = o.xform.map_or((reborn_core::glam::Mat3::IDENTITY, reborn_core::glam::Vec3::ZERO), |x| (x.to_local.inverse(), x.origin));
        use reborn_core::scene::Role;
        let role = match o.csg.map(|(_, r)| r) {
            Some(Role::Positive) => 1,
            Some(Role::Negative) => 2,
            Some(Role::Intersect) => 3,
            None => 0,
        };
        let mut flags = self.obj_flags.get(&i).copied().unwrap_or_default();
        flags[2] = self.as_box.contains(&i);
        let la = self.obj_la.get(&i).cloned().unwrap_or_default();
        if let Ok(mut g) = ATTR_AT.lock() {
            *g = None;
        }
        self.attrs = attrs::Attrs::open(&self.bryce, &o.name, m, t, role, flags, la);
    }

    fn close_attrs(&mut self, apply: bool) {
        let Some(a) = self.attrs.take() else { return };
        if !apply {
            return;
        }
        self.checkpoint();
        if let (Some(sc), Some(i)) = (&mut self.scene_data, self.selected) {
            if let Some(o) = sc.objects.get_mut(i) {
                let (m, t) = a.placement();
                if let Some(x) = reborn_core::scene::Xform::from_world(m, t) {
                    o.xform = Some(x);
                }
                o.name = a.name.clone();
                use reborn_core::scene::Role;
                let ag = *self.groups.get(i).unwrap_or(&0);
                let g = if ag != 0 { 1_000_000 + ag } else { o.csg.map_or(0, |(g, _)| g) };
                o.csg = [None, Some(Role::Positive), Some(Role::Negative), Some(Role::Intersect)][a.role].map(|r| (g, r));
            }
        }
        // Transfer: the same boolean role for every member of the object's group.
        if let (true, Some(i)) = (a.transfer, self.selected) {
            let g = self.groups.get(i).copied().unwrap_or(0);
            let role = self.scene_data.as_ref().and_then(|s| s.objects.get(i)).and_then(|o| o.csg);
            if g != 0 {
                for k in 0..self.groups.len() {
                    if self.groups[k] == g && k != i {
                        if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(k)) {
                            o.csg = role;
                        }
                    }
                }
            }
        }
        if let Some(i) = self.selected {
            self.obj_flags.insert(i, a.flags);
            self.as_box.retain(|&k| k != i);
            if a.flags[2] {
                self.as_box.push(i);
            }
            self.obj_la.insert(i, a.tabs.v.clone());
        }
        self.apply_links();
        self.rendered = false;
        self.refresh();
    }

    /// Index of the object with this name (Linking tab fields).
    fn object_named(&self, name: &str) -> Option<usize> {
        let n = name.trim();
        if n.is_empty() {
            return None;
        }
        self.scene_data.as_ref()?.objects.iter().position(|o| o.name.eq_ignore_ascii_case(n))
    }

    /// Whether the ray through workspace point (x, y) meets a selected object, whatever is in front.
    fn on_selection(&self, x: i32, y: i32) -> bool {
        let Some(scene) = &self.scene_data else { return false };
        let sel = self.sel_all();
        let (dx, dy, dw, dh) = doc_rect();
        let (u, v) = ((x - dx) as f32 / dw as f32 * 2.0 - 1.0, 1.0 - (y - dy) as f32 / dh as f32 * 2.0);
        let ray = scene.camera.ray(u, v, dw as f32 / dh as f32);
        if self.lights_edited().iter().filter_map(|&k| scene.lights.get(k)).any(|l| light_hit(l, &ray).is_some()) {
            return true;
        }
        if sel.is_empty() {
            return false;
        }
        let mut only = scene.clone();
        for (i, o) in only.objects.iter_mut().enumerate() {
            if !sel.contains(&i) {
                o.xform = Xform::from_world(Mat3::from_diagonal(Vec3::splat(1e-6)), Vec3::splat(1e9));
            }
        }
        only.intersect(&ray).is_some_and(|h| sel.contains(&h.obj))
    }

    /// A press in the document on an object: it can now be dragged.
    fn obj_press(&mut self, x: i32, y: i32) {
        // A press on the selected path starts dragging it like an object: real, its own
        // document's "Path 2" pressed and dragged, moves the whole path with the cursor
        // (real/fpdrag s3). The plane goes through the path point nearest the press.
        // REBORN_NOPATHDRAG: a path cannot be dragged.
        if !self.rendered && self.sel_all().is_empty() && self.lights_edited().is_empty() && !self.modifiers.shift_key() && !reborn_core::envflag::flag("REBORN_NOOBJDRAG") && !reborn_core::envflag::flag("REBORN_NOPATHDRAG") {
            if let (Some(k), Some(scene)) = (self.sel_path, self.scene_data.as_ref()) {
                let (dx, dy, dw, dh) = doc_rect();
                let st = self.wire_style();
                let pr = reborn_core::wire::Projector::new(&scene.camera, dw as usize, dh as usize).with_near(st.near.max(st.near_rel * scene.camera.position.length()));
                let (cx, cy) = ((x - dx) as f32, (y - dy) as f32);
                let fwd = (scene.camera.target - scene.camera.position).normalize_or_zero();
                self.node_drag = None;
                // A press on one of its node squares drags that node alone: real, node 10 of
                // "Path 2" pressed at (735, 470) and dragged 40 px up, saves that node 1.0 higher
                // and the rest of the path where it was (real/fpdrag; gdb at the "Position"
                // readout 0x602ce5: the node's place, 0.125 higher every 5 px, real/posp);
                // 40 px right moves it along the camera's right (real/fpdragh). Within 4 px of
                // the 3 x 3 square: ours. REBORN_NONODEDRAG: the whole path moves.
                let node = self.path_lines.get(k).filter(|_| !reborn_core::envflag::flag("REBORN_NONODEDRAG")).and_then(|pl| {
                    pl.node_pos.iter().enumerate().filter_map(|(j, q)| pr.point(*q).map(|(a, b)| ((a - cx).abs().max((b - cy).abs()), j, *q))).filter(|n| n.0 <= 4.0).min_by(|a, b| a.0.total_cmp(&b.0))
                });
                let best = self.path_lines.get(k).and_then(|pl| {
                    pl.points.iter().filter_map(|q| pr.point(*q).map(|(a, b)| ((a - cx).powi(2) + (b - cy).powi(2), *q))).min_by(|a, b| a.0.total_cmp(&b.0))
                });
                if let Some((_, j, q)) = node {
                    self.node_drag = Some(j);
                    self.obj_drag = Some(((x, y), false));
                    self.drag_depth = Some((q - scene.camera.position).dot(fwd)).filter(|d| *d > 1e-3);
                } else if let Some((_, q)) = best.filter(|b| b.0 <= 16.0 * 16.0) {
                    self.obj_drag = Some(((x, y), false));
                    self.drag_depth = Some((q - scene.camera.position).dot(fwd)).filter(|d| *d > 1e-3);
                }
            }
            return;
        }
        if !self.rendered && !(self.sel_all().is_empty() && self.lights_edited().is_empty()) && !self.modifiers.shift_key() && !reborn_core::envflag::flag("REBORN_NOOBJDRAG") {
            self.obj_drag = Some(((x, y), false));
            self.drag_depth = self.scene_data.as_ref().and_then(|scene| {
                let (dx, dy, dw, dh) = doc_rect();
                let cam = &scene.camera;
                let r = cam.ray((x - dx) as f32 / dw as f32 * 2.0 - 1.0, 1.0 - (y - dy) as f32 / dh as f32 * 2.0, dw as f32 / dh as f32);
                let fwd = (cam.target - cam.position).normalize_or_zero();
                let sel = self.sel_all();
                // A light is held by the point of it under the press too: real duck's new radial
                // light pressed at (640, 560) and dragged 60 px right goes 56.5, its front being
                // 0.94 of the way to its centre (real/lm2 s4).
                let lit = self.lights_edited().iter().filter_map(|&k| light_hit(scene.lights.get(k)?, &r)).min_by(f32::total_cmp);
                let obj = scene.intersect(&r).filter(|h| sel.contains(&h.obj)).map(|h| h.t);
                lit.into_iter().chain(obj).min_by(f32::total_cmp).map(|t| (r.d * t).dot(fwd)).filter(|d| *d > 1e-3)
            });
        }
    }

    /// The cursor moved with the selection held: it follows the cursor in the plane facing the
    /// camera (real/drag1: the new sphere stays under the cursor, 75 px right and 15 up, and
    /// gets a land chiclet, so it left the ground), drawn coarse and without handles meanwhile.
    fn obj_move(&mut self, x: i32, y: i32) {
        let Some(((lx, ly), moved)) = self.obj_drag else { return };
        let sel = self.sel_all();
        if let (true, Some(k), Some(depth)) = (sel.is_empty(), self.sel_path, self.drag_depth) {
            let Some(scene) = &self.scene_data else { return };
            let (dx, dy, dw, dh) = doc_rect();
            let cam = &scene.camera;
            let fwd = (cam.target - cam.position).normalize_or_zero();
            let atf = |px: f32, py: f32| {
                let (u, v) = ((px - dx as f32) / dw as f32 * 2.0 - 1.0, 1.0 - (py - dy as f32) / dh as f32 * 2.0);
                let r = cam.ray(u, v, dw as f32 / dh as f32);
                r.o + r.d * (depth / r.d.dot(fwd).max(1e-6))
            };
            let at = |px: i32, py: i32| atf(px as f32, py as f32);
            let mut d = at(x, y) - at(lx, ly);
            // A dragged node goes to the cursor, not by the cursor's steps: real's first readout
            // after node 10 was pressed at (735, 470), 2.1 px right of and 3.3 px under its
            // square, and the cursor went to (735, 465) moved it (+0.0465, +0.0292, +0.0465)
            // (gdb real/posp), the node landing on the cursor's pixel centre (x + 0.5, y + 0.5)
            // to 0.01 px; 40 px right without the snap is 0.708 across and 0 in y, real 0.755
            // and -0.096 (real/fpdragh), the same snap. REBORN_NODE_KEEPOFFSET: by the steps.
            if let (Some(j), false) = (self.node_drag, reborn_core::envflag::flag("REBORN_NODE_KEEPOFFSET")) {
                if let Some(q) = self.path_lines.get(k).and_then(|p| p.node_pos.get(j)) {
                    d = atf(x as f32 + 0.5, y as f32 + 0.5) - *q;
                }
            }
            if !moved {
                self.checkpoint();
            }
            let node = self.node_drag;
            if let Some(p) = self.path_lines.get_mut(k) {
                match node.filter(|j| *j < p.node_pos.len()) {
                    Some(j) => {
                        p.node_pos[j] += d;
                        p.node_moved.resize(p.node_pos.len(), Vec3::ZERO);
                        p.node_moved[j] += p.to_local * d;
                        p.points = reborn_core::br3::path_points(&p.node_pos, &p.tcb);
                    }
                    None => {
                        p.points.iter_mut().for_each(|q| *q += d);
                        p.node_pos.iter_mut().for_each(|q| *q += d);
                        p.moved += d;
                    }
                }
            }
            self.obj_drag = Some(((x, y), true));
            self.rendered = false;
            self.refresh();
            // While a node is dragged the status reads "Position" over the node's place in the
            // node frame: real's 0x602ce5 writes "%d%s" (16, "Position") and "%dx: %2.2f  y:
            // %2.2f  z: %2.2f" (10, the node) (real/fpdrag s3 "x: 1.08 y: -10.64 z: 0.16";
            // gdb real/posp). REBORN_NODE_NOPOSINFO: the usual status.
            if let (Some(j), false) = (node, reborn_core::envflag::flag("REBORN_NODE_NOPOSINFO")) {
                if let Some(p) = self.path_lines.get(k) {
                    let v = p.node_local.get(j).copied().unwrap_or(Vec3::ZERO) + p.node_moved.get(j).copied().unwrap_or(Vec3::ZERO);
                    self.ws.info = vec!["16Position".to_string(), format!("10x: {:.2}  y: {:.2}  z: {:.2}", v.x, v.y, v.z)];
                }
            }
            return;
        }
        let Some(scene) = &self.scene_data else { return };
        let (dx, dy, dw, dh) = doc_rect();
        let cam = &scene.camera;
        let fwd = (cam.target - cam.position).normalize_or_zero();
        let lit = self.lights_edited();
        let centre = sel.iter().filter_map(|&i| scene.objects.get(i)?.xform.map(|x| x.origin)).chain(lit.iter().filter_map(|&k| self.light_centre(k))).fold((Vec3::ZERO, 0.0f32), |(a, n), p| (a + p, n + 1.0));
        if centre.1 == 0.0 || fwd == Vec3::ZERO {
            return;
        }
        let mut depth = (centre.0 / centre.1 - cam.position).dot(fwd);
        // The point that was pressed stays under the cursor: the plane the selection moves in
        // goes through the surface point under the press. Real duck's skull dragged from
        // (660, 560) by (100, -40) (real/marq3): all eight visible handles land on real's with
        // that depth (18.39), where the selection's centre (14.47) left them 18 to 22 px short.
        // REBORN_DRAG_CENTREDEPTH: the centre's depth, as before.
        if !reborn_core::envflag::flag("REBORN_DRAG_CENTREDEPTH") {
            if let Some(d) = self.drag_depth {
                depth = d;
            }
        }
        let at = |px: i32, py: i32| {
            let (u, v) = ((px - dx) as f32 / dw as f32 * 2.0 - 1.0, 1.0 - (py - dy) as f32 / dh as f32 * 2.0);
            let r = cam.ray(u, v, dw as f32 / dh as f32);
            r.o + r.d * (depth / r.d.dot(fwd).max(1e-6))
        };
        let d = at(x, y) - at(lx, ly);
        // The boxes of the groups being moved (wire-only objects from the file) go with their
        // members: they stayed where the file had them while the group moved (user report).
        // REBORN_DRAG_STATICBOX: left behind, as before.
        let nobj = scene.objects.len();
        let boxes: Vec<usize> = if reborn_core::envflag::flag("REBORN_DRAG_STATICBOX") { Vec::new() } else { self.wire_sel().into_iter().filter(|&i| i >= nobj).map(|i| i - nobj).collect() };
        if !moved {
            // A move changes neither the file's tracks nor the keys the motion paths come from
            // (motion_path), so their cache outlives this checkpoint: rebuilding one re-reads the
            // scene ~70 times and stalled the drag's first step 400 ms in duck.
            // REBORN_DRAG_NOPATHCACHE: rebuild it.
            let keep = (!reborn_core::envflag::flag("REBORN_DRAG_NOPATHCACHE")).then(|| self.motion_cache.borrow().clone());
            self.checkpoint();
            if let Some(c) = keep {
                *self.motion_cache.borrow_mut() = c;
            }
        }
        for i in sel {
            self.move_by(i, d);
        }
        for k in lit {
            self.move_light(k, d);
        }
        if let Some(sc) = self.scene_data.as_mut() {
            for k in boxes {
                if let Some(bx) = sc.wire_only.get_mut(k).and_then(|b| b.xform.as_mut()) {
                    bx.origin += d;
                    bx.hi = None;
                }
            }
        }
        self.obj_drag = Some(((x, y), true));
        self.rendered = false;
        self.refresh();
    }

    /// Move the selection by a world offset in one undoable step (the arrow keys).
    fn nudge(&mut self, d: Vec3) {
        let sel = self.sel_all();
        let lit = self.lights_edited();
        let Some(scene) = &self.scene_data else { return };
        if (sel.is_empty() && lit.is_empty()) || self.rendered {
            return;
        }
        let nobj = scene.objects.len();
        let boxes: Vec<usize> = self.wire_sel().into_iter().filter(|&i| i >= nobj).map(|i| i - nobj).collect();
        self.checkpoint();
        for i in sel {
            self.move_by(i, d);
        }
        // Lights as well: real duck's new radial light goes half a unit right, forward and up
        // with Right, Up and Page Up (real/lm1 s2..s4).
        for k in lit {
            self.move_light(k, d);
        }
        if let Some(sc) = self.scene_data.as_mut() {
            for k in boxes {
                if let Some(bx) = sc.wire_only.get_mut(k).and_then(|b| b.xform.as_mut()) {
                    bx.origin += d;
                    bx.hi = None;
                }
            }
        }
        self.apply_links();
        self.commit_keys(false);
        self.refresh();
        // The status text is empty after a nudge (real/keys s2, s3: only the time code is left;
        // Undo brings "Mesh 2" / "1243 polygons" back). REBORN_NUDGE_INFO: kept.
        if !reborn_core::envflag::flag("REBORN_NUDGE_INFO") {
            self.ws.info = Vec::new();
        }
    }

    /// The arrow keys and Page Up / Page Down move the selection half a unit along the world
    /// axes: Right +X, Left -X, Up +Z, Down -Z, Page Up +Y, Page Down -Y; with Shift a whole
    /// unit; with Ctrl nothing. Real duck's skull (real/keys, keys2): ours with these steps
    /// has every visible handle on real's after Right, Up, Left, Down, Page Up, Page Down
    /// twice and Shift+Right. REBORN_NONUDGE: the keys do nothing, as before.
    fn nudge_key(&mut self, k: &winit::keyboard::NamedKey) -> bool {
        use winit::keyboard::NamedKey;
        let axis = match k {
            NamedKey::ArrowRight => Vec3::X,
            NamedKey::ArrowLeft => -Vec3::X,
            NamedKey::ArrowUp => Vec3::Z,
            NamedKey::ArrowDown => -Vec3::Z,
            NamedKey::PageUp => Vec3::Y,
            NamedKey::PageDown => -Vec3::Y,
            _ => return false,
        };
        // A selected path moves the same way: real, "Path 2" from the Paths library and Page
        // Up twice, saved: its translation's y (record 0x1cc) and its position key are 1.0
        // higher, its nodes unchanged; on screen the ribbon is raised and the land chiclet shows
        // (real/pathpgup s9). REBORN_PATH_NONUDGE: the keys leave a path alone.
        if !self.modifiers.control_key() && !self.rendered && self.sel_all().is_empty() && !reborn_core::envflag::flag("REBORN_NONUDGE") && !reborn_core::envflag::flag("REBORN_PATH_NONUDGE") {
            if let Some(k) = self.sel_path.filter(|k| *k < self.path_lines.len()) {
                self.checkpoint();
                let d = axis * if self.modifiers.shift_key() { 1.0 } else { 0.5 };
                let p = &mut self.path_lines[k];
                p.points.iter_mut().for_each(|q| *q += d);
                p.node_pos.iter_mut().for_each(|q| *q += d);
                p.moved += d;
                self.rendered = false;
                self.refresh();
                // The status text goes blank, as after an object's nudge (real/pathpgup s11).
                if !reborn_core::envflag::flag("REBORN_NUDGE_INFO") {
                    self.ws.info = Vec::new();
                }
                return true;
            }
        }
        if self.modifiers.control_key() || self.rendered || (self.sel_all().is_empty() && self.lights_edited().is_empty()) || reborn_core::envflag::flag("REBORN_NONUDGE") {
            return false;
        }
        self.nudge(axis * if self.modifiers.shift_key() { 1.0 } else { 0.5 });
        true
    }

    /// The main window has the keyboard: no menu, popup, room or dialog is up (the nudge, Tab
    /// and view keys act only then).
    fn main_keys(&self) -> bool {
        self.popup.is_none() && self.overlay.is_none() && self.ws.open_menu.is_none() && self.matlab.is_none() && self.skyedit.is_none() && self.skylib.is_none() && self.objlib.is_none() && self.timeroom.is_none() && self.family.is_none() && self.tedit.is_none() && self.picture.is_none()
    }

    /// The view keys: 1 the camera view, 2 from top, 3 from right, 4 from front, ` Director's
    /// View. Real duck, each key pressed in turn from a fresh document (real/pk1): 1 leaves
    /// the camera view up, 2, 3 and 4 show the top, right and front views, 5 to 0 nothing, `
    /// Director's View; of the letters a to l only i acts (not taken here). REBORN_NOVIEWKEYS:
    /// no view keys, as before.
    fn plain_key(&mut self, c: &str) -> bool {
        if reborn_core::envflag::flag("REBORN_NOVIEWKEYS") {
            return false;
        }
        let target = match c {
            "1" => 0,
            "2" => 1,
            "3" => 6,
            "4" => 3,
            "`" => 7,
            // The boolean role keys, for a selection: n Negative, i Intersect, p Positive,
            // o Neutral. Real duck's skull (real/pk2, pk3, pk6, pk7, pk8): n draws it dotted,
            // i dashed, p and o solid; the Attributes dialog opened after p shows Positive, after
            // i then o Neutral. A second n changes nothing (no toggle), the status text is
            // empty after each, and they are no undo steps: Ctrl+Z after n, n, i, p, i leaves
            // the dashes and brings the text back. REBORN_NOROLEKEYS: no role keys.
            "n" | "i" | "p" | "o" if !reborn_core::envflag::flag("REBORN_NOROLEKEYS") => {
                use reborn_core::scene::Role;
                let sel = self.sel_all();
                if sel.is_empty() || self.rendered {
                    return false;
                }
                let role = match c {
                    "n" => Some(Role::Negative),
                    "i" => Some(Role::Intersect),
                    "p" => Some(Role::Positive),
                    _ => None,
                };
                self.pad();
                if let Some(sc) = &mut self.scene_data {
                    for &i in &sel {
                        let ag = self.groups.get(i).copied().unwrap_or(0);
                        if let Some(o) = sc.objects.get_mut(i) {
                            let g = if ag != 0 { 1_000_000 + ag } else { o.csg.map_or(0, |(g, _)| g) };
                            o.csg = role.map(|r| (g, r));
                        }
                    }
                }
                self.refresh();
                self.ws.info = Vec::new();
                return true;
            }
            // s is the Time/Selection Palette Toggle (real/pk3 s7).
            "s" if !reborn_core::envflag::flag("REBORN_NOPAGEFLIP") => {
                self.ws.flip_palette();
                return true;
            }
            // - and + are the zoom out and zoom in buttons: real duck's top view grid is 98,
            // 66, 44 px wide after 2, -, - and 66, 98 after +, + again (real/pk4), about the
            // view's centre, the front and camera views alike; = alone does nothing.
            "-" | "+" => {
                self.palette_action(if c == "-" { "zoom out" } else { "zoom in" }, 0, 0, false);
                // The status text is empty after it (every capture has a view key before, which
                // empties it; that the zoom key alone empties it too is taken from the other
                // keys). REBORN_VIEWKEY_INFO: the text kept.
                if !reborn_core::envflag::flag("REBORN_VIEWKEY_INFO") {
                    self.ws.info = Vec::new();
                }
                return true;
            }
            _ => return false,
        };
        self.view_key(target);
        true
    }

    fn view_key(&mut self, target: usize) {
        self.show_view(target);
        // The status text is empty after a view key, also when the view was up already (1 on
        // a fresh duck: only the text goes). REBORN_VIEWKEY_INFO: kept.
        if !reborn_core::envflag::flag("REBORN_VIEWKEY_INFO") {
            self.ws.info = Vec::new();
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Tab steps a counter through the objects, in object order and around, and selects the
    /// one it lands on; with Shift that object is added to the selection. The counter is its
    /// own: a click or Select All does not move it. Real duck (objects Mesh 1, Sphere 1, Water
    /// Plane 1, Mesh 2; real/tab, tab2, tab3, keys): from a fresh document Tab gives Sphere 1,
    /// Water Plane 1, Mesh 2, Mesh 1, Sphere 1, so the counter starts on the first object and
    /// steps before it selects; Shift+Tab then adds the Water Plane. After Tab three times,
    /// Shift+Tab adds Mesh 1, again Sphere 1, and Tab gives the Water Plane alone. After Select
    /// All, Tab gives Sphere 1; after a click on Mesh 2, Shift+Tab adds the Water Plane, not
    /// Mesh 1. The status text keeps what it showed. The counter is taken to start over with
    /// each document (every capture is a fresh start). REBORN_NOTABSELECT: Tab does nothing,
    /// as before.
    /// Lights made in the session take their turn where they were made: real duck with two new
    /// radial lights, Tab over and over: Sphere 1, Water Plane 1, Mesh 2, a light, the other
    /// light, Mesh 1 (real/sp14 s4..s9). With Shift a light is added like an object, and
    /// selected lights stay when an object is added (real/ml5 s5..s10).
    /// REBORN_TAB_NOLIGHTS: objects only, as before.
    fn tab_select(&mut self, add: bool) -> bool {
        let order = self.tab_order();
        let n = order.len();
        if n == 0 || self.rendered || reborn_core::envflag::flag("REBORN_NOTABSELECT") {
            return false;
        }
        self.tab_cursor = (self.tab_cursor + 1) % n;
        let next = match order[self.tab_cursor] {
            (false, i) => i,
            (true, k) => {
                let info = std::mem::take(&mut self.ws.info);
                if add {
                    let (objs, mut lights) = (self.sel_all(), self.lights_selected());
                    if !lights.contains(&k) {
                        lights.push(k);
                    }
                    self.select_mixed(objs, lights);
                } else {
                    self.select_light(k);
                }
                self.ws.info = info;
                return true;
            }
        };
        let mut sel = self.sel_all();
        let info = std::mem::take(&mut self.ws.info);
        if add {
            if !sel.contains(&next) {
                sel.push(next);
            }
            let lights = self.lights_selected();
            self.select_mixed(sel, lights);
        } else {
            self.set_selection(vec![next]);
        }
        self.refresh();
        self.ws.info = info;
        true
    }

    /// Which of the selection palette's types object `i` is (an index into `SEL_TYPES`), from
    /// the shape it loaded as. A stone made in the session is one (real: the Stones icon selects
    /// a new stone, which the Select Meshes menu does not list, real/sp13 s4, s7); stones and
    /// symmetrical lattices from a file are not told apart yet and have none; nor have meshes,
    /// which the palette has no icon for. The lights are types 13..16 (`light_type`).
    fn sel_type_of(&self, i: usize) -> Option<usize> {
        use reborn_core::scene::Shape;
        let o = self.scene_data.as_ref()?.objects.get(i)?;
        Some(match &o.shape {
            // A C3dSlab loads as a cube without end across x and z (br3.rs).
            Shape::Cube { max, .. } if max.x > 1.0e3 => 0,
            Shape::Plane { .. } => 1,
            Shape::Terrain(_) => 2,
            Shape::Sphere { .. } => 5,
            Shape::Torus { .. } => 6,
            Shape::Cylinder => 7,
            Shape::Cube { .. } => 8,
            Shape::Mesh(m) if m.primitive == Some("stone") && !reborn_core::envflag::flag("REBORN_SELPAL_NOSTONE") => 3,
            Shape::Mesh(m) if m.primitive == Some("C3dPyramid") => 9,
            Shape::Cone => 10,
            Shape::Disk => 11,
            Shape::Square => 12,
            _ => return None,
        })
    }

    /// Solo Selection: only what is selected at the click is shown, in the wireframe (with its
    /// shadow) and in the small preview, until the button is clicked again. Real duck: on the
    /// skull, the skull alone (real/sp8 s5); on the water plane, the plane alone (real/sp2 s10);
    /// with nothing selected, nothing but the horizon, and the preview is the sky (real/sp8 s2).
    /// The button is the picture "solo mode", whole, while it is on. It stays on through the
    /// palette toggle (real/sp8 s9, s10) and the selection is as it was when turned off (s11).
    fn toggle_solo(&mut self) {
        self.solo = match self.solo {
            Some(_) => None,
            None => Some(self.sel_all()),
        };
        if self.solo.is_some() {
            self.ws.options_on.insert("solo mode".into());
        } else {
            self.ws.options_on.remove("solo mode");
        }
        self.rendered = false;
        self.refresh();
    }

    /// Object `i`'s family number (0 the default): the one chosen for its colour in the family
    /// dialog this session, else its record's (word 0x1dc) while the colour is still the
    /// record's, else the dialog colour's place, else 0.
    fn family_num(&self, i: usize) -> u32 {
        let Some(c) = self.scene_data.as_ref().and_then(|s| s.objects.get(i)).and_then(|o| o.wire) else { return 0 };
        if let Some(n) = self.family_nums.get(&c) {
            return *n;
        }
        let rec = self.source.as_ref().and_then(|(data, srcs)| {
            let s = srcs.get(i)?.as_ref()?;
            let rec = data.get(s.record..s.record + 0x1e4)?;
            (reborn_core::br3::family_colour(rec, s.le) == Some(c)).then(|| {
                let b: [u8; 4] = rec[0x1dc..0x1e0].try_into().unwrap();
                if s.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
            })
        });
        rec.or_else(|| family::COLOURS.iter().position(|k| *k == c).map(|k| k as u32)).unwrap_or(0)
    }

    /// The objects and the session's lights in the scene's order, for Tab: (is a light, index).
    fn tab_order(&self) -> Vec<(bool, usize)> {
        let Some(sc) = &self.scene_data else { return Vec::new() };
        let n = sc.objects.len();
        let lights: Vec<(usize, usize)> = if reborn_core::envflag::flag("REBORN_TAB_NOLIGHTS") {
            Vec::new()
        } else {
            (0..sc.lights.len()).filter_map(|k| self.light_pos.get(k).copied().flatten().map(|p| (p.min(n), k))).collect()
        };
        let mut v = Vec::new();
        for i in 0..=n {
            v.extend(lights.iter().filter(|(p, _)| *p == i).map(|&(_, k)| (true, k)));
            if i < n {
                v.push((false, i));
            }
        }
        v
    }

    /// A light's type in the selection palette: 13 radial, 14 spotlight, 15 square spotlight,
    /// 16 parallel, the icons after Squares.
    fn light_type(l: &reborn_core::scene::Light) -> usize {
        use reborn_core::scene::LightKind as K;
        match l.kind {
            K::Radial => 13,
            K::Spot => 14,
            K::SquareSpot => 15,
            K::Parallel => 16,
        }
    }

    /// The lights of type `t`. REBORN_SELPAL_NOLIGHTS: none, as before.
    fn sel_lights_of(&self, t: usize) -> Vec<usize> {
        if reborn_core::envflag::flag("REBORN_SELPAL_NOLIGHTS") {
            return Vec::new();
        }
        self.scene_data.as_ref().map_or(Vec::new(), |s| s.lights.iter().enumerate().filter(|(_, l)| Self::light_type(l) == t).map(|(k, _)| k).collect())
    }

    /// Every selected light: the lone one, or those of a selection of several things.
    fn lights_selected(&self) -> Vec<usize> {
        let mut v = self.more_lights.clone();
        if let Some(k) = self.sel_light.filter(|_| self.selected.is_none()) {
            if !v.contains(&k) {
                v.push(k);
            }
        }
        v.sort_unstable();
        v
    }

    /// Select objects and lights together. Real duck with two new radial lights: the Radial
    /// Lights icon turns both red inside one box, "2 objects" / "512 polygons" (real/ml1 s4);
    /// Select All reads "6 objects" / "2836 polygons" with both red (s7). With Shift held,
    /// Tab after Tab adds the water plane, Mesh 2, one light, the other and Mesh 1 to
    /// Sphere 1, everything staying red (real/ml5 s5..s10; `xdotool key shift+Tab` is not
    /// reliable in the rig, it lets Shift go before the original reads it: real/ml2..ml4).
    /// REBORN_LIGHT_SINGLE: one light alone at a time, as before.
    fn select_mixed(&mut self, objs: Vec<usize>, mut lights: Vec<usize>) {
        if reborn_core::envflag::flag("REBORN_LIGHT_SINGLE") {
            lights.truncate(if objs.is_empty() { 1 } else { 0 });
        }
        if objs.is_empty() && lights.len() == 1 {
            self.select_light(lights[0]);
            return;
        }
        self.set_selection(objs);
        self.more_lights = lights;
        self.refresh();
    }

    /// Select light `k` alone.
    fn select_light(&mut self, k: usize) {
        self.set_selection(Vec::new());
        self.sel_light = Some(k);
        self.refresh();
    }

    fn sel_objects_of(&self, t: usize) -> Vec<usize> {
        let n = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
        (0..n).filter(|&i| self.sel_type_of(i) == Some(t)).collect()
    }

    /// A type icon of the selection palette selects every object of its type, and does nothing
    /// when the scene has none. Real duck with a sphere and two cubes added: Spheres gives
    /// "2 objects" / "512 polygons", Cubes "2 objects" / "12 polygons" (real/sp4 s5, s6), Infinite
    /// Planes the water plane (real/sp3 s2); Stones and Volumetric Slabs, of which it has none,
    /// change nothing (real/sp2 s2, s3).
    /// The light icons do the same for lights: Radial Lights selects a new radial light
    /// (real/sp13 s5), and both of two (real/ml1 s4).
    fn select_type(&mut self, t: usize) -> bool {
        let ls = self.sel_lights_of(t);
        if !ls.is_empty() && !self.rendered {
            self.select_mixed(Vec::new(), ls);
            return true;
        }
        let v = self.sel_objects_of(t);
        if v.is_empty() || self.rendered {
            return false;
        }
        self.set_selection(v);
        self.refresh();
        true
    }

    /// The large arrows step through the types the scene has objects of, in the icons' order
    /// and round again, and select the first object of the type. Real duck (a water plane and a
    /// sphere) with three cubes added, Next over and over: Water Plane 1, Sphere 1, Cube 1,
    /// Water Plane 1, Sphere 1; Previous from Water Plane 1: Cube 1 (real/sp4 s7..s11, s14, s15;
    /// real/sp5 s5..s7, s14..s16). From a mesh or from nothing Next gives the first type
    /// (real/sp3 s11, real/sp2 s5).
    fn step_type(&mut self, dir: i32) -> bool {
        let n = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
        // Lights are types too: real duck with a stone and a radial light added, Next over
        // and over: Water Plane 1, Stone 1, Sphere 1, Radial Light 1, Water Plane 1
        // (real/sp13 s10..s14).
        let mut present: Vec<usize> = (0..n).filter_map(|i| self.sel_type_of(i)).chain((13..17).filter(|&t| !self.sel_lights_of(t).is_empty())).collect();
        present.sort_unstable();
        present.dedup();
        if present.is_empty() || self.rendered {
            return false;
        }
        // What is current is the selection's type, not a counter of the palette's own: after
        // Next has given Water Plane 1, Tab (which selects Sphere 1) and Next give Cube 1, where
        // a counter would give Sphere 1 (real/sp7 s3..s5; so s8 and s10).
        let lit = self.sel_light.filter(|_| self.selected.is_none()).and_then(|k| self.scene_data.as_ref()?.lights.get(k)).map(Self::light_type);
        let cur = self.sel_all().into_iter().find_map(|i| self.sel_type_of(i)).or(lit);
        let len = present.len() as i32;
        let k = match cur.and_then(|c| present.iter().position(|&t| t == c)) {
            Some(k) => (k as i32 + dir).rem_euclid(len),
            None if dir > 0 => 0,
            None => len - 1,
        } as usize;
        if let Some(&l) = self.sel_lights_of(present[k]).first() {
            self.select_light(l);
            return true;
        }
        let Some(&first) = self.sel_objects_of(present[k]).first() else { return false };
        self.set_selection(vec![first]);
        self.refresh();
        true
    }

    /// The small arrows step through the objects of the current type, round again. Real, on
    /// Cube 1 of three: Last gives Cube 2, Cube 3, Cube 1, then First Cube 3, Cube 2 (real/sp5
    /// s8..s12); with one object of the type nothing changes (real/sp2 s8, s9), nor with
    /// several objects selected (both of two cubes, real/sp11 s9).
    fn step_object(&mut self, dir: i32) -> bool {
        if self.sel_all().len() != 1 {
            return false;
        }
        let Some(cur) = self.sel_all().into_iter().find(|&i| self.sel_type_of(i).is_some()) else { return false };
        let v = self.sel_objects_of(self.sel_type_of(cur).unwrap_or(0));
        let Some(k) = v.iter().position(|&i| i == cur) else { return false };
        if v.len() < 2 || self.rendered {
            return false;
        }
        let next = v[(k as i32 + dir).rem_euclid(v.len() as i32) as usize];
        self.set_selection(vec![next]);
        self.refresh();
        true
    }

    /// Alternate VCR Mode, large arrows: one object at a time, in the scene's order and round
    /// again, by a counter that starts on the first object and steps before it selects. Real
    /// duck with two cubes added, Next seven times after the mode is ticked: Sphere 1, Water
    /// Plane 1, Mesh 2, Cube 1, Cube 2, Mesh 1, Sphere 1, then Previous: Mesh 1, Cube 2
    /// (real/sp10 s8..s16; real/sp5 s21, s22). That is the Tab key's order and start
    /// (`tab_select`); that the two share one counter is an assumption.
    fn step_all(&mut self, dir: i32) -> bool {
        let n = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
        if n == 0 || self.rendered {
            return false;
        }
        self.tab_cursor = (self.tab_cursor as i32 + dir).rem_euclid(n as i32) as usize;
        self.set_selection(vec![self.tab_cursor]);
        self.refresh();
        true
    }

    /// Alternate VCR Mode, small arrows: every object of the next family, round again. Real,
    /// on Cube 2 (Default Family): Last gives Water Plane 1 (the only object of Family 3), then
    /// "5 objects" / "2335 polygons" (the Default Family: both meshes, the sphere, two cubes),
    /// then Water Plane 1; First the same two in turn (real/sp10 s17..s21; real/sp5 s23, s24).
    /// The camera's family is not among them. That the selection's family is what is current
    /// is an assumption (it fits the captures, as a counter of the palette's own would).
    fn step_family(&mut self, dir: i32) -> bool {
        let n = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
        let mut fams: Vec<u32> = (0..n).map(|i| self.family_num(i)).collect();
        fams.sort_unstable();
        fams.dedup();
        if fams.is_empty() || self.rendered {
            return false;
        }
        let cur = self.sel_all().first().map(|&i| self.family_num(i));
        let len = fams.len() as i32;
        let k = match cur.and_then(|c| fams.iter().position(|&f| f == c)) {
            Some(k) => (k as i32 + dir).rem_euclid(len),
            None if dir > 0 => 0,
            None => len - 1,
        } as usize;
        let v: Vec<usize> = (0..n).filter(|&i| self.family_num(i) == fams[k]).collect();
        self.set_selection(v);
        self.refresh();
        true
    }

    fn obj_drop(&mut self) {
        self.node_drag = None;
        if let Some((_, true)) = self.obj_drag.take() {
            self.commit_keys(false);
            self.apply_links();
            self.refresh();
        }
    }

    fn rest_boxes(&self) -> Vec<(usize, Mat3)> {
        if reborn_core::envflag::flag("REBORN_TRACKBOX") {
            return Vec::new();
        }
        self.track_rest.iter().map(|(k, m)| (*k, *m)).collect()
    }

    /// The object under workspace point (x, y), other than the selection.
    fn object_under(&self, x: i32, y: i32) -> Option<usize> {
        let scene = self.scene_data.as_ref()?;
        let (dx, dy, dw, dh) = doc_rect();
        let (u, v) = ((x - dx) as f32 / dw as f32 * 2.0 - 1.0, 1.0 - (y - dy) as f32 / dh as f32 * 2.0);
        let ray = scene.camera.ray(u, v, dw as f32 / dh as f32);
        let sel = self.sel_all();
        // Through the selection: it cannot be its own parent.
        let mut others = scene.clone();
        for &i in &sel {
            if let Some(o) = others.objects.get_mut(i) {
                o.xform = Xform::from_world(Mat3::from_diagonal(Vec3::splat(1e-6)), Vec3::splat(1e9));
            }
        }
        // By its surface: at (900, 330), beside the duck but inside its box on screen, real says
        // "** None **" (real/link3).
        let best = others.intersect(&ray).map(|h| (h.t, h.obj)).filter(|(_, o)| !sel.contains(o));
        best.map(|(_, o)| o)
    }

    /// The cursor moved during a link / target drag.
    fn link_move(&mut self, x: i32, y: i32) {
        let hover = self.object_under(x, y);
        if let Some(d) = &mut self.link_drag {
            d.1 = hover;
            d.2 = true;
            d.3 = (x, y);
        }
        self.refresh();
    }

    /// The button came up: the selection takes the object under the cursor as its parent (all four
    /// Propagate boxes ticked in the real Linking tab afterwards) or as its track object (the
    /// selection turns to face it, Orientation +Z), real/link2 and targ1.
    fn link_drop(&mut self) {
        let Some((track, hover, _, _)) = self.link_drag.take() else { return };
        let name = hover.and_then(|k| self.scene_data.as_ref()?.objects.get(k)).map(|o| o.name.clone());
        if let Some(name) = name {
            self.checkpoint();
            for i in self.sel_all() {
                let la = self.obj_la.entry(i).or_default();
                if track {
                    la.track = name.clone();
                } else {
                    la.parent = name.clone();
                }
            }
            self.apply_links();
            self.rendered = false;
        }
        self.refresh();
    }

    /// Linking tab effects that hold at all times: tracking (objects turn to face their track
    /// object; the camera aims at it) and position on a motion path.
    fn apply_links(&mut self) {
        let la: Vec<(usize, tabs::LinkAnim)> = self.obj_la.iter().map(|(k, v)| (*k, v.clone())).collect();
        self.track_rest.retain(|k, _| la.iter().any(|(i, v)| i == k && !v.track.trim().is_empty()));
        for (i, v) in la {
            if let Some(tgt) = self.object_named(&v.track).filter(|&t| t != i) {
                if let Some(x) = self.scene_data.as_ref().and_then(|s| s.objects.get(i)?.xform) {
                    self.track_rest.entry(i).or_insert_with(|| x.to_local.inverse());
                }
                let p = self.scene_data.as_ref().and_then(|s| s.objects.get(tgt)?.xform).map(|x| x.origin);
                if let (Some(p), Some(o)) = (p, self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i))) {
                    if let Some(x) = o.xform {
                        let d = attrs::decompose(x.to_local.inverse(), x.origin);
                        let f = (p - x.origin).normalize_or_zero();
                        if f != Vec3::ZERO {
                            // Local +Z faces the target, local +Y stays as near world up as it can;
                            // the Orientation choice turns another local axis that way instead.
                            let right = Vec3::Y.cross(f).normalize_or_zero();
                            let right = if right == Vec3::ZERO { Vec3::X } else { right };
                            let up = f.cross(right);
                            let r = Mat3::from_cols(right, up, f);
                            let r = r * match v.orient {
                                0 => Mat3::from_rotation_y(-std::f32::consts::FRAC_PI_2),
                                1 => Mat3::from_rotation_x(std::f32::consts::FRAC_PI_2),
                                3 => Mat3::from_rotation_y(std::f32::consts::FRAC_PI_2),
                                4 => Mat3::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                                5 => Mat3::from_rotation_y(std::f32::consts::PI),
                                _ => Mat3::IDENTITY,
                            };
                            o.xform = Xform::from_world(r * Mat3::from_diagonal(Vec3::new(d[6], d[7], d[8])), x.origin);
                        }
                    }
                }
            }
            if v.pos_on_path > 0.0 {
                if let Some(path) = self.paths.get(&i).filter(|p| p.len() > 1).cloned() {
                    let u = (v.pos_on_path / 100.0).clamp(0.0, 1.0) * (path.len() - 1) as f32;
                    let k = (u.floor() as usize).min(path.len() - 2);
                    let p = path[k].lerp(path[k + 1], u - k as f32);
                    if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) {
                        if let Some(x) = o.xform {
                            o.xform = Xform::from_world(x.to_local.inverse(), p);
                        }
                    }
                }
            }
        }
        if let Some(tgt) = self.object_named(&self.camera_la.track.clone()) {
            let p = self.scene_data.as_ref().and_then(|s| s.objects.get(tgt)?.xform).map(|x| x.origin);
            if let (Some(p), Some(sc)) = (p, self.scene_data.as_mut()) {
                sc.camera.target = p;
            }
        }
    }

    /// Children of `parent` (Linking tab), with what they inherit.
    fn children_of(&self, parent: usize) -> Vec<(usize, [bool; 5])> {
        let Some(name) = self.scene_data.as_ref().and_then(|s| s.objects.get(parent)).map(|o| o.name.clone()) else { return Vec::new() };
        self.obj_la.iter().filter(|(k, v)| **k != parent && v.parent.eq_ignore_ascii_case(&name)).map(|(k, v)| (*k, v.props)).collect()
    }

    /// A parent moved from (m0, t0) to (m1, t1): move its children (and theirs) along, passing on
    /// offset, rotation and size as each child's Linking options say.
    fn propagate(&mut self, parent: usize, m0: Mat3, t0: Vec3, m1: Mat3, t1: Vec3, depth: usize) {
        if depth > 16 {
            return;
        }
        let (d0, d1) = (attrs::decompose(m0, t0), attrs::decompose(m1, t1));
        let rot = |d: &[f32; 9]| Mat3::from_quat(reborn_core::glam::Quat::from_euler(reborn_core::glam::EulerRot::XYZ, d[3].to_radians(), d[4].to_radians(), d[5].to_radians()));
        let dr = rot(&d1) * rot(&d0).transpose();
        let ds = Vec3::new(d1[6] / d0[6].max(1e-6), d1[7] / d0[7].max(1e-6), d1[8] / d0[8].max(1e-6));
        for (c, props) in self.children_of(parent) {
            let Some(x) = self.scene_data.as_ref().and_then(|s| s.objects.get(c)?.xform) else { continue };
            let (cm, ct) = (x.to_local.inverse(), x.origin);
            let mut off = ct - t0;
            let mut m = cm;
            if props[1] {
                off = dr * off;
                m = dr * m;
            }
            if props[2] {
                off *= ds;
                m = Mat3::from_diagonal(ds) * m;
            }
            let nt = if props[0] { t1 + off } else { t0 + off };
            if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(c)) {
                o.xform = Xform::from_world(m, nt);
            }
            self.propagate(c, cm, ct, m, nt, depth + 1);
        }
    }

    /// Objects ▸ Edit Object… on a terrain: open the Terrain Editor.
    fn open_tedit(&mut self) {
        let (Some(sc), Some(i)) = (&self.scene_data, self.selected) else { return };
        if let Some(reborn_core::scene::Shape::Terrain(t)) = sc.objects.get(i).map(|o| &o.shape) {
            self.tedit = tedit::TerrainEd::open(&self.bryce, &t.field);
            if let Some(ed) = self.tedit.as_mut() {
                ed.guide = self.ws.guide_time;
            }
        } else {
            eprintln!("bryce-reborn: select a terrain to edit it");
        }
    }

    fn close_tedit(&mut self, apply: bool) {
        let Some(ed) = self.tedit.take() else { return };
        if !apply || !ed.changed() {
            return;
        }
        self.checkpoint();
        if let (Some(sc), Some(i)) = (&mut self.scene_data, self.selected) {
            if let Some(o) = sc.objects.get_mut(i) {
                if let reborn_core::scene::Shape::Terrain(t) = &o.shape {
                    let (clip, mirror) = (t.clip, t.mirror);
                    let mut ts = reborn_core::scene::TerrainShape::new(ed.field.clone(), t.min, t.size);
                    // The lattice word and, for one, its floor altitude stay with the shape.
                    ts.mirror = mirror;
                    if mirror {
                        ts.clip = clip;
                    }
                    o.shape = reborn_core::scene::Shape::Terrain(ts);
                    if let Some(Some(k)) = self.links.get(i) {
                        self.terrain_edited.insert(*k);
                    }
                }
            }
        }
        self.rendered = false;
        self.refresh();
    }

    /// Close the lab; `apply` puts the edited material on the selected object.
    fn close_matlab(&mut self, apply: bool) {
        if apply && self.matlab.is_some() {
            self.checkpoint();
        }
        if let (true, Some(lab), Some(sc), Some(i)) = (apply, self.matlab.take(), &mut self.scene_data, self.selected) {
            if let Some(o) = sc.objects.get_mut(i) {
                let mut m = lab.material();
                // Re-place textures on the object as the importer does.
                let (xm, xt) = o.xform.map_or((reborn_core::glam::Mat3::IDENTITY, reborn_core::glam::Vec3::ZERO), |x| (x.to_local.inverse(), x.origin));
                m.place_textures(xm, xt, reborn_core::glam::Vec3::splat(-1.0), reborn_core::glam::Vec3::splat(1.0), reborn_core::material::ParamShape::Other);
                o.material = m;
                if let Some(Some(k)) = self.links.get(i) {
                    self.mat_edited.insert(*k);
                }
            }
        }
        self.matlab = None;
        self.rendered = false;
        self.refresh();
    }

    fn lab_result(&mut self, r: matlab::LabResult) {
        match r {
            matlab::LabResult::Ok if self.form.is_some() => self.close_form(true),
            matlab::LabResult::Cancel if self.form.is_some() => self.close_form(false),
            matlab::LabResult::Ok if self.attrs.is_some() => self.close_attrs(true),
            matlab::LabResult::Cancel if self.attrs.is_some() => self.close_attrs(false),
            matlab::LabResult::Ok if self.tedit.is_some() => self.close_tedit(true),
            matlab::LabResult::Cancel if self.tedit.is_some() => self.close_tedit(false),
            matlab::LabResult::Ok => self.close_matlab(true),
            matlab::LabResult::Cancel => self.close_matlab(false),
            matlab::LabResult::Redraw => {}
            matlab::LabResult::None => return,
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn frame(&self) -> Vec<[u8; 4]> {
        let mut px = self.ws.draw();
        if let Some(lab) = &self.matlab {
            // The lab takes the whole screen: the workspace is not drawn around or under it (real
            // Bryce, oldcanyon: black outside the lab's 640x476). REBORN_LAB_OVERWS keeps it.
            if !reborn_core::envflag::flag("REBORN_LAB_OVERWS") {
                px.fill([0, 0, 0, 255]);
            }
            lab.draw(&mut px, ws_w(), ws_h(), lab_x(), lab_y(), &|p, x, y, s, c| text(p, x, y, s, c), &|p, r, s, f, size, argb, flags| self.ws.ftext(p, r, s, f, size, argb, flags));
        }
        // The chiclet a popup hangs off wears a white frame while the popup is up: 10 x 10, one
        // pixel wide, 2 px inside the chiclet's corner (real/attr and real/fam, s2 against s1:
        // those 36 pixels are all that changes outside the popup and its shadow, pointer parked
        // away). REBORN_CHIC_NOFRAME: none.
        let frame = |px: &mut [[u8; 4]], name: &str| {
            if reborn_core::envflag::flag("REBORN_CHIC_NOFRAME") {
                return;
            }
            if let Some(c) = self.ws.chiclets.iter().find(|c| c.0 == name) {
                for i in 0..10 {
                    for (x, y) in [(c.1 + 2 + i, c.2 + 2), (c.1 + 2 + i, c.2 + 11), (c.1 + 2, c.2 + 2 + i), (c.1 + 11, c.2 + 2 + i)] {
                        if x >= 0 && y >= 0 && x < ws_w() as i32 && y < ws_h() as i32 {
                            px[y as usize * ws_w() + x as usize] = [255, 255, 255, 255];
                        }
                    }
                }
            }
        };
        if let Some((f, x, y)) = &self.family {
            frame(&mut px, "family");
            drop_shadow(&self.bryce, &mut px, ws_w(), ws_h(), (*x, *y, family::W, family::H));
            f.draw(&mut px, ws_w(), ws_h(), *x, *y, &|p, r, s, f, size, argb, flags| self.ws.ftext(p, r, s, f, size, argb, flags));
        }
        if let Some(a) = &self.attrs {
            if ATTR_AT.lock().is_ok_and(|g| g.is_some()) {
                frame(&mut px, "attr");
            }
            drop_shadow(&self.bryce, &mut px, ws_w(), ws_h(), (attr_x(), attr_y(), attrs::W, attrs::H));
            a.draw(&mut px, ws_w(), ws_h(), attr_x(), attr_y(), &|p, x, y, s, c| text(p, x, y, s, c), &|p, r, s, f, size, argb, flags| self.ws.ftext(p, r, s, f, size, argb, flags));
        }
        if let Some(ed) = &self.tedit {
            // Like the lab, the editor takes the whole screen (real oldcanyon capture: black
            // around it). REBORN_TEDIT_OVERWS keeps the workspace.
            if !reborn_core::envflag::flag("REBORN_TEDIT_OVERWS") {
                px.fill([0, 0, 0, 255]);
            }
            ed.draw(&mut px, ws_w(), ws_h(), lab_x(), lab_y(), &|p, x, y, s, c| text(p, x, y, s, c), &|p, r, s, f, size, argb, flags| self.ws.ftext(p, r, s, f, size, argb, flags));
        }
        if let Some((name, img)) = &self.picture {
            // Open Image: the picture in its own window, scaled down to fit.
            let k = ((ws_w() as f32 - 40.0) / img.w as f32).min((ws_h() as f32 - 60.0) / img.h as f32).min(1.0);
            let (w, h) = (((img.w as f32 * k) as i32).max(1), ((img.h as f32 * k) as i32).max(1));
            let (x0, y0) = ((ws_w() as i32 - w) / 2, (ws_h() as i32 - h) / 2 + 8);
            for y in (y0 - 18).max(0)..(y0 + h + 1).min(ws_h() as i32) {
                for x in (x0 - 1).max(0)..(x0 + w + 1).min(ws_w() as i32) {
                    px[y as usize * ws_w() + x as usize] = if y < y0 { [92, 96, 110, 255] } else { [0, 0, 0, 255] };
                }
            }
            text(&mut px, x0 + 4, y0 - 13, &format!("{name}  {}x{}", img.w, img.h), [255, 255, 255, 255]);
            for y in 0..h {
                for x in 0..w {
                    let s = img.px[((y as f32 / k) as usize).min(img.h - 1) * img.w + ((x as f32 / k) as usize).min(img.w - 1)];
                    let (dx, dy) = (x0 + x, y0 + y);
                    if dx >= 0 && dy >= 0 && (dx as usize) < ws_w() && (dy as usize) < ws_h() {
                        px[dy as usize * ws_w() + dx as usize] = [s[0], s[1], s[2], 255];
                    }
                }
            }
        }
        if let Some(d) = &self.dte {
            // Like the lab, the editor has the screen to itself: real shows black around it,
            // with no trace of the lab's time strip below (real/dtef s3). REBORN_DTE_OVERWS
            // keeps what is underneath.
            if !reborn_core::envflag::flag("REBORN_DTE_OVERWS") {
                px.fill([0, 0, 0, 255]);
            }
            d.draw(&mut px, ws_w(), ws_h(), (ws_w() as i32 - dte::W) / 2, (ws_h() as i32 - dte::H) / 2, &|p, x, y, s, c| text(p, x, y, s, c), &|p, r, s, f, size, argb, flags| self.ws.ftext(p, r, s, f, size, argb, flags));
        }
        if let Some(pe) = &self.pictedit {
            // The Pictures window has the screen to itself, black around it (real/prims1 s7).
            // REBORN_PE_OVERWS keeps what is underneath, as before.
            if !reborn_core::envflag::flag("REBORN_PE_OVERWS") {
                px.fill([0, 0, 0, 255]);
            }
            pe.draw(&mut px, ws_w(), ws_h(), (ws_w() as i32 - pictedit::W) / 2, (ws_h() as i32 - pictedit::H) / 2, &|p, x, y, s, c| text(p, x, y, s, c), &|p, r, s, f, size, argb, flags| self.ws.ftext(p, r, s, f, size, argb, flags));
        }
        if let Some((_, q)) = &self.qtex {
            q.draw(&mut px, ws_w(), ws_h(), (ws_w() as i32 - qtex::W) / 2, (ws_h() as i32 - qtex::H) / 2, &|p, x, y, s, c| text(p, x, y, s, c));
        }
        if let Some((_, lab)) = &self.lightlab {
            // Centred, odd sizes rounding to the right and down (real 239 x 175 lab at (521, 425)).
            let (lx, ly) = ((ws_w() as i32 - lab.w + 1) / 2, (ws_h() as i32 - lab.h + 1) / 2);
            drop_shadow(&self.bryce, &mut px, ws_w(), ws_h(), (lx, ly, lab.w, lab.h));
            lab.draw(&mut px, ws_w(), ws_h(), lx, ly, &|p, x, y, s, c| text(p, x, y, s, c));
        }
        if let Some(tr) = &self.timeroom {
            let tracks = self.tr_tracks();
            tr.draw(&mut px, ws_w(), ws_h(), (ws_w() as i32 - timeroom::W) / 2, (ws_h() as i32 - timeroom::H) / 2, &tracks, self.selected, self.time, self.anim[1] as f64, &|p, x, y, s, c| text(p, x, y, s, c), &|p, r, s, f, size, argb, flags| self.ws.ftext(p, r, s, f, size, argb, flags));
        }
        // The file chooser goes over any dialog (a library's Import opens it over the library).
        let browse_over = self.form.is_some();
        if let (Some((_, b)), false) = (&self.browse, browse_over) {
            b.draw(&mut px, ws_w(), ws_h(), (ws_w() as i32 - browser::W) / 2, (ws_h() as i32 - browser::H) / 2, &|p, x, y, s, c| text(p, x, y, s, c));
        }
        for (cmd, f) in self.form_under.iter().chain(self.form.iter()) {
            let (x, y) = self.form_xy(cmd, f.w, f.h);
            // Real Animation Setup casts the same drop shadow as the labs (REBORN_FORM_OLD: none).
            if !reborn_core::envflag::flag("REBORN_FORM_OLD") {
                drop_shadow(&self.bryce, &mut px, ws_w(), ws_h(), (x, y, f.w, f.h));
            }
            f.draw_with(&mut px, ws_w(), ws_h(), x, y, &|p, x, y, s, c| text(p, x, y, s, c), Some(&|p, r, s, f, size, argb, flags| self.ws.ftext(p, r, s, f, size, argb, flags)));
        }
        if let (Some((_, b)), true) = (&self.browse, browse_over) {
            b.draw(&mut px, ws_w(), ws_h(), (ws_w() as i32 - browser::W) / 2, (ws_h() as i32 - browser::H) / 2, &|p, x, y, s, c| text(p, x, y, s, c));
        }
        if let Some((_, items, x, y)) = &self.popup.as_ref().filter(|_| native_popup()) {
            // Native menu look (real Animation Setup "Current" menu, wine): flat 212,208,200,
            // 19 px rows, black unsmoothed text 19 px in with caps row + 5 .. + 12, a tick at
            // (6..12, 5..11) on the current item; the hovered row in the selection navy.
            // A submenu is drawn the same way beside its row, which stays lit while it is open
            // (real/sp6 s9).
            let prect = self.popup_rect(items, *x, *y);
            let mut menus: Vec<(&Vec<String>, (i32, i32, i32, i32), Option<usize>, bool)> = vec![(items, prect, self.popup_sub.as_ref().map(|s| s.0), false)];
            if let Some((row, sub)) = &self.popup_sub {
                menus.push((sub, self.popup_sub_rect(prect, *row, sub), None, true));
            }
            for (items, (x0, y0, w, h), held, child) in menus {
            // Separators ("-") and disabled items ("!") take no highlight.
            let hover = {
                let (cx, cy) = self.ws_cursor();
                (cx >= x0 && cx < x0 + w && cy >= y0 && cy < y0 + h).then(|| ((cy - y0) / 19) as usize).filter(|&k| items.get(k).is_some_and(|s| s != "-" && !s.starts_with('!'))).or(held)
            };
            for yy in y0.max(0)..(y0 + h).min(ws_h() as i32) {
                for xx in x0.max(0)..(x0 + w).min(ws_w() as i32) {
                    let on = hover == Some(((yy - y0) / 19) as usize);
                    px[yy as usize * ws_w() + xx as usize] = if on { [10, 36, 106, 255] } else { [212, 208, 200, 255] };
                }
            }
            const TICK: [&[i32]; 7] = [&[6], &[5, 6], &[0, 4, 5, 6], &[0, 1, 3, 4, 5], &[0, 1, 2, 3, 4], &[1, 2, 3], &[2]];
            for (k, it) in items.iter().enumerate() {
                let ry = y0 + 19 * k as i32;
                if it == "-" {
                    // A separator row: a 128 grey line at +8 and a white one at +9, full width.
                    for (dy, c) in [(8, [128u8, 128, 128, 255]), (9, [255, 255, 255, 255])] {
                        let yy = ry + dy;
                        if yy >= 0 && (yy as usize) < ws_h() {
                            for xx in x0.max(0)..(x0 + w).min(ws_w() as i32) {
                                px[yy as usize * ws_w() + xx as usize] = c;
                            }
                        }
                    }
                    continue;
                }
                let disabled = it.starts_with('!');
                let it = it.trim_start_matches('!');
                let arrow = it.ends_with('>');
                let it = it.trim_end_matches('>');
                let c: u32 = if hover == Some(k) { 0xffff_ffff } else if disabled { 0xff80_8080 } else { 0xff00_0000 };
                // The submenu arrow: 1, 2, 3, 4, 3, 2, 1 pixels from 11 in from the right edge,
                // rows + 6 .. + 12 (real/sp6 s7).
                if arrow {
                    for (dy, n) in [1, 2, 3, 4, 3, 2, 1].into_iter().enumerate() {
                        for dx in 0..n {
                            let (xx, yy) = (x0 + w - 11 + dx, ry + 6 + dy as i32);
                            if xx >= 0 && yy >= 0 && (xx as usize) < ws_w() && (yy as usize) < ws_h() {
                                px[yy as usize * ws_w() + xx as usize] = [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255];
                            }
                        }
                    }
                }
                if !child && self.popup_ticks.contains(&k) {
                    for (dy, xs) in TICK.iter().enumerate() {
                        for dx in xs.iter() {
                            let (xx, yy) = (x0 + 6 + dx, ry + 5 + dy as i32);
                            if xx >= 0 && yy >= 0 && (xx as usize) < ws_w() && (yy as usize) < ws_h() {
                                px[yy as usize * ws_w() + xx as usize] = [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255];
                            }
                        }
                    }
                }
                // "&" marks the access key: dropped from the text, the next letter underlined
                // (real "Edit Sky&Fog..." reads "Edit SkyFog..." with the F underlined).
                let (shown, ul) = match it.find('&') {
                    Some(i) => (format!("{}{}", &it[..i], &it[i + 1..]), Some(i)),
                    None => (it.to_string(), None),
                };
                if disabled {
                    // Embossed: a white copy 1 px right and down under the grey text.
                    self.ws.ftext(&mut px, [x0 + 20, ry + 6, x0 + w + 1, ry + 22], &shown, "helvetica", POPUP_SIZE, 0xffff_ffff, 0);
                }
                if !self.ws.ftext(&mut px, [x0 + 19, ry + 5, x0 + w, ry + 21], &shown, "helvetica", POPUP_SIZE, c, 0) {
                    text(&mut px, x0 + 19, ry + 5, &shown, [0, 0, 0, 255]);
                }
                if let (Some(i), Some(f)) = (ul, self.ws.fonts.get("helvetica")) {
                    let a = x0 + 19 + f.width(&shown[..i], POPUP_SIZE).round() as i32;
                    let b = a + f.width(&shown[i..i + 1], POPUP_SIZE).round() as i32;
                    let yy = ry + 15;
                    if yy >= 0 && (yy as usize) < ws_h() {
                        for xx in a.max(0)..b.min(ws_w() as i32) {
                            px[yy as usize * ws_w() + xx as usize] = [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255];
                        }
                    }
                }
            }
            }
        } else if let Some((_, items, x, y)) = &self.popup {
            let (x0, y0, w) = popup_box(items, *x, *y);
            let h = items.len() as i32 * 12 + 6;
            for yy in y0.max(0)..(y0 + h).min(ws_h() as i32) {
                for xx in x0.max(0)..(x0 + w).min(ws_w() as i32) {
                    let edge = yy == y0 || xx == x0 || yy == y0 + h - 1 || xx == x0 + w - 1;
                    px[yy as usize * ws_w() + xx as usize] = if edge { [0, 0, 0, 255] } else { [236, 233, 226, 255] };
                }
            }
            for (k, it) in items.iter().enumerate() {
                text(&mut px, x0 + 6, y0 + 5 + k as i32 * 12, it, [0, 0, 0, 255]);
            }
        }
        if let Some(msg) = &self.overlay {
            self.draw_overlay(&mut px, msg);
        }
        px
    }

    /// Help / About / Page Setup panels. About shows Bryce's splash art from the user's install.
    fn draw_overlay(&self, px: &mut [[u8; 4]], msg: &str) {
        let splash = if msg.starts_with("ABOUT") {
            reborn_core::ui::UiFile::load(&self.bryce.join("Data").join("splashscreen.dat")).ok().and_then(|u| u.largest_image().cloned())
        } else {
            None
        };
        let lines: Vec<&str> = msg.lines().collect();
        let tw = lines.iter().map(|l| l.len()).max().unwrap_or(0) as i32 * 8 + 24;
        let (iw, ih) = splash.as_ref().map_or((0, 0), |i| (i.w as i32, i.h as i32));
        let w = tw.max(iw + 16).min(ws_w() as i32 - 8);
        let h = ih + lines.len() as i32 * 12 + 24;
        let (x0, y0) = ((ws_w() as i32 - w) / 2, (ws_h() as i32 - h) / 2);
        for y in y0.max(0)..(y0 + h).min(ws_h() as i32) {
            for x in x0.max(0)..(x0 + w).min(ws_w() as i32) {
                let edge = y == y0 || x == x0 || y == y0 + h - 1 || x == x0 + w - 1;
                px[y as usize * ws_w() + x as usize] = if edge { [0, 0, 0, 255] } else { [214, 210, 200, 255] };
            }
        }
        if let Some(img) = &splash {
            reborn_core::ui::blit(px, ws_w(), ws_h(), img, x0 + (w - iw) / 2, y0 + 8);
        }
        for (k, l) in lines.iter().enumerate() {
            text(px, x0 + 12, y0 + ih + 14 + k as i32 * 12, l, [0, 0, 0, 255]);
        }
    }

    fn render_doc(&mut self) {
        // A scene loaded here may open on its kept (black) picture: see `load_scene`.
        let opened = self.scene_data.is_none();
        if opened {
            self.load_scene();
        }
        self.drop_hires();
        self.stale = opened && self.stale;
        if !opened {
            JUST_OPENED.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        self.update_doc();
    }

    /// Whether a render fills the view area at the window's resolution (user request: the
    /// render "to match the full window at full resolution", the original's quality with more
    /// pixels). The original renders at the document's render resolution, centred on the paper;
    /// that stays for snapshots, REBORN_SCREEN, the modern interface and REBORN_RENDER_DOCRES.
    fn hires_on(&self) -> bool {
        !self.stale && FILL_AREA.load(std::sync::atomic::Ordering::Relaxed) && !modern() && self.window.is_some() && !reborn_core::envflag::flag("REBORN_RENDER_DOCRES")
    }

    /// The view area in window pixels.
    fn hires_size(&self) -> Option<(usize, usize)> {
        let k = pixel_scale(self.window.as_ref()?);
        let l = lay();
        Some(((l.aw as f64 * k).round() as usize, (l.ah as f64 * k).round() as usize))
    }

    fn drop_hires(&mut self) {
        if self.hires.is_some() || self.hires_rx.is_some() {
            self.hires = None;
            self.hires_rx = None;
            self.hires_gen += 1;
        }
        self.hires_due = None;
    }

    /// Start the full-window render on its own thread (the window stays live; the document-size
    /// render shows meanwhile). The same tracer and settings as the document render, at the view
    /// area's size in window pixels. The picture keeps the document's vertical framing and shows
    /// more to the sides where the area is wider than the document: the camera's 2D zoom is
    /// scaled by the ratio of the two aspects (and its 2D pan divided by it), since a ray's
    /// horizontal extent is fixed by the field of view and its vertical one divided by the aspect
    /// (Camera::ray64).
    fn start_hires(&mut self) {
        let Some((w, h)) = self.hires_size() else { return };
        if w < 16 || h < 16 || (self.hires_rx.is_some() && self.hires_want == (w, h)) {
            return;
        }
        let Some(vis) = self.visible_scene() else { return };
        let mut sc = vis.into_owned();
        let f = ((w as f32 / h as f32) / (self.doc_res.0.max(1) as f32 / self.doc_res.1.max(1) as f32)).max(1.0);
        let c = &mut sc.camera;
        c.zoom = (c.zoom.0 * f, c.zoom.1 * f);
        c.pan.0 /= f;
        if let Some(hi) = &mut c.hi {
            hi.zoom = (hi.zoom.0 * f as f64, hi.zoom.1 * f as f64);
            hi.pan.0 /= f as f64;
        }
        self.hires_gen += 1;
        let job = self.hires_gen;
        self.hires_want = (w, h);
        let (tx, rx) = std::sync::mpsc::channel();
        self.hires_rx = Some(rx);
        let depth = reborn_core::render::bryce_max_depth();
        // Its own worker threads: on the shared pool the window's own renders (the document-size
        // picture, the nano preview) queued behind this one and the window stopped answering.
        let threads = render_threads(self.prefs.render_share);
        std::thread::spawn(move || {
            let t0 = std::time::Instant::now();
            let run = || sc.render(&RenderSettings { width: w, height: h, aa: 1, max_depth: depth });
            let rgb = match reborn_core::rayon::ThreadPoolBuilder::new().num_threads(threads).build() {
                Ok(pool) => pool.install(run),
                Err(_) => run(),
            };
            if reborn_core::envflag::flag("REBORN_PROFILE") {
                eprintln!("full-window render {w}x{h} in {:?}", t0.elapsed());
            }
            let _ = tx.send((job, w, h, rgb));
        });
    }

    /// Take the full-window render when its job is done. True while one is still running.
    fn poll_hires(&mut self) -> bool {
        let Some(rx) = &self.hires_rx else { return false };
        match rx.try_recv() {
            Ok((job, w, h, rgb)) => {
                self.hires_rx = None;
                if job == self.hires_gen && self.rendered {
                    self.hires = Some((w, h, rgb.chunks_exact(3).map(|c| (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32).collect()));
                    self.refresh();
                }
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => {
                self.hires_rx = None;
                false
            }
        }
    }

    /// Classic interface: fit the frame (and so every palette's place) to the window. Done
    /// before each mouse event as well as each redraw: at launch the full-screen window took mouse
    /// moves and clicks before its first redraw, and they were hit-tested against the default
    /// 1024 x 768 layout, so they missed (live test: play did nothing until something redrew).
    /// REBORN_LAYOUT_ONDRAW: only on redraw, as before.
    fn sync_layout(&mut self, window: &Window) -> (f64, usize, (usize, usize)) {
        let size = window.inner_size();
        let k = pixel_scale(window);
        *VIEW.lock().unwrap() = (k, 0.0, 0.0);
        native_menu::track_client(window.inner_position().map(|p| p.y).unwrap_or(0), k);
        let off = native_menu::offset().max(0) as usize;
        let want = (((size.width as f64 / k).ceil() as usize).max(1), ((size.height as f64 / k).ceil() as usize).max(1) + off);
        if (lay().sw, lay().sh) != want {
            set_layout(Some(want), None);
            self.ws.relayout();
            // The selection's attribute buttons (A, M, ...) are placed with the document: after the
            // switch from the modern window to the full screen they stayed where the window had them
            // (live test, F11 with a sphere selected). REBORN_RELAYOUT_NODOC: palettes only.
            if !reborn_core::envflag::flag("REBORN_RELAYOUT_NODOC") {
                self.update_doc();
            }
        }
        (k, off, want)
    }

    fn redraw(&mut self) {
        // The frame buffer is the window itself (the original fills the screen and centres its
        // workspace); on a high-DPI display each interface pixel covers k×k device pixels.
        let Some(window) = self.window.clone() else { return };
        let size = window.inner_size();
        if modern() {
            self.redraw_modern(&window);
            return;
        }
        let (k, off, want) = self.sync_layout(&window);
        let t0 = std::time::Instant::now();
        let mut frame = self.frame();
        // Where the frame shows the full-window render's key colour, the render itself goes: the
        // frame gets the render's colour there (so what is drawn over it scales against the
        // picture) and those window pixels are set from the render after the scale-out.
        let l = lay();
        let (ax, ay) = ((l.ox + 140).max(0) as usize, (l.oy + 80).max(0) as usize);
        let mut mask: Vec<bool> = Vec::new();
        if let Some((hw, hh, hp)) = self.hires.as_ref().filter(|_| self.rendered) {
            mask = vec![false; frame.len()];
            for y in ay..(ay + l.ah).min(want.1) {
                for x in ax..(ax + l.aw).min(want.0) {
                    let i = y * want.0 + x;
                    if frame[i] == HIRES_KEY {
                        mask[i] = true;
                        let (hx, hy) = ((((x - ax) as f64 + 0.5) * k) as usize, (((y - ay) as f64 + 0.5) * k) as usize);
                        let c = hp[hy.min(hh - 1) * hw + hx.min(hw - 1)];
                        frame[i] = [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255];
                    }
                }
            }
        }
        let t1 = t0.elapsed();
        let Some(surface) = &mut self.surface else { return };
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        surface.resize(w, h).ok();
        let Ok(mut buf) = surface.buffer_mut() else { return };
        let (ww, wh) = (size.width as usize, size.height as usize);
        let (fw, fh) = want;
        if k.fract() == 0.0 {
            let k = k as usize;
            for y in 0..wh {
                let sy = (y / k + off).min(fh - 1);
                for x in 0..ww {
                    let p = frame[sy * fw + (x / k).min(fw - 1)];
                    buf[y * ww + x] = (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
                }
            }
        } else {
            scale_frame(&frame, fw, fh, off, &mut buf, ww, k);
        }
        if let Some((hw, hh, hp)) = self.hires.as_ref().filter(|_| !mask.is_empty()) {
            let (x0, y0) = ((ax as f64 * k).round() as i64, ((ay as f64 - off as f64) * k).round() as i64);
            for hy in 0..*hh {
                let y = y0 + hy as i64;
                if y < 0 || y as usize >= wh {
                    continue;
                }
                let sy = ((y as f64 / k) as usize + off).min(fh - 1);
                for hx in 0..*hw {
                    let x = x0 + hx as i64;
                    if x < 0 || x as usize >= ww {
                        continue;
                    }
                    if mask[sy * fw + ((x as f64 / k) as usize).min(fw - 1)] {
                        buf[y as usize * ww + x as usize] = hp[hy * hw + hx];
                    }
                }
            }
        }
        let t2 = t0.elapsed();
        buf.present().ok();
        // REBORN_PROFILE: per-frame timings (frame composition, scale-out, present) on stderr.
        if reborn_core::envflag::flag("REBORN_PROFILE") {
            eprintln!("frame {:?} scale {:?} present {:?} k {k} frame {}x{}", t1, t2 - t1, t0.elapsed() - t2, want.0, want.1);
        }
    }
}

thread_local! {
    /// The newest cursor move held back during a drag (see window_event), and whether it is being handled now.
    static PENDING_MOVE: std::cell::RefCell<Option<(WindowId, WindowEvent)>> = const { std::cell::RefCell::new(None) };
    static REPLAYING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl App {
    /// Handle the cursor move held back during a drag, if any.
    fn flush_move(&mut self) {
        if let Some((id, ev)) = PENDING_MOVE.with(|p| p.borrow_mut().take()) {
            REPLAYING.with(|r| r.set(true));
            self.handle_event(id, ev);
            REPLAYING.with(|r| r.set(false));
        }
    }

    /// Modern interface: the workspace frame scaled to fit the window (whole multiples stay
    /// sharp; in between, bilinear), centred on a dark neutral surround.
    fn redraw_modern(&mut self, window: &Window) {
        let size = window.inner_size();
        if (lay().sw, lay().sh) != (lay().aw + 160, lay().ah + 118) {
            set_layout(None, None);
            self.ws.relayout();
            if !reborn_core::envflag::flag("REBORN_RELAYOUT_NODOC") {
                self.update_doc();
            }
        }
        let (fw, fh) = (ws_w(), ws_h());
        let (ww, wh) = (size.width as usize, size.height as usize);
        let mut k = (ww as f64 / fw as f64).min(wh as f64 / fh as f64).max(0.05);
        if (k - k.round()).abs() < 0.04 && k >= 1.0 {
            k = k.round();
        }
        let (dx, dy) = (((ww as f64 - fw as f64 * k) / 2.0).floor(), ((wh as f64 - fh as f64 * k) / 2.0).floor());
        *VIEW.lock().unwrap() = (k, dx, dy);
        let frame = self.frame();
        let Some(surface) = &mut self.surface else { return };
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        surface.resize(w, h).ok();
        let Ok(mut buf) = surface.buffer_mut() else { return };
        const SURROUND: u32 = 0x1f2023;
        let sharp = k.fract() == 0.0;
        for y in 0..wh {
            let fy = (y as f64 + 0.5 - dy) / k - 0.5;
            for x in 0..ww {
                let fx = (x as f64 + 0.5 - dx) / k - 0.5;
                if fx < -0.5 || fy < -0.5 || fx > fw as f64 - 0.5 || fy > fh as f64 - 0.5 {
                    buf[y * ww + x] = SURROUND;
                    continue;
                }
                let p = if sharp {
                    let q = frame[((fy + 0.5) as usize).min(fh - 1) * fw + ((fx + 0.5) as usize).min(fw - 1)];
                    [q[0] as f64, q[1] as f64, q[2] as f64]
                } else {
                    let (x0, y0) = (fx.floor().max(0.0) as usize, fy.floor().max(0.0) as usize);
                    let (x1, y1) = ((x0 + 1).min(fw - 1), (y0 + 1).min(fh - 1));
                    let (tx, ty) = ((fx - x0 as f64).clamp(0.0, 1.0), (fy - y0 as f64).clamp(0.0, 1.0));
                    let g = |xx: usize, yy: usize| frame[yy * fw + xx];
                    let mut o = [0.0; 3];
                    for (c, v) in o.iter_mut().enumerate() {
                        let a = g(x0, y0)[c] as f64 * (1.0 - tx) + g(x1, y0)[c] as f64 * tx;
                        let b = g(x0, y1)[c] as f64 * (1.0 - tx) + g(x1, y1)[c] as f64 * tx;
                        *v = a * (1.0 - ty) + b * ty;
                    }
                    o
                };
                buf[y * ww + x] = (p[0].round() as u32) << 16 | (p[1].round() as u32) << 8 | p[2].round() as u32;
            }
        }
        buf.present().ok();
    }

    /// Alt+Enter: switch the classic interface between a normal maximized window and the whole
    /// screen with no title bar, as the original ran (saved as a preference).
    fn toggle_fullscreen(&mut self) {
        if modern() {
            return;
        }
        self.prefs.fullscreen = !self.prefs.fullscreen;
        if std::env::var("REBORN_SNAPSHOT").is_err() {
            self.prefs.save();
        }
        if let Some(win) = self.window.clone() {
            if self.prefs.fullscreen {
                win.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
            } else {
                win.set_fullscreen(None);
                win.set_maximized(true);
            }
            win.request_redraw();
        }
    }

    /// F11: switch between the classic and the modern interface (saved as a preference).
    fn toggle_modern(&mut self) {
        let on = !modern();
        MODERN.store(on, std::sync::atomic::Ordering::Relaxed);
        self.prefs.modern_ui = on;
        if std::env::var("REBORN_SNAPSHOT").is_err() {
            self.prefs.save();
        }
        if let Some(win) = self.window.clone() {
            let top = win.inner_position().map(|p| p.y).unwrap_or(0);
            native_menu::set_shown(false, top);
            if on {
                win.set_fullscreen(None);
                let _ = win.request_inner_size(LogicalSize::new((lay().aw + 160) as f64, (lay().ah + 118) as f64));
                let top = win.inner_position().map(|p| p.y).unwrap_or(0);
                native_menu::set_shown(true, top);
            } else if std::env::var_os("REBORN_SCREEN").is_none() {
                if classic_fullscreen(&self.prefs) {
                    win.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
                } else {
                    win.set_maximized(true);
                }
            }
            native_menu::OFFSET.store(0, std::sync::atomic::Ordering::Relaxed);
            set_layout(None, None);
            self.ws.relayout();
            if !reborn_core::envflag::flag("REBORN_RELAYOUT_NODOC") {
                self.update_doc();
            }
            win.request_redraw();
        }
    }
}

/// Wakes the event loop from the native menu's callback.
static PROXY: std::sync::OnceLock<std::sync::Mutex<winit::event_loop::EventLoopProxy<()>>> = std::sync::OnceLock::new();

impl App {
    /// An option popup just opened: in an interactive run on Windows it is the system's own
    /// menu, as in real Bryce, 3 px right of and below the click (real/opt_view etc.). Scripted
    /// runs and REBORN_DRAWNPOPUP keep the drawn look (docs/ui.md, Popup menus).
    fn native_popup(&mut self) {
        let drawn = reborn_core::envflag::flag("REBORN_DRAWNPOPUP") || reborn_core::envflag::flag("REBORN_SCRIPT") || reborn_core::envflag::flag("REBORN_SNAPSHOT");
        if drawn || !native_menu::active() {
            return;
        }
        let Some((owner, items, _, _)) = self.popup.clone() else { return };
        let ticks = self.popup_ticks.clone();
        let k = self.window.as_ref().map_or(1.0, |w| w.scale_factor()).max(1.0) * 3.0;
        let (x, y) = (self.cursor.0 + k, self.cursor.1 + k);
        self.popup = None;
        if let Some(w) = &self.window {
            w.request_redraw();
        }
        match native_menu::popup(&items, &ticks, x, y).and_then(|i| items.get(i).cloned()) {
            Some(item) => self.popup_choose(&owner, item.trim_start_matches('!')),
            None => self.popup_ticks.clear(),
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Run commands chosen in the native menu bar.
    fn native_commands(&mut self, el: &ActiveEventLoop) {
        let cmds = native_menu::take_pending();
        if cmds.is_empty() {
            return;
        }
        for c in cmds {
            self.command(el, &c);
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

impl App {
    fn idle(&mut self, el: &ActiveEventLoop) {
        use winit::event_loop::ControlFlow;
        self.flush_move();
        self.native_commands(el);
        if let Some((name, t, x, y)) = self.plane_hold.clone() {
            let due = Self::plane_hold_due(t);
            if due <= std::time::Instant::now() {
                self.plane_hold = None;
                self.plane_menu_icon = self.ws.pressed;
                self.plane_menu(&name, x, y);
            } else {
                el.set_control_flow(ControlFlow::WaitUntil(due));
            }
        }
        self.native_popup();
        if self.plane_menu_icon.is_some() && !self.popup.as_ref().is_some_and(|p| p.0.starts_with("plane kind ")) {
            if self.ws.pressed == self.plane_menu_icon {
                self.ws.pressed = None;
            }
            self.plane_menu_icon = None;
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
        if let Some((start, _)) = self.flyaround {
            // One turn every 12 seconds.
            let a = start.elapsed().as_secs_f32() * std::f32::consts::TAU / 12.0;
            self.flyaround = Some((start, a));
            self.update_doc();
            if let Some(w) = &self.window {
                w.request_redraw();
            }
            el.set_control_flow(ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(40)));
            return;
        }
        if self.timeroom.as_mut().is_some_and(|t| t.panning()) {
            // The Motion Lab's "pan" button held: the preview moves while it is down.
            if self.timeroom.as_mut().is_some_and(|t| t.tick()) {
                self.tr_wire();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            el.set_control_flow(ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(40)));
            return;
        }
        if let Some((start, t0)) = self.playing {
            let mut t = t0 + start.elapsed().as_secs_f64();
            // Repeat starts over at the end, Pendulum turns back and forth; Once stops.
            // REBORN_PLAY_ONCE: always once, as before.
            let d = (self.anim[0] as f64).max(1e-6);
            if t >= d && self.play_mode > 0 && !reborn_core::envflag::flag("REBORN_PLAY_ONCE") {
                t = if self.play_mode == 1 { t % d } else { let u = t % (2.0 * d); if u > d { 2.0 * d - u } else { u } };
            }
            if t >= self.anim[0] as f64 {
                self.playing = None;
                self.set_time(self.anim[0] as f64);
                let end = self.time;
                if let Some(tr) = &mut self.timeroom {
                    tr.follow(end);
                }
                if self.timeroom.is_some() {
                    self.tr_wire();
                }
                el.set_control_flow(ControlFlow::Wait);
                return;
            }
            self.set_time(t);
            if let Some(tr) = &mut self.timeroom {
                tr.follow(t);
            }
            if self.timeroom.is_some() {
                self.tr_wire();
            }
            let frame = std::time::Duration::from_secs_f64(1.0 / self.anim[1].max(1.0) as f64);
            el.set_control_flow(ControlFlow::WaitUntil(std::time::Instant::now() + frame));
        } else if self.ws.hover_pulses() && self.ws.hover_since.is_some() && !reborn_core::envflag::flag("REBORN_HOVER_STILL") {
            // The highlight under the cursor pulses (Workspace::hover_weight): one step every 51 ms.
            if self.ws.hover_since.is_some_and(|t| t.elapsed().as_millis() > 850) {
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            el.set_control_flow(ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(51)));
        } else if self.attrs.is_some() && !reborn_core::envflag::flag("REBORN_ATTR_OLDSEL") {
            // The caret after the selected name blinks (attrs.rs).
            if let Some(w) = &self.window {
                w.request_redraw();
            }
            el.set_control_flow(ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(265)));
        } else {
            el.set_control_flow(ControlFlow::Wait);
        }
    }
}

impl App {
    /// The pointer turned out to be absolute: it is shown again and left where it is, and this
    /// and later camera drags follow its positions without putting it back. Putting it back
    /// does not hold with such a pointer (its next report is its true place again, the whole
    /// way from the press point), which is what made the camera race.
    fn absolute_pointer(&mut self) {
        self.abs_pointer = true;
        self.cam_raw_seen = false;
        self.cam_prewarp = None;
        if self.cam_anchor.take().is_some() {
            if let Some(w) = &self.window {
                w.set_cursor_visible(true);
            }
        }
        if let Some((k, _)) = self.drag {
            self.drag = Some((k, self.ws_cursor()));
        }
        eprintln!("bryce-reborn: absolute pointer, camera drags follow its position");
    }
}

impl ApplicationHandler for App {
    fn user_event(&mut self, el: &ActiveEventLoop, _: ()) {
        self.native_commands(el);
    }

    /// While the pointer is hidden and held at the press point for a camera-control drag, the
    /// drag takes the mouse's own movement. The pointer's positions cannot serve: a position
    /// reported after the pointer was put back but read before it is still measured from the
    /// press point, so one movement was counted several times and the camera raced (user
    /// report). The original polls the pointer in its own loop (0x407490) and has no such
    /// queue. REBORN_CAMCTL_POSDELTA: the pointer's positions, as before.
    fn device_event(&mut self, _: &ActiveEventLoop, _: winit::event::DeviceId, ev: winit::event::DeviceEvent) {
        let winit::event::DeviceEvent::MouseMotion { delta } = ev else { return };
        if self.cam_anchor.is_none() || reborn_core::envflag::flag("REBORN_CAMCTL_POSDELTA") {
            return;
        }
        let Some(((pi, ei), _)) = self.drag else { return };
        // An absolute pointer reports where it is on a 0..65535 screen, not how far it moved
        // (user's session, REBORN_CAMLOG: "3559,31651", "3585,31651", ...): no drag step is
        // that long, so the pointer is taken as absolute from here on.
        if delta.0 >= 0.0 && delta.1 >= 0.0 && (delta.0 > 1000.0 || delta.1 > 1000.0) {
            self.absolute_pointer();
            return;
        }
        self.cam_raw_seen = true;
        self.cam_raw = (self.cam_raw.0 + delta.0, self.cam_raw.1 + delta.1);
        let (dx, dy) = (self.cam_raw.0.trunc() as i32, self.cam_raw.1.trunc() as i32);
        if dx == 0 && dy == 0 {
            return;
        }
        self.cam_raw = (self.cam_raw.0 - dx as f64, self.cam_raw.1 - dy as f64);
        let name = self.ws.palettes[pi].ui.elements[ei].name.clone();
        if reborn_core::envflag::flag("REBORN_CAMLOG") {
            eprintln!("bryce-reborn: camera drag {name} {dx},{dy}");
        }
        let (dx, dy) = self.camera_zone(&name, dx, dy);
        self.drag_camera(&name, dx, dy);
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if QUIT_ASKED.load(std::sync::atomic::Ordering::Relaxed) {
            el.exit();
            return;
        }
        self.idle(el);
        if self.hires_due.is_some_and(|t| t <= std::time::Instant::now()) {
            self.hires_due = None;
            if self.rendered && self.hires_on() {
                self.start_hires();
            }
        }
        // A full-window render is running or about to start: look again shortly.
        if self.poll_hires() || self.hires_due.is_some() {
            el.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(40)));
        }
    }

    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        // Bryce takes over the whole screen (no title bar); REBORN_SCREEN=WxH opens a plain window
        // of that size instead.
        let attrs = Window::default_attributes().with_title("Bryce Reborn").with_inner_size(LogicalSize::new(ws_w() as f64, ws_h() as f64));
        let attrs = if std::env::var_os("REBORN_SCREEN").is_some() || modern() {
            attrs
        } else if classic_fullscreen(&self.prefs) {
            attrs.with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)))
        } else {
            attrs.with_maximized(true)
        };
        let window = Rc::new(el.create_window(attrs).expect("window"));
        {
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(h) = window.window_handle() {
                #[allow(irrefutable_let_patterns)]
                if let RawWindowHandle::Win32(w) = h.as_raw() {
                    native_menu::install(&self.ws.menus, w.hwnd.get());
                    if modern() {
                        native_menu::set_shown(true, window.inner_position().map(|p| p.y).unwrap_or(0));
                    }
                    if let Some(p) = PROXY.get() {
                        let p = p.lock().unwrap().clone();
                        native_menu::set_waker(move || {
                            p.send_event(()).ok();
                        });
                    }
                }
            }
        }
        if std::env::var_os("REBORN_SCREEN").is_none() && !reborn_core::envflag::flag("REBORN_NOFILL") {
            FILL_AREA.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let ctx = softbuffer::Context::new(window.clone()).expect("softbuffer");
        self.surface = Some(softbuffer::Surface::new(&ctx, window.clone()).expect("surface"));
        self.window = Some(window.clone());
        self.render_doc();
        window.request_redraw();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        self.handle_event(id, ev);
        if QUIT.with(|q| q.take()) {
            el.exit();
        }
    }
}

impl App {
    /// A window event, apart from the event loop so that a script can send one (`mouse:`): `QUIT`
    /// is set when the program is to end.
    fn handle_event(&mut self, id: WindowId, ev: WindowEvent) {
        // While an object, a palette control or a link is dragged, only the newest cursor position
        // is handled, once per pass of the event loop (about_to_wait, or before the next other
        // event): each move redraws the wireframe, and a fast mouse sends events quicker than
        // that, so the work queued up and dragging lagged further and further behind (user
        // report). Painting and the labs still see every move. REBORN_NOCOALESCE: every move.
        if matches!(ev, WindowEvent::CursorMoved { .. }) && !REPLAYING.with(|r| r.get()) && (self.obj_drag.is_some() || self.drag.is_some() || self.link_drag.is_some()) && !reborn_core::envflag::flag("REBORN_NOCOALESCE") {
            PENDING_MOVE.with(|p| *p.borrow_mut() = Some((id, ev)));
            return;
        }
        if !matches!(ev, WindowEvent::CursorMoved { .. }) {
            self.flush_move();
        }
        // The pointer hidden for a camera-control drag comes back when the button goes up or
        // the window loses the keyboard.
        if matches!(ev, WindowEvent::MouseInput { state: ElementState::Released, .. } | WindowEvent::Focused(false)) && self.cam_anchor.take().is_some() {
            if let Some(w) = &self.window {
                w.set_cursor_visible(true);
            }
        }
        if let (WindowEvent::CursorMoved { position, .. }, true) = (&ev, self.popup.is_some()) {
            let (cx, cy) = to_ws(position.x, position.y);
            self.popup_track(cx, cy);
        }
        if matches!(ev, WindowEvent::CursorMoved { .. } | WindowEvent::MouseInput { .. } | WindowEvent::Resized(_)) && !modern() && !reborn_core::envflag::flag("REBORN_LAYOUT_ONDRAW") {
            if let Some(w) = self.window.clone() {
                self.sync_layout(&w);
            }
        }
        match ev {
            // Closing the window is Quit: the original puts up the save question on a changed
            // document (real duck, Alt+F4: the same panel at the same place; Escape takes it
            // down, real/closebtn). With a dialog already up the window just closes, as
            // before. REBORN_CLOSE_NOPROMPT: always close at once.
            WindowEvent::CloseRequested if self.form.is_none() && !reborn_core::envflag::flag("REBORN_CLOSE_NOPROMPT") => self.command_here("quit"),
            WindowEvent::CloseRequested => QUIT.with(|q| q.set(true)),
            WindowEvent::RedrawRequested => self.redraw(),
            // Any press outside a dialog may change the document: it counts as changed again
            // (see `ask_save`). The guard only clears the mark; the press is handled below.
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } if self.form.is_none() && UNCHANGED.swap(false, std::sync::atomic::Ordering::Relaxed) && false => {}
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if self.dte.is_some() && self.popup.is_none() => {
                let (cx, cy) = self.ws_cursor();
                let alt = self.modifiers.alt_key();
                let r = self.dte.as_mut().unwrap().press(cx - (ws_w() as i32 - dte::W) / 2, cy - (ws_h() as i32 - dte::H) / 2, alt);
                // A blend-mode click asks for its menu: the native popup at the click.
                if let Some((owner, items, tick)) = self.dte.as_mut().and_then(|d| d.menu.take()) {
                    self.popup = Some((owner, items, cx, cy));
                    self.popup_ticks = vec![tick];
                }
                self.dte_result(r);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && self.dte.is_some() => {
                use winit::keyboard::{Key, NamedKey};
                let d = self.dte.as_mut().unwrap();
                let r = match &event.logical_key {
                    Key::Named(NamedKey::Escape) => matlab::LabResult::Cancel,
                    Key::Named(NamedKey::Enter) => d.key("", true, false),
                    Key::Named(NamedKey::Backspace) => d.key("", false, true),
                    _ => match &event.text {
                        Some(t) => d.key(t, false, false),
                        None => matlab::LabResult::None,
                    },
                };
                self.dte_result(r);
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } if self.lightlab.is_some() && self.browse.is_none() => {
                let (cx, cy) = self.ws_cursor();
                let lab = &mut self.lightlab.as_mut().unwrap().1;
                let (x, y) = ((ws_w() as i32 - lab.w + 1) / 2, (ws_h() as i32 - lab.h + 1) / 2);
                let r = if state == ElementState::Pressed { lab.press(cx - x, cy - y) } else { lab.release() };
                self.lightlab_result(r);
            }
            WindowEvent::CursorMoved { position, .. } if self.lightlab.is_some() => {
                self.cursor = (position.x, position.y);
                let (cx, _) = self.ws_cursor();
                let lab = &mut self.lightlab.as_mut().unwrap().1;
                let r = lab.motion(cx - (ws_w() as i32 - lab.w + 1) / 2);
                self.lightlab_result(r);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && self.lightlab.is_some() && self.browse.is_none() => {
                use winit::keyboard::{Key, NamedKey};
                let lab = &mut self.lightlab.as_mut().unwrap().1;
                let r = match &event.logical_key {
                    Key::Named(NamedKey::Escape) if lab.colordlg.is_none() => matlab::LabResult::Cancel,
                    Key::Named(NamedKey::Escape) => {
                        lab.colordlg = None;
                        matlab::LabResult::Redraw
                    }
                    Key::Named(NamedKey::Enter) if lab.colordlg.is_none() => matlab::LabResult::Ok,
                    Key::Named(NamedKey::Enter) => lab.key("", true, false),
                    Key::Named(NamedKey::Backspace) => lab.key("", false, true),
                    _ => match &event.text {
                        Some(t) => lab.key(t, false, false),
                        None => matlab::LabResult::None,
                    },
                };
                self.lightlab_result(r);
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } if self.timeroom.is_some() && self.browse.is_none() && self.form.is_none() => {
                if state == ElementState::Pressed {
                    let (cx, cy) = self.ws_cursor();
                    let tracks = self.tr_tracks();
                    let (sel, dur, alt) = (self.selected, self.anim[0] as f64, self.modifiers.alt_key());
                    let a = self.timeroom.as_mut().unwrap().press(cx - (ws_w() as i32 - timeroom::W) / 2, cy - (ws_h() as i32 - timeroom::H) / 2, &tracks, sel, dur, alt);
                    self.tr_action(a);
                } else {
                    let draft = self.timeroom.as_mut().unwrap().release_preview();
                    self.timeroom.as_mut().unwrap().release();
                    let t = self.time;
                    self.set_time(t);
                    if draft {
                        self.tr_wire();
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } if self.timeroom.is_some() => {
                self.cursor = (position.x, position.y);
                let (cx, cy) = self.ws_cursor();
                let (lx, ly) = (cx - (ws_w() as i32 - timeroom::W) / 2, cy - (ws_h() as i32 - timeroom::H) / 2);
                let tr = self.timeroom.as_mut().unwrap();
                let lit = tr.hover(lx, ly);
                let orbit = tr.hold_motion(lx, ly);
                let a = tr.motion(lx);
                if orbit {
                    self.tr_wire();
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
                if lit {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
                self.tr_action(a);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if self.browse.is_some() => {
                let (cx, cy) = self.ws_cursor();
                let r = self.browse.as_mut().unwrap().1.press(cx - (ws_w() as i32 - browser::W) / 2, cy - (ws_h() as i32 - browser::H) / 2);
                self.browse_result(r);
            }
            WindowEvent::MouseWheel { delta, .. } if self.browse.is_some() => {
                let rows = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => -y.round() as i32 * 3,
                    winit::event::MouseScrollDelta::PixelDelta(p) => -(p.y / 12.0) as i32,
                };
                self.browse.as_mut().unwrap().1.scroll(rows);
                self.browse_result(browser::BrowseResult::Redraw);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && self.browse.is_some() => {
                use winit::keyboard::{Key, NamedKey};
                let k = &event.logical_key;
                let is = |n: NamedKey| *k == Key::Named(n);
                let typed = event.text.as_deref().unwrap_or("").to_string();
                let r = self.browse.as_mut().unwrap().1.key(is(NamedKey::ArrowUp), is(NamedKey::ArrowDown), is(NamedKey::Enter), is(NamedKey::Escape), is(NamedKey::Backspace), &typed);
                self.browse_result(r);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } if self.flyaround.is_some() => {
                self.flyaround = None;
                self.update_doc();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } if self.picture.is_some() => {
                self.picture = None;
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if self.form.is_some() && self.popup.is_none() => {
                let (cx, cy) = self.ws_cursor();
                let (x, y) = {
                    let (cmd, f) = self.form.as_ref().unwrap();
                    self.form_xy(cmd, f.w, f.h)
                };
                let f = &mut self.form.as_mut().unwrap().1;
                let r = f.press(cx - x, cy - y);
                self.form_fired();
                self.lab_result(r);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && self.form.is_some() => {
                use winit::keyboard::{Key, NamedKey};
                let f = &mut self.form.as_mut().unwrap().1;
                let r = match &event.logical_key {
                    Key::Named(NamedKey::Escape) => matlab::LabResult::Cancel,
                    Key::Named(NamedKey::Enter) => f.key("", true, false, false),
                    Key::Named(NamedKey::Tab) => f.key("", false, true, false),
                    Key::Named(NamedKey::Backspace) => f.key("", false, false, true),
                    _ => match &event.text {
                        Some(t) => f.key(t, false, false, false),
                        None => matlab::LabResult::None,
                    },
                };
                self.lab_result(r);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } if self.overlay.is_some() => {
                self.overlay = None;
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } if self.family.as_ref().is_some_and(|f| f.0.is_picking()) => {
                self.cursor = (position.x, position.y);
                let (cx, cy) = self.ws_cursor();
                let (f, x, y) = self.family.as_mut().unwrap();
                let r = f.motion(cx - *x, cy - *y);
                self.family_result(r);
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } if self.family.as_ref().is_some_and(|f| f.0.is_picking()) => {
                let (cx, cy) = self.ws_cursor();
                let (f, x, y) = self.family.as_mut().unwrap();
                let r = f.release(cx - *x, cy - *y);
                self.family_result(r);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if self.family.is_some() => {
                let (cx, cy) = self.ws_cursor();
                let (f, x, y) = self.family.as_mut().unwrap();
                let r = f.press(cx - *x, cy - *y);
                self.family_result(r);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if self.attrs.is_some() => {
                let (cx, cy) = self.ws_cursor();
                let r = self.attrs.as_mut().unwrap().press(cx - attr_x(), cy - attr_y());
                self.lab_result(r);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && self.attrs.is_some() => {
                use winit::keyboard::{Key, NamedKey};
                let a = self.attrs.as_mut().unwrap();
                let r = match &event.logical_key {
                    Key::Named(NamedKey::Escape) => matlab::LabResult::Cancel,
                    Key::Named(NamedKey::Enter) => a.key("", true, false, false),
                    Key::Named(NamedKey::Tab) => a.key("", false, true, false),
                    Key::Named(NamedKey::Backspace) => a.key("", false, false, true),
                    _ => match &event.text {
                        Some(t) => a.key(t, false, false, false),
                        None => matlab::LabResult::None,
                    },
                };
                self.lab_result(r);
            }
            WindowEvent::CursorMoved { position, .. } if self.tedit.is_some() => {
                self.cursor = (position.x, position.y);
                let (cx, cy) = self.ws_cursor();
                let r = self.tedit.as_mut().unwrap().motion(cx - lab_x(), cy - lab_y());
                self.lab_result(r);
            }
            WindowEvent::MouseInput { state, button, .. } if self.tedit.is_some() && matches!(button, MouseButton::Left | MouseButton::Right) => {
                let (cx, cy) = self.ws_cursor();
                let ed = self.tedit.as_mut().unwrap();
                let r = if state == ElementState::Pressed { ed.press(cx - lab_x(), cy - lab_y(), button == MouseButton::Right || self.modifiers.alt_key()) } else { ed.release(cx - lab_x(), cy - lab_y()) };
                // Pictures tab ▸ Load: choose an image for that source.
                if let Some(k) = self.tedit.as_mut().and_then(|e| e.want_load.take()) {
                    self.tpic_src = k;
                    self.command_core("tpic");
                }
                self.lab_result(r);
            }
            WindowEvent::CursorMoved { position, .. } if self.dte.is_some() => {
                self.cursor = (position.x, position.y);
                let (cx, cy) = self.ws_cursor();
                if self.dte.as_mut().unwrap().hover(cx - (ws_w() as i32 - dte::W) / 2, cy - (ws_h() as i32 - dte::H) / 2) {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } if self.matlab.is_some() => {
                self.cursor = (position.x, position.y);
                let (cx, cy) = self.ws_cursor();
                let r = self.matlab.as_mut().unwrap().motion(cx - lab_x(), cy - lab_y());
                self.lab_result(r);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if self.pictedit.is_some() && self.browse.is_none() => {
                let (cx, cy) = self.ws_cursor();
                let r = self.pictedit.as_mut().unwrap().press(cx - (ws_w() as i32 - pictedit::W) / 2, cy - (ws_h() as i32 - pictedit::H) / 2);
                self.pictedit_result(r);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && self.pictedit.is_some() && self.browse.is_none() => {
                use winit::keyboard::{Key, NamedKey};
                let pe = self.pictedit.as_mut().unwrap();
                let r = match &event.logical_key {
                    Key::Named(NamedKey::Escape) => matlab::LabResult::Cancel,
                    Key::Named(NamedKey::Enter) => pe.key("", true, false),
                    Key::Named(NamedKey::Backspace) => pe.key("", false, true),
                    _ => match &event.text {
                        Some(t) => pe.key(t, false, false),
                        None => matlab::LabResult::None,
                    },
                };
                self.pictedit_result(r);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if self.qtex.is_some() => {
                let (cx, cy) = self.ws_cursor();
                let q = &mut self.qtex.as_mut().unwrap().1;
                let r = q.press(cx - (ws_w() as i32 - qtex::W) / 2, cy - (ws_h() as i32 - qtex::H) / 2);
                self.qtex_result(r);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && self.qtex.is_some() => {
                use winit::keyboard::{Key, NamedKey};
                let q = &mut self.qtex.as_mut().unwrap().1;
                let r = match &event.logical_key {
                    Key::Named(NamedKey::Escape) if q.sub == qtex::Sub::None && q.colordlg.is_none() => matlab::LabResult::Cancel,
                    Key::Named(NamedKey::Escape) => {
                        q.sub = qtex::Sub::None;
                        q.colordlg = None;
                        matlab::LabResult::Redraw
                    }
                    Key::Named(NamedKey::Enter) => q.key("", true, false),
                    Key::Named(NamedKey::Backspace) => q.key("", false, true),
                    _ => match &event.text {
                        Some(t) => q.key(t, false, false),
                        None => matlab::LabResult::None,
                    },
                };
                self.qtex_result(r);
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } if self.matlab.is_some() && self.dte.is_none() => {
                let (cx, cy) = self.ws_cursor();
                let lab = self.matlab.as_mut().unwrap();
                let r = if state == ElementState::Pressed { lab.press(cx - lab_x(), cy - lab_y()) } else { lab.release(cx - lab_x(), cy - lab_y()) };
                self.lab_request();
                self.lab_result(r);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && self.matlab.as_ref().is_some_and(|l| l.colordlg.is_some() || l.typing.is_some()) && self.dte.is_none() && self.qtex.is_none() => {
                use winit::keyboard::{Key, NamedKey};
                let l = self.matlab.as_mut().unwrap();
                let r = match &event.logical_key {
                    Key::Named(NamedKey::Escape) => {
                        l.colordlg = None;
                        matlab::LabResult::Redraw
                    }
                    Key::Named(NamedKey::Enter) => l.key("", true, false),
                    Key::Named(NamedKey::Backspace) => l.key("", false, true),
                    _ => match &event.text {
                        Some(t) => l.key(t, false, false),
                        None => matlab::LabResult::None,
                    },
                };
                self.lab_result(r);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                use winit::keyboard::{Key, NamedKey};
                match &event.logical_key {
                    Key::Named(NamedKey::Enter) if self.modifiers.alt_key() => self.toggle_fullscreen(),
                    Key::Named(NamedKey::Escape) if self.tedit.is_some() => self.close_tedit(false),
                    Key::Named(NamedKey::Enter) if self.tedit.is_some() => self.close_tedit(true),
                    Key::Named(NamedKey::Escape) if self.matlab.is_some() => self.close_matlab(false),
                    Key::Named(NamedKey::Enter) if self.matlab.is_some() => self.close_matlab(true),
                    Key::Named(NamedKey::Escape) if self.popup.is_none() && self.overlay.is_none() && self.ws.open_menu.is_none() && !reborn_core::envflag::flag("REBORN_NOESCTOGGLE") => self.toggle_render(),
                    Key::Named(NamedKey::F11) => self.toggle_modern(),
                    Key::Named(k) if self.main_keys() && self.nudge_key(k) => {}
                    Key::Named(NamedKey::Tab) if self.main_keys() && !self.modifiers.control_key() && !self.modifiers.alt_key() && self.tab_select(self.modifiers.shift_key()) => {}
                    Key::Character(c) if self.main_keys() && !self.modifiers.control_key() && !self.modifiers.alt_key() && self.plain_key(c.as_str()) => {}
                    Key::Character(c) if self.modifiers.control_key() || self.modifiers.alt_key() => {
                        // Match the whole key equivalent as menus.dat gives it (Ctrl/Alt/Shift + key).
                        let (m, ch) = (self.modifiers, c.chars().next().unwrap_or(' ').to_ascii_uppercase());
                        let want = (m.control_key(), m.alt_key(), m.shift_key(), ch);
                        let cmd = self.ws.menus.iter().flat_map(|m| m.items.iter()).find(|it| it.shortcut() == Some(want)).map(|it| it.command.clone());
                        if let Some(cmd) = cmd {
                            self.command_here(&cmd);
                        }
                    }
                    _ => {}
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m.state();
                if self.ws.alt != self.modifiers.alt_key() {
                    self.ws.alt = self.modifiers.alt_key();
                    // The highlight starts over, full (real/alt1 s9: weight 256 as Alt goes down).
                    if let Some(p) = &mut self.ws.part_since {
                        p.1 = std::time::Instant::now();
                    }
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            // The drags come first: the general arm below takes every other move.
            WindowEvent::CursorMoved { position, .. } if self.marquee.is_some() => {
                self.cursor = (position.x, position.y);
                let (cx, cy) = self.ws_cursor();
                self.marquee_move(cx, cy);
            }
            WindowEvent::CursorMoved { position, .. } if self.obj_drag.is_some() => {
                self.cursor = (position.x, position.y);
                let (cx, cy) = self.ws_cursor();
                self.obj_move(cx, cy);
            }
            WindowEvent::CursorMoved { position, .. } if self.link_drag.is_some() => {
                self.cursor = (position.x, position.y);
                let (cx, cy) = self.ws_cursor();
                self.link_move(cx, cy);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x, position.y);
                // The native bar shows when the cursor touches the top edge of the screen and
                // goes once it moves well below the bar.
                if native_menu::active() && !modern() {
                    if let Some(win) = self.window.clone() {
                        let top = win.inner_position().map(|p| p.y).unwrap_or(0);
                        let k = pixel_scale(&win);
                        if !native_menu::shown() && position.y <= 0.5 {
                            native_menu::set_shown(true, top);
                            win.request_redraw();
                        } else if native_menu::shown() && position.y > 60.0 * k {
                            native_menu::set_shown(false, top);
                            win.request_redraw();
                        }
                    }
                }
                {
                    let (cx, cy) = self.ws_cursor();
                    let bar = cy < 14 && !native_menu::active();
                    let mh = self.ws.menu_item_at(cx, cy);
                    if bar != self.ws.menubar || mh != self.ws.menu_hover {
                        self.ws.menubar = bar;
                        self.ws.menu_hover = mh;
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    }
                    if self.ws.open_menu.is_some() {
                        return;
                    }
                }
                if let Some(((pi, ei), last)) = self.drag {
                    // A camera drag fed by the mouse's own movement (device_event): the pointer's
                    // position only says it has left the press point, so it is put back.
                    if let (Some(a), true) = (self.cam_anchor, self.cam_raw_seen) {
                        if self.cursor != a {
                            if let Some(w) = &self.window {
                                if w.set_cursor_position(winit::dpi::PhysicalPosition::new(a.0, a.1)).is_ok() {
                                    self.cursor = a;
                                }
                            }
                        }
                        self.drag = Some(((pi, ei), to_ws(a.0, a.1)));
                        return;
                    }
                    let now = self.ws_cursor();
                    // Put back to the press point, the pointer reports its old place again: an
                    // absolute pointer that sends no raw motion. This step is dropped.
                    if let (Some(a), Some(pw)) = (self.cam_anchor, self.cam_prewarp.take()) {
                        let a = to_ws(a.0, a.1);
                        let d = |p: (i32, i32), q: (i32, i32)| (p.0 - q.0).abs().max((p.1 - q.1).abs());
                        if d(now, a) > 16 && d(now, pw) * 2 < d(now, a) {
                            self.absolute_pointer();
                            return;
                        }
                    }
                    let name = self.ws.palettes[pi].ui.elements[ei].name.clone();
                    self.drag = Some(((pi, ei), now));
                    if name == "scrubber" {
                        // The scrubber follows the cursor along the guide's time scale.
                        let t = self.time + (now.0 - last.0) as f64 / self.ws.guide_scale.max(1.0) as f64;
                        self.set_time(t);
                        return;
                    }
                    if self.drag_sky(&name, now.0 - last.0, now.1 - last.1) {
                        return;
                    }
                    if name == "randomize control" {
                        self.random_amount = (self.random_amount + (now.0 - last.0) as f32 * 0.01).clamp(0.02, 1.0);
                        return;
                    }
                    // A drag that starts on a tool made of parts but on none of them does
                    // nothing (real/ed10: the sphere as it was). REBORN_EDIT_WHOLE: as before.
                    let parts = self.ws.palettes[pi].ui.elements[ei].states.iter().filter(|n| n.ends_with(" normal")).count();
                    if parts > 1 && matches!(name.as_str(), "resize" | "rotate" | "reposition") && self.ws.pressed_part.is_none() && !reborn_core::envflag::flag("REBORN_EDIT_WHOLE") {
                        return;
                    }
                    if !self.drag_edit(&name, now.0 - last.0, now.1 - last.1, self.ws.pressed_part.map_or(0, |p| p.2), self.modifiers.alt_key()) {
                        if reborn_core::envflag::flag("REBORN_CAMLOG") {
                            eprintln!("bryce-reborn: camera drag (pointer) {name} {},{}", now.0 - last.0, now.1 - last.1);
                        }
                        let (dx, dy) = self.camera_zone(&name, now.0 - last.0, now.1 - last.1);
                        self.drag_camera(&name, dx, dy);
                        if let (Some(a), Some(w)) = (self.cam_anchor, &self.window) {
                            if (now.0, now.1) != to_ws(a.0, a.1) && w.set_cursor_position(winit::dpi::PhysicalPosition::new(a.0, a.1)).is_ok() {
                                self.cam_prewarp = Some(now);
                                self.cursor = a;
                                self.drag = Some(((pi, ei), to_ws(a.0, a.1)));
                            }
                        }
                    }
                    return;
                }
                if self.window.is_some() || SCRIPT_MOUSE.with(|c| c.get()).is_some() {
                    let (x, y) = self.ws_cursor();
                    let hov = self.ws.element_at(x, y);
                    let before = self.ws.tools;
                    self.ws.point_at(x, y);
                    let new = hov != self.ws.hover;
                    if new {
                        self.ws.hover = hov;
                        self.ws.help_under = false;
                        self.ws.hover_since = Some(std::time::Instant::now());
                    }
                    if let Some(win) = self.window.as_ref().filter(|_| new || before != self.ws.tools) {
                        win.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } if self.link_drag.is_some() => {
                self.link_drop();
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } if self.marquee.is_some() => {
                self.marquee_drop();
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } if self.obj_drag.is_some() => {
                self.obj_drop();
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                // Auto-key: finishing a move / rotate / resize records a key at the current time.
                self.ws.pressed_part = None;
                self.ws.pressed = None;
                // A plane icon let go before its menu opened makes the plane; with Alt held,
                // the slab. Bryce 3D.exe 0x40ba28 (the button let go inside the hold loop)
                // puts the application's OptionDown (Axiom's CWinAppl vtable +0xec, key 0x12)
                // in the command's word 8, the word the menu's choice goes in (0x40ba08) and
                // that 0x4148b7 tests for "Volume"; real/altw: Alt and a click on the water
                // icon makes "Slab 1". REBORN_NOALTSLAB: the plane, as before.
                if let Some((name, ..)) = self.plane_hold.take() {
                    self.plane_click(&name);
                }
                if self.plane_menu_icon.is_some() && self.popup.is_some() {
                    self.ws.pressed = self.plane_menu_icon;
                }
                if let Some(((pi, ei), _)) = self.drag.take() {
                    if matches!(self.ws.palettes[pi].ui.elements[ei].name.as_str(), "resize" | "rotate" | "reposition") {
                        self.commit_keys(false);
                    }
                    // The nano preview held still during the drag (update_doc); bring it up to date.
                    self.refresh();
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                let (cx, cy) = self.ws_cursor();
                // An open options popup takes the click: an item, or anywhere else to close it.
                if let Some((owner, items, px, py)) = self.popup.clone() {
                    if let (true, Some((row, sub))) = (native_popup(), self.popup_sub.clone()) {
                        let (sx, sy, sw, sh) = self.popup_sub_rect(self.popup_rect(&items, px, py), row, &sub);
                        if cx >= sx && cx < sx + sw && cy >= sy && cy < sy + sh {
                            let j = ((cy - sy) / 19) as usize;
                            if sub.get(j).is_some_and(|s| s != "-" && !s.starts_with('!')) {
                                self.popup_choose(&format!("{owner}>"), &sub[j]);
                            }
                            if let Some(w) = &self.window {
                                w.request_redraw();
                            }
                            return;
                        }
                    }
                    let (x0, _y0, w, k, top) = if native_popup() {
                        let (x0, y0, w, _) = self.popup_rect(&items, px, py);
                        (x0, y0, w, (cy - y0).div_euclid(19), y0)
                    } else {
                        let (x0, y0, w) = popup_box(&items, px, py);
                        (x0, y0, w, (cy - y0 - 3) / 12, y0 + 3)
                    };
                    let inside = cx >= x0 && cx < x0 + w && k >= 0 && (k as usize) < items.len() && cy >= top;
                    let dead = inside && (items[k as usize] == "-" || items[k as usize].starts_with('!') || items[k as usize].ends_with('>'));
                    if !dead {
                        self.popup = None;
                        self.popup_sub = None;
                    }
                    if inside && !dead {
                        self.popup_choose(&owner, &items[k as usize]);
                    }
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                    return;
                }
                // Menus first.
                if let Some(k) = self.ws.menu_item_at(cx, cy) {
                    let cmd = self.ws.menus[self.ws.open_menu.unwrap()].items[k].command.clone();
                    self.ws.open_menu = None;
                    self.command_here(&cmd);
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                    return;
                }
                // The drawn bar stands in only where there is no native one (as for hover above):
                // with the native bar hidden, a click at the top edge opened a drawn menu that then
                // stayed on screen under the native one (live test: Objects clicked just after the
                // bar hid). REBORN_DRAWN_MENU_CLICK: open it anyway, as before.
                if cy < 14 && (!native_menu::active() || reborn_core::envflag::flag("REBORN_DRAWN_MENU_CLICK")) {
                    let hit = menu_titles(&self.ws.menus).iter().position(|(a, b)| cx >= *a && cx < *b);
                    self.ws.open_menu = if hit == self.ws.open_menu { None } else { hit };
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                    return;
                }
                if self.ws.open_menu.take().is_some() {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                    return;
                }
                let (dx, dy, dw, dh) = doc_rect();
                if self.ws.hover.is_none() && (dx..dx + dw).contains(&cx) && (dy..dy + dh).contains(&cy) {
                    let chic = self.ws.chiclets.iter().find(|c| (c.1..c.1 + 17).contains(&cx) && (c.2..c.2 + 13).contains(&cy)).map(|c| c.0);
                    match chic {
                        Some(name) => self.chiclet_click(name),
                        None => {
                            // A press on the selection keeps it, whatever is in front (real/drag1:
                            // the new sphere inside the duck's head stays selected and moves).
                            // A click on the finished render does nothing: real duck keeps the
                            // picture and, back in wireframe after Escape, has nothing selected
                            // (real/crender2: the same click then selects Mesh 2).
                            // REBORN_RENDER_CLICKPICK: it picks and drops to wireframe, as before.
                            if self.rendered && !reborn_core::envflag::flag("REBORN_RENDER_CLICKPICK") {
                                return;
                            }
                            self.info_hold = Some(self.ws.info.clone());
                            if self.modifiers.shift_key() || !self.on_selection(cx, cy) {
                                self.pick_add(cx, cy, self.modifiers.shift_key(), true);
                            }
                            self.obj_press(cx, cy);
                        }
                    }
                }
                // The triangle right of the Sky&Fog title ("sky&fog plopup", which has no states)
                // opens the preset library (real/lib: duck click 612,243; real/lib2: oldcanyon
                // 692,302, from the Create tab too).
                if skylib::enabled() {
                    let plop = self.ws.palettes.get(1).and_then(|p| p.ui.elements.iter().enumerate().find(|(ei, e)| (e.name == "sky&fog plopup" || (e.name == "create plopup" || e.name == "edit plopup") && objlib::enabled()) && p.rect(*ei).contains(cx - p.x, cy - p.y)).map(|(_, e)| e.name.clone()));
                    if let Some(n) = plop {
                        self.command_core(match n.as_str() { "create plopup" => "objlib", "edit plopup" => "matlib", _ => "skylib" });
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                        return;
                    }
                }
                if let Some(h) = self.ws.hover {
                    self.drag = Some((h, (cx, cy)));
                    self.ws.pressed_part = self.ws.part_at(h.0, h.1, cx, cy).map(|k| (h.0, h.1, k));
                    self.cam_zone = self.ws.alpha_at(h.0, h.1, cx, cy);
                    // Bryce 3D.exe 0x407490 (the loop all four camera controls run while the
                    // button is down): the pointer is hidden, each poll's move goes to the
                    // document and SetCursorPos puts the pointer back on the press point, so a
                    // drag never runs out of screen and the pointer reappears where it went
                    // down. REBORN_CAMCTL_POINTER: the pointer stays visible and travels.
                    let cam = CAMERA_CONTROLS.contains(&self.ws.palettes[h.0].ui.elements[h.1].name.as_str());
                    if cam && !self.abs_pointer && !self.camera_controls_off() && SCRIPT_CURSOR.with(|c| c.get()).is_none() && !reborn_core::envflag::flag("REBORN_CAMCTL_POINTER") && !reborn_core::envflag::flag("REBORN_CAMCTL_OLD") {
                        if let Some(w) = &self.window {
                            w.set_cursor_visible(false);
                            self.cam_anchor = Some(self.cursor);
                            self.cam_raw = (0.0, 0.0);
                            self.cam_raw_seen = false;
                            self.cam_prewarp = None;
                        }
                    }
                    self.ws.pressed = Some(h);
                    self.edit_acc = 0;
                }
                if let Some((pi, ei)) = self.ws.hover {
                    let name = self.ws.palettes[pi].ui.elements[ei].name.clone();
                    // Tabs, the view control and render buttons change nothing worth undoing.
                    if !(name.ends_with(" text") || name == "view control" || name.contains("render")) {
                        self.checkpoint();
                    }
                    if pi == 2 && self.time_button(&name) {
                        return;
                    }
                    if let Some(rest) = name.strip_prefix("align ") {
                        let axis = match rest.as_bytes().first() {
                            Some(b'x') => Some(0),
                            Some(b'y') => Some(1),
                            Some(b'z') => Some(2),
                            _ => None,
                        };
                        let how = if rest.ends_with("left") || rest.ends_with("bottom") || rest.ends_with("back") { 0 } else if rest.ends_with("center") { 1 } else { 2 };
                        if let Some(a) = axis {
                            self.align(a, how);
                            return;
                        }
                    }
                    if name == "randomize" {
                        self.randomize(0.3);
                        return;
                    }
                    if name.starts_with("convert to ") {
                        self.convert(&name);
                        return;
                    }
                    // A plane icon waits to see whether it is held (`plane_menu`).
                    if matches!(name.as_str(), "water plane" | "cloud plane" | "ground plane") && !reborn_core::envflag::flag("REBORN_NOSLABMENU") {
                        self.plane_hold = Some((name, std::time::Instant::now(), cx, cy));
                        return;
                    }
                    if self.create(&name) {
                        if name == "2d pict" {
                            // The 2D Picture icon opens the Pictures window (real/prims1 s7),
                            // not a file list. REBORN_2DPICT_FILE: the file list, as before.
                            self.command_core(if reborn_core::envflag::flag("REBORN_2DPICT_FILE") { "2dpc" } else { "e2dP" });
                            PICT_NEW.store(self.pictedit.is_some(), std::sync::atomic::Ordering::Relaxed);
                        }
                        return;
                    }
                    if name == "view control" {
                        self.next_view();
                        return;
                    }
                    if self.palette_action(&name, cx, cy, self.modifiers.alt_key()) {
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                        return;
                    }
                    let name = self.ws.palettes[pi].ui.elements[ei].name.clone();
                    eprintln!("bryce-reborn: clicked {name}");
                    // Palette tabs: swap the top palette.
                    let tab = match name.as_str() {
                        "create text" => Some(0),
                        "edit text" => Some(1),
                        "sky&fog text" => Some(2),
                        _ => None,
                    };
                    if let Some(t) = tab {
                        self.ws.switch_tab(t);
                        self.ws.hover = None;
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    }
                    if name.contains("render") {
                        self.rendered = true;
                        MENU_RENDER.store(false, std::sync::atomic::Ordering::Relaxed);
                        WANT_REPORT.store(true, std::sync::atomic::Ordering::Relaxed);
                        self.render_doc();
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Where the Motion Lab's "fit in view" aims (Bryce 0x460c60): the middle of the box round every
/// object's box (0x56f680), the active camera's included, suns and other cameras left out. Read
/// with gdb on duck ($TEMP/ui/real/fitprobe2.sh): an object's box is its local box placed in the
/// world; an infinite plane counts as its local 20 x 20 square (Bryce's -10..10, our -5..5 with our
/// doubled scale: Water Plane 1 at 0.4 gives -4.1..3.9); the camera (0x530f20) as six points on
/// its own axes: the corners (+-1, +-1) one unit ahead, one unit behind and two ahead (duck:
/// camera at (-11.08, 3, 8.97) facing (0.71, 0, -0.71), box x -11.79..-9.67, z 7.56..9.68;
/// lighttut: box (2.99, -0.52, -2.13)..(5.80, 1.43, -0.09)). Duck centre (5.85, 4.17, 2.03).
/// `cam` is the scene's camera object, not the director (arrangingobjectscompleted, saved in
/// Director's View: Bryce counts its Camera at (-10, 3, 10) only). Lights other than the sun
/// count in Bryce but are left out here: their box was not read (no capture scene has one).
fn lab_fit_centre(scene: &reborn_core::scene::Scene, cam: &reborn_core::scene::Camera) -> Vec3 {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let mut add = |p: Vec3| {
        lo = lo.min(p);
        hi = hi.max(p);
    };
    use reborn_core::scene::Shape;
    for (i, o) in scene.objects.iter().enumerate() {
        let (m, t) = o.xform.as_ref().map_or((Mat3::IDENTITY, Vec3::ZERO), |x| (x.to_local.inverse(), x.origin));
        let mut cube = |a: Vec3, b: Vec3| {
            for c in 0..8 {
                add(m * Vec3::new(if c & 1 == 0 { a.x } else { b.x }, if c & 2 == 0 { a.y } else { b.y }, if c & 4 == 0 { a.z } else { b.z }) + t);
            }
        };
        // Round shapes have round boxes in Bryce (lighttut, gdb: Cone 1 and Torus 1 across
        // their radius times the length of the local x and z axes' world images, not their
        // corners): half-extent radius * |(x, z) axis row| + half-height * |y axis row|.
        let round = |r: f32, h: f32, c: Vec3| {
            let half = Vec3::new(
                r * Vec2::new(m.x_axis.x, m.z_axis.x).length() + h * m.y_axis.x.abs(),
                r * Vec2::new(m.x_axis.y, m.z_axis.y).length() + h * m.y_axis.y.abs(),
                r * Vec2::new(m.x_axis.z, m.z_axis.z).length() + h * m.y_axis.z.abs(),
            );
            (m * c + t - half, m * c + t + half)
        };
        match &o.shape {
            // An infinite plane: its local 20 x 20 square (our -5..5).
            Shape::Plane { y } => cube(Vec3::new(-5.0, *y, -5.0), Vec3::new(5.0, *y, 5.0)),
            // An infinite slab (lighttut's OCEAN): the same square, its own thickness.
            Shape::Cube { min, max } if min.x <= -1000.0 => cube(Vec3::new(-5.0, min.y, -5.0), Vec3::new(5.0, max.y, 5.0)),
            // A terrain: its whole unit box, not its heights (lighttut Terrain 1 up to y 4.02).
            Shape::Terrain(_) => cube(Vec3::splat(-0.5), Vec3::splat(0.5)),
            Shape::Sphere { center, radius } => {
                let half = Vec3::new(m.row(0).length(), m.row(1).length(), m.row(2).length()) * *radius;
                add(m * *center + t - half);
                add(m * *center + t + half);
            }
            Shape::Cylinder | Shape::Cone | Shape::Disk => {
                let (a, b) = round(0.5, if matches!(o.shape, Shape::Disk) { 0.0 } else { 0.5 }, Vec3::ZERO);
                add(a);
                add(b);
            }
            Shape::Torus { ring, tube } => {
                let (a, b) = round(ring + tube, *tube, Vec3::ZERO);
                add(a);
                add(b);
            }
            _ => {
                if let Some(b) = reborn_core::wire::object_own_box(scene, i) {
                    b.iter().for_each(|p| add(*p));
                }
            }
        }
    }
    // Group boxes too: real calypso's fit loop (0x460eac) takes Groups 6, 7 and 8 (box function
    // 0x5500d0), whose 1% pad sets the box's bottom (y -10.523 against the lights' -10.306).
    // REBORN_TR_FITNOGROUP: groups left out, as before.
    if !reborn_core::envflag::flag("REBORN_TR_FITNOGROUP") {
        let n = scene.wire_only.len();
        for o in &scene.wire_only[n.saturating_sub(scene.group_boxes)..] {
            if let (Some(x), Shape::Cube { min, max }) = (&o.xform, &o.shape) {
                let (m, t) = (x.to_local.inverse(), x.origin);
                for c in 0..8 {
                    add(m * Vec3::new(if c & 1 == 0 { min.x } else { max.x }, if c & 2 == 0 { min.y } else { max.y }, if c & 4 == 0 { min.z } else { max.z }) + t);
                }
            }
        }
    }
    // Cone lights by their box points (br3::cone_light_points, Bryce 0x53bd10).
    // Real calypso (gdb at 0x460eac): its six cone lights' boxes, ours from the record matrix to 0.02.
    // REBORN_TR_FITNOLIGHT: lights left out, as before.
    // Radial and square lights likewise (sphere_light_points 0x59e630, square_light_points 0x5464c0),
    // and the lights `lights` leaves out (Scene::light_fit): real citydesertdusklanding (fitprobe7.sh)
    // has two radial and three square lights among its 83 boxes, one of them switched off.
    // Square spotlights (pyramid_light_points 0x58dab0) and parallel lights (Bryce's C3dCubeLight, the
    // square_light_points): real duck with one of each new (fitprobe8.sh) counts all four kinds.
    // REBORN_LIGHTPTS_CONEONLY: cone lights only, as before.
    if !reborn_core::envflag::flag("REBORN_TR_FITNOLIGHT") {
        let all = !reborn_core::envflag::flag("REBORN_LIGHTPTS_CONEONLY");
        for l in &scene.lights {
            // Each light's box points from its record frame (wire::light_record).
            let (mw, c) = reborn_core::wire::light_record(l);
            use reborn_core::scene::LightKind;
            let p = match l.kind {
                LightKind::Spot => reborn_core::br3::cone_light_points(mw, c),
                _ if !all => continue,
                LightKind::Radial => reborn_core::br3::sphere_light_points(mw, c),
                LightKind::SquareSpot => reborn_core::br3::pyramid_light_points(mw, c),
                LightKind::Parallel => reborn_core::br3::square_light_points(mw, c),
            };
            p.into_iter().for_each(&mut add);
        }
        scene.light_fit.iter().for_each(|p| add(*p));
    }
    let fwd = (cam.target - cam.position).normalize_or_zero();
    let right = cam.up.unwrap_or(Vec3::Y).cross(fwd).normalize_or_zero();
    let up = fwd.cross(right);
    for c in 0..4 {
        let s = |k: i32| if c & k == 0 { -1.0 } else { 1.0 };
        add(cam.position + right * s(1) + up * s(2) + fwd);
    }
    add(cam.position - fwd);
    add(cam.position + fwd * 2.0);
    let c = (lo + hi) * 0.5;
    if reborn_core::envflag::flag("REBORN_TR_FITDEBUG") {
        eprintln!("lab fit box {lo:?} {hi:?} centre {c:?} cam {:?} -> {:?}", cam.position, cam.target);
    }
    c
}
/// The C library's rand() as the original's runtime has it (seed 1; seed = seed * 214013 +
/// 2531011; the result bits 16..30), whose first value is the 41 seen in the original's first
/// new plane (see `create`).
fn msvc_rand() -> u32 {
    static SEED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let s = SEED.load(std::sync::atomic::Ordering::Relaxed).wrapping_mul(214013).wrapping_add(2531011);
    SEED.store(s, std::sync::atomic::Ordering::Relaxed);
    (s >> 16) & 0x7fff
}

/// Bryce seeds its session generator with timeGetTime() when it starts (0x509ae0); ours takes the
/// same reading at start. REBORN_RNG_SEED fixes it (5822586 replays real/matrng's session).
static RNG_SEED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();

thread_local! {
    /// The session generator (Axiom's, see reborn_core::axiom_rng), made on first use.
    static AXIOM: std::cell::RefCell<Option<reborn_core::axiom_rng::AxiomRng>> = const { std::cell::RefCell::new(None) };
}

#[cfg(windows)]
fn time_get_time() -> u32 {
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn timeGetTime() -> u32;
    }
    unsafe { timeGetTime() }
}

/// The Bryce 3D folder when REBORN_BRYCE is not set (started by a double click, the exe used to
/// close at once: user report "won't even launch"): the first folder holding "Data" among a
/// "Bryce 3D", "Bryce3D" or "workdata/Bryce3D" folder beside the program or beside any folder
/// above it, those folders themselves, and the usual install places.
fn find_bryce() -> Option<std::path::PathBuf> {
    let ok = |p: &std::path::Path| p.join("Data").is_dir();
    let mut tries: Vec<std::path::PathBuf> = Vec::new();
    let starts = [std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())), std::env::current_dir().ok()];
    for start in starts.into_iter().flatten() {
        for dir in start.ancestors() {
            tries.push(dir.to_path_buf());
            for sub in ["Bryce 3D", "Bryce3D", "workdata/Bryce3D"] {
                tries.push(dir.join(sub));
            }
        }
    }
    for root in ["C:\\Program Files\\Bryce 3D", "C:\\Program Files (x86)\\Bryce 3D", "C:\\Bryce 3D", "C:\\Bryce3D"] {
        tries.push(root.into());
    }
    tries.into_iter().find(|p| ok(p) && (p.join("Bryce 3D.exe").is_file() || p.join("Data").join("docwindow.dat").is_file()))
}

/// A plain message window (a double-clicked program has no console to read).
#[cfg(windows)]
fn message_box(title: &str, text: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: *mut std::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    let w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (t, c) = (w(text), w(title));
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0x30) };
}

#[cfg(not(windows))]
fn message_box(_title: &str, _text: &str) {}

#[cfg(not(windows))]
fn time_get_time() -> u32 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u32)
}

fn main() {
    // REBORN_ASSET_TEST=<dir>: load and render every asset headless, then exit (assettest.rs).
    if let Ok(dir) = std::env::var("REBORN_ASSET_TEST") {
        let bryce = std::env::var("REBORN_BRYCE").map(std::path::PathBuf::from).unwrap_or_default();
        assettest::run(&bryce, std::path::Path::new(&dir));
        return;
    }
    let bryce = std::env::var("REBORN_BRYCE").map(std::path::PathBuf::from).ok().or_else(find_bryce).unwrap_or_else(|| {
        let msg = "Bryce Reborn needs the files of your Bryce 3D installation and could not find them.\n\nSet the REBORN_BRYCE environment variable to your Bryce 3D folder (the one with \"Bryce 3D.exe\" and \"Data\" in it), or put that folder next to this program, then start it again.";
        eprintln!("bryce-reborn: {msg}");
        message_box("Bryce Reborn", msg);
        std::process::exit(2)
    });
    // reborn-core reads REBORN_BRYCE itself (the noise tables, the sky): give it the folder found.
    // Nothing else runs yet, so changing the environment here is safe.
    if std::env::var_os("REBORN_BRYCE").is_none() {
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var("REBORN_BRYCE", &bryce);
        }
    }
    RNG_SEED.get_or_init(|| std::env::var("REBORN_RNG_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or_else(time_get_time));
    let ws = Workspace::load(&bryce);
    // Interface style: REBORN_MODERN=1/0 wins over the saved preference.
    let modern_on = match std::env::var("REBORN_MODERN").ok().as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => Prefs::load().modern_ui,
    };
    MODERN.store(modern_on, std::sync::atomic::Ordering::Relaxed);
    // Preferences ▸ memory / render share: the renderer's thread pool size.
    let threads = render_threads(Prefs::load().render_share);
    reborn_core::rayon::ThreadPoolBuilder::new().num_threads(threads).build_global().ok();
    // Preferences ▸ Launch to previous state: with no file given, reopen the last scene.
    let scene = std::env::args().nth(1).or_else(|| {
        let p = Prefs::load();
        p.reopen_last.then_some(p.last_scene).flatten().filter(|s| std::path::Path::new(s).exists())
    });
    // REBORN_SCREEN=WxH: the screen size (snapshots default to 1024×768, the reference captures' size).
    if let Some((w, h)) = std::env::var("REBORN_SCREEN").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))) {
        set_layout(Some((w, h)), None);
    }
    // Headless check: REBORN_SNAPSHOT=out.ppm writes one workspace frame and exits.
    if let Ok(out) = std::env::var("REBORN_SNAPSHOT") {
        let mut app = App { time_edits: Default::default(), file_pose: None, timed: false, aa_set: false, ws, scene, source: None, scene_data: None, rendered: false, selected: None, view: 0, doc_camera: None, drag: None, window: None, surface: None, cursor: (0.0, 0.0), matlab: None, clip: Vec::new(), clip_lights: Vec::new(), clip_mat: None, clip_xform: None, dup_src: Default::default(), as_box: Vec::new(), print_size: (640, 480), overlay: None, popup: None, saved_view: None, saved_skies: Default::default(), nano_textures: true, nano_sky_only: false, depth_cue: false, cam_mode: 3, camera_tracks: false, director: false, camera_hidden: false, camera_family: None, path_lines: Vec::new(), sel_path: None, path_base: 0, merged_paths: Vec::new(), other_cam: None, hires: None, hires_rx: None, hires_gen: 0, hires_want: (0, 0), hires_due: None, cam_zone: 0, cam_raw: (0.0, 0.0), cam_raw_seen: false, abs_pointer: false, cam_prewarp: None, tab_cursor: 0, alt_vcr: false, light_pos: Vec::new(), light_file: Vec::new(), solo: None, popup_sub: None, plane_hold: None, plane_menu_icon: None, made: Vec::new(), marquee: None, marquee_xor: false, drag_depth: None, info_hold: None, bitmap: None, stale: false, sun_link: None, cam_anchor: None, view_cams: Vec::new(), info_base: None, camera_name: "Camera".into(), auto_key: true, keys: Default::default(), random_amount: 0.3, obj_flags: Default::default(), obj_la: Default::default(), camera_la: Default::default(), lightlab: None, sel_light: None, more_lights: Vec::new(), dte: None, dte_slot: None, qtex: None, pictedit: None, tpic_src: 0, timeroom: None, ease: Default::default(), paths: Default::default(), flyaround: None, browse: None, picture: None, form: None, doc_res: (640, 480), doc_aa: 1, render_res: RES_1X, report_time: false, time_frames: false, prefs: Prefs::load(), time: 0.0, anim: [0.0, 15.0], popup_ticks: Vec::new(), opts: Opts::default(), aset_vals: [0.0; 3], aset_mode: 0, work_range: None, skyedit: None, skylib: None, objlib: None, form_under: None, playing: None, play_mode: 0, also: Vec::new(), groups: Vec::new(), file_groups: Vec::new(), box_groups: Vec::new(), file_chains: Vec::new(), box_chains: Vec::new(), ungrouped: Vec::new(), motion_cache: Default::default(), group_names: Default::default(), merged: Vec::new(), undo: Vec::new(), redo: Vec::new(), attrs: None, family: None, family_nums: Default::default(), tedit: None, terrain_edited: Default::default(), orig_materials: Vec::new(), mat_edited: Default::default(), links: Vec::new(), link_drag: None, obj_drag: None, node_drag: None, edit_acc: 0, track_rest: Default::default(), key_times: Default::default(), track_times: Default::default(), link_parent: Vec::new(), deleted: Vec::new(), sky_save: None, orig_sky: None, orig_floor: 0.1, modifiers: Default::default(), bryce: bryce.clone() };
        app.render_doc();
        // REBORN_SCRIPT="create:sphere;pick:460,320;orbit:40,0;render" drives the workspace headless.
        if let Ok(script) = std::env::var("REBORN_SCRIPT") {
            for cmd in script.split(';') {
                let (op, arg) = cmd.split_once(':').unwrap_or((cmd, ""));
                let nums: Vec<i32> = arg.split(',').filter_map(|v| v.parse().ok()).collect();
                match op {
                    "create" => {
                        app.checkpoint();
                        app.create(arg);
                    }
                    "dumpobjs" => {
                        if let Some(sc) = &app.scene_data {
                            for (i, o) in sc.objects.iter().enumerate() {
                                let m = &o.material;
                                if let reborn_core::scene::Shape::Terrain(t) = &o.shape {
                                eprintln!("OBJ grid scene poses {} vol {:?} fit {:?} order {:?} slots {:?} made {:?} saved {:?} opts {:?} scr {:?} corner {} jit {} csg {:?} sun {:?} lights {}", sc.render_poses.len(), sc.light_volumes.len(), sc.light_fit, sc.wire_order, sc.light_slots, sc.light_made, sc.saved_time.is_some(), sc.render_opts, sc.screen_render, sc.sample_corner, sc.jitter_grid, sc.csg_sub, sc.sky.sun_dir, sc.lights.len());
                                eprintln!("OBJ grid m amb {} diff {} spec {} shin {} refl {} trans {} ior {} fres {} bump {} metal {} volume {} lab {:?} ambc {:?} hi {:?} exact {:?}", o.material.ambient, o.material.diffuse, o.material.specular, o.material.shininess, o.material.reflection, o.material.transparency, o.material.ior, o.material.fresnel, o.material.bump.is_some(), o.material.metallic, o.material.volume.is_some(), o.material.lab, o.material.ambient_color, o.xform.map(|x| x.hi), o.xform.map(|x| (x.to_local.to_cols_array().map(f32::to_bits), x.origin.to_array().map(f32::to_bits))));
                                eprintln!("OBJ grid {} box {:?} {:?} clip {:?} mirror {} sum {} hash {:x}", t.field.res, t.min, t.size, t.clip, t.mirror, t.field.h.iter().map(|&v| v as f64).sum::<f64>(), t.field.h.iter().fold(0u64, |a, v| a.wrapping_mul(1099511628211) ^ v.to_bits() as u64));
                            }
                            eprintln!("OBJ {i} {} shape {:?} xf {:?} tex {:?} diff {:.3} trans {:.3} bflags {:x} vol {} trans_tex {} amb_tex {} tcol_tex {} val {:?} cmix {} amix {}", o.name, std::mem::discriminant(&o.shape), o.xform.map(|x| (x.origin, x.to_local)), std::mem::discriminant(&m.texture), m.diffuse, m.transparency, m.bflags, m.volume.is_some(), m.trans_tex.is_some(), m.ambient_tex.is_some(), m.trans_col_tex.is_some(), [m.diff_val.is_some(), m.amb_val.is_some(), m.spec_val.is_some(), m.refl_val.is_some()], m.colour_mix.is_some(), m.alt_mix.is_some());
                            }
                        }
                    }
                    "pick" if nums.len() == 2 => app.pick(nums[0], nums[1]),
                    // Press on the selection at (x0, y0), move to (x1, y1), release: one object drag.
                    // As objdrag, the button still held (the snapshot shows the drag).
                    "objdraghold" if nums.len() == 4 => {
                        app.obj_press(nums[0], nums[1]);
                        app.obj_move(nums[2], nums[3]);
                    }
                    "objdrag" if nums.len() == 4 => {
                        app.obj_press(nums[0], nums[1]);
                        app.obj_move(nums[2], nums[3]);
                        app.obj_drop();
                    }
                    "orbit" if nums.len() == 2 => app.drag_camera("trackball control", nums[0], nums[1]),
                    "pan" if nums.len() == 2 => app.drag_camera("camera XY control", nums[0], nums[1]),
                    // mouse:<click|down|move|up|rclick>,x,y: the pointer there and the button, sent
                    // through the window's own event handler (the QA runs use it).
                    "mouse" => {
                        let mut it = arg.split(',');
                        let what = it.next().unwrap_or("").to_string();
                        let v: Vec<i32> = it.filter_map(|t| t.trim().parse().ok()).collect();
                        let id = winit::event::DeviceId::dummy();
                        let win = WindowId::dummy();
                        if v.len() == 2 {
                            SCRIPT_MOUSE.with(|c| c.set(Some((v[0], v[1]))));
                            let position = winit::dpi::PhysicalPosition::new(v[0] as f64, (v[1] - native_menu::offset()) as f64);
                            app.cursor = (position.x, position.y);
                            app.handle_event(win, WindowEvent::CursorMoved { device_id: id, position });
                            app.flush_move();
                        }
                        let button = if what == "rclick" { MouseButton::Right } else { MouseButton::Left };
                        if matches!(what.as_str(), "click" | "down" | "rclick") {
                            app.handle_event(win, WindowEvent::MouseInput { device_id: id, state: ElementState::Pressed, button });
                        }
                        if matches!(what.as_str(), "click" | "up" | "rclick") {
                            app.handle_event(win, WindowEvent::MouseInput { device_id: id, state: ElementState::Released, button });
                        }
                    }
                    // hit:x,y prints the palette element at a workspace point.
                    "hit" if nums.len() == 2 => {
                        let h = app.ws.element_at(nums[0], nums[1]).map(|(pi, ei)| app.ws.palettes[pi].ui.elements[ei].name.clone());
                        let a = app.ws.element_at(nums[0], nums[1]).map(|(pi, ei)| app.ws.alpha_at(pi, ei, nums[0], nums[1]));
                        eprintln!("bryce-reborn: hit {},{} {:?} alpha {:?}", nums[0], nums[1], h, a);
                    }
                    // camdrag:<control>,<dx>,<dy>: that camera control dragged by dx, dy pixels.
                    "camdrag" => {
                        let mut it = arg.split(',');
                        let name = it.next().unwrap_or("").to_string();
                        let v: Vec<i32> = it.filter_map(|t| t.trim().parse().ok()).collect();
                        if v.len() == 2 {
                            app.drag_camera(&name, v[0], v[1]);
                        }
                    }
                    "time" => app.set_time(arg.parse().unwrap_or(0.0)),
                    // trclick:x,y: a press and release in the Advanced Motion Lab (lab coordinates).
                    "trclick" if nums.len() == 2 && app.timeroom.is_some() => {
                        let tracks = app.tr_tracks();
                        let (sel, dur) = (app.selected, app.anim[0] as f64);
                        let a = app.timeroom.as_mut().unwrap().press(nums[0], nums[1], &tracks, sel, dur, false);
                        app.timeroom.as_mut().unwrap().release();
                        app.tr_action(a);
                    }
                    // trdown:x,y: a press held down in the lab (pressed looks).
                    "trdown" if nums.len() == 2 && app.timeroom.is_some() => {
                        let tracks = app.tr_tracks();
                        let (sel, dur) = (app.selected, app.anim[0] as f64);
                        let a = app.timeroom.as_mut().unwrap().press(nums[0], nums[1], &tracks, sel, dur, false);
                        if matches!(a, timeroom::TrAction::Redraw | timeroom::TrAction::None) {
                            app.tr_action(a);
                        }
                    }
                    // trhold:x,y,ms: with a lab button held (trdown), the cursor at lab (x, y) for
                    // ms milliseconds (the preview's "pan" button).
                    "trhold" if nums.len() == 3 && app.timeroom.is_some() => {
                        let tr = app.timeroom.as_mut().unwrap();
                        let orbit = tr.hold_motion(nums[0], nums[1]);
                        if tr.advance(nums[2] as f32 / 1000.0) || orbit {
                            app.tr_wire();
                        }
                    }
                    // trmove:x,y: the cursor at lab coordinates (hover highlights).
                    "trmove" if nums.len() == 2 && app.timeroom.is_some() => {
                        app.timeroom.as_mut().unwrap().hover(nums[0], nums[1]);
                    }
                    "undo" => app.undo(),
                    "redo" => app.redo(),
                    // pgup / pgdn: Page Up / Page Down as typed (the nudge keys).
                    "pgup" => {
                        app.nudge_key(&winit::keyboard::NamedKey::PageUp);
                    }
                    "pgdn" => {
                        app.nudge_key(&winit::keyboard::NamedKey::PageDown);
                    }
                    "delete" => app.delete_selected(),
                    "dupl" => app.duplicate_selected(),
                    "form" => {
                        // form:<field name>,<value>
                        if let (Some((n, v)), Some((_, f))) = (arg.rsplit_once(','), app.form.as_mut()) {
                            f.set(n, v.trim().parse().unwrap_or(0.0));
                        }
                    }
                    "formcheck" => {
                        if let Some((_, f)) = app.form.as_mut() {
                            let on = !f.check(arg);
                            f.set_check(arg, on);
                        }
                    }
                    "where" => {
                        // where:<element name> — print its screen rectangle (for real captures).
                        for p in &app.ws.palettes {
                            for (ei, e) in p.ui.elements.iter().enumerate().skip(1).filter(|(_, e)| e.name == arg) {
                                let r = if p.placed.get(ei).copied().flatten().is_some() { p.rect(ei) } else { e.rect };
                                eprintln!("bryce-reborn: where {arg}: {} {} {} {}", r.left + p.x, r.top + p.y, r.right + p.x, r.bottom + p.y);
                            }
                        }
                    }
                    "cursor" if nums.len() == 2 => {
                        // cursor:x,y — the pointer in workspace pixels (hover looks, popup placement).
                        SCRIPT_CURSOR.with(|c| c.set(Some((nums[0], nums[1]))));
                    }
                    "formclick" => {
                        // formclick:<element name> — a preset button.
                        if let Some((_, f)) = app.form.as_mut() {
                            f.fired = Some(arg.to_string());
                        }
                        app.form_fired();
                    }
                    "browse" => {
                        // browse:<file or folder name in the chooser's folder>, or an absolute path.
                        if std::path::Path::new(arg).is_absolute() {
                            let cmd = app.browse.take().map(|b| b.0).unwrap_or_default();
                            app.file_chosen(&cmd, std::path::Path::new(arg));
                        } else if let Some((_, b)) = app.browse.as_mut() {
                            let r = b.choose(arg);
                            app.browse_result(r);
                        }
                    }
                    "flyangle" => {
                        // flyangle:<degrees> — where a running flyaround has got to.
                        if let Some((t, _)) = app.flyaround {
                            app.flyaround = Some((t, arg.parse::<f32>().unwrap_or(0.0).to_radians()));
                            app.update_doc();
                        }
                    }
                    // pict2d — the Create palette's 2D Picture icon: the object and the Pictures
                    // window, as the mouse handler does it.
                    "pict2d" => {
                        app.checkpoint();
                        if app.create("2d pict") {
                            app.command_core("e2dP");
                            PICT_NEW.store(app.pictedit.is_some(), std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                    "click" => {
                        // click:<palette element name> — as a mouse click on that element.
                        // At the cursor set by cursor:x,y, else at (400, 300).
                        let (x, y) = SCRIPT_CURSOR.with(|c| c.get()).unwrap_or((400, 300));
                        app.palette_action(arg, x, y, false);
                    }
                    // planeclick:<water|cloud|ground> plane — a click on a plane icon (after
                    // "alt": with Alt held).
                    "planeclick" => app.plane_click(arg),
                    // planemenu:<water|cloud|ground> plane — the menu a held plane icon opens.
                    "planemenu" => {
                        let (x, y) = SCRIPT_CURSOR.with(|c| c.get()).unwrap_or((400, 300));
                        app.plane_menu(arg, x, y);
                    }
                    "popup" => {
                        // popup:<item> — choose from the open options popup.
                        // An item ending in ">" opens its submenu; the next popup: picks from it.
                        if let Some((owner, items, _, _)) = app.popup.clone() {
                            if arg.ends_with('>') {
                                if let Some(k) = items.iter().position(|i| i == arg) {
                                    app.popup_sub = Some((k, app.submenu_items(&owner, arg)));
                                }
                            } else if app.popup_sub.as_ref().is_some_and(|(_, sub)| sub.iter().any(|i| i == arg)) {
                                app.popup_choose(&format!("{owner}>"), arg);
                            } else {
                                app.popup_choose(&owner, arg);
                            }
                        }
                    }
                    "key" => app.key_selected(arg != "remove"),
                    "trclick" if nums.len() == 2 => {
                        let tracks = app.tr_tracks();
                        let (sel, dur) = (app.selected, app.anim[0] as f64);
                        if let Some(tr) = app.timeroom.as_mut() {
                            let a = tr.press(nums[0], nums[1], &tracks, sel, dur, false);
                            app.tr_action(a);
                        }
                    }
                    "trdrag" if nums.len() == 1 => {
                        if let Some(tr) = app.timeroom.as_mut() {
                            let a = tr.motion(nums[0]);
                            tr.release();
                            app.tr_action(a);
                            let t = app.time;
                            app.set_time(t);
                        }
                    }
                    "formtext" => {
                        // formtext:<field name>,<text>
                        if let (Some((n, v)), Some((_, f))) = (arg.split_once(','), app.form.as_mut()) {
                            f.set_text(n, v);
                        }
                    }
                    "dlgtab" => {
                        // dlgtab:<1-3> on the open Attributes or Camera dialog.
                        let k = arg.parse::<usize>().unwrap_or(1).clamp(1, 3) - 1;
                        if let Some(a) = app.attrs.as_mut() {
                            a.tabs.tab = k;
                        } else if let Some(t) = app.form.as_mut().and_then(|f| f.1.tabs.as_mut()) {
                            t.tab = k;
                        }
                    }
                    "tabset" => {
                        // tabset:<element name>,<value> on the Linking / Animation tabs.
                        if let Some((n, v)) = arg.split_once(',') {
                            if let Some(a) = app.attrs.as_mut() {
                                a.tabs.set(n, v);
                            } else if let Some(t) = app.form.as_mut().and_then(|f| f.1.tabs.as_mut()) {
                                t.set(n, v);
                            }
                        }
                    }
                    "attrtransfer" => {
                        if let Some(a) = app.attrs.as_mut() {
                            a.transfer = !a.transfer;
                        }
                    }
                    "attrflag" => {
                        // attrflag:<hidden check|locked check|show as box check|show origin check>
                        if let Some(a) = app.attrs.as_mut() {
                            if let Some(k) = attrs::FLAGS.iter().position(|f| *f == arg) {
                                a.flags[k] = !a.flags[k];
                            }
                        }
                    }
                    "dump" => {
                        // dump: print every object's name and position (for checks).
                        if let Some(sc) = &app.scene_data {
                            for (i, o) in sc.objects.iter().enumerate() {
                                let p = o.xform.map_or(Vec3::ZERO, |x| x.origin);
                                eprintln!("bryce-reborn: obj {i} {} at {:.2} {:.2} {:.2}", o.name, p.x, p.y, p.z);
                            }
                            let c = &sc.camera;
                            eprintln!("bryce-reborn: camera at {:.2?} looking at {:.2?} fov {:.1}", c.position.to_array(), c.target.to_array(), c.fov_deg);
                        }
                    }
                    "select" => {
                        // select:<object index>[,<index>...]
                        app.set_selection(arg.split(',').filter_map(|v| v.trim().parse().ok()).collect());
                    }
                    "labcolordlg" => {
                        // labcolordlg:<channel> opens the numeric colour dialog in the Materials Lab.
                        if let Some(l) = app.matlab.as_mut() {
                            l.open_color_dialog(arg.parse().unwrap_or(0));
                        }
                    }
                    "cdmode" => {
                        if let Some((_, d)) = app.matlab.as_mut().and_then(|l| l.colordlg.as_mut()) {
                            d.mode = arg.parse::<usize>().unwrap_or(0).min(3);
                        }
                    }
                    "cdset" if nums.len() == 3 => {
                        // cdset:a,b,c — components 0-255 in the dialog's mode.
                        if let Some((_, d)) = app.matlab.as_mut().and_then(|l| l.colordlg.as_mut()) {
                            d.set_comps(Vec3::new(nums[0] as f32, nums[1] as f32, nums[2] as f32) / 255.0);
                        }
                    }
                    "cdok" => {
                        if let Some(l) = app.matlab.as_mut() {
                            if let Some((i, d)) = l.colordlg.take() {
                                l.set_color(i, d.c);
                            }
                        }
                    }
                    "lightlab" => app.open_lightlab(arg.parse().unwrap_or(0)),
                    "llset" => {
                        // llset:<intensity|softness|falloff|texture gel|color>,<value or r g b>
                        if let (Some((n, v)), Some((_, lab))) = (arg.split_once(','), app.lightlab.as_mut()) {
                            let f: f32 = v.parse().unwrap_or(0.0);
                            match n {
                                "intensity" => lab.set_intensity01(f / 100.0),
                                "softness" => lab.set_softness(f / 100.0),
                                "falloff" => {
                                    lab.light.falloff = (f as u8).min(2);
                                    lab.update_preview();
                                }
                                "texture gel" => lab.set_gel(2, Some(lightlab::texture_gel())),
                                "color" => {
                                    let c: Vec<f32> = v.split(' ').filter_map(|x| x.parse().ok()).collect();
                                    if c.len() == 3 {
                                        lab.light.color = Vec3::new(c[0], c[1], c[2]) / 255.0;
                                        lab.update_preview();
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    "llok" => app.lightlab_result(matlab::LabResult::Ok),
                    "labtray" => {
                        // labtray:<slot>,<edit|deep> — a tray's edit buttons.
                        if let (Some((k, how)), Some(l)) = (arg.split_once(','), app.matlab.as_mut()) {
                            l.request = Some((k.parse().unwrap_or(0), how == "deep"));
                        }
                        app.lab_request();
                    }
                    "labmenu" => {
                        // labmenu:<map|name|preview|material>,<slot>,<item>
                        let p: Vec<&str> = arg.split(',').collect();
                        if let (3, Some(l)) = (p.len(), app.matlab.as_mut()) {
                            l.choose(p[0], p[1].parse().unwrap_or(0), p[2].parse().unwrap_or(0));
                        }
                    }
                    "labtype" if nums.len() == 2 => {
                        if let Some(l) = app.matlab.as_mut() {
                            l.type_value(nums[0] as usize, &nums[1].to_string());
                        }
                    }
                    "peclick" => {
                        if let Some(pe) = app.pictedit.as_mut() {
                            let r = pe.click(arg);
                            app.pictedit_result(r);
                        }
                    }
                    "peload" => {
                        // peload:<pict|alpha|total|list>,<image path>
                        if let Some((w, path)) = arg.split_once(',') {
                            app.file_chosen(&format!("pe_{w}"), std::path::Path::new(path));
                        }
                    }
                    "perename" => {
                        if let Some(pe) = app.pictedit.as_mut() {
                            pe.type_name(arg);
                        }
                    }
                    "qtclick" => {
                        if let Some((_, q)) = app.qtex.as_mut() {
                            let r = q.click(arg);
                            app.qtex_result(r);
                        }
                    }
                    "qttype" => {
                        if let Some((_, q)) = app.qtex.as_mut() {
                            for ch in arg.chars() {
                                q.key(&ch.to_string(), false, false);
                            }
                            let r = q.key("", true, false);
                            app.qtex_result(r);
                        }
                    }
                    "tpicload" => {
                        // tpicload:<0|1>,<image path> — Pictures tab source from a file.
                        if let Some((k, path)) = arg.split_once(',') {
                            app.tpic_src = k.parse().unwrap_or(0);
                            app.file_chosen("tpic", std::path::Path::new(path));
                        }
                    }
                    "tcrop" if nums.len() == 4 => {
                        if let Some(ed) = app.tedit.as_mut() {
                            ed.crop_to(nums[0] as f32 / 100.0, nums[1] as f32 / 100.0, nums[2] as f32 / 100.0, nums[3] as f32 / 100.0);
                        }
                    }
                    // dtemove:x,y: the cursor in the Deep Texture Editor (editor coordinates).
                    "dtemove" if nums.len() == 2 => {
                        if let Some(d) = app.dte.as_mut() {
                            d.hover(nums[0], nums[1]);
                        }
                    }
                    "dteclick" => {
                        // dteclick:<element name> (alt-click with a leading "!").
                        let (alt, n) = match arg.strip_prefix('!') {
                            Some(n) => (true, n),
                            None => (false, arg),
                        };
                        if let Some(d) = app.dte.as_mut() {
                            let r = d.click(n, alt);
                            // A menu opens at the script cursor (cursor:x,y).
                            if let Some((owner, items, tick)) = d.menu.take() {
                                let (cx, cy) = app.ws_cursor();
                                app.popup = Some((owner, items, cx, cy));
                                app.popup_ticks = vec![tick];
                            }
                            app.dte_result(r);
                        }
                    }
                    "dtecolor" if nums.len() == 5 => {
                        if let Some(d) = app.dte.as_mut() {
                            d.set_colour(nums[0] as usize, nums[1] as usize, Vec3::new(nums[2] as f32, nums[3] as f32, nums[4] as f32) / 255.0);
                        }
                    }
                    "formok" => app.close_form(true),
                    "formcancel" => app.close_form(false),
                    "cmd" => {
                        // Any menus.dat command code; "cut" stands for Bryce's "cut " (trailing space).
                        let c = if arg == "cut" { "cut " } else { arg };
                        app.command_core(c);
                    }
                    "group" => app.group_selected(true),
                    "ungroup" => app.group_selected(false),
                    "addpick" if nums.len() == 2 => app.pick_add(nums[0], nums[1], true, false),
                    "selectall" => {
                        let n = app.scene_data.as_ref().map_or(0, |s| s.objects.len());
                        app.set_selection((0..n).collect());
                    }
                    "resize" | "rotate" | "reposition" if nums.len() >= 2 => {
                        app.checkpoint();
                        // resize:dx,dy[,part[,1 = both ways]] — part as in the tool's states (0: none).
                        app.edit_acc = 0;
                        app.drag_edit(op, nums[0], nums[1], nums.get(2).map_or(0, |&n| n as usize), nums.get(3) == Some(&1));
                    }
                    "view" => app.next_view(),
                    "matlab" => app.open_matlab(),
                    "labvalue" if nums.len() == 2 => {
                        if let Some(l) = &mut app.matlab {
                            l.set_value(nums[0] as usize, nums[1] as f32);
                        }
                    }
                    "labcolor" if nums.len() == 4 => {
                        if let Some(l) = &mut app.matlab {
                            l.set_color(nums[0] as usize, reborn_core::glam::Vec3::new(nums[1] as f32, nums[2] as f32, nums[3] as f32) / 255.0);
                        }
                    }
                    "labsrc" if !nums.is_empty() => {
                        if let Some(l) = &mut app.matlab {
                            l.set_source(nums[0] as usize, nums.get(1).filter(|&&k| k >= 0).map(|&k| k as usize));
                        }
                    }
                    "sky" => {
                        let (name, v) = arg.rsplit_once(',').unwrap_or((arg, "0"));
                        let (dx, dy) = v.split_once('/').map_or((v.parse().unwrap_or(0), 0), |(a, b)| (a.parse().unwrap_or(0), b.parse().unwrap_or(0)));
                        app.drag_sky(name, dx, dy);
                    }
                    "attrs" => app.open_attrs(),
                    // alt: Alt held from here on (the look of the edit tools only).
                    "alt" => app.ws.alt = true,
                    // familypick:<0..24>, familyok: choose in the open Family dialog and accept.
                    "familypick" => {
                        if let Some((f, _, _)) = app.family.as_mut() {
                            f.pick = (nums.first().copied().unwrap_or(0) as usize).min(24);
                        }
                    }
                    "familyok" => app.family_result(matlab::LabResult::Ok),
                    // familyslot:x,y,x2,y2: hold the Family dialog's colour slot (screen x, y), move
                    // to (x2, y2) and draw there while still held; familyslot:x,y,x2,y2,1 lets go.
                    "familyslot" => {
                        if let (Some((f, ox, oy)), [x, y, x2, y2, rest @ ..]) = (app.family.as_mut(), nums.as_slice()) {
                            let (ox, oy) = (*ox, *oy);
                            f.press(*x - ox, *y - oy);
                            f.motion(*x2 - ox, *y2 - oy);
                            if rest.first().is_some_and(|v| *v != 0) {
                                f.release(*x2 - ox, *y2 - oy);
                            }
                        }
                    }
                    // attrtab:<0..2>: show a tab of the Object Attributes dialog.
                    "attrtab" => {
                        if let Some(a) = app.attrs.as_mut() {
                            a.tabs.tab = nums.first().copied().unwrap_or(0) as usize;
                        }
                    }
                    // linkmove:<x>,<y>: move the cursor during a link / target drag; linkdrop: let go.
                    "linkmove" => {
                        if let [x, y, ..] = nums[..] {
                            app.cursor = (x as f64, y as f64);
                            app.link_move(x as i32, y as i32);
                        }
                    }
                    "linkdrop" => app.link_drop(),
                    // elems: list every palette element that reacts to the cursor (elems:1: every element), with its
                    // workspace rectangle (measuring tool for hover captures).
                    "elems" => {
                        for (pi, p) in app.ws.palettes.iter().enumerate() {
                            for (ei, e) in p.ui.elements.iter().enumerate() {
                                let r = p.rect(ei);
                                if nums.first() == Some(&1) || app.ws.element_at(p.x + (r.left + r.right) / 2, p.y + (r.top + r.bottom) / 2) == Some((pi, ei)) {
                                    eprintln!("elem {pi} {:4} {:4} {:4} {:4} {:?} states {} help {}", p.x + r.left, p.y + r.top, r.width(), r.height(), e.name, e.states.len(), p.ui.help.contains_key(&e.name));
                                    if nums.get(1) == Some(&1) {
                                        if let Some(h) = p.ui.help.get(&e.name) {
                                            eprintln!("help {:?} {h:?}", e.name);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    // objdrag:<x0>,<y0>,<x1>,<y1>: press on the object at (x0, y0) and drag it to
                    // (x1, y1), still held; objdrop: let go.
                    "objdrag" => {
                        if let [x0, y0, x1, y1, ..] = nums[..] {
                            app.info_hold = Some(app.ws.info.clone());
                            if !app.on_selection(x0, y0) {
                                app.pick_add(x0, y0, false, false);
                            }
                            app.obj_press(x0, y0);
                            app.obj_move(x1, y1);
                        }
                    }
                    "objdrop" => app.obj_drop(),
                    // objmove:x,y: the held selection follows the cursor to (x, y) (a drag continuing).
                    "objmove" if nums.len() == 2 => app.obj_move(nums[0], nums[1]),
                    // chiclet:<name>: click one of the selection's chiclets (attr, mat, edit, ...).
                    "chiclet" => {
                        app.ws.chiclets = app.chiclets();
                        if reborn_core::envflag::flag("REBORN_CHICLETDEBUG") {
                            eprintln!("chiclets {:?} selected {:?}", app.ws.chiclets.iter().map(|c| (c.0, c.1, c.2)).collect::<Vec<_>>(), app.selected.and_then(|i| app.scene_data.as_ref()?.objects.get(i)).map(|o| o.name.clone()));
                        }
                        app.chiclet_click(arg);
                    }
                    "attr" => {
                        if let (Some(a), Some((n, v))) = (&mut app.attrs, arg.rsplit_once(',')) {
                            a.set_named(n, v.parse().unwrap_or(0.0));
                        }
                    }
                    "export" => {
                        let (w, h) = (nums.first().copied().unwrap_or(640) as usize, nums.get(1).copied().unwrap_or(480) as usize);
                        app.export_image(w, h);
                    }
                    "renderanim" => {
                        let (w, h) = (nums.first().copied().unwrap_or(160) as usize, nums.get(1).copied().unwrap_or(120) as usize);
                        app.render_animation(w, h);
                    }
                    "align" if nums.len() == 2 => app.align(nums[0] as usize, nums[1] as usize),
                    "land" => app.land(),
                    "randomize" => app.randomize(0.3),
                    "convert" => app.convert(&format!("convert to {arg}")),
                    "attrrole" => {
                        if let Some(a) = &mut app.attrs {
                            a.role = nums.first().copied().unwrap_or(0) as usize;
                        }
                    }
                    "attrok" => app.close_attrs(true),
                    "terrain" => app.open_tedit(),
                    "top" => {
                        if let Some(t) = &mut app.tedit {
                            t.run(arg);
                        }
                    }
                    "tpaint" if nums.len() >= 2 => {
                        if let Some(t) = &mut app.tedit {
                            t.paint(nums[0] as f32 / 100.0, nums[1] as f32 / 100.0, nums.get(2) == Some(&1));
                        }
                    }
                    "tok" => app.close_tedit(true),
                    "labvolume" => {
                        if let Some(l) = &mut app.matlab {
                            l.set_volume(nums.first() != Some(&0));
                        }
                    }
                    "labok" => app.close_matlab(true),
                    "labcancel" => app.close_matlab(false),
                    "save" => {
                        app.save();
                    }
                    "tab" => app.ws.switch_tab(nums.first().copied().unwrap_or(0) as usize),
                    // hover:x,y — the element under a workspace point, as if the cursor were there.
                    // hover:x,y — x, y in window pixels (the same frame as the cursor).
                    // press:x,y — the mouse held down on the element at a workspace point (its look only).
                    "press" if nums.len() == 2 => {
                        app.ws.point_at(nums[0], nums[1]);
                        app.ws.hover = app.ws.element_at(nums[0], nums[1]);
                        app.ws.pressed = app.ws.hover;
                        app.ws.pressed_part = app.ws.hover.and_then(|h| app.ws.part_at(h.0, h.1, nums[0], nums[1]).map(|k| (h.0, h.1, k)));
                    }
                    // hover:x,y,ms — the same, the cursor having been there for ms milliseconds.
                    "hover" if nums.len() == 2 || nums.len() == 3 => {
                        app.ws.point_at(nums[0], nums[1]);
                        app.ws.hover = app.ws.element_at(nums[0], nums[1]);
                        app.ws.hover_ms = nums.get(2).map(|&n| n as f32);
                    }
                    "render" => {
                        app.rendered = true;
                        app.stale = false;
                        app.update_doc();
                    }
                    "esc" => app.toggle_render(),
                    // plainkey:<character> — a plain key in the main window (plus for "+").
                    "plainkey" => {
                        app.plain_key(if arg == "plus" { "+" } else { arg });
                    }
                    // viewkey:<0 camera, 1 top, 6 right, 3 front, 7 director> — a view key.
                    "viewkey" => app.view_key(nums.first().copied().unwrap_or(0) as usize),
                    // tabsel / shifttabsel — the Tab key in the main window.
                    "tabsel" => {
                        app.tab_select(false);
                    }
                    "shifttabsel" => {
                        app.tab_select(true);
                    }
                    // nudge:x,y,z — move the selection by thousandths of a unit.
                    "nudge" if nums.len() == 3 => app.nudge(Vec3::new(nums[0] as f32, nums[1] as f32, nums[2] as f32) / 1000.0),
                    // marquee:x0,y0,x1,y1 — press on the document at (x0, y0), drag to (x1, y1)
                    // and let go; marqueehold: the same without letting go.
                    "marquee" | "marqueehold" | "shiftmarquee" if nums.len() == 4 => {
                        app.pick_add(nums[0], nums[1], op == "shiftmarquee", true);
                        app.marquee_move(nums[2], nums[3]);
                        if op != "marqueehold" {
                            app.marquee_drop();
                        }
                    }
                    "menu" => {
                        app.ws.menubar = true;
                        app.ws.open_menu = nums.first().map(|&n| n as usize);
                        app.ws.menu_hover = nums.get(1).map(|&n| n as usize);
                    }
                    _ => eprintln!("bryce-reborn: unknown script step {cmd}"),
                }
            }
        }
        let frame = app.frame();
        let mut ppm = format!("P6\n{} {}\n255\n", ws_w(), ws_h()).into_bytes();
        for p in frame {
            ppm.extend_from_slice(&p[..3]);
        }
        std::fs::write(&out, ppm).expect("write snapshot");
        return;
    }
    let el = EventLoop::new().expect("event loop");
    PROXY.set(std::sync::Mutex::new(el.create_proxy())).ok();
    let mut app = App { time_edits: Default::default(), file_pose: None, timed: false, aa_set: false, ws, scene, source: None, scene_data: None, rendered: false, selected: None, view: 0, doc_camera: None, drag: None, window: None, surface: None, cursor: (0.0, 0.0), matlab: None, clip: Vec::new(), clip_lights: Vec::new(), clip_mat: None, clip_xform: None, dup_src: Default::default(), as_box: Vec::new(), print_size: (640, 480), overlay: None, popup: None, saved_view: None, saved_skies: Default::default(), nano_textures: true, nano_sky_only: false, depth_cue: false, cam_mode: 3, camera_tracks: false, director: false, camera_hidden: false, camera_family: None, path_lines: Vec::new(), sel_path: None, path_base: 0, merged_paths: Vec::new(), other_cam: None, hires: None, hires_rx: None, hires_gen: 0, hires_want: (0, 0), hires_due: None, cam_zone: 0, cam_raw: (0.0, 0.0), cam_raw_seen: false, abs_pointer: false, cam_prewarp: None, tab_cursor: 0, alt_vcr: false, light_pos: Vec::new(), light_file: Vec::new(), solo: None, popup_sub: None, plane_hold: None, plane_menu_icon: None, made: Vec::new(), marquee: None, marquee_xor: false, drag_depth: None, info_hold: None, bitmap: None, stale: false, sun_link: None, cam_anchor: None, view_cams: Vec::new(), info_base: None, camera_name: "Camera".into(), auto_key: true, keys: Default::default(), random_amount: 0.3, obj_flags: Default::default(), obj_la: Default::default(), camera_la: Default::default(), lightlab: None, sel_light: None, more_lights: Vec::new(), dte: None, dte_slot: None, qtex: None, pictedit: None, tpic_src: 0, timeroom: None, ease: Default::default(), paths: Default::default(), flyaround: None, browse: None, picture: None, form: None, doc_res: (640, 480), doc_aa: 1, render_res: RES_1X, report_time: false, time_frames: false, prefs: Prefs::load(), time: 0.0, anim: [0.0, 15.0], popup_ticks: Vec::new(), opts: Opts::default(), aset_vals: [0.0; 3], aset_mode: 0, work_range: None, skyedit: None, skylib: None, objlib: None, form_under: None, playing: None, play_mode: 0, also: Vec::new(), groups: Vec::new(), file_groups: Vec::new(), box_groups: Vec::new(), file_chains: Vec::new(), box_chains: Vec::new(), ungrouped: Vec::new(), motion_cache: Default::default(), group_names: Default::default(), merged: Vec::new(), undo: Vec::new(), redo: Vec::new(), attrs: None, family: None, family_nums: Default::default(), tedit: None, terrain_edited: Default::default(), orig_materials: Vec::new(), mat_edited: Default::default(), links: Vec::new(), link_drag: None, obj_drag: None, node_drag: None, edit_acc: 0, track_rest: Default::default(), key_times: Default::default(), track_times: Default::default(), link_parent: Vec::new(), deleted: Vec::new(), sky_save: None, orig_sky: None, orig_floor: 0.1, modifiers: Default::default(), bryce: bryce.clone() };
    el.run_app(&mut app).expect("run");
}

/// Document Setup render resolutions: render size = document size × num / den.
/// Top-left of a centred setup dialog. Odd sizes round right and down, as the labs (real
/// Document Setup, 394 x 323, sits at y 351; Animation Setup, 350 x 230, at 465, 397).
/// REBORN_FORM_OLD rounds up and left.
fn form_origin(w: i32, h: i32) -> (i32, i32) {
    let k = if reborn_core::envflag::flag("REBORN_FORM_OLD") { 0 } else { 1 };
    ((ws_w() as i32 - w + k) / 2, (ws_h() as i32 - h + k) / 2)
}

/// Document Setup's render resolutions, top to bottom, as the real dialog lists them (ixtx
/// "1 : 0.25" .. "1 : 4.00" on "render res 0..6 title").
const RENDER_RES: [(usize, usize); 7] = [(1, 4), (1, 2), (1, 1), (3, 2), (2, 1), (3, 1), (4, 1)];
/// The 1:1 row of RENDER_RES.
const RES_1X: usize = 2;

/// Document Setup's size list (doc size0..21), top to bottom: Default, Max Recommended, Small,
/// Square, Standard, then panorama, print and film formats at their usual aspect ratios.
const DOC_PRESETS: [(f32, f32); 22] = [
    (640.0, 480.0), (800.0, 600.0), (320.0, 240.0), (480.0, 480.0), (640.0, 480.0), (960.0, 480.0), (1000.0, 400.0),
    (510.0, 660.0), (510.0, 840.0), (420.0, 594.0), (600.0, 400.0), (600.0, 400.0), (640.0, 480.0), (640.0, 480.0),
    (800.0, 480.0), (685.0, 500.0), (940.0, 400.0), (740.0, 400.0), (880.0, 400.0), (572.0, 400.0), (880.0, 400.0), (940.0, 400.0),
];

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Edit ▸ Preferences (prefs.dat): what to open at launch, where new objects go, and whether
/// Save also writes the last render next to the scene.
#[derive(Default)]
struct Prefs {
    reopen_last: bool,
    image_with_scene: bool,
    create_in_view: bool,
    copy_sky: bool,
    last_scene: Option<String>,
    /// Share of the CPU cores used for rendering, percent (10-100); applies at the next launch.
    render_share: u32,
    /// The modern interface (see `modern`); off by default, F11 switches.
    modern_ui: bool,
    /// The classic interface on the whole screen with no title bar (see `classic_fullscreen`).
    fullscreen: bool,
}

/// Render threads for a share (percent) of the cores.
fn render_threads(share: u32) -> usize {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    ((cores * share.clamp(10, 100) as usize).div_ceil(100)).max(1)
}

impl Prefs {
    fn path() -> std::path::PathBuf {
        if let Ok(p) = std::env::var("REBORN_PREFS") {
            return p.into();
        }
        crate::texio::settings_dir().join("prefs.txt")
    }

    fn load() -> Prefs {
        let mut p = Prefs { render_share: 100, ..Default::default() };
        let Ok(t) = std::fs::read_to_string(Self::path()) else { return p };
        for l in t.lines() {
            match l.split_once('=') {
                Some(("reopen_last", v)) => p.reopen_last = v == "1",
                Some(("image_with_scene", v)) => p.image_with_scene = v == "1",
                Some(("create_in_view", v)) => p.create_in_view = v == "1",
                Some(("copy_sky", v)) => p.copy_sky = v == "1",
                Some(("last_scene", v)) if !v.is_empty() => p.last_scene = Some(v.to_string()),
                Some(("render_share", v)) => p.render_share = v.parse().unwrap_or(100),
                Some(("modern_ui", v)) => p.modern_ui = v == "1",
                Some(("fullscreen", v)) => p.fullscreen = v == "1",
                _ => {}
            }
        }
        p
    }

    fn save(&self) {
        let b = |v: bool| if v { "1" } else { "0" };
        let t = format!(
            "reopen_last={}\nimage_with_scene={}\ncreate_in_view={}\ncopy_sky={}\nlast_scene={}\nrender_share={}\nmodern_ui={}\nfullscreen={}\n",
            b(self.reopen_last), b(self.image_with_scene), b(self.create_in_view), b(self.copy_sky), self.last_scene.clone().unwrap_or_default(), self.render_share, b(self.modern_ui), b(self.fullscreen)
        );
        let p = Self::path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).ok();
        }
        std::fs::write(p, t).ok();
    }
}

fn decode_png(b: &[u8]) -> Option<Image> {
    let mut r = png::Decoder::new(std::io::Cursor::new(b)).read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        _ => return None,
    };
    if info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let px = buf[..w * h * ch]
        .chunks_exact(ch)
        .map(|c| match ch {
            1 | 2 => [c[0], c[0], c[0], 255],
            _ => [c[0], c[1], c[2], 255],
        })
        .collect();
    Some(Image { w, h, px })
}

thread_local! {
    /// A pointer position set by the script command cursor:x,y (snapshots have no window).
    static SCRIPT_CURSOR: std::cell::Cell<Option<(i32, i32)>> = const { std::cell::Cell::new(None) };
}

/// The palette option menus' fixed items, as the real program lists them.
/// The selection palette's object types in the order of its icons (timepalette.dat, the
/// children of "selection container"); the four lights that follow are not handled yet.
const SEL_TYPES: [&str; 17] = [
    "sel slabs", "sel planes", "sel terrains", "sel stones", "sel sym lattices", "sel spheres", "sel tori", "sel cylinders", "sel cubes", "sel pyramids", "sel cones", "sel disks",
    "sel squares", "sel radial lights", "sel spotlights", "sel square spotlights", "sel parallel lights",
];
/// A family's name as the original shows it: "Default Family" for 0, "Family N + 1" after
/// (family.rs).
fn family_name(n: u32) -> String {
    if n == 0 { "Default Family".into() } else { format!("Family {}", n + 1) }
}
const SELPAL_MENU: [&str; 9] = ["!Select Camera", "Select Meshes>", "!Select Groups", "-", "Select Inverse", "Select All", "Select None", "-", "Alternate VCR Mode"];
const NANO_MENU: [&str; 15] = ["Sky Only", "Full Scene", "Wireframe", "-", "Auto-Update", "-", "Current View", "Director's View", "Camera View", "From Top", "From Right", "From Front", "From Left", "From Back", "From Bottom"];
const VIEW_MENU: [&str; 10] = ["Director's View", "Camera View", "From Top", "From Right", "From Front", "From Left", "From Back", "From Bottom", "-", "Reset Views"];
const CAMERA_MENU: [&str; 8] = ["Center Scene", "Center Selection", "Eye-Level Camera", "-", "Camera >> Director", "Director >> Camera", "-", "Edit Current Camera..."];
const TRACKBALL_MENU: [&str; 4] = ["Trackball", "Center to Selection", "Tripod", "Free Camera"];
const RENDER_MENU: [&str; 22] = [
    "AntiAliasing Off", "AntiAliasing [Normal Quality]", "AntiAliasing Fine Art [Slow]", "-",
    "Spatial Optimization Off", "Spatial Optimization Low", "Spatial Optimization High", "-",
    "Report Render Time", "-",
    "Perspective Render", "360 Panorama Render", "Mask Render", "Distance Render", "Altitude Render", "-",
    "Default 480:360", "Small 320:240", "Standard 640:480", "Super 16mm 640:384", "Cinemascope 640:240", "Photo 768:512",
];
const RENDER_SIZES: [(usize, usize); 6] = [(480, 360), (320, 240), (640, 480), (640, 384), (640, 240), (768, 512)];
const DISPERSE_MENU: [&str; 8] = ["2D Disperse", "2D Disperse Rotate", "2D Disperse Size", "2D Disperse Size/Rotate", "3D Disperse", "3D Disperse Rotate", "3D Disperse Size", "3D Disperse Size/Rotate"];
const SKY_MENU: [&str; 9] = ["Auto Update", "Link Sun to View", "-", "Stratus Clouds", "Cumulus Clouds", "-", "Reset Sky", "-", "Edit Sky&Fog..."];

/// Settings the option menus tick, at the states real duck opens with.
struct Opts {
    /// Nano preview: 0 Sky Only, 1 Full Scene, 2 Wireframe; Auto-Update; the view row.
    nano_mode: usize,
    nano_auto: bool,
    nano_view: usize,
    /// Spatial Optimization Off / Low / High; Perspective / 360 / Mask / Distance / Altitude.
    spatial: usize,
    render_kind: usize,
    /// Resize, rotate, reposition: 0 object, 1 world, 2 camera space.
    space: [usize; 3],
    disperse: usize,
    sky_auto: bool,
    link_sun: bool,
    stratus: bool,
    cumulus: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { nano_mode: 1, nano_auto: true, nano_view: 0, spatial: 0, render_kind: 0, space: [1; 3], disperse: 0, sky_auto: false, link_sun: true, stratus: false, cumulus: false }
    }
}

/// Native popup text size: helvetica 10.5 sets "Working Range High" 96 px wide as the real
/// menu's font does (its caps are 8 px tall).
const POPUP_SIZE: f32 = 10.5;

/// Animation Setup's "Current" menu, top to bottom (real capture).
const ASET_MODES: [&str; 3] = ["Current Time", "Working Range Low", "Working Range High"];

/// A time as Animation Setup's hour / minute / second / frame fields and its frame number.
/// Whole frames are truncated: real shows duck's 20.05 s at 15 fps as 20:00 / 300 and
/// oldcanyon's 10.03 s at 24 fps as 10:00 / 240 (REBORN_ASET_ROUND rounds).
fn aset_split(t: f32, fps: f32) -> ([f32; 4], f32) {
    let n = if reborn_core::envflag::flag("REBORN_ASET_ROUND") { (t * fps).round() } else { (t * fps + 1e-3).floor() };
    let s = (n / fps).floor();
    ([(s / 3600.0).floor(), ((s / 60.0) % 60.0).floor(), s % 60.0, n - s * fps], n)
}

/// Popups in the native menu look (REBORN_POPUP_OLD: the earlier boxed list).
fn native_popup() -> bool {
    !reborn_core::envflag::flag("REBORN_POPUP_OLD")
}

/// Where an old-style options popup sits: (left, top, width), kept on screen.
fn popup_box(items: &[String], x: i32, y: i32) -> (i32, i32, i32) {
    let w = items.iter().map(|s| s.len()).max().unwrap_or(4) as i32 * 8 + 14;
    let h = items.len() as i32 * 12 + 6;
    (x.min(ws_w() as i32 - w).max(0), y.min(ws_h() as i32 - h).max(0), w)
}

/// Read a BMP or PNG.
/// Whether this scene has been opened here before; a scene asked about is on the list from then
/// on (opened.txt in the settings folder). It stands in for what the original leaves beside a
/// scene it has opened (see `load_scene`). REBORN_OPEN_SEEN=1 / 0 answers without the list;
/// snapshot runs answer yes and leave the list alone.
fn open_seen(path: &str) -> bool {
    if let Ok(v) = std::env::var("REBORN_OPEN_SEEN") {
        return v != "0";
    }
    if std::env::var_os("REBORN_SNAPSHOT").is_some() {
        return true;
    }
    let key = std::fs::canonicalize(path).map(|p| p.display().to_string()).unwrap_or_else(|_| path.to_string());
    let list = crate::texio::settings_dir().join("opened.txt");
    let text = std::fs::read_to_string(&list).unwrap_or_default();
    if text.lines().any(|l| l == key) {
        return true;
    }
    std::fs::create_dir_all(crate::texio::settings_dir()).ok();
    std::fs::write(&list, format!("{text}{key}\n")).ok();
    false
}

fn load_image(p: &std::path::Path) -> Option<Image> {
    let b = std::fs::read(p).ok()?;
    reborn_core::import::decode_bmp(&b).or_else(|| decode_png(&b))
}

/// The soft shadow under a floating dialog. Measured on the original as the ratio of each pixel
/// after and before a dialog opens over the duck wireframe (Document Setup 394 x 323 and
/// Animation Setup 350 x 230, real/dset_duck and real/aset_duck against real/wf_duck/s0): the
/// same shadow for both sizes, nothing above or left of the dialog, 0.302 of the backdrop at the
/// right and bottom edges and gone 29 px out, rising over about 40 px from 3 px inside the top
/// and left edges. That is a box from (21, 24) inside the dialog's corner to 5 px past its far
/// corner, at full strength, under the blur of Axiom's shadow maker (Axiom.dll 0x10075050: 1-2-1
/// passes over a 16-bit line at spacings r, then half of it rounded up, down to 1) with r = 11:
/// mean error of the ratio 0.0037 on both dialogs (the edges fitted on the first), against 0.0114
/// for the Gaussian this replaces. Not explained: a stepped stretch of the far ends (up to 0.09
/// there), and which routine draws it (the library's own element shadows, 10 px off with blur
/// 12 in the dialog files, are not built when the dialog opens: gdb, real/shprobe).
/// REBORN_DLG_NOSHADOW: none. REBORN_DLG_SHADOW_OLD: the Gaussian (10 px off, sigma 6, 0.635).
///
/// What draws it, found since: the program itself, from five grey pictures in system.dat ("top
/// shadow" 32 x 44, "right shadow" 32 x 45, "corner shadow" 32 x 32, "left shadow" 43 x 32,
/// "bottom shadow" 45 x 32; loaded at Bryce 3D.exe 0x50c940). A dialog is a window of its own,
/// 29 px larger than its panel to the right and below (gdb, real/shp5: the shadowed pixels are
/// in a second 288 x 79 surface for the 259 x 50 save question), and the screen behind is
/// multiplied by the pictures there: right of the panel the top picture's 44 rows and then the
/// right picture stretched over the rest of the height, below it the left picture's 43 columns
/// and then the bottom picture stretched over the rest of the width, the corner picture at the
/// far corner, all cut at 29 px. The stretch is the library's nearest-neighbour resample
/// (0x50dec0 / 0x50e090 call CImage::Resample with filter 0, Axiom.dll 0x10064750): shrinking
/// (0x10076f40) takes source floor(i * 45 / n); enlarging (0x10077070) takes row
/// floor(y * 44 / (n - 1)) and gives source column k the pixels from floor(k * n / 45).
/// The multiply, measured: a grey g scales by g + (g >> 7) of 256, rounded down.
/// Against three original dialogs (259 x 50, 394 x 323, 350 x 230; real/nd_sph, dset_duck,
/// aset_duck) every shadowed pixel is then exact but 26 per dialog, the last four columns of the
/// left picture and of the stretched bottom one where g is under 128: those are one level
/// brighter, (v * g + 255) >> 8, which is what is done here for them (measured only; the
/// routine that makes the difference is not read). REBORN_DLG_SHADOW_FIT: the fitted blurred box
/// below, which is also what is drawn when system.dat has no such pictures.
fn drop_shadow(bryce: &std::path::Path, px: &mut [[u8; 4]], w: usize, h: usize, (x0, y0, dw, dh): (i32, i32, i32, i32)) {
    if reborn_core::envflag::flag("REBORN_DLG_NOSHADOW") {
        return;
    }
    static ART: std::sync::OnceLock<Option<[std::sync::Arc<reborn_core::picture::Image>; 5]>> = std::sync::OnceLock::new();
    let art = ART.get_or_init(|| {
        let ui = reborn_core::ui::UiFile::load(&bryce.join("Data").join("system.dat")).ok()?;
        let get = |n: &str, w: usize, h: usize| ui.images.get(n).filter(|i| i.w == w && i.h == h).cloned();
        Some([get("top shadow", 32, 44)?, get("right shadow", 32, 45)?, get("corner shadow", 32, 32)?, get("left shadow", 43, 32)?, get("bottom shadow", 45, 32)?])
    });
    if let (Some([top, right, corner, left, bottom]), false) = (art, reborn_core::envflag::flag("REBORN_DLG_SHADOW_FIT") || reborn_core::envflag::flag("REBORN_DLG_SHADOW_OLD")) {
        const M: i32 = 29;
        let mut mul = |x: i32, y: i32, g: u8, tail: bool| {
            if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                return;
            }
            let g = g as u32;
            let p = &mut px[y as usize * w + x as usize];
            for c in p.iter_mut().take(3) {
                let v = *c as u32;
                *c = if tail && g < 128 { (v * g + 255) >> 8 } else { (v * (g + (g >> 7))) >> 8 } as u8;
            }
        };
        // Right of the panel: the top picture, then the right one over the rest of the height.
        let n = dh - 44;
        for y in 0..dh {
            let (img, sy) = if y < 44 {
                (top, y)
            } else if n < 45 {
                (right, (y - 44) * 45 / n)
            } else {
                (right, (y - 44) * 44 / (n - 1))
            };
            for x in 0..M {
                mul(x0 + dw + x, y0 + y, img.px[sy as usize * img.w + x as usize][0], false);
            }
        }
        // Below it: the left picture, then the bottom one over the rest of the width.
        let n = dw - 43;
        for x in 0..dw {
            let (img, sx, tail) = if x < 43 {
                (left, x, x >= 39)
            } else if n < 45 {
                (bottom, (x - 43) * 45 / n, x >= dw - 4)
            } else {
                // Source column k starts at floor(k * n / 45): the last k that starts at or before.
                let d = x - 43;
                let mut k = (d * 45 / n).min(44);
                while k < 44 && (k + 1) * n / 45 <= d {
                    k += 1;
                }
                while k > 0 && k * n / 45 > d {
                    k -= 1;
                }
                (bottom, k, x >= dw - 4)
            };
            for y in 0..M {
                mul(x0 + x, y0 + dh + y, img.px[y as usize * img.w + sx as usize][0], tail);
            }
        }
        for y in 0..M {
            for x in 0..M {
                mul(x0 + dw + x, y0 + dh + y, corner.px[y as usize * corner.w + x as usize][0], false);
            }
        }
        return;
    }
    if !reborn_core::envflag::flag("REBORN_DLG_SHADOW_OLD") {
        // The blur's answer to a step: STEP[REACH + t] is the level t pixels past the edge.
        const REACH: i32 = 23;
        static STEP: std::sync::OnceLock<Vec<u32>> = std::sync::OnceLock::new();
        let step = STEP.get_or_init(|| {
            let n = 4 * REACH as usize;
            let mut line: Vec<u32> = (0..n).map(|i| if i >= n / 2 { 0xffff } else { 0 }).collect();
            let mut cur = 11usize;
            while cur > 0 {
                let (first, last) = (line[0], line[n - 1]);
                for k in 0..cur.min(n) {
                    let mut prev = first;
                    let mut i = k;
                    while i < n {
                        let v = line[i];
                        let next = if i + cur < n { line[i + cur] } else { last };
                        line[i] = (prev + 2 * v + next + 2) >> 2;
                        prev = v;
                        i += cur;
                    }
                }
                cur = if cur == 1 { 0 } else { (cur + 1) >> 1 };
            }
            line[n / 2 - REACH as usize..n / 2 + REACH as usize + 1].to_vec()
        });
        let at = |t: i32| if t < -REACH { 0 } else if t > REACH { 0xffff } else { step[(t + REACH) as usize] };
        // How much of the blurred box covers a pixel along one axis, of 0xffff.
        let cover = |p: i32, a: i32, b: i32| at(p - a) - at(p - b);
        let (ax, bx, ay, by) = (x0 + 21, x0 + dw + 5, y0 + 24, y0 + dh + 5);
        for y in (ay - REACH).max(0)..(by + REACH + 1).min(h as i32) {
            let cy = cover(y, ay, by) as u64;
            for x in (ax - REACH).max(0)..(bx + REACH + 1).min(w as i32) {
                if x >= x0 && x < x0 + dw && y >= y0 && y < y0 + dh {
                    continue;
                }
                let s = cy * cover(x, ax, bx) as u64 / 0xffff;
                let p = &mut px[y as usize * w + x as usize];
                for c in 0..3 {
                    p[c] = (p[c] as u64 * (0xffff - s) / 0xffff) as u8;
                }
            }
        }
        return;
    }
    let (off, sigma, strength) = (10.0f32, 6.0f32, 0.635f32);
    // erf (Abramowitz and Stegun 7.1.26, error under 1.5e-7).
    let erf = |x: f32| {
        let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
        let y = 1.0 - (((((1.061_405_4 * t - 1.453_152_1) * t) + 1.421_413_7) * t - 0.284_496_74) * t + 0.254_829_6) * t * (-x * x).exp();
        if x < 0.0 { -y } else { y }
    };
    let k = 1.0 / (sigma * std::f32::consts::SQRT_2);
    // Coverage of the blurred box along one axis at pixel centre p.
    let cover = |p: f32, a: f32, b: f32| 0.5 * (erf((b - p) * k) - erf((a - p) * k));
    let (sx0, sy0) = (x0 as f32 + off, y0 as f32 + off);
    let (sx1, sy1) = (sx0 + dw as f32, sy0 + dh as f32);
    let reach = (3.0 * sigma) as i32 + 1;
    for y in (y0 + off as i32 - reach).max(0)..(y0 + dh + off as i32 + reach).min(h as i32) {
        let fy = cover(y as f32 + 0.5, sy0, sy1);
        for x in (x0 + off as i32 - reach).max(0)..(x0 + dw + off as i32 + reach).min(w as i32) {
            if x >= x0 && x < x0 + dw && y >= y0 && y < y0 + dh {
                continue;
            }
            let f = 1.0 - strength * fy * cover(x as f32 + 0.5, sx0, sx1);
            let p = &mut px[y as usize * w + x as usize];
            for c in 0..3 {
                p[c] = (p[c] as f32 * f).round() as u8;
            }
        }
    }
}
