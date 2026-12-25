//! Deep Texture Editor (Objects ▸ Edit 3d Textures…, or a texture tray's edit button in the
//! Materials Lab), over dteditors.dat: the texture's components (up to three) each with a
//! preview, three-colour map, colour/alpha/bump outputs, colour mode, random and reset; the
//! combined result; blend modes; the filter, noise and phase panels; and the noise editor.
//! The texture model is `reborn_core::btexture`; art comes from the user's install at runtime.

use crate::matlab::LabResult;
use crate::numbox::{DlgKey, EditBox, Rule};
use reborn_core::bnoise::Perm;
use reborn_core::btexture::{Component, Filter, Texture};
use reborn_core::picture::Image;
use reborn_core::ui::{blit, UiFile};
use std::sync::Arc;

pub const W: i32 = 640;
pub const H: i32 = 480;
const FILTER_PANEL: (i32, i32) = (24, 262);
const NOISE_PANEL: (i32, i32) = (409, 274);
const PHASE_PANEL: (i32, i32) = (409, 347);
const NEDIT: (i32, i32) = (166, 114);
/// Filter kinds the renderer implements (shown by number).
const FILTER_KINDS: i32 = 14;
/// Noise types the renderer implements exactly (bnoise::supported), shown by number.
const NOISE_TYPES: [u32; 20] = [0, 1, 2, 4, 5, 6, 7, 9, 10, 11, 12, 15, 16, 17, 19, 20, 23, 24, 25, 26];
/// Colour map modes the renderer evaluates: off, gradient, linear, smooth, jittered.
const COLOUR_MODES: [i32; 5] = [0, 4, 5, 6, 7];

fn next_noise(t: u32, back: bool) -> u32 {
    let k = NOISE_TYPES.iter().position(|&n| n == t).unwrap_or(0);
    let n = NOISE_TYPES.len();
    NOISE_TYPES[if back { (k + n - 1) % n } else { (k + 1) % n }]
}

/// The blend-mode menu (real/dteb: oldcanyon's WAVE60, a click on "blend mode 0"): 19 items,
/// the stored mode is the item's index (Combine 1 and Blend Slope 10 on WAVE60, ticked).
pub const BLEND_MENU: [&str; 19] = ["Parallel", "Combine", "Average", "Multiply", "Maximum", "Minimum", "Add", "Sub", "Blend v1", "Blend v2", "Blend Slope", "Blend Altitude", "Blend Orientation", "Fast Slope", "Blend Random", "Blend Min", "Blend Max", "Proc Blend", "Difference"];

/// The filter panel's function menu (real/dtef: WAVE60 component 1, kind 9 ticked); the kind
/// is the item's index.
/// The noise editor's "Type" menu (dteditors.dat, in file order), indexed by the noise type
/// (WAVE60 component 1: 5, "RND Linear", as real/dten shows).
pub const NOISE_MENU: [&str; 27] = ["Nothing", "Sine", "Square", "Triangle", "RND Discrete", "RND Linear", "RND Continuous", "RND Saw", "Vortex Noise", "Fractal", "Turbulence", "Spots", "Fract Stone", "Triangles Discrete", "Square Lines", "Sparse RND Paths", "RND Lines", "Waves", "Liquid", "Linear Sine", "Stucco Noise", "Stone Cliff", "Multifractal", "Leopard", "Techno", "Distance Origin", "Time Random"];
/// Its "Mode" menu, indexed by the accumulator (WAVE60 component 1: 4, "MultiFractal").
pub const NMODE_MENU: [&str; 13] = ["Standard", "Irregular", "More Irregular", "Maximum", "MultiFractal", "With Rotation", "Minimum", "Multiply", "Difference", "Minimum90", "Maximum90", "Auto-phased", "Displaced Max"];

/// A colour map's menu (dteditors.dat menu 0x3ec, opened at 0x479abd): the space the colours are in
/// (0x479b9f: 0x40 for HLS), then the mode, the item's place after the line.
pub const COLOUR_MENU: [&str; 20] = ["RGB", "HLS", "-", "None", "Red or Hue", "Green or Light", "Blue or Saturation", "Spline Interpol", "Linear Interpol2", "Linear Interpol3", "Randomized", "EarthMap", "Banded", "Perturbed", "Interferences", "Interpol+Interferences", "Altitude", "Spline with Snow", "Slope", "Orient"];

pub const FILTER_MENU: [&str; 14] = ["None", "Quantize (Xa+b, c)", "SawWave(Xa+b)", "Sin(aX)+b", "Abs(aX+b)", "(X pwr a)+ b", "Gaussian(a(X+ b))", "Clip aX+b", "Xb+a(Altitude-Slope)", "X(a*Slope+b)", "X(a*Altitude+b)", "X(a*Orientation+b)", "Smooth Clip aX+b", "Snow Puddles"];

pub struct Dte {
    /// A menu the editor asks the app to open: (owner, items, ticked items).
    pub menu: Option<(String, Vec<String>, Vec<usize>)>,
    /// The texture library's window was asked for.
    pub wants_library: bool,
    library: Option<crate::matlab::Library>,
    ui: UiFile,
    background: Image,
    pub tex: Texture,
    /// OK or Cancel, while the button is held.
    pub held: Option<crate::form::Held>,
    /// The components it was opened with, which the reset buttons put back.
    first: Vec<Component>,
    perm: Arc<Perm>,
    /// Component the panels edit (0..ncomp), 3 = the combined result (filter only).
    pub comp: usize,
    /// Preview shape: 0 flat, 1 cube, 2 sphere.
    pub shape: usize,
    /// Which panel the "rocks" show: 0 noise, 1 filter, 2 phase.
    pub panel: usize,
    /// Which of the noise, filter and phase panels show. Real opens the editor with none
    /// (real/dte2) and each rock adds its own, the others staying (real/dte4: noise, then filter,
    /// then phase, all three showing).
    pub open: [bool; 3],
    /// Noise editor open on (component, phase=true / noise=false); direction or frequency page.
    pub nedit: Option<(usize, bool, bool)>,
    previews: Vec<Image>,
    /// Field being typed into: (element, text).
    editing: Option<(String, EditBox)>,
    /// Colour dialog for component k colour j.
    pub colordlg: Option<(usize, usize, crate::colordlg::ColorDialog)>,
    bryce: std::path::PathBuf,
    status: String,
    /// Under the cursor: the element's help line (shown in the status line) and its prelite
    /// image with its place.
    hover: Option<(String, Option<(String, i32, i32)>)>,
    /// A help line has been shown: from then on the status line is empty with none, the editor's
    /// name no longer (real/ta1 s6 and s8, ta2 s18). REBORN_DTE_NAMEBACK: the name comes back.
    helped: bool,
}

/// A plain component: 3D noise of type 12 (the widest-ranging of the exact types), 4 octaves,
/// black to white.
pub fn default_component() -> Component {
    Component {
        has_colour: true,
        flags: 2,
        bump_on: false,
        ntype: 12,
        mode: 2,
        octaves: 4,
        acc: 0,
        m: [4.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 4.0],
        turb: 0.0,
        t_type: 0,
        t_mode: 2,
        t_oct: 1,
        t_acc: 0,
        t: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        filter: Filter { kind: 0, n: 0, gain: 0.5, bias: 0.5 },
        colour: reborn_core::btexture::ColourMap { mode: 4, space: 0, c: [[0, 0, 0], [128, 128, 128], [255, 255, 255]] },
        np: [0, 0, 4, 4, 4],
        // phase_matrix of this is the identity `t` above.
        tp: [270, 0, 360, 360, 360],
    }
}

/// A new one-component texture placed in object space (for objects without a texture).
pub fn new_texture() -> Texture {
    Texture {
        home: Default::default(),
        raw: Vec::new(),
        ncomp: 1,
        outputs: 2,
        blend: [0, 0],
        ops: [0, 0],
        vsel: [0, 0],
        gturb: None,
        gturb_fresh: false,
        gt_typed: false,
        head: Default::default(),
        sel: 0,
        cops: [0, 0],
        gfilter: None,
        colour: reborn_core::btexture::ColourMap { mode: 0, space: 0, c: [[0, 0, 0], [128, 128, 128], [255, 255, 255]] },
        stored_colour: [128, 128, 128],
        comps: vec![default_component()],
        mapping: reborn_core::btexture::Mapping { mode: 0, flags: 0, scale: [0.0; 3], offset: [0.0; 3], quat: [0.0; 4], picture: false },
        name: String::new(),
    }
}

impl Dte {
    pub fn open(bryce: &std::path::Path, tex: &Texture, perm: Arc<Perm>) -> Option<Dte> {
        let ui = UiFile::load(&bryce.join("Data").join("dteditors.dat")).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        let mut bg = Image { w: W as usize, h: H as usize, px: vec![[60, 60, 60, 255]; (W * H) as usize] };
        if let Some(i) = ui.images.get("dte background") {
            reborn_core::ui::copy_art(&mut bg.px, bg.w, bg.h, i, 0, 0);
        }
        let mut tex = tex.clone();
        if tex.comps.is_empty() {
            tex.comps.push(default_component());
            tex.ncomp = 1;
        }
        let mut d = Dte { menu: None, wants_library: false, library: None, ui, background: bg, tex, perm, comp: 0, shape: 0, panel: 0, open: [reborn_core::envflag::flag("REBORN_DTE_OLD"), false, false], nedit: None, previews: Vec::new(), editing: None, colordlg: None, bryce: bryce.to_path_buf(), status: String::new(), hover: None, helped: false, first: Vec::new(), held: None };
        d.first = d.tex.comps.clone();
        d.update_previews();
        Some(d)
    }

    /// The cursor moved to (x, y) in the editor. Real (real/dteh, oldcanyon): the status line
    /// shows the element's help line from dteditors.dat ("ok", "Render Preview:  cube", "Noise
    /// Dialog", "Color Mode", "Texture Library...") and buttons with a prelite state show it.
    /// The smallest element under the cursor that has help or a prelite wins; panel elements
    /// count only while their panel shows. Returns whether the look changed. REBORN_DTE_NOHOVER:
    /// none.
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        // While OK or Cancel is held it stays the one pointed at (real/ei6 s9, s15).
        if self.held.is_some() {
            return false;
        }
        if self.colordlg.is_some() {
            let (x, y) = self.colour_at(x, y);
            let r = self.colordlg.as_mut().unwrap().2.motion(x, y);
            return self.color_result(r) != LabResult::None;
        }
        if reborn_core::envflag::flag("REBORN_DTE_NOHOVER") || reborn_core::envflag::flag("REBORN_DTE_OLD") {
            return false;
        }
        let shown = |n: &str| {
            let panel = |p: &str| n.starts_with(p) && !n.ends_with(" rock") && !n.ends_with(" background");
            !(panel("filter ") && !self.open[1] || panel("noise ") && !self.open[0] || panel("phase ") && !self.open[2] || n.starts_with("nedit") && self.nedit.is_none())
        };
        let mut best: Option<(i32, String, Option<(String, i32, i32)>)> = None;
        for e in &self.ui.elements {
            let help = self.ui.help.get(&e.name).and_then(|h| h.first()).cloned();
            // Only buttons with flag 0x800 light (imel flags; as the lab's zoom buttons and memory dots;
            // "add texture", 0x33, has a prelite image but real does not show it).
            let pre = e.states.first().filter(|s| s.ends_with("prelite") && e.imel.is_some_and(|(_, f)| f & 0x800 != 0)).and_then(|s| {
                // Some state names carry a stray leading byte ("Fcube prelite"), and the shape
                // buttons' lit art is filed as "<shape> hilite" (there is no "cube prelite").
                let t = s.get(1..).unwrap_or("");
                let alt = t.replace("prelite", "hilite");
                [s.as_str(), t, alt.as_str()].into_iter().find(|n| self.ui.images.contains_key(*n)).map(|n| n.to_string())
            });
            if help.is_none() && pre.is_none() || !shown(&e.name) {
                continue;
            }
            let r = self.el(&e.name);
            if r.2 <= r.0 || r.3 <= r.1 || x < r.0 || x >= r.2 || y < r.1 || y >= r.3 {
                continue;
            }
            let area = (r.2 - r.0) * (r.3 - r.1);
            if best.as_ref().map_or(true, |b| area < b.0) {
                best = Some((area, help.unwrap_or_default(), pre.map(|p| (p, r.0, r.1))));
            }
        }
        if reborn_core::envflag::flag("REBORN_DTE_DEBUG") {
            eprintln!("dte hover {x},{y}: {best:?}");
        }
        let h = best.map(|(_, t, p)| (t, p));
        let changed = h != self.hover;
        self.hover = h;
        self.helped |= self.hover.as_ref().is_some_and(|h| !h.0.is_empty()) && !reborn_core::envflag::flag("REBORN_DTE_NAMEBACK");
        changed
    }

    fn el(&self, name: &str) -> (i32, i32, i32, i32) {
        let Some(e) = self.ui.elements.iter().find(|e| e.name == name) else { return (0, 0, 0, 0) };
        // Panel elements are placed relative to their panel.
        let (dx, dy) = if name.starts_with("filter ") && !matches!(name, "filter background" | "filter rock") {
            FILTER_PANEL
        } else if name.starts_with("noise ") && !matches!(name, "noise background" | "noise rock") {
            NOISE_PANEL
        } else if name.starts_with("phase ") && !matches!(name, "phase background" | "phase rock") {
            PHASE_PANEL
        } else if name.starts_with("nedit ") && name != "nedit background" || name.ends_with("D noise") || name == "octaves text" {
            NEDIT
        } else {
            (0, 0)
        };
        (e.rect.left + dx, e.rect.top + dy, e.rect.right + dx, e.rect.bottom + dy)
    }

    /// Texture with only component k (k < ncomp), for its preview.
    fn single(&self, k: usize) -> Texture {
        let mut t = self.tex.clone();
        t.comps = vec![self.tex.comps[k].clone()];
        t.ncomp = 1;
        t.gfilter = None;
        t
    }

    /// Bryce's flat preview (0x5b16e0, shape 0): at (u, v) = (x / n, 1 - y / n) the point
    /// (0.2 u, 0.2 v, 0), slope |u|, altitude v; colour when a component has its colour output,
    /// else the value as grey (trunc(254 v)) when one has alpha, else 0x7f7f7f; then lit through
    /// the normal (0, 0, 1) less 10 times the bump vector when a component bumps (the combination:
    /// any component's bump word): s = (nz + 1) / 2 + 0.8 ny, clamped to [0, 2], each channel
    /// trunc(c s) clamped to 255. REBORN_DTE_NOPSHADE: unlit, as before.
    ///
    /// The cube (shape 1): A = (x - c - 12) / c, B = (c - 12 - y) / c with c = n / 2; where both
    /// are negative the front face, point (0.2 A, 0.2 B, 0), normal z; where A > B the right
    /// face, point (0, 0.2 (B - A), 0.2 A), normal x; else the top, point (0.2 (A - B), 0, 0.2 B),
    /// normal y; slope 1 - |ny|, orientation |ny|, altitude 1 + 3 py.
    /// The sphere (shape 2): d = (x - c, c - y), r = |d|, normal (dx, dy, c - r) normalised;
    /// inside r <= c the point is 0.2 times the normal, outside it is the origin; slope 1 - |ny|,
    /// orientation nx clamped to [0, 1], altitude 1 - y / n.
    fn render_flat(&self, t: &Texture, n: usize, sc: f64, whole: bool) -> Image {
        shaped(t, &self.perm, self.shape, n, sc, whole)
    }

    fn render(&self, t: &Texture, n: usize, whole: bool) -> Image {
        // Flat previews sample as the Materials Lab tray thumbnails do (labthumbs: point
        // (u * 0.2, v * 0.2, 0) with the slope globals from u and v). Fitted on real/dte3, where
        // all four previews show that large-scale picture. REBORN_DTE_OLDPREVIEW: ours as before.
        if (self.shape == 0 || !reborn_core::envflag::flag("REBORN_DTE_OLDSHAPES")) && !reborn_core::envflag::flag("REBORN_DTE_OLDPREVIEW") {
            let sc = std::env::var("REBORN_DTE_PSCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(0.2);
            if !reborn_core::envflag::flag("REBORN_DTE_NOPSHADE") {
                return self.render_flat(t, n, sc, whole);
            }
            let [c, _, _] = reborn_core::labthumbs::thumbnails_scaled(t, &self.perm, n, sc);
            return Image { w: n, h: n, px: c };
        }
        let g = reborn_core::btexture::Globals { g358: 0.0, g500: 0.0, g388: 1.0 };
        let mut px = vec![[0u8, 0, 0, 255]; n * n];
        for y in 0..n {
            for x in 0..n {
                let (u, v) = (x as f64 / n as f64 * 2.0 - 1.0, y as f64 / n as f64 * 2.0 - 1.0);
                let (p, shade) = match self.shape {
                    2 => {
                        let r2 = u * u + v * v;
                        if r2 > 1.0 {
                            px[y * n + x] = [30, 30, 34, 255];
                            continue;
                        }
                        let z = (1.0 - r2).sqrt();
                        ([u * 2.0, -v * 2.0, z * 2.0], (0.3 + 0.7 * (z * 0.8 + 0.2 * -v).max(0.0)) as f32)
                    }
                    1 => ([u * 2.0 + v * 0.7, -v * 2.0, (u - v) * 0.8], if v < -0.3 { 1.0 } else { 0.8 }),
                    _ => ([u * 2.0, -v * 2.0, 0.37], 1.0),
                };
                let (val, col) = t.eval(&self.perm, p, &g);
                let c = if t.colour_known() || t.comps.iter().any(|c| c.has_colour) { [col[2] as f32, col[1] as f32, col[0] as f32] } else { [val as f32 * 255.0; 3] };
                px[y * n + x] = [(c[0] * shade) as u8, (c[1] * shade) as u8, (c[2] * shade) as u8, 255];
            }
        }
        Image { w: n, h: n, px }
    }

    /// An item chosen from a menu this editor asked for.
    pub fn menu_choose(&mut self, owner: &str, item: &str) {
        if let Some((k, phase)) = self.nedit.map(|(k, p, _)| (k, p)) {
            let pick = |menu: &[&str]| menu.iter().position(|s| *s == item.trim_end());
            if owner == "dte ntype" {
                if let Some(v) = pick(&NOISE_MENU) {
                    let c = self.comp_mut(k);
                    *if phase { &mut c.t_type } else { &mut c.ntype } = v as u32;
                }
                return;
            }
            if owner == "dte nmode" {
                if let Some(v) = pick(&NMODE_MENU) {
                    let c = self.comp_mut(k);
                    *if phase { &mut c.t_acc } else { &mut c.acc } = v as u32;
                }
                return;
            }
        }
        if let (Some(k), Some(v)) = (owner.strip_prefix("dte colour ").and_then(|k| k.parse::<usize>().ok()), COLOUR_MENU.iter().position(|s| *s == item)) {
            if let Some(map) = if k == 0 { Some(&mut self.tex.colour) } else { self.tex.comps.get_mut(k - 1).map(|c| &mut c.colour) } {
                match v {
                    0 | 1 => map.space = 0x40 * v as i32,
                    _ => map.mode = v as i32 - 3,
                }
                self.settled();
            }
            return;
        }
        if owner == "dte filter" {
            if let Some(v) = FILTER_MENU.iter().position(|s| *s == item) {
                self.filter_mut().kind = v as i32;
                self.update_previews();
            }
            return;
        }
        if let (Some(k), Some(v)) = (owner.strip_prefix("dte blend ").and_then(|k| k.parse::<usize>().ok()), BLEND_MENU.iter().position(|s| *s == item)) {
            if k < 2 {
                self.tex.blend[k] = v as i32;
                self.settled();
            }
        }
    }

    /// How many components the texture has (0x478e30). The others keep their settings.
    fn set_count(&mut self, n: usize) {
        while self.tex.comps.len() < n {
            self.tex.comps.push(default_component());
        }
        self.tex.ncomp = n;
        if self.comp < 3 {
            self.comp = self.comp.min(n - 1);
        }
        self.settled();
    }

    /// The texture's outputs, blend modes or number of components changed. REBORN_DTE_NOSETTLE:
    /// the components went together as in the file whatever was changed.
    fn settled(&mut self) {
        if !reborn_core::envflag::flag("REBORN_DTE_NOSETTLE") {
            self.tex.settle();
        }
        self.update_previews();
    }

    fn groups(&mut self) -> &crate::matlab::Library {
        let b = &self.bryce;
        self.library.get_or_insert_with(|| crate::matlab::texture_library(b))
    }

    /// The textures of the library's group shown as "name>".
    pub fn submenu(&self, item: &str) -> Vec<String> {
        let n = item.trim_end_matches('>');
        self.library.iter().flatten().find(|g| g.0 == n).map_or(Vec::new(), |g| g.1.iter().map(|t| t.0.clone()).collect())
    }

    /// A texture out of the menu of the combination's name.
    pub fn choose_texture(&mut self, item: &str, group: usize) {
        if let Some(reborn_core::matrec::Tex::Proc(t)) = self.groups().get(group).and_then(|g| g.1.iter().find(|t| t.0 == item)).map(|t| t.1.clone()) {
            self.take(&t);
        }
    }

    /// The whole texture is another now (0x47833c..0x478692).
    pub fn take(&mut self, t: &Texture) {
        self.tex = t.clone();
        if self.comp < 3 {
            self.comp = self.comp.min(self.tex.ncomp.max(1) - 1);
        }
        self.update_previews();
    }

    pub fn perm(&self) -> &Perm {
        &self.perm
    }

    pub fn update_previews(&mut self) {
        let mut v = vec![self.render(&self.tex, 100, true)];
        for k in 0..self.tex.ncomp.min(3) {
            v.push(self.render(&self.single(k), 100, false));
        }
        self.previews = v;
        let c = &self.tex.comps[self.comp.min(self.tex.ncomp - 1)];
        self.status = format!("Comp {}: noise type {}, {}D, {} octaves", self.comp.min(2) + 1, c.ntype, c.mode.clamp(0, 2) + 1, c.octaves);
    }

    fn comp_mut(&mut self, k: usize) -> &mut Component {
        let k = k.min(self.tex.ncomp - 1);
        &mut self.tex.comps[k]
    }

    fn filter_mut(&mut self) -> &mut Filter {
        if self.comp >= 3 {
            self.tex.gfilter.get_or_insert(Filter { kind: 0, n: 0, gain: 0.5, bias: 0.5 })
        } else {
            &mut self.comp_mut(self.comp).filter
        }
    }

    fn filter_val(&self) -> Filter {
        if self.comp >= 3 {
            self.tex.gfilter.unwrap_or(Filter { kind: 0, n: 0, gain: 0.5, bias: 0.5 })
        } else {
            self.tex.comps[self.comp.min(self.tex.ncomp - 1)].filter
        }
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ftext: crate::attrs::FText) {
        // Copied, not blended (ui::copy_art; REBORN_BLENDBG blends).
        reborn_core::ui::copy_art(px, w, h, &self.background, ox, oy);
        if !reborn_core::envflag::flag("REBORN_DTE_OLD") {
            self.draw_parts(px, w, h, ox, oy, ftext);
            self.draw_panels(px, w, h, ox, oy, text, ftext);
            if let Some((k, phase, freq)) = self.nedit {
                self.draw_nedit(px, w, h, ox, oy, k, phase, freq, text, Some(ftext));
            }
            if let Some((_, _, d)) = &self.colordlg {
                d.draw(px, w, h, ox + (W - d.w) / 2, oy + (H - d.h) / 2, text);
            }
            return;
        }
        let fill = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), c: [u8; 4]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = c;
                }
            }
        };
        // Panels: the selected rock's panel art.
        for (k, n) in ["noise background", "filter background", "phase background"].iter().enumerate() {
            if k == self.panel {
                let r = self.el(n);
                if let Some(i) = self.ui.images.get(*n) {
                    blit(px, w, h, i, ox + r.0, oy + r.1);
                }
            }
        }
        // Previews: combined (c0) and each component.
        for (k, n) in ["c0 preview", "c1 preview", "c2 preview", "c3 preview"].iter().enumerate() {
            if let Some(img) = self.previews.get(k) {
                let r = self.el(n);
                blit(px, w, h, img, ox + r.0, oy + r.1);
            }
        }
        // Colour swatches.
        for k in 0..4usize {
            let map = if k == 0 { &self.tex.colour } else if k <= self.tex.ncomp { &self.tex.comps[k - 1].colour } else { continue };
            for j in 0..3 {
                let c = map.c[j];
                fill(px, self.el(&format!("c{k} color{j}")), [c[2], c[1], c[0], 255]);
            }
        }
        // Component outputs and names.
        for k in 1..=self.tex.ncomp.min(3) {
            let c = &self.tex.comps[k - 1];
            if c.has_colour {
                let r = self.el(&format!("c{k} color"));
                fill(px, (r.0 + 2, r.3 - 4, r.2 - 2, r.3 - 2), [250, 200, 60, 255]);
            }
        }
        for (bit, n) in [(2, "c0 color"), (1, "c0 alpha"), (4, "c0 bump")] {
            if self.tex.outputs & bit != 0 {
                let r = self.el(n);
                fill(px, (r.0 + 2, r.3 - 4, r.2 - 2, r.3 - 2), [250, 200, 60, 255]);
            }
        }
        for k in 0..2 {
            let r = self.el(&format!("blend mode {k}"));
            if k + 1 < self.tex.ncomp {
                let names = ["Add", "Multiply", "Max", "Min", "Blend", "Subtract", "Difference", "Altitude"];
                text(px, ox + r.0 + 4, oy + r.1 + 4, names[(self.tex.blend[k].unsigned_abs() as usize) % names.len()], [230, 230, 230, 255]);
            }
        }
        // Panel contents.
        match self.panel {
            1 => {
                let f = self.filter_val();
                let r = self.el("filter list");
                text(px, ox + r.0 + 4, oy + r.1 + 5, &format!("Filter {}", f.kind), [20, 20, 20, 255]);
                for (n, v) in [("filter A value", f.gain as f64), ("filter B value", f.bias as f64), ("filter C value", f.n as f64)] {
                    let r = self.el(n);
                    let s = match &self.editing {
                        Some((e, t)) if e == n => format!("{}_", t.text()),
                        _ => format!("{v:.2}"),
                    };
                    text(px, ox + r.0 + 2, oy + r.1 + 4, &s, [20, 20, 20, 255]);
                }
                // Filter curve: the same plot as the classic editor's (Bryce 0x47b8ad).
                let r = self.el("filter preview");
                let (cw, ch) = (r.2 - r.0, r.3 - r.1);
                fill(px, r, [20, 22, 26, 255]);
                for (i, yy) in filter_curve(&f, cw, ch).into_iter().enumerate().skip(1) {
                    let yy = r.1 + yy;
                    fill(px, (r.0 + i as i32, yy, r.0 + i as i32 + 1, yy + 2), [120, 230, 120, 255]);
                }
                self.comp_dots(px, w, h, ox, oy, "filter comp");
            }
            2 => {
                let c = &self.tex.comps[self.comp.min(self.tex.ncomp - 1)];
                let r = self.el("phase value");
                text(px, ox + r.0 + 2, oy + r.1 + 4, &format!("{:.2}", c.turb), [20, 20, 20, 255]);
                self.comp_dots(px, w, h, ox, oy, "phase comp");
            }
            _ => {
                let c = &self.tex.comps[self.comp.min(self.tex.ncomp - 1)];
                let r = self.el("noise value");
                let f = (c.m[0] * c.m[0] + c.m[3] * c.m[3] + c.m[6] * c.m[6]).sqrt();
                text(px, ox + r.0 + 2, oy + r.1 + 4, &format!("{f:.2}"), [20, 20, 20, 255]);
                self.comp_dots(px, w, h, ox, oy, "noise comp");
            }
        }
        let r = self.el("status text");
        text(px, ox + r.0, oy + r.1 + 4, &self.status, [230, 230, 230, 255]);
        if let Some((k, phase, freq)) = self.nedit {
            self.draw_nedit(px, w, h, ox, oy, k, phase, freq, text, None);
        }
        if let Some((_, _, d)) = &self.colordlg {
            d.draw(px, w, h, ox + (W - d.w) / 2, oy + (H - d.h) / 2, text);
        }
    }

    /// The editor as real Bryce shows it (real/dte2: WAVE60 of the oldcanyon terrain, opened from
    /// the Materials Lab tray's second button; everything that differs from "dte background"
    /// there is one of these). REBORN_DTE_OLD: the earlier stand-in.
    fn draw_parts(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, ftext: crate::attrs::FText) {
        let img = |px: &mut [[u8; 4]], n: &str, at: &str| {
            if let Some(i) = self.ui.images.get(n) {
                let r = self.el(at);
                reborn_core::ui::blit_k(px, w, h, i, ox + r.0, oy + r.1, 256, true);
            }
        };
        // Previews: combined (c0) and each component.
        for (k, n) in ["c0 preview", "c1 preview", "c2 preview", "c3 preview"].iter().enumerate() {
            if let Some(p) = self.previews.get(k) {
                let r = self.el(n);
                blit(px, w, h, p, ox + r.0, oy + r.1);
            }
        }
        // Colour swatches: the colour through "color tab", a 15 px disc (real: round).
        let tab = self.ui.images.get("color tab");
        for k in 0..4usize {
            let map = if k == 0 { &self.tex.colour } else if k <= self.tex.ncomp { &self.tex.comps[k - 1].colour } else { continue };
            for j in 0..3 {
                let c = map.c[j];
                let r = self.el(&format!("c{k} color{j}"));
                let Some(t) = tab else { continue };
                for ty in 0..t.h as i32 {
                    for tx in 0..t.w as i32 {
                        let (x, y) = (ox + r.0 + tx, oy + r.1 + ty);
                        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                            continue;
                        }
                        let a = t.px[ty as usize * t.w + tx as usize][3] as u32;
                        let d = &mut px[y as usize * w + x as usize];
                        for (ch, v) in [c[2], c[1], c[0]].into_iter().enumerate() {
                            d[ch] = ((v as u32 * a + d[ch] as u32 * (255 - a)) / 255) as u8;
                        }
                    }
                }
            }
        }
        // Names.
        for k in 0..=self.tex.ncomp.min(3) {
            img(px, &format!("c{k} name"), &format!("c{k} name"));
        }
        // Component outputs: the C, A and B buttons show pressed art when on. Component flags
        // 0x6 light C and B (real: all three WAVE60 components), so C = 2, A = 1, B = 4.
        for k in 1..=self.tex.ncomp.min(3) {
            let c = &self.tex.comps[k - 1];
            for (bit, n) in [(2, "color"), (1, "alpha"), (4, "bump")] {
                if c.flags & bit != 0 {
                    img(px, &format!("c{k} {n}"), &format!("c{k} {n}"));
                }
            }
        }
        // Component tabs 2 and 3 light when the component is there.
        for k in 2..=self.tex.ncomp.min(3) {
            img(px, &format!("comp{k} hilite"), &format!("comp{k} hilite"));
        }
        // The component the panels act on shows its noise, filter and phase buttons (real:
        // component 1's three corner buttons lit; the combination has its own).
        let k = if self.comp >= 3 { 0 } else { self.comp + 1 };
        for n in ["noise", "filter", "phase"] {
            img(px, &format!("c{k} {n}"), &format!("c{k} {n}"));
        }
        // Preview shape: its button shows "selected".
        let (sel, at) = [("flat selected", "flat preview"), ("cube selected", "cube preview"), ("sphere selected", "sphere preview")][self.shape.min(2)];
        img(px, sel, at);
        // Blend modes: the stored mode is 1-based into the file's menu (blend 1 "Combine",
        // 10 "Blend Slope" on WAVE60, as real shows), style "blend mode", centred.
        let names = BLEND_MENU;
        let style = |n: &str| self.ui.styles.get(n).map(|st| (st.font.clone(), st.size, st.argb));
        if let Some((font, size, argb)) = style("blend mode") {
            for k in 0..2 {
                if k + 1 < self.tex.ncomp {
                    let r = self.el(&format!("blend mode {k}"));
                    let b = self.tex.blend[k];
                    if let Some(n) = names.get(b.max(0) as usize) {
                        ftext(px, [ox + r.0, oy + r.1, ox + r.2, oy + r.3], n, &font, size, argb, 0x80);
                    }
                }
            }
        }
        if let Some((font, size, argb)) = style("status text") {
            let r = self.el("status text");
            // At the rect's corner (real/dte2, dte3 and nc9 s6, exactly). REBORN_DTE_STATUS1: 1 px up
            // and left, as before.
            let d = if reborn_core::envflag::flag("REBORN_DTE_STATUS1") { 1 } else { 0 };
            // A help line too (real/eh5 s6..s15: no pixel off). REBORN_DTE_HELPUP: 1 px higher, as before.
            match self.hover.as_ref().map(|h| h.0.as_str()).filter(|t| !t.is_empty()) {
                Some(line) => {
                    let up = reborn_core::envflag::flag("REBORN_DTE_HELPUP") as i32;
                    ftext(px, [ox + r.0, oy + r.1 - up, ox + r.2, oy + r.3], line, &font, size, argb, 0)
                }
                None if self.helped => true,
                None => ftext(px, [ox + r.0 - d, oy + r.1 - d, ox + r.2, oy + r.3], "Deep Texture Editor", &font, size, argb, 0),
            };
        }
        if let Some((_, Some((n, x, y)))) = &self.hover {
            // The shape shown does not light (real/eh5 s13). REBORN_DTE_SHAPELIT: it does, as before.
            let shown = n.starts_with(["flat", "cube", "sphere"][self.shape.min(2)]) && !reborn_core::envflag::flag("REBORN_DTE_SHAPELIT");
            if let Some(i) = self.ui.images.get(n).filter(|_| !shown) {
                blit(px, w, h, i, ox + x, oy + y);
            }
        }
        if let Some(n) = self.held.as_ref().filter(|h| h.on).map(|h| h.name.as_str()) {
            if let Some(i) = crate::form::lit(&self.ui, n) {
                blit(px, w, h, i, ox + self.el(n).0, oy + self.el(n).1);
            }
        }
    }

    /// The showing panels, in the file's order (filter, noise, phase), as real draws them
    /// (real/dte4): text in the file's styles, the selected component's bullet, the scrubbers.
    #[allow(clippy::too_many_arguments)]
    fn draw_panels(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ftext: crate::attrs::FText) {
        let img = |px: &mut [[u8; 4]], n: &str, r: (i32, i32, i32, i32)| {
            if let Some(i) = self.ui.images.get(n) {
                reborn_core::ui::blit_k(px, w, h, i, ox + r.0, oy + r.1, 256, true);
            }
        };
        let style = |n: &str| self.ui.styles.get(n).map(|st| (st.font.clone(), st.size, st.argb));
        // Panel texts sit lower than the top-of-rect baseline: real (real/dte4 s7, WAVE60) has
        // a, b, c and the noise and phase values 3 px down and the filter's name 2 px down
        // (measured on the ink; the blend-mode names, drawn the same way, already match).
        // REBORN_DTE_TEXTTOP: as before.
        let down = |st: &str| match st {
            _ if reborn_core::envflag::flag("REBORN_DTE_TEXTTOP") => 0,
            "filter list" => 2,
            _ => 3,
        };
        let put = |px: &mut [[u8; 4]], st: &str, el: &str, s: &str| {
            if let Some((font, size, argb)) = style(st) {
                let r = self.el(el);
                let d = down(st);
                if !ftext(px, [ox + r.0, oy + r.1 + d, ox + r.2, oy + r.3 + d], s, &font, size, argb, 0x80) {
                    text(px, ox + r.0 + 2, oy + r.1 + 4, s, [20, 20, 20, 255]);
                }
            }
        };
        let shown = |n: &str, v: f64| match &self.editing {
            Some((e, t)) if e == n => format!("{}_", t.text()),
            _ => num4(v),
        };
        let bullet = if self.comp >= 3 { 4 } else { self.comp + 1 };
        let c = &self.tex.comps[self.comp.min(self.tex.ncomp - 1)];
        for (k, n) in [(1, "filter background"), (0, "noise background"), (2, "phase background")] {
            if !self.open[k] {
                continue;
            }
            img(px, n, self.el(n));
            // The noise and phase panels' edit button rests lit: real (real/dte4 s5, s7) shows
            // "np edit prelite" at 3/4 opacity as soon as either panel opens (13 -> 0.7 levels
            // over the button). REBORN_DTE_NOEDITLIGHT leaves it dark.
            if k != 1 && !reborn_core::envflag::flag("REBORN_DTE_NOEDITLIGHT") {
                if let Some(i) = self.ui.images.get("np edit prelite") {
                    let r = self.el(if k == 0 { "noise edit" } else { "phase edit" });
                    reborn_core::ui::blit_k(px, w, h, i, ox + r.0, oy + r.1, 192, true);
                }
            }
            match k {
                1 => {
                    let f = self.filter_val();
                    // The file's "filter function" menu, indexed by the kind (WAVE60's
                    // component 1 has 9, "X(a*Slope+b)", as real shows).
                    let names = FILTER_MENU;
                    put(px, "filter list", "filter list", names.get(f.kind.max(0) as usize).copied().unwrap_or(""));
                    for (n, v) in [("filter A value", f.gain as f64), ("filter B value", f.bias as f64), ("filter C value", f.n as f64)] {
                        put(px, "filter values", n, &shown(n, v));
                    }
                    // The curve, as Bryce's routine 0x47b8ad draws it: for column i of the
                    // preview's width less 2, t = i / that, slope, altitude and orientation all t
                    // (0x637358 / 0x637500 / 0x637388), the input (1 - sin 12.48t) / 2
                    // (0x5aa880 mode 0; 12.48 at 0x6233f0) through the filter (0x5a41d0), then
                    // y = bottom - trunc(trunc(h * f) * 0.95) - 2 (0x6233f8). Each column is lit
                    // at its point and fades linearly towards its neighbours' points, as real
                    // (real/dtef s4, WAVE60 component 1: green 0.07 levels from real, two pixels
                    // off, where real leaves a top point unlit).
                    // REBORN_DTE_OLDCURVE: the filter at constant slope, as before.
                    let r = self.el("filter preview");
                    let (cw, ch) = (r.2 - r.0, r.3 - r.1);
                    if reborn_core::envflag::flag("REBORN_DTE_OLDCURVE") {
                        let mut dot = |x: i32, y: i32| {
                            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                                px[y as usize * w + x as usize] = [0, 126, 97, 255];
                            }
                        };
                        let g = reborn_core::btexture::Globals { g358: 0.0, g500: 0.0, g388: 1.0 };
                        for i in 0..cw {
                            let v = reborn_core::btexture::filter(i as f64 / (cw - 1) as f64, &f, &g).clamp(0.0, 1.0);
                            dot(ox + r.0 + i, oy + r.3 - 2 - (v * (ch - 4) as f64) as i32);
                        }
                    } else {
                        let ys = filter_curve(&f, cw, ch);
                        for (i, &y) in ys.iter().enumerate() {
                            let x = ox + r.0 + i as i32;
                            if i == 0 || x < 0 || x as usize >= w {
                                continue;
                            }
                            let mut lit = |yy: i32, a: f64| {
                                let yy = oy + r.1 + yy;
                                if yy >= 0 && (yy as usize) < h {
                                    let p = &mut px[yy as usize * w + x as usize];
                                    let g = (126.0 * a).round() as u8;
                                    if g >= p[1] {
                                        *p = [0, g, (97.0 * a).round() as u8, 255];
                                    }
                                }
                            };
                            lit(y, 1.0);
                            for j in [i.wrapping_sub(1), i + 1] {
                                if let Some(&yn) = ys.get(j) {
                                    let d = (yn - y).abs();
                                    for s in 1..d {
                                        lit(y + s * (yn - y).signum(), (d - s) as f64 / d as f64);
                                    }
                                }
                            }
                        }
                    }
                    img(px, "filter bullet", self.el(&format!("filter comp{bullet}")));
                }
                2 => {
                    put(px, "np values", "phase value", &shown("phase value", c.turb));
                    img(px, "np select bullet", self.el(&format!("phase comp{bullet}")));
                    // Pin from the left end of its track for 0 (real: WAVE60's 0 phase).
                    let (t, s) = (self.el("phase scrubber pin"), self.el("phase scrubber"));
                    let x = t.0 - (s.2 - s.0) / 2 + ((c.turb / 2.0).clamp(0.0, 1.0) * (t.2 - t.0) as f64) as i32;
                    img(px, "phase scrubber", (x, s.1, x + s.2 - s.0, s.3));
                }
                _ => {
                    // Real reads 0 with the pin at the middle of its track for WAVE60, whose
                    // component 1 has a frequency of 41.9: taken to be a change from the
                    // texture as opened, so 0 until it is dragged. REBORN_DTE_NOISEFREQ: the
                    // frequency, as before.
                    let f = if reborn_core::envflag::flag("REBORN_DTE_NOISEFREQ") { (c.m[0] * c.m[0] + c.m[3] * c.m[3] + c.m[6] * c.m[6]).sqrt() } else { 0.0 };
                    put(px, "np values", "noise value", &shown("noise value", f));
                    img(px, "np select bullet", self.el(&format!("noise comp{bullet}")));
                    img(px, "noise scrubber", self.el("noise scrubber"));
                }
            }
        }
    }

    fn comp_dots(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, prefix: &str) {
        let k = if self.comp >= 3 { 4 } else { self.comp + 1 };
        let r = self.el(&format!("{prefix}{k}"));
        for y in (oy + r.1 + 3).max(0)..(oy + r.3 - 3).min(h as i32) {
            for x in (ox + r.0 + 3).max(0)..(ox + r.2 - 3).min(w as i32) {
                px[y as usize * w + x as usize] = [20, 20, 20, 255];
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_nedit(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, k: usize, phase: bool, freq: bool, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ftext: Option<crate::attrs::FText>) {
        if let Some(i) = self.ui.images.get("nedit background") {
            blit(px, w, h, i, ox + NEDIT.0, oy + NEDIT.1);
        }
        let c = &self.tex.comps[k.min(self.tex.ncomp - 1)];
        let (ty, mode, oct, m) = if phase { (c.t_type, c.t_mode, c.t_oct, c.t) } else { (c.ntype, c.mode, c.octaves, c.m) };
        // As real shows it (real/dten, WAVE60 component 1): the type and mode by name from the
        // file's menus, "Octaves:" and the count, the stored direction (XY, YZ) and frequency
        // (X, Y, Z) as whole numbers, centred in white "np values" type at the rect's top
        // (ink within a pixel of real's), and the 1D / 2D /
        // 3D button of the noise's dimension lit. REBORN_DTE_OLDNEDIT: the earlier read-out.
        if let (Some(ft), None, Some(st)) = (ftext, std::env::var_os("REBORN_DTE_OLDNEDIT"), self.ui.styles.get("np values")) {
            let (acc, p) = if phase { (c.t_acc, c.tp) } else { (c.acc, c.np) };
            let put = |px: &mut [[u8; 4]], n: &str, s: &str, flags: u32| {
                let r = self.el(n);
                ft(px, [ox + r.0, oy + r.1, ox + r.2, oy + r.3], s, &st.font, st.size, st.argb, flags);
            };
            put(px, "nedit noise type", NOISE_MENU.get(ty as usize).copied().unwrap_or(""), 0x80);
            put(px, "nedit noise mode", NMODE_MENU.get(acc as usize).copied().unwrap_or(""), 0x80);
            // "Octaves: n" starts at the left of the "octaves text" rect (real: ink from x 51).
            put(px, "octaves text", &format!("Octaves: {oct}"), 0);
            for (n, v) in ["nedit XY value", "nedit YZ value", "nedit X value", "nedit Y value", "nedit Z value"].iter().zip(p) {
                put(px, n, &v.to_string(), 0x80);
            }
            let lit = ["1D noise hilite", "2D noise hilite", "3D noise hilite"][mode.clamp(0, 2) as usize];
            if let Some(i) = self.ui.images.get(lit) {
                let r = self.el(&lit.replace(" hilite", ""));
                blit(px, w, h, i, ox + r.0, oy + r.1);
            }
            self.nedit_preview(px, w, h, ox, oy, k);
            return;
        }
        let _ = freq;
        let put = |px: &mut [[u8; 4]], n: &str, s: &str| {
            let r = self.el(n);
            text(px, ox + r.0 + 3, oy + r.1 + 4, s, [20, 20, 20, 255]);
        };
        put(px, "nedit noise type", &format!("Type {ty}"));
        put(px, "nedit noise mode", &format!("{}D", mode.clamp(0, 2) + 1));
        put(px, "nedit octaves", &format!("{oct} octaves"));
        put(px, "nedit direction", if freq { "" } else { "*" });
        put(px, "nedit freq", if freq { "*" } else { "" });
        // Frequency page: scale per axis; direction page: rotation (degrees) about X / Y / Z.
        let scale = |i: usize| (m[i] * m[i] + m[i + 3] * m[i + 3] + m[i + 6] * m[i + 6]).sqrt();
        for (i, n) in ["nedit X value", "nedit Y value", "nedit Z value"].iter().enumerate() {
            let v = if freq { scale(i) } else { (m[(i + 1) % 3 * 3 + (i + 2) % 3]).atan2(m[(i + 2) % 3 * 3 + (i + 2) % 3]).to_degrees() };
            put(px, n, &format!("{v:.2}"));
        }
        put(px, "nedit XY value", &format!("{:.2}", scale(0) / scale(1).max(1e-9)));
        put(px, "nedit YZ value", &format!("{:.2}", scale(1) / scale(2).max(1e-9)));
        self.nedit_preview(px, w, h, ox, oy, k);
    }

    /// The noise editor's preview of this component's noise.
    fn nedit_preview(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, k: usize) {
        let r = self.el("nedit preview");
        // Bryce's preview (0x47fb.. building the matrix, 0x47f570 drawing, 0x47fd90 sampling):
        // a cube corner at (34, 26) of the 64 x 64 preview, three faces sampled at whole-pixel
        // points through the stored direction and frequency's matrix times 0.00625 (0x623430),
        // the raw accumulated noise (no turbulence, no filter) as 255 - trunc(v k), k = 160 on
        // the lower left face, 100 on the right, 255 on the top (0x623400 / 08 / 10).
        // REBORN_DTE_OLDNPREVIEW: the component's flat preview, as before.
        if !reborn_core::envflag::flag("REBORN_DTE_OLDNPREVIEW") {
            let (phase, c) = (self.nedit.is_some_and(|(_, p, _)| p), &self.tex.comps[k.min(self.tex.ncomp - 1)]);
            let (ty, mode, oct, acc, p) = if phase { (c.t_type, c.t_mode, c.t_oct, c.t_acc, c.tp) } else { (c.ntype, c.mode, c.octaves, c.acc, c.np) };
            let m = reborn_core::btexture::noise_matrix(p).map(|v| v * 0.00625);
            // 63 x 63 samples; the box's last row and column stay black (real/dten s8: the
            // rest equal to real's to the level).
            let (pw, ph) = (r.2 - r.0, r.3 - r.1);
            for y in 0..ph {
                let s = 26 - y;
                for x in 0..pw {
                    if x == pw - 1 || y == ph - 1 {
                        let (sx, sy) = (ox + r.0 + x, oy + r.1 + y);
                        if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                            px[sy as usize * w + sx as usize] = [0, 0, 0, 255];
                        }
                        continue;
                    }
                    let e = x - 34;
                    let (a, b, cc, kk) = if e < 0 && s < 0 { (e, s, 0, 160.0) } else if e > s { (0, s - x + 34, e, 100.0) } else { (e - s, 0, s, 255.0) };
                    let (a, b, cc) = (a as f64, b as f64, cc as f64);
                    let mut q = [m[0] * a + m[1] * b + m[2] * cc, m[3] * a + m[4] * b + m[5] * cc, m[6] * a + m[7] * b + m[8] * cc];
                    let v = reborn_core::bnoise::accumulate(&self.perm, ty, &mut q, mode, oct, acc).unwrap_or(0.0);
                    let g = (255 - (v * kk) as i32).clamp(0, 255) as u8;
                    let (sx, sy) = (ox + r.0 + x, oy + r.1 + y);
                    if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                        px[sy as usize * w + sx as usize] = [g, g, g, 255];
                    }
                }
            }
            return;
        }
        let mut t = self.single(k.min(self.tex.ncomp - 1));
        t.comps[0].has_colour = false;
        t.colour.mode = 0;
        let img = self.render(&t, (r.2 - r.0).max(8) as usize, false);
        blit(px, w, h, &img, ox + r.0, oy + r.1);
    }

    fn noise_adjust(&mut self, k: usize, phase: bool, axis: usize, up: bool, freq: bool) {
        let c = self.comp_mut(k);
        let m = if phase { &mut c.t } else { &mut c.m };
        if freq {
            // Scale one column of the noise matrix (frequency along that axis).
            let f = if up { 1.25 } else { 0.8 };
            for r in 0..3 {
                m[r * 3 + axis] *= f;
            }
        } else {
            // Rotate the noise space 15° about the axis.
            let a = if up { 15f64 } else { -15f64 }.to_radians();
            let (s, co) = (a.sin(), a.cos());
            let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
            for r in 0..3 {
                let (x, y) = (m[r * 3 + i], m[r * 3 + j]);
                m[r * 3 + i] = co * x - s * y;
                m[r * 3 + j] = s * x + co * y;
            }
        }
    }

    /// The pointer is on OK or Cancel.
    pub fn over(&self, name: &str, x: i32, y: i32) -> bool {
        crate::form::within(self.el(name), x, y)
    }

    fn colour_at(&self, x: i32, y: i32) -> (i32, i32) {
        self.colordlg.as_ref().map_or((x, y), |(_, _, d)| (x - (W - d.w) / 2, y - (H - d.h) / 2))
    }

    /// The button came up: the colour dialog's own holds end.
    pub fn release(&mut self) -> LabResult {
        let r = self.colordlg.as_mut().map(|d| d.2.release());
        r.map_or(LabResult::None, |r| self.color_result(r))
    }

    pub fn press(&mut self, x: i32, y: i32, alt: bool) -> LabResult {
        if self.colordlg.is_some() {
            let (dx, dy) = ((W - self.colordlg.as_ref().unwrap().2.w) / 2, (H - self.colordlg.as_ref().unwrap().2.h) / 2);
            let r = self.colordlg.as_mut().unwrap().2.press(x - dx, y - dy);
            return self.color_result(r);
        }
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
        self.commit();
        if let Some((k, phase, freq)) = self.nedit {
            if inside(self.el("nedit ok")) {
                self.nedit = None;
                self.update_previews();
                return LabResult::Redraw;
            }
            if inside(self.el("nedit cancel")) {
                self.nedit = None;
                return LabResult::Redraw;
            }
            if !reborn_core::envflag::flag("REBORN_DTE_OLDNEDIT") {
                // Real (real/dten2): Type opens its menu at the click with the current type
                // ticked; each arrow steps its stored value by 1 (X 36 -> 37 -> 38, XY 12 -> 13,
                // YZ 195 -> 194) and the matrix follows. Mode is taken to open its menu too.
                let c = &self.tex.comps[k.min(self.tex.ncomp - 1)];
                if inside(self.el("nedit noise type")) {
                    let t = if phase { c.t_type } else { c.ntype };
                    self.menu = Some(("dte ntype".into(), NOISE_MENU.iter().map(|s| s.to_string()).collect(), vec![t as usize]));
                    return LabResult::Redraw;
                }
                if inside(self.el("nedit noise mode")) {
                    let t = if phase { c.t_acc } else { c.acc };
                    self.menu = Some(("dte nmode".into(), NMODE_MENU.iter().map(|s| s.to_string()).collect(), vec![t as usize]));
                    return LabResult::Redraw;
                }
                for (i, a) in ["XY", "YZ", "X", "Y", "Z"].iter().enumerate() {
                    for (d, side) in [(-1, "left"), (1, "right")] {
                        if inside(self.el(&format!("nedit {a} {side}"))) {
                            let c = self.comp_mut(k);
                            let p = if phase { &mut c.tp } else { &mut c.np };
                            p[i] = if i < 2 { (p[i] + d).rem_euclid(360) } else { p[i] + d };
                            if phase {
                                c.t = reborn_core::btexture::phase_matrix(c.tp);
                            } else {
                                c.m = reborn_core::btexture::noise_matrix(c.np);
                            }
                            return LabResult::Redraw;
                        }
                    }
                }
            }
            if inside(self.el("nedit noise type")) {
                let c = self.comp_mut(k);
                let t = if phase { &mut c.t_type } else { &mut c.ntype };
                *t = next_noise(*t, alt);
            } else if inside(self.el("nedit noise mode")) {
                let c = self.comp_mut(k);
                let md = if phase { &mut c.t_mode } else { &mut c.mode };
                *md = (*md + 1).rem_euclid(3);
            } else if inside(self.el("nedit octaves")) {
                let c = self.comp_mut(k);
                let o = if phase { &mut c.t_oct } else { &mut c.octaves };
                *o = if alt { o.saturating_sub(1).max(1) } else { (*o + 1).min(12) };
            } else if inside(self.el("nedit direction")) {
                self.nedit = Some((k, phase, false));
            } else if inside(self.el("nedit freq")) {
                self.nedit = Some((k, phase, true));
            } else if inside(self.el("nedit reset")) {
                let d = default_component();
                let c = self.comp_mut(k);
                if phase {
                    (c.t, c.tp, c.t_type, c.t_mode, c.t_oct) = (d.t, d.tp, d.t_type, d.t_mode, d.t_oct);
                } else {
                    (c.m, c.np, c.ntype, c.mode, c.octaves) = (d.m, d.np, d.ntype, d.mode, d.octaves);
                }
            } else {
                for (n, m) in [("1D noise", 0), ("2D noise", 1), ("3D noise", 2)] {
                    if inside(self.el(n)) {
                        let c = self.comp_mut(k);
                        *if phase { &mut c.t_mode } else { &mut c.mode } = m;
                    }
                }
                for (axis, a) in ["X", "Y", "Z"].iter().enumerate() {
                    for (up, side) in [(false, "left"), (true, "right")] {
                        if inside(self.el(&format!("nedit {a} {side}"))) {
                            self.noise_adjust(k, phase, axis, up, freq);
                        }
                    }
                }
                for (pair, (a, b)) in [("XY", (0, 1)), ("YZ", (1, 2))] {
                    for (up, side) in [(false, "left"), (true, "right")] {
                        if inside(self.el(&format!("nedit {pair} {side}"))) {
                            // Ratio: stretch one axis against the other.
                            self.noise_adjust(k, phase, a, up, true);
                            self.noise_adjust(k, phase, b, !up, true);
                        }
                    }
                }
            }
            return LabResult::Redraw;
        }
        if inside(self.el("ok")) {
            return LabResult::Ok;
        }
        if inside(self.el("cancel")) {
            return LabResult::Cancel;
        }
        for (k, n) in ["sphere preview", "cube preview", "flat preview"].iter().enumerate() {
            if inside(self.el(n)) {
                self.shape = 2 - k;
                self.update_previews();
                return LabResult::Redraw;
            }
        }
        for (k, n) in ["noise rock", "filter rock", "phase rock"].iter().enumerate() {
            if inside(self.el(n)) {
                self.panel = k;
                // Taken to hide a showing panel again (not captured).
                self.open[k] = !self.open[k] || reborn_core::envflag::flag("REBORN_DTE_OLD");
                return LabResult::Redraw;
            }
        }
        let old = reborn_core::envflag::flag("REBORN_DTE_ADDCOMP");
        // "add texture" (unlit, at the bottom of the combination) is the texture library
        // (0x475128 -> 0x4790a0: the library's window, 0x4c2730 with "dte").
        if !old && inside(self.el("add texture")) {
            self.wants_library = true;
            return LabResult::Redraw;
        }
        // The combination's name (0x4751af -> 0x478200): the menu of the library's groups, with
        // Shift the library's window, with Ctrl nothing. The components' names have no handler
        // (0x473f44: click routine 0).
        if !old && inside(self.el("c0 name")) {
            let mods = crate::numbox::MODS.get();
            if mods.shift {
                self.wants_library = true;
            } else if !mods.ctrl {
                let items = self.groups().iter().map(|g| format!("{}>", g.0)).collect();
                self.menu = Some(("dte name".into(), items, vec![]));
            }
            return LabResult::Redraw;
        }
        // The buttons 1, 2 and 3 set how many components the texture has (0x475213..0x475353):
        // 1; 2, or 1 when it has two; 3, or 2 when it has three. A click on a component that is not
        // there brings it, and the one before it (0x476f7c). REBORN_DTE_ADDCOMP: they chose the component, and "add
        // texture" added one, as before.
        if !old {
            let n = self.tex.ncomp;
            for (k, b) in ["comp1 hilite", "comp2 hilite", "comp3 hilite"].iter().enumerate() {
                if inside(self.el(b)) {
                    self.set_count(if k > 0 && n == k + 1 { k } else { k + 1 });
                    return LabResult::Redraw;
                }
            }
            for k in n..3 {
                if inside(self.el(&format!("c{k} activate area"))) {
                    self.set_count(k + 1);
                    return LabResult::Redraw;
                }
            }
        }
        if old && inside(self.el("add texture")) && self.tex.ncomp < 3 {
            self.set_count(self.tex.ncomp + 1);
            return LabResult::Redraw;
        }
        // A component's title bar selects it for the panels (the combination: the result filter).
        for k in (0..4usize).filter(|_| old) {
            if inside(self.el(&format!("c{k} name"))) && (k == 0 || k <= self.tex.ncomp) {
                self.comp = if k == 0 { 3 } else { k - 1 };
                self.update_previews();
                return LabResult::Redraw;
            }
        }
        for (k, n) in ["comp1 hilite", "comp2 hilite", "comp3 hilite"].iter().enumerate() {
            if old && inside(self.el(n)) && k < self.tex.ncomp {
                self.comp = k;
                self.update_previews();
                return LabResult::Redraw;
            }
        }
        for k in 0..2 {
            if old && inside(self.el(&format!("c{} activate area", k + 1))) && k + 1 < self.tex.ncomp {
                self.comp = k + 1;
                self.update_previews();
                return LabResult::Redraw;
            }
        }
        for k in 0..2 {
            if inside(self.el(&format!("blend mode {k}"))) && k + 1 < self.tex.ncomp {
                // Real: the menu of blend modes at the click (REBORN_DTE_BLENDCYCLE: the old
                // click-to-cycle).
                if !reborn_core::envflag::flag("REBORN_DTE_BLENDCYCLE") {
                    self.menu = Some((format!("dte blend {k}"), BLEND_MENU.iter().map(|s| s.to_string()).collect(), vec![self.tex.blend[k].max(0) as usize]));
                    return LabResult::Redraw;
                }
                self.tex.blend[k] = (self.tex.blend[k] + 1) % 8;
                self.settled();
                return LabResult::Redraw;
            }
        }
        // Per-component buttons (c1..c3) and the result (c0).
        for k in 0..4usize {
            let has = k == 0 || k <= self.tex.ncomp;
            if !has {
                continue;
            }
            for j in 0..3 {
                if inside(self.el(&format!("c{k} color{j}"))) {
                    let c = if k == 0 { self.tex.colour.c[j] } else { self.tex.comps[k - 1].colour.c[j] };
                    let col = reborn_core::glam::Vec3::new(c[2] as f32, c[1] as f32, c[0] as f32) / 255.0;
                    self.colordlg = crate::colordlg::ColorDialog::open(&self.bryce, col).map(|d| (k, j, d));
                    return LabResult::Redraw;
                }
            }
            if inside(self.el(&format!("c{k} color mode"))) {
                let at = k;
                let map = if k == 0 { &mut self.tex.colour } else { &mut self.tex.comps[k - 1].colour };
                // REBORN_DTE_COLOURSTEP: a click takes the next of five modes, as before.
                if !reborn_core::envflag::flag("REBORN_DTE_COLOURSTEP") {
                    let ticks = vec![(map.space != 0) as usize, 3 + map.mode.max(0) as usize];
                    self.menu = Some((format!("dte colour {at}"), COLOUR_MENU.iter().map(|s| s.to_string()).collect(), ticks));
                    return LabResult::Redraw;
                }
                let k = COLOUR_MODES.iter().position(|&m| m == map.mode).unwrap_or(0);
                map.mode = COLOUR_MODES[(k + 1) % COLOUR_MODES.len()];
                self.update_previews();
                return LabResult::Redraw;
            }
            if k == 0 {
                for (bit, n) in [(2, "c0 color"), (1, "c0 alpha"), (4, "c0 bump")] {
                    if inside(self.el(n)) {
                        self.tex.outputs ^= bit;
                        self.update_previews();
                        return LabResult::Redraw;
                    }
                }
            } else {
                // C, A and B: the component's own outputs (0x478d30).
                for (bit, n) in [(2, "color"), (1, "alpha"), (4, "bump")] {
                    if !reborn_core::envflag::flag("REBORN_DTE_NOSETTLE") && inside(self.el(&format!("c{k} {n}"))) {
                        let c = &mut self.tex.comps[k - 1];
                        c.flags ^= bit;
                        (c.has_colour, c.bump_on) = (c.flags & 2 != 0, c.flags & 4 != 0);
                        self.settled();
                        return LabResult::Redraw;
                    }
                }
                if inside(self.el(&format!("c{k} color"))) {
                    let c = &mut self.tex.comps[k - 1];
                    c.has_colour = !c.has_colour;
                    self.update_previews();
                    return LabResult::Redraw;
                }
                for (bit, n) in [(1, "alpha"), (4, "bump")] {
                    if inside(self.el(&format!("c{k} {n}"))) {
                        // Component outputs feed the texture's alpha / bump outputs.
                        self.tex.outputs ^= bit;
                        self.update_previews();
                        return LabResult::Redraw;
                    }
                }
            }
            // The original's own routines, on the session's generator (0x479170). REBORN_DTE_OWNRANDOM:
            // ours, as before.
            if inside(self.el(&format!("c{k} random"))) && !reborn_core::envflag::flag("REBORN_DTE_OWNRANDOM") {
                let bryce = self.bryce.clone();
                let step = &mut || crate::axiom_step(&bryce);
                if k == 0 {
                    self.tex.randomize(step);
                } else {
                    self.tex.comps[k - 1].randomize(step);
                }
                self.settled();
                return LabResult::Redraw;
            }
            if k > 0 && inside(self.el(&format!("c{k} random"))) {
                let seed = (x as u64) << 20 ^ (y as u64) << 8 ^ k as u64 ^ std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as u64);
                let mut r = reborn_core::noise::Rng::new(seed);
                let c = &mut self.tex.comps[k - 1];
                c.ntype = NOISE_TYPES[(r.next_u64() % NOISE_TYPES.len() as u64) as usize];
                c.octaves = 1 + (r.next_u64() % 8) as u32;
                let s = 0.5 + r.next_f32() as f64 * 3.0;
                c.m = [s, 0.0, 0.0, 0.0, s * (0.5 + r.next_f32() as f64), 0.0, 0.0, 0.0, s];
                c.turb = r.next_f32() as f64 * 0.5;
                c.filter.kind = (r.next_u64() % FILTER_KINDS as u64) as i32;
                self.update_previews();
                return LabResult::Redraw;
            }
            if k > 0 && inside(self.el(&format!("c{k} reset"))) {
                // As the editor opened with it (0x4792f0). REBORN_DTE_PLAINRESET: a plain one, as before.
                self.tex.comps[k - 1] = self.first.get(k - 1).filter(|_| !reborn_core::envflag::flag("REBORN_DTE_PLAINRESET")).cloned().unwrap_or_else(default_component);
                self.settled();
                return LabResult::Redraw;
            }
            if k == 0 && inside(self.el("c0 random")) {
                self.tex.blend = [(self.tex.blend[0] + 3) % 8, (self.tex.blend[1] + 5) % 8];
                self.settled();
                return LabResult::Redraw;
            }
            for (p, n) in [(0, "noise"), (1, "filter"), (2, "phase")] {
                if inside(self.el(&format!("c{k} {n}"))) {
                    self.panel = p;
                    self.open[p] = true;
                    self.comp = if k == 0 { 3 } else { k - 1 };
                    if p == 0 && k == 0 {
                        self.comp = 0;
                    }
                    self.update_previews();
                    return LabResult::Redraw;
                }
            }
        }
        // Panels: the showing one under the click, topmost first (phase, noise, filter: the
        // file's priorities 64, 48, 32).
        if !reborn_core::envflag::flag("REBORN_DTE_OLD") {
            match [(2, "phase background"), (0, "noise background"), (1, "filter background")].iter().find(|(k, n)| self.open[*k] && inside(self.el(n))) {
                Some((k, _)) => self.panel = *k,
                None => return LabResult::None,
            }
        }
        match self.panel {
            1 => {
                if inside(self.el("filter list")) && !reborn_core::envflag::flag("REBORN_DTE_BLENDCYCLE") {
                    // Real: the function menu at the click (REBORN_DTE_BLENDCYCLE: cycle).
                    let k = self.filter_val().kind.max(0) as usize;
                    self.menu = Some(("dte filter".into(), FILTER_MENU.iter().map(|s| s.to_string()).collect(), vec![k]));
                    return LabResult::Redraw;
                }
                if inside(self.el("filter list")) {
                    let f = self.filter_mut();
                    f.kind = (f.kind + if alt { FILTER_KINDS - 1 } else { 1 }) % FILTER_KINDS;
                    self.update_previews();
                    return LabResult::Redraw;
                }
                for n in ["filter A value", "filter B value", "filter C value"] {
                    if inside(self.el(n)) {
                        self.editing = Some((n.to_string(), EditBox::new("", Rule::Number)));
                        return LabResult::Redraw;
                    }
                }
                if inside(self.el("filter reset")) {
                    *self.filter_mut() = Filter { kind: 0, n: 0, gain: 0.5, bias: 0.5 };
                    self.update_previews();
                    return LabResult::Redraw;
                }
                for k in 1..=4 {
                    if inside(self.el(&format!("filter comp{k}"))) {
                        self.comp = if k == 4 { 3 } else { (k - 1).min(self.tex.ncomp - 1) };
                        return LabResult::Redraw;
                    }
                }
            }
            2 => {
                let k = self.comp.min(self.tex.ncomp - 1);
                if inside(self.el("phase edit")) {
                    self.nedit = Some((k, true, true));
                    return LabResult::Redraw;
                }
                for (n, d) in [("phase left arrow", -0.05), ("phase right arrow", 0.05)] {
                    if inside(self.el(n)) {
                        let c = self.comp_mut(k);
                        c.turb = (c.turb + d).clamp(0.0, 4.0);
                        self.update_previews();
                        return LabResult::Redraw;
                    }
                }
                if inside(self.el("phase scrubber pin")) || inside(self.el("phase scrubber")) {
                    let r = self.el("phase scrubber pin");
                    self.comp_mut(k).turb = ((x - r.0) as f64 / (r.2 - r.0).max(1) as f64 * 2.0).clamp(0.0, 2.0);
                    self.update_previews();
                    return LabResult::Redraw;
                }
                for j in 1..=4 {
                    if inside(self.el(&format!("phase comp{j}"))) {
                        self.comp = (j - 1).min(self.tex.ncomp - 1);
                        return LabResult::Redraw;
                    }
                }
            }
            _ => {
                let k = self.comp.min(self.tex.ncomp - 1);
                if inside(self.el("noise edit")) {
                    self.nedit = Some((k, false, true));
                    return LabResult::Redraw;
                }
                for (n, up) in [("noise left arrow", false), ("noise right arrow", true)] {
                    if inside(self.el(n)) {
                        for a in 0..3 {
                            self.noise_adjust(k, false, a, up, true);
                        }
                        self.update_previews();
                        return LabResult::Redraw;
                    }
                }
                if inside(self.el("noise scrubber pin")) || inside(self.el("noise scrubber")) {
                    // Overall frequency 0.25x..4x from the pin position.
                    let r = self.el("noise scrubber pin");
                    let f = 0.25 * 16f64.powf(((x - r.0) as f64 / (r.2 - r.0).max(1) as f64).clamp(0.0, 1.0));
                    let c = self.comp_mut(k);
                    let cur = (c.m[0] * c.m[0] + c.m[3] * c.m[3] + c.m[6] * c.m[6]).sqrt().max(1e-9);
                    for v in c.m.iter_mut() {
                        *v *= f / cur;
                    }
                    self.update_previews();
                    return LabResult::Redraw;
                }
                if inside(self.el("noise value")) {
                    self.editing = Some(("noise value".into(), EditBox::new("", Rule::Number)));
                    return LabResult::Redraw;
                }
                for j in 1..=4 {
                    if inside(self.el(&format!("noise comp{j}"))) {
                        self.comp = (j - 1).min(self.tex.ncomp - 1);
                        return LabResult::Redraw;
                    }
                }
            }
        }
        LabResult::None
    }

    fn color_result(&mut self, r: crate::colordlg::ColorResult) -> LabResult {
        use crate::colordlg::ColorResult;
        match r {
            ColorResult::None => LabResult::None,
            ColorResult::Redraw => LabResult::Redraw,
            ColorResult::Ok(c) => {
                if let Some((k, j, _)) = self.colordlg.take() {
                    self.set_colour(k, j, c);
                }
                LabResult::Redraw
            }
            ColorResult::Cancel => {
                self.colordlg = None;
                LabResult::Redraw
            }
        }
    }

    /// Colour j of component k's map (k = 0: the result's map). Stored as [b, g, r].
    pub fn set_colour(&mut self, k: usize, j: usize, c: reborn_core::glam::Vec3) {
        let b = [(c.z * 255.0) as u8, (c.y * 255.0) as u8, (c.x * 255.0) as u8];
        if k == 0 {
            self.tex.colour.c[j] = b;
        } else if k <= self.tex.ncomp {
            self.tex.comps[k - 1].colour.c[j] = b;
        }
        self.update_previews();
    }

    fn commit(&mut self) {
        let Some((n, t)) = self.editing.take() else { return };
        if t.text().trim().is_empty() {
            return;
        }
        let v = t.number();
        match n.as_str() {
            "filter A value" => self.filter_mut().gain = v as f32,
            "filter B value" => self.filter_mut().bias = v as f32,
            "filter C value" => self.filter_mut().n = v as i32,
            "noise value" => {
                let k = self.comp.min(self.tex.ncomp - 1);
                let c = self.comp_mut(k);
                let cur = (c.m[0] * c.m[0] + c.m[3] * c.m[3] + c.m[6] * c.m[6]).sqrt().max(1e-9);
                for x in c.m.iter_mut() {
                    *x *= v.max(1e-3) / cur;
                }
            }
            _ => {}
        }
        self.update_previews();
    }

    pub fn key(&mut self, key: DlgKey) -> LabResult {
        if let Some((_, _, d)) = &mut self.colordlg {
            let r = d.key(key);
            return self.color_result(r);
        }
        let Some((_, t)) = &mut self.editing else {
            return if key == DlgKey::Enter { LabResult::Ok } else { LabResult::None };
        };
        match key {
            DlgKey::Enter => self.commit(),
            DlgKey::Tab => {}
            DlgKey::Edit(k) => {
                t.key(k);
            }
        }
        LabResult::Redraw
    }

    /// Scripts: press an element by name (centre of its rectangle).
    pub fn click(&mut self, name: &str, alt: bool) -> LabResult {
        let r = self.el(name);
        self.press((r.0 + r.2) / 2, (r.1 + r.3) / 2, alt)
    }
}

#[cfg(test)]
mod tests {
    /// Environmental Attributes' second Randomize in real/ef4, whose generator started at 84302369: the
    /// texture in its saved file.
    #[test]
    fn randomize_as_recorded() {
        let draws = [
            0x6057u32, 0xe570, 0x00f0, 0x2d6a, 0x6422, 0x1272, 0x58e9, 0x495a, 0xf4c2, 0x609e, 0xe010, 0x9b42, 0xc439, 0xbba3, 0xf40d, 0x0bde, 0xb3ab, 0x3edd, 0x0196, 0xf0c5, 0xaa89, 0xf532, 0xf2e0,
            0x3c1b, 0x1c59, 0x1c7c, 0xe981, 0xbd86, 0x7d8c, 0xc017, 0xcc60, 0x60db, 0xe194, 0x9315, 0x91b3, 0xa6ae, 0xebaf, 0x6223, 0xf8f7, 0xf8ac, 0xba8f, 0x54ed, 0x6221, 0x0be8, 0xa8ef, 0xdf68,
        ];
        let (mut t, mut k) = (super::new_texture(), 0);
        t.randomize(&mut || {
            k += 1;
            draws[k - 1]
        });
        assert_eq!(k, draws.len());
        assert_eq!((t.ncomp, t.outputs, t.blend, t.colour.mode), (1, 3, [1, 1], 16));
        assert_eq!(t.colour.c, [[120, 120, 225], [225, 212, 58], [95, 40, 139]]);
        let c = &t.comps[0];
        assert_eq!((c.flags, c.ntype, c.mode, c.octaves, c.acc, c.colour.mode), (3, 20, 0, 2, 3, 5));
        assert_eq!((c.np, c.tp), ([-141, -84, 140, 131, 149], [88, 2, 176, 109, 168]));
        assert_eq!((c.filter.kind, c.filter.n, c.filter.gain), (8, 5, 1.7709738));
    }

    use super::*;
    #[test]
    fn default_texture_varies() {
        let Some(pm) = Perm::locate() else { return };
        let t = new_texture();
        let g = reborn_core::btexture::Globals { g358: 0.0, g500: 0.0, g388: 1.0 };
        let vals: Vec<f64> = (0..20).map(|i| t.eval(&pm, [i as f64 * 0.37, 0.2, 0.37], &g).0).collect();
        let (lo, hi) = vals.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        eprintln!("{vals:?} supported {}", t.supported());
        assert!(hi - lo > 0.05, "texture is flat: {vals:?}");
    }
}

/// A number as the editor's fields show it: up to four decimals, trailing zeros dropped
/// (real/dte4: -4, 2.4747, 2).
/// Bryce's filter preview curve (0x47b8ad): the curve's y inside a preview `w` by `h` for each
/// column x = 0 .. w - 2 (t = x / (w - 1); real draws from x = 1).
pub fn filter_curve(f: &reborn_core::btexture::Filter, w: i32, h: i32) -> Vec<i32> {
    let n = (w - 1).max(1);
    (0..n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let g = reborn_core::btexture::Globals { g358: t, g500: t, g388: t };
            let v = (1.0 - (t * 12.48).sin()) * 0.5;
            let fv = reborn_core::btexture::filter(v, f, &g);
            // trunc(m * 0.95) on the x87: 0.95 as a double is just below 0.95, so a product
            // that would be whole falls to the integer below (60 -> 56).
            let m = (h as f64 * fv) as i32;
            let k = if m > 0 { (19 * m - 1) / 20 } else { 0 };
            h - k - 2
        })
        .collect()
}

fn num4(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// The preview of a texture on a flat, a cube or a sphere (0x5b16e0): see `Dte::render_flat`; the
/// texture library's too (0x4be91a). `whole`: the combination, not one component.
pub fn shaped(t: &Texture, perm: &reborn_core::bnoise::Perm, shape: usize, n: usize, sc: f64, whole: bool) -> Image {
    let mut t = t.clone();
    t.outputs |= 2;
    let cs = &t.comps[..t.ncomp];
    let alpha = cs.iter().any(|c| c.flags & 1 != 0);
    // The whole is in colour too when only values come out but it maps them to colours itself
    // (0x5b1848..0x5b1853; the duck's cloud in real/eg1 s17). REBORN_DTE_GREYWHOLE: grey, as before.
    let maps = whole && alpha && t.colour.mode != 0 && !reborn_core::envflag::flag("REBORN_DTE_GREYWHOLE");
    let colour = maps || cs.iter().any(|c| c.flags & 2 != 0);
    let bump = cs.iter().any(|c| c.bump_on);
    let mut px = vec![[0u8, 0, 0, 255]; n * n];
    for row in 0..n {
        let v = 1.0 - row as f64 / n as f64;
        for col in 0..n {
            let u = col as f64 / n as f64;
            let c0 = (n / 2) as f64;
            let (x, y) = (col as f64, row as f64);
            let (p, nrm, g) = match shape {
                1 => {
                    let a = (x - c0 - 12.0) / c0;
                    // B is kept in single precision, rounded down (0x5b18ca sets the rounding), and A is not:
                    // along the edge the right face has the points where B lost something (real/tp2 s19).
                    // REBORN_CUBE_TIES: the top face has them all, as before.
                    let b = (c0 - 12.0 - y) / c0;
                    let b = if reborn_core::envflag::flag("REBORN_CUBE_TIES") { b } else { down32(b) };
                    let (p, nm) = if a < 0.0 && b < 0.0 {
                        ([a * sc, b * sc, 0.0], [0.0, 0.0, 1.0])
                    } else if a > b {
                        ([0.0, (b - a) * sc, a * sc], [1.0, 0.0, 0.0])
                    } else {
                        ([(a - b) * sc, 0.0, b * sc], [0.0, 1.0, 0.0])
                    };
                    let sl = 1.0 - f64::abs(nm[1]);
                    (p, nm, reborn_core::btexture::Globals { g358: sl, g500: 1.0 + 3.0 * p[1], g388: 1.0 - sl })
                }
                2 => {
                    let (dx, dy) = (x - c0, c0 - y);
                    let r = (dx * dx + dy * dy).sqrt();
                    let dz = c0 - r;
                    let l = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-12);
                    let nm = [dx / l, dy / l, dz / l];
                    let p = if r <= c0 { [nm[0] * sc, nm[1] * sc, nm[2] * sc] } else { [0.0; 3] };
                    (p, nm, reborn_core::btexture::Globals { g358: 1.0 - nm[1].abs(), g500: v, g388: nm[0].clamp(0.0, 1.0) })
                }
                _ => ([u * sc, v * sc, 0.0], [0.0, 0.0, 1.0], reborn_core::btexture::Globals { g358: u.abs(), g500: v, g388: 1.0 - u.abs() }),
            };
            let (val, bgr) = t.eval(perm, p, &g);
            let c = if colour {
                [bgr[2], bgr[1], bgr[0]]
            } else if alpha {
                let a = ((val * 254.0) as i64 & 0xff) as u8;
                [a, a, a]
            } else {
                [0x7f; 3]
            };
            let (ny, nz) = if bump {
                let b = t.bump(perm, p, &g);
                (nrm[1] - 10.0 * b[1], nrm[2] - 10.0 * b[2])
            } else {
                (nrm[1], nrm[2])
            };
            let s = ((nz + 1.0) * 0.5 + 0.8 * ny).clamp(0.0, 2.0);
            let sh = |c: u8| ((c as f64 * s) as i64).clamp(0, 255) as u8;
            px[row * n + col] = [sh(c[0]), sh(c[1]), sh(c[2]), 255];
        }
    }
    Image { w: n, h: n, px }
}

/// The largest single-precision number not above `v`.
fn down32(v: f64) -> f64 {
    let f = v as f32;
    (if f as f64 > v { f.next_down() } else { f }) as f64
}
