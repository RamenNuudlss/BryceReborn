//! The Terrain Editor (Objects ▸ Edit Object… on a terrain). Art and layout come from the user's
//! Data/terraineditor.dat at runtime; element rects in the elevation panel are relative to (14, 0).

use crate::matlab::LabResult;
use hoodoo_core::glam::{Mat3, Vec3};
use hoodoo_core::picture::Image;
use hoodoo_core::render::RenderSettings;
use hoodoo_core::terrain::HeightField;
use hoodoo_core::ui::{blit, UiFile};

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
}

fn opaque(i: &Image) -> Image {
    Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() }
}

impl TerrainEd {
    pub fn open(bryce: &std::path::Path, field: &HeightField) -> Option<TerrainEd> {
        let ui = UiFile::load(&bryce.join("Data").join("terraineditor.dat")).map_err(|e| eprintln!("hoodoo: {e}")).ok()?;
        let mut bg = Image { w: 640, h: 480, px: vec![[0, 0, 0, 255]; 640 * 480] };
        for (name, x, y) in [("terrain editor bk", 0, 0), ("elev background", PANEL.0, PANEL.1)] {
            if let Some(i) = ui.images.get(name) {
                blit(&mut bg.px, 640, 480, &opaque(i), x, y);
            }
        }
        let filter_bg = ui.images.get("filter background").map(|i| opaque(i));
        let elev_bg = ui.images.get("elev background").map(|i| opaque(i));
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
                let v = (f.get(gx, gz) * 255.0) as u8;
                px[y * n + x] = [v, v, v, 255];
            }
        }
        self.view2d = Image { w: n, h: n, px };
        if full {
            self.view3d = preview3d(&self.field, VIEW3D.2 as usize, VIEW3D.3 as usize);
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
            "filter smooth" => self.field.smooth(1),
            "resolution popup" => {
                // Bryce's grid sizes, cycling upwards.
                const SIZES: [usize; 7] = [16, 32, 64, 128, 256, 512, 1024];
                let next = SIZES.iter().copied().find(|&n| n > res).unwrap_or(SIZES[0]);
                self.field = self.field.resample(next);
            }
            "filter apply" => {
                for v in &mut self.field.h {
                    *v = filter_curve(self.filter, *v);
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
    }

    fn elem_at(&self, x: i32, y: i32) -> Option<String> {
        for e in &self.ui.elements {
            let panel = e.name.starts_with("elev ") || e.name.starts_with("filter ");
            let (dx, dy) = if panel { PANEL } else { (0, 0) };
            let skip = matches!(e.name.as_str(), "terrain editor" | "terrain editor bk" | "elev background" | "filter background" | "elevation panel" | "filtering panel" | "pictures panel" | "gradients panel" | "time controls" | "2d preview" | "3d preview" | "filter src image" | "filter dest image")
                || (e.name.starts_with("filter ") && self.tab != 1)
                || (e.name.starts_with("elev ") && self.tab != 0)
                || e.name.starts_with("pictures ")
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
            self.checkpoint();
            self.painting = true;
            self.lowering = lower;
            self.stroke(u, v);
            return LabResult::Redraw;
        }
        match self.elem_at(x, y) {
            Some(n) if n.starts_with("brush ") => {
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
        let f = if self.lowering { -self.flow } else { self.flow };
        self.field.brush(u, v, self.size, self.hard, f);
        self.refresh(false);
    }

    pub fn motion(&mut self, x: i32, y: i32) -> LabResult {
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
                _ => {}
            }
            self.drag = Some((n, x, y));
            return LabResult::Redraw;
        }
        LabResult::None
    }

    pub fn release(&mut self, _x: i32, _y: i32) -> LabResult {
        self.drag = None;
        if std::mem::take(&mut self.painting) {
            self.refresh(true);
            return LabResult::Redraw;
        }
        LabResult::None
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
    use hoodoo_core::scene::{Camera, Object, Shape, TerrainShape, Xform};
    let mut sc = hoodoo_core::presets::classic();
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
        material: hoodoo_core::material::Material::matte(Vec3::new(0.75, 0.7, 0.62)),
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
