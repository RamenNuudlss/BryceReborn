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
use crate::skylib::thumb;
use reborn_core::picture::Image;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Objects,
    Materials,
    /// The Materials Lab's, for a tray (Shift and its name: 0x4b8221, real/nc6).
    Textures,
}

impl Kind {
    fn ext(self) -> &'static str {
        match self {
            Kind::Objects => ".obp",
            Kind::Materials => ".mat",
            Kind::Textures => ".brt",
        }
    }
    pub fn prev_class(self) -> &'static str {
        match self {
            Kind::Objects => "objprevcimage",
            Kind::Materials => "matprevcimage",
            Kind::Textures => "txtprevcimage",
        }
    }
    fn desc_class(self) -> &'static str {
        match self {
            Kind::Objects => "objpresetdesc",
            Kind::Materials => "CPresetDescr",
            Kind::Textures => "txtpresetdesc",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Kind::Objects => "objects title",
            Kind::Materials => "materials title",
            Kind::Textures => "textures title",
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

/// How the previews of the materials and the objects library were last set, kept while the program runs.
static LOOKS: [std::sync::Mutex<Option<crate::matlab::Look>>; 2] = [const { std::sync::Mutex::new(None) }; 2];

/// The menu of the objects library's preview (0xc9).
const OBJECT_MENU: [&str; 4] = ["Normal View", "Up Close", "-", "Render With Neutral Sky"];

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
    /// The framed presets (Shift and a click: several).
    pub marks: std::collections::BTreeSet<usize>,
    /// The library's preview with no preset picked: the selection (real/oadd), or the empty one.
    pub current: Option<Image>,
    /// What is shown for the picked preset instead of its own picture: the light wearing it.
    pub worn: Option<Image>,
    /// The tray the texture is for, and the record of the one in it (Add Preset's).
    pub tray: (usize, Vec<u8>),
    bryce: std::path::PathBuf,
    /// The texture library's preview: what it shows, on a flat, a cube or a sphere, with its bumps
    /// or without (its window's +0x1b0c and +0x1b08).
    shown: Option<reborn_core::btexture::Texture>,
    shape: usize,
    bumps: bool,
    /// The materials library's: how its preview shows a material, and the last one it did.
    look: crate::matlab::Look,
    pub own: crate::matlab::Own,
    /// The selection, for the objects library's preview: its objects and lights.
    pub things: (Vec<reborn_core::scene::Object>, Vec<reborn_core::scene::Light>),
    terrain: Option<reborn_core::scene::Shape>,
    wearing: Option<reborn_core::material::Material>,
}

/// The menu of the texture library's preview (0x4cb1d0; objmatpresets.dat's menu 0x1bc).
pub const TEXTURE_MENU: [&str; 5] = ["Flat Preview", "Cube Preview", "Sphere Preview", "-", "Show Bump"];

pub const CELLS: usize = 29;

fn matlib_ball() -> bool {
    reborn_core::envflag::flag("REBORN_MATLIB_BALL")
}

pub fn enabled() -> bool {
    !reborn_core::envflag::flag("REBORN_OBJLIB_OFF")
}

/// The preset file names the .dat lists for `ext`, in its order: the ixtx string list whose
/// strings all end so (objmatpresets.dat's "Boolean Objects.obp" .. "User.obp"; other lists
/// mix in "Objects(*.obp)" or "Object Presets.obp" beside other names).
pub fn file_list(dat: &[u8], ext: &str) -> Vec<String> {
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

pub fn render96(sc: &reborn_core::scene::Scene) -> Image {
    let rs = reborn_core::render::RenderSettings { width: 96, height: 96, aa: 1, max_depth: 2 };
    let rgb = sc.render(&rs);
    Image { w: 96, h: 96, px: rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() }
}

/// The library's preview with the document's selection: the Materials library's ball in the
/// first selected object's material; the Objects library's floor with the first selected thing on
/// it as it stands in the scene, neither moved nor scaled (0x4c0e0d..0x4c0e84: the first of the
/// document's selected objects, 0x56d700, goes onto the stage by 0x4febd0 as it is; real/pa7 s4:
/// duck's skull hangs into the picture from above). `sel`: that thing's objects (a group's all).
/// None with nothing selected.
pub fn selection_preview(kind: Kind, scene: &reborn_core::scene::Scene, sel: &[usize], light: Option<usize>) -> Option<Image> {
    let first = sel.iter().find_map(|&i| scene.objects.get(i));
    if kind == Kind::Materials {
        return Some(material_preview(&first?.material));
    }
    let light = light.and_then(|k| scene.lights.get(k)).filter(|_| first.is_none());
    if first.is_none() && light.is_none() {
        return None;
    }
    let mut sc = preview_scene(kind);
    for o in sel.iter().filter_map(|&i| scene.objects.get(i)) {
        sc.push_object(o.clone());
    }
    sc.lights.extend(light.cloned());
    Some(render96(&sc))
}

/// `text` in lines, as Axiom breaks it (COutlineFont::Draw, 0x1008a26a..0x1008a294): at a space, when
/// the pen there and the next word's ink are together over `limit` (the text style's own width,
/// `FontStyle::wrap`: 265 in these libraries, 250 in the sky's; real/pa7 s6 "It does | not").
/// `measure`: a text's advance and its ink's width.
pub fn broken(text: &str, limit: f32, measure: &dyn Fn(&str) -> (f32, f32)) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        let cur = out.last_mut().unwrap();
        match c {
            '\r' => out.push(String::new()),
            '\n' => {}
            ' ' => {
                let word = rest.split([' ', '\r']).next().unwrap_or("");
                if limit > 0.0 && measure(cur).0 + measure(word).1 > limit {
                    out.push(String::new());
                } else {
                    cur.push(' ');
                }
            }
            _ => cur.push(c),
        }
    }
    out
}

/// A font's advance and ink width for `broken`.
pub fn measure(fonts: &std::collections::HashMap<String, reborn_core::font::OutlineFont>, font: &str, s: &str, size: f32) -> (f32, f32) {
    match fonts.get(font) {
        Some(f) => {
            let (a, b) = f.ink(s, size);
            (f.width(s, size), (b - a).max(0.0))
        }
        None => (s.len() as f32 * size * 0.5, s.len() as f32 * size * 0.5),
    }
}

pub fn preview_scene(kind: Kind) -> reborn_core::scene::Scene {
    use reborn_core::glam::{Mat3, Vec3};
    use reborn_core::scene::{Camera, Object, Shape, Xform};
    let k: Vec<f32> = std::env::var("REBORN_OBJLIB_PREV").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
    let g = |i: usize, d: f32| k.get(i).copied().unwrap_or(d);
    let mut sc = reborn_core::presets::classic();
    sc.objects.clear();
    sc.lights.clear();
    sc.objects.push(Object { csg: None, name: "floor".into(), shape: Shape::Plane { y: 0.0 }, material: reborn_core::material::Material::matte(Vec3::splat(g(0, 0.8))), xform: Xform::from_world(Mat3::IDENTITY, Vec3::ZERO), light_box: false, unrendered: false, wire: None });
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
            sc.objects.push(Object { csg: None, name: "ball".into(), shape: Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, material: reborn_core::material::Material::matte(Vec3::splat(g(3, 0.7))), xform: Xform::from_world(m, Vec3::new(0.0, 1.26, 0.0)), light_box: false, unrendered: false, wire: None });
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
        sc.objects.push(Object { csg: None, name: "ball".into(), shape: Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, material: reborn_core::material::Material::matte(Vec3::splat(g(3, 0.7))), xform: Xform::from_world(m, Vec3::new(0.0, 1.0, 0.0)), light_box: false, unrendered: false, wire: None });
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

/// The texture of preset `p`, called as the preset is (real/nc6 s12), as its record too. One added
/// in Bryce Reborn is that record alone, in a file of its own.
pub fn preset_texture(file: &str, p: &Preset) -> Option<reborn_core::btexture::Texture> {
    let raw = match &p.src {
        Src::User(id, _) => std::fs::read(crate::userpresets::scene_path(file, *id)).ok()?,
        _ => {
            let c = reborn_core::br3::Composite::parse(std::fs::read(&p.path).ok()?).ok()?;
            let objs = c.objects();
            let ptr = objs.iter().find(|o| o.id == p.ids.1)?.ptr;
            objs.iter().find(|o| o.class == "C3dTexture" && o.ptr == ptr)?.data.clone()
        }
    };
    let mut t = reborn_core::btexture::Texture::parse(&raw, *raw.first()? == 1)?;
    t.name = p.name.clone();
    t.raw = raw;
    if let Some(n) = t.raw.get_mut(8..40) {
        n.fill(0);
        n.iter_mut().zip(p.name.bytes().take(31)).for_each(|(a, b)| *a = b);
    }
    Some(t)
}

/// Its preview: the colours it gives, as in a tray. The library prepares the chosen texture with its
/// bumps off (0x4c27de..0x4c27e3 passes 0 to 0x5a5600, which then clears the three bump words at
/// 0x5a566e), so the turbulence of the whole texture runs the plain way (word 0x420 is their sum).
/// REBORN_LIBBUMP keeps them.
pub fn texture_preview(t: &reborn_core::btexture::Texture) -> Option<Image> {
    let mut t = t.clone();
    t.gturb_fresh &= reborn_core::envflag::flag("REBORN_LIBBUMP");
    let [px, ..] = reborn_core::labthumbs::thumbnails_sized(&t, reborn_core::bnoise::Perm::shared()?, 96);
    Some(Image { w: 96, h: 96, px })
}

/// The same on another shape, or with its bumps.
fn texture_preview_as(t: &reborn_core::btexture::Texture, shape: usize, bumps: bool) -> Option<Image> {
    if shape == 0 && !bumps {
        return texture_preview(t);
    }
    let mut t = t.clone();
    if !bumps {
        t.gturb_fresh = false;
        t.comps.iter_mut().for_each(|c| c.bump_on = false);
    }
    Some(crate::dte::shaped(&t, reborn_core::bnoise::Perm::shared()?, shape, 96, 0.2, true))
}

/// The scene objects of preset `p` in the open category's file, and the bytes they were read from.
pub fn preset_scene(bryce: &std::path::Path, file: &str, p: &Preset) -> Option<(reborn_core::br3::Import, Vec<u8>)> {
    if let Src::User(id, objs) = &p.src {
        // The listed objects of the saved document, ungrouped, without its group boxes.
        let mut imp = user_import(file, *id)?;
        let keep = crate::userpresets::pick(&imp.scene, objs);
        let all = std::mem::take(&mut imp.scene.objects);
        let mut k = 0;
        imp.sources.retain(|_| {
            k += 1;
            keep.contains(&(k - 1))
        });
        // Its lights are not among what is listed.
        imp.light_blocks.clear();
        imp.scene.objects = all.into_iter().enumerate().filter(|(i, _)| keep.contains(i)).map(|(_, o)| o).collect();
        imp.object_groups = vec![0; imp.scene.objects.len()];
        imp.scene.wire_only.clear();
        imp.scene.group_boxes = 0;
        imp.box_groups.clear();
        imp.scene.light_volumes.clear();
        let bytes = std::fs::read(crate::userpresets::scene_path(file, *id)).ok()?;
        return Some((imp, bytes));
    }
    let _ = bryce;
    let bytes = std::fs::read(&p.path).ok()?;
    let c = reborn_core::br3::Composite::parse(bytes).ok()?;
    let bytes = c.keep_objects(p.ids.0, p.ids.1);
    Some((reborn_core::br3::import(bytes.clone()).ok()?, bytes))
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
        let mut l = ObjLib { kind, files, cat: 0, presets: Vec::new(), top: 0, sel: None, framed: true, marks: Default::default(), current: None, worn: None, tray: (0, Vec::new()), bryce: bryce.to_path_buf(), shown: None, shape: 0, bumps: false, look: LOOKS[(kind == Kind::Objects) as usize].lock().ok().filter(|_| !reborn_core::envflag::flag("REBORN_LIB_LOOKNEW")).and_then(|l| l.clone()).unwrap_or_else(|| crate::matlab::Look::new(3)), own: Default::default(), things: Default::default(), terrain: None, wearing: None };
        l.read_category();
        if reborn_core::envflag::flag("REBORN_OBJLIB_DEBUG") {
            eprintln!("objlib files {:?} presets {}", l.files, l.presets.len());
        }
        Some(l)
    }

    /// Show texture `t` in the preview.
    pub fn show_texture(&mut self, t: Option<reborn_core::btexture::Texture>) -> Option<Image> {
        self.shown = t;
        texture_preview_as(self.shown.as_ref()?, self.shape, self.bumps)
    }

    /// The preview with material `m` on it, as its menu has it set.
    /// REBORN_MATLIB_BALL: always the ball, and no menu, as before.
    pub fn show_material(&mut self, m: &reborn_core::material::Material) -> Image {
        self.wearing = Some(m.clone());
        if matlib_ball() {
            return material_preview(m);
        }
        render96(&self.look.stage(m.clone(), &self.own, &mut self.terrain))
    }

    /// What the preview has in it now: the material on its shape, or the objects (`things`) by the
    /// camera of the lab.
    fn staged(&mut self) -> reborn_core::scene::Scene {
        let m = self.wearing.clone().unwrap_or_else(crate::matlab::MatLab::lab_default);
        let mut sc = self.look.stage(m, &self.own, &mut self.terrain);
        if self.kind == Kind::Objects {
            sc.objects.truncate(1);
            sc.lights.clear();
            for o in &self.things.0 {
                sc.push_object(o.clone());
            }
            sc.lights.extend(self.things.1.iter().cloned());
        }
        sc
    }

    /// The objects library's preview as it opens.
    pub fn opening(&mut self) -> Option<Image> {
        self.stage_menu().then(|| render96(&self.staged()))
    }

    fn show(&mut self, img: Option<Image>) {
        // Also over a preset's own picture (real/om2 s8: the empty stage).
        if self.worn.is_some() || self.kind == Kind::Objects && self.sel.is_some() {
            self.worn = img.clone();
        }
        self.current = img;
    }

    /// A drag in the preview by so much, `live` while the button is down; None: back as it was.
    pub fn turn(&mut self, by: Option<(i32, i32)>, live: bool) {
        match by {
            Some((dx, dy)) => crate::matlab::turn_view(&mut self.look.view, dx as f64, dy as f64),
            None => self.look.straight(),
        }
        self.keep_look();
        let sc = self.staged();
        // The selection's things in its red (real/pd2 s30 to s34).
        let sel: Vec<usize> = if self.kind == Kind::Objects { (1..sc.objects.len()).collect() } else { Vec::new() };
        self.show(Some(if live { crate::matlab::stage_wire(&sc, 96, 96, false, &sel) } else { render96(&sc) }));
    }

    /// The next time it opens it shows things the same way (real/mm3 s30: the cone on its ground).
    /// REBORN_LIB_LOOKNEW: the ball again, as before.
    fn keep_look(&self) {
        if let Ok(mut l) = LOOKS[(self.kind == Kind::Objects) as usize].lock() {
            *l = Some(self.look.clone());
        }
    }

    /// Whether a drag in the preview turns it (0x4c144a). REBORN_LIB_STILL: never, as before.
    pub fn turns(&self) -> bool {
        (self.kind == Kind::Materials && !matlib_ball() || self.stage_menu()) && !reborn_core::envflag::flag("REBORN_LIB_STILL")
    }

    /// Whether the objects' preview has the lab's menu and camera (menu 0xc9, 0x4c12f9; real/om2).
    /// REBORN_OBJLIB_STILL: a picture only, as before.
    fn stage_menu(&self) -> bool {
        self.kind == Kind::Objects && !reborn_core::envflag::flag("REBORN_OBJLIB_STILL")
    }

    /// The preview's menu.
    pub fn preview_items(&self) -> Vec<String> {
        if self.kind == Kind::Objects {
            return OBJECT_MENU.map(String::from).to_vec();
        }
        if self.kind == Kind::Materials { crate::matlab::PREVIEW_MENU.map(String::from).to_vec() } else { TEXTURE_MENU.map(String::from).to_vec() }
    }

    /// The ticks of the preview's menu.
    pub fn preview_ticks(&self) -> Vec<usize> {
        if self.kind == Kind::Materials {
            return self.look.ticks();
        }
        if self.kind == Kind::Objects {
            return self.look.neutral[0].then_some(3).into_iter().collect();
        }
        let mut t = vec![self.shape];
        t.extend(self.bumps.then_some(4));
        t
    }

    /// An item of the preview's menu.
    pub fn preview_pick(&mut self, item: &str) {
        if self.kind == Kind::Objects {
            self.look.pick(item);
            self.keep_look();
            let sc = self.staged();
            self.show(Some(render96(&sc)));
            return;
        }
        if self.kind == Kind::Materials {
            self.look.pick(item);
            self.keep_look();
            let m = self.wearing.clone().unwrap_or_else(crate::matlab::MatLab::lab_default);
            let img = Some(self.show_material(&m));
            if self.worn.is_some() {
                self.worn = img.clone();
            }
            self.current = img;
            return;
        }
        match TEXTURE_MENU.iter().position(|s| *s == item) {
            Some(4) => self.bumps ^= true,
            Some(k) => self.shape = k,
            None => return,
        }
        let img = self.shown.as_ref().and_then(|t| texture_preview_as(t, self.shape, self.bumps));
        if img.is_some() {
            if self.worn.is_some() {
                self.worn = img.clone();
            }
            self.current = img;
        }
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
        self.marks.clear();
        let Some(f) = self.files.get(self.cat).cloned() else { return };
        let over = crate::userpresets::load(&f);
        self.read_file(&self.bryce.join("Presets").join(&f), &Src::File);
        self.presets.retain(|p| !matches!(p.src, Src::File(i) if over.hidden.contains(&i)));
        for e in over.entries {
            match e {
                crate::userpresets::Entry::Add(a) => {
                    let Some(preview) = crate::userpresets::preview(&f, a.id) else { continue };
                    let path = crate::userpresets::scene_path(&f, a.id);
                    self.presets.push(Preset { src: Src::User(a.id, a.objects), path, name: a.name, desc: a.desc, ids: (0, 0), thumb: thumb(&preview, 42, 42), preview });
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
        let Ok(c) = reborn_core::br3::Composite::parse(bytes.clone()) else { return };
        let objs = c.objects();
        let mut last_desc = 0;
        // Shown in the order of the file's list of what they are (0x4c2075: C3dBaseMaterial,
        // C3dRootObjList, C3dTexture; the cells read its entries one after another, 0x4c0359):
        // Tutorial.obp starts with "Tutorial Terrain 1", "Blanket" (real/ph1), Paths.obp with
        // "Super 8 CrisCross" (real/pathlib2). Each preset keeps its preview's index (Src).
        // REBORN_PRESET_PREVORDER: preview order. REBORN_PRESET_DESCORDER: their descriptors'.
        let old = reborn_core::envflag::flag("REBORN_PRESET_DESCORDER");
        let class = match self.kind {
            Kind::Objects => "C3dRootObjList",
            Kind::Materials => "C3dBaseMaterial",
            Kind::Textures => "C3dTexture",
        };
        let main: Vec<u32> = reborn_core::br3write::Writer::new(bytes).and_then(|w| Some(w.instances().get(class)?.iter().map(|i| i.ptr).collect())).unwrap_or_default();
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
            let key = if old { d.map_or(u32::MAX, |d| d.id) } else { main.iter().position(|p| *p == o.ptr).map_or(u32::MAX, |k| k as u32) };
            order.push((key, Preset { src, path: path.to_path_buf(), name: name.unwrap_or_default(), desc, ids, thumb: thumb(&preview, 42, 42), preview }));
        }
        if !reborn_core::envflag::flag("REBORN_PRESET_PREVORDER") {
            order.sort_by_key(|(k, _)| *k);
        }
        let _ = first;
        self.presets.extend(order.into_iter().map(|(_, p)| p));
    }

    /// `measure(font, text, size)` is the text's advance and ink width, for wrapping the description.
    pub fn open(&self, bryce: &std::path::Path, measure: &dyn Fn(&str, &str, f32) -> (f32, f32)) -> Option<Form> {
        let mut f = Form::open_on(bryce, "objmatpresets.dat", &[], &[], &[], &[], [255, 255, 255, 255])?;
        f.nest("grid", "preset grid");
        f.overlay_own("preset title", self.kind.title());
        for k in 0..CELLS {
            if let Some(p) = self.presets.get(self.top + k) {
                f.pictures.push((format!("grid{k}"), p.thumb.clone()));
                f.actions.push(format!("grid{k}"));
            }
        }
        f.actions.push("preset grid".into());
        if (self.kind == Kind::Textures || self.stage_menu() || self.kind == Kind::Materials && !matlib_ball()) && !reborn_core::envflag::flag("REBORN_LIB_NOPREVMENU") {
            f.actions.push("preview options".into());
        }
        for k in self.marks.iter().filter(|&&s| self.framed && s >= self.top && s < self.top + CELLS).map(|s| s - self.top) {
            if let Some((l, t, r, b)) = f.elem_rect(&format!("grid{k}")) {
                f.boxes.push(((l - 1, t - 1, r, b), [255, 0, 0, 255]));
            }
        }
        match self.sel.and_then(|s| self.presets.get(s)) {
            Some(p) => {
                f.pictures.push(("preview image".into(), self.worn.clone().unwrap_or_else(|| p.preview.clone())));
                f.lines.push(("preset name".into(), vec![p.name.clone()], 0.0));
                // One line per font size (real/olib2, "Boolean Lesson #3": two lines 11 px apart).
                if let Some((font, size)) = f.own_style("preset description") {
                    let out = broken(&p.desc, f.wrap("preset description"), &|s| measure(&font, s, size));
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
    pub fn fired(&mut self, a: &str, up: bool, shift: bool) -> bool {
        if let Some(k) = a.strip_prefix("grid").and_then(|k| k.parse::<usize>().ok()) {
            self.sel = Some(self.top + k);
            self.framed = true;
            mark(&mut self.marks, self.top, self.sel, shift);
            return true;
        }
        if a == "preset grid" {
            mark(&mut self.marks, self.top, None, shift);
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
        self.marks = self.sel.into_iter().collect();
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

/// A click in a library's grid (Bryce 3D.exe 0x4c7370; the sky library's 0x4dab..): without Shift
/// every red frame goes first, also when the click hits no preset (real/pi3 s7: the name and the
/// picture stay). With Shift the presets from the first framed one shown down to the one hit are
/// framed (0x4c7657..0x4c76d2). Delete and Export take all the framed ones (0x4c935b, 0x4c5b16).
/// Not done: Ctrl and a click puts the library's own picture, name and description in place of the
/// preset's (0x4c78bc..0x4c7b83), without asking.
pub fn mark(marks: &mut std::collections::BTreeSet<usize>, top: usize, hit: Option<usize>, shift: bool) {
    if !shift || reborn_core::envflag::flag("REBORN_LIB_ONEPICK") {
        marks.clear();
    }
    let Some(k) = hit else { return };
    let first = marks.range(top..).next().copied().unwrap_or(k);
    marks.extend(first.min(k)..=k);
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

/// The materials library's preview: its ball wearing `m`.
pub fn material_preview(m: &reborn_core::material::Material) -> Image {
    let mut sc = preview_scene(Kind::Materials);
    if let Some(b) = sc.objects.iter_mut().find(|o| o.name == "ball") {
        b.material = m.clone();
        b.place_textures();
    }
    render96(&sc)
}
