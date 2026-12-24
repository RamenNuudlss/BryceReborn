//! Sky & Fog preset library (the triangle beside the Sky&Fog palette title): skyfogpresets.dat
//! over the presets in the user's own Presets/Sky Presets.bsk, read at runtime.
//!
//! Real capture (duck, workdata-only: real/lib/s1.png) settles:
//! - The window is 458 x 407 on white, the "skyfog title" picture at "preset title", the
//!   "preview background" and "preset grid" art, the 113 grey strip with Add / Delete / Import /
//!   Export and the cross / tick.
//! - grid0..28 hold the presets' "skyprevcimage" pictures (130 x 86) in the file's record order,
//!   shrunk to 63 x 42 (a triangle filter fits best: 2.0..2.9 mean error per cell against 3+
//!   for point sampling); grid29 lies under the scroll arrow ("scroll down", "scroll item").
//! - The cells sit at "preset grid" + gridN (the first at 25, 142).
//! - The window's corner is the top palette's + (15, 5) (duck 395, 237; oldcanyon 475, 297).
//! - A click on a cell (real/lib3, duck grid5) frames it in 1 px pure red just outside its
//!   63 x 42, shows its preview at "preview image" and its CPresetDescr name ("Psychedelic
//!   Sunset") at "preset name"; OK then gives the nano preview the preset's sky.
//! Each preset is the group of records sharing the preview's slot pointer: its C3dBaseSky,
//! C3dSunLight and the CPresetDescr naming it.
//! REBORN_SKYLIB_OFF: the triangle does nothing, as before.

use crate::form::Form;
use reborn_core::picture::Image;

pub struct Preset {
    pub src: crate::objlib::Src,
    pub name: String,
    pub desc: String,
    pub preview: Image,
    pub thumb: Image,
    pub sky: Option<Vec<u8>>,
    pub sun: Option<Vec<u8>>,
    /// The preset's high and low cloud textures (C3dTexture records): its sky record holds their
    /// pointers at 500 and 504, in the record's byte order (Sky Presets.bsk, every preset; duck's
    /// sky likewise points at its "high cloud texture" and "low cloud texture").
    pub clouds: [Option<Vec<u8>>; 2],
}

pub struct SkyLib {
    pub presets: Vec<Preset>,
    /// First preset shown (the scroll arrow pages by rows).
    pub top: usize,
    pub sel: Option<usize>,
    /// The current sky's preview (shown until a preset is picked).
    pub current: Option<Image>,
    /// The picked cell is framed (not after Add, see objlib::ObjLib::framed).
    pub framed: bool,
    /// The framed presets (Shift and a click: several).
    pub marks: std::collections::BTreeSet<usize>,
}

/// The preset file the library shows.
pub const FILE: &str = "Sky Presets.bsk";

pub const CELLS: usize = 29;

pub fn enabled() -> bool {
    !reborn_core::envflag::flag("REBORN_SKYLIB_OFF")
}

/// A library's small picture: the stored one with whole columns and rows left out, nothing blended
/// (every 96/42nd of the materials' previews, to the pixel: real/mlib s1, nb4 s7).
/// REBORN_LIB_SMOOTHTHUMBS: blended, as before.
pub fn thumb(src: &Image, w: usize, h: usize) -> Image {
    if reborn_core::envflag::flag("REBORN_LIB_SMOOTHTHUMBS") {
        return shrink(src, w, h);
    }
    Image { w, h, px: (0..w * h).map(|i| src.px[(i / w) * src.h / h * src.w + (i % w) * src.w / w]).collect() }
}

/// The sky library's: the mean of the four pixels from every 130/63rd column and 86/42nd row on
/// (real/lib s1).
fn thumb_mean(src: &Image, w: usize, h: usize) -> Image {
    if reborn_core::envflag::flag("REBORN_LIB_SMOOTHTHUMBS") {
        return shrink(src, w, h);
    }
    let at = |x: usize, y: usize| src.px[y.min(src.h - 1) * src.w + x.min(src.w - 1)];
    let px = (0..w * h).map(|i| {
        let (x, y) = ((i % w) * src.w / w, i / w * src.h / h);
        let four = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
        [0, 1, 2, 3].map(|c| (four.iter().map(|p| p[c] as u32).sum::<u32>() / 4) as u8)
    });
    Image { w, h, px: px.collect() }
}

/// Shrink with a triangle filter whose support is the scale factor (separable).
pub fn shrink(src: &Image, w: usize, h: usize) -> Image {
    let pass = |n_in: usize, n_out: usize| -> Vec<Vec<(usize, f32)>> {
        let s = n_in as f32 / n_out as f32;
        let sup = s.max(1.0);
        (0..n_out)
            .map(|o| {
                let c = (o as f32 + 0.5) * s;
                let (lo, hi) = (((c - sup).floor().max(0.0)) as usize, ((c + sup).ceil() as usize).min(n_in));
                let mut ws: Vec<(usize, f32)> = (lo..hi).map(|i| (i, (1.0 - ((i as f32 + 0.5 - c) / sup).abs()).max(0.0))).filter(|p| p.1 > 0.0).collect();
                let t: f32 = ws.iter().map(|p| p.1).sum();
                ws.iter_mut().for_each(|p| p.1 /= t.max(1e-6));
                ws
            })
            .collect()
    };
    let (wx, wy) = (pass(src.w, w), pass(src.h, h));
    let mut mid = vec![[0f32; 3]; w * src.h];
    for y in 0..src.h {
        for (x, ws) in wx.iter().enumerate() {
            let mut a = [0f32; 3];
            for &(i, k) in ws {
                let p = src.px[y * src.w + i];
                for c in 0..3 {
                    a[c] += p[c] as f32 * k;
                }
            }
            mid[y * w + x] = a;
        }
    }
    let mut px = vec![[0u8; 4]; w * h];
    for (y, ws) in wy.iter().enumerate() {
        for x in 0..w {
            let mut a = [0f32; 3];
            for &(i, k) in ws {
                let p = mid[i * w + x];
                for c in 0..3 {
                    a[c] += p[c] * k;
                }
            }
            px[y * w + x] = [a[0].round().clamp(0.0, 255.0) as u8, a[1].round().clamp(0.0, 255.0) as u8, a[2].round().clamp(0.0, 255.0) as u8, 255];
        }
    }
    Image { w, h, px }
}

/// The current sky as the library's big preview shows it: 130 x 86, a level view of the
/// horizon with a grey ball below it (the presets' own previews: horizon at mid height, the
/// ball's centre 14 px under it, about 13 px across). The view faces 315 degrees round from
/// -z (fitted: duck's preview 41 -> 3.7 mean error over 0..345, oldcanyon 16.5 -> 12.4).
/// REBORN_SKYLIB_PREV=fov,dist,below,radius,height,grey,yaw overrides the fit.
pub fn sky_preview(scene: &reborn_core::scene::Scene) -> Image {
    sky_preview_sized(scene, 130, 86)
}

/// As sky_preview at another size (Add Preset's 96 x 96 "preset preview", real/ladd).
pub fn sky_preview_sized(scene: &reborn_core::scene::Scene, w: usize, h: usize) -> Image {
    use reborn_core::glam::{Mat3, Vec3};
    use reborn_core::scene::{Camera, Object, Shape, Xform};
    // Real Bryce's own preview world (gdb, oldcanyon with the library open: skyprobe2.sh,
    // skylib2/labdump.bin): the lab world's object list holds a plane (vtable 0x62a170) at y 0, a
    // ball (0x62aec0) with m2 = 0.2 I at (0, 0.8, 0), a sun, the lab camera and the scene's own
    // sky. The render context has the lab's eye (3.25, 1.25, -3.25) looking level along (-0.7071,
    // 0, 0.7071), image-plane half sizes giving 48 degrees across the 130 pixels (32.8 down the
    // 86), corner sampling with the antialiasing sweep (context byte +1 = 1).
    // REBORN_SKYLIB_FITPREV keeps the fitted view below.
    if !reborn_core::envflag::flag("REBORN_SKYLIB_FITPREV") && !reborn_core::envflag::flag("REBORN_SKYLIB_PREV") {
        let mut sc = scene.clone();
        sc.objects.clear();
        sc.lights.clear();
        // The world's plane does not show: both real previews have sky and haze below the horizon
        // (with the lab floor, duck 0.00 -> 69.86). REBORN_SKYLIB_FLOOR adds it.
        if reborn_core::envflag::flag("REBORN_SKYLIB_FLOOR") {
            sc.objects.push(Object { csg: None, name: "floor".into(), shape: Shape::Plane { y: 0.0 }, material: crate::matlab::MatLab::lab_floor(), xform: Xform::from_world(Mat3::IDENTITY, Vec3::ZERO), light_box: false, unrendered: false, wire: None });
        }
        sc.objects.push(Object { csg: None, name: "ball".into(), shape: Shape::Sphere { center: Vec3::ZERO, radius: 1.0 }, material: crate::matlab::MatLab::lab_default(), xform: Xform::from_world(Mat3::from_diagonal(Vec3::splat(0.2)), Vec3::new(0.0, 0.8, 0.0)), light_box: false, unrendered: false, wire: None });
        let vfov = 2.0 * ((24.0f32).to_radians().tan() * h as f32 / w as f32).atan();
        sc.camera = Camera::look(Vec3::new(3.25, 1.25, -3.25), Vec3::new(0.0, 1.25, 0.0), vfov.to_degrees());
        // A sky with Link Sun to View (flag 0x200) keeps its sun in camera space, so here it follows
        // the preview camera (br3.rs bakes it with the scene camera's frame at import). Real duck,
        // whose sky is linked: real's preview camera is the same as oldcanyon's (skylib3/labdump.bin),
        // yet its sky matches ours only with the sun turned with the camera (preview error 54.72 ->
        // 0.00). REBORN_SKYLIB_WORLDSUN keeps the world sun.
        if scene.sky.flags & 0x200 != 0 && !reborn_core::envflag::flag("REBORN_SKYLIB_WORLDSUN") {
            let frame = |c: &Camera| {
                let f = (c.target - c.position).normalize();
                let r = c.up.unwrap_or(Vec3::Y).cross(f).normalize();
                (r, f.cross(r), f)
            };
            let (r0, u0, f0) = frame(&scene.camera);
            let v = Vec3::new(scene.sky.sun_dir.dot(r0), scene.sky.sun_dir.dot(u0), scene.sky.sun_dir.dot(f0));
            let (r1, u1, f1) = frame(&sc.camera);
            sc.sky.sun_dir = (r1 * v.x + u1 * v.y + f1 * v.z).normalize();
        }
        sc.sample_corner = true;
        sc.jitter_grid = false;
        let rgb = sc.render(&reborn_core::render::RenderSettings { width: w, height: h, aa: 1, max_depth: 2 });
        return Image { w, h, px: rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() };
    }
    let k: Vec<f32> = std::env::var("REBORN_SKYLIB_PREV").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
    let g = |i: usize, d: f32| k.get(i).copied().unwrap_or(d);
    let (fov, dist, below, radius, camh, grey) = (g(0, 40.0), g(1, 10.0), g(2, 1.25), g(3, 0.55), g(4, 0.0), g(5, 0.7));
    let mut sc = scene.clone();
    sc.objects.clear();
    sc.lights.clear();
    let eye = Vec3::new(0.0, camh, 0.0);
    let yaw = g(6, 315.0).to_radians();
    let fwd = Vec3::new(-yaw.sin(), 0.0, -yaw.cos());
    sc.objects.push(Object { csg: None, name: "ball".into(), shape: Shape::Sphere { center: Vec3::ZERO, radius: 1.0 }, material: reborn_core::material::Material::matte(Vec3::splat(grey)), xform: Xform::from_world(Mat3::from_diagonal(Vec3::splat(radius)), eye + fwd * dist + Vec3::new(0.0, -below, 0.0)), light_box: false, unrendered: false, wire: None });
    sc.camera = Camera::look(eye, eye + fwd, fov);
    let rgb = sc.render(&reborn_core::render::RenderSettings { width: w, height: h, aa: 1, max_depth: 2 });
    Image { w, h, px: rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() }
}

/// The scene's sky with a preset's sky and sun records in place of its own: the scene file
/// re-read with the two records swapped (same sizes only) and imported. The preset's cloud
/// textures are not carried over; the scene's own stay.
pub fn apply(scene: &std::path::Path, p: &Preset) -> Option<reborn_core::sky::Sky> {
    apply_bytes(std::fs::read(scene).ok()?, p).map(|(sky, _)| sky)
}

/// `apply` on a document's bytes (the open document as the app holds it, saved or not).
/// Also gives the document's bytes with the preset's records in place (same sizes: every
/// offset stays), for the app to keep as its document.
pub fn apply_bytes(mut bytes: Vec<u8>, p: &Preset) -> Option<(reborn_core::sky::Sky, Vec<u8>)> {
    let c = reborn_core::br3::Composite::parse(bytes.clone()).ok()?;
    let mut done = false;
    for o in c.objects() {
        let new = match o.class.as_str() {
            "C3dBaseSky" => p.sky.as_ref(),
            "C3dSunLight" => p.sun.as_ref(),
            _ => None,
        };
        if let (Some(new), Some((off, len))) = (new, c.block_range(o.id)) {
            if reborn_core::envflag::flag("REBORN_SKYLIB_LOG") {
                eprintln!("sky preset {:?}: {} {} bytes in the document, {} in the preset, chained {}", p.name, o.class, len, new.len(), c.is_chained(o.id));
            }
            if new.len() == len && !c.is_chained(o.id) {
                // The record keeps its own name and pointer words (cloud textures, its tracks):
                // real Bryce's save of File > New + "Simple Black Background"
                // (real/skynew3/probe_sky.br3) has the preset's values everywhere else, and there
                // the document's (sky: name 8..36, pointers 500..680; sun: 688..696, 884..896) or
                // a value of its session (sky 864, kept as the document's here).
                // REBORN_SKYLIB_WHOLEREC: the preset's record whole, as before.
                let keep: &[(usize, usize, bool)] = if reborn_core::envflag::flag("REBORN_SKYLIB_WHOLEREC") {
                    &[]
                } else if o.class == "C3dBaseSky" {
                    &[(8, 36, false), (500, 680, true), (864, 868, true)]
                } else {
                    &[(688, 696, true), (884, 896, true)]
                };
                let old = bytes[off..off + len].to_vec();
                let swap = reborn_core::br3::record_le(&o.class, &old) != reborn_core::br3::record_le(&o.class, new);
                bytes[off..off + len].copy_from_slice(new);
                for &(a, b, words) in keep {
                    let mut v = old[a..b].to_vec();
                    if words && swap {
                        for w in v.chunks_mut(4) {
                            w.reverse();
                        }
                    }
                    bytes[off + a..off + b].copy_from_slice(&v);
                }
                done = true;
            }
        }
        // The preset's cloud textures in place of the document's: Bryce's previews of Fall
        // Weddings and Abisko Winter Dusk show their own cloud patterns, which ours kept from the
        // document (29 and 37 levels off). REBORN_SKYLIB_NOCLOUDTEX: the document's, as before.
        let k = match o.name.as_str() {
            "high cloud texture" => 0,
            "low cloud texture" => 1,
            _ => continue,
        };
        if o.class != "C3dTexture" || reborn_core::envflag::flag("REBORN_SKYLIB_NOCLOUDTEX") {
            continue;
        }
        if let (Some(new), Some((off, len))) = (p.clouds[k].as_ref(), c.block_range(o.id)) {
            if new.len() == len && !c.is_chained(o.id) {
                bytes[off..off + len].copy_from_slice(new);
            }
        }
    }
    done.then_some(())?;
    // The single-key sky and sun tracks take the preset's values, as real Bryce writes them
    // (br3::set_single_keys_from_records): a new document's tracks otherwise put its own sky
    // back when the saved file is opened. REBORN_SKYLIB_NOKEYS: tracks left as they were.
    if !reborn_core::envflag::flag("REBORN_SKYLIB_NOKEYS") {
        reborn_core::br3::set_single_keys_from_records(&mut bytes);
    }
    // The preset's own values, not the document's sky tracks over them (br3::SKY_RECORD_ONLY).
    // REBORN_SKYLIB_TRACKS: tracks applied, as before.
    let rec_only = !reborn_core::envflag::flag("REBORN_SKYLIB_TRACKS");
    reborn_core::br3::SKY_RECORD_ONLY.store(rec_only, std::sync::atomic::Ordering::Relaxed);
    let sky = reborn_core::br3::import(bytes.clone()).ok().map(|i| i.scene.sky);
    reborn_core::br3::SKY_RECORD_ONLY.store(false, std::sync::atomic::Ordering::Relaxed);
    sky.map(|s| (s, bytes))
}

/// The first preset shown after a click on the scroll arrow (`up`: its upper half while both
/// arrows show).
pub fn scroll(top: usize, n: usize, up: bool) -> usize {
        // One preset per click (real/limp3: seven clicks on the down arrow move the first cell
        // from preset 0 to 7, the grid shifting along its rows). With both arrows shown the
        // upper half goes back (assumed). REBORN_LIB_ROWSCROLL: a row of six, the old guess.
    let step = if reborn_core::envflag::flag("REBORN_LIB_ROWSCROLL") { 6 } else { 1 };
    let both = top > 0 && top + CELLS < n;
    if (up && both) || top + CELLS >= n {
        if step == 6 && top + CELLS >= n && !both {
            return 0;
        }
        return top.saturating_sub(step);
    }
    top + step
}

impl SkyLib {
    pub fn load(bryce: &std::path::Path) -> Option<SkyLib> {
        let bytes = std::fs::read(bryce.join("Presets").join(FILE)).ok()?;
        let mut presets = parse(bytes, crate::objlib::Src::File)?;
        let over = crate::userpresets::load(FILE);
        presets.retain(|p| !matches!(p.src, crate::objlib::Src::File(i) if over.hidden.contains(&i)));
        for e in over.entries {
            match e {
                crate::userpresets::Entry::Add(a) => {
                    let Some(preview) = crate::userpresets::preview(FILE, a.id) else { continue };
                    presets.push(Preset { src: crate::objlib::Src::User(a.id, a.objects), name: a.name, desc: a.desc, thumb: thumb_mean(&preview, 63, 42), preview, sky: None, sun: None, clouds: [None, None] });
                }
                crate::userpresets::Entry::Imp(id, hidden) => {
                    let Some(more) = std::fs::read(crate::userpresets::import_path(FILE, id)).ok().and_then(|b| parse(b, |i| crate::objlib::Src::Imp(id, i))) else { continue };
                    presets.extend(more.into_iter().filter(|p| !matches!(p.src, crate::objlib::Src::Imp(_, i) if hidden.contains(&i))));
                }
            }
        }
        Some(SkyLib { presets, top: 0, sel: None, current: None, framed: true, marks: Default::default() })
    }
}

/// The presets of a .bsk file, in record order; `src` names each by its index.
fn parse(bytes: Vec<u8>, src: impl Fn(usize) -> crate::objlib::Src) -> Option<Vec<Preset>> {
    {
        // (one block: the composite's borrows end with it)
        let c = reborn_core::br3::Composite::parse(bytes).ok()?;
        let objs = c.objects();
        let mut presets = Vec::new();
        for o in objs.iter().filter(|o| o.class == "skyprevcimage") {
            let Some(preview) = reborn_core::picture::decode_rle2(&o.data, 130, 86) else { continue };
            let same = |class: &str| objs.iter().find(|r| r.class == class && r.ptr == o.ptr);
            // The name, and from byte 64 the description, both to their zero.
            let text = |from: usize| {
                let d = same("CPresetDescr").and_then(|d| d.data.get(from..)).unwrap_or(&[]);
                d.iter().take_while(|&&b| b != 0).map(|&b| b as char).collect::<String>().trim_end().to_string()
            };
            let preview = Image { w: preview.w, h: preview.h, px: preview.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() };
            presets.push(Preset {
                src: src(presets.len()),
                name: text(0),
                desc: text(64),
                thumb: thumb_mean(&preview, 63, 42),
                preview,
                sky: same("C3dBaseSky").map(|r| r.data.clone()),
                sun: same("C3dSunLight").map(|r| r.data.clone()),
                clouds: {
                    let sky = same("C3dBaseSky");
                    let tex = |at: usize| -> Option<Vec<u8>> {
                        let d = &sky?.data;
                        let w: [u8; 4] = d.get(at..at + 4)?.try_into().ok()?;
                        let (le, be) = (u32::from_le_bytes(w), u32::from_be_bytes(w));
                        objs.iter().find(|t| t.class == "C3dTexture" && (t.ptr == le || t.ptr == be)).map(|t| t.data.clone())
                    };
                    [tex(500), tex(504)]
                },
            });
        }
        Some(presets)
    }
}

impl SkyLib {
    pub fn open(&self, bryce: &std::path::Path, measure: &dyn Fn(&str, &str, f32) -> (f32, f32)) -> Option<Form> {
        let mut f = Form::open_on(bryce, "skyfogpresets.dat", &[], &[], &[], &[], [255, 255, 255, 255])?;
        f.nest("grid", "preset grid");
        f.overlay_own("preset title", "skyfog title");
        for k in 0..CELLS {
            if let Some(p) = self.presets.get(self.top + k) {
                f.pictures.push((format!("grid{k}"), p.thumb.clone()));
                f.actions.push(format!("grid{k}"));
            }
        }
        // The picked cell: a 1 px pure red frame just outside it (real/lib3: duck, grid5).
        f.actions.push("preset grid".into());
        for k in self.marks.iter().filter(|&&s| self.framed && s >= self.top && s < self.top + CELLS).map(|s| s - self.top) {
            if let Some((l, t, r, b)) = f.elem_rect(&format!("grid{k}")) {
                f.boxes.push(((l - 1, t - 1, r, b), [255, 0, 0, 255]));
            }
        }
        if let Some(p) = self.sel.and_then(|s| self.presets.get(s)) {
            f.pictures.push(("preview image".into(), p.preview.clone()));
            f.lines.push(("preset name".into(), vec![p.name.clone()], 0.0));
            if let Some((font, size)) = f.own_style("preset description") {
                let out = crate::objlib::broken(&p.desc, f.wrap("preset description"), &|s| measure(&font, s, size));
                f.lines.push(("preset description".into(), out, size));
            }
        } else if let Some(i) = &self.current {
            f.pictures.push(("preview image".into(), i.clone()));
        }
        // The strip's buttons: their "normal" faces (Add, Delete, Import, Export).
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

    /// A click on a cell or the scroll arrow; true when the window needs rebuilding.
    pub fn fired(&mut self, a: &str, up: bool, shift: bool) -> bool {
        if let Some(k) = a.strip_prefix("grid").and_then(|k| k.parse::<usize>().ok()) {
            self.sel = Some(self.top + k);
            self.framed = true;
            crate::objlib::mark(&mut self.marks, self.top, self.sel, shift);
            return true;
        }
        if a == "preset grid" {
            crate::objlib::mark(&mut self.marks, self.top, None, shift);
            return true;
        }
        if a == "scroll item" {
            self.top = scroll(self.top, self.presets.len(), up);
            return true;
        }
        false
    }
}
