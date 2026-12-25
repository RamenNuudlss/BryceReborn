//! Bryce 3D procedural textures (C3dTexture records), reimplemented from observed behaviour and
//! verified against the original evaluator running in an emulator (tools/re).
//!
//! A texture has up to three components. Each component samples a noise function through an
//! octave accumulator at a transformed point (optionally displaced by turbulence), shapes the
//! result with a filter, and may map it to colour. Components are blended pairwise, then an
//! optional texture-level filter and colour mapping are applied.

use crate::bnoise::{accumulate, noise, supported, Perm};

/// Runtime offset 0 of the texture object inside a C3dTexture record.
const BASE: usize = 0x1f8;

thread_local! {
    /// Bryce's shifted-point globals 0x6374b8 / 0x6374d0 / 0x6374e8 (the texture point moved by +0.001
    /// along x, y, z, after the texture-wide distortion). Only 0x5a5970 writes them: the evaluator
    /// prologue 0x5a6570 (textures whose distortion has a noise type, tex+0x3f0) calls it when the
    /// distortion amount (tex+0x14) is not 0 and a component builds a bump vector (tex+0x420). With
    /// amount 0 nothing writes them and the components' shifted buffers (0x5a66d6..0x5a6862) are
    /// filled from whatever the last such evaluation, of any texture, left there. The renderer
    /// carries this state from pixel to pixel in Bryce's raster order. None: not written yet.
    pub static STALE: std::cell::Cell<Option<[[f64; 3]; 3]>> = const { std::cell::Cell::new(None) };
    /// Set when a bump read the state while it was still None (the renderer then redoes the pixel
    /// with the state the pixels before it leave).
    pub static STALE_NEED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Blend mode 14's weight for the texture being evaluated (Bryce's global 0x637380).
    static W14: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// Set blend mode 14's weight from component A's point buffer (0x5a72d9..0x5a7342, then the clamp at 0x5a7350).
fn set_w14(pm: &Perm, q: [f64; 3]) {
    let n = noise(pm, 9, q[0] * 0.125, q[1] * 0.25, q[2] * 0.125, 2);
    W14.with(|c| c.set(c01(sm(sm(n)))));
}
const COMPS: [usize; 3] = [0x50, 0x160, 0x270];
/// Octave accumulators implemented (and verified) in bnoise::accumulate.
const ACC_OK: [u32; 13] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];

/// Can this colour mode, noise type and accumulator be evaluated exactly? All of the original's can
/// (17 modes, 27 types, 13 accumulators). REBORN_TEX_APPROX: those ported last (modes 8, 11, 13, 15,
/// 16, types 3 and 13, accumulator 8) are stood in for, as before.
fn mode_ok(m: i32) -> bool {
    (0..=16).contains(&m) && !(matches!(m, 8 | 11 | 13 | 15 | 16) && crate::envflag::flag("REBORN_TEX_APPROX"))
}

fn acc_ok(a: u32) -> bool {
    ACC_OK.contains(&a) && !(a == 8 && crate::envflag::flag("REBORN_TEX_APPROX"))
}

/// Per-shading-point globals Bryce feeds into filters and blends (slope-, altitude- and
/// orientation-like quantities; zero where unknown).
#[derive(Clone, Copy, Default)]
pub struct Globals {
    pub g358: f64,
    pub g500: f64,
    pub g388: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    pub kind: i32,
    pub n: i32,
    pub gain: f32,
    pub bias: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColourMap {
    pub mode: i32,
    /// The colours' space: 0 for blue, green, red; 0x40 for saturation, lightness, hue in their place
    /// (0x5a5600 compares the word with 0x40).
    pub space: i32,
    /// Three colours as [b, g, r] bytes (Bryce's in-memory order).
    pub c: [[u8; 3]; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub has_colour: bool,
    /// Component flag word (file c+0): bit 1 colour, bit 2 bump.
    pub flags: i32,
    /// Word c+4 (Bryce tests it before building the component's bump vector, 0x5a693e).
    pub bump_on: bool,
    pub ntype: u32,
    pub mode: i32,
    pub octaves: u32,
    pub acc: u32,
    pub m: [f64; 9],
    pub turb: f64,
    pub t_type: u32,
    pub t_mode: i32,
    pub t_oct: u32,
    pub t_acc: u32,
    pub t: [f64; 9],
    pub filter: Filter,
    pub colour: ColourMap,
    /// The noise's stored direction and frequency, as the Deep Texture Editor shows them
    /// (file c+0xc..c+0x1c, integers: XY and YZ in degrees, then X, Y, Z): oldcanyon's WAVE60
    /// component 1 holds 12, 195, 36, 109, 36, real's editor shows exactly these (real/dten),
    /// and `m` is `noise_matrix` of them.
    pub np: [i32; 5],
    /// The phase (turbulence) noise's, likewise (file c+0x28..c+0x38).
    pub tp: [i32; 5],
}

/// The noise matrix of stored direction and frequency [XY, YZ, X, Y, Z] (degrees, scales): rows
/// X (cos a, sin a cos b, -sin a sin b), Y (-sin a, cos a cos b, cos a sin b), Z (0, sin b, cos b),
/// a = XY, b = YZ. WAVE60 component 1's file matrix is this of (12, 195, 36, 109, 36) to the
/// file's precision; the texture-wide turbulence uses the same form with a offset by 90.
pub fn noise_matrix(p: [i32; 5]) -> [f64; 9] {
    matrix(p.map(f64::from))
}

/// The phase (turbulence) matrix of stored [XY, YZ, X, Y, Z]: `noise_matrix` with XY offset by 90
/// and the scales divided by 360 (WAVE60: (0, 0, 81, 81, 81) is stored as 0.225 on the diagonal
/// after the turn, (0, 0, 564, ...) as 1.5667).
pub fn phase_matrix(p: [i32; 5]) -> [f64; 9] {
    noise_matrix([p[0] + 90, p[1], p[2], p[3], p[4]]).map(|v| v / 360.0)
}

/// Direction and frequency read back from a matrix of `noise_matrix`'s form (rounded), for
/// components that carry only a matrix.
pub fn noise_params(m: [f64; 9]) -> [i32; 5] {
    let n = |r: usize| (m[r * 3] * m[r * 3] + m[r * 3 + 1] * m[r * 3 + 1] + m[r * 3 + 2] * m[r * 3 + 2]).sqrt();
    let (x, y, z) = (n(0), n(1), n(2));
    let deg = |v: f64| (v.to_degrees().round() as i32).rem_euclid(360);
    let a = if x > 0.0 && y > 0.0 { deg((-m[3] / y).atan2(m[0] / x)) } else { 0 };
    let b = if z > 0.0 { deg((m[7] / z).atan2(m[8] / z)) } else { 0 };
    [a, b, x.round() as i32, y.round() as i32, z.round() as i32]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    pub ncomp: usize,
    pub outputs: i32,
    pub blend: [i32; 2],
    pub ops: [i32; 2],
    /// Per-blend value selector (Bryce's blend 0x5a7180, last argument): 6 takes the later
    /// component's value, 7 keeps the earlier one, anything else applies the blend mode.
    pub vsel: [i32; 2],
    /// Texture-wide turbulence applied to the point before every component (header 0x10..0x28),
    /// carried as a component whose t-matrix / t_type / turb fields drive `turbulence`.
    pub gturb: Option<Box<Component>>,
    /// Header word 0x41c set: the texture-wide turbulence restarts each axis (see `turbulence_with`).
    pub gturb_fresh: bool,
    /// The texture-wide distortion has a noise type (header word 0x10, bits 2..7), whatever its amount:
    /// Bryce's evaluator then takes the prologue 0x5a6570 (tex+0x3f0 != 0, 0x5a817d).
    pub gt_typed: bool,
    /// The texture-wide distortion as the header has it, whatever its amount.
    pub head: Distort,
    /// Output selector (file 0x414; Bryce's in-memory 0x418).
    pub sel: i32,
    /// Per-blend colour operation (file 0x3fc / 0x400; Bryce blend 0x5a7180's op argument).
    /// 6: the colour becomes the later component's colour map at its value.
    pub cops: [i32; 2],
    pub gfilter: Option<Filter>,
    pub colour: ColourMap,
    pub stored_colour: [u8; 3],
    pub comps: Vec<Component>,
    /// How hit points are placed into texture space (Materials Lab mapping).
    pub mapping: Mapping,
    /// The texture record's name (the Materials Lab tray shows it), empty when not known.
    pub name: String,
    /// The file record (for comparing textures by content).
    pub raw: Vec<u8>,
    pub home: Home,
}

/// The header's texture-wide distortion (words 0x10..0x28), and the filter behind it (0x2c..0x38),
/// which counts only while the whole has a value.
#[derive(Clone, Debug, PartialEq)]
pub struct Distort {
    pub ntype: u32,
    pub mode: i32,
    pub octaves: u32,
    pub acc: u32,
    /// 0 to 100.
    pub amount: f64,
    /// XY and YZ in degrees, then X, Y, Z: whole in the file, not in the program.
    pub p: [f64; 5],
    pub filter: Filter,
}

impl Default for Distort {
    fn default() -> Distort {
        Distort { ntype: 0, mode: 0, octaves: 0, acc: 0, amount: 0.0, p: [0.0; 5], filter: Filter { kind: 0, n: 0, gain: 0.5, bias: 0.5 } }
    }
}

impl Distort {
    /// As the evaluator takes it (texture setup 0x5b0920; prologue 0x5a6570): a component whose
    /// phase is this, the amount by 1/3600, the first angle offset by 90.
    fn component(&self, like: &Component) -> Option<Box<Component>> {
        if self.amount == 0.0 || self.ntype == 0 || crate::envflag::flag("REBORN_NOGTURB") {
            return None;
        }
        let mut c = like.clone();
        c.turb = self.amount / 3600.0;
        c.t_type = self.ntype;
        c.t_mode = self.mode;
        c.t_oct = self.octaves;
        c.t_acc = self.acc;
        c.t = matrix([self.p[0] + 90.0, self.p[1], self.p[2], self.p[3], self.p[4]]);
        Some(Box::new(c))
    }
}

/// `noise_matrix` of numbers that need not be whole.
pub fn matrix(p: [f64; 5]) -> [f64; 9] {
    let (a, b) = (p[0].to_radians(), p[1].to_radians());
    let (x, y, z) = (p[2], p[3], p[4]);
    let (ca, sa, cb, sb) = (a.cos(), a.sin(), b.cos(), b.sin());
    [x * ca, x * sa * cb, -x * sa * sb, -y * sa, y * ca * cb, y * ca * sb, 0.0, z * sb, z * cb]
}

/// The pointer of the record in the open file a texture was read from, through every change made to
/// it here; 0: none. Two textures are the same or not whatever theirs are.
#[derive(Clone, Copy, Debug, Default)]
pub struct Home(pub u32);

impl PartialEq for Home {
    fn eq(&self, _: &Home) -> bool {
        true
    }
}

/// Texture placement stored ahead of the evaluator block (renderer routine 0x55f440).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapping {
    /// 0 object space (bbox-normalised), 1 world space, 2 parametric, 4 world top, 6/7 other, 8 random.
    pub mode: i32,
    pub flags: u32,
    pub scale: [f64; 3],
    pub offset: [f64; 3],
    /// Rotation quaternion (x, y, z, w); w == 0 disables it.
    pub quat: [f64; 4],
    /// Picture textures (CPictTexture) use 1 - s instead of the procedural 17 s + 1.
    pub picture: bool,
}

impl Mapping {
    /// Placement fields at 0x10c.. of a C3dTexture or CPictTexture record.
    pub fn parse(rec: &[u8], le: bool, picture: bool) -> Mapping {
        let m = R { d: rec, le };
        Mapping {
            mode: m.i(0x10c),
            flags: m.i(0x110) as u32,
            scale: [m.d(0x114), m.d(0x11c), m.d(0x124)],
            offset: [m.d(0x12c), m.d(0x134), m.d(0x13c)],
            quat: [m.d(0x144), m.d(0x14c), m.d(0x154), m.d(0x15c)],
            picture,
        }
    }

    /// Write them back into a record.
    pub fn put(&self, rec: &mut [u8], le: bool) {
        for (o, v) in [(0x10c, self.mode as u32), (0x110, self.flags)] {
            rec[o..o + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        }
        for (k, v) in self.scale.iter().chain(&self.offset).chain(&self.quat).enumerate() {
            rec[0x114 + 8 * k..0x11c + 8 * k].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        }
    }

    /// Per-axis frequency the renderer applies before the mode-specific factor.
    pub fn freq(&self) -> [f64; 3] {
        // 0x55f56a..0x55f6eb: only picture textures convert the stored scale (1 − s with flag 2,
        // else 17·s + 1); procedural textures use it as it is (clouds' Rocky gray: texture point =
        // world point · s · 0.5, from Bryce's mapping routine 0x55f440 in an emulator).
        let raw = !crate::envflag::flag("REBORN_OLDFREQ");
        let pict17 = !crate::envflag::flag("REBORN_PICT1MS");
        self.scale.map(|s| {
            if raw && !self.picture {
                s
            } else if self.picture && pict17 {
                if self.flags & 2 != 0 { 1.0 - s } else { s * 17.0 + 1.0 }
            } else if self.picture || self.flags & 2 != 0 {
                1.0 - s
            } else {
                s * 17.0 + 1.0
            }
        })
    }
    /// Rotation as rows for p' = p * R (row-vector, as the original's matrices).
    pub fn rotation(&self) -> [[f64; 3]; 3] {
        let [x, y, z, w] = self.quat;
        if w == 0.0 {
            return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        }
        let (x2, y2, z2) = (x + x, y + y, z + z);
        let (xx, yy, zz) = (x * x2, y * y2, z * z2);
        let (xy, xz, yz) = (x * y2, x * z2, y * z2);
        let (wx, wy, wz) = (w * x2, w * y2, w * z2);
        [[1.0 - (yy + zz), xy + wz, xz - wy], [xy - wz, 1.0 - (xx + zz), yz + wx], [xz + wy, yz - wx, 1.0 - (xx + yy)]]
    }
}

struct R<'a> {
    d: &'a [u8],
    le: bool,
}

impl R<'_> {
    fn i(&self, o: usize) -> i32 {
        let b = [self.d[o], self.d[o + 1], self.d[o + 2], self.d[o + 3]];
        if self.le { i32::from_le_bytes(b) } else { i32::from_be_bytes(b) }
    }
    fn f(&self, o: usize) -> f32 {
        f32::from_bits(self.i(o) as u32)
    }
    fn d(&self, o: usize) -> f64 {
        let mut b = [0u8; 8];
        b.copy_from_slice(&self.d[o..o + 8]);
        if self.le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
    }
    fn m9(&self, o: usize) -> [f64; 9] {
        std::array::from_fn(|k| self.d(o + 8 * k))
    }
    /// A packed 0x00RRGGBB colour as [b, g, r].
    fn col(&self, o: usize) -> [u8; 3] {
        let v = self.i(o) as u32;
        [(v & 0xff) as u8, ((v >> 8) & 0xff) as u8, ((v >> 16) & 0xff) as u8]
    }
    fn filter(&self, o: usize) -> Filter {
        Filter { kind: self.i(o), n: self.i(o + 4), gain: self.f(o + 8), bias: self.f(o + 12) }
    }
    fn cmap(&self, o: usize) -> ColourMap {
        ColourMap { mode: self.i(o), space: self.i(o + 4), c: [self.col(o + 8), self.col(o + 0xc), self.col(o + 0x10)] }
    }
}

impl Texture {
    /// Parse a C3dTexture record (`le`: record byte order).
    pub fn parse(rec: &[u8], le: bool) -> Option<Texture> {
        if rec.len() < BASE + 0x420 {
            return None;
        }
        let r = R { d: &rec[BASE..], le };
        let ncomp = r.i(0);
        if !(1..=3).contains(&ncomp) {
            return None;
        }
        let comps: Vec<Component> = COMPS
            .iter()
            .map(|&c| {
                let w = r.i(c + 8);
                let tw = r.i(c + 0x20);
                Component {
                    has_colour: r.i(c) & 2 != 0,
                    flags: r.i(c),
                    // Bryce's component setup (0x5b06e0, at 0x5b07c6..0x5b07cf) rewrites the bump word
                    // as flags & 4 whenever a texture is prepared, so the file's own word at c+4 does
                    // not decide. gdb on bouncingbal (workdata/bumpcomp.sh): the ground's "SlopeBump25"
                    // has flags 6 / 4 and file words 0 / 0, memory words 4 / 4, and its second
                    // component's vector is the material's bump. REBORN_BUMPWORD reads the file word.
                    bump_on: if crate::envflag::flag("REBORN_BUMPWORD") { r.i(c + 4) != 0 } else { r.i(c) & 4 != 0 },
                    ntype: ((w >> 2) & 63) as u32,
                    mode: w & 3,
                    octaves: ((w >> 8) % 10) as u32,
                    acc: ((w >> 8) / 10) as u32,
                    m: r.m9(c + 0x60),
                    // Turbulence amount: an integer in the file (Bryce converts it to float on load).
                    turb: if crate::envflag::flag("REBORN_TURBBITS") { r.f(c + 0x24) as f64 * 0.1 } else { r.i(c + 0x24) as f64 * std::env::var("REBORN_TURBK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.1) },
                    t_type: ((tw >> 2) & 63) as u32,
                    t_mode: tw & 3,
                    t_oct: ((tw >> 8) % 10) as u32,
                    t_acc: ((tw >> 8) / 10) as u32,
                    t: r.m9(c + 0xb8),
                    filter: r.filter(c + 0x3c),
                    colour: r.cmap(c + 0x4c),
                    np: std::array::from_fn(|k| r.i(c + 0xc + 4 * k)),
                    tp: std::array::from_fn(|k| r.i(c + 0x28 + 4 * k)),
                }
            })
            .collect();
        // The word at 0x10 as a component's noise word, the amount (whole) at 0x14, angles at 0x18 and
        // 0x1c, scales at 0x20..0x28.
        let w = r.i(0x10);
        let head = Distort {
            ntype: ((w >> 2) & 63) as u32,
            mode: w & 3,
            octaves: ((w >> 8) % 10) as u32,
            acc: ((w >> 8) / 10) as u32,
            amount: r.i(0x14) as f64,
            p: std::array::from_fn(|k| r.i(0x18 + 4 * k) as f64),
            filter: r.filter(0x2c),
        };
        Some(Texture {
            home: Home(0),
            raw: Vec::new(),
            ncomp: ncomp as usize,
            outputs: r.i(4),
            blend: [r.i(8), r.i(0xc)],
            ops: [r.i(0x404), r.i(0x408)],
            vsel: [r.i(0x40c), r.i(0x410)],
            sel: r.i(0x414),
            cops: [r.i(0x3fc), r.i(0x400)],
            gturb_fresh: r.i(0x41c) != 0 && !crate::envflag::flag("REBORN_GTURBHALVED"),
            gt_typed: (r.i(0x10) >> 2) & 63 != 0,
            gturb: head.component(&comps[0]),
            head: head.clone(),
            // Texture-level filter enable: bit 0 of the word at 0x414 (Bryce's in-memory 0x418, the
            // file layout sitting 4 bytes lower here: clouds' Rocky gray, kind 7 gain 2, doubles
            // every value in Bryce's evaluator). REBORN_GFILTER418 reads the old offset.
            gfilter: (r.i(if crate::envflag::flag("REBORN_GFILTER418") { 0x418 } else { 0x414 }) & 1 != 0).then(|| r.filter(0x2c)),
            colour: r.cmap(0x3c),
            stored_colour: r.col(0x380),
            comps,
            mapping: Mapping::parse(rec, le, false),
            name: String::new(),
        })
    }

    /// Can every part this texture uses be evaluated exactly?
    pub fn supported(&self) -> bool {
        self.comps[..self.ncomp].iter().all(|c| {
            supported(c.ntype)
                && acc_ok(c.acc)
                && (c.turb == 0.0 || c.t_type == 0 || (supported(c.t_type) && acc_ok(c.t_acc)))
                && (!c.has_colour || mode_ok(c.colour.mode))
        }) && (!crate::envflag::flag("REBORN_NOBLEND14") || self.blend.iter().take(self.ncomp.saturating_sub(1)).all(|&b| b != 14))
            && (mode_ok(self.colour.mode) || (!(0..=16).contains(&self.colour.mode) && !crate::envflag::flag("REBORN_RAWCMODE")))
    }

    /// A stand-in for a texture with parts the renderer can't evaluate exactly: unknown noise
    /// types become type 12, unknown accumulators plain octaves, unknown turbulence is dropped and
    /// unknown colour modes become a smooth gradient over the same three colours, so the texture
    /// keeps its colours, scale and structure roughly.
    pub fn approximated(&self) -> Texture {
        let mut t = self.clone();
        let n = t.ncomp;
        for c in t.comps.iter_mut().take(n) {
            if !supported(c.ntype) {
                c.ntype = 12;
            }
            if !acc_ok(c.acc) {
                c.acc = 0;
            }
            if c.turb != 0.0 && c.t_type != 0 && !(supported(c.t_type) && acc_ok(c.t_acc)) {
                c.turb = 0.0;
            }
            if c.has_colour && !mode_ok(c.colour.mode) {
                c.colour.mode = 6;
            }
        }
        for b in t.blend.iter_mut().take(n.saturating_sub(1)) {
            if *b == 14 {
                *b = 0;
            }
        }
        if !mode_ok(t.colour.mode) {
            t.colour.mode = 6;
        }
        t
    }

    /// Does evaluation produce a colour (rather than leaving the stored one)?
    pub fn colour_known(&self) -> bool {
        let first = (self.comps[0].has_colour && self.comps[0].colour.mode != 0) || (self.outputs & 2 != 0 && self.colour.mode != 0);
        // Any coloured component reaches the output through the colour ops / tail mix (eteggs'
        // DesertBump3D: comp 0 is value-only, comps 1-2 carry the sand colours; matches Bryce).
        first || (!crate::envflag::flag("REBORN_COLOURFIRST") && self.comps.iter().any(|c| c.has_colour && c.colour.mode != 0))
    }

    /// Each used component's value at `p` (after the texture-wide turbulence), for probe comparisons.
    pub fn comp_values(&self, pm: &Perm, p: [f64; 3], g: &Globals) -> Vec<f64> {
        let mut q = p;
        if let Some(gt) = &self.gturb {
            turbulence_with(&mut q, gt, pm, self.gturb_fresh);
        }
        self.comps[..self.ncomp].iter().map(|c| self.comp_value(c, pm, q, g)).collect()
    }

    fn comp_value(&self, c: &Component, pm: &Perm, p: [f64; 3], g: &Globals) -> f64 {
        self.comp_value_q(c, pm, p, g).0
    }

    /// How the components go together, worked out anew from their outputs and blend modes after an
    /// edit (0x5a5600 with 0x5b0a00): per blend what becomes of the colours, the bumps and the
    /// values (0 mixed by the old way or not at all, 1 both, 6 the later, 7 the earlier), and which
    /// outputs the whole has. The file holds these words too (0x3fc to 0x41c).
    pub fn settle(&mut self) {
        let mut all = self.comps[0].flags;
        for k in 1..self.ncomp.min(self.comps.len()) {
            let (a, b, mode) = (all, self.comps[k].flags, self.blend[k - 1]);
            let (any, both) = (a | b, a & b);
            let mut c = 0;
            if any & 2 != 0 {
                c = match (a, b) {
                    (2, 1) => 3,
                    (2, 4 | 5) => 5,
                    (1 | 5, 2) => 2,
                    (4, 2) => 4,
                    _ => 0,
                };
                if mode == 0 {
                    if a & 2 != 0 && both & 2 == 0 {
                        c = 7;
                    }
                    if b & 2 != 0 {
                        c = 6;
                    }
                }
                if a & 2 == 0 && b & 2 != 0 {
                    c = 6;
                }
                if both & 2 != 0 {
                    c = 1;
                }
            }
            let mut n = 0;
            if any & 4 != 0 {
                if a & 4 == 0 {
                    n = 6;
                }
                if matches!((a, b), (1 | 3, 4)) {
                    n = 2;
                }
                if a == 4 && matches!(b, 1 | 3) {
                    n = 3;
                }
                if matches!(mode, 0 | 1) && b & 4 != 0 {
                    n = 6;
                }
                if both & 4 != 0 {
                    n = 1;
                }
            }
            let v = match (any & 1, both & 1, b & 1) {
                (0, ..) => 0,
                (_, 1, _) => 1,
                (.., 1) => 6,
                _ => 7,
            };
            (self.cops[k - 1], self.ops[k - 1], self.vsel[k - 1]) = (c, n, v);
            all = any;
        }
        self.sel = all;
        // The filter of the whole counts while there is a value to filter (bit 0 of the outputs word).
        // REBORN_SETTLE_NOFILTER: it stayed as it was in the file.
        if !crate::envflag::flag("REBORN_SETTLE_NOFILTER") {
            if all & 1 == 0 {
                if let Some(f) = self.gfilter.take() {
                    self.head.filter = f;
                }
            } else if self.gfilter.is_none() {
                self.gfilter = Some(self.head.filter);
            }
        }
        self.gturb_fresh = self.comps[..self.ncomp.min(self.comps.len())].iter().any(|c| c.bump_on) && !crate::envflag::flag("REBORN_GTURBHALVED");
    }

    /// Component value and the point buffer as the accumulator leaves it (used by colour mode 7).
    fn comp_value_q(&self, c: &Component, pm: &Perm, p: [f64; 3], g: &Globals) -> (f64, [f64; 3]) {
        let m = &c.m;
        let pre = crate::envflag::flag("REBORN_TURBPRE");
        let mut p = p;
        if pre && c.turb != 0.0 && c.t_type != 0 {
            turbulence(&mut p, c, pm);
        }
        let mut q = [
            m[0] * p[0] + m[1] * p[1] + m[2] * p[2],
            m[3] * p[0] + m[4] * p[1] + m[5] * p[2],
            m[6] * p[0] + m[7] * p[1] + m[8] * p[2],
        ];
        if !pre && c.turb != 0.0 && c.t_type != 0 {
            turbulence(&mut q, c, pm);
            if crate::envflag::flag("REBORN_TURBF32") {
                q = q.map(|v| v as f32 as f64);
            }
        }
        let q_in = q;
        let raw = accumulate(pm, c.ntype, &mut q, c.mode, c.octaves, c.acc).unwrap_or(0.0);
        if crate::envflag::flag("REBORN_COMPDEBUG") {
            eprintln!("comp q {:.12?} type {} mode {} oct {} raw {:.12} -> {:.12}", q_in, c.ntype, c.mode, c.octaves, raw, filter(raw, &c.filter, g));
        }
        (filter(raw, &c.filter, g), q)
    }

    /// Scalar texture value and colour ([b, g, r]) at `p`.
    /// Bump vector (Bryce's texture +0x388, built by 0x5a68a0 per component and blended by
    /// 0x5a6ea0): each component's value at the point shifted by −0.001 along each axis, minus
    /// its value at the point, scaled by 1/sqrt(d·d + 0.5/(octaves+1)); components combine by
    /// the blend mode (average, product, max/min by value, clamped sum, difference, mix).
    pub fn bump(&self, pm: &Perm, p: [f64; 3], g: &Globals) -> [f64; 3] {
        // Shifted points go through the texture-wide turbulence on their own (kk sandstone1:
        // Bryce's vector is the finite difference of its full value).
        let warp = |mut q: [f64; 3]| {
            if let Some(gt) = &self.gturb {
                turbulence_with(&mut q, gt, pm, self.gturb_fresh);
            }
            q
        };
        let h = std::env::var("REBORN_BUMPH").ok().and_then(|v| v.parse().ok()).unwrap_or(0.001);
        // Textures whose distortion has a noise type share Bryce's shifted-point globals (see STALE):
        // with an amount they write them, with amount 0 they read what is there. gdb on b3dboxanim
        // (workdata/bumpcomp.sh): the far mountain's "BlackWhite7" (type set, amount 0) builds its
        // vector from component values at three points left by the islands' "Ilands7", the same three
        // values (0.12142, 0.16822, 0.04644) at different hit points.
        let any_bump = self.comps[..self.ncomp].iter().any(|c| c.bump_on);
        let shifted: Option<[[f64; 3]; 3]> = if self.gt_typed && any_bump && !crate::envflag::flag("REBORN_NOSTALEBUMP") {
            if self.gturb.is_some() {
                let s = [0, 1, 2].map(|i| {
                    let mut q = p;
                    q[i] += h;
                    warp(q)
                });
                STALE.with(|c| c.set(Some(s)));
                Some(s)
            } else {
                Some(STALE.with(|c| c.get()).unwrap_or_else(|| {
                    STALE_NEED.with(|n| n.set(true));
                    [[0.0; 3]; 3]
                }))
            }
        } else {
            None
        };
        let comp = |c: &Component| -> (f64, [f64; 3]) {
            let v0 = self.comp_value(c, pm, warp(p), g);
            if !c.bump_on && !crate::envflag::flag("REBORN_BUMPALL") {
                return (v0, [0.0; 3]);
            }
            let mut d = [0.0; 3];
            for i in 0..3 {
                let q = match shifted {
                    Some(s) => s[i],
                    None => {
                        let mut q = p;
                        q[i] += h;
                        warp(q)
                    }
                };
                d[i] = self.comp_value(c, pm, q, g) - v0;
            }
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2] + 0.5 / (c.octaves as f64 + 1.0)).sqrt();
            if crate::envflag::flag("REBORN_BUMPDEBUG") {
                eprintln!("bump comp v0 {v0:.12} d {d:?} oct {} q {:?}", c.octaves, warp(p));
            }
            (v0, d.map(|x| x / len))
        };
        // Only components with a bump vector take part: the first one sets it, later ones blend in
        // by their blend mode (alienred38, DesertBump3D: no blend call for bump-less components).
        if self.blend.contains(&14) {
            set_w14(pm, self.comp_value_q(&self.comps[0], pm, warp(p), g).1);
        }
        let (mut v, n0) = comp(&self.comps[0]);
        let mut n = self.comps[0].bump_on.then_some(n0);
        for k in 1..self.ncomp {
            let (vb, nb) = comp(&self.comps[k]);
            if self.comps[k].bump_on {
                n = Some(match n {
                    None => nb,
                    Some(n) => {
                        let w = blend_weight(self.blend[k - 1], v, vb, g);
                        match self.blend[k - 1] {
                            2 => [0, 1, 2].map(|i| (n[i] + nb[i]) * 0.5),
                            3 => [0, 1, 2].map(|i| n[i] * nb[i]),
                            4 => if vb > v { nb } else { n },
                            5 => if vb < v { nb } else { n },
                            6 => [0, 1, 2].map(|i| (n[i] + nb[i]).clamp(-1.0, 1.0)),
                            7 | 18 => [0, 1, 2].map(|i| n[i] - nb[i]),
                            17 => [0, 1, 2].map(|i| if n[i] < 0.0 { n[i] * nb[i] } else { 1.0 - (1.0 - nb[i]) * (1.0 - n[i]) }),
                            8..=16 => [0, 1, 2].map(|i| n[i] + (nb[i] - n[i]) * w),
                            _ => n,
                        }
                    }
                });
            }
            v = match self.vsel[k - 1] {
                6 => vb,
                7 => v,
                _ => blend(self.blend[k - 1], v, vb, g),
            };
        }
        n.unwrap_or([0.0; 3])
    }

    pub fn eval(&self, pm: &Perm, p: [f64; 3], g: &Globals) -> (f64, [u8; 3]) {
        let mut p = p;
        if let Some(gt) = &self.gturb {
            turbulence_with(&mut p, gt, pm, self.gturb_fresh);
        }
        let mut col = self.stored_colour;
        // REBORN_TEX_NOSPACE: every colour taken as blue, green, red, as before.
        let spaced = !crate::envflag::flag("REBORN_TEX_NOSPACE");
        let a = &self.comps[0];
        let (mut v, qa) = self.comp_value_q(a, pm, p, g);
        if self.blend.contains(&14) {
            set_w14(pm, qa);
        }
        if a.has_colour {
            if let Some(c) = lookup(&a.colour, v, pm, qa, qa, g) {
                col = c;
            }
        }
        for k in 1..self.ncomp {
            let (vb, qb) = self.comp_value_q(&self.comps[k], pm, p, g);
            // Colour operations of Bryce's blend 0x5a7180 (op 6; op 1 with blend mode 1): the
            // colour becomes the later component's colour map at its value. Other ops: open.
            let cop = self.cops[k - 1];
            let bmode = self.blend[k - 1];
            // Parts whose colours are in different spaces: the colour so far goes to the later
            // part's before the two are blended (0x5a7400, 0x5a74da, 0x5a75fb).
            let spaces = (self.comps[k - 1].colour.space, self.comps[k].colour.space);
            let turn = |c: [u8; 3]| match spaces {
                _ if spaces.0 == spaces.1 || !spaced => c,
                (_, 0) => hls_to_rgb(c),
                _ => rgb_to_hls(c),
            };
            let grey = |v: f64| [(v * 255.0).trunc().clamp(0.0, 255.0) as u8; 3];
            if !crate::envflag::flag("REBORN_NOCOPS") {
                if cop == 6 || (cop == 1 && bmode == 1) {
                    let mut m = self.comps[k].colour;
                    // Every map mode starts from the colour it is handed (normally the map's first
                    // colour; op 1 with blend mode 1 hands it the earlier component's colour).
                    if cop == 1 {
                        m.c[0] = col;
                    }
                    if let Some(c) = lookup(&m, vb, pm, qb, qa, g) {
                        col = c;
                    }
                } else if matches!(cop, 2 | 3) && spaced {
                    // Only one of the two has a colour: the other joins in with its value as a grey,
                    // the earlier part's in 2 (0x5a7478), the later's in 3 (0x5a759e), which takes
                    // over as the value too ("CmpStone", real/txc s26).
                    let (a, b) = if cop == 2 {
                        (grey(v), lookup(&self.comps[k].colour, vb, pm, qa, qa, g).unwrap_or(col))
                    } else {
                        v = vb;
                        (col, grey(vb))
                    };
                    col = cblend(bmode, turn(a), b, v, vb, g);
                } else if cop == 1 {
                    col = turn(col);
                    // Op 1, other modes: the later component's colour (its own map), then the colour
                    // blend of the two by the blend mode on the components' own values.
                    // The map's point buffer (mode 7's jitter) is still component A's here: Bryce's evaluator
                    // on a memory dump (workdata/texat.py / texhook.py) gives channelmarker's BasicSin14
                    // (maps 6 and 7, blend 8, op 1) (57, 90, 149), (28, 49, 153), (27, 29, 169), (34, 50, 126) b, g,
                    // r at four points; with component B's own buffer ours had (30, 73, 155), (28, 34, 152), (28,
                    // 26, 138), (30, 44, 137), with A's exactly Bryce's. REBORN_MODE7QB keeps B's buffer.
                    if let Some(cb) = lookup(&self.comps[k].colour, vb, pm, if crate::envflag::flag("REBORN_MODE7QB") { qb } else { qa }, qa, g) {
                        if crate::envflag::flag("REBORN_TEXCOLDEBUG") {
                            eprintln!("  texcol: comp {k} op 1 mode {bmode}: a {col:?} (v {v:.5}) b {cb:?} (v {vb:.5}) weight {:.5}", blend_weight(bmode, v, vb, g));
                        }
                        col = cblend(bmode, col, cb, v, vb, g);
                    }
                }
            }
            v = match self.vsel[k - 1] {
                6 if !crate::envflag::flag("REBORN_NOVSEL") => vb,
                7 if !crate::envflag::flag("REBORN_NOVSEL") => v,
                _ => blend(self.blend[k - 1], v, vb, g),
            };
        }
        if let Some(f) = &self.gfilter {
            v = filter(v, f, g);
        }
        // Texture-level output (Bryce 0x5a7e50): the selector word (file 0x414, whose bit 0 also
        // enables the filter above) picks how the value and colour leave the texture.
        let tail = |col: [u8; 3], v: f64| {
            if self.outputs & 2 != 0 && self.colour.mode != 0 {
                if let Some(ct) = lookup(&self.colour, v, pm, qa, qa, g) {
                    if crate::envflag::flag("REBORN_TEXCOLDEBUG") {
                        eprintln!("  texcol: tail col {col:?} map {ct:?} at v {v:.5} sel {}", self.sel);
                    }
                    return mix(col, ct, 0.25);
                }
            }
            col
        };
        if crate::envflag::flag("REBORN_OLDTEXOUT") {
            return (v, tail(col, v));
        }
        match self.sel {
            1 | 5 => {
                if self.outputs & 2 != 0 {
                    if let Some(ct) = lookup(&self.colour, v, pm, qa, qa, g) {
                        col = ct;
                    }
                }
            }
            2 => {
                if self.outputs & 1 != 0 {
                    v = (col[0] as f64 + col[1] as f64 + col[2] as f64) * 0.00130718954248366;
                }
                col = tail(col, v);
            }
            _ => col = tail(col, v),
        }
        if spaced && self.outputs & 2 != 0 {
            match self.space_turn() {
                1 => col = rgb_to_hls(col),
                2 => col = hls_to_rgb(col),
                _ => {}
            }
        }
        (v, col)
    }

    /// The conversion the finished colour goes through (memory word 0x41c, set at 0x5a5686..0x5a57c2
    /// whenever a texture is prepared, used at 0x5a82ec and 0x5a83a8): 2 to red, green, blue ("Geographic",
    /// real/txb s22), 1 the other way.
    pub fn space_turn(&self) -> i32 {
        let whole = self.colour.space;
        let mut turn = 0;
        for k in if self.ncomp == 1 { 0..1 } else { 1..self.ncomp } {
            let c = &self.comps[k].colour;
            if c.mode != 0 && c.space != whole {
                turn = if whole == 0x40 { 1 } else { 2 };
            } else if whole == 0x40 {
                turn = 2;
            }
        }
        turn
    }
}

/// Bryce's 0x5a4120 with 0x5cbd60: [saturation, lightness, hue] to [b, g, r], a byte each.
fn hls_to_rgb(c: [u8; 3]) -> [u8; 3] {
    let [s, l, h] = c.map(|b| (b as f64 / 255.0) as f32 as f64);
    let m2 = (if l <= 0.5 { (s + 1.0) * l } else { l + s - l * s }) as f32 as f64;
    if !(m2 > 0.0) {
        return [0; 3];
    }
    let m1 = l + l - m2;
    let h = h * 6.0;
    let part = h.trunc();
    let step = (m2 - m1) / m2 * (h - part) * m2;
    let (up, down) = (m1 + step, m2 - step);
    // A hue of 255 (part 6) writes nothing in the original (0x5cbe84): red here, where it would go on.
    let (r, g, b) = match part as i32 {
        1 => (down, m2, m1),
        2 => (m1, m2, up),
        3 => (m1, down, m2),
        4 => (up, m1, m2),
        5 => (m2, m1, down),
        _ => (m2, up, m1),
    };
    [b, g, r].map(|v| ((v as f32 as f64) * 255.0 + 0.5) as u8)
}

/// Bryce's 0x5a4060 with 0x5cbb40: [b, g, r] to [saturation, lightness, hue], a byte each.
fn rgb_to_hls(c: [u8; 3]) -> [u8; 3] {
    let [b, g, r] = c.map(|b| (b as f64 / 255.0) as f32 as f64);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) * 0.5;
    let d = max - min;
    if !(d > 0.0) {
        return [0, (l * 255.0 + 0.5) as u8, 0];
    }
    let s = d / if l <= 0.5 { max + min } else { 2.0 - max - min };
    let (r2, g2, b2) = ((max - r) / d, (max - g) / d, (max - b) / d);
    let h = match () {
        _ if r == max => if g == min { 5.0 + b2 } else { 1.0 - g2 },
        _ if g == max => if b == min { 1.0 + r2 } else { 3.0 - b2 },
        _ => if r == min { 3.0 + g2 } else { 5.0 - r2 },
    } / 6.0;
    [s, l, h].map(|v| ((v as f32 as f64) * 255.0 + 0.5) as u8)
}

pub fn turbulence(p: &mut [f64; 3], c: &Component, pm: &Perm) {
    turbulence_with(p, c, pm, false)
}

/// `fresh`: every axis starts from the untouched turned point (Bryce's 0x5a5970, used for the
/// texture-wide turbulence when header word 0x41c is set) instead of the buffer the previous
/// axis' octaves halved in place (0x5a5830).
pub fn turbulence_with(p: &mut [f64; 3], c: &Component, pm: &Perm, fresh: bool) {
    let t = &c.t;
    let b0 = [
        t[0] * p[0] + t[1] * p[1] + t[2] * p[2],
        t[3] * p[0] + t[4] * p[1] + t[5] * p[2],
        t[6] * p[0] + t[7] * p[1] + t[8] * p[2],
    ];
    let mut b = b0;
    if fresh {
        for axis in 0..3 {
            if axis > 0 && c.t_mode < axis as i32 {
                break;
            }
            let mut q = [b0[axis], b0[(axis + 1) % 3], b0[(axis + 2) % 3]];
            p[axis] += accumulate(pm, c.t_type, &mut q, c.t_mode, c.t_oct, c.t_acc).unwrap_or(0.0) * c.turb;
        }
        return;
    }
    for axis in 0..3 {
        if axis > 0 {
            if c.t_mode < axis as i32 {
                break;
            }
            b = [b[1], b[2], b[0]];
        }
        // The spiral accumulators (5, 6) walk their octaves on a copy: the next axis starts from the
        // buffer as this one found it, where the halving accumulators leave it halved. Bryce's evaluator
        // on a memory dump (workdata/texnoise.py, lunarspacetracking's paintedlayers10 at the origin,
        // texture-wide turbulence of type 26 with accumulator 5): each of the three axes calls the noise at
        // (0, 0, 0), (276.25, 476.45, 339.95), (399.362671, 812.251709, 560.917480); ours went on from
        // the first axis' last point, (812.25, 560.92, 399.36). REBORN_SPIRALINPLACE keeps that.
        let saved = b;
        p[axis] += accumulate(pm, c.t_type, &mut b, c.t_mode, c.t_oct, c.t_acc).unwrap_or(0.0) * c.turb;
        if matches!(c.t_acc, 5 | 6) && !crate::envflag::flag("REBORN_SPIRALINPLACE") {
            b = saved;
        }
    }
}

fn c01(t: f64) -> f64 {
    if t < 0.0 {
        0.0
    } else if t > 1.0 {
        1.0
    } else {
        t
    }
}

fn sm(t: f64) -> f64 {
    -((2.0 * t - 3.0) * t * t)
}

fn trunc_i(x: f64) -> i32 {
    x as i32
}

/// Bryce component/texture filter (14 kinds).
pub fn filter(v: f64, f: &Filter, gl: &Globals) -> f64 {
    let (g, b, n) = (f.gain as f64, f.bias as f64, f.n);
    match f.kind {
        0 => v,
        7 => c01(g * v + b),
        9 => c01((g * gl.g358 + b) * v),
        10 => c01((g * gl.g500 + b) * v),
        11 => c01((g * gl.g388 + b) * v),
        1 => {
            let t = g * v + b;
            if n <= 0 {
                return 1.0;
            }
            for i in 0..n {
                let q = i as f64 / n as f64;
                if !(q < t) {
                    return q;
                }
            }
            1.0
        }
        2 => {
            let mut t = g * v + b;
            if t > 0.0 {
                t -= trunc_i(t) as f64;
            } else {
                t = -t;
                let i = trunc_i(t) - (t < 0.0) as i32;
                t = 1.0 - (t - i as f64);
            }
            sm(t)
        }
        3 => c01(b - ((g * v).sin() - -1.0) * -0.5),
        4 => {
            let t = c01((g * v + b).abs());
            if t < 0.5 { t * (t - -0.5) } else { t }
        }
        5 => {
            let t = if g == 2.0 {
                v * v + b
            } else if g == 0.5 {
                v.sqrt() + b
            } else {
                (v.ln() * g).exp() + b
            };
            c01(t)
        }
        6 => {
            let t = (b + v) * g;
            (-(t * t)).exp()
        }
        8 => {
            let mut s = (gl.g500 * 1.2 - n as f64 * gl.g358 * 0.5) * g + b * v;
            let h = (gl.g500 - 0.33) * 4.0;
            if h <= 0.0 {
                return 0.0;
            }
            if h < 1.0 {
                s *= h;
            }
            c01(s)
        }
        12 => sm(sm(c01(g * v + b))),
        13 => {
            let t = g * v + b + gl.g500;
            let k = (0.9 - n as f64 * gl.g358).max(0.0);
            sm(sm(c01(t * k)))
        }
        _ => 0.0,
    }
}

/// Weight of blend modes 8..16 (Bryce keeps it in a global for the colour blend too).
fn blend_weight(mode: i32, va: f64, vb: f64, g: &Globals) -> f64 {
    match mode - 8 {
        0 => va,
        1 => vb,
        2 => g.g358,
        3 => c01(g.g500),
        4 => g.g388,
        5 => sm(c01(g.g358 * 4.0 - 0.125)),
        // Mode 14 (0x5a72d9): noise type 9 at component A's point scaled (0.125, 0.25, 0.125), smoothed twice.
        6 => W14.with(|c| c.get()),
        7 => c01((va - vb) * 3.0),
        8 => c01((vb - va) * 3.0),
        _ => 0.0,
    }
}

/// Bryce's colour blend (0x5a6ae0), colours as [b, g, r] bytes, by the same mode numbers as the
/// value blend.
fn cblend(mode: i32, a: [u8; 3], b: [u8; 3], va: f64, vb: f64, g: &Globals) -> [u8; 3] {
    let per = |f: &dyn Fn(i32, i32) -> u8| -> [u8; 3] { std::array::from_fn(|k| f(a[k] as i32, b[k] as i32)) };
    match mode {
        2 => per(&|x, y| ((x + y) >> 1) as u8),
        3 => per(&|x, y| ((x * y) >> 8) as u8),
        4 => if vb > va { b } else { a },
        5 => if vb < va { b } else { a },
        6 => per(&|x, y| (x + y).min(255) as u8),
        7 => per(&|x, y| (x as u8).wrapping_sub(y as u8)),
        8..=16 => mix(a, b, blend_weight(mode, va, vb, g)),
        17 => per(&|x, y| if x < 128 { ((x * y) >> 7) as u8 } else { 255u8.wrapping_sub((((255 - y) * (255 - x)) >> 7) as u8) }),
        18 => per(&|x, y| (x - y).unsigned_abs() as u8),
        _ => a,
    }
}

fn blend(mode: i32, va: f64, vb: f64, g: &Globals) -> f64 {
    match mode {
        2 => (vb + va) * 0.5,
        3 => vb * va,
        4 => {
            if va < vb { vb } else { va }
        }
        5 => {
            if va < vb { va } else { vb }
        }
        6 => c01(vb - 0.5 + va),
        7 => c01(va - vb),
        8..=16 => (vb - va) * blend_weight(mode, va, vb, g) + va,
        17 => {
            if va < 0.5 { (vb * va) * 2.0 } else { 1.0 - (1.0 - vb) * (1.0 - va) * 2.0 }
        }
        18 => (vb - va).abs(),
        _ => va,
    }
}

fn grad(c: &[[u8; 3]; 3], t: f64, smooth: bool) -> [u8; 3] {
    if t > 1.0 {
        return c[2];
    }
    if t < 0.0 {
        return c[0];
    }
    let mut s = t + t;
    let (a, b) = if s <= 1.0 {
        (c[0], c[1])
    } else {
        s -= 1.0;
        (c[1], c[2])
    };
    if smooth {
        s = -((s + s - 3.0) * s * s);
    }
    std::array::from_fn(|k| (a[k] as i32 + trunc_i((b[k] as i32 - a[k] as i32) as f64 * s)) as u8)
}

/// `q0`: component A's point as its accumulator left it (Bryce's global 0x637398, read by mode 10).
fn lookup(m: &ColourMap, t: f64, pm: &Perm, q: [f64; 3], q0: [f64; 3], g: &Globals) -> Option<[u8; 3]> {
    // A mode above 16 (unsigned) leaves the routine at once (0x5a4d6a `cmp eax, 0x10; ja 0x5a55a9`): the
    // colour it was handed, the map's first, comes back. calypsospacebase's planete17 has −128 as its
    // texture-wide mode: gdb (workdata/chanprobe.sh) at (2.692, 0, 39.859) gives its diffuse (0.7294, 0.6118,
    // 0.5294), the components' blend (0.9686, 0.7686, 0.5216) moved a quarter toward that first colour, and
    // (0.7020, 0.5725, 0.4824) from (0.9333, 0.7137, 0.4549) at (2.395, 0, 39.859). Its bump, built from the
    // same texture, gives Bryce's normals (0.11901, 0.94935, −0.2908) and (−0.07014, 0.99613, 0.05296) to five
    // decimals (workdata/bumpnear.sh). REBORN_RAWCMODE keeps such textures as unsupported.
    if !(0..=16).contains(&m.mode) && !crate::envflag::flag("REBORN_RAWCMODE") {
        return Some(m.c[0]);
    }
    match m.mode {
        9 => {
            // Bryce 0x5a4fa3: towards the third colour by (sin 2πt + 1)/2, then towards the second
            // by (sin 4πt + 1)/2.
            let a = t * 6.2831853072;
            let c1 = mix(m.c[0], m.c[2], (a.sin() + 1.0) * 0.5);
            Some(mix(c1, m.c[1], ((a + a).sin() + 1.0) * 0.5))
        }
        10 => {
            // Bryce 0x5a5026: the value jittered by noise type 9 at component A's point, then the
            // mode-7 gradient.
            // The buffer is built as (x, z, y) (0x5a5026.., the same instructions as mode 14's). gdb
            // (workdata/chanprobe.sh) on kairock's alienred38 at three points: Bryce's colours (0.3882, 0.2863,
            // 0.1725), (0.4078, 0.3020, 0.2000), (0.3961, 0.2902, 0.1843); with (x, y, z) ours were (0.5098,
            // 0.3333, 0.2000), (0.5255, 0.3529, 0.2235), (0.4941, 0.3333, 0.2039). REBORN_MODE10XYZ: the old order.
            let n = if crate::envflag::flag("REBORN_MODE10XYZ") { noise(pm, 9, q0[0], q0[1], q0[2], 2) } else { noise(pm, 9, q0[0], q0[2], q0[1], 2) } - 0.5 + t;
            Some(grad(&m.c, n.clamp(0.0, 1.0), false))
        }
        7 => Some(jitter(pm, grad(&m.c, t, false), q)),
        // Bryce 0x5a5547 / 0x5a556d / 0x5a5593: the map's first colour with red, green or blue
        // replaced by the value.
        1..=3 => {
            let mut c = m.c[0];
            c[(3 - m.mode) as usize] = trunc_i(t * 255.0) as u8;
            Some(c)
        }
        8 if mode_ok(8) => {
            // Bryce 0x5a4e6d: below 0.2 a sea getting lighter (r 16t, g 16 + 64t, b 64 + 92t for t = 5
            // times the value); above, white where the value and 0.4 of noise type 9 outweigh the slope
            // (g358), else the mode-6 gradient of the value.
            if t < 0.2 {
                let s = t * 5.0;
                return Some([trunc_i(64.0 - s * -92.0) as u8, trunc_i(16.0 - s * -64.0) as u8, trunc_i(s * 16.0) as u8]);
            }
            let n = noise(pm, 9, q0[0], q0[2], q0[1], 2);
            if ((t - 0.2) * 1.25 - n * -0.4) - -0.85 - g.g358 > 0.96 {
                Some([255, 255, 255])
            } else {
                Some(grad(&m.c, t, false))
            }
        }
        // Bryce 0x5a5119: each channel of the first colour as the frequency of a sine of the value.
        11 if mode_ok(11) => Some(m.c[0].map(|c| trunc_i(((((c >> 1) as f64) * t).sin() - -1.0) * 127.0) as u8)),
        13 if mode_ok(13) => {
            // Bryce 0x5a52d5: white on high flat ground, sand (r 224, g 224, b 64) at and under the
            // ground, a strip of (255, 224, 127) just above it where it is flat, else the mode-4 gradient.
            // The height is g500 with some noise type 9 in it, the slope g358.
            let n = noise(pm, 9, q0[0], q0[2], q0[1], 2);
            let s = g.g500 - n * -0.1;
            if (g.g500 - n * -0.4) - g.g358 > 0.95 {
                Some([255, 255, 255])
            } else if !(s > 0.0) {
                Some([0x40, 0xe0, 0xe0])
            } else if s < 0.08 && g.g358 < 0.12 {
                Some([0x7f, 0xe0, 0xff])
            } else {
                Some(grad(&m.c, t, true))
            }
        }
        // Bryce 0x5a5497 and 0x5a549f: the smooth gradient at the value times twice the slope (15) or
        // the levelness (16) less a quarter.
        15 | 16 if mode_ok(m.mode) => {
            let x = if m.mode == 15 { g.g358 } else { g.g388 };
            Some(grad(&m.c, ((x + x - 0.25) * t).clamp(0.0, 1.0), true))
        }
        12 => {
            // Bryce 0x5a51a8: the mode-7 gradient with per-channel sine ripples (r 4π, g 6π, b 8π).
            let c = grad(&m.c, t, false);
            let w = |k: usize, f: f64| (trunc_i(c[k] as f64 + 64.0 * (t * f).sin())).clamp(0, 255) as u8;
            Some([w(0, 25.132741228718103), w(1, 18.849555921538578), w(2, 12.566370614)])
        }
        4 => Some(grad(&m.c, t, true)),
        6 => Some(grad(&m.c, t, false)),
        5 => Some(std::array::from_fn(|k| trunc_i(m.c[0][k] as f64 + (m.c[1][k] as i32 - m.c[0][k] as i32) as f64 * t) as u8)),
        14 => {
            // Bryce 0x5a53be: white where altitude (g500) plus 0.4·noise type 9, less twice the
            // slope (g358), exceeds 0.85; elsewhere the mode-4 smooth gradient (0x5a5446).
            // The noise point is component A's point with y and z swapped, as Bryce passes it.
            let n = noise(pm, 9, q0[0], q0[2], q0[1], 2);
            if (g.g500 - n * -0.4) - g.g358 - g.g358 > 0.85 {
                Some([255, 255, 255])
            } else {
                Some(grad(&m.c, t, true))
            }
        }
        // Mode 0 hands back the colour it was given (entry 0 of the table at 0x5a55bc is the routine's
        // end 0x5a55a9), and all nine callers give the map's first colour (0x5a81db, 0x5a7e8c, ...):
        // "Waves9" of the Basic textures is (0, 85, 222) in the library (real/tx9 s32, ta2 s22).
        // REBORN_CMODE0_STORED: the colour word stored in the texture (0x380), as before.
        0 if !crate::envflag::flag("REBORN_CMODE0_STORED") => Some(m.c[0]),
        _ => None,
    }
}

/// Colour mode 7's jitter: per-channel value-noise offsets (one extra octave, gain 1.8) at
/// component A's point as the accumulator left it.
fn jitter(pm: &Perm, col: [u8; 3], q: [f64; 3]) -> [u8; 3] {
    let n = |a: f64, b: f64, c: f64| {
        let mut buf = [a, b, c];
        accumulate(pm, 6, &mut buf, 2, 1, 1).unwrap_or(0.5) - 0.5
    };
    let [x, y, z] = q;
    let d = [n(y, z, x), n(z, x, y), n(x, y, z)]; // b, g, r
    std::array::from_fn(|k| (trunc_i(col[k] as f64 - d[k] * -127.0)).clamp(0, 255) as u8)
}

fn mix(a: [u8; 3], b: [u8; 3], w: f64) -> [u8; 3] {
    if !(w > 0.0) {
        return a;
    }
    if !(w < 1.0) {
        return b;
    }
    std::array::from_fn(|k| if a[k] == b[k] { a[k] } else { (a[k] as i32 + trunc_i((b[k] as i32 - a[k] as i32) as f64 * w)) as u8 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vectors from the original evaluator (tools/re/texvectors.py):
    /// `t <record hex file> x y z g358 g500 g388 value b g r`. Skipped when absent.
    #[test]
    fn matches_original() {
        let (Some(pm), Ok(v)) = (Perm::locate(), std::env::var("REBORN_TEX_VECTORS")) else { return };
        let text = std::fs::read_to_string(v).unwrap();
        let (mut n, mut worst, mut col_bad) = (0, 0f64, 0);
        let mut tex: Option<Texture> = None;
        for l in text.lines() {
            let f: Vec<&str> = l.split_whitespace().collect();
            match f[0] {
                "rec" => {
                    let bytes: Vec<u8> = (0..f[1].len() / 2).map(|i| u8::from_str_radix(&f[1][2 * i..2 * i + 2], 16).unwrap()).collect();
                    tex = Texture::parse(&bytes, true);
                }
                "p" => {
                    let t = tex.as_ref().unwrap();
                    let x: Vec<f64> = f[1..8].iter().map(|s| s.parse().unwrap()).collect();
                    let (val, col) = t.eval(&pm, [x[0], x[1], x[2]], &Globals { g358: x[3], g500: x[4], g388: x[5] });
                    worst = worst.max((val - x[6]).abs());
                    let want: Vec<u8> = f[8..11].iter().map(|s| s.parse().unwrap()).collect();
                    col_bad += (col.to_vec() != want) as usize;
                    n += 1;
                }
                _ => {}
            }
        }
        eprintln!("btexture: {n} samples, max value error {worst:e}, colour mismatches {col_bad}");
        assert!(worst < 1e-9);
        assert!(col_bad * 50 <= n);
    }

    /// The same texture saved on PC (little-endian) and Mac (big-endian) must evaluate the same.
    #[test]
    fn byte_orders_agree() {
        let (Some(pm), Ok(v)) = (Perm::locate(), std::env::var("REBORN_TEX_PAIRS")) else { return };
        let hex = |s: &str| -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() };
        for l in std::fs::read_to_string(v).unwrap().lines() {
            let f: Vec<&str> = l.split_whitespace().collect();
            let (a, b) = (Texture::parse(&hex(f[1]), true).unwrap(), Texture::parse(&hex(f[2]), false).unwrap());
            let mut worst = 0f64;
            for k in 0..200 {
                let p = [(k as f64 * 0.731).sin() * 5.0, (k as f64 * 1.37).cos() * 5.0, k as f64 * 0.05 - 5.0];
                let g = Globals { g358: 0.3, g500: 0.6, g388: 0.2 };
                let ((va, _), (vb, _)) = (a.eval(&pm, p, &g), b.eval(&pm, p, &g));
                worst = worst.max((va - vb).abs());
            }
            eprintln!("pair {}: supported {} / {}, max diff {worst:e}", f[0], a.supported(), b.supported());
            assert!(worst < 1e-9, "{} differs", f[0]);
        }
    }
}

/// Write a DTE edit back into a C3dTexture record (`rec`: the whole record, `le`: its byte order):
/// only the fields that differ between `old` (the record as parsed) and `new` are written, as the
/// inverse of `Texture::parse`, so words the parser does not read stay as the file has them.
/// Every texture record belongs to one material (none of the 1044 diffuse textures in the 88
/// library scenes is named by two), so the edit reaches that object only.
pub fn write_diff(old: &Texture, new: &Texture, rec: &mut [u8], le: bool) {
    if rec.len() < BASE + 0x420 {
        return;
    }
    let mut put = |o: usize, v: u32| {
        let b = if le { v.to_le_bytes() } else { v.to_be_bytes() };
        rec[BASE + o..BASE + o + 4].copy_from_slice(&b);
    };
    let col = |c: [u8; 3]| (c[2] as u32) << 16 | (c[1] as u32) << 8 | c[0] as u32;
    let word = |ty: u32, mode: i32, oct: u32, acc: u32| (mode as u32 & 3) | (ty & 63) << 2 | (acc * 10 + oct % 10) << 8;
    if old.ncomp != new.ncomp {
        put(0, new.ncomp as u32);
    }
    if old.outputs != new.outputs {
        put(4, new.outputs as u32);
    }
    for k in 0..2 {
        if old.blend[k] != new.blend[k] {
            put(8 + 4 * k, new.blend[k] as u32);
        }
    }
    let combined = |t: &Texture| [t.cops[0], t.cops[1], t.ops[0], t.ops[1], t.vsel[0], t.vsel[1], t.sel];
    for (k, (a, b)) in combined(old).into_iter().zip(combined(new)).enumerate() {
        if a != b {
            put(0x3fc + 4 * k, b as u32);
        }
    }
    if old.gturb_fresh != new.gturb_fresh {
        put(0x41c, if new.gturb_fresh { 4 } else { 0 });
    }
    if old.space_turn() != new.space_turn() {
        put(0x418, new.space_turn() as u32);
    }
    let cmap = |put: &mut dyn FnMut(usize, u32), o: usize, a: &ColourMap, b: &ColourMap| {
        if a.mode != b.mode {
            put(o, b.mode as u32);
        }
        if a.space != b.space {
            put(o + 4, b.space as u32);
        }
        for j in 0..3 {
            if a.c[j] != b.c[j] {
                put(o + 8 + 4 * j, col(b.c[j]));
            }
        }
    };
    let filt = |put: &mut dyn FnMut(usize, u32), o: usize, a: &Filter, b: &Filter| {
        if a.kind != b.kind {
            put(o, b.kind as u32);
        }
        if a.n != b.n {
            put(o + 4, b.n as u32);
        }
        if a.gain != b.gain {
            put(o + 8, b.gain.to_bits());
        }
        if a.bias != b.bias {
            put(o + 12, b.bias.to_bits());
        }
    };
    cmap(&mut put, 0x3c, &old.colour, &new.colour);
    filt(&mut put, 0x2c, old.gfilter.as_ref().unwrap_or(&old.head.filter), new.gfilter.as_ref().unwrap_or(&new.head.filter));
    let (a, b) = (&old.head, &new.head);
    if (a.ntype, a.mode, a.octaves, a.acc) != (b.ntype, b.mode, b.octaves, b.acc) {
        put(0x10, word(b.ntype, b.mode, b.octaves, b.acc));
    }
    if a.amount != b.amount {
        put(0x14, b.amount as i32 as u32);
    }
    for j in 0..5 {
        if a.p[j] != b.p[j] {
            put(0x18 + 4 * j, b.p[j] as i32 as u32);
        }
    }
    for (k, &c) in COMPS.iter().enumerate() {
        let (Some(a), Some(b)) = (old.comps.get(k), new.comps.get(k)) else { continue };
        let flags = if a.has_colour != b.has_colour { (b.flags & !2) | if b.has_colour { 2 } else { 0 } } else { b.flags };
        if flags != a.flags {
            put(c, flags as u32);
        }
        if (a.ntype, a.mode, a.octaves, a.acc) != (b.ntype, b.mode, b.octaves, b.acc) {
            put(c + 8, word(b.ntype, b.mode, b.octaves, b.acc));
        }
        if (a.t_type, a.t_mode, a.t_oct, a.t_acc) != (b.t_type, b.t_mode, b.t_oct, b.t_acc) {
            put(c + 0x20, word(b.t_type, b.t_mode, b.t_oct, b.t_acc));
        }
        // The turbulence amount is an integer tenth in the file (see parse).
        if a.turb != b.turb {
            put(c + 0x24, (b.turb * 10.0).round() as i32 as u32);
        }
        for j in 0..5 {
            if a.np[j] != b.np[j] {
                put(c + 0xc + 4 * j, b.np[j] as u32);
            }
            if a.tp[j] != b.tp[j] {
                put(c + 0x28 + 4 * j, b.tp[j] as u32);
            }
        }
        filt(&mut put, c + 0x3c, &a.filter, &b.filter);
        cmap(&mut put, c + 0x4c, &a.colour, &b.colour);
        for (o, ma, mb) in [(c + 0x60, &a.m, &b.m), (c + 0xb8, &a.t, &b.t)] {
            if ma != mb {
                for j in 0..9 {
                    let v = mb[j].to_bits();
                    let (lo, hi) = (v as u32, (v >> 32) as u32);
                    if le {
                        put(o + 8 * j, lo);
                        put(o + 8 * j + 4, hi);
                    } else {
                        put(o + 8 * j, hi);
                        put(o + 8 * j + 4, lo);
                    }
                }
            }
        }
    }
}

/// Edits of a whole texture that the original's windows make (Environmental Attributes' cloud
/// buttons, the Deep Texture Editor's random button).
impl Texture {
    fn used(&self) -> usize {
        self.ncomp.min(self.comps.len())
    }

    /// The distortion of the whole anew after `head` changed.
    fn headed(&mut self) {
        self.gt_typed = self.head.ntype != 0;
        self.gturb = self.head.component(&self.comps[0]);
    }

    /// Cloud Cover's Turbulence + and - (0x4a5e70, 0x4a5f40): every used component's phase amount and
    /// the whole's, 20 at a time and not below 0. The whole's gets a noise if it has none (type 6 in
    /// three dimensions, at 60) and loses it again at 0.
    pub fn more_turbulence(&mut self, up: bool) {
        let step = if up { 20.0 } else { -20.0 };
        let n = self.used();
        for c in &mut self.comps[..n] {
            c.turb = ((c.turb * 10.0).round() + step).max(0.0) / 10.0;
        }
        let h = &mut self.head;
        if up && h.ntype == 0 {
            (h.ntype, h.mode) = (6, 2);
            h.p = [0.0, h.p[1], 60.0, 60.0, 60.0];
        }
        h.amount = (h.amount + step).max(0.0);
        if !up && h.amount == 0.0 {
            h.ntype = 0;
        }
        self.settle();
        self.headed();
    }

    /// Cloud Cover's Complexity + and - (0x4a6010, 0x4a6290): one octave more or less, 0 to 8, of every
    /// noise there is, and with it twice or half the frequency.
    pub fn more_complexity(&mut self, up: bool) {
        let k = if up { 2.0 } else { 0.5 };
        let step = |ty: u32, oct: &mut u32| {
            let on = ty > 0 && if up { *oct < 8 } else { *oct > 0 };
            if on {
                *oct = if up { *oct + 1 } else { *oct - 1 };
            }
            on
        };
        let n = self.used();
        for c in &mut self.comps[..n] {
            for (ty, oct, m, p, unit) in [(c.ntype, &mut c.octaves, &mut c.m, &mut c.np, 1.0), (c.t_type, &mut c.t_oct, &mut c.t, &mut c.tp, 360.0)] {
                if step(ty, oct) {
                    // The program holds them as they are, the file whole numbers.
                    let part = freqs(m, unit).map(|v| v * k);
                    m.iter_mut().for_each(|v| *v *= k);
                    for j in 0..3 {
                        p[2 + j] = part[j] as i32;
                    }
                }
            }
        }
        let h = &mut self.head;
        if step(h.ntype, &mut h.octaves) {
            h.p[2..].iter_mut().for_each(|v| *v *= k);
        }
        self.settle();
        self.headed();
    }

    /// A random texture (0x5a9f70). `step` is the session generator (axiom_rng).
    pub fn randomize(&mut self, step: &mut dyn FnMut() -> u32) {
        self.ncomp = pick(step, 3) as usize + 1;
        while self.comps.len() < self.ncomp {
            let c = self.comps[0].clone();
            self.comps.push(c);
        }
        let mut all = 0;
        for c in &mut self.comps[..self.ncomp] {
            c.randomize(step);
            all |= c.flags;
        }
        self.outputs = all;
        for b in &mut self.blend {
            *b = (unit(step) * 16.0) as i32;
        }
        // Colours of the whole only without any else, or one time in four.
        if all & 2 != 0 && share(step) > 0.25 {
            self.colour.mode = 0;
        } else {
            self.outputs |= 2;
            self.colour.mode = (step() & 0xf) as i32 + 1;
            self.colour.space = 0;
            for c in &mut self.colour.c {
                for k in [2, 1, 0] {
                    c[k] = (unit(step) * 255.0) as i32 as u8;
                }
            }
        }
        self.settle();
        self.headed();
    }
}

/// A matrix's three frequencies, as its rows are long.
fn freqs(m: &[f64; 9], by: f64) -> [f64; 3] {
    std::array::from_fn(|r| (((m[r * 3].powi(2) + m[r * 3 + 1].powi(2) + m[r * 3 + 2].powi(2)).sqrt() * by) as f32) as f64)
}

/// 0 .. n - 1 (the state's low twelve bits).
fn pick(step: &mut dyn FnMut() -> u32, n: u32) -> u32 {
    (step() & 0xfff) % n
}

/// 0 to 1 out of the state's low word, taken as signed (0x62b8c0).
fn unit(step: &mut dyn FnMut() -> u32) -> f64 {
    step() as i16 as f64 * 1.5259254737998596e-05 + 0.5
}

/// The same for a chance (0x62b8b0).
fn share(step: &mut dyn FnMut() -> u32) -> f64 {
    step() as i16 as f64 * 1.5259021896696422e-05 + 0.5
}

impl Component {
    /// A random component (0x5a93a0; the editor's "c1 random" to "c3 random", 0x47918f). Every
    /// number of real/ef4's saved cloud is what this makes of the generator's states from one place
    /// of the session on.
    pub fn randomize(&mut self, step: &mut dyn FnMut() -> u32) {
        self.flags = pick(step, 7) as i32 + 1;
        // The bump three times in four not.
        if share(step) <= 0.75 {
            self.flags &= !4;
        }
        if self.flags == 0 {
            self.flags = 2;
        }
        let f = &mut self.filter;
        f.kind = (unit(step) * 12.0) as i32;
        if share(step) <= 0.4 {
            f.kind = 0;
        }
        f.n = pick(step, 7) as i32 + 2;
        let gain = unit(step) * 1.5 + 0.5;
        (f.gain, f.bias) = (gain as f32, (1.0 - gain) as f32);
        match f.kind {
            1 => f.bias = 0.0,
            3 => f.gain = (unit(step) * 17.0 + 3.0) as f32,
            _ => {}
        }
        self.ntype = pick(step, 25) + 1;
        self.mode = pick(step, 3) as i32;
        self.octaves = pick(step, 3);
        self.acc = pick(step, 7) + 1;
        let place = |step: &mut dyn FnMut() -> u32, most: f64| {
            let a = unit(step) * 360.0 - 180.0;
            let b = unit(step) * 360.0 - 180.0;
            let x = (unit(step) * most + 1.0) as f32 as f64;
            [a, b, x, unit(step) * 200.0 - 100.0 + x, unit(step) * 200.0 - 100.0 + x].map(|v| v as f32 as f64)
        };
        let p = place(step, 599.0);
        (self.np, self.m) = (p.map(|v| v as i32), matrix(p));
        if share(step) <= 0.2 {
            self.t_type = pick(step, 25) + 1;
            self.t_mode = pick(step, 3) as i32;
            self.t_oct = pick(step, 3);
            self.t_acc = pick(step, 7) + 1;
            self.turb = pick(step, 101) as f64 / 10.0;
        } else {
            (self.t_type, self.t_mode, self.t_oct, self.t_acc, self.turb) = (0, 0, 0, 0, 0.0);
        }
        let p = place(step, 399.0);
        self.tp = p.map(|v| v as i32);
        self.t = matrix([p[0] + 90.0, p[1], p[2], p[3], p[4]]).map(|v| v / 360.0);
        let mode = match pick(step, 17) as i32 {
            9 | 10 => 6,
            m => m,
        };
        self.colour.mode = match (self.flags & 2 != 0, mode) {
            (true, 0) => 6,
            (true, m) => m,
            _ => 0,
        };
        self.colour.space = if share(step) <= 0.2 { 0x40 } else { 0 };
        for c in &mut self.colour.c {
            for k in [2, 1, 0] {
                c[k] = step() as u8;
            }
        }
        self.has_colour = self.flags & 2 != 0;
        self.bump_on = self.flags & 4 != 0;
    }
}
