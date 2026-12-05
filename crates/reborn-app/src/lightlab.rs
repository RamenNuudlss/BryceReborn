//! Light Lab (editlight.dat): intensity and softness knobs, light colour, a live preview,
//! falloff options and picture / texture gels. Art comes from the user's own install at runtime.

use crate::matlab::LabResult;
use reborn_core::glam::{Mat3, Vec3};
use reborn_core::picture::Image;
use reborn_core::scene::Light;
use reborn_core::ui::{blit, UiFile};

pub const FALLOFF: [&str; 3] = ["No Falloff", "Linear Falloff", "Squared Falloff"];

pub struct LightLab {
    ui: UiFile,
    background: Image,
    pub w: i32,
    pub h: i32,
    pub light: Light,
    /// Knob being dragged: 0 intensity, 1 softness; with the start x and value.
    drag: Option<(usize, i32, f32)>,
    pub preview: Option<Image>,
    /// Falloff popup open.
    pub options_open: bool,
    /// Which gel button is lit: 0 none, 1 picture, 2 texture.
    pub gel_kind: usize,
    /// Asks the app to open a chooser for a picture gel.
    pub want_picture: bool,
    /// Numeric colour dialog for the light colour.
    pub colordlg: Option<crate::colordlg::ColorDialog>,
    bryce: std::path::PathBuf,
}

fn opaque(i: &Image) -> Image {
    Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() }
}

/// A procedural texture gel (stripes of light, Bryce's "texture gel" look) as a picture.
pub fn texture_gel() -> Image {
    let n = 64;
    let noise = reborn_core::noise::Noise::new(17);
    let px = (0..n * n)
        .map(|k| {
            let (x, y) = ((k % n) as f32 / n as f32, (k / n) as f32 / n as f32);
            let v = (noise.fbm(Vec3::new(x * 6.0, y * 6.0, 0.5), 4, 2.0, 0.5) * 0.5 + 0.5).clamp(0.0, 1.0);
            let c = (v * 255.0) as u8;
            [c, (c as f32 * 0.9) as u8, (c as f32 * 0.6) as u8, 255]
        })
        .collect();
    Image { w: n, h: n, px }
}

impl LightLab {
    pub fn open(bryce: &std::path::Path, light: &Light) -> Option<LightLab> {
        let ui = UiFile::load(&bryce.join("Data").join("editlight.dat")).ok()?;
        // The dialog is as large as its elements: 239 x 175 (real Light Lab, duck scene: title
        // bar from (521, 425), last column 759, last row 599). REBORN_LL_OLDSIZE: the old 240 x 176.
        let (mut w, mut h) = ui.elements.iter().fold((0, 0), |(w, h), e| (w.max(e.rect.right), h.max(e.rect.bottom)));
        if std::env::var_os("REBORN_LL_OLDSIZE").is_some() || w <= 0 || h <= 0 {
            (w, h) = (240, 176);
        }
        let mut bg = Image { w: w as usize, h: h as usize, px: vec![[180, 180, 180, 255]; (w * h) as usize] };
        for n in ["edit light title", "edit light background", "bottom color strip"] {
            let Some(e) = ui.elements.iter().find(|e| e.name == n) else { continue };
            if let Some(i) = ui.images.get(n) {
                blit(&mut bg.px, bg.w, bg.h, &opaque(i), e.rect.left, e.rect.top);
            } else if let Some(c) = ui.colors.get(n) {
                // A colour element (the bottom strip, 113 grey in the real Light Lab).
                for y in e.rect.top.max(0)..e.rect.bottom.min(h) {
                    for x in e.rect.left.max(0)..e.rect.right.min(w) {
                        bg.px[(y * w + x) as usize] = [c[0], c[1], c[2], 255];
                    }
                }
            }
        }
        for (b, face) in [("ok", "ok normal"), ("cancel", "cancel normal")] {
            if let (Some(e), Some(i)) = (ui.elements.iter().find(|e| e.name == b), ui.images.get(face)) {
                blit(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top);
            }
        }
        let gel_kind = usize::from(light.gel.is_some());
        let mut lab = LightLab { ui, background: bg, w, h, light: light.clone(), drag: None, preview: None, options_open: false, gel_kind, want_picture: false, colordlg: None, bryce: bryce.to_path_buf() };
        lab.update_preview();
        Some(lab)
    }

    fn rect(&self, name: &str) -> (i32, i32, i32, i32) {
        self.ui.elements.iter().find(|e| e.name == name).map_or((0, 0, 0, 0), |e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    /// Preview: a floor under a black sky lit only by this light, as the real lab shows it (radial
    /// light, duck scene: rows 0-38 of the 102 x 77 preview black, the floor 50 grey at the horizon
    /// and a saturated pool centred near the bottom). Camera 1 up looking level (45 degrees), the
    /// light 1.15 up and 1.6 in front of it, ambient 0.79 on a 0.7 floor: fitted against that
    /// capture, mean difference 5.2 (the old ball view 29). The real pool is a softer ellipse than
    /// ours. REBORN_LL_BALL: the old ball-on-a-floor view.
    pub fn update_preview(&mut self) {
        use reborn_core::scene::{Camera, Object, Shape, Xform};
        let ball = std::env::var_os("REBORN_LL_BALL").is_some();
        // REBORN_LLP=<camera height>,<fov>,<light y>,<light z>,<ambient>,<albedo>,<intensity x>: fitting aid.
        let p: Vec<f32> = std::env::var("REBORN_LLP").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
        let g = |k: usize, d: f32| p.get(k).copied().unwrap_or(d);
        let mut sc = reborn_core::presets::classic();
        sc.objects = vec![Object { csg: None, name: "floor".into(), shape: Shape::Plane { y: 0.0 }, material: reborn_core::material::Material::matte(Vec3::splat(if ball { 0.7 } else { g(5, 0.7) })), xform: None, wire: None }];
        if ball {
            sc.objects.push(Object { csg: None, name: "ball".into(), shape: Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, material: reborn_core::material::Material::matte(Vec3::splat(0.8)), xform: Xform::from_world(Mat3::from_diagonal(Vec3::splat(2.0)), Vec3::new(0.0, 1.0, 0.0)), wire: None });
        }
        let mut l = self.light.clone();
        if !ball {
            l.intensity *= g(6, 1.0);
        }
        // The light above and in front of the ball; spots aim at it.
        l.position = if ball { Vec3::new(0.0, 4.0, 2.0) } else { Vec3::new(0.0, g(2, 1.15), g(3, 5.4)) };
        let aim = if ball { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(0.0, 0.0, l.position.z) };
        if l.cone.is_some() {
            let d = (aim - l.position).normalize();
            let right = d.cross(Vec3::Z).normalize_or_zero();
            let right = if right == Vec3::ZERO { Vec3::X } else { right };
            let fwd = right.cross(-d);
            let world = Mat3::from_cols(right, -d, fwd);
            l.cone = l.cone.map(|(_, sq)| (world.inverse(), sq));
        }
        if l.parallel.is_some() {
            l.parallel = Some((aim - l.position).normalize());
        }
        sc.lights = vec![l];
        sc.sky.sun_color = Vec3::ZERO;
        if ball {
            sc.sky.ambient = Vec3::splat(0.05);
            sc.camera = Camera::look(Vec3::new(0.0, 2.5, 7.0), Vec3::new(0.0, 1.0, 0.0), 45.0);
        } else {
            sc.sky.ambient = Vec3::splat(g(4, 0.79));
            sc.sky.zenith = Vec3::ZERO;
            sc.sky.horizon = Vec3::ZERO;
            sc.sky.cloud_cover = 0.0;
            sc.sky.haze_density = 0.0;
            sc.sky.fog_density = 0.0;
            let h = g(0, 1.0);
            sc.camera = Camera::look(Vec3::new(0.0, h, 7.0), Vec3::new(0.0, h, 0.0), g(1, 45.0));
        }
        let r = self.rect("light preview");
        let (pw, ph) = ((r.2 - r.0).max(8) as usize, (r.3 - r.1).max(8) as usize);
        let rgb = sc.render(&reborn_core::render::RenderSettings { width: pw, height: ph, aa: 1, max_depth: 2 });
        self.preview = Some(Image { w: pw, h: ph, px: rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() });
    }

    /// Knob state image: 21 positions over the knob's range.
    fn knob(&self, name: &str, v: f32) -> Option<&std::sync::Arc<Image>> {
        let k = (v.clamp(0.0, 1.0) * 20.0).round() as usize;
        self.ui.images.get(&format!("{name}{k}"))
    }

    fn intensity01(&self) -> f32 {
        // Bryce's intensity knob runs 0..100 (light intensity 0..10 here).
        (self.light.intensity / 10.0).clamp(0.0, 1.0)
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4])) {
        blit(px, w, h, &self.background, ox, oy);
        for (n, v) in [("light intensity", self.intensity01()), ("light softness", self.light.softness)] {
            let r = self.rect(n);
            if let Some(i) = self.knob(n, v) {
                blit(px, w, h, i, ox + r.0, oy + r.1);
            }
        }
        let fill = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), c: [u8; 4]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = c;
                }
            }
        };
        let c = self.light.color.clamp(Vec3::ZERO, Vec3::ONE) * 255.0;
        fill(px, self.rect("light color"), [c.x as u8, c.y as u8, c.z as u8, 255]);
        if let Some(p) = &self.preview {
            let r = self.rect("light preview");
            blit(px, w, h, p, ox + r.0, oy + r.1);
        }
        // The status line shows a knob's value while it is dragged; the real lab opens with it
        // empty. REBORN_LL_STATUS: always show the intensity, as before.
        let r = self.rect("status text");
        let s = match self.drag {
            Some((1, _, _)) => Some(format!("Soft {:.0}", self.light.softness * 100.0)),
            Some(_) => Some(format!("Int {:.0}", self.light.intensity * 10.0)),
            None => std::env::var_os("REBORN_LL_STATUS").map(|_| format!("Int {:.0}", self.light.intensity * 10.0)),
        };
        if let Some(s) = s {
            text(px, ox + r.0, oy + r.1 + 2, &s, [30, 30, 30, 255]);
        }
        for (k, (n, on, off)) in [("picttextures", "pict gels selected", "pict gels normal"), ("texture gels", "texture gels selected", "texture gels normal")].iter().enumerate() {
            let r = self.rect(n);
            if let Some(i) = self.ui.images.get(if self.gel_kind == k + 1 { *on } else { *off }) {
                blit(px, w, h, i, ox + r.0, oy + r.1);
            }
        }
        let r = self.rect("light options");
        if let Some(i) = self.ui.images.get(if self.options_open { "light options selected" } else { "light options normal" }) {
            blit(px, w, h, i, ox + r.0, oy + r.1);
        }
        if let Some(d) = &self.colordlg {
            let (dx, dy) = ((self.w - d.w) / 2, (self.h - d.h) / 2);
            d.draw(px, w, h, ox + dx, oy + dy, text);
        }
        if self.options_open {
            let (x0, y0) = (r.0 - 100, r.3);
            fill(px, (x0, y0, x0 + 120, y0 + 3 * 12 + 4), [236, 233, 226, 255]);
            for (k, n) in FALLOFF.iter().enumerate() {
                let mark = if self.light.falloff as usize == k { "* " } else { "  " };
                text(px, ox + x0 + 3, oy + y0 + 3 + k as i32 * 12, &format!("{mark}{n}"), [0, 0, 0, 255]);
            }
        }
    }

    fn dlg_xy(&self) -> (i32, i32) {
        self.colordlg.as_ref().map_or((0, 0), |d| ((self.w - d.w) / 2, (self.h - d.h) / 2))
    }

    fn dlg(&mut self, r: crate::colordlg::ColorResult) -> LabResult {
        use crate::colordlg::ColorResult;
        match r {
            ColorResult::None => LabResult::None,
            ColorResult::Redraw => LabResult::Redraw,
            ColorResult::Ok(c) => {
                self.colordlg = None;
                self.light.color = c;
                self.update_preview();
                LabResult::Redraw
            }
            ColorResult::Cancel => {
                self.colordlg = None;
                LabResult::Redraw
            }
        }
    }

    pub fn key(&mut self, s: &str, enter: bool, backspace: bool) -> LabResult {
        let Some(d) = &mut self.colordlg else { return LabResult::None };
        let r = d.key(s, enter, backspace);
        self.dlg(r)
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        if self.colordlg.is_some() {
            let (dx, dy) = self.dlg_xy();
            let r = self.colordlg.as_mut().unwrap().press(x - dx, y - dy);
            return self.dlg(r);
        }
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
        if self.options_open {
            let r = self.rect("light options");
            let (x0, y0) = (r.0 - 100, r.3);
            self.options_open = false;
            if x >= x0 && x < x0 + 120 && y >= y0 + 3 {
                let k = ((y - y0 - 3) / 12) as usize;
                if k < 3 {
                    self.light.falloff = k as u8;
                    self.update_preview();
                }
            }
            return LabResult::Redraw;
        }
        if inside(self.rect("ok")) {
            return LabResult::Ok;
        }
        if inside(self.rect("cancel")) {
            return LabResult::Cancel;
        }
        if inside(self.rect("light intensity")) {
            self.drag = Some((0, x, self.intensity01()));
            return LabResult::Redraw;
        }
        if inside(self.rect("light softness")) {
            self.drag = Some((1, x, self.light.softness));
            return LabResult::Redraw;
        }
        if inside(self.rect("light options")) {
            self.options_open = true;
            return LabResult::Redraw;
        }
        if inside(self.rect("light color")) {
            self.colordlg = crate::colordlg::ColorDialog::open(&self.bryce, self.light.color);
            return LabResult::Redraw;
        }
        if inside(self.rect("picttextures")) {
            // Picture gel: toggles off, or asks for an image.
            if self.gel_kind == 1 {
                self.set_gel(0, None);
            } else {
                self.want_picture = true;
            }
            return LabResult::Redraw;
        }
        if inside(self.rect("texture gels")) {
            if self.gel_kind == 2 {
                self.set_gel(0, None);
            } else {
                self.set_gel(2, Some(texture_gel()));
            }
            return LabResult::Redraw;
        }
        LabResult::None
    }

    pub fn set_gel(&mut self, kind: usize, img: Option<Image>) {
        self.gel_kind = kind;
        self.light.gel = img.map(std::sync::Arc::new);
        self.update_preview();
    }

    pub fn set_intensity01(&mut self, v: f32) {
        self.light.intensity = v.clamp(0.0, 1.0) * 10.0;
        self.update_preview();
    }

    pub fn set_softness(&mut self, v: f32) {
        self.light.softness = v.clamp(0.0, 1.0);
        self.update_preview();
    }

    pub fn motion(&mut self, x: i32) -> LabResult {
        if self.colordlg.is_some() {
            let (dx, _) = self.dlg_xy();
            let r = self.colordlg.as_mut().unwrap().motion(x - dx);
            return self.dlg(r);
        }
        let Some((k, x0, v0)) = self.drag else { return LabResult::None };
        let v = (v0 + (x - x0) as f32 / 100.0).clamp(0.0, 1.0);
        if k == 0 {
            self.light.intensity = v * 10.0;
        } else {
            self.light.softness = v;
        }
        LabResult::Redraw
    }

    pub fn release(&mut self) -> LabResult {
        if let Some(d) = &mut self.colordlg {
            d.release();
        }
        if self.drag.take().is_some() {
            self.update_preview();
            return LabResult::Redraw;
        }
        LabResult::None
    }
}
