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

fn opaque(i: &Image) -> Image {
    Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() }
}

impl TerrainEd {
    pub fn open(bryce: &std::path::Path, field: &HeightField) -> Option<TerrainEd> {
        let ui = UiFile::load(&bryce.join("Data").join("terraineditor.dat")).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        let mut bg = Image { w: 640, h: 480, px: vec![[0, 0, 0, 255]; 640 * 480] };
        for (name, x, y) in [("terrain editor bk", 0, 0), ("elev background", PANEL.0, PANEL.1)] {
            if let Some(i) = ui.images.get(name) {
                blit(&mut bg.px, 640, 480, &opaque(i), x, y);
            }
        }
        let filter_bg = ui.images.get("filter background").map(|i| opaque(i));
        let elev_bg = ui.images.get("elev background").map(|i| opaque(i));
        let pict_bg = ui.images.get("pictures background").map(|i| opaque(i));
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
            size: 0.08,
            hard: 0.3,
            flow: 0.02,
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
        };
        t.refresh(true);
        Some(t)
    }

    /// Redraw the 2D view (always) and the 3D preview (when `full`).
    fn refresh(&mut self, full: bool) {
        let n = VIEW2D.2 as usize;
        let f = &self.field;
        let mut px = vec![[0u8, 0, 0, 255]; n * n];
        for y in 0..n {
            for x in 0..n {
                let (gx, gz) = (x * (f.res - 1) / (n - 1), y * (f.res - 1) / (n - 1));
                let h = f.get(gx, gz);
                let v = (h * 255.0) as u8;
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
                        let (px_, py_) = (((x * nn) as usize).min(n - 1), ((y * nn) as usize).min(n - 1));
                        self.view2d.px[py_ * n + px_] = [255, 60, 40, 255];
                    }
                }
            }
        }
        if full {
            self.view3d = preview3d(&self.field, VIEW3D.2 as usize, VIEW3D.3 as usize);
            if self.banded {
                // Height bands every tenth of the range.
                let img = &mut self.view3d;
                for p in img.px.iter_mut() {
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

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4])) {
        blit(px, w, h, &self.background, ox, oy);
        // Left panel: elevation or filtering.
        if self.tab == 1 {
            if let Some(b) = &self.filter_bg {
                blit(px, w, h, b, ox + PANEL.0, oy + PANEL.1);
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
                blit(px, w, h, b, ox + PANEL.0, oy + PANEL.1);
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
            blit(px, w, h, b, ox + PANEL.0, oy + PANEL.1);
        }
        blit(px, w, h, &self.view2d, ox + VIEW2D.0, oy + VIEW2D.1);
        blit(px, w, h, &self.view3d, ox + VIEW3D.0, oy + VIEW3D.1);
        // Brush controls show their value through their state images.
        for (name, v) in [("brush size", self.size / 0.25), ("brush hard", self.hard), ("brush flow", self.flow / 0.1)] {
            if let Some(e) = self.ui.elements.iter().find(|e| e.name == name) {
                let st = ((v.clamp(0.0, 1.0)) * (e.states.len().max(1) - 1) as f32).round() as usize;
                if let Some(img) = self.ui.element_image(e, st) {
                    blit(px, w, h, img, ox + e.rect.left, oy + e.rect.top);
                }
            }
        }
        text(px, ox + 340, oy + 300, &format!("{0}x{0}", self.field.res), [220, 220, 220, 255]);
        // Brush behaviour: the element's own state art (elevation / paint / unpaint).
        if let Some(e) = self.ui.elements.iter().find(|e| e.name == "brush behavior text") {
            if let Some(img) = e.states.get(self.brush_mode.min(2)).and_then(|n| self.ui.images.get(n)) {
                blit(px, w, h, img, ox + e.rect.left, oy + e.rect.top);
            }
        }
        if let Some(e) = self.ui.elements.iter().find(|e| e.name == "level control") {
            let y = e.rect.bottom - (self.level * e.rect.height() as f32) as i32;
            for xx in e.rect.left..e.rect.right {
                let (dx, dy) = (ox + xx, oy + y);
                if dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h {
                    px[dy as usize * w + dx as usize] = [60, 140, 250, 255];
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
        (x >= vx && y >= vy && x < vx + n && y < vy + n).then(|| ((x - vx) as f32 / n as f32, (y - vy) as f32 / n as f32))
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
                "level control" => self.level = (self.level - (y - ly) as f32 / 68.0).clamp(0.0, 1.0),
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

    pub fn set_source(&mut self, k: usize, f: HeightField) {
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
                let (x, y) = (i % n, i / n);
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
