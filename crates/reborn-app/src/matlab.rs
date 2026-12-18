//! The Materials Lab (Objects ▸ Edit Material…). Its art and layout come from the user's own
//! Data/materialcomposer.dat and colorpicker.dat at runtime; only the placement of the element
//! groups (measured on the original, docs/ui.md) is written down here.

use reborn_core::glam::{Mat3, Vec3};
use reborn_core::material::{Material, Texture};
use reborn_core::picture::Image;
use reborn_core::render::RenderSettings;
use reborn_core::ui::{blit, UiFile};

pub const LAB_W: i32 = 640;
pub const LAB_H: i32 = 480;

/// Colour channels, top to bottom: diffuse, ambient, specular, specular halo, transparent, volume.
/// Value channels: diffusion, ambience, specularity, metallicity, bump height, transparency,
/// reflection, refraction.

// Element-group origins inside the 640×480 lab (child rects in the .dat are relative to these).
const GRID_TOP: (i32, i32) = (295, 121); // colour rows
const COLOR_ROW_Y: [i32; 6] = [0, 18, 36, 55, 73, 91];
const GRID_BOTTOM: (i32, i32) = (150, 235); // value rows
const VALUE_ROW_Y: [i32; 7] = [8, 27, 45, 64, 82, 113, 132];
/// The surface/volume knob beside "SURFACE" (37×37 "surface pre" / "volume pre" art).
const VOLUME_KNOB: (i32, i32) = (183, 126);
const SLIDERS: (i32, i32) = (108, 245);
const SLIDER_Y: [i32; 8] = [0, 18, 36, 54, 72, 104, 122, 140];
const PREVIEW: (i32, i32) = (40, 72);
/// Top of the embedded time controls (timecontrols.dat) in the lab, fitted to the oldcanyon capture.
const TIME_Y: i32 = 406;
/// Origin of timecontrols.dat's elements in the lab: its "key" (423, 46) lands on the real
/// capture's yellow key (screen rows 731..738) and "guide working" (guideline y + 1) on the
/// green screen rows 716..719, with the lab at screen (320, 272) at 1280×1024. The clock text
/// keeps its own fit at TIME_Y.
const TC_Y: i32 = 413;
const OK: (i32, i32, i32, i32) = (605, 451, 627, 473);
const CANCEL: (i32, i32, i32, i32) = (568, 451, 590, 473);

/// A texture slot (A–D): a Bryce procedural or a picture.
#[derive(Clone)]
pub enum Slot {
    Proc(reborn_core::material::TexRef),
    Pict(std::sync::Arc<reborn_core::picture::PictTexture>, reborn_core::material::TexSpace),
}

impl Slot {
    fn same(&self, o: &Slot) -> bool {
        match (self, o) {
            // Two records of one texture are one slot: real oldcanyon's Terrain 5 keeps its bump
            // channel's "WAVE60" in a record of its own beside the colour channels' "WAVE60" (same
            // name and placement), and real's lab shows a single tray A with Bump Height on A
            // (real/labp). REBORN_LAB_SLOTPTR: one slot per record.
            (Slot::Proc(a), Slot::Proc(b)) => {
                std::sync::Arc::ptr_eq(&a.0, &b.0)
                    || (!reborn_core::envflag::flag("REBORN_LAB_SLOTPTR")
                        && !a.0.name.is_empty()
                        && a.0.name == b.0.name
                        && a.0.mapping.mode == b.0.mapping.mode
                        && a.0.mapping.scale == b.0.mapping.scale
                        && a.0.mapping.offset == b.0.mapping.offset
                        && a.0.mapping.quat == b.0.mapping.quat)
            }
            (Slot::Pict(a, _), Slot::Pict(b, _)) => std::sync::Arc::ptr_eq(a, b),
            _ => false,
        }
    }
    fn proc(&self) -> Option<reborn_core::material::TexRef> {
        match self {
            Slot::Proc(t) => Some(t.clone()),
            _ => None,
        }
    }
}

// Tray layout inside the lab: tray k at TRAYS + (1, 98 k); thumbnails 44×44. ("tray 0" is at
// (11, 3) in the "tray area" at (447, 39): (458, 42).)
const TRAYS: (i32, i32) = (457, 42);
const TRAY_STEP: i32 = 98;
const THUMBS: [i32; 3] = [17, 65, 114];
const THUMB_Y: i32 = 23;
const GRID_COL_X: [i32; 4] = [30, 49, 68, 87];

pub enum LabResult {
    None,
    Redraw,
    Ok,
    Cancel,
}

pub struct MatLab {
    ui: UiFile,
    picker: UiFile,
    background: Image,
    pub colors: [Vec3; 6],
    /// Percentages as Bryce shows them.
    pub values: [f32; 12],
    /// The values as opened: channels left alone keep the original material's settings.
    values0: [f32; 12],
    /// Volume material mode (values 8..12: base density, edge softness, fuzzy factor, quality).
    pub volume: bool,
    preview: Option<Image>,
    /// Slider being dragged: (index, start x, start value).
    drag: Option<(usize, i32, f32)>,
    /// Colour picker open for channel i at lab position (x, y).
    picking: Option<(usize, i32, i32)>,
    base: Material,
    /// Texture slots A–D and which slot drives each colour / value channel.
    slots: Vec<Slot>,
    color_src: [Option<usize>; 6],
    value_src: [Option<usize>; 8],
    value_src0: [Option<usize>; 8],
    thumbs: Vec<[Image; 3]>,
    /// Options popup in the lab: (kind, slot, items, x, y).
    pub menu: Option<(String, usize, Vec<String>, i32, i32)>,
    /// Typed value for slider i (double-click a slider).
    pub typing: Option<(usize, String)>,
    last_slider: Option<(usize, std::time::Instant)>,
    /// Asks the app for an editor on slot k: (k, deep).
    pub request: Option<(usize, bool)>,
    /// Textures to choose from in a tray's name popup: (name, texture, noise tables).
    pub library: Vec<(String, reborn_core::material::TexRef)>,
    /// Preview shape: 0 sphere, 1 cube, 2 flat.
    pub preview_shape: usize,
    /// The selected object's shape, for the "Current Selection" preview (preview_shape 3).
    pub sel_shape: Option<reborn_core::scene::Shape>,
    /// The selected object's world extents (x, y, z), for its proportions in that preview.
    pub sel_size: Vec3,
    /// Numeric colour dialog (double-click a colour dot) for channel i.
    pub colordlg: Option<(usize, crate::colordlg::ColorDialog)>,
    last_dot: Option<(usize, std::time::Instant)>,
    bryce: std::path::PathBuf,
    /// timecontrols.dat: the guide, scrubber, key and clock drawn in the lab.
    time: Option<TimeControls>,
    /// Animation duration and current time, for the guide (the workspace's time guide rule).
    pub guide: (f32, f64),
}

/// The time controls embedded at the bottom of the labs and editors (timecontrols.dat), placed at
/// (ox, top) with its elements at their own rects.
pub struct TimeControls {
    ui: UiFile,
    /// The clock text (txel "smpte"): font, size, argb, flags, rect.
    smpte: Option<(String, f32, u32, u32, [i32; 4])>,
}

impl TimeControls {
    pub fn load(data: &std::path::Path) -> Option<TimeControls> {
        let ui = UiFile::load(&data.join("timecontrols.dat")).ok()?;
        let smpte = (|| {
            let (_, style, flags) = ui.texts.get("smpte")?;
            let st = ui.styles.get(style)?;
            let e = ui.elements.iter().find(|e| e.name == "smpte")?;
            Some((st.font.clone(), st.size, st.argb, *flags, [e.rect.left, e.rect.top, e.rect.right, e.rect.bottom]))
        })();
        Some(TimeControls { ui, smpte })
    }

    /// The guide as the workspace guide draws it (main.rs time_guide), fitted on the real
    /// oldcanyon lab and terrain editor captures: time at up to 100 px/s from the "guideline"
    /// rect's left (20, 30, 600 wide); "guide working" from 0 to the duration at y + 1; white
    /// ticks at alpha 127 every 25 px over its 5 rows (measured: 45, 70, ... 595); the scrubber
    /// 16 px before the current time at its element's y 29 (exact on the capture); with `key`,
    /// the yellow "key" icon at its element (423, 46).
    pub fn draw_guide(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, top: i32, (dur, now): (f32, f64), key: bool) {
        let t = &self.ui;
        let (gl, gt, len) = (20, 30, 600);
        let sc = if dur > 0.0 { (len as f32 / dur).min(100.0) } else { 100.0 };
        let end = gl + ((dur.max(0.0) * sc) as i32).min(len);
        if let Some(g) = img_of(t, "guide working").filter(|g| g.w > 0 && g.h > 0 && end > gl) {
            let tw = (end - gl) as usize;
            let tile = Image { w: tw, h: g.h, px: (0..tw * g.h).map(|i| g.px[(i / tw) * g.w + (i % tw) % g.w]).collect() };
            reborn_core::ui::blit_k(px, w, h, &tile, ox + gl, top + gt + 1, reborn_core::ui::OPAQUE, false);
        }
        let tick = Image { w: 1, h: 5, px: vec![[255, 255, 255, 127]; 5] };
        for c in (25..len).step_by(25) {
            reborn_core::ui::blit_k(px, w, h, &tick, ox + gl + c, top + gt, 256, true);
        }
        if let Some(i) = img_of(t, "scrubber") {
            reborn_core::ui::blit_k(px, w, h, i, ox + gl + (now as f32 * sc) as i32 - 16, top + 29, 256, true);
        }
        if key {
            if let Some(i) = img_of(t, "key") {
                reborn_core::ui::blit_k(px, w, h, i, ox + 423, top + 46, 256, true);
            }
        }
    }

    /// The clock: txel "smpte" (helvetica 12, grey 165) in its rect (490, 45, 557, 58),
    /// left-aligned like the workspace's time readout whatever the txel flags say (real lab
    /// capture: the text starts at x 490); `txel_flags` keeps the txel's own alignment.
    /// False when the font is missing.
    pub fn draw_clock(&self, px: &mut [[u8; 4]], ox: i32, top: i32, s: &str, txel_flags: bool, ftext: &dyn Fn(&mut [[u8; 4]], [i32; 4], &str, &str, f32, u32, u32) -> bool) -> bool {
        self.smpte.as_ref().is_some_and(|(font, size, argb, flags, r)| ftext(px, [ox + r[0], top + r[1], ox + r[2], top + r[3]], s, font, *size, *argb, if txel_flags { *flags } else { *flags & !0xa0 }))
    }
}

fn img_of<'a>(ui: &'a UiFile, name: &str) -> Option<&'a Image> {
    ui.images.get(name).map(|a| a.as_ref())
}

impl MatLab {
    pub fn open(bryce: &std::path::Path, m: &Material) -> Option<MatLab> {
        let data = bryce.join("Data");
        let ui = UiFile::load(&data.join("materialcomposer.dat")).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        let picker = UiFile::load(&data.join("colorpicker.dat")).unwrap_or_else(|_| UiFile::empty());
        let mut bg = Image { w: LAB_W as usize, h: LAB_H as usize, px: vec![[0, 0, 0, 255]; (LAB_W * LAB_H) as usize] };
        // Top bar, middle panel, texture trays, time controls, value/optics panel.
        for (name, x, y) in [("time controls top", 0, 0), ("time controls middle", 0, 40), ("time controls bottom", 0, 413), ("tray area", 447, 39), ("standard back", GRID_BOTTOM.0, GRID_BOTTOM.1)] {
            if let Some(i) = img_of(&ui, name) {
                // Panel art is opaque: its alpha is a mask used elsewhere (the trays' cut-outs).
                let opaque = Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() };
                // Copied exactly: two alpha blends (here and onto the screen) each floor 255/256,
                // which left the lab 2 levels darker than the real one everywhere.
                reborn_core::ui::blit_k(&mut bg.px, bg.w, bg.h, &opaque, x, y, reborn_core::ui::OPAQUE, false);
            }
        }
        let solid = match &m.texture {
            Texture::Solid(c) => *c,
            Texture::Bryce { fallback, .. } => *fallback,
            _ => Vec3::splat(0.5),
        };
        let vol = m.volume.as_ref().map_or(Vec3::ONE, |v| v.color);
        let refl = if m.fresnel { m.min_reflect } else { m.reflection };
        let bump = m.bump.as_ref().map_or(0.0, |b| b.amount / 0.15);
        // The record's own values when imported (oldcanyon's bump 0.271 shows as 27.1 in Bryce;
        // the render bump amount does not convert back). REBORN_LAB_DERIVED uses the render values.
        let lab = m.lab.filter(|_| !reborn_core::envflag::flag("REBORN_LAB_DERIVED"));
        let lab_v = |i: usize, d: f32| lab.map_or(d, |l| l[i]) * 100.0;
        // Distinct textures of the material, in Bryce's channel order, become slots A–D.
        let mut slots: Vec<Slot> = Vec::new();
        let mut slot_of = |sl: Option<Slot>| -> Option<usize> {
            let sl = sl?;
            if let Some(k) = slots.iter().position(|x| x.same(&sl)) {
                return Some(k);
            }
            (slots.len() < 4).then(|| {
                slots.push(sl);
                slots.len() - 1
            })
        };
        let p = |t: &Option<reborn_core::material::TexRef>| t.clone().map(Slot::Proc);
        let diffuse = match &m.texture {
            Texture::Bryce { tex, perm, space, .. } => Some(Slot::Proc((tex.clone(), perm.clone(), *space))),
            Texture::Picture { pict, space } => Some(Slot::Pict(pict.clone(), *space)),
            _ => None,
        };
        let ambient = p(&m.ambient_tex).or_else(|| m.ambient_pict.clone().map(|(a, b)| Slot::Pict(a, b)));
        let color_src = [slot_of(diffuse), slot_of(ambient), None, None, None, slot_of(m.volume.as_ref().and_then(|v| p(&v.color_tex)))];
        let value_src = [
            slot_of(p(&m.diff_val)),
            slot_of(p(&m.amb_val)),
            slot_of(p(&m.spec_val)),
            None,
            slot_of(m.bump.as_ref().and_then(|b| p(&b.tex))),
            slot_of(p(&m.trans_tex)),
            slot_of(p(&m.refl_val)),
            None,
        ];
        let thumbs = slots.iter().map(thumbnails).collect();
        let mut lab = MatLab {
            slots,
            color_src,
            value_src,
            thumbs,
            ui,
            picker,
            background: bg,
            // Specular halo: the record's colour at 468 (kept as spec_exp; oldcanyon's 0.804 grey).
            colors: [solid, m.ambient_color.unwrap_or(solid), m.specular_color, m.spec_exp.filter(|_| !reborn_core::envflag::flag("REBORN_LAB_OLDHALO")).unwrap_or(Vec3::ONE), m.trans_color, vol],
            values0: [0.0; 12],
            value_src0: [None; 8],
            values: [
                lab_v(0, m.diffuse),
                lab_v(1, m.ambient),
                lab_v(2, m.specular),
                lab_v(3, m.metallic),
                lab_v(4, bump),
                lab_v(5, m.transparency),
                lab_v(6, refl),
                m.ior * 100.0,
                m.volume.as_ref().map_or(50.0, |v| v.base * 100.0),
                50.0,
                50.0,
                50.0,
            ],
            volume: m.volume.is_some(),
            preview: None,
            drag: None,
            picking: None,
            base: m.clone(),
            colordlg: None,
            menu: None,
            typing: None,
            last_slider: None,
            request: None,
            library: Vec::new(),
            preview_shape: 0,
            sel_shape: None,
            sel_size: Vec3::ONE,
            last_dot: None,
            bryce: bryce.to_path_buf(),
            time: TimeControls::load(&data),
            guide: (0.0, 0.0),
        };
        lab.values0 = lab.values;
        lab.value_src0 = lab.value_src;
        lab.update_preview();
        Some(lab)
    }

    /// The material as edited (textures and volume settings carried over from the original).
    pub fn material(&self) -> Material {
        let mut m = self.base.clone();
        let v = |i: usize| self.values[i] / 100.0;
        match &mut m.texture {
            Texture::Solid(c) => *c = self.colors[0],
            Texture::Bryce { fallback, .. } => *fallback = self.colors[0],
            _ => {}
        }
        // Texture assignments from the grid.
        let slot = |k: Option<usize>| k.and_then(|k| self.slots.get(k));
        match slot(self.color_src[0]) {
            Some(Slot::Proc((tex, perm, space))) => m.texture = Texture::Bryce { tex: tex.clone(), perm: perm.clone(), fallback: self.colors[0], space: *space },
            Some(Slot::Pict(pict, space)) => m.texture = Texture::Picture { pict: pict.clone(), space: *space },
            None => {
                if matches!(m.texture, Texture::Bryce { .. } | Texture::Picture { .. }) {
                    m.texture = Texture::Solid(self.colors[0]);
                }
            }
        }
        m.ambient_tex = slot(self.color_src[1]).and_then(|s| s.proc());
        m.ambient_pict = match slot(self.color_src[1]) {
            Some(Slot::Pict(a, b)) => Some((a.clone(), *b)),
            _ => None,
        };
        if let Some(v) = &mut m.volume {
            v.color_tex = slot(self.color_src[5]).and_then(|s| s.proc());
        }
        m.diff_val = slot(self.value_src[0]).and_then(|s| s.proc());
        m.amb_val = slot(self.value_src[1]).and_then(|s| s.proc());
        m.spec_val = slot(self.value_src[2]).and_then(|s| s.proc());
        m.trans_tex = slot(self.value_src[5]).and_then(|s| s.proc());
        m.refl_val = slot(self.value_src[6]).and_then(|s| s.proc());
        let bump_tex = slot(self.value_src[4]).and_then(|s| s.proc());
        if self.volume {
            let base = (self.values[8] / 100.0).max(0.001);
            match &mut m.volume {
                Some(v) => v.base = base,
                None => m.volume = Some(reborn_core::material::Volume { color_fade: 1.0, base, color: self.colors[5], density_tex: None, color_tex: None, exact: None }),
            }
        } else {
            m.volume = None;
        }
        m.ambient_color = Some(self.colors[1]);
        m.specular_color = self.colors[2];
        m.trans_color = self.colors[4];
        if let Some(vol) = &mut m.volume {
            vol.color = self.colors[5];
        }
        let (base, ch) = (&self.base, |i: usize| self.values[i] != self.values0[i]);
        m.diffuse = if ch(0) { v(0) } else { base.diffuse };
        m.ambient = if ch(1) { v(1) } else { base.ambient };
        m.specular = if ch(2) { v(2) } else { base.specular };
        m.metallic = if ch(3) { v(3).min(1.0) } else { base.metallic };
        let bump = v(4);
        if !ch(4) && self.value_src[4] == self.value_src0[4] {
            m.bump = base.bump.clone();
        } else if bump > 0.01 {
            let amount = if bump_tex.is_some() { bump * 0.3 } else { (bump * 0.15).min(0.6) };
            m.bump = Some(reborn_core::material::Bump { amount, scale: 1.0, tex: bump_tex, exact: false, mix: None, cube_local: None, mix_off: [false; 2] });
        } else {
            m.bump = None;
        }
        if !ch(5) && !ch(6) && !ch(7) {
            (m.transparency, m.ior, m.fresnel, m.reflection, m.min_reflect) = (base.transparency, base.ior, base.fresnel, base.reflection, base.min_reflect);
            return m;
        }
        m.transparency = v(5).clamp(0.0, 1.0);
        m.ior = v(7).max(0.01);
        let refl = v(6).clamp(0.0, 1.0);
        m.fresnel = m.transparency > 0.0 && m.ior > 1.0;
        if m.fresnel {
            m.min_reflect = refl;
            m.reflection = 1.0;
        } else {
            m.reflection = refl;
            m.min_reflect = 0.0;
        }
        m
    }

    /// The lab world's own sky (C3dBaseSky 0x233f0a0 in labp/labdump.bin, real Bryce), as the
    /// exact Bryce dome: flags 0x3e000083 (mode 3, Soft; no clouds, sun not linked), base colour
    /// (record 368, memory +0x1d8) (0.2, 0.2, 1.0), horizon, cirrus, haze and fog colours white,
    /// haze amount 0.4 (record 456, memory +0x238), shadow 0.1 (record 416), haze-path scale
    /// (record 0x110, memory +0x168) 36.1328, sun sizes / halo / tint the record defaults
    /// (1, 4, 1, 5, 2.5 and 1, 1), no stars. Slot pairing in docs/re-notes/lab-preview.md.
    /// Used by the lab's Current Selection preview and the Materials library preview.
    pub fn lab_sky(sky: &mut reborn_core::sky::Sky) {
        use reborn_core::sky::{BryceDome, SkyMode};
        sky.bryce = Some(BryceDome {
            mode: SkyMode::Soft,
            sky_color: Vec3::new(0.2, 0.2, 1.0),
            horizon_color: Vec3::ONE,
            haze_amount: 0.4,
            cloud_color: Vec3::ONE,
            flags: 0x3e00_0083,
            scale: 36.132_812_5,
            sizes: [1.0, 4.0, 1.0, 5.0, 2.5],
            stars: (0, 0, 0),
            tint_k: (1.0, 1.0),
        });
        sky.bryce_clouds = None;
        sky.flags = 0x3e00_0083;
        sky.haze_color = Vec3::ONE;
        sky.fog_color = Vec3::ONE;
        sky.fog_density = 0.0;
        sky.fog_density_raw = 0.0;
        sky.diffuse_floor = 0.1;
        // The lab sun's colour (1, 1, 1) at the sky set-up's sun intensity 287/255 (0x5901e0, as
        // br3.rs applies to scene suns): the real library preview's lit floor 151 =
        // (0.499 · 1.1255 · cos 45° + 0.1965) · 255. REBORN_LAB_SUN1 keeps intensity 1.
        if !reborn_core::envflag::flag("REBORN_LAB_SUN1") {
            sky.sun_color = Vec3::splat(287.0 / 255.0);
        }
        // Ambient colour (record 424, memory +0x210) white at intensity 1.0 (record 436, memory
        // +0x220, the scene sky's 1.0 sits there too); fill rule as br3.rs reads flags (no 0x100).
        // REBORN_LAB_PRESETAMB keeps the preset ambient.
        if !reborn_core::envflag::flag("REBORN_LAB_PRESETAMB") {
            sky.ambient = Vec3::ONE;
            sky.exact_fill = true;
        }
        sky.cloud_cover = 0.0;
        sky.night = 0.0;
    }

    /// The lab world's floor material (C3dBaseMaterial 0x23145e8, the lab plane's +0x88c, in
    /// labp/labdump.bin): colour blocks 0x2c apart in record order from +0x178 (diffuse colour
    /// 0.499 grey, ambient / specular colours white, spec exp 0.8, transparency colour white),
    /// then values 0x1c apart from +0x254 (diffusion 1.0, ambience 0.1965, the rest 0).
    pub fn lab_floor() -> Material {
        Self::lab_floor_coloured(0.499)
    }

    fn lab_floor_coloured(grey: f32) -> Material {
        let mut m = Material::matte(Vec3::splat(grey));
        m.diffuse = 1.0;
        m.ambient = 0.1965;
        m.ambient_color = Some(Vec3::ONE);
        m.specular = 0.0;
        m
    }

    /// Bryce's default material, which new objects and a selected group open with: the floor's
    /// values with a diffuse colour of 127/255 (0.49803924 as the float read from labgrp/labdump.bin,
    /// material 0x22b3f58 +0x178; the floor's is 0.499). The group preview's terrain walls were a level
    /// brighter than real at 0.499 (preview error 0.14 -> 0.00).
    /// REBORN_DEFMAT_499 keeps the floor's 0.499.
    pub fn lab_default() -> Material {
        let c = if !reborn_core::envflag::flag("REBORN_DEFMAT_499") { 127.0 / 255.0 } else { 0.499 };
        Self::lab_floor_coloured(c)
    }

    /// Bryce's preview: the material on a sphere over a grey floor under a blue sky.
    pub fn update_preview(&mut self) {
        use reborn_core::scene::{Camera, Object, Shape, Xform};
        let mut sc = reborn_core::presets::classic();
        sc.objects.clear();
        sc.lights.clear();
        sc.objects.push(Object { csg: None, name: "floor".into(), shape: Shape::Plane { y: 0.0 }, material: Material::matte(Vec3::splat(0.55)), xform: Xform::from_world(Mat3::IDENTITY, Vec3::ZERO), light_box: false, wire: None });
        let mut mat = self.material();
        // Preview shape (down-arrow popup): sphere, cube or a flat square.
        let (shape, ps) = match self.preview_shape {
            1 => (Shape::Cube { min: Vec3::splat(-0.5), max: Vec3::splat(0.5) }, reborn_core::material::ParamShape::Cube),
            2 => (Shape::Square, reborn_core::material::ParamShape::Plane),
            // Current Selection (the first item of the lab's "preview options" menu): the selected
            // object's own shape in the preview's unit box (real Bryce, oldcanyon: the terrain).
            // A terrain is parameterised as the scene import does (br3.rs: anything but a sphere,
            // cube, cylinder, cone, plane or disc is Other). As Cube its bump took the cube rule
            // (material.rs bumped_normal: negative faces bump the inward normal), flipping the tilt
            // where the terrain's normal points mostly along -x, -y or -z. Real (real/labn, labt:
            // oldcanyon terrain 5, lab point (1.94925, 0.78192, -0.35275)): texture bump vector
            // (0.000567, -0.000690, -0.093345), ours the same; shading normal before the bump
            // (0.4457, 0.1612, -0.8805), ours the same; after it (0.9279, 0.3522, -0.1221), ours was
            // (0.256, 0.088, -0.963). REBORN_LAB_SELCUBE: Cube as before.
            3 if self.sel_shape.is_some() => {
                let ps = if matches!(self.sel_shape, Some(Shape::Terrain(_))) && !reborn_core::envflag::flag("REBORN_LAB_SELCUBE") {
                    reborn_core::material::ParamShape::Other
                } else {
                    reborn_core::material::ParamShape::Cube
                };
                (self.sel_shape.clone().unwrap(), ps)
            }
            _ => (Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, reborn_core::material::ParamShape::Sphere),
        };
        let sel = self.preview_shape == 3 && self.sel_shape.is_some();
        // A selected terrain: the lab's own copy of it, read from real Bryce (oldcanyon, terrain
        // record 116 selected, scale 128 x 15.18 and rotated; labp/labdump.bin): a C3dHeightField
        // 0x177afb0 in the lab's object list (0x22b5ac0 +0x17c) with m2 = diag(6, 1.5, 6), no
        // rotation, t2 = (0, 0.91, 0); heightfields use m2/t2 directly (br3.rs import). It is
        // seen by the lab's dumped camera, (3.25, 1.25, -3.25) level toward the y axis, 48°
        // (docs/re-notes/lab-preview.md). REBORN_LAB_FITSEL keeps the earlier fitted view.
        let lab_terrain = sel && matches!(self.sel_shape, Some(Shape::Terrain(_))) && !reborn_core::envflag::flag("REBORN_LAB_FITSEL");
        // A selected sphere, and the plain sphere preview: the lab's own sphere. Real Bryce,
        // arrangingobjectscompleted with the Beach Ball selected (labball/labdump.bin): the lab's
        // selection slot (list 0x22b5ac0 +0x17c) holds the lab sphere 0x2332870 itself, m2 =
        // 1.25 I, t2 = (0, 1.26, 0), and the preview shows the ball's material on it under the
        // same camera, sky and floor. REBORN_LAB_FITSPHERE keeps the fitted view.
        // A selected mesh shows the same lab sphere: duck with a new Create-palette stone selected
        // (labstone/labdump.bin, sel.png shows the red stone): the slot holds the lab sphere
        // 0x2332870, m2 = 1.25 I at (0, 1.26, 0). Our pyramids are meshes too, though real shows
        // its upright disk for one (labpyr/). REBORN_LAB_FITMESH keeps the fitted view for meshes.
        // A pyramid (our mesh marked C3dPyramid) is shown like a cone, below.
        let pyramid = matches!(&self.sel_shape, Some(Shape::Mesh(m)) if m.primitive == Some("C3dPyramid")) && !reborn_core::envflag::flag("REBORN_LAB_PYRMESH");
        let mesh_sel = sel && !pyramid && matches!(self.sel_shape, Some(Shape::Mesh(_))) && !reborn_core::envflag::flag("REBORN_LAB_FITMESH");
        let lab_sphere = !reborn_core::envflag::flag("REBORN_LAB_FITSPHERE")
            && ((sel && matches!(self.sel_shape, Some(Shape::Sphere { .. }))) || mesh_sel || (!sel && !matches!(self.preview_shape, 1 | 2)));
        // A selected cylinder: the lab's own unit cylinder at the sphere's placement. Real Bryce,
        // duck with a new Create-palette cylinder selected (labcyl/labdump.bin): the selection
        // slot holds a cylinder (vtable 0x628940) with identity m1, m2 = 1.25 I, t2 = (0, 1.26,
        // 0), not the selection's own size. REBORN_LAB_FITCYL keeps the fitted view.
        let lab_cyl = sel && matches!(self.sel_shape, Some(Shape::Cylinder)) && !reborn_core::envflag::flag("REBORN_LAB_FITCYL");
        // A selected cube: likewise (duck, a new cube selected; labcube2/labdump.bin): a cube
        // (vtable 0x628528), identity m1, m2 = 2.5 I on Bryce's ±0.5 cube, t2 = (0, 1.26, 0).
        // REBORN_LAB_FITCUBE keeps the fitted view.
        let lab_cube = sel && matches!(self.sel_shape, Some(Shape::Cube { .. })) && !reborn_core::envflag::flag("REBORN_LAB_FITCUBE");
        let lab_cyl = lab_cyl || lab_cube;
        // A selected cone: real Bryce shows no cone. Duck with a new cone selected (labcone/, the
        // capture shows the red cone selected): the slot holds a C3dCircle (vtable 0x627eb0, a
        // disk) with m2 rows (1.25, 0, 0), (0, 0, -1), (0, 1.25, 0) at (0, 1.26, 0): a disk of
        // radius 1.25 standing in the xy plane (the preview ellipse is 0.71 as wide as tall, the
        // lab camera's 45° view of a circle). The sun (1, 1, 0) lies in its plane, so it is lit by
        // ambient only and comes out dark. REBORN_LAB_FITCONE keeps the fitted view.
        // A selected pyramid: the same upright C3dCircle (labpyr/: m2 rows (1.25, 0, 0), (0, 0, -1),
        // (0, 1.25, 0) at (0, 1.26, 0)). REBORN_LAB_PYRMESH shows it as a mesh (the lab sphere).
        let lab_cone = sel && (matches!(self.sel_shape, Some(Shape::Cone)) || pyramid) && !reborn_core::envflag::flag("REBORN_LAB_FITCONE");
        // A selected torus: a torus standing in the xy plane. Duck with a new torus selected
        // (labtorus/): the slot holds a C3dTorusType, m2 rows (0.3125, 0, 0), (0, 0, -0.375),
        // (0, 0.3125, 0) at (0, 1.25, 0), and its world box is x ±1.25, y 0..2.5, z ±0.375
        // (object +0x898): outer radius 1.25 in the plane, tube half-thickness 0.375 across it.
        // Ours: ring 1.5, tube 0.5 (br3.rs import scale), so the matrix is 2 m2.
        // REBORN_LAB_FITTORUS keeps the fitted view.
        let lab_torus = sel && matches!(self.sel_shape, Some(Shape::Torus { .. })) && !reborn_core::envflag::flag("REBORN_LAB_FITTORUS");
        let lab_world = lab_terrain || lab_sphere || lab_cyl || lab_cone || lab_torus;
        let (shape, ps) = if lab_torus {
            (Shape::Torus { ring: 1.5, tube: 0.5 }, reborn_core::material::ParamShape::Cube)
        } else if lab_cone {
            (Shape::Disk, reborn_core::material::ParamShape::Plane)
        } else if lab_sphere {
            (Shape::Sphere { center: Vec3::ZERO, radius: 0.5 }, reborn_core::material::ParamShape::Sphere)
        } else if lab_cube {
            (Shape::Cube { min: Vec3::splat(-0.5), max: Vec3::splat(0.5) }, reborn_core::material::ParamShape::Cube)
        } else if lab_cyl {
            (Shape::Cylinder, reborn_core::material::ParamShape::Cylinder)
        } else {
            (shape, ps)
        };
        let m = if lab_torus {
            Mat3::from_cols(Vec3::new(0.625, 0.0, 0.0), Vec3::new(0.0, 0.0, -0.75), Vec3::new(0.0, 0.625, 0.0))
        } else if lab_cone {
            // Our disk is radius 0.5 in local xz: x -> world x, z -> world y, both 2.5.
            Mat3::from_cols(Vec3::new(2.5, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 2.5, 0.0))
        } else if lab_terrain {
            Mat3::from_diagonal(Vec3::new(6.0, 1.5, 6.0))
        } else if lab_sphere || lab_cyl {
            Mat3::from_diagonal(Vec3::splat(2.5))
        } else if sel && !reborn_core::envflag::flag("REBORN_LAB_UNITSEL") {
            // Its own proportions, the largest side 2 wide (real oldcanyon preview: the flat,
            // wide terrain with its grassy valley floor). REBORN_LAB_UNITSEL squashes it into
            // the unit box instead.
            Mat3::from_diagonal(self.sel_size / self.sel_size.max_element().max(1e-6) * 2.0)
        } else if self.preview_shape == 2 { Mat3::from_rotation_x(std::f32::consts::FRAC_PI_2) * Mat3::from_diagonal(Vec3::splat(2.0)) } else { Mat3::from_diagonal(Vec3::splat(2.0)) };
        // Standing on the floor: the selection's base at y 0, the unit shapes centred at y 1.
        let centre = if lab_torus { Vec3::new(0.0, 1.25, 0.0) } else if lab_terrain { Vec3::new(0.0, 0.91, 0.0) } else if lab_sphere || lab_cyl || lab_cone { Vec3::new(0.0, 1.26, 0.0) } else if sel { Vec3::new(0.0, m.y_axis.y * 0.5, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
        mat.place_textures(m, centre, Vec3::splat(-1.0), Vec3::splat(1.0), ps);
        sc.objects.push(Object { csg: None, name: "ball".into(), shape, material: mat, xform: Xform::from_world(m, centre), light_box: false, wire: None });
        // Preview sky: fitted to the real oldcanyon lab capture, a flat deep blue (29, 69, 203)
        // that only brightens in the last rows above the horizon (60, 118, 230) .. (97, 157, 221).
        // REBORN_LAB_PALESKY keeps the earlier pale gradient.
        if reborn_core::envflag::flag("REBORN_LAB_PALESKY") {
            sc.sky.zenith = Vec3::new(0.05, 0.25, 0.85);
            sc.sky.horizon = Vec3::new(0.85, 0.9, 1.0);
        } else {
            sc.sky.zenith = Vec3::new(0.01, 0.12, 0.72);
            sc.sky.horizon = Vec3::new(0.35, 0.6, 0.95);
        }
        sc.sky.haze_density = 0.0;
        sc.sky.cloud_cover = 0.0;
        sc.sky.bryce = None;
        sc.sky.bryce_clouds = None;
        sc.sky.night = 0.0;
        // Sun from the upper left, in front of the object (the real oldcanyon preview lights the
        // terrain's left faces); the preset's sun sat behind it and left low-ambience materials
        // black. REBORN_LAB_BACKSUN keeps it.
        if !reborn_core::envflag::flag("REBORN_LAB_BACKSUN") {
            sc.sky.sun_dir = Vec3::new(-0.5, 0.6, 0.6).normalize();
        }
        // Current Selection is seen almost level from close in front, so the object fills the
        // frame and the horizon sits just under the middle (real oldcanyon preview: ridge tops at
        // ~45 % height, terrain down to the bottom edge). Fitted on oldcanyon (height 0.33 of
        // the 2-wide box); taller selections step back in proportion. The unit shapes are seen
        // from above.
        let (pos, at) = if lab_world {
            (Vec3::new(3.25, 1.25, -3.25), Vec3::new(0.0, 1.25, 0.0))
        } else if sel {
            let h = m.y_axis.y;
            let back = (h / 0.33).max(1.0);
            (Vec3::new(0.0, 0.73 * h, 1.5 * back), Vec3::new(0.0, 0.6 * h, 0.0))
        } else {
            (Vec3::new(0.0, 1.9, 3.4), Vec3::new(0.0, 1.0, 0.0))
        };
        sc.camera = Camera::look(pos, at, if lab_world { 48.0 } else { 45.0 });
        if lab_world {
            // The lab's sun as dumped (sky +0x348, white): the library preview uses the same.
            sc.sky.sun_dir = Vec3::new(1.0, 1.0, 0.0).normalize();
            sc.sky.sun_color = Vec3::ONE;
            if !reborn_core::envflag::flag("REBORN_LAB_FLATSKY") {
                Self::lab_sky(&mut sc.sky);
                // The lab's own floor (REBORN_LAB_OLDFLOOR keeps the fitted 0.55 matte).
                if !reborn_core::envflag::flag("REBORN_LAB_OLDFLOOR") {
                    sc.objects[0].material = Self::lab_floor();
                }
            }
        }
        // The preview's one sample per pixel goes through the pixel's corner, as a document with
        // sample word 1 does (render.rs). Against nine real captures (cube, sphere, cylinder, cone,
        // torus, pyramid, no selection, group, oldcanyon terrain) the preview error with the centre
        // was 0.67 1.39 1.39 0.70 1.13 0.70 0.99 1.73 2.96, with the corner 0.35 0.35 0.49 0.15
        // 0.23 0.15 0.34 1.23 0.44: every curved face had led real's by about half a pixel.
        // REBORN_LAB_SAMPLE=centre: the centre.
        sc.sample_corner = std::env::var("REBORN_LAB_SAMPLE").map_or(true, |v| v != "centre");
        sc.jitter_grid = false;
        let rs = RenderSettings { width: 96, height: 96, aa: 1, max_depth: 4 };
        // Drawn by Bryce's adaptive renderer (Scene::adaptive_render): gdb on real's lab render
        // (labprobe9.sh, labgrp3/) samples pixel corners on a four-pixel lattice, splits cells
        // that differ and ends with quarter-pixel antialiasing samples. Preview error, every pixel
        // traced -> adaptive: sphere 0.35 -> 0.00, cone 0.15 -> 0.00, pyramid 0.15 -> 0.00, torus
        // 0.23 -> 0.02, no selection 0.34 -> 0.03, cylinder 0.49 -> 0.09, group 1.23 -> 0.14,
        // oldcanyon terrain 0.44 -> 0.14, cube 0.35 -> 0.28. REBORN_LAB_FULLRENDER traces every pixel.
        let rgb = if !reborn_core::envflag::flag("REBORN_LAB_FULLRENDER") { sc.adaptive_render(&rs) } else { sc.render(&rs) };
        self.preview = Some(Image { w: 96, h: 96, px: rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect() });
    }

    fn color_dot(i: usize) -> (i32, i32) {
        (GRID_TOP.0 + 2, GRID_TOP.1 + COLOR_ROW_Y[i] + 5)
    }

    /// Visible value rows: (value index, slider y offset, label drawn over the panel art).
    fn rows(&self) -> Vec<(usize, i32, Option<&'static str>)> {
        if self.volume {
            // The density/edge/fuzziness/quality slider rects of materialcomposer.dat.
            vec![(0, 0, None), (1, 18, None), (2, 36, None), (8, 68, Some("BASE DENSITY")), (9, 86, Some("EDGE SOFTNESS")), (10, 104, Some("FUZZY FACTOR")), (11, 122, Some("QUALITY/SPEED"))]
        } else {
            (0..8).map(|i| (i, SLIDER_Y[i], None)).collect()
        }
    }

    fn row_rect(&self, i: usize) -> (i32, i32, i32, i32) {
        let y = self.rows().into_iter().find(|r| r.0 == i).map_or(0, |r| r.1);
        (SLIDERS.0, SLIDERS.1 + y, SLIDERS.0 + 95, SLIDERS.1 + y + 18)
    }

    fn picker_rect(&self) -> Option<(i32, i32, i32, i32, &Image)> {
        let (_, x, y) = self.picking?;
        let img = img_of(&self.picker, "color picker image")?;
        let x0 = (x - img.w as i32 / 2).clamp(0, LAB_W - img.w as i32);
        let y0 = (y + 10).min(LAB_H - img.h as i32);
        Some((x0, y0, x0 + img.w as i32, y0 + img.h as i32, img))
    }

    /// Draw the lab into a w×h buffer at (ox, oy).
    /// A text element's font, size, colour and layout flags from materialcomposer.dat (txel +
    /// fost); text elements without a style of their own use helvetica 12, grey 164 (the tray name and
    /// mapping mode in the real oldcanyon capture).
    fn text_style(&self, elem: &str) -> (String, f32, u32, u32) {
        let Some((_, style, flags)) = self.ui.texts.get(elem) else { return ("helvetica".into(), 12.0, 0xffa4a4a4, 0) };
        match self.ui.styles.get(style) {
            Some(st) => (st.font.clone(), st.size, st.argb, *flags),
            None => ("helvetica".into(), 12.0, 0xffa4a4a4, *flags),
        }
    }

    /// `ftext(px, [left, top, right, bottom], text, font, size, argb, flags)` draws with Bryce's
    /// outline fonts (false when the font is missing; the bitmap `text` is used then).
    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4]), ftext: &dyn Fn(&mut [[u8; 4]], [i32; 4], &str, &str, f32, u32, u32) -> bool) {
        let styled = |px: &mut [[u8; 4]], elem: &str, r: [i32; 4], s: &str| {
            let (font, size, argb, flags) = self.text_style(elem);
            !reborn_core::envflag::flag("REBORN_LAB_BITMAPTEXT") && ftext(px, r, s, &font, size, argb, flags)
        };
        reborn_core::ui::blit_k(px, w, h, &self.background, ox, oy, reborn_core::ui::OPAQUE, false);
        // The preview shows the render's own bytes: our render of the cube preview gives 50 and 151
        // on its two faces, as real's capture (real/labcube2) does, but blending it at alpha 255
        // moved each a level toward the art below (49, 150). REBORN_LAB_BLENDPREVIEW blends again.
        if let Some(p) = &self.preview {
            if reborn_core::envflag::flag("REBORN_LAB_BLENDPREVIEW") {
                blit(px, w, h, p, ox + PREVIEW.0, oy + PREVIEW.1);
            } else {
                reborn_core::ui::blit_k(px, w, h, p, ox + PREVIEW.0, oy + PREVIEW.1, reborn_core::ui::OPAQUE, false);
            }
        }
        // Scale sliders over the slot columns ("scale slider1..4", the 20×59 "blue scale bar" at
        // x 325 + 19k): in the real oldcanyon capture slot A's bar shows with its top at lab
        // y 82, cut off at row 113 by the grid art (an exact fit). Its position did not change
        // with WAVE60's scale patched to 0.1, 0.75 and 1.0 (real captures), so what drives it is
        // not known; it is drawn there for every slot that holds a texture.
        // REBORN_LAB_NOSCALEBARS leaves them out.
        if let Some(bar) = img_of(&self.ui, "blue scale bar").filter(|_| !reborn_core::envflag::flag("REBORN_LAB_NOSCALEBARS")) {
            let rows = (113 - 82).min(bar.h as i32).max(0) as usize;
            let cut = Image { w: bar.w, h: rows, px: bar.px[..rows * bar.w].to_vec() };
            for k in 0..self.slots.len().min(4) {
                reborn_core::ui::blit_k(px, w, h, &cut, ox + 325 + 19 * k as i32, oy + 82, 256, true);
            }
        }
        fn put(px: &mut [[u8; 4]], w: usize, h: usize, x: i32, y: i32, c: [u8; 4]) {
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                px[y as usize * w + x as usize] = c;
            }
        }
        // Colour dots: the channel colour through the lab's "color dot" mask (16×12, its alpha
        // the shape and its grey the shading); a texture-driven channel shows black (real Bryce,
        // oldcanyon: diffuse and ambient from slot A). REBORN_LAB_FLATDOT draws flat ellipses.
        let mask = img_of(&self.ui, "color dot").filter(|_| !reborn_core::envflag::flag("REBORN_LAB_FLATDOT"));
        for (i, c) in self.colors.iter().enumerate() {
            let (x, y) = Self::color_dot(i);
            let c = if self.color_src[i].is_some() && mask.is_some() { Vec3::ZERO } else { *c };
            let rgb = [(c.x.clamp(0.0, 1.0) * 255.0) as u8, (c.y.clamp(0.0, 1.0) * 255.0) as u8, (c.z.clamp(0.0, 1.0) * 255.0) as u8, 255];
            if let Some(m) = mask {
                let dot = Image { w: m.w, h: m.h, px: m.px.iter().map(|p| [(rgb[0] as u32 * p[0] as u32 / 255) as u8, (rgb[1] as u32 * p[1] as u32 / 255) as u8, (rgb[2] as u32 * p[2] as u32 / 255) as u8, p[3]]).collect() };
                blit(px, w, h, &dot, ox + x, oy + y);
                continue;
            }
            for dy in 0..12 {
                for dx in 0..16 {
                    let (u, v) = ((dx as f32 - 7.5) / 8.0, (dy as f32 - 5.5) / 6.0);
                    if u * u + v * v <= 1.0 {
                        put(px, w, h, ox + x + dx, oy + y + dy, rgb);
                    }
                }
            }
        }
        // Value bars: the visible right-hand part of the side bar grows with the value.
        if self.volume {
            // Volume mode: the surface knob shows the volume picture and the optics rows go dark.
            if let Some(i) = img_of(&self.ui, "volume pre") {
                blit(px, w, h, i, ox + VOLUME_KNOB.0, oy + VOLUME_KNOB.1);
            }
            for y in (oy + SLIDERS.1 + 66)..(oy + SLIDERS.1 + 160).min(h as i32) {
                for x in (ox + SLIDERS.0)..(ox + SLIDERS.0 + 195).min(w as i32) {
                    let p = &mut px[y as usize * w + x as usize];
                    *p = [p[0] / 3, p[1] / 3, p[2] / 3, 255];
                }
            }
        }
        for (i, ry, label) in self.rows() {
            let (x0, y0) = (SLIDERS.0, SLIDERS.1 + ry);
            if let Some(l) = label {
                text(px, ox + x0 + 100, oy + y0 + 6, l, [230, 230, 230, 255]);
            }
            let bar = img_of(&self.ui, if i >= 5 { "green side bar" } else if self.values[i] < 0.0 { "neg orange side bar" } else { "orange side bar" });
            if let Some(b) = bar {
                // Refraction runs 0..300 (its 100 shows about a third of the bar in real Bryce).
                let full = if i == 7 && !reborn_core::envflag::flag("REBORN_LAB_REFR100") { 300.0 } else { 100.0 };
                let frac = (self.values[i].abs() / full).clamp(0.0, 1.0);
                let vis = (12.0 + (b.w as f32 - 12.0) * frac) as i32;
                let skip = b.w as i32 - vis;
                // The bar slides out from under the value box: its first `vis` columns (the
                // rounded cap first) show, ending at the box (real Bryce, oldcanyon Materials Lab:
                // 0 shows just the cap, 100 the whole bar). REBORN_LAB_OLDBAR shows the last columns.
                let from = if reborn_core::envflag::flag("REBORN_LAB_OLDBAR") { skip.max(0) as usize } else { 0 };
                let part = Image { w: vis.max(0) as usize, h: b.h, px: (0..b.h).flat_map(|y| (from..from + vis.max(0) as usize).map(move |x| (y, x))).map(|(y, x)| b.px[y * b.w + x]).collect() };
                blit(px, w, h, &part, ox + x0 + skip.max(0), oy + y0);
            }
            let v = self.values[i];
            // Shown from the stored fraction widened to double, then × 100: a new sphere's ambience
            // 0.1965 (f32 0.19650000334) shows 19.7 on real Bryce (real/matgrid), where the f32
            // product 19.6499996 rounded down to 19.6. REBORN_LAB_F32TEXT: the f32 product, as before.
            let v = if reborn_core::envflag::flag("REBORN_LAB_F32TEXT") { v as f64 } else { (v / 100.0) as f64 * 100.0 };
            let s = if (v - v.round()).abs() < 0.05 { format!("{}", v.round() as i32) } else { format!("{v:.1}") };
            // "slider text" (60, 3, 92, 18) in the row: helvetica 12, white, centred.
            let (l, t, r, b) = self.lab_el("slider text");
            if !styled(px, "slider text", [ox + x0 + l, oy + y0 + t, ox + x0 + r, oy + y0 + b], &s) {
                let tx = ox + x0 + 92 - s.len() as i32 * 7;
                text(px, tx, oy + y0 + 6, &s, [255, 255, 255, 255]);
            }
        }
        // Value rows driven by their own value show the blue dot in the first column.
        if let Some(d) = img_of(&self.ui, "grid dot 1") {
            for (i, ry) in VALUE_ROW_Y.into_iter().enumerate() {
                if self.value_src[i].is_some() {
                    continue;
                }
                blit(px, w, h, d, ox + GRID_BOTTOM.0 + 148, oy + GRID_BOTTOM.1 + ry + 2);
            }
        }
        // Texture trays: tray art, then colour / alpha / bump thumbnails and the slot letter.
        if let Some(tray) = img_of(&self.ui, "tray") {
            for (k, th) in self.thumbs.iter().enumerate() {
                // One px in from TRAYS (as tray_el): the capture's tray art and thumbnails sit at 457 + 1.
                let (tx, ty) = (ox + TRAYS.0 + 1, oy + TRAYS.1 + TRAY_STEP * k as i32);
                blit(px, w, h, tray, tx, ty);
                for (j, im) in th.iter().enumerate() {
                    blit(px, w, h, im, tx + THUMBS[j], ty + THUMB_Y);
                }
                let name = match &self.slots[k] {
                    Slot::Proc((t, _, _)) if !t.name.is_empty() => t.name.clone(),
                    Slot::Proc(_) => "Texture".into(),
                    Slot::Pict(..) => "Picture".into(),
                };
                let (l, t, r, b) = self.tray_el(k, "tray name");
                if !styled(px, "tray name", [ox + l, oy + t, ox + r, oy + b], &name) {
                    text(px, tx + 48, ty + 9, &name, [230, 230, 230, 255]);
                }
                // The slot's kind lights its button: "tray texture sel" on T for a procedural
                // texture, "tray pict sel" on P for a picture (the real oldcanyon capture shows
                // WAVE60's T lit). REBORN_LAB_NOKINDSEL leaves both unlit.
                if !reborn_core::envflag::flag("REBORN_LAB_NOKINDSEL") {
                    let el = if matches!(self.slots[k], Slot::Pict(..)) { "tray pict sel" } else { "tray texture sel" };
                    if let Some(i) = img_of(&self.ui, el) {
                        let (l, t, _, _) = self.tray_el(k, el);
                        blit(px, w, h, i, ox + l, oy + t);
                    }
                }
                // The mapping mode, named from the lab's ixtx list ("Object Space", "World Space", ...).
                if let Slot::Proc((t, _, _)) = &self.slots[k] {
                    let names = self.ui.help.values().find(|v| v.iter().any(|l| l == "World Space"));
                    if let Some(m) = names.and_then(|v| v.get(t.mapping.mode.max(0) as usize)) {
                        let (l, t, r, b) = self.tray_el(k, "tray mapping mode");
                        styled(px, "tray mapping mode", [ox + l, oy + t, ox + r, oy + b], m);
                    }
                }
            }
        }
        // The tray well's shadow: "tray area mask" over the area and the trays in it, each pixel
        // moved toward the mask's colour by its alpha (0 inside the rounded well, the rim and
        // outside it up to 255). Drawn after the trays: on the real oldcanyon capture the tray
        // tops darken by exactly (1 - a/255), e.g. 126 -> 79 at a = 94.
        // REBORN_LAB_FLATTRAYAREA leaves it out.
        if let Some(m) = img_of(&self.ui, "tray area mask").filter(|_| !reborn_core::envflag::flag("REBORN_LAB_FLATTRAYAREA")) {
            let (mx, my) = (ox + 447, oy + 39);
            for yy in 0..m.h as i32 {
                for xx in 0..m.w as i32 {
                    let q = m.px[yy as usize * m.w + xx as usize];
                    let (sx, sy) = (mx + xx, my + yy);
                    if q[3] == 0 || sx < 0 || sy < 0 || sx as usize >= w || sy as usize >= h {
                        continue;
                    }
                    let a = q[3] as u32;
                    let d = &mut px[sy as usize * w + sx as usize];
                    for c in 0..3 {
                        d[c] = ((d[c] as u32 * (255 - a) + q[c] as u32 * a + 127) / 255) as u8;
                    }
                }
            }
        }
        // Grid dots for texture-driven channels (column of the slot letter).
        // Slot A's dots are the blue "grid dot 1" in the real lab (oldcanyon); REBORN_LAB_DOT6
        // restores the green one.
        if let Some(d) = img_of(&self.ui, if reborn_core::envflag::flag("REBORN_LAB_DOT6") { "grid dot 6" } else { "grid dot 1" }) {
            for (i, src) in self.color_src.iter().enumerate() {
                if let Some(k) = src {
                    blit(px, w, h, d, ox + GRID_TOP.0 + GRID_COL_X[*k], oy + GRID_TOP.1 + COLOR_ROW_Y[i] + 3);
                }
            }
            for (i, src) in self.value_src.iter().enumerate().take(7) {
                if let Some(k) = src {
                    blit(px, w, h, d, ox + GRID_BOTTOM.0 + 144 + GRID_COL_X[*k] - 30 + 30, oy + GRID_BOTTOM.1 + VALUE_ROW_Y[i] + 2);
                }
            }
        }
        // Time guide, scrubber, key and clock (TimeControls) at TC_Y. The key icon is shown as
        // in the real lab capture; what hides it is not known. REBORN_LAB_NOGUIDE leaves the
        // guide, scrubber and key out; REBORN_LAB_OLDCLOCK keeps the earlier clock fit (centred,
        // TIME_Y).
        if let Some(tc) = &self.time {
            if !reborn_core::envflag::flag("REBORN_LAB_NOGUIDE") {
                tc.draw_guide(px, w, h, ox, oy + TC_Y, self.guide, true);
            }
            let old = reborn_core::envflag::flag("REBORN_LAB_OLDCLOCK");
            if reborn_core::envflag::flag("REBORN_LAB_BITMAPTEXT") || !tc.draw_clock(px, ox, oy + if old { TIME_Y } else { TC_Y }, "00:00:00.00", old, ftext) {
                text(px, ox + 498, oy + 452, "00:00:00.00", [230, 230, 230, 255]);
            }
        }
        // Refraction text: the medium Bryce names for the index.
        let medium = match self.values[7].round() as i32 {
            100 => "Air",
            133 => "Water",
            150..=152 => "Glass",
            242 => "Diamond",
            _ => "",
        };
        // "refraction text" (168, 153, 250, 168) from the value grid's corner.
        let (l, t, r, b) = self.lab_el("refraction text");
        let (gx, gy) = (ox + GRID_BOTTOM.0, oy + GRID_BOTTOM.1);
        if !styled(px, "refraction text", [gx + l, gy + t, gx + r, gy + b], medium) {
            text(px, ox + 359 - medium.len() as i32 * 7 / 2, oy + 392, medium, [200, 200, 200, 255]);
        }
        if let Some((x0, y0, _, _, img)) = self.picker_rect() {
            blit(px, w, h, img, ox + x0, oy + y0);
        }
        if let Some((i, t)) = &self.typing {
            // Typed value field ("text edit popup") over the slider.
            let r = self.row_rect(*i);
            let (x0, y0) = (ox + r.0, oy + r.1);
            for y in y0.max(0)..(y0 + 18).min(h as i32) {
                for x in x0.max(0)..(x0 + 64).min(w as i32) {
                    px[y as usize * w + x as usize] = if y == y0 || y == y0 + 17 || x == x0 || x == x0 + 63 { [0, 0, 0, 255] } else { [255, 255, 255, 255] };
                }
            }
            text(px, x0 + 3, y0 + 5, &format!("{t}_"), [0, 0, 0, 255]);
        }
        if let Some((_, _, items, x, y)) = &self.menu {
            let mw = items.iter().map(|s| s.len()).max().unwrap_or(4) as i32 * 8 + 12;
            let mh = items.len() as i32 * 12 + 6;
            for yy in (oy + y).max(0)..(oy + y + mh).min(h as i32) {
                for xx in (ox + x).max(0)..(ox + x + mw).min(w as i32) {
                    let edge = yy == oy + y || xx == ox + x || yy == oy + y + mh - 1 || xx == ox + x + mw - 1;
                    px[yy as usize * w + xx as usize] = if edge { [0, 0, 0, 255] } else { [236, 233, 226, 255] };
                }
            }
            for (k, it) in items.iter().enumerate() {
                text(px, ox + x + 5, oy + y + 4 + k as i32 * 12, it, [0, 0, 0, 255]);
            }
        }
        if let Some((_, d)) = &self.colordlg {
            d.draw(px, w, h, ox + (LAB_W - d.w) / 2, oy + (LAB_H - d.h) / 2, text);
        }
    }

    /// Open a lab popup.
    fn open_menu(&mut self, kind: &str, k: usize, items: Vec<String>, x: i32, y: i32) {
        let mw = items.iter().map(|s| s.len()).max().unwrap_or(4) as i32 * 8 + 12;
        let mh = items.len() as i32 * 12 + 6;
        self.menu = Some((kind.to_string(), k, items, x.min(LAB_W - mw).max(0), y.min(LAB_H - mh).max(0)));
    }

    /// Scripts: choose item `item` of the popup `kind` on slot k.
    pub fn choose(&mut self, kind: &str, k: usize, item: usize) {
        self.menu = None;
        self.menu_choose(kind, k, item);
    }

    /// A tray element (relative to tray k in materialcomposer.dat) in lab coordinates.
    fn tray_el(&self, k: usize, name: &str) -> (i32, i32, i32, i32) {
        let Some(e) = self.ui.elements.iter().find(|e| e.name == name) else { return (0, 0, 0, 0) };
        let (x, y) = (TRAYS.0 + 1, TRAYS.1 + TRAY_STEP * k as i32);
        (x + e.rect.left, y + e.rect.top, x + e.rect.right, y + e.rect.bottom)
    }

    fn lab_el(&self, name: &str) -> (i32, i32, i32, i32) {
        self.ui.elements.iter().find(|e| e.name == name).map_or((0, 0, 0, 0), |e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    /// Slot k's procedural texture, if it has one.
    pub fn slot_tex(&self, k: usize) -> Option<reborn_core::material::TexRef> {
        self.slots.get(k).and_then(|s| s.proc())
    }

    /// Put a texture into slot k (a new slot when k is past the end, up to four).
    /// Grid columns that take a click: the filled slots, and the next empty one.
    fn grid_cols(&self) -> usize {
        let extra = self.slots.len() < 4 && !reborn_core::envflag::flag("REBORN_LAB_NOAUTOTEX");
        self.slots.len() + extra as usize
    }

    /// A new texture in the next slot, for a grid click on an empty column. Real Bryce on a
    /// fresh sphere (real/matgrid: Ctrl+M, then Diffuse / A) fills slot A with "CheckBlue", the
    /// blue and white checker of Presets/Basic.brt, in World Space, and the preview shows it.
    /// Taken from the user's Basic.brt by name; why real picks CheckBlue has not been read.
    /// REBORN_LAB_NOAUTOTEX: empty columns ignore clicks, as before.
    fn add_default_slot(&mut self) -> bool {
        let Some(t) = default_texture(&self.bryce) else { return false };
        let k = self.slots.len();
        self.set_slot_tex(k, t);
        self.slots.len() > k
    }

    pub fn set_slot_tex(&mut self, k: usize, t: reborn_core::material::TexRef) {
        if k < self.slots.len() {
            self.slots[k] = Slot::Proc(t);
            self.thumbs[k] = thumbnails(&self.slots[k]);
        } else if self.slots.len() < 4 {
            self.slots.push(Slot::Proc(t));
            self.thumbs.push(thumbnails(self.slots.last().unwrap()));
        }
        self.update_preview();
    }

    fn set_mapping(&mut self, k: usize, mode: i32) {
        let Some(Slot::Proc((tex, perm, space))) = self.slots.get(k).cloned() else { return };
        let mut t = (*tex).clone();
        t.mapping.mode = mode;
        self.set_slot_tex(k, (std::sync::Arc::new(t), perm, space));
    }

    fn menu_choose(&mut self, kind: &str, k: usize, item: usize) {
        match kind {
            "map" => self.set_mapping(k, [0, 1, 2, 4][item.min(3)]),
            "name" => {
                if let Some((_, t)) = self.library.get(item).cloned() {
                    self.set_slot_tex(k, t);
                }
            }
            "preview" => {
                self.preview_shape = item.min(2);
                self.update_preview();
            }
            "material" => match item {
                // Reset: back to the material the lab opened with; Plain: drop every texture.
                0 => {
                    let b = self.base.clone();
                    if let Some(l) = MatLab::open(&self.bryce, &b) {
                        let lib = std::mem::take(&mut self.library);
                        *self = l;
                        self.library = lib;
                    }
                }
                _ => {
                    self.color_src = [None; 6];
                    self.value_src = [None; 8];
                    self.update_preview();
                }
            },
            _ => {}
        }
    }

    fn dlg_origin(&self) -> (i32, i32) {
        self.colordlg.as_ref().map_or((0, 0), |(_, d)| ((LAB_W - d.w) / 2, (LAB_H - d.h) / 2))
    }

    /// Open the numeric colour dialog on colour channel i.
    pub fn open_color_dialog(&mut self, i: usize) {
        self.picking = None;
        self.colordlg = crate::colordlg::ColorDialog::open(&self.bryce, self.colors[i]).map(|d| (i, d));
    }

    fn dlg_result(&mut self, r: crate::colordlg::ColorResult) -> LabResult {
        use crate::colordlg::ColorResult;
        match r {
            ColorResult::None => LabResult::None,
            ColorResult::Redraw => LabResult::Redraw,
            ColorResult::Ok(c) => {
                if let Some((i, _)) = self.colordlg.take() {
                    self.colors[i] = c;
                    self.update_preview();
                }
                LabResult::Redraw
            }
            ColorResult::Cancel => {
                self.colordlg = None;
                LabResult::Redraw
            }
        }
    }

    /// Typing into the colour dialog.
    fn commit_typing(&mut self) {
        if let Some((i, t)) = self.typing.take() {
            if let Ok(v) = t.trim().parse::<f32>() {
                let (lo, hi) = match i {
                    4 => (-100.0, 100.0),
                    7 => (0.0, 300.0),
                    _ => (0.0, 100.0),
                };
                self.values[i] = v.clamp(lo, hi);
                self.update_preview();
            }
        }
    }

    /// Scripts: type a value into slider i.
    pub fn type_value(&mut self, i: usize, t: &str) {
        self.typing = Some((i, t.to_string()));
        self.commit_typing();
    }

    pub fn key(&mut self, s: &str, enter: bool, backspace: bool) -> LabResult {
        if let Some((_, t)) = &mut self.typing {
            if enter {
                self.commit_typing();
            } else if backspace {
                t.pop();
            } else {
                t.push_str(s);
            }
            return LabResult::Redraw;
        }
        let Some((_, d)) = &mut self.colordlg else { return LabResult::None };
        let r = d.key(s, enter, backspace);
        self.dlg_result(r)
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        if self.colordlg.is_some() {
            let (dx, dy) = self.dlg_origin();
            let r = self.colordlg.as_mut().unwrap().1.press(x - dx, y - dy);
            return self.dlg_result(r);
        }
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
        if let Some((kind, k, items, mx, my)) = self.menu.take() {
            let mw = items.iter().map(|s| s.len()).max().unwrap_or(4) as i32 * 8 + 12;
            let item = (y - my - 3) / 12;
            if x >= mx && x < mx + mw && item >= 0 && (item as usize) < items.len() {
                self.menu_choose(&kind, k, item as usize);
            }
            return LabResult::Redraw;
        }
        if self.typing.is_some() {
            self.commit_typing();
        }
        if inside(OK) {
            return LabResult::Ok;
        }
        for k in 0..self.slots.len() {
            if inside(self.tray_el(k, "tray edit button")) {
                self.request = Some((k, false));
                return LabResult::Redraw;
            }
            if inside(self.tray_el(k, "tray deep edit")) {
                self.request = Some((k, true));
                return LabResult::Redraw;
            }
            if inside(self.tray_el(k, "tray name popup")) {
                let items: Vec<String> = self.library.iter().map(|(n, _)| n.clone()).collect();
                if !items.is_empty() {
                    self.open_menu("name", k, items, x, y);
                }
                return LabResult::Redraw;
            }
            if inside(self.tray_el(k, "tray map popup")) {
                self.open_menu("map", k, ["Object Space", "World Space", "Parametric", "World Top"].iter().map(|s| s.to_string()).collect(), x, y);
                return LabResult::Redraw;
            }
        }
        // Clicking a tray's thumbnail area opens the deep editor on it ("proc edit").
        if inside(self.lab_el("proc edit")) {
            let k = ((y - TRAYS.1) / TRAY_STEP).max(0) as usize;
            if k < self.slots.len() {
                self.request = Some((k, true));
                return LabResult::Redraw;
            }
        }
        if inside(self.lab_el("down arrow")) {
            self.open_menu("preview", 0, ["Sphere", "Cube", "Flat"].iter().map(|s| s.to_string()).collect(), x, y);
            return LabResult::Redraw;
        }
        if inside(self.lab_el("right arrow")) {
            self.open_menu("material", 0, ["Reset Material", "Remove Textures"].iter().map(|s| s.to_string()).collect(), x, y);
            return LabResult::Redraw;
        }
        if inside(CANCEL) {
            return LabResult::Cancel;
        }
        if inside((VOLUME_KNOB.0, VOLUME_KNOB.1, VOLUME_KNOB.0 + 37, VOLUME_KNOB.1 + 37)) {
            self.volume = !self.volume;
            self.update_preview();
            return LabResult::Redraw;
        }
        for (i, _, _) in self.rows() {
            if inside(self.row_rect(i)) {
                // Double-click: type the value.
                if self.last_slider.is_some_and(|(k, t)| k == i && t.elapsed().as_millis() < 450) {
                    self.last_slider = None;
                    self.typing = Some((i, String::new()));
                    return LabResult::Redraw;
                }
                self.last_slider = Some((i, std::time::Instant::now()));
                self.drag = Some((i, x, self.values[i]));
                return LabResult::None;
            }
        }
        // Grid columns A–D: assign a slot; clicking the driving column again clears it. The
        // first empty column also takes a click: it gets a new texture (add_default_slot).
        let cols = self.grid_cols();
        for i in 0..6 {
            for k in 0..cols {
                let (x0, y0) = (GRID_TOP.0 + GRID_COL_X[k], GRID_TOP.1 + COLOR_ROW_Y[i] + 3);
                if inside((x0, y0, x0 + 14, y0 + 14)) && matches!(i, 0 | 1 | 5) {
                    if k == self.slots.len() && !self.add_default_slot() {
                        return LabResult::None;
                    }
                    self.color_src[i] = if self.color_src[i] == Some(k) { None } else { Some(k) };
                    self.update_preview();
                    return LabResult::Redraw;
                }
            }
        }
        for i in 0..7 {
            for k in 0..cols {
                let (x0, y0) = (GRID_BOTTOM.0 + 144 + GRID_COL_X[k], GRID_BOTTOM.1 + VALUE_ROW_Y[i] + 2);
                if inside((x0, y0, x0 + 14, y0 + 14)) && i != 3 {
                    if k == self.slots.len() && !self.add_default_slot() {
                        return LabResult::None;
                    }
                    self.value_src[i] = if self.value_src[i] == Some(k) { None } else { Some(k) };
                    self.update_preview();
                    return LabResult::Redraw;
                }
            }
            let (x0, y0) = (GRID_BOTTOM.0 + 148, GRID_BOTTOM.1 + VALUE_ROW_Y[i] + 2);
            if inside((x0, y0, x0 + 14, y0 + 14)) && self.value_src[i].is_some() {
                self.value_src[i] = None;
                self.update_preview();
                return LabResult::Redraw;
            }
        }
        for i in 0..6 {
            let (dx, dy) = Self::color_dot(i);
            if inside((dx - 2, dy - 2, dx + 18, dy + 14)) {
                // Double-click: the numeric colour dialog; single click: the swatch picker.
                if self.last_dot.is_some_and(|(k, t)| k == i && t.elapsed().as_millis() < 450) {
                    self.last_dot = None;
                    self.open_color_dialog(i);
                    return LabResult::Redraw;
                }
                self.last_dot = Some((i, std::time::Instant::now()));
                self.picking = Some((i, x, y));
                return LabResult::Redraw;
            }
        }
        LabResult::None
    }

    pub fn motion(&mut self, x: i32, y: i32) -> LabResult {
        if self.colordlg.is_some() {
            let (dx, _) = self.dlg_origin();
            let r = self.colordlg.as_mut().unwrap().1.motion(x - dx);
            return self.dlg_result(r);
        }
        if let Some((i, x0, v0)) = self.drag {
            // Bryce's value sliders: one unit per pixel of horizontal drag.
            let (lo, hi) = match i {
                4 => (-100.0, 100.0),
                7 => (0.0, 300.0),
                _ => (0.0, 100.0),
            };
            let v = (v0 + (x - x0) as f32).clamp(lo, hi);
            if v != self.values[i] {
                self.values[i] = v;
                return LabResult::Redraw;
            }
        }
        if let Some((i, _, _)) = self.picking {
            if let Some(c) = self.sample_picker(x, y) {
                self.colors[i] = c;
                return LabResult::Redraw;
            }
        }
        let _ = y;
        LabResult::None
    }

    pub fn release(&mut self, x: i32, y: i32) -> LabResult {
        if let Some((_, d)) = &mut self.colordlg {
            d.release();
            return LabResult::None;
        }
        let mut changed = self.drag.take().is_some();
        if let Some((i, _, _)) = self.picking {
            if let Some(c) = self.sample_picker(x, y) {
                self.colors[i] = c;
            }
            self.picking = None;
            changed = true;
        }
        if changed {
            self.update_preview();
            LabResult::Redraw
        } else {
            LabResult::None
        }
    }

    fn sample_picker(&self, x: i32, y: i32) -> Option<Vec3> {
        let (x0, y0, x1, y1, img) = self.picker_rect()?;
        if x < x0 || x >= x1 || y < y0 || y >= y1 {
            return None;
        }
        let p = img.px[(y - y0) as usize * img.w + (x - x0) as usize];
        Some(Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0)
    }

    /// Script / test hook: route channel `row` (0–5 colour, 6–12 value) to slot `k` (None = own value).
    pub fn set_source(&mut self, row: usize, k: Option<usize>) {
        if row < 6 {
            self.color_src[row] = k;
        } else if row - 6 < 8 {
            self.value_src[row - 6] = k;
        }
        self.update_preview();
    }

    pub fn set_volume(&mut self, on: bool) {
        self.volume = on;
        self.update_preview();
    }

    pub fn set_value(&mut self, i: usize, v: f32) {
        self.values[i] = v;
        self.update_preview();
    }

    pub fn set_color(&mut self, i: usize, c: Vec3) {
        self.colors[i] = c;
        self.update_preview();
    }
}

/// Colour, alpha and bump thumbnails (44×44) of a slot, sampled over one unit of texture space.
fn thumbnails(sl: &Slot) -> [Image; 3] {
    let n = 44usize;
    // Bryce's own tray thumbnails (reborn_core::labthumbs, 0x5b0b30): oldcanyon's WAVE60 matches
    // the capture (value and bump exactly). REBORN_OLDTHUMBS keeps the sampling below.
    if let Slot::Proc((tex, perm, _)) = sl {
        if reborn_core::labthumbs::enabled() {
            return reborn_core::labthumbs::tray_thumbnails(tex, perm).map(|px| Image { w: reborn_core::labthumbs::SIZE, h: reborn_core::labthumbs::SIZE, px });
        }
    }
    let mut out = [0, 1, 2].map(|_| Image { w: n, h: n, px: vec![[0, 0, 0, 255]; n * n] });
    let g = reborn_core::btexture::Globals { g358: 0.0, g500: 0.0, g388: 1.0 };
    let mut vals = vec![0.0f64; n * n];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f64 / n as f64, y as f64 / n as f64);
            let (val, rgb) = match sl {
                Slot::Proc((tex, perm, _)) => {
                    let f = tex.mapping.freq();
                    tex.eval(perm, [u * f[0], v * f[1], 0.5 * f[2]], &g)
                }
                Slot::Pict(p, _) => {
                    let c = p.image.sample(u, v);
                    let l = (c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11) as f64;
                    (l, [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8])
                }
            };
            vals[y * n + x] = val.clamp(0.0, 1.0);
            out[0].px[y * n + x] = [rgb[0], rgb[1], rgb[2], 255];
            let a = (val.clamp(0.0, 1.0) * 255.0) as u8;
            out[1].px[y * n + x] = [a, a, a, 255];
        }
    }
    // Bump: the value lit from the upper left.
    for y in 0..n {
        for x in 0..n {
            let at = |xx: usize, yy: usize| vals[yy.min(n - 1) * n + xx.min(n - 1)];
            let d = (at(x + 1, y) - vals[y * n + x]) + (at(x, y + 1) - vals[y * n + x]);
            let b = (128.0 - d * 600.0).clamp(0.0, 255.0) as u8;
            out[2].px[y * n + x] = [b, b, b, 255];
        }
    }
    out
}

/// "CheckBlue" from the user's Presets/Basic.brt, as a lab texture (see MatLab::add_default_slot).
fn default_texture(bryce: &std::path::Path) -> Option<reborn_core::material::TexRef> {
    let data = std::fs::read(bryce.join("Presets").join("Basic.brt")).ok()?;
    let c = reborn_core::br3::Composite::parse(data).ok()?;
    let o = c.objects().into_iter().find(|o| o.class == "C3dTexture" && o.name == "CheckBlue" && o.data.len() >= 4)?;
    let mut t = reborn_core::btexture::Texture::parse(&o.data, o.data[0] == 1)?;
    t.name = o.name.clone();
    let perm = reborn_core::bnoise::Perm::locate()?;
    Some((std::sync::Arc::new(t), std::sync::Arc::new(perm), reborn_core::material::TexSpace::identity()))
}
