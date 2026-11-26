//! Bryce 3D procedural textures (C3dTexture records), reimplemented from observed behaviour and
//! verified against the original evaluator running in an emulator (tools/re).
//!
//! A texture has up to three components. Each component samples a noise function through an
//! octave accumulator at a transformed point (optionally displaced by turbulence), shapes the
//! result with a filter, and may map it to colour. Components are blended pairwise, then an
//! optional texture-level filter and colour mapping are applied.

use crate::bnoise::{accumulate, supported, Perm};

/// Runtime offset 0 of the texture object inside a C3dTexture record.
const BASE: usize = 0x1f8;
const COMPS: [usize; 3] = [0x50, 0x160, 0x270];
/// Octave accumulators implemented (and verified) in bnoise::accumulate.
const ACC_OK: [u32; 9] = [0, 1, 2, 3, 4, 5, 6, 9, 10];

/// Per-shading-point globals Bryce feeds into filters and blends (slope-, altitude- and
/// orientation-like quantities; zero where unknown).
#[derive(Clone, Copy, Default)]
pub struct Globals {
    pub g358: f64,
    pub g500: f64,
    pub g388: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Filter {
    pub kind: i32,
    pub n: i32,
    pub gain: f32,
    pub bias: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ColourMap {
    pub mode: i32,
    /// Three colours as [b, g, r] bytes (Bryce's in-memory order).
    pub c: [[u8; 3]; 3],
}

#[derive(Clone, Debug)]
pub struct Component {
    pub has_colour: bool,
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
}

#[derive(Clone, Debug)]
pub struct Texture {
    pub ncomp: usize,
    pub outputs: i32,
    pub blend: [i32; 2],
    pub ops: [i32; 2],
    /// Per-blend value selector (Bryce's blend 0x5a7180, last argument): 6 takes the later
    /// component's value, 7 keeps the earlier one, anything else applies the blend mode.
    pub vsel: [i32; 2],
    pub gfilter: Option<Filter>,
    pub colour: ColourMap,
    pub stored_colour: [u8; 3],
    pub comps: Vec<Component>,
    /// How hit points are placed into texture space (Materials Lab mapping).
    pub mapping: Mapping,
}

/// Texture placement stored ahead of the evaluator block (renderer routine 0x55f440).
#[derive(Clone, Copy, Debug)]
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

    /// Per-axis frequency the renderer applies before the mode-specific factor.
    pub fn freq(&self) -> [f64; 3] {
        self.scale.map(|s| if self.picture || self.flags & 2 != 0 { 1.0 - s } else { s * 17.0 + 1.0 })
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
        ColourMap { mode: self.i(o), c: [self.col(o + 8), self.col(o + 0xc), self.col(o + 0x10)] }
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
        let comps = COMPS
            .iter()
            .map(|&c| {
                let w = r.i(c + 8);
                let tw = r.i(c + 0x20);
                Component {
                    has_colour: r.i(c) & 2 != 0,
                    ntype: ((w >> 2) & 63) as u32,
                    mode: w & 3,
                    octaves: ((w >> 8) % 10) as u32,
                    acc: ((w >> 8) / 10) as u32,
                    m: r.m9(c + 0x60),
                    // Turbulence amount: an integer in the file (Bryce converts it to float on load).
                    turb: if std::env::var_os("REBORN_TURBBITS").is_some() { r.f(c + 0x24) as f64 * 0.1 } else { r.i(c + 0x24) as f64 * std::env::var("REBORN_TURBK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.1) },
                    t_type: ((tw >> 2) & 63) as u32,
                    t_mode: tw & 3,
                    t_oct: ((tw >> 8) % 10) as u32,
                    t_acc: ((tw >> 8) / 10) as u32,
                    t: r.m9(c + 0xb8),
                    filter: r.filter(c + 0x3c),
                    colour: r.cmap(c + 0x4c),
                }
            })
            .collect();
        Some(Texture {
            ncomp: ncomp as usize,
            outputs: r.i(4),
            blend: [r.i(8), r.i(0xc)],
            ops: [r.i(0x400), r.i(0x404)],
            vsel: [r.i(0x40c), r.i(0x410)],
            // Texture-level filter enable: bit 0 of the word at 0x414 (Bryce's in-memory 0x418, the
            // file layout sitting 4 bytes lower here: clouds' Rocky gray, kind 7 gain 2, doubles
            // every value in Bryce's evaluator). REBORN_GFILTER418 reads the old offset.
            gfilter: (r.i(if std::env::var_os("REBORN_GFILTER418").is_some() { 0x418 } else { 0x414 }) & 1 != 0).then(|| r.filter(0x2c)),
            colour: r.cmap(0x3c),
            stored_colour: r.col(0x380),
            comps,
            mapping: Mapping::parse(rec, le, false),
        })
    }

    /// Can every part this texture uses be evaluated exactly?
    pub fn supported(&self) -> bool {
        self.comps[..self.ncomp].iter().all(|c| {
            supported(c.ntype)
                && ACC_OK.contains(&c.acc)
                && (c.turb == 0.0 || c.t_type == 0 || (supported(c.t_type) && ACC_OK.contains(&c.t_acc)))
                && (c.colour.mode == 0 || !c.has_colour || matches!(c.colour.mode, 4 | 5 | 6 | 7))
        }) && self.blend.iter().take(self.ncomp.saturating_sub(1)).all(|&b| b != 14)
            && matches!(self.colour.mode, 0 | 4 | 5 | 6 | 7)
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
            if !ACC_OK.contains(&c.acc) {
                c.acc = 0;
            }
            if c.turb != 0.0 && c.t_type != 0 && !(supported(c.t_type) && ACC_OK.contains(&c.t_acc)) {
                c.turb = 0.0;
            }
            if c.has_colour && c.colour.mode != 0 && !matches!(c.colour.mode, 4 | 5 | 6 | 7) {
                c.colour.mode = 6;
            }
        }
        for b in t.blend.iter_mut().take(n.saturating_sub(1)) {
            if *b == 14 {
                *b = 0;
            }
        }
        if !matches!(t.colour.mode, 0 | 4 | 5 | 6 | 7) {
            t.colour.mode = 6;
        }
        t
    }

    /// Does evaluation produce a colour (rather than leaving the stored one)?
    pub fn colour_known(&self) -> bool {
        (self.comps[0].has_colour && self.comps[0].colour.mode != 0) || (self.outputs & 2 != 0 && self.colour.mode != 0)
    }

    fn comp_value(&self, c: &Component, pm: &Perm, p: [f64; 3], g: &Globals) -> f64 {
        self.comp_value_q(c, pm, p, g).0
    }

    /// Component value and the point buffer as the accumulator leaves it (used by colour mode 7).
    fn comp_value_q(&self, c: &Component, pm: &Perm, p: [f64; 3], g: &Globals) -> (f64, [f64; 3]) {
        let m = &c.m;
        let pre = std::env::var_os("REBORN_TURBPRE").is_some();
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
            if std::env::var_os("REBORN_TURBF32").is_some() {
                q = q.map(|v| v as f32 as f64);
            }
        }
        let raw = accumulate(pm, c.ntype, &mut q, c.mode, c.octaves, c.acc).unwrap_or(0.0);
        (filter(raw, &c.filter, g), q)
    }

    /// Scalar texture value and colour ([b, g, r]) at `p`.
    pub fn eval(&self, pm: &Perm, p: [f64; 3], g: &Globals) -> (f64, [u8; 3]) {
        let mut col = self.stored_colour;
        let a = &self.comps[0];
        let (mut v, qa) = self.comp_value_q(a, pm, p, g);
        if a.has_colour {
            if let Some(c) = lookup(&a.colour, v, pm, qa) {
                col = c;
            }
        }
        for k in 1..self.ncomp {
            let vb = self.comp_value(&self.comps[k], pm, p, g);
            v = match self.vsel[k - 1] {
                6 if std::env::var_os("REBORN_NOVSEL").is_none() => vb,
                7 if std::env::var_os("REBORN_NOVSEL").is_none() => v,
                _ => blend(self.blend[k - 1], v, vb, g),
            };
        }
        if let Some(f) = &self.gfilter {
            v = filter(v, f, g);
        }
        if self.outputs & 2 != 0 && self.colour.mode != 0 {
            if let Some(ct) = lookup(&self.colour, v, pm, qa) {
                col = mix(col, ct, 0.25);
            }
        }
        (v, col)
    }
}

pub fn turbulence(p: &mut [f64; 3], c: &Component, pm: &Perm) {
    let t = &c.t;
    let mut b = [
        t[0] * p[0] + t[1] * p[1] + t[2] * p[2],
        t[3] * p[0] + t[4] * p[1] + t[5] * p[2],
        t[6] * p[0] + t[7] * p[1] + t[8] * p[2],
    ];
    for axis in 0..3 {
        if axis > 0 {
            if c.t_mode < axis as i32 {
                break;
            }
            b = [b[1], b[2], b[0]];
        }
        p[axis] += accumulate(pm, c.t_type, &mut b, c.t_mode, c.t_oct, c.t_acc).unwrap_or(0.0) * c.turb;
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
        8..=16 => {
            let w = match mode - 8 {
                0 => va,
                1 => vb,
                2 => g.g358,
                3 => c01(g.g500),
                4 => g.g388,
                5 => sm(c01(g.g358 * 4.0 - 0.125)),
                7 => c01((va - vb) * 3.0),
                8 => c01((vb - va) * 3.0),
                _ => 0.0,
            };
            (vb - va) * w + va
        }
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

fn lookup(m: &ColourMap, t: f64, pm: &Perm, q: [f64; 3]) -> Option<[u8; 3]> {
    match m.mode {
        7 => Some(jitter(pm, grad(&m.c, t, false), q)),
        4 => Some(grad(&m.c, t, true)),
        6 => Some(grad(&m.c, t, false)),
        5 => Some(std::array::from_fn(|k| trunc_i(m.c[0][k] as f64 + (m.c[1][k] as i32 - m.c[0][k] as i32) as f64 * t) as u8)),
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
