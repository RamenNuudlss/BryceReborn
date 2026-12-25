//! Sky & Fog: the dome gradient, sun, cloud layer, haze and ground fog.

use crate::noise::Noise;
use glam::Vec3;

#[derive(Clone)]
pub struct Sky {
    pub zenith: Vec3,
    pub horizon: Vec3,
    /// Direction *towards* the sun.
    pub sun_dir: Vec3,
    pub sun_color: Vec3,
    /// The sun object's flag 0x100: it takes part in Bryce's light loops (even with a black colour).
    pub sun_in_loop: bool,
    pub sun_size: f32,
    pub ambient: Vec3,
    /// Scale on the ambient light surfaces receive (Atmosphere Off halves it; volumes keep the full value).
    pub surface_ambient: f32,
    /// Sky fill light (sky flag 0x100): lights surfaces facing up, (diffusion + ambience)/2 · n.y ·
    /// fill · surface colour (Bryce 0x5e3232).
    pub fill: Vec3,
    /// Sun record colours at 836 (light, Bryce's A) and 848 (Bryce's B source).
    pub sun_rec_a: Vec3,
    /// Fog density as stored (sky record 484), before the renderer's own scaling.
    pub fog_density_raw: f32,
    /// Volumetric World's density (sky record 832), used with sky flag 0x800000 or 0x1000000.
    pub air_density: f32,
    pub sun_rec_b: Vec3,
    /// 0..1, how much of the sky the cloud layer covers.
    pub cloud_cover: f32,
    pub cloud_height: f32,
    pub cloud_scale: f32,
    pub haze_density: f32,
    pub haze_color: Vec3,
    pub fog_density: f32,
    pub fog_height: f32,
    pub fog_color: Vec3,
    /// 0..1, Bryce's "Shadows" slider.
    pub shadow_intensity: f32,
    /// Diffuse light floor w (sky record 416, 0.1 by default): diffuse = c·d·((1-w)·N·L·sun + w).
    pub diffuse_floor: f32,
    /// The sky fill is known exactly (flag 0x100 off: none; with flag 8: the 392 colour), so the
    /// fitted diffuse floor is not used. Flag 0x100 without 8 builds its fill from runtime dome
    /// colours (not transcribed yet): the floor stands in for it there.
    pub exact_fill: bool,
    /// Sky record colour at 392 (memory +0x1f0): the fill with flag 8, half of it otherwise.
    pub fill_c392: Vec3,
    /// Sky record colour at 404 (memory +0x1fc): all there is to see of the sky with the
    /// atmosphere off or without textures.
    pub plain: Vec3,
    /// Sky record colour at 280, the clouds'.
    pub cloud_c280: Vec3,
    pub noise: Noise,
    /// Sky dome parameters read from a Bryce scene; when set, the dome uses Bryce's model.
    pub bryce: Option<BryceDome>,
    /// Exact Bryce cloud layer, when the scene has one.
    pub bryce_clouds: Option<BryceClouds>,
    /// Bryce's two cloud layers as its sky routine draws them (0x592c43..), when known.
    pub exact_clouds: Option<ExactClouds>,
    /// 0..1: how far the sun is below the horizon (Bryce then shows a night sky lit by the moon).
    pub night: f32,
    /// The sun's colour by day, before resolve_night swapped in the night light (set at import).
    pub day_sun_color: Option<Vec3>,
    /// The Sky & Fog palette's values as stored in the scene's sky record, for editing.
    pub raw: Option<SkyRaw>,
    /// Sky record flags (268). Bit 0x80 turns haze and fog on: Bryce zeroes their palette values
    /// without it (0x44971f).
    pub flags: u32,
    /// The sun record's direction (860) as stored, before Link Sun to View turns it: the
    /// Environmental Attributes dialog shows it ×100, truncated (duck 0.743, 0.557, -0.371 reads
    /// 74, 55, -37; oldcanyon -0.068, 0.191, -0.979 reads -6, 19, -97).
    pub sun_record: Option<Vec3>,
    /// Sky record cloud values the Environmental Attributes dialog shows ×100, truncated:
    /// [amplitude 328, frequency ("Scale") 336, speed 848, turbulence 856] (real duck 100, 25,
    /// 50, 20 from 1.0, 0.25, 0.5, 0.2; oldcanyon -196, 10, 0, 0 from -1.97, 0.1, 0, 0).
    pub cloud_motion: Option<[f64; 4]>,
    /// Sky record values behind the Sun & Moon tab: [earthshine 688, softness 704, illusion
    /// scale 720, ring intensity 744, ring width 752]. The record's 588..676 holds the matching
    /// animation tracks' pointers in the same order (Sky_eMoonPhES, Sky_eMoonPhHard,
    /// Sky_eMaxIllScl, Sky_eRingInt, Sky_eRingPriWid ...). The dialog shows ×100, ×100, ×10,
    /// ×100, ×10 (real oldcanyon 0, 100, 40, 100, 50; watertest Rings 70 / 5 from 0.7 / 0.5;
    /// thelight 99, 100, 100 from 0.99, 1, 10).
    pub sun_moon: Option<[f64; 5]>,
    /// Sky record 680 and 696 (tracks Sky_eMoonPhAng and Sky_eMoonPhTA, between the 588.. track
    /// pointers' Sky_eFogAmount and Sky_eMoonPhES): the moon phase light's two angles in degrees.
    /// The Sun & Moon tab's moon picture is lit from them (skyedit.rs). oldcanyon and duck 220 / -30,
    /// watertest 218 / -28, thelight 349 / -71; real oldcanyon's lab sky holds the same 220 / -30.
    pub moon_angles: Option<[f64; 2]>,
    /// The sun record's word at 268. Real thelight shows Starfield and Comets on with 0x08000040.
    /// Seven scenes carry that value (thelight, storm, statue, spacestation, skeletondream,
    /// pendulum, wetdune2); the rest have 4 or 0, and duck, oldcanyon, watertest, torusballet
    /// and asteroidcloud show both off. The two bits are never seen apart, so which is which
    /// is not known.
    pub sun_word: Option<u32>,
}

/// Sky record values behind the Sky & Fog palette (file units) and the scene scale the importer
/// used to turn them into render densities.
#[derive(Clone, Copy, Debug)]
pub struct SkyRaw {
    pub haze: f64,
    pub fog: f64,
    pub fog_height: f64,
    pub cover: f64,
    pub level: f64,
    pub extent: f32,
}

/// The palette controls Bryce Reborn edits.
pub const SKY_CONTROLS: [&str; 5] = ["shadow intensity", "haze intensity", "cloud cover", "cloud height", "fog intensity"];

impl Sky {
    /// Sky fill colour for flag 0x100 without 8 (0x5900a3): 0.5·(0.2·(2·c324 + B + c520 + A) + c392),
    /// with c324, A, B the dome set-up colours and c520 the cloud colour pulled to the sun's hue
    /// (watertest: (0.538, 0.328, 0.791) in memory).
    pub fn fill_non8(&self) -> Option<Vec3> {
        let b = self.bryce.as_ref()?;
        let sun = if self.night > 0.0 { -self.sun_dir } else { self.sun_dir };
        let ex = ExactDome::new(b, sun, self.haze_color, self.sun_rec_a, self.sun_rec_b, (self.fog_height, self.fog_density_raw, self.fog_color));
        // The cloud colour counts without any clouds too (real/ch1 s10: duck, no clouds, given a
        // cloud height colour). REBORN_FILL_CLOUDS: only with clouds, as before.
        let cloud = match self.exact_clouds.as_ref() {
            Some(c) => c.cloud_color,
            None if crate::envflag::flag("REBORN_FILL_CLOUDS") => return None,
            None => self.cloud_c280,
        };
        let y = sun.y.clamp(-1.0, 1.0);
        let hue = (((255.0 + 150.0 * y) as i32).rem_euclid(255)) as f32 / 255.0;
        let hcol = hls(hue, 0.51, 1.0);
        let e = (-10.0 * y.abs()).exp();
        let c520 = cloud.lerp(hcol, e) * if -y < 0.125 { 1.0 + 3.0 * y } else { 0.625 };
        let f = ((ex.c324 * 2.0 + ex.b + c520 + ex.a) * 0.2 + self.fill_c392) * 0.5;
        if crate::envflag::flag("REBORN_DOMEDEBUG") {
            eprintln!("fill non8: c324 {:?} b {:?} a {:?} c520 {c520:?} c392 {:?} -> {f:?}", ex.c324, ex.b, ex.a, self.fill_c392);
        }
        f.is_finite().then_some(f)
    }

    /// A palette control's value, 0..100 as Bryce shows it.
    pub fn ui(&self, name: &str) -> f32 {
        let r = self.raw;
        match name {
            // Sky record 416 holds 1 − shadow intensity (the light left inside shadows).
            "shadow intensity" => (1.0 - self.diffuse_floor) * 100.0,
            "haze intensity" => r.map_or(self.haze_density * 1000.0, |r| r.haze as f32 * 10.0),
            "cloud cover" => r.map_or(self.cloud_cover * 100.0, |r| r.cover as f32 * 100.0),
            "cloud height" => r.map_or(self.cloud_height / 10.0, |r| r.level as f32),
            "fog intensity" => r.map_or(0.0, |r| r.fog as f32 * 100.0),
            "fog height" => r.map_or(self.fog_height, |r| r.fog_height as f32),
            _ => 0.0,
        }
        .clamp(0.0, 100.0)
    }

    /// The Sky & Fog thumbnails' state indices, as Bryce 3D.exe picks them. `count` gives an
    /// element's number of state images.
    ///
    /// Scene load (0x4496da..0x44987f) turns the sky record into integer palette values (memory
    /// offsets +0x168.. are file offsets 272, 320, 416, 456, 476, 484):
    /// - cloud height = round(100·(level·1024 − 5000)·6.25e-6)
    /// - cloud cover = round(100·0.4·cover)
    /// - shadow = round(100·(1 − rec416))
    /// - with flag 0x80: haze = trunc(20·haze), at least 1 if haze > 0; fog = round(100·fog);
    ///   fog height = trunc(100·sqrt(0.2·fog_height)); all three are 0 without the flag.
    ///
    /// 0x447840..0x447b59 then picks each state: 0 for value 0, else trunc(v·(n−1)·0.01f + 1),
    /// clamped to n−1. Fog uses A = trunc(fog·0.06f + 1) (0 for fog 0, at most 5) and
    /// B = trunc(height·0.12f) (at most 11), state A + 6B. The x87 code multiplies by the f32
    /// constants, so 0.01 is 0.0099999998 and 20·20·0.01 lands just under 4 + 1.
    pub fn thumb_states(&self, count: impl Fn(&str) -> usize) -> Vec<(&'static str, usize)> {
        if self.raw.is_none() { Vec::new() } else { Self::thumbs(self.env_values(), count) }
    }

    /// The thumbnails' states for the palette's integers (in the order of `env_values`).
    pub fn thumbs([shadow, cover, height, fog, fog_h, haze]: [i64; 6], count: impl Fn(&str) -> usize) -> Vec<(&'static str, usize)> {
        const C01: f64 = 0.01f32 as f64;
        let pick = |v: i64, n: usize| -> usize {
            let top = n.saturating_sub(1);
            let s = if v == 0 { 0 } else { ((v as f64 * top as f64 * C01 + 1.0) as i64).max(0) as usize };
            s.min(top)
        };
        let a = if fog == 0 { 0 } else { ((fog as f64 * (0.06f32 as f64) + 1.0) as i64).clamp(0, 5) };
        let b = ((fog_h as f64 * (0.12f32 as f64)) as i64).clamp(0, 11);
        let fog_n = count("fog height & intensity").saturating_sub(1);
        vec![
            ("shadow intensity", pick(shadow, count("shadow intensity"))),
            ("fog height & intensity", ((a + 6 * b) as usize).min(fog_n)),
            ("haze intensity", pick(haze, count("haze intensity"))),
            ("cloud height", pick(height, count("cloud height"))),
            ("cloud cover", pick(cover, count("cloud cover"))),
        ]
    }

    /// The Environmental Attributes dialog's integers, by the scene-load rules `thumb_states`
    /// cites: [shadow, cloud density, cloud height, fog, fog height, haze] (real duck: 90, 20, 3,
    /// 4, 0, 8; oldcanyon: 69, 28, 44, 1, 42, 18).
    pub fn env_values(&self) -> [i64; 6] {
        let Some(r) = self.raw else { return [(self.ui("shadow intensity") + 0.5) as i64, 0, 0, 0, 0, 0] };
        let on = self.flags & 0x80 != 0;
        // Rounding half up (the same as thumb_states' rule for the non-negative values it sees;
        // a cloud layer below 5000 gives a negative height).
        let round = |x: f64| (x + 0.5).floor() as i64;
        let haze = if on {
            let h = (r.haze * 0.2 * 100.0) as i64;
            if h == 0 && r.haze > 0.0 { 1 } else { h }
        } else {
            0
        };
        let (fog, fog_h) = if on { (round(r.fog * 100.0), ((0.2 * r.fog_height).max(0.0).sqrt() * 100.0) as i64) } else { (0, 0) };
        [round(100.0 * (1.0 - self.diffuse_floor as f64)), round(100.0 * (0.4 * r.cover)), round(100.0 * ((r.level * 1024.0 - 5000.0) * 6.25e-6)), fog, fog_h, haze]
    }

    /// Store values edited in the Environmental Attributes dialog (the inverse of `env_values`);
    /// an unchanged value keeps the record's own number.
    pub fn set_env(&mut self, v: [i64; 6]) {
        let old = self.env_values();
        if v[0] != old[0] {
            self.diffuse_floor = 1.0 - v[0].clamp(0, 100) as f32 / 100.0;
        }
        let Some(mut r) = self.raw else { return };
        if v[1] != old[1] {
            r.cover = v[1].max(0) as f64 / 40.0;
        }
        if v[2] != old[2] {
            r.level = (v[2] as f64 / 100.0 / 6.25e-6 + 5000.0) / 1024.0;
        }
        if v[3] != old[3] {
            r.fog = v[3].max(0) as f64 / 100.0;
        }
        if v[4] != old[4] {
            // Truncated on the way back: aim a hair above the integer.
            r.fog_height = if v[4] > 0 { ((v[4] as f64 + 1e-6) / 100.0).powi(2) / 0.2 } else { 0.0 };
        }
        if v[5] != old[5] {
            r.haze = if v[5] > 0 { (v[5] as f64 + 1e-6) / 20.0 } else { 0.0 };
        }
        if v[3..] != old[3..] && v[3..].iter().any(|&x| x > 0) {
            self.flags |= 0x80;
        }
        self.raw = Some(r);
        self.apply_raw();
    }

    /// Set a palette control (0..100) and re-derive the render values the way the importer does.
    pub fn set_ui(&mut self, name: &str, v: f32) {
        let v = v.clamp(0.0, 100.0);
        if name == "shadow intensity" {
            self.diffuse_floor = 1.0 - v / 100.0;
            return;
        }
        let mut r = self.raw.unwrap_or(SkyRaw { haze: 0.4, fog: 0.0, fog_height: 0.0, cover: 0.5, level: 9.57, extent: 50.0 });
        match name {
            "haze intensity" => r.haze = v as f64 / 10.0,
            "cloud cover" => r.cover = v as f64 / 100.0,
            "cloud height" => r.level = v as f64,
            "fog intensity" => r.fog = v as f64 / 100.0,
            "fog height" => r.fog_height = v as f64,
            _ => return,
        }
        self.raw = Some(r);
        self.apply_raw();
    }

    fn apply_raw(&mut self) {
        let Some(r) = self.raw else { return };
        self.haze_density = r.haze as f32 * 3.0 / r.extent;
        if let Some(d) = &mut self.bryce {
            d.haze_amount = r.haze as f32;
        }
        self.fog_density = r.fog as f32 * 4.0 / (r.extent.max(1.0) * 0.05);
        self.fog_height = r.fog_height as f32;
        if let Some(c) = &mut self.bryce_clouds {
            c.cover = r.cover;
            c.height = r.level + 24.4140625;
        } else if self.cloud_cover > 0.0 {
            self.cloud_cover = (r.cover as f32 * 0.6).clamp(0.0, 0.95);
        }
    }
}

#[cfg(test)]
mod raw_tests {
    #[test]
    fn env_round_trip() {
        let mut s = super::Sky::default();
        s.raw = Some(super::SkyRaw { haze: 0.4, fog: 0.0, fog_height: 0.0, cover: 0.5, level: 9.765625, extent: 50.0 });
        // Real duck: shadow 90, density 20, height 3, fog 0 (the dialog shows 4), height 0, haze 8.
        s.diffuse_floor = 0.1;
        assert_eq!(s.env_values()[..3], [90, 20, 3]);
        for v in [[70, 33, 44, 12, 42, 18], [0, 0, -20, 0, 0, 0], [100, 40, 90, 100, 100, 20]] {
            s.set_env(v);
            assert_eq!(s.env_values(), v);
        }
    }

    #[test]
    fn ui_round_trip() {
        let mut s = super::Sky::default();
        for n in super::SKY_CONTROLS {
            s.set_ui(n, 37.0);
            assert!((s.ui(n) - 37.0).abs() < 1e-3, "{n}");
        }
    }
}

/// Bryce 3D sky modes (low bits of the sky flags word).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SkyMode {
    Soft,
    Darker,
    Custom,
    AtmosphereOff,
}

/// Bryce cloud layer (sky shader 0x592c5a): a horizontal plane at `height`, sampled by a procedural
/// texture at ((x + wx)·s + ½(z + wz)·s, (z + wz)·s, height); coverage = cover + (v - ½)·amp, clamped.
#[derive(Clone)]
pub struct BryceClouds {
    pub tex: std::sync::Arc<crate::btexture::Texture>,
    pub perm: std::sync::Arc<crate::bnoise::Perm>,
    pub height: f64,
    pub scale: f64,
    pub wind: (f64, f64),
    pub cover: f64,
    pub amp: f64,
    pub color: Vec3,
}

impl BryceClouds {
    /// Coverage 0..1 seen along `dir` from `origin`, or None when the ray misses the layer.
    pub fn coverage(&self, origin: Vec3, dir: Vec3) -> Option<f32> {
        if dir.y <= 0.0 {
            return None;
        }
        let (o, d) = (origin.as_dvec3(), dir.as_dvec3());
        let t = (self.height - o.y) / d.y;
        if t <= 0.0 {
            return None;
        }
        let x = (t * d.x + o.x + self.wind.0) * self.scale;
        let z = (t * d.z + o.z + self.wind.1) * self.scale;
        let (v, _) = self.tex.eval(&self.perm, [x - z * -0.5, z, self.height], &crate::btexture::Globals::default());
        Some((self.cover + (v - 0.5) * self.amp).clamp(0.0, 1.0) as f32)
    }
}

/// Bryce's cloud layers (sky flags 0x10 with 0x20 for the high layer, 0x40 for the low one),
/// transcribed from 0x592c43..0x593792 and checked in the emulator (oldcanyon: 6e-6 with the low
/// layer's bump term, 0.02 without it; the bump term is not ported yet).
#[derive(Clone)]
pub struct ExactClouds {
    pub high: Option<std::sync::Arc<crate::btexture::Texture>>,
    pub low: Option<std::sync::Arc<crate::btexture::Texture>>,
    pub perm: std::sync::Arc<crate::bnoise::Perm>,
    /// Sky record values: level (272), frequency (336), wind (304, 312), cover (320),
    /// amplitude (328), cloud colour (280), ambient colour (424).
    pub level: f64,
    pub freq: f64,
    pub wind: (f64, f64),
    pub cover: f64,
    pub amp: f64,
    pub cloud_color: Vec3,
    pub ambient: Vec3,
    /// Sky record 344 / 352 (memory +0x510 / +0x518): the cloud shadows' octave mix and its
    /// noise y coordinate.
    pub oct: (f64, f64),
    /// Link Clouds to View (sky flag 0x80000): the camera's x and z, else 0. The set-up takes them off
    /// both layers' offsets (0x58ffa6..0x58fff4: wind − eye, wind / 2 − eye), so the camera always sees
    /// the same clouds. REBORN_NOCLOUDLINK leaves them where they are.
    pub eye: (f64, f64),
}

impl std::fmt::Debug for ExactClouds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExactClouds").field("level", &self.level).field("cover", &self.cover).finish()
    }
}

impl ExactClouds {
    /// Cloud shadows on a shadow ray that escapes to the sky (0x594130, called from the tracer at
    /// 0x5e45f2): only with sky flags 1, 0x10 and 0x1000 and without 0x800, for d.y > 0. Each
    /// layer's coverage k where the ray crosses it (as the sky's layers: high at level + 24.414
    /// with half wind and (X + 0.5Z, Z, h); low at level with (X + 360.3, Z + 360.3, h)), when
    /// memory +0x510 ≠ 0 scaled by 1 − c510·(1 − clamp(0.8·Σ f·noise₅(a·X/f, b·c518/f, a·Z/f)))
    /// over f = 1, ½, … > 0.001 (a, b = 40, 0.008 high; 20, 0.005 low), clamped to [0, 1];
    /// T ×= (1 − k)·d.y per layer. Returns the factor on T.
    /// Coverage multiplier from type-5 noise octaves when memory +0x510 (record 344) ≠ 0, shared by
    /// the sky's layers (0x592d4c.., 0x59310c..) and the cloud shadows: 1 − c510·(1 − clamp(0.8·Σ
    /// f·noise₅(a·X/f, b·c518/f, a·Z/f))), f = 1, ½, … > 0.001.
    fn octave(&self, x: f64, z: f64, a: f64, b: f64) -> f64 {
        if self.oct.0 == 0.0 || crate::envflag::flag("REBORN_NOCLOUDOCT") {
            return 1.0;
        }
        let (mut sum, mut f) = (0.0, 1.0);
        loop {
            sum += crate::bnoise::noise(&self.perm, 5, a * x / f, b * self.oct.1 / f, a * z / f, 2) * f;
            f *= 0.5;
            if f <= 0.001 {
                break;
            }
        }
        if crate::envflag::flag("REBORN_CLOUDDEBUG") {
            eprintln!("OCT sum {sum:.5} oct0 {:.5} oct1 {:.5} x {x:.5} z {z:.5} a {a} b {b}", self.oct.0, self.oct.1);
        }
        1.0 - (1.0 - (sum * 0.8).clamp(0.0, 1.0)) * self.oct.0
    }

    pub fn shadow(&self, o: Vec3, d: Vec3, flags: u32) -> f32 {
        if flags & 1 == 0 || flags & 0x10 == 0 || flags & 0x800 != 0 || flags & 0x1000 == 0 || d.y <= 0.0 {
            return 1.0;
        }
        let g = crate::btexture::Globals::default();
        let (o, dd) = (o.as_dvec3(), d.as_dvec3());
        let sc = self.freq * 0.00256;
        let mut t_factor = 1.0f64;
        if flags & 0x20 != 0 {
            if let Some(tex) = &self.high {
                let h = self.level + 24.414_062_5;
                let t = (h - o.y) / dd.y;
                let x = (t * dd.x + o.x + self.wind.0 * 0.5 - self.eye.0) * sc;
                let z = (t * dd.z + o.z + self.wind.1 * 0.5 - self.eye.1) * sc;
                let (v, _) = tex.eval(&self.perm, [x + 0.5 * z, z, h], &g);
                let k = (self.cover + 0.5 * (2.0 * v - 1.0) * self.amp) * self.octave(x, z, 40.0, 0.008);
                t_factor *= (1.0 - k.clamp(0.0, 1.0)) * dd.y;
            }
        }
        if flags & 0x40 != 0 {
            if let Some(tex) = &self.low {
                let h = self.level;
                let t = (h - o.y) / dd.y;
                let x = (t * dd.x + o.x + self.wind.0 - self.eye.0) * sc;
                let z = (t * dd.z + o.z + self.wind.1 - self.eye.1) * sc;
                let (v, _) = tex.eval(&self.perm, [x + 360.3, z + 360.3, h], &g);
                let k = (self.cover + (2.0 * v - 1.0) * self.amp) * self.octave(x, z, 20.0, 0.005);
                t_factor *= (1.0 - k.clamp(0.0, 1.0)) * dd.y;
            }
        }
        t_factor as f32
    }

    /// Applies the cloud layers to `col` for a ray from `o` along `d` (d.y > 0). `y` is the sun's
    /// height, `a` the light colour, `horizon` the c330 colour.
    pub fn apply(&self, col: Vec3, o: Vec3, d: Vec3, y: f32, a: Vec3, horizon: Vec3, flags: u32, u: f32) -> Vec3 {
        self.apply_k(col, o, d, y, a, horizon, flags, u, Vec3::Y).0
    }

    /// `apply`, also returning the high and low layers' coverage weights (the star dimming uses them).
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    pub fn apply_k(&self, col: Vec3, o: Vec3, d: Vec3, y: f32, a: Vec3, horizon: Vec3, flags: u32, u: f32, sun: Vec3) -> (Vec3, Option<f32>, Option<f32>) {
        let (mut kh_out, mut kl_out) = (None, None);
        if d.y <= 0.0 || flags & 0x10 == 0 {
            return (col, None, None);
        }
        let g = crate::btexture::Globals::default();
        let (o, dd) = (o.as_dvec3(), d.as_dvec3());
        let sc = self.freq * 0.00256;
        let mut col = col;
        // Set-up (0x58fa58..0x58fca7): cloud colours pulled toward a sun-height hue.
        let hue = (((255.0 + 150.0 * y) as i32).rem_euclid(255)) as f32 / 255.0;
        // Lightness 130/255 (immediate 0x3f028283 at 0x58fad5). REBORN_OLDCLOUDS keeps the earlier port.
        let oldc = crate::envflag::flag("REBORN_OLDCLOUDS");
        let hcol = hls(hue, if oldc { 0.51 } else { 130.0 / 255.0 }, 1.0);
        // Light colours of the layers (docs/re-notes/cloud-layers.md): with the sun below the horizon the low
        // layer is lit by sky+0x3d0 = min((−0.5y, −0.5y, −0.625y), (0.374, 0.374, 0.438)) instead of the sun
        // colour (sky+0x4a8, 0x58fd4f..0x58fe69), and the high layer's colour sky+0x538 goes from the sun
        // colour to it over −y = 0..0.25 (0x58fcad..0x58fd65).
        let c3d0 = Vec3::new(-0.5 * y, -0.5 * y, -0.625 * y).min(Vec3::new(0.374, 0.374, 0.438));
        let light = if y < 0.0 && !oldc { c3d0 } else { a };
        let c538 = if oldc || -y <= 0.0 { a } else if -y >= 0.25 { c3d0 } else { a + (c3d0 - a) * (4.0 * -y) };
        // Flag 0x400000: the textures' third coordinate is a constant (0x58ff30).
        let (h3_low, h3_high) = if flags & 0x400000 != 0 && !oldc { (9.765625, 34.1796875) } else { (self.level, self.level + 24.414_062_5) };
        let e = (-10.0 * y.abs()).exp();
        let mut c520 = self.cloud_color.lerp(hcol, e);
        let c52c = self.ambient.lerp(hcol, e * 0.75);
        c520 *= if -y < 0.125 { 1.0 + 3.0 * y } else { 0.625 };
        let w = (1.0 - d.y.abs()).powi(2);
        if flags & 0x20 != 0 {
            if let Some(tex) = &self.high {
                let h = self.level + 24.414_062_5;
                let t = (h - o.y) / dd.y;
                let x = (t * dd.x + o.x + self.wind.0 * 0.5 - self.eye.0) * sc;
                let z = (t * dd.z + o.z + self.wind.1 * 0.5 - self.eye.1) * sc;
                let (v, _) = tex.eval(&self.perm, [x + 0.5 * z, z, h3_high], &g);
                let k = ((self.cover + 0.5 * (2.0 * v - 1.0) * self.amp) * self.octave(x, z, 40.0, 0.008)).clamp(0.0, 1.0) as f32;
                let cc = c538.lerp(horizon, w * w);
                col = col.lerp(cc, k);
                kh_out = Some(k);
            }
        }
        if flags & 0x40 != 0 {
            if let Some(tex) = &self.low {
                let h = self.level;
                let t = (h - o.y) / dd.y;
                let x = (t * dd.x + o.x + self.wind.0 - self.eye.0) * sc;
                let z = (t * dd.z + o.z + self.wind.1 - self.eye.1) * sc;
                let (v1, _) = tex.eval(&self.perm, [x + 360.3, z + 360.3, h3_low], &g);
                let k = ((self.cover + (2.0 * v1 - 1.0) * self.amp) * self.octave(x, z, 20.0, 0.005)) as f32;
                kl_out = Some(k);
                if k > 0.0 {
                    let u2 = u * u;
                    let (v2, _) = tex.eval(&self.perm, [x * 0.5, z * 0.5, h3_low], &g);
                    let l = (u2 + v2 as f32 - 0.5).clamp(0.0, 1.0);
                    let mut cl = c52c.lerp(light, l);
                    let (v3, _) = tex.eval(&self.perm, [x, z, h3_low * 0.5], &g);
                    let dk = (2.0 * v3 as f32 - 1.0 + 0.4).clamp(0.0, 1.0);
                    cl = c520.lerp(cl, dk);
                    // Shading by the texture's bump vector of that third evaluation (0x593481..0x593503):
                    // times clamp(1 + 2·(L·bump), 0.125, 1.5), L the sun direction (the moon's at night,
                    // sky+0x490), when the texture builds a bump (byte T+4 & 4).
                    if tex.outputs & 4 != 0 && !oldc {
                        let ldir = (if y < 0.0 { -sun } else { sun }).as_dvec3();
                        let b = tex.bump(&self.perm, [x, z, h3_low * 0.5], &g);
                        cl *= (1.0 + 2.0 * (ldir.x * b[0] + ldir.y * b[1] + ldir.z * b[2])).clamp(0.125, 1.5) as f32;
                    }
                    let m = 1.0 - k.min(4.0) * 0.15 - u * 0.5;
                    cl *= m;
                    cl = cl.lerp(light, ((1.0 - if oldc { k } else { k.min(4.0) }) * u2).clamp(0.0, 1.0));
                    if crate::envflag::flag("REBORN_CLOUDDEBUG") {
                        eprintln!("CLOUD low: x {x:.4} z {z:.4} h3 {h3_low:.4} v1 {v1:.4} v2 {v2:.4} v3 {v3:.4} cover {:.4} amp {:.4} oct {:.4} k {k:.4} l {l:.4} dk {dk:.4} m {m:.4} u {u:.4} cl {cl:.4} c520 {c520:.4} c52c {c52c:.4} light {light:.4}", self.cover, self.amp, self.octave(x, z, 20.0, 0.005));
                    }
                    col = col.lerp(cl, k.min(1.0));
                } else if crate::envflag::flag("REBORN_CLOUDDEBUG") {
                    eprintln!("CLOUD low: x {x:.4} z {z:.4} v1 {v1:.4} cover {:.4} amp {:.4} oct {:.4} k {k:.4} (no cloud)", self.cover, self.amp, self.octave(x, z, 20.0, 0.005));
                }
            }
        }
        (col, kh_out, kl_out)
    }
}

/// Bryce 3D sky dome parameters (C3dBaseSky record).
#[derive(Clone, Copy, Debug)]
pub struct BryceDome {
    pub mode: SkyMode,
    pub sky_color: Vec3,
    pub horizon_color: Vec3,
    pub haze_amount: f32,
    pub cloud_color: Vec3,
    /// Sky record flags (see bryce_dome for bit 0x10000).
    pub flags: u32,
    /// Record double at 0x110 (in-memory +0x4c8): the haze path scale for sky rays.
    pub scale: f32,
    /// Record doubles at 0x2c8, 0x2d0, 0x2e8, 0x2f0, 0x2f8 (in memory +0x418 ..): sun size, its
    /// low-sun size (flag 0x100000), halo strength, 22° and 46° halo widths.
    pub sizes: [f32; 5],
    /// Star field seed, star count and comet count (record 0x360 / 0x364 / 0x368).
    pub stars: (u32, u32, u32),
    /// Haze/fog sun-tint mix and gain (record 0x2d8 / 0x2e0 = memory +0x428 / +0x430).
    pub tint_k: (f32, f32),
    /// The moon's phase (record 680..704, memory +0x3f8..+0x410): angle, earthshine, tilt, hardness.
    pub phase: [f32; 4],
    /// The rainbow (record 768..824, memory +0x450..+0x488): distance, intensity, the two bows'
    /// relative widths, the fade at the lower edge, the lower and the upper edge's height.
    pub bow: [f32; 7],
}

fn hls(h: f32, l: f32, s: f32) -> Vec3 {
    // Standard HLS to RGB (Bryce 0x5cbd60).
    if s <= 0.0 {
        return Vec3::splat(l);
    }
    let m2 = if l <= 0.5 { l * (1.0 + s) } else { l + s - l * s };
    if m2 <= 0.0 {
        return Vec3::ZERO;
    }
    let m1 = 2.0 * l - m2;
    let v = |h: f32| {
        let h = h.rem_euclid(1.0) * 6.0;
        if h < 1.0 {
            m1 + (m2 - m1) * h
        } else if h < 3.0 {
            m2
        } else if h < 4.0 {
            m1 + (m2 - m1) * (4.0 - h)
        } else {
            m1
        }
    };
    Vec3::new(v(h + 1.0 / 3.0), v(h), v(h - 1.0 / 3.0))
}

/// Bryce's sky set-up (0x58ef90 and 0x5900..) and dome colour (0x5913c0 with its haze 0x594620),
/// transcribed from the program and checked in an emulator (tools/re/skymodel.py, 2e-5).
#[derive(Clone, Debug)]
pub struct ExactDome {
    sun: Vec3,
    c324: Vec3,
    c330: Vec3,
    b: Vec3,
    a: Vec3,
    c: Vec3,
    c378: f32,
    c380: f32,
    c3f0: f32,
    c4c0: f32,
    c418: f32,
    c420: f32,
    c438: f32,
    c440: f32,
    c448: f32,
    haze: f32,
    scale: f32,
    c558: f32,
    c560: f32,
    c568: Vec3,
    c574: Vec3,
    flags: u32,
    fog_height: f32,
    fog_density: f32,
    fog_color: Vec3,
    stars: Option<std::sync::Arc<crate::stars::StarField>>,
    tint_k: (f32, f32),
    phase: [f32; 4],
    bow: [f32; 7],
    /// The moon picture (flag 0x20000), read from the user's install.
    moon: Option<std::sync::Arc<crate::picture::Image>>,
}

/// "moon image" (256 × 256) from Data/moonimage.dat of the user's Bryce folder (0x44bab0 loads it at
/// start-up; docs/re-notes/moon.md §3.5). None when the install is not found.
fn moon_image() -> Option<std::sync::Arc<crate::picture::Image>> {
    static MOON: std::sync::OnceLock<Option<std::sync::Arc<crate::picture::Image>>> = std::sync::OnceLock::new();
    MOON.get_or_init(|| {
        let mut dirs: Vec<std::path::PathBuf> = Vec::new();
        if let Some(p) = std::env::var_os("REBORN_BRYCE") {
            let p = std::path::PathBuf::from(p);
            dirs.push(if p.is_file() { p.parent().map(|q| q.to_path_buf()).unwrap_or_default() } else { p });
        }
        for d in ["C:/Program Files/Bryce3D", "C:/Program Files (x86)/Bryce3D", "C:/Bryce3D", "D:/untitledBryce3drecomp/Bryce3D"] {
            dirs.push(std::path::PathBuf::from(d));
        }
        let data = dirs.iter().find_map(|d| std::fs::read(d.join("Data").join("moonimage.dat")).ok())?;
        let c = crate::br3::Composite::parse(data).ok()?;
        let objs = c.objects();
        let rec = objs.iter().find(|o| o.name == "moon image").or_else(|| objs.iter().find(|o| o.class.starts_with("Image")))?;
        crate::picture::decode_rle2(&rec.data, 256, 256).map(std::sync::Arc::new)
    })
    .clone()
}

thread_local! {
    static STAR_FIELDS: std::cell::RefCell<Vec<((u32, u32, u32), std::sync::Arc<crate::stars::StarField>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The star field for (seed, count, comets), generated once per thread.
fn star_field(k: (u32, u32, u32)) -> std::sync::Arc<crate::stars::StarField> {
    STAR_FIELDS.with(|c| {
        if let Some((_, f)) = c.borrow().iter().find(|(kk, _)| *kk == k) {
            return f.clone();
        }
        let f = std::sync::Arc::new(crate::stars::StarField::generate(k.0, k.1, k.2));
        c.borrow_mut().push((k, f.clone()));
        f
    })
}

impl ExactDome {
    /// Bryce's ground fog and haze over a path of length `t` (0x594620): surfaces pass their hit
    /// distance, sky rays scale / (2·|d.y|).
    /// The sun tint of 0x594620 (0x59482a..0x594a46, again 0x594b8d..0x594e1a): `base` pulled toward
    /// the sun colour A (+0x360) by k1, weighted by max(0, S·d)·k2, then toward the night colour C
    /// (+0x3d0) + (0.374, 0.374, 0.438) by k1, weighted by max(0, −S·d)·k2·0.85. Decode and an exact
    /// f32 match of a recorded call: docs/re-notes/haze.md.
    fn sun_tint(&self, base: Vec3, d: Vec3) -> Vec3 {
        let (k1, k2) = self.tint_k;
        let sd = self.sun.dot(d).max(0.0);
        let a = base + (self.a - base) * k1;
        let base = base + (a - base) * (sd * k2);
        let s2 = (-self.sun).dot(d).max(0.0);
        let cs = self.c + Vec3::new(0.374, 0.374, 0.438);
        let dv = base + (cs - base) * k1;
        base + (dv - base) * (s2 * k2 * 0.85)
    }

    /// Bryce's ground fog and haze over a path of length `t` along `d` (0x594620): surfaces pass their
    /// hit distance, sky rays scale / (2·|d.y|). `oy` is the eye height (ctx+0x78).
    pub fn along(&self, mut col: Vec3, oy: f32, d: Vec3, t: f32) -> Vec3 {
        let f = self.flags;
        let dy = d.y;
        if f & 0x80 == 0 || f & 0x400 != 0 || f & 0x800 != 0 {
            return col;
        }
        let tint = !crate::envflag::flag("REBORN_NOHAZETINT");
        if self.fog_height > 0.0 && self.fog_density > 0.0 && !crate::envflag::flag("REBORN_NOSKYFOG") {
            let (c580, c588) = (0.390_625f32, 19.531_25f32);
            let x = t - c580;
            if x > 0.0 {
                let h0 = (1.0 - (c580 * dy + oy) / self.fog_height).max(0.0);
                let h1 = (1.0 - (t * dy + oy) / self.fog_height).max(0.0);
                let mut dd = x * (h0 + h1) * 0.5;
                let e = (1.0 - c588) * self.fog_density + c588;
                if self.fog_density < 0.1 {
                    dd *= self.fog_density * 10.0;
                }
                if crate::envflag::flag("REBORN_FOGDEBUG") {
                    eprintln!("FOG t {t} dy {dy} oy {oy} H {} density {} h0 {h0} h1 {h1} dd {dd} e {e} colour {:?}", self.fog_height, self.fog_density, self.fog_color);
                }
                if dd > 0.0 {
                    let fc = if f & 0x200000 != 0 && tint { self.sun_tint(self.fog_color, d) } else { self.fog_color };
                    col = col.lerp(fc, (dd / e).min(1.0));
                }
            }
        }
        if self.haze > 0.0 {
            // Haze path clamped to the sky distance for rays going up (0x594aa..).
            let t = if dy > 0.0 && !crate::envflag::flag("REBORN_NOHAZECLAMP") { t.min((self.scale / (2.0 * dy)).abs()) } else { t };
            let x = t - self.c558;
            if x > 0.0 {
                let x = x.min(1e9) / self.c560;
                let fr = Vec3::new(1.0 - (-self.c574.x * x).exp(), 1.0 - (-self.c574.y * x).exp(), 1.0 - (-self.c574.z * x).exp());
                let hz = if f & 0x2000 != 0 && tint { self.sun_tint(self.c568, d) } else { self.c568 };
                col += (hz - col) * fr;
            }
        }
        col
    }

    /// The rainbow in the sky: the dome calls 0x594620, whose tail draws it, only with the haze on
    /// (0x59407b..0x5940b9).
    pub fn rainbow_behind(&self, col: Vec3, o: Vec3, d: Vec3) -> Vec3 {
        if self.flags & 0x80 == 0 || self.flags & 0xc00 != 0 {
            return col;
        }
        self.rainbow(col, o, d, f32::INFINITY)
    }

    /// The rainbow (sky flag 0x4000), the tail of 0x594620 (0x594f1b..0x59576e; docs/re-notes/haze.md
    /// §4): two rings on a plane square to the sunlight, 42 and 51 degrees round the point opposite the
    /// sun, drawn over what the ray sees farther off than
    /// they are (`far`: real duck with a bow, real/vb1, hides it behind the skull). It stands off the ray's
    /// own start (ctx +0), unlike the haze.
    /// REBORN_NORAINBOW leaves it out, as before.
    pub fn rainbow(&self, col: Vec3, o: Vec3, d: Vec3, far: f32) -> Vec3 {
        let f = self.flags;
        if f & 0x4000 == 0 || self.sun.y < 0.0 || crate::envflag::flag("REBORN_NORAINBOW") {
            return col;
        }
        let [dist, amount, w1, w2, fade, lo, up] = self.bow.map(|v| v as f64);
        // The upper edge: a height of its own, or the low or the high cloud layer's.
        let (mut up, mut up_on) = (up, false);
        if f & 0x2000_0000 != 0 {
            if f & 0x20 != 0 {
                (up, up_on) = (self.scale as f64 + 24.4141, true);
            }
            if f & 0x40 != 0 {
                (up, up_on) = (self.scale as f64, true);
            }
        }
        let half = (up - lo).abs() * 0.5;
        let (o, d, n) = (o.as_dvec3(), d.as_dvec3(), -self.sun.as_dvec3());
        let p = o + n * dist;
        let dn = d.dot(n);
        if dn.abs() <= 1e-7 {
            return col;
        }
        let s = (p - o).dot(n) / dn;
        if s <= 0.0 || s >= far as f64 {
            return col;
        }
        let q = o + d * s;
        if (f & 0x1000_0000 != 0 && q.y < lo) || (up_on && q.y > up) {
            return col;
        }
        let r = (q - p).length();
        let (r1, r2) = (dist * 0.900_404_044_297, dist * 1.234_897_156_535);
        let (w1, w2) = (dist * w1, dist * w2);
        let (h, mut k) = if (r - r1).abs() < w1 * 0.5 {
            let mut h = (1.0 - (r - (r1 - w1 * 0.5)) / w1) * 0.7;
            if h < 0.5 {
                h = (2.0 * h).powi(2) * 0.5;
            }
            let k = if h < 0.35 { 1.0 - (-8.0 * h * 2.857_142_857_142_857).exp() } else { 1.0 - (h - 0.35) * 2.857_142_857_142_857 };
            (h, k * amount)
        } else if f & 0x800_0000 != 0 && (r - r2).abs() < w2 * 0.5 {
            let h = (r - (r2 - w2 * 0.5)) / w2 * 0.7;
            (h, amount / 3.0 * (1.0 - (h - 0.35).abs() * 2.857_142_857_142_857))
        } else {
            return col;
        };
        let mut rgb = hls(h as f32, 0.7, 0.8);
        if f & 0x400_0000 != 0 {
            rgb *= self.a * (287.0 / 255.0);
        }
        if fade > 1e-7 {
            k *= ((q.y - lo).abs() / fade).min(1.0);
        }
        if half > 1e-7 {
            k *= ((q.y - up).abs() / half).min(1.0);
        }
        col + (rgb - col) * k as f32
    }

    pub fn new(b: &BryceDome, sun: Vec3, haze_color: Vec3, sun_a: Vec3, sun_b: Vec3, fog: (f32, f32, Vec3)) -> Self {
        let f = b.flags;
        let y = sun.y.clamp(-1.0, 1.0);
        // A: the sun record's light colour (836); B starts as its colour at 848 (oldcanyon's memory).
        let a = sun_a;
        let k = if f & 0x80 != 0 && f & 0x400 == 0 { 0.2 * b.haze_amount } else { 0.0 };
        let (c324, c330, c378) = if f & 8 != 0 {
            (b.sky_color, b.horizon_color, 6.0)
        } else {
            let c324 = if y >= 0.0 {
                hls((145.0 + 55.0 * (1.0 - y)) / 255.0, 64.0 * (y + 1.0) / 255.0, 0.941_176_5)
            } else if 1.0 + 2.0 * y <= 0.0 {
                Vec3::ZERO
            } else {
                hls((200.0 + 55.0 * y) / 255.0, 64.0 * (1.0 + 2.0 * y) / 255.0, 0.941_176_5)
            };
            let c330 = if y > 0.5 {
                Vec3::new(1.0, 1.0, (128.0 + 127.0 * (2.0 * y - 1.0)) / 255.0)
            } else if y > 0.0 {
                Vec3::new(1.0, 512.0 * y / 255.0, 256.0 * y / 255.0)
            } else {
                Vec3::new(y + 1.0, 0.0, 0.0)
            };
            let c378 = if f & 4 != 0 { 4.0 + 6.0 * (1.0 - y) - 2.0 * k } else { 3.0 - k };
            (c324, c330, c378)
        };
        let braw = if f & 4 != 0 {
            // Darker skies at night: the dome's B is (1, 1, 1) in memory with A = (1, 1, 1) (gdb at the
            // dome's entry, workdata/skydome.sh: materials1, sun y -0.5608, and rendertut, -0.4953), so the
            // night branch's HLS(1, (140 + 128y)/255, y + 1) comes out white (hue exactly 1); our conversion
            // gave (0.385, 0.150, 0.150) and B (0.69, 0.575, 0.575). On the ray (-0.7463, 0.1684, -0.6440)
            // of materials1 Bryce's dome is (0.0269, 0.0221, 0.0221) (workdata/domestages3.sh), ours was
            // (0.0198, 0.0125, 0.0125). REBORN_DARKNIGHTB keeps the conversion.
            if y >= 0.0 {
                hls((140.0 + 115.0 * (1.0 - y)) / 255.0, (200.0 - 60.0 * (1.0 - y)) / 255.0, 1.0)
            } else if crate::envflag::flag("REBORN_DARKNIGHTB") {
                hls(1.0, (140.0 + 128.0 * y) / 255.0, y + 1.0)
            } else if crate::envflag::flag("REBORN_DARKNIGHTWHITE") {
                Vec3::ONE
            } else {
                // The conversion (0x5cbd60) writes nothing for a hue of exactly 1 (sector 6: `cmp eax, 5;
                // ja 0x5cbe84`), so B stays the sun's own (0x58f208), white in those two. gdb at the
                // dome in channelmarker's right view (real/vr_chm3): B (205, 136.5, 154.5) / 255, half
                // of A and the record's (169, 42, 81).
                sun_b
            }
        } else if f & 2 != 0 {
            if y >= 0.0 { hls((160.0 + 60.0 * (1.0 - y)) / 255.0, 0.784_313_7, 1.0) } else { hls(0.862_745_1, (200.0 + 128.0 * y) / 255.0, y + 1.0) }
        } else {
            sun_b
        };
        // Soft and Darker average their B with A; Custom keeps the sun's colour as it is.
        let bcol = if f & 6 != 0 { (a + braw) * 0.5 } else { braw };
        let c = Vec3::new(-0.5 * y, -0.5 * y, -0.625 * y);
        let mut c3f0 = (-10.0 * c324.max_element()).exp();
        // A moon with a phase glows less (0x58f86a..0x58f8ea), down to its earthshine.
        if f & 0x40000 != 0 && !crate::envflag::flag("REBORN_NOPHASE") {
            let x = if b.phase[0] > 180.0 { 360.0 - b.phase[0] } else { b.phase[0] };
            c3f0 *= (x / 180.0 * -5.770_78 * std::f32::consts::LN_2).exp().max(b.phase[1]);
        }
        let avg = (haze_color.x + haze_color.y + haze_color.z) * 0.333_333;
        let r = 1.0 - (-2.4 * b.haze_amount).exp();
        // The haze colours use the selected light's height: the sun by day, the moon (-sun) by night.
        let ys = y.abs();
        let aa = (2.0 - 4.0 * ys).max(0.5);
        let mm = (4.0 * ys).max(0.5);
        let c574 = Vec3::new(((aa - 1.0) * avg + 1.0) * r, r, ((mm - 1.0) * avg + 1.0) * r);
        ExactDome {
            sun,
            c324,
            c330,
            b: bcol,
            a,
            c,
            c378,
            c380: 1.0,
            c3f0,
            c4c0: 0.5 * k,
            c418: b.sizes[0],
            c420: b.sizes[1],
            c438: b.sizes[2],
            c440: b.sizes[3],
            c448: b.sizes[4],
            haze: b.haze_amount,
            scale: b.scale,
            c558: 4.882_812_5,
            c560: 390.625 - 76.171_875 * b.haze_amount,
            c568: haze_color,
            c574,
            flags: f,
            fog_height: fog.0,
            fog_density: fog.1,
            fog_color: fog.2,
            // Stars: flags 0x8000 with a star or comet count (0x591427..0x591465, set-up 0x59046b..).
            tint_k: b.tint_k,
            phase: b.phase,
            bow: b.bow,
            stars: (f & 0x8000 != 0 && (b.stars.1 != 0 || b.stars.2 != 0) && !crate::envflag::flag("REBORN_NOSTARS")).then(|| star_field(b.stars)),
            moon: (f & 0x20000 != 0).then(moon_image).flatten(),
        }
    }

    /// The night colour C (memory +0x3dc). At night the sky set-up copies it into the sun object's
    /// light colour (0x590222..: sun +0xbb0), which then lights surfaces with intensity 287/255.
    /// The night light's colour: the clamped night colour sky+0x3d0 = min(C, (0.374, 0.374, 0.438)), which
    /// the set-up selects (sky+0x4a8) and copies into the sun object (0x590222; static decode in
    /// docs/re-notes/moon.md). gdb light loop on lighttut (workdata/lightpx.sh lighttut 240 315): colour
    /// (0.3599, 0.3599, 0.4380), I 1.1255, where C is (0.3599, 0.3599, 0.4496). REBORN_NIGHTCRAW keeps C.
    pub fn night_light(&self) -> Vec3 {
        if crate::envflag::flag("REBORN_NIGHTCRAW") {
            return self.c;
        }
        self.c.min(Vec3::new(0.374, 0.374, 0.438))
    }

    pub fn color(&self, d: Vec3) -> Vec3 {
        self.color_from(d, 0.0)
    }

    /// Sky colour along `d` for a ray starting at height `oy` (ground fog depends on it).
    pub fn color_from(&self, d: Vec3, oy: f32) -> Vec3 {
        self.color_full(d, Vec3::new(0.0, oy, 0.0), None)
    }

    pub fn color_full(&self, d: Vec3, origin: Vec3, clouds: Option<&ExactClouds>) -> Vec3 {
        let oy = origin.y;
        let pw = |x: f32, e: f32| if x > 0.0 { x.powf(e) } else { 0.0 };
        let s = d.dot(self.sun);
        let u = (s + 1.0) * 0.5;
        let w = (1.0 - d.y.abs()).powi(2);
        let f = self.flags;
        let (mut dsun, mut _dmoon) = (self.c418, self.c418);
        if f & 0x100000 != 0 {
            dsun = self.c418 + (self.c420 - self.c418) * (1.0 - self.sun.y.abs()).powi(3);
            _dmoon = dsun;
        }
        let mut col = self.c324.lerp(self.c330, (self.c4c0 * w).min(1.0));
        col = col.lerp(self.b, self.c380 * pw(u, self.c378));
        // Sun halos at 22° (flag 0x10000) and 46° (0x2000000), rainbow-tinted (0x5917b4, 0x5919fe).
        for (flag, r, wd, k) in [(0x10000u32, 22.0f32, self.c440, 0.9f32), (0x200_0000, 46.0, self.c448, 0.06)] {
            if f & flag == 0 {
                continue;
            }
            let c30 = (r - 0.2 * wd).to_radians().cos();
            let c48 = r.to_radians().cos();
            let c38 = (0.8 * wd + r).to_radians().cos();
            if s > c38 && s < c30 {
                let hc = hls(((s - c38) / (c30 - c38)).rem_euclid(1.0), 0.5, 0.5);
                let h = hc.lerp(self.b, 0.95);
                let fr = if s < c48 { 1.0 - (c48 - s) / (c48 - c38) } else { 1.0 - (s - c48) / (c30 - c48) };
                col = col.lerp(h, fr * self.c438 * k * self.c380);
            }
        }
        let thr = (1.22f32 * dsun).to_radians().cos().min(0.999_402_95);
        col = if s < thr { col.lerp(self.a, pw(u * u, 85.0) * self.c380) } else { col.lerp(self.a, self.c380) };
        // Inside the disc proper (d·sun >= the unclamped cos(1.22°·size), [esp+0xe8]) Bryce adds 0.30518
        // (0x62aac0, the moon's K) to all three channels after that lerp (0x591cd9..0x591d2b). gdb on
        // watertest (workdata/domestages3.sh, ray (0.7374, 0.1490, -0.6588)): colour after the sun stage
        // (1.5661, 1.2791, 0.7850) against ours (1.1999, 0.9129, 0.4188), 0.3662 = 1.2 × 0.30518 apart.
        // REBORN_NOSUNDISCK leaves it out.
        if s >= thr && s >= (1.22f32 * dsun).to_radians().cos() && !crate::envflag::flag("REBORN_NOSUNDISCK") {
            col += Vec3::splat(0.305_180_44);
        }
        col *= 0.7 + 0.5 * u;
        let v = (1.0 - s) * 0.5; // night direction is -sun
        let q = pw(v, self.c378);
        col = col.lerp(self.c, q * q * self.c3f0);
        // The moon (docs/re-notes/moon.md, static decode of 0x591ee8..0x592baf): N = −sun. Its 22° / 46°
        // rings are the sun's with N, C and c3f0 (0x591ee8..0x5923d6; the 46° one only inside the 0x10000
        // block). REBORN_NOMOON skips rings and disc.
        let moon_on = !crate::envflag::flag("REBORN_NOMOON");
        let nm = -self.sun;
        let sm = d.dot(nm);
        if moon_on && f & 0x10000 != 0 {
            for (on, r, wd, k) in [(true, 22.0f32, self.c440, 0.9f32), (f & 0x200_0000 != 0, 46.0, self.c448, 0.06)] {
                if !on {
                    continue;
                }
                let c_in = (r - 0.2 * wd).to_radians().cos();
                let c_mid = r.to_radians().cos();
                let c_out = (0.8 * wd + r).to_radians().cos();
                if sm > c_out && sm < c_in {
                    let hc = hls(((sm - c_out) / (c_in - c_out)).rem_euclid(1.0), 0.5, 0.5);
                    let h = hc.lerp(self.c, 0.95);
                    let fr = if sm < c_mid { 1.0 - (c_mid - sm) / (c_mid - c_out) } else { 1.0 - (sm - c_mid) / (c_in - c_mid) };
                    col = col.lerp(h, fr * self.c438 * k * self.c3f0);
                }
            }
        }
        col += (self.c + Vec3::new(0.054_688_33, 0.066_407_26, 0.125_001_9)) * (pw(v, 120.0) * self.c3f0);
        // The disc (0x592448..0x592baf): inside cos(1.8°·size) of N; gnomonic (U, V) across the disc; with
        // flag 0x20000 the picture multiplies sky + 0.30518·tint by ((texel − 28)·0.55 + 148.3)/255, without
        // it a plain +0.30518 with a two-step rim.
        // With the phase (flag 0x40000, 0x592661..0x5927d3) the disc comes in by F, earthshine up to 1:
        // oldcanyon and thelight have it. REBORN_NOPHASE draws every moon full.
        let mut in_moon = false;
        let rad_m = (1.8f32 * _dmoon).to_radians();
        if moon_on && sm >= rad_m.cos() {
            in_moon = true;
            const K: f32 = 0.305_180_44;
            let mut m = col;
            let p = d / sm;
            let h = nm.y.hypot(nm.z);
            let (w, vy) = if h > 1e-7 {
                let (a, b) = (nm.z / h, nm.y / h);
                (b * p.y + a * p.z, a * p.y - b * p.z)
            } else {
                (p.z, p.y)
            };
            let tan_m = rad_m.tan();
            let (uu, vv) = ((h * p.x - nm.x * w) / tan_m, vy / tan_m);
            let lit = if f & 0x40000 != 0 && !crate::envflag::flag("REBORN_NOPHASE") {
                let [angle, shine, tilt, hard] = self.phase;
                let n = Vec3::new(uu, vv, -(uu.hypot(vv) * std::f32::consts::FRAC_PI_2).cos()).normalize_or_zero();
                let (al, be) = (angle.to_radians(), tilt.to_radians());
                let l = Vec3::new(-be.cos() * al.sin(), -be.sin() * al.sin(), -al.cos());
                shine + (1.0 - shine) * pw(n.dot(l), hard)
            } else {
                1.0
            };
            if let (true, Some(img)) = (f & 0x20000 != 0, self.moon.as_ref()) {
                m += (Vec3::ONE + (self.c330 - Vec3::ONE) * (1.0 - d.y.abs()).powi(3)) * K;
                let frac = |x: f32| {
                    let u = x - x.trunc() + 1.0;
                    if u >= 1.0 { u - 1.0 } else { u }
                };
                let flip = crate::envflag::flag("REBORN_MOONFLIPV");
                let uu = if crate::envflag::flag("REBORN_MOONFLIPU") { -uu } else { uu };
                let (px, py) = (frac(0.49 * uu + 0.5) * 255.0, frac(if flip { 0.5 + 0.49 * vv } else { 0.5 - 0.49 * vv }) * 255.0);
                let (ix, iy) = (px.trunc() as usize, py.trunc() as usize);
                let (wx, wy) = (((px - ix as f32) * 256.0) as i32, ((py - iy as f32) * 256.0) as i32);
                let at = |x: usize, y: usize, c: usize| img.px[y.min(255) * 256 + x.min(255)][c] as i32;
                let mut t = [0.0f32; 3];
                for (c, tc) in t.iter_mut().enumerate() {
                    let a = at(ix, iy, c) + (((at(ix + 1, iy, c) - at(ix, iy, c)) * wx) >> 8);
                    let b = at(ix, iy + 1, c) + (((at(ix + 1, iy + 1, c) - at(ix, iy + 1, c)) * wx) >> 8);
                    *tc = ((a + (((b - a) * wy) >> 8)) & 0xff) as f32;
                }
                m *= (Vec3::from(t) - Vec3::splat(28.0)) * (0.55 / 255.0) + Vec3::splat(148.3 / 255.0);
            } else {
                let c0 = rad_m.cos();
                if sm >= c0 + 8.661_383e-5 {
                    m.x += K;
                }
                if sm >= c0 + 4.190_905e-5 {
                    m.y += K;
                }
                m.z += K;
            }
            col += (m - col) * lit;
        }
        // Star visibility f (0x591476..0x5937fe): fades toward the horizon with haze, 0 in the sun disc,
        // dimmed by the dome's brightness and by cloud cover.
        let dbg = std::env::var("REBORN_DOMESTAGES").ok().and_then(|v| {
            let q: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
            (q.len() == 4 && (d - Vec3::new(q[0], q[1], q[2])).abs().max_element() < q[3]).then_some(())
        }).is_some();
        if dbg { eprintln!("DOME after sun/moon {col:.4}"); }
        let mut fv = 1.0f32;
        if self.stars.is_some() {
            let a = ((d.y.abs().min(1.0).acos() - std::f32::consts::FRAC_PI_4) * 4.0 / std::f32::consts::PI).max(0.0);
            fv = 1.0 - (1.2 * a * (1.0 - (-20.0 * self.haze).exp())).clamp(0.0, 1.0);
            if s >= thr || in_moon {
                fv = 0.0;
            }
            fv *= 1.0 - (3.8 * col.max_element()).clamp(0.0, 1.0);
        }
        if let Some(cl) = clouds {
            let (c2, kh, kl) = cl.apply_k(col, origin, d, self.sun.y.clamp(-1.0, 1.0), self.a, self.c330, f, u, self.sun);
            col = c2;
            if let Some(kh) = kh {
                fv *= 1.0 - (1.0 - (-10.0 * kh).exp()).clamp(0.0, 1.0);
            }
            if let Some(kl) = kl {
                fv *= 1.0 - (1.0 - (-10.0 * kl.min(1.0)).exp()).clamp(0.0, 1.0);
            }
        }
        if dbg { eprintln!("DOME after clouds {col:.4}"); }
        if let Some(sf) = &self.stars {
            col = sf.apply(col, d, fv.clamp(0.0, 1.0), self.sun, self.haze, self.c574, self.c568);
        }
        // Ground fog and haze along the ray (0x594620, called by the dome's tail 0x5940ff with
        // t = scale / (2·d.y)).
        // An exactly level ray (the antialiasing sample at the top edge of the horizon row when the camera
        // is level: d.y = 0) has t = |scale / (2 d.y)| without bound and takes the full haze; it was left
        // unhazed, a dark sample in every pixel of that row (bouncingbal and pendulum row 240: reference
        // (252, 254, 254), ours (222, 225, 242); the other seven samples equal Bryce's centre sample
        // (0.99255, 0.99990, 1.0), workdata/disktreep.sh bouncingbal 100 240). REBORN_LEVELRAYRAW keeps it.
        if d.y != 0.0 {
            col = self.along(col, oy, d, (self.scale / (2.0 * d.y)).abs());
        } else if !crate::envflag::flag("REBORN_LEVELRAYRAW") {
            col = self.along(col, oy, Vec3::new(d.x, 1e-12, d.z), (self.scale / 2e-12).abs());
        }
        col
    }
}

impl Default for Sky {
    fn default() -> Self {
        Sky {
            zenith: Vec3::new(0.10, 0.25, 0.62),
            horizon: Vec3::new(0.70, 0.80, 0.92),
            sun_dir: Vec3::new(-0.6, 0.45, -0.55).normalize(),
            sun_color: Vec3::new(1.0, 0.95, 0.85) * 1.15,
            sun_in_loop: true,
            sun_size: 0.9995,
            surface_ambient: 1.0,
            fill: Vec3::ZERO,
            exact_clouds: None,
            sun_rec_a: Vec3::ONE,
            fog_density_raw: 0.0,
            air_density: 0.5,
            sun_rec_b: Vec3::ONE,
            ambient: Vec3::new(0.45, 0.52, 0.65),
            cloud_cover: 0.45,
            cloud_height: 400.0,
            cloud_scale: 900.0,
            haze_density: 0.0012,
            haze_color: Vec3::new(0.72, 0.80, 0.90),
            fog_density: 0.0,
            fog_height: 5.0,
            fog_color: Vec3::new(0.85, 0.87, 0.9),
            shadow_intensity: 0.85,
            raw: None,
            flags: 0x80,
            sun_record: None,
            cloud_motion: None,
            sun_moon: None,
            moon_angles: None,
            sun_word: None,
            diffuse_floor: 0.0,
            exact_fill: false,
            fill_c392: Vec3::ZERO,
            plain: Vec3::new(0.2, 0.2, 1.0),
            cloud_c280: Vec3::ONE,
            noise: Noise::new(1999),
            bryce: None,
            night: 0.0,
            day_sun_color: None,
            bryce_clouds: None,
        }
    }
}

impl Sky {
    /// With Textures off the document's sky has its bit 0x800 (0x412a5f): one colour (0x5913fe),
    /// no haze and no fog (0x594669) and no cloud shadows (0x59417e). Real duck: real/bt3.
    /// REBORN_FLATSKY_OFF: as with textures, as before.
    pub fn untextured(&mut self) {
        if let Some(b) = self.bryce.as_mut().filter(|_| !crate::envflag::flag("REBORN_FLATSKY_OFF")) {
            b.flags |= 0x800;
        }
    }

    /// Night for a sun under the horizon. `sun_dir` is the sun's own direction and `sun_color`
    /// its day colour on entry; true when night was set (the importer, and the app when Link Sun
    /// to View carries the sun under the horizon with the camera).
    pub fn resolve_night(&mut self) -> bool {
        // Sun below the horizon: Bryce switches to night; the moon (opposite the sun) lights the scene.
        // With the atmosphere off too (0x5901d0 asks for no mode): brycetitleart's top view, where its
        // linked sun is under the horizon, has the air lit by (0.374, 0.374, 0.438) (real/op_brycetitleart
        // s2). REBORN_OFFNONIGHT: not then, as before.
        let off = |b: BryceDome| b.mode == crate::sky::SkyMode::AtmosphereOff && crate::envflag::flag("REBORN_OFFNONIGHT");
        if self.sun_dir.y < 0.0 && self.bryce.is_some_and(|b| !off(b)) && !crate::envflag::flag("REBORN_NONIGHT") {
            let envk = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
            self.night = (-self.sun_dir.y * envk("REBORN_NIGHTK", 4.0)).clamp(0.0, 1.0);
            self.sun_dir = -self.sun_dir;
            // Bryce lights the night with the dome's night colour C (sun +0xbb0 = sky +0x3dc, copied at
            // 0x590222) at intensity 287/255: wetdune2's light loop (gdb at 0x5e28b9) has colour
            // (0.2762, 0.2762, 0.3452) = C. The fitted half sun colour stays for REBORN_MOONK / non-exact skies.
            let exact_night = self.bryce.filter(|_| !crate::envflag::flag("REBORN_MOONK")).map(|b| {
                crate::sky::ExactDome::new(&b, -self.sun_dir, self.haze_color, self.sun_rec_a, self.sun_rec_b, (self.fog_height, self.fog_density_raw, self.fog_color)).night_light()
            });
            // The night colour does not depend on the sun's own colour: dockworld4's sun record colour is black
            // and Bryce's light loop still has the sun object at colour (0.3349, 0.3349, 0.4186), I 1.1255
            // (workdata/lightprobe.sh at (12.857, 4.526, 4.060)); on the ray (0.961599, −0.191990, 0.196131)
            // Bryce's (0.1559, 0.0956, 0.0743) is our far lamp's (0.1095, 0.0671, 0.0486) plus base · N·L 0.253 ·
            // 1.1255 · that colour. REBORN_NIGHTSUNCOL keeps "no moonlight under a black sun".
            match exact_night {
                Some(c) if self.sun_color != Vec3::ZERO || !crate::envflag::flag("REBORN_NIGHTSUNCOL") => self.sun_color = c * (287.0 / 255.0),
                _ => self.sun_color *= envk("REBORN_MOONK", 0.5),
            }
            return true;
        }
        false
    }

    /// The sky of a side view: no haze. The original sets flag 0x400 for it (duck from the top, gdb at
    /// 0x594f1b, real/vfe: 0xa004683 where the file has 0xa004283), which also keeps the rainbow off the
    /// open sky (0x5940a8). REBORN_SIDEBOW: the bow stays there.
    pub fn no_haze(&mut self) {
        if let Some(d) = &mut self.bryce {
            d.haze_amount = 0.0;
            if !crate::envflag::flag("REBORN_SIDEBOW") {
                d.flags |= 0x400;
            }
        }
    }

    /// The fill light built from the dome colours where the sky's flags ask for it.
    pub fn resolve_fill(&mut self) {
        // Flag 0x100 without 8: Bryce builds the fill from the dome colours (fill_non8).
        if let Some(b) = self.bryce.as_ref() {
            if b.flags & 0x100 != 0 && b.flags & 8 == 0 && !crate::envflag::flag("REBORN_OLDFILL") && !crate::envflag::flag("REBORN_NOFILL") {
                if let Some(f) = self.fill_non8() {
                    self.fill = f;
                    self.exact_fill = true;
                }
            }
        }
    }

    /// Colour seen looking along `dir` with nothing in the way.
    pub fn background(&self, origin: Vec3, dir: Vec3) -> Vec3 {
        self.background_from(origin, dir, origin)
    }

    /// Hands linked clouds the camera in use.
    pub fn link_clouds(&mut self, eye: Vec3) {
        let on = self.bryce.is_some_and(|b| b.flags & 0x80000 != 0) && !crate::envflag::flag("REBORN_NOCLOUDLINK");
        if let Some(c) = &mut self.exact_clouds {
            c.eye = if on { (eye.x as f64, eye.z as f64) } else { (0.0, 0.0) };
        }
    }

    /// The background for a ray that starts at `own` on the line from `origin`, where its haze starts.
    pub fn background_from(&self, origin: Vec3, dir: Vec3, own: Vec3) -> Vec3 {
        if crate::envflag::flag("REBORN_SKYELEV") {
            return Vec3::splat(dir.y.max(0.0));
        }
        let up = dir.y.max(0.0);
        let t = up.powf(0.45);
        let mut c = self.horizon.lerp(self.zenith, t);
        if dir.y < 0.0 {
            // Below the horizon with no ground: fade to a darker haze.
            c = self.horizon * 0.8;
        }
        if let Some(b) = &self.bryce {
            if b.flags & 0x800 != 0 {
                return self.plain;
            }
            let exact_ok = match std::env::var("REBORN_EXACTDOME").as_deref() {
                Ok("all") => b.mode != SkyMode::AtmosphereOff,
                Ok("withoff") => true,
                Ok("off") => false,
                // Verified so far: day skies in Soft mode (terrain1 matches Bryce's sky to ~0.005).
                // Verified so far: day skies in Soft and Darker modes (terrain1, discogateway: every
                // set-up value equals Bryce's in memory).
                // Night: the same routine (lighttut's night sky checked in memory and against its
                // reference pixels to ~0.03).
                // Custom skies by day (flag 8 colours, halos; oldcanyon checked in memory) and by night
                // (wetdune2: every set-up value read at 0x5913c0 equals ExactDome's; REBORN_NOCUSTOMNIGHT
                // keeps the fitted night). Fogged skies (oldcanyon's ground fog) are not verified yet.
                Ok("softdark") => matches!(b.mode, SkyMode::Soft | SkyMode::Darker),
                _ => matches!(b.mode, SkyMode::Soft | SkyMode::Darker) || (b.mode == SkyMode::Custom && (self.night == 0.0 || !crate::envflag::flag("REBORN_NOCUSTOMNIGHT"))),
            };
            if exact_ok {
                // At night the importer turns sun_dir into the moon's direction; Bryce's sky works
                // from the sun itself.
                let sun = if self.night > 0.0 { -self.sun_dir } else { self.sun_dir };
                let ex = ExactDome::new(b, sun, self.haze_color, self.sun_rec_a, self.sun_rec_b, (self.fog_height, self.fog_density_raw, self.fog_color));
                if crate::envflag::flag("REBORN_DOMEDEBUG") {
                    static ONCE: std::sync::Once = std::sync::Once::new();
                    ONCE.call_once(|| eprintln!("dome {ex:?}"));
                }
                let mut c = ex.color_full(dir, origin, self.exact_clouds.as_ref());
                if let (None, Some(cl)) = (&self.exact_clouds, &self.bryce_clouds) {
                    if let Some(k) = cl.coverage(origin, dir) {
                        c = c.lerp(cl.color * (1.0 - 0.75 * self.night), k);
                    }
                }
                return ex.rainbow_behind(c, own, dir);
            }
            let mut c = self.bryce_dome(b, dir);
            // With the atmosphere off the background still goes through the haze and fog of the surface
            // routine, as a surface infinitely far away (the result no longer changes beyond ~1000 units).
            // calypsospacebase (haze 0.20, colour (0.37, 0.44, 0.47), fog 0.020 at 3.5), column x = 560 of its
            // reference from y = 100 down to the horizon at 148: (10, 36, 62), (16, 41, 64), (24, 47, 68),
            // (35, 56, 74), (66, 82, 92); this gives (11, 37, 62), (16, 41, 65), (25, 48, 69), (36, 56, 74), (66,
            // 82, 92), the flat background colour (4, 32, 59) everywhere. REBORN_OFFDOMEFLAT keeps it flat.
            if b.mode == SkyMode::AtmosphereOff && !crate::envflag::flag("REBORN_OFFDOMEFLAT") && !crate::envflag::flag("REBORN_FITHAZEOFF") {
                let sun = if self.night > 0.0 { -self.sun_dir } else { self.sun_dir };
                let ex = ExactDome::new(b, sun, self.haze_color, self.sun_rec_a, self.sun_rec_b, (self.fog_height, self.fog_density_raw, self.fog_color));
                // The path length is the dome tail's own, scale / (2·d.y) (0x5940ff), not an endless one: the
                // ground fog of a ray that starts under the fog's top and climbs out of it is then a few
                // per cent, not all of it. gdb, calypsospacebase's Render to Disk pixel (362, 190)
                // (workdata/diskhaze.sh): the ray reflected off a tower at (-8.85263, 1.79247, 29.16891),
                // direction (0.85815, 0.34277, -0.38222), reaches 0x594620 from the dome (return 0x594104)
                // with t = 14.245011 = 9.765625 / (2 x 0.34277), colour (0.01569, 0.12549, 0.23137) ->
                // (0.04220, 0.13907, 0.23787): fog fraction 0.0325 (H 3.5, density 0.02). With an endless
                // path ours returned the fog's colour, (0.7137, 0.4548, 0.3772). REBORN_OFFDOMEHAZE=<distance>
                // sets a fixed path (1e5 was the old one).
                let dist = std::env::var("REBORN_OFFDOMEHAZE").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(if dir.y != 0.0 { (ex.scale / (2.0 * dir.y)).abs() } else { 1.0e12 });
                c = ex.rainbow_behind(ex.along(c, origin.y, dir, dist), own, dir);
            }
            // Sun disc (about 2.2° radius in reference renders) with a soft halo.
            if b.mode != SkyMode::AtmosphereOff && self.night == 0.0 && !crate::envflag::flag("REBORN_NOSUNDISC") {
                let cs = dir.dot(self.sun_dir);
                if cs > 0.99925 {
                    c = self.sun_color.min(Vec3::ONE) * 1.2;
                } else if cs > 0.0 {
                    c += self.sun_color * (cs.powf(800.0) * 0.6 + cs.powf(40.0) * 0.12);
                }
            }
            if let Some(cl) = &self.bryce_clouds {
                if let Some(k) = cl.coverage(origin, dir) {
                    c = c.lerp(cl.color * (1.0 - 0.75 * self.night), k);
                }
            }
            return c;
        }

        // Sun disk and glow.
        let cos_sun = dir.dot(self.sun_dir);
        if cos_sun > self.sun_size {
            c = self.sun_color * 4.0;
        } else {
            let glow = cos_sun.max(0.0).powf(300.0) * 0.8 + cos_sun.max(0.0).powf(12.0) * 0.18;
            c += self.sun_color * glow;
        }

        // Cloud layer: a horizontal plane sampled with fractal noise.
        if self.cloud_cover > 0.0 && dir.y > 0.01 {
            let t = (self.cloud_height - origin.y) / dir.y;
            if t > 0.0 {
                let p = origin + dir * t;
                let q = p / self.cloud_scale;
                let n = self.noise.fbm(Vec3::new(q.x, 0.0, q.z), 7, 2.1, 0.5) * 0.5 + 0.5;
                let threshold = 1.0 - self.cloud_cover;
                let density = ((n - threshold) / (1.0 - threshold + 1e-4)).clamp(0.0, 1.0);
                let density = density.powf(0.7);
                // Self-shadowing: sample towards the sun.
                let ps = q + Vec3::new(self.sun_dir.x, 0.0, self.sun_dir.z) * 0.04;
                let ns = self.noise.fbm(Vec3::new(ps.x, 0.0, ps.z), 7, 2.1, 0.5) * 0.5 + 0.5;
                let shade = 1.0 - ((ns - threshold) / (1.0 - threshold + 1e-4)).clamp(0.0, 1.0) * 0.45;
                let base = self.bryce.map_or(Vec3::ONE, |b| b.cloud_color);
                let cloud = base * shade * 1.05 + self.sun_color * 0.08;
                // Distant clouds melt into the horizon.
                let fade = (dir.y * 6.0).clamp(0.0, 1.0);
                c = c.lerp(cloud, density * fade);
            }
        }
        c
    }

    /// 0..1: how much sunset colour a low sun gives (1 below 6° elevation, 0 above 18°).
    /// Colour Bryce gives white haze over surfaces, by sun elevation. Measured by rendering a
    /// black floor in Bryce with the sun at 5-88° (and at three azimuths, which don't matter):
    /// green stays at 0.826, red falls from 1.246 at 5° to 0.444 at 25°, blue rises from 0.444 at
    /// 5° to 2.22 overhead (docs/br3-format.md "Haze colour").
    pub fn haze_tint(&self) -> Vec3 {
        let el = self.sun_dir.y.clamp(-1.0, 1.0).asin().to_degrees();
        let interp = |xs: &[f32], ys: &[f32], x: f32| {
            if x <= xs[0] {
                return ys[0];
            }
            for k in 1..xs.len() {
                if x <= xs[k] {
                    let t = (x - xs[k - 1]) / (xs[k] - xs[k - 1]);
                    return ys[k - 1] + (ys[k] - ys[k - 1]) * t;
                }
            }
            ys[ys.len() - 1]
        };
        let r = interp(&[5.0, 15.0, 25.0], &[1.246, 0.802, 0.444], el);
        let b = interp(&[5.0, 15.0, 25.0, 35.0, 50.0, 70.0, 88.0], &[0.444, 0.851, 1.27, 1.578, 1.911, 2.146, 2.22], el);
        Vec3::new(r, 0.826, b)
    }

    /// Soft sky with sky flag 0x200 clear (camerascene, camerascenecompleted): a much brighter,
    /// lavender dome with a wide glow around the sun. Measured in Bryce (default sky colour, haze
    /// 0.4) with the sun at 3-85 degrees through a 137-degree lens; per sun elevation and channel,
    /// colour = a + b·exp(-angle_to_sun/50°) + c·exp(-view_elevation/4°), haze included
    /// (mean error under 0.02). docs/br3-format.md "Sky with flag 0x200 clear".
    fn soft_open_dome(&self, dir: Vec3) -> Vec3 {
        const SE: [f32; 6] = [3.0, 10.0, 20.0, 35.0, 60.0, 85.0];
        // [sun elevation][channel] = (a, b, c)
        const T: [[(f32, f32, f32); 3]; 6] = [
            [(0.355, 1.256, 0.107), (0.176, 1.027, 0.141), (0.457, 1.114, 0.021)],
            [(0.322, 1.265, 0.097), (0.201, 0.980, 0.135), (0.509, 1.081, 0.023)],
            [(0.264, 1.222, 0.062), (0.217, 0.945, 0.139), (0.608, 0.910, 0.035)],
            [(0.159, 1.178, 0.074), (0.195, 0.986, 0.180), (0.736, 0.681, 0.029)],
            [(-0.087, 1.589, 0.176), (0.306, 1.022, 0.203), (0.945, 0.144, 0.007)],
            [(-0.225, 2.040, 0.284), (0.375, 1.236, 0.215), (0.752, 1.039, 0.060)],
        ];
        let se = self.sun_dir.y.clamp(-1.0, 1.0).asin().to_degrees().clamp(SE[0], SE[5]);
        let k = (0..5).find(|&k| se <= SE[k + 1]).unwrap_or(4);
        let t = (se - SE[k]) / (SE[k + 1] - SE[k]);
        let de = dir.y.clamp(-1.0, 1.0).asin().to_degrees().max(0.0);
        let gamma = dir.normalize_or_zero().dot(self.sun_dir).clamp(-1.0, 1.0).acos().to_degrees();
        let (g, h) = ((-gamma / 50.0).exp(), (-de / 4.0).exp());
        let ch = |i: usize| {
            let (a0, b0, c0) = T[k][i];
            let (a1, b1, c1) = T[k + 1][i];
            let (a, b, c) = (a0 + (a1 - a0) * t, b0 + (b1 - b0) * t, c0 + (c1 - c0) * t);
            (a + b * g + c * h).clamp(0.0, 1.0)
        };
        Vec3::new(ch(0), ch(1), ch(2))
    }

    pub fn sunset(&self) -> f32 {
        if crate::envflag::flag("REBORN_NOSUNSET") {
            return 0.0;
        }
        let elev = self.sun_dir.y.clamp(-1.0, 1.0).asin().to_degrees();
        if elev < -2.0 {
            return 0.0;
        }
        ((18.0 - elev) / 12.0).clamp(0.0, 1.0)
    }

    /// Bryce 3D sky dome, fitted to renders from the original program (default scene,
    /// haze 0 / 0.4 / 2.9). See docs/br3-format.md "Sky model".
    fn bryce_dome(&self, b: &BryceDome, dir: Vec3) -> Vec3 {
        let horiz = Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero();
        let sun_h = Vec3::new(self.sun_dir.x, 0.0, self.sun_dir.z).normalize_or_zero();
        let toward_sun = horiz.dot(sun_h);
        let c = b.sky_color.max(Vec3::ZERO);
        if b.mode == SkyMode::Soft && b.flags & 0x200 == 0 && self.night == 0.0 && !crate::envflag::flag("REBORN_OLDSOFT") {
            return self.soft_open_dome(dir);
        }
        let dome = match b.mode {
            SkyMode::Soft => Vec3::new(c.x.powf(1.6), c.y.powf(1.6), c.z.powf(1.6)) * 0.68 * (1.0 + 0.12 * toward_sun),
            SkyMode::Darker => Vec3::new(c.x.powf(1.8), c.y.powf(1.8), c.z.powf(1.8)) * 0.62 * (1.0 + 0.08 * toward_sun),
            SkyMode::Custom | SkyMode::AtmosphereOff => c,
        };
        // Low sun in the Soft / Darker skies: a warm sunset cast over the whole dome (fitted to
        // reference renders with the sun 2-12° up: warmer red, less blue).
        let dome = if matches!(b.mode, SkyMode::Soft | SkyMode::Darker) && self.night == 0.0 {
            let s = self.sunset();
            dome * Vec3::new(1.0, 1.0, 1.0 - 0.3 * s) + Vec3::new(0.45, 0.22, 0.02) * s
        } else {
            dome
        };
        // Sun below the horizon: night dome (references: about (0.13, 0.13, 0.18) at the zenith).
        // Measured on lighttut renders by Bryce with the sky patched (night1..night6): the Soft night
        // dome is (0.8, 0.8, 1.0)·(0.072 + 0.22·y) for elevations y up to about 0.5; the Darker one
        // is black apart from its haze. (Custom keeps the older fitted colour.)
        let old_night = crate::envflag::flag("REBORN_OLDNIGHT");
        let night_col = match b.mode {
            _ if old_night => Vec3::new(0.13, 0.135, 0.19),
            SkyMode::Soft => Vec3::new(0.8, 0.8, 1.0) * (0.072 + 0.22 * dir.y.clamp(0.0, 0.6)),
            SkyMode::Darker => Vec3::ZERO,
            _ => Vec3::new(0.13, 0.135, 0.19),
        };
        // The plain colour of a sky with its atmosphere off has no night.
        let dome = dome.lerp(night_col, if b.mode == SkyMode::AtmosphereOff { 0.0 } else { self.night });
        if b.mode == SkyMode::AtmosphereOff || b.haze_amount <= 0.0 {
            return dome;
        }
        // Haze over the dome, fitted to original renders (rms 0.015):
        // f = 1 - exp(-A / (tan(elevation) + B)^0.8), A = 0.0628 a^0.652, B = 0.0048 a^2.
        let amt = b.haze_amount;
        // Sky flag 0x10000 with the sun not linked to the view (0x200 clear): Bryce hazes the whole
        // dome much more (camerascene, camerascenecompleted, oldcanyon; fitted, k = 10).
        let k16: f32 = if b.flags & 0x10000 != 0 && b.flags & 0x200 == 0 { std::env::var("REBORN_HAZE16").ok().and_then(|v| v.parse().ok()).unwrap_or(10.0) } else { 1.0 };
        let a = 0.0628 * amt.powf(0.652) * k16;
        let bb = 0.0048 * amt * amt;
        let y = dir.y.max(0.0);
        let t = y / (1.0 - y * y).max(1e-6).sqrt();
        let f = 1.0 - (-a / (t + bb).powf(0.8)).exp();
        let night_haze = match b.mode {
            _ if old_night => Vec3::new(1.071 + 0.094 * amt, 1.731, 1.463) * 0.25,
            SkyMode::Soft => Vec3::new(0.29, 0.37, 0.80),
            SkyMode::Darker => Vec3::new(0.18, 0.26, 0.72),
            _ => Vec3::new(1.071 + 0.094 * amt, 1.731, 1.463) * 0.25,
        };
        let haze = self.haze_color * Vec3::new(1.071 + 0.094 * amt, 1.731, 1.463).lerp(night_haze, self.night);
        dome.lerp(haze, f.clamp(0.0, 1.0)).min(Vec3::ONE)
    }

    /// Apply aerial perspective (haze) and ground fog to a surface colour seen at distance `dist`
    /// from `origin` by a ray that itself starts at `own`.
    pub fn atmosphere(&self, color: Vec3, origin: Vec3, hit: Vec3, dist: f32, own: Vec3) -> Vec3 {
        if crate::envflag::flag("REBORN_NOATMOS") {
            return color;
        }
        // Bryce's surface haze and ground fog (0x594620 with the hit distance, tracer 0x5e6696).
        // AtmosphereOff skies go through it too: gdb (workdata/lightray.sh, colour at 0x5e6696 / 0x5e669b) on
        // lavalake, camera ray (0.766396, -0.342109, 0.543690), distance 60.158: (0.0988, 0.0146, 0.0079) ->
        // (0.5141, 0.1298, 0.0038); the routine gives (0.5177, 0.1300, 0.0038) from our (0.106, 0.015, 0.008),
        // the old fitted model (0.179, 0.038, 0.007). REBORN_FITHAZEOFF keeps the fitted model for them.
        if !crate::envflag::flag("REBORN_FITHAZE") {
            if let Some(b) = self.bryce.as_ref().filter(|b| b.mode != SkyMode::AtmosphereOff || !crate::envflag::flag("REBORN_FITHAZEOFF")) {
                let d = (hit - origin).normalize_or_zero();
                let sun = if self.night > 0.0 { -self.sun_dir } else { self.sun_dir };
                let ex = ExactDome::new(b, sun, self.haze_color, self.sun_rec_a, self.sun_rec_b, (self.fog_height, self.fog_density_raw, self.fog_color));
                let c = ex.along(color, origin.y, d, dist);
                return ex.rainbow(c, own, d, (hit - own).length());
            }
        }
        let mut c = color;
        if let Some(b) = &self.bryce {
            // Surface haze fitted to original renders (rms 0.0085):
            // f = 1 - exp(-(0.00279 a^0.541 d)^1.017), toward (0.931, 1.185, 1.755) * haze colour.
            if b.mode != SkyMode::AtmosphereOff && b.haze_amount > 0.0 {
                let k = 0.00279 * b.haze_amount.powf(0.541) * dist;
                let f = 1.0 - (-k.powf(1.017)).exp();
                let target = if crate::envflag::flag("REBORN_OLDHAZE") || !matches!(b.mode, SkyMode::Soft | SkyMode::Darker) {
                    self.haze_color * Vec3::new(0.931, 1.185, 1.755)
                } else {
                    self.haze_color * self.haze_tint()
                } * (1.0 - 0.75 * self.night);
                c = c.lerp(target, f.clamp(0.0, 1.0)).min(Vec3::ONE.max(c));
            }
            return self.fog(c, origin, hit, dist);
        }
        if self.haze_density > 0.0 {
            let k = 1.0 - (-dist * self.haze_density).exp();
            c = c.lerp(self.haze_color, k);
        }
        self.fog(c, origin, hit, dist)
    }

    fn fog(&self, color: Vec3, origin: Vec3, hit: Vec3, dist: f32) -> Vec3 {
        let mut c = color;
        if self.fog_density > 0.0 {
            // Fraction of the path below fog height (approximation).
            let lo = origin.y.min(hit.y);
            let hi = origin.y.max(hit.y);
            let frac = if hi <= self.fog_height {
                1.0
            } else if lo >= self.fog_height {
                0.0
            } else {
                (self.fog_height - lo) / (hi - lo)
            };
            let k = 1.0 - (-dist * frac * self.fog_density).exp();
            c = c.lerp(self.fog_color, k);
        }
        c
    }
}
