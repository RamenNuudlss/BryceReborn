//! Edit Lights (editlight.dat; the original's 0x48db00 to 0x490100, real/na1 to na7): two knobs,
//! the light's colour, its options and gels, and a preview of it on the labs' own small stage.
//! What it changes is written into the light's record (`reborn_core::lightsave`) and read back from
//! there. Art comes from the user's own install at runtime.

use crate::matlab::{stage_wire, LabResult, MatLab};
use reborn_core::br3write::Writer;
use reborn_core::glam::{Mat3, Vec3};
use reborn_core::lightsave::{self, Look, Set};
use reborn_core::matrec::{MatRec, Tex, DIFFUSE, SEL_ONE, V_TRANSPARENCY};
use reborn_core::picture::Image;
use reborn_core::scene::{Light, LightKind, Object, Scene};
use reborn_core::ui::{blit, UiFile};

/// Its options (menu 0x4c4) and their codes.
const OPTIONS: [&str; 13] = ["Render in Scene", "Render Against Neutral", "-", "Surface Visible Light", "Volume Visible Light", "Infinite Light", "Disable Cast Shadows", "-", "Remove Gel", "-", "Linear Falloff", "Squared Falloff", "No Falloff"];

/// Text on the paper: (buffer, rectangle, text, font, size, colour, flags).
type Text<'a> = &'a dyn Fn(&mut [[u8; 4]], [i32; 4], &str, &str, f32, u32, u32) -> bool;

/// What the program has to do for the dialog.
pub enum Ask {
    Menu { items: Vec<String>, ticks: Vec<usize>, x: i32, y: i32 },
    /// Pict Gels: the picture editor.
    Picture,
    /// Texture Gels: the Materials library.
    Materials,
}

/// What was done about its gel.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Gel {
    Keep,
    Remove,
    /// The whole material is another one.
    Whole,
}

/// The file `bytes` with `set` in the light at `block`. A material with no place in a file yet (a
/// picture from the disk) is left out, with a word about it.
pub fn written(bytes: &[u8], block: u32, set: &Set, first: &Set, mats: Option<(&MatRec, &MatRec)>, time: f64, key: bool) -> Option<Vec<u8>> {
    let go = |m| {
        let mut w = Writer::new(bytes.to_vec())?;
        lightsave::write(&mut w, block, set, first, m, time, key)?;
        Some(w.serialize())
    };
    go(mats).or_else(|| mats.and_then(|_| go(None)))
}

enum Hold {
    /// Knob 0 or 1, and where its last step was taken.
    Knob(usize, i32),
    /// The colour swatch, its strip open; the pointer.
    Colour(i32, i32),
    /// The preview.
    View(i32, i32),
}

pub struct LightLab {
    ui: UiFile,
    /// "color picker image", the strip under a held swatch.
    strip: Option<Image>,
    background: Image,
    pub w: i32,
    pub h: i32,
    pub light: Light,
    /// What shows of the light in the air, and the light's frame there (matrix, centre).
    body: Option<Object>,
    frame: (Mat3, Vec3),
    /// A file with the light in it, and its record's block.
    file: Option<(Vec<u8>, u32)>,
    pub set: Set,
    pub first: Set,
    /// The light's material, and as it was.
    pub mat: Option<MatRec>,
    pub mat0: Option<MatRec>,
    pub gel: Gel,
    /// Something was changed: OK has something to write.
    pub touched: bool,
    /// Every look it was given, one after the other: what an earlier one put into the material stays
    /// there when it is switched off again (real/na3's saved light: flags 0x12404, word 0x1900).
    pub looks: Vec<Look>,
    hold: Option<Hold>,
    /// The number of a held knob, in the status line.
    note: Option<i32>,
    seen: std::cell::Cell<Option<[u8; 3]>>,
    /// Yaw, pitch, distance and slide of the neutral view, as in the Materials Lab.
    view: (f64, f64, f64, (f32, f32)),
    /// Render in Scene, and the scene with the light's number there.
    in_scene: bool,
    scene: Option<(Scene, usize)>,
    pub preview: Option<Image>,
    /// The picture editor was opened from here.
    pub want_picture: bool,
    pub request: Option<Ask>,
    /// Numeric colour dialog for the light colour.
    pub colordlg: Option<crate::colordlg::ColorDialog>,
    /// OK or Cancel, while the button is held.
    held: Option<crate::form::Held>,
    bryce: std::path::PathBuf,
}

thread_local! {
    /// The dialog's object stays between uses, with its softness.
    static LAST_SOFT: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

const VIEW: (f64, f64, f64, (f32, f32)) = (-std::f64::consts::FRAC_PI_4, 0.0, -4.596, (0.0, 0.0));

fn inside(r: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    x >= r.0 && x < r.2 && y >= r.1 && y < r.3
}

/// The dialog's fields for a light that no file has.
fn set_of(l: &Light) -> Set {
    Set {
        look: Look::None,
        no_shadow: l.no_shadow,
        infinite: false,
        falloff: match l.falloff { 0 => 0, 2 | 4 => 2, _ => 1 },
        intensity: (l.intensity * 5.0 + 1e-4) as i32,
        softness: (if matches!(l.kind, LightKind::Spot) { l.softness } else { l.edge[0] } * 20.0 + 1e-4) as i32,
        colour: (l.color.clamp(Vec3::ZERO, Vec3::ONE) * 255.0 + 1e-3).to_array().map(|v| v as u8),
    }
}

impl LightLab {
    /// `file`: a file with the light in it, its record's block there and the time to read it at.
    pub fn open(bryce: &std::path::Path, light: &Light, body: Option<Object>, file: Option<(Vec<u8>, u32)>, scene: Option<(Scene, usize)>) -> Option<LightLab> {
        let ui = UiFile::load(&bryce.join("Data").join("editlight.dat")).ok()?;
        // The dialog is as large as its elements: 239 x 175 (real Light Lab, duck scene: title
        // bar from (521, 425), last column 759, last row 599). REBORN_LL_OLDSIZE: the old 240 x 176.
        let (mut w, mut h) = ui.elements.iter().fold((0, 0), |(w, h), e| (w.max(e.rect.right), h.max(e.rect.bottom)));
        if reborn_core::envflag::flag("REBORN_LL_OLDSIZE") || w <= 0 || h <= 0 {
            (w, h) = (240, 176);
        }
        let mut bg = Image { w: w as usize, h: h as usize, px: vec![[180, 180, 180, 255]; (w * h) as usize] };
        for n in ["edit light title", "edit light background", "bottom color strip"] {
            let Some(e) = ui.elements.iter().find(|e| e.name == n) else { continue };
            if let Some(i) = ui.images.get(n) {
                reborn_core::ui::copy_art(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top);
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
        let strip = UiFile::load(&bryce.join("Data").join("colorpicker.dat")).ok().and_then(|u| u.images.get("color picker image").map(|i| (**i).clone()));
        let mat = file.as_ref().and_then(|f| lightsave::alone(f.0.clone(), f.1, None)).and_then(|a| a.2);
        let set = file.as_ref().and_then(|f| lightsave::read(&Writer::new(f.0.clone())?, f.1, mat.as_ref())).unwrap_or_else(|| set_of(light));
        // A radial light leaves the softness of the last one there (0x48e1e9; real/na1 s33).
        // REBORN_LL_SOFT0: none.
        let mut set = set;
        if light.kind == LightKind::Radial && !reborn_core::envflag::flag("REBORN_LL_SOFT0") {
            set.softness = LAST_SOFT.get();
        }
        LAST_SOFT.set(set.softness);
        let mut lab = LightLab {
            ui, strip, background: bg, w, h, light: light.clone(), body, frame: reborn_core::wire::light_record(light), file, first: set, set, mat0: mat.clone(), mat, gel: Gel::Keep, touched: false, looks: Vec::new(), hold: None, note: None,
            seen: Default::default(), view: VIEW, in_scene: false, scene, preview: None, want_picture: false, request: None, colordlg: None, held: None, bryce: bryce.to_path_buf(),
        };
        lab.update_preview();
        Some(lab)
    }

    fn rect(&self, name: &str) -> (i32, i32, i32, i32) {
        self.ui.elements.iter().find(|e| e.name == name).map_or((0, 0, 0, 0), |e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    /// Whether the material is not as it was.
    pub fn dressed(&self) -> bool {
        self.gel != Gel::Keep || self.looks.iter().any(|l| *l != Look::None)
    }

    /// Something was changed (0x48e690): the light as its record now gives it.
    fn changed(&mut self) {
        self.touched = true;
        // The preview waits for the button (real/na1 s7: that of 25 under the number 35).
        // REBORN_LL_LIVEPREVIEW: every step shows, as before.
        let wait = matches!(self.hold, Some(Hold::Knob(..))) && !reborn_core::envflag::flag("REBORN_LL_LIVEPREVIEW");
        if wait {
            return;
        }
        if let Some(m) = &mut self.mat {
            lightsave::dress(m, self.set.look);
        }
        if self.looks.last() != Some(&self.set.look) {
            self.looks.push(self.set.look);
        }
        let mats = self.mat0.as_ref().zip(self.mat.as_ref()).filter(|_| self.dressed());
        let new = self.file.as_ref().and_then(|(bytes, block)| lightsave::alone(written(bytes, *block, &self.set, &self.first, mats, 0.0, false)?, *block, None));
        match new {
            Some((l, body, _)) => {
                let gel = self.light.gel.clone();
                self.frame = reborn_core::wire::light_record(&l);
                (self.light, self.body) = (l, body);
                self.light.gel = gel;
            }
            None => {
                // A light no file has: its own fields.
                let s = &self.set;
                let l = &mut self.light;
                l.color = Vec3::from(s.colour.map(|c| c as f32 / 255.0));
                (l.intensity, l.no_shadow, l.falloff) = (s.intensity as f32 * 0.2, s.no_shadow, [0, 3, 4][s.falloff.min(2) as usize]);
                let v = s.softness as f32 * 0.05;
                (l.softness, l.edge) = (v, [v; 2]);
            }
        }
        self.update_preview();
    }

    /// The preview (0x48deb0). REBORN_LL_BALL, REBORN_LL_FITTED, REBORN_LLP: the ones made by eye before.
    pub fn update_preview(&mut self) {
        if ["REBORN_LL_BALL", "REBORN_LL_FITTED", "REBORN_LLP"].iter().any(|n| std::env::var_os(n).is_some()) {
            return self.fitted_preview();
        }
        let r = self.rect("light preview");
        let (w, h) = ((r.2 - r.0).max(8) as usize, (r.3 - r.1).max(8) as usize);
        let mut sc = if self.in_scene { self.in_scene() } else { self.stage() };
        // Never smoothed: the renderer's byte for it is put to 0 (0x48db01) and stays so (real/nb5
        // s4, the same after 50 seconds: nb1). The scene is shown one ray to a pixel, through its
        // middle (na3 s23 to the pixel). REBORN_LL_SCENEAA: smoothed, as before.
        let plain = !reborn_core::envflag::flag("REBORN_LL_SCENEAA");
        if plain {
            (sc.sample_corner, sc.jitter_grid) = (false, false);
        }
        self.preview = Some(if matches!(self.hold, Some(Hold::View(..))) && !self.in_scene {
            stage_wire(&sc, w, h, true, &[])
        } else {
            let rs = reborn_core::render::RenderSettings { width: w, height: h, aa: 1, max_depth: 4 };
            let rgb = if plain { sc.adaptive_plain(&rs) } else { sc.adaptive_render(&rs) };
            Image { w, h, px: rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() }
        });
    }

    /// "Render in Scene" (0x48f750): the document's own camera, sky and things, the light as it is here.
    fn in_scene(&self) -> Scene {
        let Some((sc, k)) = &self.scene else { return self.stage() };
        let mut sc = sc.clone();
        if let Some(l) = sc.lights.get_mut(*k) {
            let was = l.clone();
            *l = self.light.clone();
            (l.position, l.cone, l.parallel, l.apex, l.mat_frame, l.moved) = (was.position, was.cone, was.parallel, was.apex, was.mat_frame, was.moved);
            l.place_mat();
            let (m, c) = self.frame;
            let (m2, c2) = reborn_core::wire::light_record(&was);
            let glow = sc.light_slots.iter().find(|s| s.0 == *k && sc.light_volumes.contains(&s.1)).map(|s| s.1);
            match (glow, self.body.clone()) {
                (Some(v), Some(o)) => sc.objects[v].material = o.material,
                (Some(v), None) => sc.objects[v].unrendered = true,
                (None, Some(mut o)) => {
                    let to = m2 * m.inverse();
                    o.csg = None;
                    o.xform = o.xform.and_then(|x| reborn_core::scene::Xform::from_world(to * x.to_local.inverse(), c2 + to * (x.origin - c)));
                    sc.light_volumes.push(sc.objects.len());
                    sc.light_slots.push((*k, sc.objects.len()));
                    sc.push_object(o);
                }
                (None, None) => {}
            }
        }
        sc
    }

    /// The labs' stage (0x4fee20 to 0x5010c0): a floor and a camera (0x4ffd20: 1.25 up, 4.596 away on
    /// the diagonal, 60 degrees), the sun put out, the sky off to black (0x4fecd1) and a copy of the
    /// light, unturned, 2 across (0x5011d0) and 2 above the middle. A light seen in the air shows
    /// there (real/lh6 s2, og1's Radial Light 2).
    fn stage(&self) -> Scene {
        self.stage_of(&self.light, self.body.as_ref(), self.frame)
    }

    fn stage_of(&self, light: &Light, body: Option<&Object>, frame: (Mat3, Vec3)) -> Scene {
        use reborn_core::scene::{Camera, Shape, Xform};
        let mut sc = reborn_core::presets::classic();
        sc.objects = vec![Object { csg: None, name: "floor".into(), shape: Shape::Plane { y: 0.0 }, material: MatLab::lab_floor(), xform: Xform::from_world(Mat3::IDENTITY, Vec3::ZERO), light_box: false, unrendered: false, wire: None }];
        // A round light's record is half its size, a square one's all of it.
        let square = matches!(light.kind, LightKind::SquareSpot | LightKind::Parallel);
        let (at, big) = (Vec3::new(0.0, 2.0, 0.0), if square { Mat3::from_diagonal(Vec3::splat(2.0)) } else { Mat3::IDENTITY });
        let (m, c) = frame;
        let to = big * m.inverse();
        let mut l = light.clone();
        l.apex = l.apex.map(|a| at + to * (a - c));
        l.position = at;
        l.cone = l.cone.map(|(_, square)| (big.inverse(), square));
        l.parallel = l.parallel.map(|_| Vec3::NEG_Y);
        l.mat_frame = (big, at);
        if !reborn_core::envflag::flag("REBORN_LL_GELINSCENE") {
            l.place_mat();
        }
        (l.moved, l.off) = (None, false);
        sc.lights = vec![l];
        if let Some(mut o) = body.cloned() {
            o.csg = None;
            o.xform = o.xform.and_then(|x| Xform::from_world(to * x.to_local.inverse(), at + to * (x.origin - c)));
            sc.light_volumes.push(sc.objects.len());
            sc.light_slots.push((0, sc.objects.len()));
            sc.push_object(o);
        }
        MatLab::lab_sky(&mut sc.sky);
        sc.sky.bryce = None;
        // Out of the light loop too: a black sun there would blacken the glow.
        (sc.sky.sun_color, sc.sky.sun_in_loop) = (Vec3::ZERO, false);
        sc.sky.sun_dir = Vec3::new(1.0, 1.0, 0.0).normalize();
        (sc.sky.zenith, sc.sky.horizon) = (Vec3::ZERO, Vec3::ZERO);
        (sc.sky.haze_density, sc.sky.fog_density, sc.sky.cloud_cover) = (0.0, 0.0, 0.0);
        let (yaw, pitch, far, pan) = self.view;
        let turn = Mat3::from_rotation_y(yaw as f32) * Mat3::from_rotation_x(pitch as f32);
        let eye = turn * Vec3::new(0.0, 1.25, far as f32);
        sc.camera = Camera::look(eye, eye + turn * Vec3::Z * 4.596, 60.0);
        if pitch != 0.0 {
            sc.camera.up = Some(turn * Vec3::Y);
        }
        sc.camera.pan = pan;
        sc.camera.fov_horizontal = true;
        sc.sample_corner = true;
        sc.jitter_grid = false;
        sc
    }

    /// The Materials library's preview when Texture Gels opens it (0x4c2610 with the light the labs
    /// have in hand, 0x5010c0): its sun, sky and floor, and the light over it (real/na4 s15).
    /// `pick`: the material chosen there, which the light then wears (real/nb4 s7, nb5 s7).
    pub fn in_library(&self, pick: Option<&MatRec>) -> Image {
        let worn = pick.zip(self.mat0.as_ref()).and_then(|(m, own)| {
            let (bytes, block) = self.file.as_ref()?;
            lightsave::alone(written(bytes, *block, &self.set, &self.first, Some((own, m)), 0.0, false)?, *block, None)
        });
        let mut sc = match &worn {
            Some((l, body, _)) => self.stage_of(l, body.as_ref(), reborn_core::wire::light_record(l)),
            None => self.stage(),
        };
        let lib = crate::objlib::preview_scene(crate::objlib::Kind::Materials);
        (sc.sky, sc.camera) = (lib.sky, lib.camera);
        (sc.sample_corner, sc.jitter_grid) = (lib.sample_corner, lib.jitter_grid);
        // It wears the library's own material there, the default grey, and a light has the colour of
        // what it wears (0x53a0f3): half as bright.
        if worn.is_none() {
            sc.lights[0].color *= 127.0 / 255.0;
            sc.lights[0].mat = None;
        }
        crate::objlib::render96(&sc)
    }

    fn fitted_preview(&mut self) {
        use reborn_core::scene::{Camera, Object, Shape, Xform};
        let ball = reborn_core::envflag::flag("REBORN_LL_BALL");
        // REBORN_LLP=<camera height>,<fov>,<light y>,<light z>,<ambient>,<albedo>,<intensity x>: fitting aid.
        let p: Vec<f32> = std::env::var("REBORN_LLP").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
        let g = |k: usize, d: f32| p.get(k).copied().unwrap_or(d);
        let mut sc = reborn_core::presets::classic();
        sc.objects = vec![Object { csg: None, name: "floor".into(), shape: Shape::Plane { y: 0.0 }, material: reborn_core::material::Material::matte(Vec3::splat(if ball { 0.7 } else { g(5, 0.7) })), xform: None, light_box: false, unrendered: false, wire: None }];
        if ball {
            sc.objects.push(Object { csg: None, name: "ball".into(), shape: Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, material: reborn_core::material::Material::matte(Vec3::splat(0.8)), xform: Xform::from_world(Mat3::from_diagonal(Vec3::splat(2.0)), Vec3::new(0.0, 1.0, 0.0)), light_box: false, unrendered: false, wire: None });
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

    /// Which of a knob's pictures shows number `v`: 0 for 0, else one more than its share of the
    /// steps, cut off (0x48e258; 25 in singles, 25 x 20 x 0.01, is a hair under 5).
    fn knob(&self, name: &str, v: i32) -> Option<&std::sync::Arc<Image>> {
        let n = 21;
        let k = if v == 0 { 0 } else { ((v as f32 * (n - 1) as f32) as f64 * 0.01f32 as f64 + 1.0) as i32 }.clamp(0, n - 1);
        self.ui.images.get(&format!("{name}{k}"))
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ftext: Text) {
        reborn_core::ui::copy_art(px, w, h, &self.background, ox, oy);
        for (n, v) in [("light intensity", self.set.intensity), ("light softness", self.set.softness)] {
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
        let [cr, cg, cb] = self.set.colour;
        let swatch = self.rect("light color");
        fill(px, swatch, [cr, cg, cb, 255]);
        if let Some(p) = &self.preview {
            let r = self.rect("light preview");
            blit(px, w, h, p, ox + r.0, oy + r.1);
        }
        // The number of the knob in hand, in the middle of its place (0x48f950).
        if let Some(n) = self.note {
            let r = self.rect("status text");
            // The other way too (real/na1 s7).
            let r = (r.0, r.1 + 3, r.2, r.3 + 3);
            let (font, size, argb) = self.ui.styles.get("status text").map_or(("helvetica", 18.0, 0xff979797), |s| (s.font.as_str(), s.size, s.argb));
            ftext(px, [ox + r.0, oy + r.1, ox + r.2, oy + r.3], &n.to_string(), font, size, argb, 0x80 | 0x10);
        }
        for n in ["pict gels", "texture gels"] {
            let r = self.rect(if n == "pict gels" { "picttextures" } else { n });
            if let Some(i) = self.ui.images.get(&format!("{n} normal")) {
                blit(px, w, h, i, ox + r.0, oy + r.1);
            }
        }
        if let Some(b) = self.held.as_ref().filter(|b| b.on) {
            let r = self.rect(&b.name);
            if let Some(i) = crate::form::lit(&self.ui, if b.name == "picttextures" { "pict gels" } else { &b.name }) {
                blit(px, w, h, i, ox + r.0, oy + r.1);
            }
        }
        let r = self.rect("light options");
        // It stays as it is while its menu is up (real/na2 s5).
        if let Some(i) = self.ui.images.get("light options normal") {
            blit(px, w, h, i, ox + r.0, oy + r.1);
        }
        if let (Some(Hold::Colour(x, y)), Some(img)) = (&self.hold, &self.strip) {
            let (sx, sy) = ((ox + swatch.0).min(w as i32 - img.w as i32), oy + swatch.3 + 2);
            reborn_core::ui::copy_art(px, w, h, img, sx, sy);
            let (px0, py0) = (ox + x, oy + y);
            let c = if inside(swatch, *x, *y) || px0 < 0 || py0 < 0 || px0 >= w as i32 || py0 >= h as i32 {
                self.set.colour
            } else {
                let p = px[py0 as usize * w + px0 as usize];
                [p[0], p[1], p[2]]
            };
            self.seen.set(Some(c));
            // The old colour stays in the left half (real/na4 s7).
            fill(px, (swatch.0 + (swatch.2 - swatch.0) / 2, swatch.1, swatch.2, swatch.3), [c[0], c[1], c[2], 255]);
        }
        if let Some(d) = &self.colordlg {
            let (x, y) = self.dlg_xy();
            crate::drop_shadow(&self.bryce, px, w, h, (ox + x, oy + y, d.w, d.h));
            d.draw(px, w, h, ox + x, oy + y, text);
        }
    }

    fn dlg_xy(&self) -> (i32, i32) {
        self.colordlg.as_ref().map_or((0, 0), |d| ((self.w - d.w + 1) / 2, (self.h - d.h + 1) / 2))
    }

    fn dlg(&mut self, r: crate::colordlg::ColorResult) -> LabResult {
        use crate::colordlg::ColorResult;
        match r {
            ColorResult::None => return LabResult::None,
            ColorResult::Redraw => {}
            ColorResult::Ok(c) => {
                self.colordlg = None;
                self.set_colour(c);
            }
            ColorResult::Cancel => self.colordlg = None,
        }
        LabResult::Redraw
    }

    pub fn key(&mut self, key: crate::numbox::DlgKey) -> LabResult {
        let Some(d) = &mut self.colordlg else { return LabResult::None };
        let r = d.key(key);
        self.dlg(r)
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        if self.colordlg.is_some() {
            let (dx, dy) = self.dlg_xy();
            let r = self.colordlg.as_mut().unwrap().press(x - dx, y - dy);
            return self.dlg(r);
        }
        let on = |n: &str| inside(self.rect(n), x, y);
        for n in ["ok", "cancel"] {
            if on(n) {
                if !reborn_core::envflag::flag("REBORN_OK_ONPRESS") {
                    self.held = Some(crate::form::Held { name: n.into(), on: true });
                    return LabResult::Redraw;
                }
                return if n == "ok" { LabResult::Ok } else { LabResult::Cancel };
            }
        }
        for (k, n) in ["light intensity", "light softness"].into_iter().enumerate() {
            if on(n) {
                self.hold = Some(Hold::Knob(k, x));
                self.note = Some(if k == 0 { self.set.intensity } else { self.set.softness });
                return LabResult::Redraw;
            }
        }
        if on("light options") {
            let s = &self.set;
            let ticks = [
                Some(!self.in_scene as usize),
                match s.look { Look::Surface => Some(3), Look::Volume => Some(4), Look::None => None },
                s.infinite.then_some(5),
                s.no_shadow.then_some(6),
                Some([12, 10, 11][s.falloff.min(2) as usize]),
            ];
            self.request = Some(Ask::Menu { items: OPTIONS.map(String::from).to_vec(), ticks: ticks.into_iter().flatten().collect(), x, y });
            return LabResult::Redraw;
        }
        if on("light color") {
            if crate::numbox::MODS.get().alt {
                let c = Vec3::from(self.set.colour.map(|c| c as f32 / 255.0));
                self.colordlg = crate::colordlg::ColorDialog::open(&self.bryce, c);
                if let Some(d) = &mut self.colordlg {
                    d.select_first();
                }
            } else {
                self.hold = Some(Hold::Colour(x, y));
            }
            return LabResult::Redraw;
        }
        if on("light preview") && !self.in_scene {
            if crate::numbox::MODS.get().alt {
                self.view = VIEW;
            } else {
                self.hold = Some(Hold::View(x, y));
            }
            self.update_preview();
            return LabResult::Redraw;
        }
        for n in ["picttextures", "texture gels"] {
            if on(n) {
                if !reborn_core::envflag::flag("REBORN_OK_ONPRESS") {
                    // Like OK (real/ek9 s17..s24).
                    self.held = Some(crate::form::Held { name: n.into(), on: true });
                } else {
                    self.gel(n);
                }
                return LabResult::Redraw;
            }
        }
        LabResult::None
    }

    fn gel(&mut self, n: &str) {
        if n == "picttextures" {
            self.want_picture = true;
            self.request = Some(Ask::Picture);
        } else {
            self.request = Some(Ask::Materials);
        }
    }

    /// An item of the options menu (0x48f61e).
    pub fn choose(&mut self, item: &str) {
        let s = &mut self.set;
        match item {
            "Render in Scene" => self.in_scene = true,
            "Render Against Neutral" => self.in_scene = false,
            "Surface Visible Light" => s.look = if s.look == Look::Surface { Look::None } else { Look::Surface },
            "Volume Visible Light" => s.look = if s.look == Look::Volume { Look::None } else { Look::Volume },
            "Infinite Light" => s.infinite = !s.infinite,
            "Disable Cast Shadows" => s.no_shadow = !s.no_shadow,
            "Remove Gel" => {
                // Its textures go and its colour is white (0x48e6b5).
                self.light.gel = None;
                self.gel = Gel::Remove;
                if let Some(m) = &mut self.mat {
                    lightsave::bare(m);
                }
            }
            "Linear Falloff" => s.falloff = 1,
            "Squared Falloff" => s.falloff = 2,
            "No Falloff" => s.falloff = 0,
            _ => return,
        }
        self.changed();
    }

    /// A gel from the Materials library: the light's material is that one (0x48ebf1).
    pub fn take(&mut self, m: MatRec) {
        self.light.gel = None;
        self.mat = Some(m);
        self.gel = Gel::Whole;
        self.changed();
    }

    /// A picture gel: a new material with the picture for its colour and its transparency (0x48fee0).
    pub fn take_picture(&mut self, t: Tex) {
        let mut m = MatRec::default();
        // (Its base grey stays a new material's 0.499: real/pa4's save.)
        m.ch[DIFFUSE].colour = Vec3::splat(0.499);
        for c in [DIFFUSE, V_TRANSPARENCY] {
            m.ch[c].sel = SEL_ONE[0];
            m.ch[c].tex = [Some(t.clone()), None, None];
        }
        m.mark_textured();
        self.light.gel = match &t {
            Tex::Pict(p) => Some(p.image.clone()),
            _ => None,
        };
        self.mat = Some(m);
        self.gel = Gel::Whole;
        self.changed();
    }

    pub fn set_knob(&mut self, k: usize, v: i32) {
        let v = v.clamp(0, 100);
        if k == 0 {
            self.set.intensity = v;
        } else {
            self.set.softness = v;
            LAST_SOFT.set(v);
        }
        self.changed();
    }

    pub fn set_colour(&mut self, c: Vec3) {
        self.set.colour = (c.clamp(Vec3::ZERO, Vec3::ONE) * 255.0 + 1e-3).to_array().map(|v| v as u8);
        self.changed();
    }

    pub fn motion(&mut self, x: i32, y: i32) -> LabResult {
        if self.colordlg.is_some() {
            let (dx, dy) = self.dlg_xy();
            let r = self.colordlg.as_mut().unwrap().motion(x - dx, y - dy);
            return self.dlg(r);
        }
        if let Some(n) = self.held.as_ref().map(|h| h.name.clone()) {
            let on = inside(self.rect(&n), x, y);
            let was = std::mem::replace(&mut self.held.as_mut().unwrap().on, on);
            return if was == on { LabResult::None } else { LabResult::Redraw };
        }
        match &mut self.hold {
            // A step for every two pixels across, taken from where the last one was (0x48f810).
            Some(Hold::Knob(k, from)) => {
                let (k, d) = (*k, (x - *from) / 2);
                if d == 0 {
                    return LabResult::None;
                }
                *from = x;
                let was = if k == 0 { self.set.intensity } else { self.set.softness };
                let v = (was + d).clamp(0, 100);
                self.note = Some(v);
                if v != was {
                    self.set_knob(k, v);
                }
            }
            Some(Hold::Colour(cx, cy)) => (*cx, *cy) = (x, y),
            Some(Hold::View(fx, fy)) if (x, y) != (*fx, *fy) => {
                let (dx, dy) = ((x - *fx) as f64, (y - *fy) as f64);
                (*fx, *fy) = (x, y);
                crate::matlab::turn_view(&mut self.view, dx, dy);
                self.update_preview();
            }
            _ => return LabResult::None,
        }
        LabResult::Redraw
    }

    pub fn release(&mut self) -> LabResult {
        if let Some(d) = &mut self.colordlg {
            let r = d.release();
            return self.dlg(r);
        }
        if let Some(h) = self.held.take() {
            match h.name.as_str() {
                _ if !h.on => {}
                "ok" => return LabResult::Ok,
                "cancel" => return LabResult::Cancel,
                n => self.gel(n),
            }
            return LabResult::Redraw;
        }
        match self.hold.take() {
            None => return LabResult::None,
            Some(Hold::Knob(..)) => {
                self.note = None;
                if self.touched {
                    self.changed();
                }
            }
            Some(Hold::Colour(..)) => {
                if let Some(c) = self.seen.take() {
                    self.set.colour = c;
                    self.changed();
                }
            }
            Some(Hold::View(..)) => self.update_preview(),
        }
        LabResult::Redraw
    }
}
