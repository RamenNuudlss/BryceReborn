//! Objects and Materials preset libraries: objmatpresets.dat over the user's own preset files
//! (Presets/*.obp, *.mat), read at runtime.
//!
//! Real capture (duck, the triangle right of the Create title; workdata-only real/olib/s1.png):
//! - The window is 409 x 406 on white at the top palette's corner + (15, 5) (395, 237), the
//!   "objects title" picture at "preset title", the "preview background" and "preset grid" art
//!   and the 113 grey strip with Add / Delete / Import / Export and the cross / tick.
//! - The categories are the file names the .dat lists (its ixtx string list of ".obp" names:
//!   Boolean Objects, Mountains, Rocks&Trees, Paths, Imported Objects, Tutorial, User), without
//!   the extension, right-aligned in "category text0..13" (helvetica 14); the open one black,
//!   the others in the style's grey.
//! - grid0..29 (42 x 42, inside "preset grid") hold the presets' 96 x 96 "objprevcimage"
//!   pictures shrunk whole (5.0 mean error on the first cell; a crop fits worse).
//! - With nothing picked the preview is the Materials Lab's preview sky over a grey floor and
//!   no object: deep blue (30, 70, 205) brightening to the horizon at mid height, 151 grey
//!   below. Fitted: floor 0.8, a level 65 degree view (mean error 31.9 -> 7.6);
//!   REBORN_OBJLIB_PREV=floor,height,fov overrides.
//! REBORN_OBJLIB_OFF: the triangle does nothing, as before.

use crate::form::Form;
use crate::skylib::shrink;
use reborn_core::picture::Image;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Objects,
    Materials,
}

impl Kind {
    fn ext(self) -> &'static str {
        match self {
            Kind::Objects => ".obp",
            Kind::Materials => ".mat",
        }
    }
    fn prev_class(self) -> &'static str {
        match self {
            Kind::Objects => "objprevcimage",
            Kind::Materials => "matprevcimage",
        }
    }
    fn desc_class(self) -> &'static str {
        match self {
            Kind::Objects => "objpresetdesc",
            Kind::Materials => "CPresetDescr",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Kind::Objects => "objects title",
            Kind::Materials => "materials title",
        }
    }
}

pub struct Preset {
    pub name: String,
    /// Block ids of the preset's records: after the previous descriptor, up to its own.
    pub ids: (u32, u32),
    /// The descriptor's description (NUL-terminated at byte 64).
    pub desc: String,
    pub preview: Image,
    pub thumb: Image,
}

pub struct ObjLib {
    pub kind: Kind,
    pub files: Vec<String>,
    pub cat: usize,
    pub presets: Vec<Preset>,
    pub top: usize,
    pub sel: Option<usize>,
    bryce: std::path::PathBuf,
}

pub const CELLS: usize = 29;

pub fn enabled() -> bool {
    std::env::var_os("REBORN_OBJLIB_OFF").is_none()
}

/// The preset file names the .dat lists for `ext`, in its order: the ixtx string list whose
/// strings all end so (objmatpresets.dat's "Boolean Objects.obp" .. "User.obp"; other lists
/// mix in "Objects(*.obp)" or "Object Presets.obp" beside other names).
fn file_list(dat: &[u8], ext: &str) -> Vec<String> {
    let marks: Vec<usize> = dat.windows(8).enumerate().filter(|(_, w)| w == b"ixtx0100").map(|(i, _)| i).chain(std::iter::once(dat.len())).collect();
    for w in marks.windows(2) {
        let seg = &dat[w[0] + 8..w[1]];
        let mut strs = Vec::new();
        let mut i = 0;
        while i < seg.len() {
            let s = i;
            while i < seg.len() && (0x20..0x7f).contains(&seg[i]) {
                i += 1;
            }
            // Record tags ("txel0100") and numbers come between lists; names have a dot.
            if i - s >= 4 && seg[s..i].contains(&b'.') {
                strs.push(String::from_utf8_lossy(&seg[s..i]).into_owned());
            }
            i += 1;
        }
        if strs.len() >= 3 && strs.iter().all(|t| t.ends_with(ext) && !t.starts_with('*')) {
            return strs;
        }
    }
    Vec::new()
}

/// The empty preview: the Materials Lab's preview scene (sky and grey floor) seen level; the
/// Materials library's has the lab's grey ball on the floor, seen from the lab's camera
/// (real/mlib: duck, the Edit title's triangle). Fitted: ball grey 0.7, camera 1.1 high at
/// 50 degrees (mean error 40.6 with the lab's own camera -> 11.4). REBORN_OBJLIB_PREV's 4th..6th
/// values override these.
pub fn empty_preview(kind: Kind) -> Image {
    use reborn_core::glam::{Mat3, Vec3};
    use reborn_core::scene::{Camera, Object, Shape, Xform};
    let k: Vec<f32> = std::env::var("REBORN_OBJLIB_PREV").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
    let g = |i: usize, d: f32| k.get(i).copied().unwrap_or(d);
    let mut sc = reborn_core::presets::classic();
    sc.objects.clear();
    sc.lights.clear();
    sc.objects.push(Object { csg: None, name: "floor".into(), shape: Shape::Plane { y: 0.0 }, material: reborn_core::material::Material::matte(Vec3::splat(g(0, 0.8))), xform: Xform::from_world(Mat3::IDENTITY, Vec3::ZERO), wire: None });
    sc.sky.zenith = Vec3::new(0.01, 0.12, 0.72);
    sc.sky.horizon = Vec3::new(0.35, 0.6, 0.95);
    sc.sky.haze_density = 0.0;
    sc.sky.cloud_cover = 0.0;
    sc.sky.bryce = None;
    sc.sky.bryce_clouds = None;
    sc.sky.night = 0.0;
    sc.sky.sun_dir = Vec3::new(-0.5, 0.6, 0.6).normalize();
    if kind == Kind::Materials {
        let m = Mat3::from_diagonal(Vec3::splat(2.0));
        sc.objects.push(Object { csg: None, name: "ball".into(), shape: Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, material: reborn_core::material::Material::matte(Vec3::splat(g(3, 0.7))), xform: Xform::from_world(m, Vec3::new(0.0, 1.0, 0.0)), wire: None });
        sc.camera = Camera::look(Vec3::new(0.0, g(4, 1.1), 3.4), Vec3::new(0.0, 1.0, 0.0), g(5, 50.0));
    } else {
        let h = g(1, 1.0);
        sc.camera = Camera::look(Vec3::new(0.0, h, 3.4), Vec3::new(0.0, h, 0.0), g(2, 65.0));
    }
    let rgb = sc.render(&reborn_core::render::RenderSettings { width: 96, height: 96, aa: 1, max_depth: 2 });
    Image { w: 96, h: 96, px: rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() }
}

/// The material of preset `p` (its C3dBaseMaterial among its records) in a .mat file.
pub fn preset_material(bryce: &std::path::Path, file: &str, p: &Preset) -> Option<reborn_core::material::Material> {
    let bytes = std::fs::read(bryce.join("Presets").join(file)).ok()?;
    let c = reborn_core::br3::Composite::parse(bytes.clone()).ok()?;
    let id = c.objects().iter().filter(|o| o.class == "C3dBaseMaterial" && (p.ids.0..=p.ids.1).contains(&o.id)).map(|o| o.id).last()?;
    reborn_core::br3::preset_material(bytes, id)
}

/// The scene objects of preset `p` in the open category's file.
pub fn preset_scene(bryce: &std::path::Path, file: &str, p: &Preset) -> Option<reborn_core::br3::Import> {
    let bytes = std::fs::read(bryce.join("Presets").join(file)).ok()?;
    let c = reborn_core::br3::Composite::parse(bytes).ok()?;
    reborn_core::br3::import(c.keep_objects(p.ids.0, p.ids.1)).ok()
}

impl ObjLib {
    pub fn load(bryce: &std::path::Path, kind: Kind) -> Option<ObjLib> {
        let dat = std::fs::read(bryce.join("Data").join("objmatpresets.dat")).ok()?;
        let files = file_list(&dat, kind.ext());
        let mut l = ObjLib { kind, files, cat: 0, presets: Vec::new(), top: 0, sel: None, bryce: bryce.to_path_buf() };
        l.read_category();
        if std::env::var_os("REBORN_OBJLIB_DEBUG").is_some() {
            eprintln!("objlib files {:?} presets {}", l.files, l.presets.len());
        }
        Some(l)
    }

    /// Read the open category's file (a missing file, such as User.obp, has no presets).
    fn read_category(&mut self) {
        self.presets.clear();
        self.top = 0;
        self.sel = None;
        let Some(f) = self.files.get(self.cat) else { return };
        let Ok(bytes) = std::fs::read(self.bryce.join("Presets").join(f)) else { return };
        let Ok(c) = reborn_core::br3::Composite::parse(bytes) else { return };
        let objs = c.objects();
        let mut last_desc = 0;
        for o in objs.iter().filter(|o| o.class == self.kind.prev_class()) {
            let Some(p) = reborn_core::picture::decode_rle2(&o.data, 96, 96) else { continue };
            let preview = Image { w: p.w, h: p.h, px: p.px.iter().map(|q| [q[0], q[1], q[2], 255]).collect() };
            let d = objs.iter().find(|r| r.class == self.kind.desc_class() && r.ptr == o.ptr);
            let cstr = |b: &[u8]| {
                let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
                String::from_utf8_lossy(&b[..end]).into_owned()
            };
            let name = d.map(|d| cstr(&d.data));
            let desc = d.and_then(|d| d.data.get(64..)).map(cstr).unwrap_or_default();
            let hi = d.map_or(o.id, |d| d.id);
            let ids = (last_desc + 1, hi);
            last_desc = hi;
            self.presets.push(Preset { name: name.unwrap_or_default(), desc, ids, thumb: shrink(&preview, 42, 42), preview });
        }
    }

    /// `measure(font, text, size)` is the text's width, for wrapping the description.
    pub fn open(&self, bryce: &std::path::Path, measure: &dyn Fn(&str, &str, f32) -> f32) -> Option<Form> {
        let mut f = Form::open_on(bryce, "objmatpresets.dat", &[], &[], &[], &[], [255, 255, 255, 255])?;
        f.nest("grid", "preset grid");
        f.overlay_own("preset title", self.kind.title());
        for k in 0..CELLS {
            if let Some(p) = self.presets.get(self.top + k) {
                f.pictures.push((format!("grid{k}"), p.thumb.clone()));
                f.actions.push(format!("grid{k}"));
            }
        }
        if let Some(k) = self.sel.filter(|&s| s >= self.top && s < self.top + CELLS).map(|s| s - self.top) {
            if let Some((l, t, r, b)) = f.elem_rect(&format!("grid{k}")) {
                f.boxes.push(((l - 1, t - 1, r, b), [255, 0, 0, 255]));
            }
        }
        match self.sel.and_then(|s| self.presets.get(s)) {
            Some(p) => {
                f.pictures.push(("preview image".into(), p.preview.clone()));
                f.lines.push(("preset name".into(), vec![p.name.clone()], 0.0));
                // The description wraps at word breaks to the element's width, one line per
                // font size (real/olib2, "Boolean Lesson #3": two lines 11 px apart).
                if let (Some((font, size)), Some((l, _, r, _))) = (f.own_style("preset description"), f.elem_rect("preset description")) {
                    let mut out: Vec<String> = Vec::new();
                    for w in p.desc.split_whitespace() {
                        match out.last_mut() {
                            Some(cur) if measure(&font, &format!("{cur} {w}"), size) <= (r - l) as f32 => {
                                cur.push(' ');
                                cur.push_str(w);
                            }
                            _ => out.push(w.to_string()),
                        }
                    }
                    let step = std::env::var("REBORN_OBJLIB_LINE").ok().and_then(|v| v.parse().ok()).unwrap_or(size);
                    f.lines.push(("preset description".into(), out, step));
                }
            }
            None => f.pictures.push(("preview image".into(), empty_preview(self.kind))),
        }
        for (k, name) in self.files.iter().enumerate().take(14) {
            let n = format!("category text{k}");
            f.right_labels.push((n.clone(), name.trim_end_matches(self.kind.ext()).to_string(), k == self.cat));
            f.actions.push(n);
        }
        for b in ["add", "delete", "import", "export"] {
            f.overlay_own(b, &format!("{b} normal"));
        }
        if self.presets.len() > self.top + CELLS || self.top > 0 {
            let face = if self.top == 0 { "scroll down" } else if self.top + CELLS >= self.presets.len() { "scroll up" } else { "scroll up down" };
            f.overlay_own("scroll item", face);
            f.actions.push("scroll item".into());
        }
        Some(f)
    }

    /// A click on a cell, a category or the scroll arrow; true when the window needs rebuilding.
    pub fn fired(&mut self, a: &str) -> bool {
        if let Some(k) = a.strip_prefix("grid").and_then(|k| k.parse::<usize>().ok()) {
            self.sel = Some(self.top + k);
            return true;
        }
        if let Some(k) = a.strip_prefix("category text").and_then(|k| k.parse::<usize>().ok()) {
            if k < self.files.len() && k != self.cat {
                self.cat = k;
                self.read_category();
            }
            return true;
        }
        if a == "scroll item" {
            self.top = if self.top + CELLS < self.presets.len() { self.top + 6 } else { 0 };
            return true;
        }
        false
    }
}
