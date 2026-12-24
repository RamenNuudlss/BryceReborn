//! The Terrain Editor (Objects ▸ Edit Object… on a terrain). Art and layout come from the user's
//! Data/terraineditor.dat at runtime; element rects in the elevation panel are relative to (14, 0).

use crate::matlab::LabResult;
use reborn_core::glam::FloatExt;
use reborn_core::glam::{Mat3, Vec3};
use reborn_core::picture::Image;
use reborn_core::render::RenderSettings;
use reborn_core::terrain::HeightField;
use reborn_core::ui::{blit, UiFile};

const PANEL: (i32, i32) = (14, 0);
const VIEW2D: (i32, i32, i32) = (338, 7, 256);
const VIEW3D: (i32, i32, i32, i32) = (21, 242, 256, 192);
const OK: (i32, i32, i32, i32) = (605, 451, 627, 473);
const CANCEL: (i32, i32, i32, i32) = (568, 451, 590, 473);
/// Top of the embedded time controls (timecontrols.dat): the real oldcanyon capture's green
/// guide rows are 444..447 below the editor's top ("guide working" at guideline y + 1 = 31).
const TC_Y: i32 = 415;

pub struct TerrainEd {
    ui: UiFile,
    background: Image,
    pub field: HeightField,
    original: HeightField,
    undo: Option<HeightField>,
    view2d: Image,
    view3d: Image,
    /// Brush size (grid fraction), hardness and flow, 0..1.
    size: f32,
    hard: f32,
    flow: f32,
    seed: u64,
    painting: bool,
    lowering: bool,
    /// Elevation (0) or Filtering (1) panel, the chosen filter curve, and the panel art.
    tab: usize,
    filter: usize,
    filter_bg: Option<Image>,
    elev_bg: Option<Image>,
    /// Control being dragged: (name, last x).
    drag: Option<(String, i32, i32)>,
    /// Pictures tab: two source height maps, their blend (0 = A, 1 = B) and combine mode
    /// (0 blend, 1 multiply, 2 maximum); the panel art.
    pub sources: [Option<HeightField>; 2],
    pub blend: f32,
    pub combine: usize,
    pict_bg: Option<Image>,
    /// Asks the app for an image file for source 0 / 1.
    pub want_load: Option<usize>,
    /// Brush behaviour: 0 elevation, 1 paint the filter effect, 2 unpaint (back to the original).
    pub brush_mode: usize,
    /// Filter strength (filter options): 1.0 full, 0.5 half.
    pub filter_amount: f32,
    /// 2D view colour map: 0 grey, 1 terrain colours.
    pub color_map: usize,
    /// 3D preview: shaded or height-banded (terrain options).
    pub banded: bool,
    /// Crop: waiting for a rectangle on the 2D view, and its corners while dragging.
    pub cropping: bool,
    crop_rect: Option<(f32, f32, f32, f32)>,
    /// Sea level (level control): heights below it are flattened on release.
    pub level: f32,
    /// The time controls at the bottom, and the animation duration and time for its guide.
    time: Option<crate::matlab::TimeControls>,
    pub guide: (f32, f64),
}

/// Image -> heights: luminance resampled onto an n×n grid.
pub fn heights_from_image(img: &Image, n: usize) -> HeightField {
    let mut f = HeightField::flat(n);
    for z in 0..n {
        for x in 0..n {
            let p = img.px[(z * img.h / n).min(img.h - 1) * img.w + (x * img.w / n).min(img.w - 1)];
            f.h[z * n + x] = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0;
        }
    }
    f
}

/// Bryce's 2D views show the height field with its last row at the top: oldcanyon's terrain 5
/// against the real editor capture correlates 0.98 flipped and 0.61 as stored.
/// REBORN_TEDIT_ZDOWN draws row 0 at the top as before.
fn flip_z() -> bool {
    !reborn_core::envflag::flag("REBORN_TEDIT_ZDOWN")
}

/// Copy an opaque image exactly. An alpha blend of a 255-alpha image floors 255/256 and left
/// the editor 2 levels darker than the real one (128 -> 126 on the panel grey), as it did the
/// Materials Lab. REBORN_TEDIT_BLENDART blends as before.
fn copy(px: &mut [[u8; 4]], w: usize, h: usize, img: &Image, x: i32, y: i32) {
    if reborn_core::envflag::flag("REBORN_TEDIT_BLENDART") {
        blit(px, w, h, img, x, y);
    } else {
        reborn_core::ui::blit_k(px, w, h, img, x, y, reborn_core::ui::OPAQUE, false);
    }
}

fn opaque(i: &Image) -> Image {
    Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() }
}

impl TerrainEd {
    pub fn open(bryce: &std::path::Path, field: &HeightField) -> Option<TerrainEd> {
        let ui = UiFile::load(&bryce.join("Data").join("terraineditor.dat")).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        let mut bg = Image { w: 640, h: 480, px: vec![[0, 0, 0, 255]; 640 * 480] };
        for (name, x, y) in [("terrain editor bk", 0, 0), ("elev background", PANEL.0, PANEL.1)] {
            if let Some(i) = ui.images.get(name) {
                copy(&mut bg.px, 640, 480, &opaque(i), x, y);
            }
        }
        let filter_bg = ui.images.get("filter background").map(|i| opaque(i));
        let elev_bg = ui.images.get("elev background").map(|i| opaque(i));
        let pict_bg = ui.images.get("pictures background").map(|i| opaque(i));
        let old_brush = reborn_core::envflag::flag("REBORN_TEDIT_OLDBRUSH");
        let mut t = TerrainEd {
            tab: 0,
            filter: 0,
            filter_bg,
            elev_bg,
            ui,
            background: bg,
            field: field.clone(),
            original: field.clone(),
            undo: None,
            view2d: Image { w: 1, h: 1, px: vec![[0; 4]] },
            view3d: Image { w: 1, h: 1, px: vec![[0; 4]] },
            // The real editor opens on "size 2", "hard 9" and "flow 5" (oldcanyon capture; exact
            // image matches): the values that draw those states. REBORN_TEDIT_OLDBRUSH keeps the
            // earlier defaults.
            size: if old_brush { 0.08 } else { 2.0 / 9.0 * 0.25 },
            hard: if old_brush { 0.3 } else { 1.0 },
            flow: if old_brush { 0.02 } else { 5.0 / 11.0 * 0.1 },
            seed: 7,
            painting: false,
            lowering: false,
            drag: None,
            sources: [None, None],
            blend: 0.5,
            combine: 0,
            pict_bg,
            want_load: None,
            brush_mode: 0,
            filter_amount: 1.0,
            color_map: 0,
            banded: false,
            cropping: false,
            crop_rect: None,
            level: 0.0,
            time: crate::matlab::TimeControls::load(&bryce.join("Data")),
            guide: (0.0, 0.0),
        };
        t.refresh(true);
        Some(t)
    }

    /// Redraw the 2D view (always) and the 3D preview (when `full`).
    fn refresh(&mut self, full: bool) {
        let n = VIEW2D.2 as usize;
        let f = &self.field;
        let mut px = vec![[0u8, 0, 0, 255]; n * n];
        let flip = flip_z();
        let linear = reborn_core::envflag::flag("REBORN_TEDIT_LINEAR2D");
        for y in 0..n {
            let fy = if flip { n - 1 - y } else { y };
            for x in 0..n {
                let (gx, gz) = (x * (f.res - 1) / (n - 1), fy * (f.res - 1) / (n - 1));
                let h = f.get(gx, gz);
                // Grey = 255·h^0.6 (fitted on oldcanyon's terrain 5 against the real editor: mean
                // error 3.1, against 26 for 255·h). REBORN_TEDIT_LINEAR2D keeps 255·h.
                let v = if linear { (h * 255.0) as u8 } else { (h.clamp(0.0, 1.0).powf(0.6) * 255.0) as u8 };
                px[y * n + x] = if self.color_map == 1 {
                    // Terrain colours: water, green lowlands, brown slopes, white peaks.
                    let c = if h < 0.02 { [40, 80, 160] } else if h < 0.4 { [60 + (h * 150.0) as u8, 120 + (h * 100.0) as u8, 50] } else if h < 0.8 { [130 + (h * 60.0) as u8, 100 + (h * 40.0) as u8, 70] } else { [235, 235, 240] };
                    [c[0], c[1], c[2], 255]
                } else {
                    [v, v, v, 255]
                };
            }
        }
        self.view2d = Image { w: n, h: n, px };
        if let Some((a, b, c, d)) = self.crop_rect {
            let (x0, y0, x1, y1) = (a.min(c), b.min(d), a.max(c), b.max(d));
            let nn = n as f32;
            for k in 0..n {
                let t = k as f32 / nn;
                for (x, y) in [(t, y0), (t, y1), (x0, t), (x1, t)] {
                    let inside = (x >= x0 && x <= x1) && (y >= y0 && y <= y1);
                    if inside {
                        let (px_, mut py_) = (((x * nn) as usize).min(n - 1), ((y * nn) as usize).min(n - 1));
                        if flip {
                            py_ = n - 1 - py_;
                        }
                        self.view2d.px[py_ * n + px_] = [255, 60, 40, 255];
                    }
                }
            }
        }
        if full {
            self.view3d = if old_preview() { preview3d(&self.field, VIEW3D.2 as usize, VIEW3D.3 as usize) } else if iso_preview() { preview_iso(&self.field) } else { preview_vox(&self.field, &vox_palette()) };
            if self.banded {
                // Height bands every tenth of the range.
                let img = &mut self.view3d;
                for p in img.px.iter_mut().filter(|p| p[3] == 255) {
                    let l = (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3;
                    if l % 26 < 3 {
                        *p = [20, 20, 20, 255];
                    }
                }
            }
        }
    }

    fn checkpoint(&mut self) {
        self.undo = Some(self.field.clone());
    }

    /// Elevation-panel buttons.
    fn op(&mut self, name: &str) -> bool {
        self.checkpoint();
        let res = self.field.res;
        self.seed += 1;
        match name {
            "elev filtering tab" => {
                self.undo = None;
                self.tab = 1;
                return true;
            }
            "filter elevation tab" => {
                self.undo = None;
                self.tab = 0;
                return true;
            }
            n if n.starts_with("filter ") && n[7..].parse::<usize>().is_ok() => {
                self.undo = None;
                self.filter = n[7..].parse().unwrap();
                return true;
            }
            "filter reset" => {
                self.undo = None;
                self.filter = 0;
                return true;
            }
            "elev pictures tab" | "filter pictures tab" => {
                self.undo = None;
                self.tab = 2;
                return true;
            }
            "pictures elevation tab" | "pictures filtering tab" => {
                self.undo = None;
                self.tab = if name == "pictures elevation tab" { 0 } else { 1 };
                return true;
            }
            // The picture becomes the terrain (0x4e5779, the same 0x4e2120 as the Pictures tab's).
            "elev picture" => {
                self.want_load = Some(2);
                return true;
            }
            "pictures load src0" | "pictures load src1" => {
                self.undo = None;
                self.want_load = Some(usize::from(name.ends_with('1')));
                return true;
            }
            "pictures copy src0" | "pictures copy src1" => {
                self.undo = None;
                self.sources[usize::from(name.ends_with('1'))] = Some(self.field.clone());
                return true;
            }
            "pictures paste src0" | "pictures paste src1" => {
                let Some(src) = self.sources[usize::from(name.ends_with('1'))].clone() else {
                    self.undo = None;
                    return false;
                };
                self.field = src.resample(res);
            }
            "pictures options" => {
                self.undo = None;
                self.combine = (self.combine + 1) % 3;
                return true;
            }
            "pictures apply" => {
                // Combine the sources (blend / multiply / maximum) into the terrain.
                let (Some(a), Some(b)) = (self.sources[0].as_ref().map(|f| f.resample(res)), self.sources[1].as_ref().map(|f| f.resample(res))) else {
                    if let Some(a) = self.sources[0].as_ref().or(self.sources[1].as_ref()) {
                        self.field = a.resample(res);
                        return true;
                    }
                    self.undo = None;
                    return false;
                };
                let t = self.blend;
                for i in 0..self.field.h.len() {
                    let (x, y) = (a.h[i], b.h[i]);
                    self.field.h[i] = match self.combine {
                        1 => x.lerp(x * y, t),
                        2 => x.lerp(x.max(y), t),
                        _ => x.lerp(y, t),
                    };
                }
            }
            "filter options" => {
                self.undo = None;
                self.filter_amount = if self.filter_amount > 0.75 { 0.5 } else { 1.0 };
                return true;
            }
            "terrain options" => {
                self.undo = None;
                self.banded = !self.banded;
                return true;
            }
            "brush behavior popup" | "brush behavior text" => {
                self.undo = None;
                self.brush_mode = (self.brush_mode + 1) % 3;
                return true;
            }
            "color map icon" => {
                self.undo = None;
                self.color_map = (self.color_map + 1) % 2;
                return true;
            }
            "crop" | "crop item" => {
                self.undo = None;
                self.cropping = true;
                self.crop_rect = None;
                return true;
            }
            "fit" => {
                // Fit: stretch the heights to the full 0..1 range.
                self.field.normalize();
            }
            "on" | "off" => {
                // Brush on / off: "off" leaves the 2D view for looking only.
                self.undo = None;
                self.brush_mode = if name == "off" { 3 } else { 0 };
                return true;
            }
            "filter smooth" => self.field.smooth(1),
            "resolution popup" => {
                // Bryce's grid sizes, cycling upwards.
                const SIZES: [usize; 7] = [16, 32, 64, 128, 256, 512, 1024];
                let next = SIZES.iter().copied().find(|&n| n > res).unwrap_or(SIZES[0]);
                self.field = self.field.resample(next);
            }
            "filter apply" => {
                let k = self.filter_amount;
                for v in &mut self.field.h {
                    *v = v.lerp(filter_curve(self.filter, *v), k);
                }
            }
            "elev new" => self.field = HeightField::flat(res),
            "elev invert" => self.field.invert(),
            "elev undo" => {
                if let Some(u) = self.undo.take() {
                    // checkpoint() just stored the current field: swap back to the one before it.
                    self.field = u;
                }
                return true;
            }
            "elev erode" | "elev eroded" => {
                if name == "elev eroded" {
                    self.field = HeightField::fractal(res, self.seed, 0.4, 3.0);
                }
                self.field.erode(res * res / 4, self.seed);
            }
            "elev fractal" => self.field = HeightField::fractal(res, self.seed, 0.4, 3.0),
            "elev raise lower" => self.field.raise(0.05),
            "elev sharpening" => self.field.sharpen(1.0),
            "elev smoothing" => self.field.smooth(1),
            "elev gaussian edges" => self.field.edges(0),
            "elev square edges" => self.field.edges(1),
            "elev round edges" => self.field.edges(2),
            "elev basic noise" => self.field.add_noise(0, 0.05, self.seed),
            "elev slope noise" => self.field.add_noise(1, 0.05, self.seed),
            "elev height noise" => self.field.add_noise(2, 0.05, self.seed),
            "elev 2 mounds/relief noise" => self.field.add_noise(0, 0.15, self.seed),
            "elev 2 dampen/raise edges" => self.field.edges(2),
            "elev 2 equalize/subplateaus" => self.field.normalize(),
            "elev 2 posterize/cross ridge" => {
                for v in &mut self.field.h {
                    *v = (*v * 8.0).round() / 8.0;
                }
            }
            "elev 2 subcontours/bubble ridge" => {
                for v in &mut self.field.h {
                    *v = (*v - (*v * 16.0).fract() / 64.0).max(0.0);
                }
            }
            "elev 2 spikes/blob maker" => {
                let mut rng = self.seed;
                for _ in 0..12 {
                    rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    let (u, v) = (((rng >> 33) % 1000) as f32 / 1000.0, ((rng >> 13) % 1000) as f32 / 1000.0);
                    self.field.brush(u, v, 0.04, 0.0, 0.4);
                }
            }
            "elev 2 sawtooth/cross ridge2" => {
                for v in &mut self.field.h {
                    *v = (*v * 4.0).fract();
                }
            }
            _ => {
                self.undo = None;
                return false;
            }
        }
        true
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ftext: &dyn Fn(&mut [[u8; 4]], [i32; 4], &str, &str, f32, u32, u32) -> bool) {
        copy(px, w, h, &self.background, ox, oy);
        // Left panel: elevation or filtering.
        if self.tab == 1 {
            if let Some(b) = &self.filter_bg {
                copy(px, w, h, b, ox + PANEL.0, oy + PANEL.1);
            }
            if let Some(e) = self.ui.elements.iter().find(|e| e.name == format!("filter {}", self.filter)) {
                if let Some(img) = self.ui.element_image(e, 1) {
                    blit(px, w, h, img, ox + PANEL.0 + e.rect.left, oy + PANEL.1 + e.rect.top);
                }
            }
            // Source and filtered previews (128×128).
            for (name, f) in [("filter src image", None), ("filter dest image", Some(self.filter))] {
                if let Some(e) = self.ui.elements.iter().find(|e| e.name == name) {
                    let img = self.preview128(f);
                    blit(px, w, h, &img, ox + PANEL.0 + e.rect.left, oy + PANEL.1 + e.rect.top);
                }
            }
        } else if self.tab == 2 {
            if let Some(b) = &self.pict_bg {
                copy(px, w, h, b, ox + PANEL.0, oy + PANEL.1);
            }
            // Source thumbnails and the blend position.
            for k in 0..2 {
                if let Some(f) = &self.sources[k] {
                    let n = 64usize;
                    let img = Image { w: n, h: n, px: (0..n * n).map(|i| { let v = (f.get((i % n) * (f.res - 1) / (n - 1), (i / n) * (f.res - 1) / (n - 1)) * 255.0) as u8; [v, v, v, 255] }).collect() };
                    blit(px, w, h, &img, ox + PANEL.0 + 18 + k as i32 * 90, oy + PANEL.1 + 90);
                }
            }
            if let Some(e) = self.ui.elements.iter().find(|e| e.name == "pictures blend") {
                let x = e.rect.left + (self.blend * (e.rect.width() - 4) as f32) as i32;
                for yy in 0..e.rect.height() {
                    for xx in 0..3 {
                        let (dx, dy) = (ox + PANEL.0 + x + xx, oy + PANEL.1 + e.rect.top + yy);
                        if dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h {
                            px[dy as usize * w + dx as usize] = [250, 60, 40, 255];
                        }
                    }
                }
            }
            text(px, ox + PANEL.0 + 100, oy + PANEL.1 + 208, ["Blend", "Multiply", "Maximum"][self.combine], [20, 20, 20, 255]);
        } else if let Some(b) = &self.elev_bg {
            copy(px, w, h, b, ox + PANEL.0, oy + PANEL.1);
        }
        copy(px, w, h, &self.view2d, ox + VIEW2D.0, oy + VIEW2D.1);
        // Height legend and range bracket beside the 2D view, in the "bracket area" (594, 6, 28,
        // 257), as the real editor draws them over its art (oldcanyon capture): a 1 px black
        // frame (x 595 and 608, row 6) around a 12 px ramp at x 596..607, rows 7..262, grey
        // 255·((263.5 − y)/256)^0.6 (the 2D view's mapping; within 2 levels of the capture);
        // then the bracket at x 609 over the full range: "bracket top" at the area's top,
        // "bracket middle" tiled, "bracket center" centred (y 128), "bracket bottom" ending at
        // the area's bottom (each placed to within 0.85 mean error). REBORN_TEDIT_NOLEGEND
        // leaves the art's own ramp.
        if !reborn_core::envflag::flag("REBORN_TEDIT_NOLEGEND") {
            let mut put = |x: i32, y: i32, c: [u8; 4]| {
                let (dx, dy) = (ox + x, oy + y);
                if dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h {
                    px[dy as usize * w + dx as usize] = c;
                }
            };
            for x in 595..=608 {
                put(x, 6, [0, 0, 0, 255]);
            }
            for y in 7..=262 {
                let g = (((263.5 - y as f32) / 256.0).clamp(0.0, 1.0).powf(0.6) * 255.0).round() as u8;
                put(595, y, [0, 0, 0, 255]);
                put(608, y, [0, 0, 0, 255]);
                for x in 596..=607 {
                    put(x, y, [g, g, g, 255]);
                }
            }
            let img = |n: &str| self.ui.images.get(n).map(|a| a.as_ref());
            if let (Some(top), Some(mid), Some(cen), Some(bot)) = (img("bracket top"), img("bracket middle"), img("bracket center"), img("bracket bottom")) {
                let (bx, a0, a1) = (609, 6, 263);
                let (ty, cy, by) = (a0, (a0 + a1) / 2 - cen.h as i32 / 2, a1 - 1 - bot.h as i32);
                // "bracket middle" fills the gaps between the caps and the centre, the last
                // piece of each gap cut to fit.
                for (g0, g1) in [(ty + top.h as i32, cy), (cy + cen.h as i32, by)] {
                    let mut y = g0;
                    while y < g1 {
                        let rows = (g1 - y).min(mid.h as i32) as usize;
                        let piece = Image { w: mid.w, h: rows, px: mid.px[..rows * mid.w].to_vec() };
                        blit(px, w, h, &piece, ox + bx, oy + y);
                        y += rows as i32;
                    }
                }
                blit(px, w, h, top, ox + bx, oy + ty);
                blit(px, w, h, cen, ox + bx, oy + cy);
                blit(px, w, h, bot, ox + bx, oy + by);
            }
        }
        if old_preview() {
            blit(px, w, h, &self.view3d, ox + VIEW3D.0, oy + VIEW3D.1);
        } else if !iso_preview() {
            vox_shadow(px, w, h, ox + VOX_AT.0, oy + VOX_AT.1);
            blit(px, w, h, &self.view3d, ox + VOX_AT.0, oy + VOX_AT.1);
        } else {
            blit(px, w, h, &self.view3d, ox + ISO_AREA.0, oy + ISO_AREA.1);
        }
        // Brush controls show their value through their state images.
        for (name, v) in [("brush size", self.size / 0.25), ("brush hard", self.hard), ("brush flow", self.flow / 0.1)] {
            if let Some(e) = self.ui.elements.iter().find(|e| e.name == name) {
                let st = ((v.clamp(0.0, 1.0)) * (e.states.len().max(1) - 1) as f32).round() as usize;
                if let Some(img) = self.ui.element_image(e, st) {
                    blit(px, w, h, img, ox + e.rect.left, oy + e.rect.top);
                }
            }
        }
        // The real editor prints no resolution under the 2D view (oldcanyon capture);
        // REBORN_TEDIT_RESTEXT keeps the earlier "512x512" label.
        if reborn_core::envflag::flag("REBORN_TEDIT_RESTEXT") {
            text(px, ox + 340, oy + 300, &format!("{0}x{0}", self.field.res), [220, 220, 220, 255]);
        }
        // Time guide, scrubber and clock at TC_Y; the key stays the grey one in the background
        // art (unlike the lab's yellow key). REBORN_TEDIT_NOGUIDE leaves them out.
        if let Some(tc) = self.time.as_ref().filter(|_| !reborn_core::envflag::flag("REBORN_TEDIT_NOGUIDE")) {
            tc.draw_guide(px, w, h, ox, oy + TC_Y, self.guide, false, false);
            // The clock sits 2 px higher than the guide's origin: at 413 + 45, as in the lab
            // (fitted on the capture).
            tc.draw_clock(px, ox, oy + TC_Y - 2, "00:00:00.00", false, ftext);
        }
        // Brush behaviour: the element's own state art (elevation / paint / unpaint).
        if let Some(e) = self.ui.elements.iter().find(|e| e.name == "brush behavior text") {
            if let Some(img) = e.states.get(self.brush_mode.min(2)).and_then(|n| self.ui.images.get(n)) {
                blit(px, w, h, img, ox + e.rect.left, oy + e.rect.top);
            }
        }
        // Level marker: a 3×3 pure red square centred on the control, at its top at rest (real
        // oldcanyon capture: (320..322, 154..156) in the (305, 154, 33, 68) rect), moving down as
        // the level is dragged. What Bryce's level means is not established; here it is the sea
        // level flattened on release. REBORN_TEDIT_OLDLEVEL draws the earlier blue line.
        if let Some(e) = self.ui.elements.iter().find(|e| e.name == "level control") {
            let old = reborn_core::envflag::flag("REBORN_TEDIT_OLDLEVEL");
            let (x0, x1, y0, y1) = if old {
                let y = e.rect.bottom - (self.level * e.rect.height() as f32) as i32;
                (e.rect.left, e.rect.right, y, y + 1)
            } else {
                let cx = e.rect.left + e.rect.width() / 2;
                let y = e.rect.top + (self.level * (e.rect.height() - 3) as f32) as i32;
                (cx - 1, cx + 2, y, y + 3)
            };
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let (dx, dy) = (ox + xx, oy + yy);
                    if dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h {
                        px[dy as usize * w + dx as usize] = if old { [60, 140, 250, 255] } else { [255, 0, 0, 255] };
                    }
                }
            }
        }
    }

    fn elem_at(&self, x: i32, y: i32) -> Option<String> {
        for e in &self.ui.elements {
            let panel = e.name.starts_with("elev ") || e.name.starts_with("filter ") || e.name.starts_with("pictures ");
            let (dx, dy) = if panel { PANEL } else { (0, 0) };
            let skip = matches!(e.name.as_str(), "terrain editor" | "terrain editor bk" | "elev background" | "filter background" | "elevation panel" | "filtering panel" | "pictures panel" | "gradients panel" | "time controls" | "2d preview" | "3d preview" | "filter src image" | "filter dest image")
                || (e.name.starts_with("filter ") && self.tab != 1)
                || (e.name.starts_with("elev ") && self.tab != 0 && !e.name.ends_with("tab"))
                || (e.name.starts_with("pictures ") && self.tab != 2)
                || e.name == "pictures background"
                || e.name.starts_with("image ");
            if !skip && e.rect.contains(x - dx, y - dy) {
                return Some(e.name.clone());
            }
        }
        None
    }

    fn in2d(&self, x: i32, y: i32) -> Option<(f32, f32)> {
        let (vx, vy, n) = VIEW2D;
        // Field coordinates: v runs up the view when it is flipped (flip_z).
        let row = if flip_z() { vy + n - 1 - y } else { y - vy };
        (x >= vx && y >= vy && x < vx + n && y < vy + n).then(|| ((x - vx) as f32 / n as f32, row as f32 / n as f32))
    }

    pub fn press(&mut self, x: i32, y: i32, lower: bool) -> LabResult {
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
        if inside(OK) {
            return LabResult::Ok;
        }
        if inside(CANCEL) {
            return LabResult::Cancel;
        }
        if let Some((u, v)) = self.in2d(x, y) {
            if self.cropping {
                self.crop_rect = Some((u, v, u, v));
                return LabResult::Redraw;
            }
            if self.brush_mode == 3 {
                return LabResult::None;
            }
            self.checkpoint();
            self.painting = true;
            self.lowering = lower;
            self.stroke(u, v);
            return LabResult::Redraw;
        }
        match self.elem_at(x, y) {
            Some(n) if n == "pictures blend" || n == "level control" => {
                self.drag = Some((n, x, y));
                LabResult::None
            }
            Some(n) if n.starts_with("brush ") && !n.starts_with("brush behavior") => {
                self.drag = Some((n, x, y));
                LabResult::None
            }
            Some(n) => {
                if self.op(&n) {
                    self.refresh(true);
                    LabResult::Redraw
                } else {
                    LabResult::None
                }
            }
            None => LabResult::None,
        }
    }

    fn stroke(&mut self, u: f32, v: f32) {
        match self.brush_mode {
            1 | 2 => {
                // Paint the filter effect in, or paint back toward the terrain as opened.
                let n = self.field.res;
                let (cx, cz) = (u * (n - 1) as f32, v * (n - 1) as f32);
                let r = self.size * n as f32;
                for z in 0..n {
                    for x in 0..n {
                        let d = ((x as f32 - cx).powi(2) + (z as f32 - cz).powi(2)).sqrt();
                        if d >= r {
                            continue;
                        }
                        let w = (1.0 - d / r).powf(1.0 - self.hard * 0.9) * self.flow * 10.0;
                        let i = z * n + x;
                        let cur = self.field.h[i];
                        let target = if self.brush_mode == 1 { filter_curve(self.filter, cur) } else { self.original.resample(n).h[i] };
                        self.field.h[i] = cur.lerp(target, w.clamp(0.0, 1.0));
                    }
                }
            }
            _ => {
                let f = if self.lowering { -self.flow } else { self.flow };
                self.field.brush(u, v, self.size, self.hard, f);
            }
        }
        self.refresh(false);
    }

    pub fn motion(&mut self, x: i32, y: i32) -> LabResult {
        if self.cropping {
            let at = self.in2d(x, y);
            if let (Some(r), Some((u, v))) = (self.crop_rect.as_mut(), at) {
                (r.2, r.3) = (u, v);
                self.refresh(false);
                return LabResult::Redraw;
            }
        }
        if self.painting {
            if let Some((u, v)) = self.in2d(x, y) {
                self.stroke(u, v);
                return LabResult::Redraw;
            }
        }
        if let Some((n, lx, ly)) = self.drag.clone() {
            let d = ((x - lx) - (y - ly)) as f32 * 0.01;
            match n.as_str() {
                "brush size" => self.size = (self.size + d * 0.25).clamp(0.005, 0.25),
                "brush hard" => self.hard = (self.hard + d).clamp(0.0, 1.0),
                "brush flow" => self.flow = (self.flow + d * 0.1).clamp(0.001, 0.1),
                "pictures blend" => self.blend = (self.blend + (x - lx) as f32 / 70.0).clamp(0.0, 1.0),
                "level control" => {
                    // The marker follows the mouse: down raises the level (REBORN_TEDIT_OLDLEVEL: up).
                    let d = (y - ly) as f32 / 68.0;
                    self.level = (self.level + if reborn_core::envflag::flag("REBORN_TEDIT_OLDLEVEL") { -d } else { d }).clamp(0.0, 1.0)
                }
                _ => {}
            }
            self.drag = Some((n, x, y));
            return LabResult::Redraw;
        }
        LabResult::None
    }

    pub fn release(&mut self, _x: i32, _y: i32) -> LabResult {
        if self.cropping {
            if let Some((a, b, c, d)) = self.crop_rect.take() {
                self.cropping = false;
                self.crop_to(a.min(c), b.min(d), a.max(c), b.max(d));
                self.refresh(true);
                return LabResult::Redraw;
            }
        }
        if let Some((n, _, _)) = self.drag.take() {
            if n == "level control" && self.level > 0.0 {
                // Sea level: everything below it is flattened to it.
                self.checkpoint();
                let l = self.level;
                for v in &mut self.field.h {
                    *v = v.max(l);
                }
                self.refresh(true);
                return LabResult::Redraw;
            }
        }
        if std::mem::take(&mut self.painting) {
            self.refresh(true);
            return LabResult::Redraw;
        }
        LabResult::None
    }

    /// Crop: keep the (u0, v0)-(u1, v1) part of the grid, resampled to the full resolution.
    pub fn crop_to(&mut self, u0: f32, v0: f32, u1: f32, v1: f32) {
        if u1 - u0 < 0.02 || v1 - v0 < 0.02 {
            return;
        }
        self.checkpoint();
        let n = self.field.res;
        let src = self.field.clone();
        for z in 0..n {
            for x in 0..n {
                let sx = ((u0 + (u1 - u0) * x as f32 / (n - 1) as f32) * (n - 1) as f32).round() as usize;
                let sz = ((v0 + (v1 - v0) * z as f32 / (n - 1) as f32) * (n - 1) as f32).round() as usize;
                self.field.h[z * n + x] = src.get(sx.min(n - 1), sz.min(n - 1));
            }
        }
    }

    /// 0 and 1: the Pictures tab's; 2: the terrain itself.
    pub fn set_source(&mut self, k: usize, f: HeightField) {
        if k == 2 {
            self.undo = Some(self.field.clone());
            self.field = f;
            self.refresh(true);
            return;
        }
        self.sources[k.min(1)] = Some(f);
    }

    /// Script hooks.
    pub fn run(&mut self, op: &str) {
        if self.op(op) {
            self.refresh(true);
        }
    }
    pub fn paint(&mut self, u: f32, v: f32, lower: bool) {
        self.lowering = lower;
        self.stroke(u, v);
        self.refresh(true);
    }

    /// The terrain as a 128×128 grey image, optionally through a filter curve.
    fn preview128(&self, filter: Option<usize>) -> Image {
        let n = 128usize;
        let f = &self.field;
        let px = (0..n * n)
            .map(|i| {
                let (x, y) = (i % n, if flip_z() { n - 1 - i / n } else { i / n });
                let v = f.get(x * (f.res - 1) / (n - 1), y * (f.res - 1) / (n - 1));
                let v = filter.map_or(v, |k| filter_curve(k, v));
                let g = (v.clamp(0.0, 1.0) * 255.0) as u8;
                [g, g, g, 255]
            })
            .collect();
        Image { w: n, h: n, px }
    }

    pub fn changed(&self) -> bool {
        self.field.h != self.original.h
    }
}

/// REBORN_TEDIT_RENDERPREVIEW: the earlier ray-traced preview on a sky-coloured rectangle.
fn old_preview() -> bool {
    reborn_core::envflag::flag("REBORN_TEDIT_RENDERPREVIEW")
}

/// Lab-coordinate area of the 3D preview: (left, top, width, height), under the elevation panel.
const ISO_AREA: (i32, i32, i32, i32) = (0, 236, 300, 194);

/// The 3D preview as the real editor draws it: the height field as grey, z-buffered triangles
/// over the editor art (no background), on its base square, with a translucent shadow plate
/// below. Everything here is fitted on the real oldcanyon capture (terrain 5), not read from
/// the exe:
/// * View: perspective with yaw −0.7414 rad, pitch 0.579 rad, 158 px per unit, centre (149.1,
///   337.75) in the editor, viewer distance 7.19 units, the field's rows running away from the
///   viewer (as in the flipped 2D view), heights × 0.583 of the base width. Silhouette IoU 0.936.
/// * Grey from height alone, piecewise linear through the capture's mean grey per tenth of
///   height (31, 59, 74, 91, 125, 168, 194, 208, 224 at 0.05 .. 0.85). The real preview also
///   has slope lighting (faces toward screen-left are brighter), but flat-shaded lighting
///   scored worse per pixel at this registration (preview area mean error 10.6 -> 11.8..14.2),
///   so it is left out.
/// * The shadow plate, 0.129 units below the base, multiplies the art by 0.8.
fn preview_iso(f: &HeightField) -> Image {
    let (aw, ah) = (ISO_AREA.2 as usize, ISO_AREA.3 as usize);
    let mut img = Image { w: aw, h: ah, px: vec![[0, 0, 0, 0]; aw * ah] };
    let mut zb = vec![f32::NEG_INFINITY; aw * ah];
    let (th, ph, sc, cx, cy, hs, plate, dist) = (-0.7414f32, 0.579f32, 158.0f32, 149.1f32, 337.75f32, 0.583f32, 0.129f32, 7.19f32);
    let (ct, st, cp, sp) = (th.cos(), th.sin(), ph.cos(), ph.sin());
    // World (x, y, z) -> (screen x, screen y in the area, depth toward the viewer).
    let proj = |x: f32, y: f32, z: f32| -> (f32, f32, f32) {
        let z = -z;
        let (xx, zz) = (x * ct - z * st, x * st + z * ct);
        let (yv, zv) = (y * cp - zz * sp, y * sp + zz * cp);
        let k = dist / (dist - zv);
        (cx + sc * xx * k - ISO_AREA.0 as f32, cy - sc * yv * k - ISO_AREA.1 as f32, zv)
    };
    let grey = |h: f32| -> u8 {
        const G: [f32; 9] = [31.0, 59.0, 74.0, 91.0, 125.0, 168.0, 194.0, 208.0, 224.0];
        let t = (h.clamp(0.0, 1.0) - 0.05) * 10.0;
        let v = if t <= 0.0 { G[0] + (G[1] - G[0]) * t } else if t >= 8.0 { G[8] + (G[8] - G[7]) * (t - 8.0) } else { let i = t.floor() as usize; G[i] + (G[i + 1] - G[i]) * (t - i as f32) };
        v.clamp(0.0, 255.0) as u8
    };
    // Fill one screen triangle with z-buffering; `col` gives the colour at barycentric weights.
    let tri = |img: &mut Image, zb: &mut [f32], a: (f32, f32, f32), b: (f32, f32, f32), c: (f32, f32, f32), col: &dyn Fn(f32, f32, f32) -> [u8; 4]| {
        let (x0, x1) = (a.0.min(b.0).min(c.0).floor().max(0.0) as i32, a.0.max(b.0).max(c.0).ceil().min(aw as f32 - 1.0) as i32);
        let (y0, y1) = (a.1.min(b.1).min(c.1).floor().max(0.0) as i32, a.1.max(b.1).max(c.1).ceil().min(ah as f32 - 1.0) as i32);
        let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
        if area.abs() < 1e-9 {
            return;
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px_, py_) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((b.0 - px_) * (c.1 - py_) - (c.0 - px_) * (b.1 - py_)) / area;
                let w1 = ((c.0 - px_) * (a.1 - py_) - (a.0 - px_) * (c.1 - py_)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = w0 * a.2 + w1 * b.2 + w2 * c.2;
                let i = y as usize * aw + x as usize;
                if z > zb[i] {
                    zb[i] = z;
                    img.px[i] = col(w0, w1, w2);
                }
            }
        }
    };
    // The shadow plate first, behind everything (depth −inf + 1 so the terrain covers it).
    let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
    let pc: Vec<(f32, f32, f32)> = corners.iter().map(|&(x, z)| { let p = proj(x, -plate, z); (p.0, p.1, -1e6) }).collect();
    let shadow = |_: f32, _: f32, _: f32| [0, 0, 0, 51];
    tri(&mut img, &mut zb, pc[0], pc[1], pc[2], &shadow);
    tri(&mut img, &mut zb, pc[0], pc[2], pc[3], &shadow);
    // The terrain, on at most a 256×256 grid.
    let n = f.res.min(256).max(2);
    let at = |i: usize, j: usize| -> (f32, (f32, f32, f32)) {
        let (gx, gz) = (i * (f.res - 1) / (n - 1), j * (f.res - 1) / (n - 1));
        let h = f.get(gx, gz);
        (h, proj(i as f32 / (n - 1) as f32 - 0.5, h * hs, j as f32 / (n - 1) as f32 - 0.5))
    };
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let (ha, a) = at(i, j);
            let (hb, b) = at(i + 1, j);
            let (hc, c) = at(i + 1, j + 1);
            let (hd, d) = at(i, j + 1);
            let g1 = move |w0: f32, w1: f32, w2: f32| { let g = grey(w0 * ha + w1 * hb + w2 * hc); [g, g, g, 255] };
            let g2 = move |w0: f32, w1: f32, w2: f32| { let g = grey(w0 * ha + w1 * hc + w2 * hd); [g, g, g, 255] };
            tri(&mut img, &mut zb, a, b, c, &g1);
            tri(&mut img, &mut zb, a, c, d, &g2);
        }
    }
    img
}

/// REBORN_TEDIT_ISOPREVIEW: the earlier fitted triangle preview (preview_iso) instead of the
/// exe's voxel renderer below.
fn iso_preview() -> bool {
    reborn_core::envflag::flag("REBORN_TEDIT_ISOPREVIEW")
}

/// The resting 3D preview's plate in its 256 x 192 target, as 16.16 screen points with map
/// coordinates (fractions of the map), from a gdb dump of 0x5f58a0's vertices on real oldcanyon
/// (docs/re-notes/terrain-preview.md). They follow from 0x509ec0 and 0x50a400: a 256-unit square
/// turned by -[obj+0x420] = -(7.01622 - 2 pi) about its normal, tilted by [obj+0x428] = pi/6, at
/// 4 x 256 units, projected with 640 / z about (128, 96). The plate does not depend on the terrain.
const VOX_QUAD: [(i32, i32, f64, f64); 4] = [
    (7930493, 10661803, 0.005, 0.005),
    (15852806, 6487061, 0.998046875, 0.005),
    (8725221, 3080207, 0.998046875, 0.998046875),
    (1043077, 6098960, 0.005, 0.998046875),
];
/// The preview target (0x639b24 x 0x639b2c) and its place in the editor.
const VOX_W: usize = 256;
const VOX_H: usize = 192;

/// Bryce's polygon filler 0x5f58a0 for the convex plate: spans at 16.16 rows `y` from the lowest
/// vertex up by `step` while y >= the top vertex, each span's ends on the quad's edges with map
/// coordinates interpolated along them (the vertices' w is 1, so mapping is affine). Calls
/// `span(x0, x1, y, u0, v0, u1, v1)`.
fn vox_fill(quad: &[(i32, i32, f64, f64); 4], step: i32, w: f64, mut span: impl FnMut(i32, i32, i32, f64, f64, f64, f64)) {
    let ymax = quad.iter().map(|q| q.1).max().unwrap();
    let ymin = quad.iter().map(|q| q.1).min().unwrap();
    let mut y = ymax;
    while y >= ymin {
        let mut hits: Vec<(f64, f64, f64)> = Vec::new();
        for k in 0..4 {
            let (a, b) = (quad[k], quad[(k + 1) % 4]);
            let (lo, hi) = if a.1 < b.1 { (a, b) } else { (b, a) };
            if y < lo.1 || y > hi.1 {
                continue;
            }
            let t = if hi.1 == lo.1 { 0.0 } else { (y - lo.1) as f64 / (hi.1 - lo.1) as f64 };
            hits.push((lo.0 as f64 + (hi.0 - lo.0) as f64 * t, (lo.2 + (hi.2 - lo.2) * t) * w, (lo.3 + (hi.3 - lo.3) * t) * w));
        }
        if let (Some(l), Some(r)) = (hits.iter().cloned().reduce(|p, q| if q.0 < p.0 { q } else { p }), hits.iter().cloned().reduce(|p, q| if q.0 > p.0 { q } else { p })) {
            span(l.0.round() as i32, r.0.round() as i32, y, l.1, l.2, r.1, r.2);
        }
        y -= step;
    }
}

/// Where the preview target's (0, 0) sits in the editor.
const VOX_AT: (i32, i32) = (21, 242);

/// The 16-bit map the preview samples (0x639b54): field height x 65535 on a 512 grid, rows as the
/// field's (the real oldcanyon dump, 0..59082, matches the 2D view flipped, as ours is drawn).
fn vox_map(f: &HeightField, n: usize) -> Vec<u16> {
    (0..n * n).map(|i| (f.get((i % n) * (f.res - 1) / (n - 1), (i / n) * (f.res - 1) / (n - 1)).clamp(0.0, 1.0) * 65535.0) as u16).collect()
}

/// The preview's colour per height (0x639b44), as B, G, R, 0. The real table (gdb dump on
/// oldcanyon) is a near-grey ramp from 8 to 255 with tints of at most 2 levels, as if sampled from
/// a picture; 4 + 251 (i / 255)^0.635 fits it to 0.30 mean, 4 max.
fn vox_palette() -> [[u8; 4]; 256] {
    std::array::from_fn(|i| { let g = (4.0 + 251.0 * (i as f64 / 255.0).powf(0.635)).round() as u8; [g, g, g, 0] })
}

/// The resting 3D preview, ported from the exe (docs/re-notes/terrain-preview.md): a voxel
/// renderer over a 512 x 512 16-bit copy of the height field. Returns the terrain layer (alpha 255
/// where drawn); `vox_shadow` darkens the art under it first.
///
/// Span routine 0x5f52d0 (mode 1), per screen column x of each span:
/// * h = bilinear (0xffff - map) >> 8 at the 16.16 map point (u, v), at least 1 (0x639b4c);
///   H = 255 - h; the column rises to top = row - (k H >> 17), k = 42566 (0x634b8c: 65536 x 1.5
///   x 0.5 x the plate normal's screen-plane length, 0x50a2c5);
/// * a per-column y-buffer (0x637b10, 30000 = empty, first set to row + 1 up to 191) draws only
///   above what is already drawn, bottom spans first;
/// * light: s = 255 - clamp((h - h_left) << 4, -64, 192), h_left from the column to the left's
///   latest H (0x638b18);
/// * cast shadow: scanning columns x - 5 down to max(x - h, span start), the first with
///   H_col - H - (x - col) = d > 0 scales s by 180, 165, 160, 155, 150, 145, 140, 135 (d = 1..8,
///   table 0x5f5878) or 125 (d > 8), / 256;
/// * colour: each byte of palette[H] (0x639b44) x s >> 8, x 255 >> 8.
/// Spans step 1/896 of the plate's screen height (0x5f5a63: 512 x 1.75 rows per map).
fn preview_vox(f: &HeightField, pal: &[[u8; 4]; 256]) -> Image {
    let n = 512usize;
    let map = vox_map(f, n);
    let mut img = Image { w: VOX_W, h: VOX_H, px: vec![[0, 0, 0, 0]; VOX_W * VOX_H] };
    let mut ybuf = vec![30000i32; VOX_W];
    let mut prev = vec![0i32; VOX_W + 1]; // prev[x + 1] = 0x638b18[x]; prev[0] = 0x638b14
    let k = 42566i32;
    let (ymax, ymin) = (VOX_QUAD.iter().map(|q| q.1).max().unwrap(), VOX_QUAD.iter().map(|q| q.1).min().unwrap());
    let step = ((ymax - ymin) as f64 / (n as f64 * 1.75)) as i32;
    let top_lim = 192 + ((k * 255) >> 17); // 0x637b08
    let hi = (n - 1) as i32;
    vox_fill(&VOX_QUAD, step, n as f64, |x0, x1, y, u0, v0, u1, v1| {
        let row = (y + 0x8000) >> 16;
        let (xs, mut xe) = (x0 >> 16, (x1 + 0xffff) >> 16);
        if row >= top_lim || row < 0 || xs >= VOX_W as i32 || xe < 0 {
            return;
        }
        let cnt = xe - xs;
        let du = ((u1 - u0) / cnt as f64 * 65536.0 * 0.99999999) as i32;
        let dv = ((v1 - v0) / cnt as f64 * 65536.0 * 0.99999999) as i32;
        let (mut uu, mut vv) = ((u0 * 65536.0) as i32, (v0 * 65536.0) as i32);
        if xe >= VOX_W as i32 {
            xe = VOX_W as i32 - 1;
        }
        let start = xs.max(0);
        if xs >= xe {
            return;
        }
        let mut x = xs;
        loop {
            if x >= 0 && ybuf[x as usize] > 0 {
                let xi = x as usize;
                let cl = |c: i32, m: i32| if c as u32 > m as u32 { if c < 0 { 0 } else { m } } else { c };
                let (iu, iv) = (cl(uu >> 16, hi), cl(vv >> 16, hi));
                let at = |u: i32, v: i32| (0xffff - map[v as usize * n + u as usize] as i32) >> 8;
                let (u1_, v1_) = (if iu < hi { iu + 1 } else { iu }, if iv < hi { iv + 1 } else { iv });
                let (fu, fv) = (uu & 0xffff, vv & 0xffff);
                let a = at(iu, iv) + (((at(u1_, iv) - at(iu, iv)) * fu) >> 16);
                let b = at(iu, v1_) + (((at(u1_, v1_) - at(iu, v1_)) * fu) >> 16);
                let h = (a + (((b - a) * fv) >> 16)).max(1);
                let hh = 255 - h;
                let top = (row - ((k * hh) >> 17)).max(0);
                if ybuf[xi] == 30000 {
                    ybuf[xi] = (row + 1).min(VOX_H as i32 - 1);
                }
                if ybuf[xi] > top {
                    let hl = 255 - prev[xi];
                    let mut d = (h << 4) - (hl << 4);
                    if (d + 0x40) as u32 > 0x100 {
                        d = if d + 0x40 < 0 { -0x40 } else { 0xc0 };
                    }
                    let mut s = 255 - d;
                    let lim = (x - h).max(start);
                    let mut col = x - 5;
                    while col > lim - 1 && x - 5 > lim {
                        let dd = col - hh - x + prev[col as usize + 1];
                        if dd > 0 {
                            const T: [i32; 8] = [180, 165, 160, 155, 150, 145, 140, 135];
                            s = (s * if dd <= 8 { T[dd as usize - 1] } else { 125 }) >> 8;
                            break;
                        }
                        col -= 1;
                    }
                    let p = pal[hh as usize];
                    let ch = |b: u8| -> u8 { let c = (b as i32 * s) >> 8; cl((c * 255) >> 8, 255) as u8 };
                    let c = [ch(p[2]), ch(p[1]), ch(p[0]), 255];
                    let mut r = ybuf[xi];
                    while r >= top {
                        if (r as usize) < VOX_H {
                            img.px[r as usize * VOX_W + xi] = c;
                        }
                        r -= 1;
                    }
                    ybuf[xi] = top;
                }
                prev[xi + 1] = hh;
            }
            if x >= xe {
                break;
            }
            x += 1;
            uu += du;
            vv += dv;
        }
    });
    img
}

/// The plate's two shadow passes (0x50a356 .. 0x50a3aa, span routine 0x5f4a70 at whole rows):
/// the plate moved down 15 rows, then right 5 and down 10, each darkening the art under it by
/// b - ceil(50 b / 256) (alpha 0x634b90 = 50). `px` is the editor; (ox, oy) the target's place.
fn vox_shadow(px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32) {
    for (dx, dy) in [(0, 15), (5, 10)] {
        let mut q = VOX_QUAD;
        for v in q.iter_mut() {
            v.0 += dx << 16;
            v.1 += dy << 16;
        }
        vox_fill(&q, 0x10000, 1.0, |x0, x1, y, _, _, _, _| {
            let row = (y + 0x8000) >> 16;
            if row < 0 || row >= VOX_H as i32 {
                return;
            }
            let xe = ((x1 + 0xffff) >> 16).min(VOX_W as i32 - 1);
            for x in (x0 >> 16).max(0)..xe {
                let (sx, sy) = (ox + x, oy + row);
                if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                    let p = &mut px[sy as usize * w + sx as usize];
                    for c in 0..3 {
                        p[c] = (p[c] as i32 + ((-(50 * p[c] as i32)) >> 8)) as u8;
                    }
                }
            }
        });
    }
}

/// The 3D preview: the terrain alone, lit from the upper left, seen from the front and above.
fn preview3d(f: &HeightField, w: usize, h: usize) -> Image {
    use reborn_core::scene::{Camera, Object, Shape, TerrainShape, Xform};
    let mut sc = reborn_core::presets::classic();
    sc.objects.clear();
    sc.lights.clear();
    sc.sky.bryce = None;
    sc.sky.bryce_clouds = None;
    sc.sky.cloud_cover = 0.0;
    sc.sky.haze_density = 0.0;
    sc.sky.night = 0.0;
    sc.objects.push(Object {
        csg: None, name: "terrain".into(),
        shape: Shape::Terrain(TerrainShape::new(f.clone(), Vec3::splat(-0.5), Vec3::ONE)),
        material: reborn_core::material::Material::matte(Vec3::new(0.75, 0.7, 0.62)),
        xform: Xform::from_world(Mat3::from_diagonal(Vec3::new(10.0, 3.0, 10.0)), Vec3::new(0.0, 1.5, 0.0)),
        light_box: false, unrendered: false, wire: None,
    });
    sc.camera = Camera::look(Vec3::new(0.0, 9.0, 13.0), Vec3::new(0.0, 0.5, 0.0), 45.0);
    let rgb = sc.render(&RenderSettings { width: w, height: h, aa: 1, max_depth: 1 });
    Image { w, h, px: rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() }
}

/// The Filtering tab's nine height curves (input height → output height, both 0..1).
pub fn filter_curve(k: usize, v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    match k {
        1 => 1.0 - v,                                        // invert
        2 => v * v,                                          // valleys widen
        3 => v.sqrt(),                                       // peaks widen
        4 => v * v * (3.0 - 2.0 * v),                        // smooth step
        5 => (v * 5.0).floor() / 5.0 + (v * 5.0).fract().powi(4) / 5.0, // terraces
        6 => 1.0 - (2.0 * v - 1.0).abs(),                    // ridge (canyon floors rise)
        7 => (v - 0.5).max(0.0) * 2.0,                       // plateau: lowlands flatten
        8 => v.powi(4),                                      // spikes
        _ => v,                                              // identity
    }
}
