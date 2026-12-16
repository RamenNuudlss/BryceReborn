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

/// Where a preset lives: the Bryce file (its index among the file's presets) or the user's
/// overlay (see userpresets).
#[derive(Clone)]
pub enum Src {
    File(usize),
    User(u32, Vec<(usize, String)>),
    /// The index-th preset of imported file id (userpresets::import).
    Imp(u32, usize),
}

pub struct Preset {
    pub src: Src,
    /// The preset file holding its records.
    pub path: std::path::PathBuf,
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
    /// The picked cell is framed in red; a preset just added is shown without the frame
    /// (real/madd: "preset name 48" named and previewed, its cell unframed).
    pub framed: bool,
    /// The library's preview with no preset picked: the selection (real/oadd), or the empty one.
    pub current: Option<Image>,
    bryce: std::path::PathBuf,
}

pub const CELLS: usize = 29;

pub fn enabled() -> bool {
    !reborn_core::envflag::flag("REBORN_OBJLIB_OFF")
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
/// Materials library's is the lab world read from real Bryce (sphere, camera, sky, floor and
/// the ball's default material; docs/re-notes/lab-preview.md), preview error 0.84 against
/// real/mlib (duck, the Edit title's triangle). REBORN_OBJLIB_OLDPREV keeps the old fitted view
/// (ball grey 0.7, camera 1.1 high at 50 degrees; REBORN_OBJLIB_PREV's values override these).
pub fn empty_preview(kind: Kind) -> Image {
    render96(&preview_scene(kind))
}

fn render96(sc: &reborn_core::scene::Scene) -> Image {
    let rs = reborn_core::render::RenderSettings { width: 96, height: 96, aa: 1, max_depth: 2 };
    let rgb = sc.render(&rs);
    Image { w: 96, h: 96, px: rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() }
}

/// The library's preview with the document's selection: the Materials library's ball in the
/// first selected object's material; the Objects library's floor with the selected objects,
/// scaled so their largest extent is `REBORN_OBJLIB_SELFIT` units (default 2.5), centred and
/// standing on the floor, rendered 128 wide and squeezed into the 96 square
/// (`REBORN_OBJLIB_SQUEEZE`, default 0.75). Real shows the selection there (real/oadd: duck's
/// mesh; real/osph: a new sphere, drawn tall and narrow), and Add Preset takes the same
/// picture. The framing is a weak fit: mean error new sphere 21.3 (27.7 unsqueezed at 2.6),
/// duck's mesh 52.5 (48.7 for the empty preview); real's camera for the mesh is not found.
/// `REBORN_OBJLIB_SELFIT` 0: unscaled, centred; negative: scaled about the world origin;
/// `REBORN_OBJLIB_SELCAM=h,dist,fov,target h` another camera. None with nothing selected.
pub fn selection_preview(kind: Kind, scene: &reborn_core::scene::Scene, sel: &[usize]) -> Option<Image> {
    use reborn_core::glam::{Mat3, Vec3};
    use reborn_core::scene::{Shape, Xform};
    let first = sel.iter().find_map(|&i| scene.objects.get(i))?;
    let mut sc = preview_scene(kind);
    if kind == Kind::Materials {
        if let Some(b) = sc.objects.iter_mut().find(|o| o.name == "ball") {
            b.material = first.material.clone();
        }
        return Some(render96(&sc));
    }
    let objs: Vec<&reborn_core::scene::Object> = sel.iter().filter_map(|&i| scene.objects.get(i)).filter(|o| !matches!(o.shape, Shape::Plane { .. })).collect();
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for o in &objs {
        let (Some(x), Some((a, b))) = (&o.xform, reborn_core::wire::local_bounds(&o.shape)) else { continue };
        let m = x.to_local.inverse();
        for c in 0..8 {
            let l = Vec3::new(if c & 1 == 0 { a.x } else { b.x }, if c & 2 == 0 { a.y } else { b.y }, if c & 4 == 0 { a.z } else { b.z });
            let w = m * l + x.origin;
            lo = lo.min(w);
            hi = hi.max(w);
        }
    }
    if !(lo.x <= hi.x) {
        return Some(render96(&sc));
    }
    let fit = std::env::var("REBORN_OBJLIB_SELFIT").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(2.5);
    let (k, c) = if fit > 0.0 { (fit / (hi - lo).max_element().max(1e-6), Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5)) } else if fit < 0.0 { (-fit, Vec3::ZERO) } else { (1.0, Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5)) };
    if let Some(v) = std::env::var("REBORN_OBJLIB_SELCAM").ok() {
        let v: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
        if let [h, d, fov, ty] = v[..] {
            sc.camera = reborn_core::scene::Camera::look(Vec3::new(0.0, h, d), Vec3::new(0.0, ty, 0.0), fov);
        }
    }
    for o in objs {
        let mut o = o.clone();
        if let Some(x) = o.xform {
            let m = x.to_local.inverse() * k;
            o.xform = Xform::from_world(Mat3::from_cols(m.x_axis, m.y_axis, m.z_axis), (x.origin - c) * k);
        }
        sc.objects.push(o);
    }
    // Rendered wider and squeezed into the square (REBORN_OBJLIB_SQUEEZE, width share).
    let q = std::env::var("REBORN_OBJLIB_SQUEEZE").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.75).clamp(0.2, 1.0);
    if q < 1.0 {
        let w = (96.0 / q).round() as usize;
        let rgb = sc.render(&reborn_core::render::RenderSettings { width: w, height: 96, aa: 1, max_depth: 2 });
        let wide = Image { w, h: 96, px: rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() };
        return Some(crate::skylib::shrink(&wide, 96, 96));
    }
    Some(render96(&sc))
}

fn preview_scene(kind: Kind) -> reborn_core::scene::Scene {
    use reborn_core::glam::{Mat3, Vec3};
    use reborn_core::scene::{Camera, Object, Shape, Xform};
    let k: Vec<f32> = std::env::var("REBORN_OBJLIB_PREV").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
    let g = |i: usize, d: f32| k.get(i).copied().unwrap_or(d);
    let mut sc = reborn_core::presets::classic();
    sc.objects.clear();
    sc.lights.clear();
    sc.objects.push(Object { csg: None, name: "floor".into(), shape: Shape::Plane { y: 0.0 }, material: reborn_core::material::Material::matte(Vec3::splat(g(0, 0.8))), xform: Xform::from_world(Mat3::IDENTITY, Vec3::ZERO), light_box: false, wire: None });
    sc.sky.zenith = Vec3::new(0.01, 0.12, 0.72);
    sc.sky.horizon = Vec3::new(0.35, 0.6, 0.95);
    sc.sky.haze_density = 0.0;
    sc.sky.cloud_cover = 0.0;
    sc.sky.bryce = None;
    sc.sky.bryce_clouds = None;
    sc.sky.night = 0.0;
    sc.sky.sun_dir = Vec3::new(-0.5, 0.6, 0.6).normalize();
    if kind == Kind::Materials {
        if !reborn_core::envflag::flag("REBORN_OBJLIB_OLDPREV") {
            // The lab preview world, read with gdb from real Bryce's Materials Lab
            // (docs/re-notes/lab-preview.md): a sphere of radius 1.25 centred at y 1.26, a camera
            // at (3.25, 1.25, -3.25) looking level at the y axis with a 48 degree field, and the
            // sky's sun direction (0.707, 0.707, 0). The sun is white: the real preview's floor is
            // neutral grey (151). REBORN_OBJLIB_OLDPREV keeps the earlier fitted view.
            let m = Mat3::from_diagonal(Vec3::splat(2.5));
            sc.objects.push(Object { csg: None, name: "ball".into(), shape: Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, material: reborn_core::material::Material::matte(Vec3::splat(g(3, 0.7))), xform: Xform::from_world(m, Vec3::new(0.0, 1.26, 0.0)), light_box: false, wire: None });
            sc.camera = Camera::look(Vec3::new(3.25, 1.25, -3.25), Vec3::new(0.0, 1.25, 0.0), 48.0);
            sc.sky.sun_dir = Vec3::new(1.0, 1.0, 0.0).normalize();
            sc.sky.sun_color = Vec3::ONE;
            // The lab world's own sky as the exact Bryce dome (crate::matlab::MatLab::lab_sky):
            // the white haze band at the horizon. REBORN_OBJLIB_FLATSKY keeps the flat gradient.
            if !reborn_core::envflag::flag("REBORN_OBJLIB_FLATSKY") {
                crate::matlab::MatLab::lab_sky(&mut sc.sky);
                if !reborn_core::envflag::flag("REBORN_LAB_OLDFLOOR") {
                    sc.objects[0].material = crate::matlab::MatLab::lab_floor();
                }
                // The empty preview's ball has the lab's default material too (the one material
                // in the lab's object list): with it every sampled sphere pixel of real/mlib/s1
                // agrees within 3 (lit 143, rim 187, shade 55) and the preview error drops from
                // 8.11 to 0.84. A selection's material replaces it (selection_preview).
                // REBORN_OBJLIB_FITBALL keeps the fitted 0.7 grey.
                if !reborn_core::envflag::flag("REBORN_OBJLIB_FITBALL") {
                    sc.objects[1].material = if reborn_core::envflag::flag("REBORN_OBJLIB_BALL499") { crate::matlab::MatLab::lab_floor() } else { crate::matlab::MatLab::lab_default() };
                }
            }
        } else {
        let m = Mat3::from_diagonal(Vec3::splat(2.0));
        sc.objects.push(Object { csg: None, name: "ball".into(), shape: Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, material: reborn_core::material::Material::matte(Vec3::splat(g(3, 0.7))), xform: Xform::from_world(m, Vec3::new(0.0, 1.0, 0.0)), light_box: false, wire: None });
        sc.camera = Camera::look(Vec3::new(0.0, g(4, 1.1), 3.4), Vec3::new(0.0, 1.0, 0.0), g(5, 50.0));
        }
    } else if !reborn_core::envflag::flag("REBORN_OBJLIB_FITVIEW") && k.is_empty() {
        // The Objects library's empty preview is the same lab world without the ball: lab camera,
        // lab sky with its white haze band, lab floor. Against real/olib/s1 (duck) the preview
        // error falls from 7.58 (fitted level view, flat sky) to 0.00 with the corner samples
        // below. REBORN_OBJLIB_FITVIEW keeps the fitted view.
        sc.camera = Camera::look(Vec3::new(3.25, 1.25, -3.25), Vec3::new(0.0, 1.25, 0.0), 48.0);
        sc.sky.sun_dir = Vec3::new(1.0, 1.0, 0.0).normalize();
        sc.sky.sun_color = Vec3::ONE;
        crate::matlab::MatLab::lab_sky(&mut sc.sky);
        sc.objects[0].material = crate::matlab::MatLab::lab_floor();
    } else {
        let h = g(1, 1.0);
        sc.camera = Camera::look(Vec3::new(0.0, h, 3.4), Vec3::new(0.0, h, 0.0), g(2, 65.0));
    }
    // Each pixel's one sample goes through its corner, as in the Materials Lab (matlab.rs), every
    // pixel traced: Materials library 0.84 -> 0.04 (with the default grey 127/255 ball; the
    // adaptive cells give 0.34), Objects 0.63 -> 0.00. REBORN_OBJLIB_CENTRE: pixel centres.
    if !reborn_core::envflag::flag("REBORN_OBJLIB_CENTRE") {
        sc.sample_corner = true;
        sc.jitter_grid = false;
    }
    sc
}

/// The material of preset `p` (its C3dBaseMaterial among its records) in a .mat file.
pub fn preset_material(bryce: &std::path::Path, file: &str, p: &Preset) -> Option<reborn_core::material::Material> {
    if let Src::User(id, objs) = &p.src {
        let imp = user_import(file, *id)?;
        let k = *crate::userpresets::pick(&imp.scene, objs).first()?;
        return Some(imp.scene.objects[k].material.clone());
    }
    let _ = (bryce, file);
    let bytes = std::fs::read(&p.path).ok()?;
    let c = reborn_core::br3::Composite::parse(bytes.clone()).ok()?;
    // The material that shares the preset descriptor's pointer, wherever it lies: in
    // Waters&Liquids.mat "Nice Water" (descriptor 361, pointer 0x7dbb2c5e) has its material at
    // block 309, before the presets around it, and ten more presets ending their files are laid
    // out so (the asset test found all twelve unreadable). Otherwise the last material within
    // the preset's blocks, as before (REBORN_MATPRESET_RANGE: always that).
    let objs = c.objects();
    let by_ptr = objs.iter().find(|o| o.id == p.ids.1).map(|d| d.ptr).filter(|_| !reborn_core::envflag::flag("REBORN_MATPRESET_RANGE")).and_then(|ptr| objs.iter().filter(|o| o.class == "C3dBaseMaterial" && o.ptr == ptr).map(|o| o.id).last());
    let id = by_ptr.or_else(|| objs.iter().filter(|o| o.class == "C3dBaseMaterial" && (p.ids.0..=p.ids.1).contains(&o.id)).map(|o| o.id).last())?;
    reborn_core::br3::preset_material(bytes, id)
}

/// The scene objects of preset `p` in the open category's file.
pub fn preset_scene(bryce: &std::path::Path, file: &str, p: &Preset) -> Option<reborn_core::br3::Import> {
    if let Src::User(id, objs) = &p.src {
        // The listed objects of the saved document, ungrouped, without its group boxes.
        let mut imp = user_import(file, *id)?;
        let keep = crate::userpresets::pick(&imp.scene, objs);
        let all = std::mem::take(&mut imp.scene.objects);
        imp.scene.objects = all.into_iter().enumerate().filter(|(i, _)| keep.contains(i)).map(|(_, o)| o).collect();
        imp.object_groups = vec![0; imp.scene.objects.len()];
        imp.scene.wire_only.clear();
        imp.scene.group_boxes = 0;
        imp.box_groups.clear();
        imp.scene.light_volumes.clear();
        return Some(imp);
    }
    let _ = bryce;
    let bytes = std::fs::read(&p.path).ok()?;
    let c = reborn_core::br3::Composite::parse(bytes).ok()?;
    reborn_core::br3::import(c.keep_objects(p.ids.0, p.ids.1)).ok()
}

/// An added preset's saved document (userpresets).
pub fn user_import(file: &str, id: u32) -> Option<reborn_core::br3::Import> {
    let bytes = std::fs::read(crate::userpresets::scene_path(file, id)).ok()?;
    reborn_core::br3::import(bytes).ok()
}

impl ObjLib {
    pub fn load(bryce: &std::path::Path, kind: Kind) -> Option<ObjLib> {
        let dat = std::fs::read(bryce.join("Data").join("objmatpresets.dat")).ok()?;
        let files = file_list(&dat, kind.ext());
        let mut l = ObjLib { kind, files, cat: 0, presets: Vec::new(), top: 0, sel: None, framed: true, current: None, bryce: bryce.to_path_buf() };
        l.read_category();
        if reborn_core::envflag::flag("REBORN_OBJLIB_DEBUG") {
            eprintln!("objlib files {:?} presets {}", l.files, l.presets.len());
        }
        Some(l)
    }

    /// Open category `k` (the asset test walks every category).
    pub fn set_category(&mut self, k: usize) {
        self.cat = k;
        self.read_category();
    }

    /// Read the open category's file (a missing file, such as User.obp, has no presets).
    fn read_category(&mut self) {
        self.presets.clear();
        self.top = 0;
        self.sel = None;
        self.framed = true;
        let Some(f) = self.files.get(self.cat).cloned() else { return };
        let over = crate::userpresets::load(&f);
        self.read_file(&self.bryce.join("Presets").join(&f), &Src::File);
        self.presets.retain(|p| !matches!(p.src, Src::File(i) if over.hidden.contains(&i)));
        for e in over.entries {
            match e {
                crate::userpresets::Entry::Add(a) => {
                    let Some(preview) = crate::userpresets::preview(&f, a.id) else { continue };
                    let path = crate::userpresets::scene_path(&f, a.id);
                    self.presets.push(Preset { src: Src::User(a.id, a.objects), path, name: a.name, desc: a.desc, ids: (0, 0), thumb: shrink(&preview, 42, 42), preview });
                }
                crate::userpresets::Entry::Imp(id, hidden) => {
                    let at = self.presets.len();
                    self.read_file(&crate::userpresets::import_path(&f, id), &|i| Src::Imp(id, i));
                    let mut k = at;
                    while k < self.presets.len() {
                        if matches!(self.presets[k].src, Src::Imp(_, i) if hidden.contains(&i)) {
                            self.presets.remove(k);
                        } else {
                            k += 1;
                        }
                    }
                }
            }
        }
    }

    /// Append the presets of a preset file; `mk` names each by its index there.
    fn read_file(&mut self, path: &std::path::Path, mk: &dyn Fn(usize) -> Src) {
        let first = self.presets.len();
        let Ok(bytes) = std::fs::read(path) else { return };
        let Ok(c) = reborn_core::br3::Composite::parse(bytes) else { return };
        let objs = c.objects();
        let mut last_desc = 0;
        // Shown in descriptor order: real Bryce's Paths library starts with "Super 8 CrisCross"
        // (the preset added from its first cell, real/pathlib2, is that preset's path, pointer
        // 0x64147560), whose descriptor comes first; "Four Leaf Clover", whose preview comes
        // first, has its descriptor last. Every other Bryce preset file has both in one order.
        // Each preset keeps its preview's index (Src). REBORN_PRESET_PREVORDER: preview order.
        let mut order: Vec<(u32, Preset)> = Vec::new();
        let mut pi = 0usize;
        for o in objs.iter().filter(|o| o.class == self.kind.prev_class()) {
            let Some(p) = reborn_core::picture::decode_rle2(&o.data, 96, 96) else { continue };
            let preview = Image { w: p.w, h: p.h, px: p.px.iter().map(|q| [q[0], q[1], q[2], 255]).collect() };
            let d = objs.iter().find(|r| r.class == self.kind.desc_class() && r.ptr == o.ptr);
            let cstr = |b: &[u8]| {
                let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
                String::from_utf8_lossy(&b[..end]).into_owned()
            };
            // Names end in a tab in Bryce's files ("Shiny Red Plastic	"); it is not shown.
            let name = d.map(|d| cstr(&d.data).trim_end().to_string());
            let desc = d.and_then(|d| d.data.get(64..)).map(cstr).unwrap_or_default();
            // A preset's records end at its preview: each preset is written as its records, a
            // root list and the preview (sharing the descriptor's pointer), then its descriptor,
            // which can lie far away: Paths.obp's "Four Leaf Clover" has its preview at 679 and
            // its descriptor last in the file (1037), so ranges between descriptors gave it the
            // whole file and "Super 8 CrisCross" (680..697, its path at 693) nothing (the asset
            // test). REBORN_PRESET_DESCRANGE: between descriptors, as before.
            let hi = if reborn_core::envflag::flag("REBORN_PRESET_DESCRANGE") { d.map_or(o.id, |d| d.id) } else { o.id };
            let ids = (last_desc + 1, hi);
            last_desc = hi;
            let src = mk(pi);
            pi += 1;
            let key = d.map_or(u32::MAX, |d| d.id);
            order.push((key, Preset { src, path: path.to_path_buf(), name: name.unwrap_or_default(), desc, ids, thumb: shrink(&preview, 42, 42), preview }));
        }
        if !reborn_core::envflag::flag("REBORN_PRESET_PREVORDER") {
            order.sort_by_key(|(k, _)| *k);
        }
        let _ = first;
        self.presets.extend(order.into_iter().map(|(_, p)| p));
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
        if let Some(k) = self.sel.filter(|&s| self.framed && s >= self.top && s < self.top + CELLS).map(|s| s - self.top) {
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
            None => f.pictures.push(("preview image".into(), self.current.clone().unwrap_or_else(|| empty_preview(self.kind)))),
        }
        for (k, name) in self.files.iter().enumerate().take(14) {
            let n = format!("category text{k}");
            f.right_labels.push((n.clone(), name.trim_end_matches(self.kind.ext()).to_string(), k == self.cat));
            f.actions.push(n);
        }
        for b in ["add", "delete", "import", "export"] {
            f.overlay_own(b, &format!("{b} normal"));
            f.actions.push(b.into());
        }
        if self.presets.len() > self.top + CELLS || self.top > 0 {
            let face = if self.top == 0 { "scroll down" } else if self.top + CELLS >= self.presets.len() { "scroll up" } else { "scroll up down" };
            f.overlay_own("scroll item", face);
            f.actions.push("scroll item".into());
        }
        Some(f)
    }

    /// A click on a cell, a category or the scroll arrow; true when the window needs rebuilding.
    pub fn fired(&mut self, a: &str, up: bool) -> bool {
        if let Some(k) = a.strip_prefix("grid").and_then(|k| k.parse::<usize>().ok()) {
            self.sel = Some(self.top + k);
            self.framed = true;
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
            self.top = crate::skylib::scroll(self.top, self.presets.len(), up);
            return true;
        }
        false
    }

    /// The open category's file name.
    pub fn file(&self) -> Option<&str> {
        self.files.get(self.cat).map(|s| s.as_str())
    }

    /// After Add: the new preset at the end, named and previewed without the red frame, the
    /// grid scrolled so it fills the last cell (real/madd: presets 20..48 of 49 shown).
    pub fn added(&mut self) {
        self.read_category_keep();
        let n = self.presets.len();
        self.sel = n.checked_sub(1);
        self.framed = false;
        self.top = n.saturating_sub(CELLS);
    }

    /// After Delete: the list re-read, nothing picked.
    pub fn deleted(&mut self) {
        let top = self.top;
        self.read_category_keep();
        self.top = top.min(self.presets.len().saturating_sub(1) / 6 * 6);
    }

    fn read_category_keep(&mut self) {
        self.read_category();
    }
}

/// The material of preset `pick(count)` (0-based) of a Bryce .mat library and how many presets
/// it holds. Used for new stones and planes (main.rs `create`).
///
/// The presets count in the order of the material class's instance slots, not of the records:
/// gdb at Bryce 3D.exe's pick (0x41d374, real/rng_wat2) shows the Waters&Liquids list it indexes
/// as 60-byte slots (pointer, two block ids, ...) whose block ids run 25, 37, ..., 161, 313, 321,
/// 329, 337, 345, 353, 473, 503, 207, 253, 309, 573: the file's material slots as they stand,
/// where the records in id order put 207, 253 and 309 before 313. Index 23 is so the material
/// 353 ("Backyard Pool", texture BumpWaves6), the one a new water plane has in the original's
/// save (real/ns_wa2), where in record order it was 337. In Clouds&Fogs.mat slot 23 is the
/// preset "Lint", texture LowSmogg2, as in the original's new cloud plane (real/ns_cld); its
/// material is stored after later presets' in the file, so the record ranges missed it too.
/// REBORN_PRESET_FILEORDER: record order, as before.
/// Also returns the material record's block id in the file (for `br3write::preset_material_into`).
pub fn mat_file_preset(path: &std::path::Path, pick: impl Fn(usize) -> usize) -> Option<(reborn_core::material::Material, usize, u32)> {
    let bytes = std::fs::read(path).ok()?;
    let c = reborn_core::br3::Composite::parse(bytes.clone()).ok()?;
    if !reborn_core::envflag::flag("REBORN_PRESET_FILEORDER") {
        let slots = c.objects_by_slot();
        let descr: std::collections::HashSet<u32> = slots.iter().filter(|o| o.class == Kind::Materials.desc_class()).map(|o| o.ptr).collect();
        let mats: Vec<u32> = slots.iter().filter(|o| o.class == "C3dBaseMaterial" && descr.contains(&o.ptr)).map(|o| o.id).collect();
        let n = mats.len();
        let id = *mats.get(pick(n))?;
        return Some((reborn_core::br3::preset_material(bytes, id)?, n, id));
    }
    let objs = c.objects();
    let mut ranges = Vec::new();
    let mut last_desc = 0;
    for o in objs.iter().filter(|o| o.class == Kind::Materials.prev_class()) {
        let hi = objs.iter().find(|r| r.class == Kind::Materials.desc_class() && r.ptr == o.ptr).map_or(o.id, |d| d.id);
        ranges.push((last_desc + 1, hi));
        last_desc = hi;
    }
    let n = ranges.len();
    let (lo, hi) = *ranges.get(pick(n))?;
    let id = objs.iter().filter(|o| o.class == "C3dBaseMaterial" && (lo..=hi).contains(&o.id)).map(|o| o.id).last()?;
    Some((reborn_core::br3::preset_material(bytes, id)?, n, id))
}
