//! What the Sky & Fog palette and Environmental Attributes write into the sky's and the sun's
//! records, and the animation keys that go with it.
//!
//! The original keeps every control as an integer and writes them all in one routine
//! (0x449380..0x44b364): only those that changed since the last time, each with a key in its own
//! track when Auto Key is on ([vtable+0x64](time, flag, track number)). Saves of the duck with one
//! control moved (real/ua2-ua12) hold the changed field and one new track of a single key; the
//! flag word is put together afresh each time. Track number n's pointer stands at record offset
//! 508 + 4n of the sky and 840 + 4n of the sun: 45 sample scenes agree on the class and the field
//! of each (examples/skymap).

use crate::br3;
use crate::br3write::{self, Writer};

/// The sky's tracks by number, with the record offset of the field each one drives.
pub const SKY: [(&str, usize); 43] = [
    ("Sky_eSkyLevel", 272),
    ("Sky_eCumulusC", 280),
    ("Sky_eCirrusC", 292),
    ("Sky_eCloudX", 304),
    ("Sky_eCloudZ", 312),
    ("Sky_eCover", 320),
    ("Sky_eAmplitude", 328),
    ("Sky_eFrequency", 336),
    ("Sky_eBaseC", 368),
    ("Sky_eHorizontC", 380),
    ("Sky_eDomeC", 392),
    ("Sky_eDefaultC", 404),
    ("Sky_eShadowInt", 416),
    ("Sky_eAmbientC", 424),
    ("Sky_eAmbientInt", 436),
    ("Sky_eHazeC", 444),
    ("Sky_eHazeAmount", 456),
    ("Sky_eFogC", 464),
    ("Sky_eFogThick", 476),
    ("Sky_eFogAmount", 484),
    ("Sky_eMoonPhAng", 680),
    ("Sky_eMoonPhES", 688),
    ("Sky_eMoonPhTA", 696),
    ("Sky_eMoonPhHard", 704),
    ("Sky_eBaseIllScl", 712),
    ("Sky_eMaxIllScl", 720),
    ("Sky_eLinkColBl", 728),
    ("Sky_eLinkValBl", 736),
    ("Sky_eRingInt", 744),
    ("Sky_eRingPriWid", 752),
    ("Sky_eRingSecWid", 760),
    ("Sky_eRBowDist", 768),
    ("Sky_eRBowVisi", 776),
    ("Sky_eRBowPriWid", 784),
    ("Sky_eRBowSecWid", 792),
    ("Sky_eRBowGndFad", 800),
    ("Sky_eRBowGndPos", 808),
    ("Sky_eRBowCldFad", 816),
    ("Sky_eRBowCldPos", 824),
    ("Sky_eVisiAirDen", 832),
    ("Sky_eWindDir", 840),
    ("Sky_eWindSpeed", 848),
    ("Sky_eWindTurb", 856),
];
const SKY_TRACKS: usize = 508;
/// The sun's: number, class, fields (the disc's colour is held twice, 0x44af67 and 0x44af81).
pub const SUN: [(usize, &str, &[usize]); 3] = [(0xb, "SunL_eDiscClr", &[644, 836]), (0xc, "SunL_eHaloClr", &[848]), (0xd, "SunL_eSunVctr", &[860])];
const SUN_TRACKS: usize = 840;
/// Sky flags every apply sets.
const ALWAYS: u32 = 0x3400_0000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Val {
    F(f64),
    C([f32; 3]),
    V([f64; 3]),
}

impl Val {
    fn bytes(&self, le: bool) -> Vec<u8> {
        let d = |v: f64| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        match self {
            Val::F(v) => d(*v).to_vec(),
            Val::V(v) => v.iter().flat_map(|v| d(*v)).collect(),
            Val::C(v) => v.iter().flat_map(|v| if le { v.to_le_bytes() } else { v.to_be_bytes() }).collect(),
        }
    }
}

/// A palette colour: its bytes over 255, as 0x449f00.. turns them back.
pub fn colour(c: [u8; 3]) -> Val {
    Val::C(c.map(|b| b as f32 * (1.0f32 / 255.0)))
}

/// What one step changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    /// Track number and value.
    pub sky: Vec<(usize, Val)>,
    /// Index into `SUN` and value.
    pub sun: Vec<(usize, Val)>,
    /// Bits of the sky's flags to clear, then to set.
    pub flags: (u32, u32),
    pub stars: Option<bool>,
    pub comets: Option<bool>,
    /// Disable Sunlight: the sun's flag 0x100 is off with it on (0x44adec).
    pub no_sun: Option<bool>,
}

impl Edit {
    pub fn is_empty(&self) -> bool {
        *self == Edit::default()
    }
}

fn get_u32(d: &[u8], o: usize, le: bool) -> u32 {
    let b = [d[o], d[o + 1], d[o + 2], d[o + 3]];
    if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
}

fn put_u32(d: &mut [u8], o: usize, v: u32, le: bool) {
    d[o..o + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
}

fn get_f64(d: &[u8], o: usize, le: bool) -> f64 {
    let mut b = [0u8; 8];
    b.copy_from_slice(&d[o..o + 8]);
    if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
}

/// The version word at 264, a small number, gives a record's byte order.
fn order(d: &[u8]) -> bool {
    d.get(264).is_some_and(|b| *b != 0)
}

/// A track's record with the value `v` at `t`: a key at that very time is replaced, else one is put
/// in between the others. None for a record not laid out as one.
fn with_key(d: &[u8], t: f64, v: Val) -> Option<Vec<u8>> {
    let (offs, vlen, le) = br3::track_key_offsets(d)?;
    let new = v.bytes(le);
    if vlen < new.len() {
        return None;
    }
    let time = |k: usize| get_f64(d, offs[k] - 44, le);
    let first = br3::first_key_time(d, (offs.len() > 1).then(|| time(1)), le);
    let mut keys: Vec<(f64, Vec<u8>)> = offs.iter().enumerate().map(|(k, o)| (if k == 0 { first } else { time(k) }, d[*o..*o + vlen].to_vec())).collect();
    let tail = d[offs.last()? + vlen..].to_vec();
    match keys.iter_mut().find(|k| (k.0 - t).abs() < 1e-10) {
        Some(k) => k.1[..new.len()].copy_from_slice(&new),
        None => {
            let at = keys.iter().position(|k| k.0 > t).unwrap_or(keys.len());
            let mut b = vec![0u8; vlen];
            b[..new.len()].copy_from_slice(&new);
            keys.insert(at, (t, b));
        }
    }
    let mut out = d[..192].to_vec();
    put_u32(&mut out, 8, keys.len() as u32, le);
    out[148..156].copy_from_slice(&Val::F(keys[0].0).bytes(le));
    for (k, (t, b)) in keys.iter().enumerate() {
        if k > 0 {
            out.extend(Val::F(*t).bytes(le));
            out.extend(if le { 2u32.to_le_bytes() } else { 2u32.to_be_bytes() });
            out.extend([0u8; 32]);
        }
        out.extend(b);
    }
    out.extend(tail);
    Some(out)
}

/// A new track holding one key (real/ua7's, 192 bytes and the value).
fn one_key(t: f64, v: Val, le: bool) -> Vec<u8> {
    let mut d = vec![0u8; 192];
    for o in [0, 4, 8] {
        put_u32(&mut d, o, 1, le);
    }
    d[148..156].copy_from_slice(&Val::F(t).bytes(le));
    put_u32(&mut d, 156, 2, le);
    d.extend(v.bytes(le));
    d
}

/// Write `v` into the fields `at` of the record in block `ib` and, with a time, as a key into the
/// track whose pointer stands at `ptr_at`; a missing one is made.
fn put(w: &mut Writer, ib: u32, at: &[usize], ptr_at: usize, class: &str, v: Val, t: Option<f64>) -> Option<()> {
    let mut rec = w.block(ib).to_vec();
    let le = order(&rec);
    let b = v.bytes(le);
    for &o in at {
        rec.get_mut(o..o + b.len())?.copy_from_slice(&b);
    }
    w.put_block(ib, &rec);
    let Some(t) = t else { return Some(()) };
    let p = get_u32(&rec, ptr_at, le);
    let inst = w.instances();
    let have = inst.get(class).and_then(|c| c.iter().find(|i| p != 0 && i.ptr == p)).copied();
    if let Some(i) = have {
        if let Some(d) = with_key(w.block(i.ib), t, v) {
            w.put_block(i.ib, &d);
        }
        return Some(());
    }
    // Shaped like any instance of the file's: only its pointer and record count.
    let like = inst.iter().filter(|(c, _)| c.contains("_e")).chain(inst.iter()).find_map(|(_, v)| v.first().copied())?;
    let q = br3write::add_track(w, class, &like, one_key(t, v, le), ib)?;
    put_u32(&mut rec, ptr_at, q, le);
    w.put_block(ib, &rec);
    Some(())
}

/// The document `bytes` with `e` in the sky's and the sun's records; `t`: the time of the keys, None
/// with Auto Key off. None when the file has no sky record.
pub fn write(bytes: Vec<u8>, e: &Edit, t: Option<f64>) -> Option<Vec<u8>> {
    let mut w = Writer::new(bytes)?;
    let find = |w: &Writer, c: &str| w.instances().get(c).and_then(|v| v.first().map(|i| i.ptr));
    let block = |w: &Writer, c: &str, p: u32| w.instances().get(c).and_then(|v| v.iter().find(|i| i.ptr == p).map(|i| i.ib));
    let sky = find(&w, "C3dBaseSky")?;
    let ib = block(&w, "C3dBaseSky", sky)?;
    let mut rec = w.block(ib).to_vec();
    let le = order(&rec);
    if rec.len() < 876 {
        return None;
    }
    let mut f = (get_u32(&rec, 268, le) & !e.flags.0) | e.flags.1 | ALWAYS;
    if let Some(on) = e.stars {
        put_u32(&mut rec, 868, if on { 2000 } else { 0 }, le);
    }
    if let Some(on) = e.comets {
        put_u32(&mut rec, 872, if on { 5 } else { 0 }, le);
    }
    if e.stars.is_some() || e.comets.is_some() {
        let on = get_u32(&rec, 868, le) != 0 || get_u32(&rec, 872, le) != 0;
        f = (f & !0x8000) | if on { 0x8000 } else { 0 };
    }
    put_u32(&mut rec, 268, f, le);
    w.put_block(ib, &rec);
    for (n, v) in &e.sky {
        let (class, at) = SKY[*n];
        // Making a track can number the blocks anew.
        let ib = block(&w, "C3dBaseSky", sky)?;
        put(&mut w, ib, &[at], SKY_TRACKS + 4 * n, class, *v, t)?;
    }
    if let Some(sun) = find(&w, "C3dSunLight") {
        for (k, v) in &e.sun {
            let (n, class, at) = SUN[*k];
            let ib = block(&w, "C3dSunLight", sun)?;
            put(&mut w, ib, at, SUN_TRACKS + 4 * n, class, *v, t)?;
        }
        if let Some(off) = e.no_sun {
            let ib = block(&w, "C3dSunLight", sun)?;
            let mut rec = w.block(ib).to_vec();
            let le = order(&rec);
            // The word it is read from (Pal::of); real/ef6's file: 0x00400501 became 0x00400401.
            // REBORN_NOSUN_268: the one before it, as before, where nothing finds it.
            let at = if crate::envflag::flag("REBORN_NOSUN_268") { 268 } else { 272 };
            let f = get_u32(&rec, at, le);
            put_u32(&mut rec, at, (f & !0x100) | if off { 0 } else { 0x100 }, le);
            w.put_block(ib, &rec);
        }
    }
    Some(w.serialize())
}

/// The names of the sky's two cloud textures, as Environmental Attributes has them: Stratus, Cumulus.
pub const CLOUDS: [&str; 2] = ["high cloud texture", "low cloud texture"];

/// The sky's cloud textures as the document holds them.
pub fn cloud_textures(bytes: &[u8]) -> [Option<crate::btexture::Texture>; 2] {
    let c = crate::br3::Composite::parse(bytes.to_vec()).ok();
    let objs = c.as_ref().map_or(Vec::new(), |c| c.objects());
    CLOUDS.map(|n| {
        let o = objs.iter().find(|o| o.class == "C3dTexture" && o.name == n)?;
        crate::btexture::Texture::parse(&o.data, *o.data.first()? == 1)
    })
}

/// The document with changed cloud textures in their records.
pub fn write_clouds(bytes: Vec<u8>, new: [Option<&crate::btexture::Texture>; 2]) -> Option<Vec<u8>> {
    let ids: Vec<(u32, Vec<u8>, usize)> = {
        let c = crate::br3::Composite::parse(bytes.clone()).ok()?;
        let objs = c.objects();
        (0..2).filter(|k| new[*k].is_some()).filter_map(|k| objs.iter().find(|o| o.class == "C3dTexture" && o.name == CLOUDS[k]).map(|o| (o.id, o.data.clone(), k))).collect()
    };
    let mut w = Writer::new(bytes)?;
    for (id, mut rec, k) in ids {
        let le = *rec.first()? == 1;
        let old = crate::btexture::Texture::parse(&rec, le)?;
        crate::btexture::write_diff(&old, new[k]?, &mut rec, le);
        w.put_block(id, &rec);
    }
    Some(w.serialize())
}

/// The sky Reset Sky and the palette's top memory dot put in place (0x445a50): the values by track
/// number as they stand in the saves after either (real/uc6 and ua14: the duck, both the same).
const DEFAULT: [Val; 43] = {
    const W: Val = Val::C([1.0; 3]);
    const B: Val = Val::C([0.2, 0.2, 1.0]);
    const fn n(v: f64) -> Val {
        Val::F(v)
    }
    [
        n(36.1328125), Val::C([0.8; 3]), W, n(0.0), n(0.0), n(0.5), n(1.0), n(0.25),
        B, W, Val::C([0.0; 3]), B, n(0.1), W, n(1.0),
        W, n(0.4), W, n(0.0), n(0.0),
        n(220.0), n(0.0), n(-30.0), n(1.0), n(1.0), n(4.0), n(1.0), n(1.0),
        n(1.0), n(5.0), n(2.5), n(100.0), n(0.3), n(0.1405408347024), n(0.1051042352657),
        n(2.0), n(0.0), n(2.0), n(0.0), n(0.5), n(0.0), n(0.5), n(0.8),
    ]
};

/// Reset Sky: the default sky and sun, still, with no key anywhere.
pub fn reset(bytes: Vec<u8>) -> Option<Vec<u8>> {
    let mut w = Writer::new(bytes)?;
    let find = |w: &Writer, c: &str| w.instances().get(c).and_then(|v| v.first().map(|i| i.ib));
    let ib = find(&w, "C3dBaseSky")?;
    let mut rec = w.block(ib).to_vec();
    if rec.len() < 876 {
        return None;
    }
    let le = order(&rec);
    put_u32(&mut rec, 268, 0x3e00_0283, le);
    for (n, v) in DEFAULT.iter().enumerate() {
        let b = v.bytes(le);
        rec[SKY[n].1..SKY[n].1 + b.len()].copy_from_slice(&b);
        put_u32(&mut rec, SKY_TRACKS + 4 * n, 0, le);
    }
    put_u32(&mut rec, 868, 0, le);
    put_u32(&mut rec, 872, 0, le);
    w.put_block(ib, &rec);
    let ib = find(&w, "C3dSunLight")?;
    let mut rec = w.block(ib).to_vec();
    if rec.len() < 896 {
        return None;
    }
    let le = order(&rec);
    put_u32(&mut rec, 272, 0x500, le);
    let sun = [Val::C([1.0; 3]), Val::C([1.0; 3]), Val::V([0.7427813527082074, 0.5570860145311555, -0.3713906763541037])];
    for ((n, _, at), v) in SUN.iter().zip(sun) {
        let b = v.bytes(le);
        for &o in *at {
            rec[o..o + b.len()].copy_from_slice(&b);
        }
        put_u32(&mut rec, SUN_TRACKS + 4 * n, 0, le);
    }
    w.put_block(ib, &rec);
    Some(w.serialize())
}

/// Tracks of the colours in `Pal::cols`, then the sun's two (indices into `SUN`).
const COLS: [usize; 8] = [1, 8, 9, 10, 11, 13, 15, 17];
/// `Pal::cols` indices of the chips.
pub const COL_CLOUD: usize = 0;
pub const COL_BASE: usize = 1;
pub const COL_HORIZON: usize = 2;
pub const COL_DOME: usize = 3;
pub const COL_OFF: usize = 4;
pub const COL_SHADOW: usize = 5;
pub const COL_HAZE: usize = 6;
pub const COL_FOG: usize = 7;
pub const COL_SUN: usize = 8;
pub const COL_HALO: usize = 9;

/// The palette's own state: the integers, colours and flags the original keeps at 0x635178.. and
/// reads from the records at 0x4496da..0x449d40.
#[derive(Clone, Debug, PartialEq)]
pub struct Pal {
    /// 0..100: shadow, cloud cover, cloud height, fog, fog height, haze (the order of
    /// `Sky::env_values`).
    pub env: [i64; 6],
    /// 0..200 and -500..500.
    pub freq: i64,
    pub amp: i64,
    pub sun: [f64; 3],
    pub flags: u32,
    pub stars: bool,
    pub comets: bool,
    pub no_sun: bool,
    pub cols: [[u8; 3]; 10],
    /// Moon phase: earthshine, softness, the light's two angles.
    pub earth: i64,
    pub soft: i64,
    pub moon: [i64; 2],
    /// Horizon illusion, ring intensity and radius.
    pub ill: i64,
    pub ring: [i64; 2],
    /// Rainbow radius and opacity.
    pub bow: [i64; 2],
    /// Volumetric density, and the blending's two.
    pub vol: i64,
    pub blend: [i64; 2],
    /// Wind direction, speed and turbulence.
    pub wind: [i64; 3],
}

/// trunc(v·a·b) in plain doubles: the program runs the x87 at 53 bits, as its C library sets it. The
/// duck's rainbow opacity 0.3 reads 30 (real/ef7 s5) and a turbulence of 0.99 reads 99 (real/ef8
/// s27), where products kept longer gave 29 and 98. REBORN_PAL_X87: those.
fn trunc2(v: f64, a: f64, b: f64) -> i64 {
    if !crate::envflag::flag("REBORN_PAL_X87") {
        return (v * a * b) as i64;
    }
    let p = v * a;
    let e = v.mul_add(a, -p);
    let q = p * b;
    let e = p.mul_add(b, -q) + e * b;
    let t = q.trunc();
    // The extended format still rounds at 64 bits: a rest below that is none.
    let rest = (q - t) + e;
    let eps = q.abs().max(1.0) * 2f64.powi(-64);
    (if q > 0.0 && rest < -eps { t - 1.0 } else if q < 0.0 && rest > eps { t + 1.0 } else { t }) as i64
}

/// floor(sqrt(v)), as CMath::isqrt (0x44ab41).
fn isqrt(v: i64) -> i64 {
    (0..=v.max(0)).take_while(|r| r * r <= v).last().unwrap_or(0)
}

impl Pal {
    pub fn read(bytes: &[u8]) -> Option<Pal> {
        let w = Writer::new(bytes.to_vec())?;
        let get = |c: &str| w.instances().get(c).and_then(|v| v.first().map(|i| w.block(i.ib).to_vec()));
        Pal::of(&get("C3dBaseSky")?, &get("C3dSunLight")?)
    }

    /// From the sky's and the sun's records.
    pub fn of(s: &[u8], u: &[u8]) -> Option<Pal> {
        if s.len() < 876 || u.len() < 896 {
            return None;
        }
        let (sl, ul) = (order(s), order(u));
        let f = |o: usize| get_f64(s, o, sl);
        let word = |o: usize| get_u32(s, o, sl);
        // _ftol(value * 255.0), as 0x449916.. reads the colours.
        let col = |d: &[u8], o: usize, le: bool| [0, 1, 2].map(|k| (f32::from_bits(get_u32(d, o + 4 * k, le)) as f64 * 255.0).clamp(0.0, 255.0) as u8);
        let round = |x: f64| (x + 0.5) as i64;
        let flags = word(268);
        let (haze, fog, fog_h) = if flags & 0x80 != 0 {
            let h = trunc2(f(456), 0.2, 100.0);
            (if h == 0 && f(456) > 0.0 { 1 } else { h }, round(f(484) * 100.0), trunc2((f(476) * 20.0 * 0.01).max(0.0).sqrt(), 100.0, 1.0))
        } else {
            (0, 0, 0)
        };
        let mut cols = [[0u8; 3]; 10];
        for (k, n) in COLS.iter().enumerate() {
            cols[k] = col(s, SKY[*n].1, sl);
        }
        cols[COL_SUN] = col(u, 836, ul);
        cols[COL_HALO] = col(u, 848, ul);
        let (level, freq, amp) = crate::skywidgets::cloud_ints(f(272), f(328), f(336));
        Some(Pal {
            env: [round(100.0 * (1.0 - f(416))), round(100.0 * (0.4 * f(320))), level as i64, fog, fog_h, haze],
            freq: freq as i64,
            amp: amp as i64,
            sun: [0, 1, 2].map(|k| get_f64(u, 860 + 8 * k, ul)),
            flags,
            stars: word(868) != 0,
            comets: word(872) != 0,
            no_sun: get_u32(u, 272, ul) & 0x100 == 0,
            cols,
            earth: trunc2(f(688), 100.0, 1.0),
            soft: trunc2(f(704) * f(704), 100.0, 1.0),
            moon: [f(680) as i64, f(696) as i64],
            ill: trunc2(f(720), 10.0, 1.0),
            ring: [trunc2(f(744), 100.0, 1.0), trunc2(f(752), 10.0, 1.0)],
            bow: [((f(784).atan() * 180.0 / std::f64::consts::PI - 2.0) * 100.0 * (1.0 / 18.0)) as i64, trunc2(f(776), 100.0, 1.0)],
            vol: trunc2(f(832), 100.0, 1.0),
            blend: [trunc2(f(728), 100.0, 1.0), trunc2(f(736), 100.0, 1.0)],
            wind: [f(840) as i64, trunc2(f(848), 100.0, 1.0), trunc2(f(856), 100.0, 1.0)],
        })
    }

    /// The flag word as every apply puts it together (0x44a078..0x44a1e0).
    pub fn word(&self) -> u32 {
        let mut f = (self.flags & !0x190) | ALWAYS;
        if f & 0x60 != 0 {
            f |= 0x10;
        }
        // Haze, fog and fog height all at nought: none of them is worked out.
        if self.env[3..].iter().any(|v| *v != 0) {
            f |= 0x80;
        }
        if self.cols[COL_DOME] != [0; 3] {
            f |= 0x100;
        }
        f
    }

    /// The records' changes that bring `from` to `self`.
    pub fn since(&self, from: &Pal) -> Edit {
        let mut e = Edit { flags: (!0, self.word()), ..Edit::default() };
        let mut put = |on: bool, n: usize, v: f64| {
            if on {
                e.sky.push((n, Val::F(v)));
            }
        };
        let (a, b) = (self, from);
        put(a.env[0] != b.env[0], 0xc, 1.0 - a.env[0] as f64 * 0.01);
        put(a.env[1] != b.env[1], 5, a.env[1] as f64 * 0.025);
        put(a.env[2] != b.env[2], 0, 4.8828125 + a.env[2] as f64 * 1.5625);
        put(a.env[3] != b.env[3], 0x13, a.env[3] as f64 * 0.01);
        put(a.env[4] != b.env[4], 0x12, (a.env[4] * a.env[4]) as f64 * 0.0005);
        put(a.env[5] != b.env[5], 0x10, a.env[5] as f64 * 0.05);
        put(a.freq != b.freq, 7, (a.freq as f64 * 0.01).clamp(1e-7, 2.0));
        // 0x44a476. (A saved file can be one off in the last bit where the texture previews left the original rounding down.)
        put(a.amp != b.amp, 6, a.amp as f64 * 0.002 * 5.0);
        put(a.moon[0] != b.moon[0], 0x14, a.moon[0] as f64);
        put(a.earth != b.earth, 0x15, a.earth as f64 * 0.01);
        put(a.moon[1] != b.moon[1], 0x16, a.moon[1] as f64);
        put(a.soft != b.soft, 0x17, isqrt(a.soft) as f64 * 0.1);
        put(a.ill != b.ill, 0x19, a.ill as f64 * 0.1);
        put(a.blend[0] != b.blend[0], 0x1a, a.blend[0] as f64 * 0.01);
        put(a.blend[1] != b.blend[1], 0x1b, a.blend[1] as f64 * 0.01);
        put(a.ring[0] != b.ring[0], 0x1c, a.ring[0] as f64 * 0.01);
        put(a.ring[1] != b.ring[1], 0x1d, a.ring[1] as f64 * 0.1);
        put(a.ring[1] != b.ring[1], 0x1e, a.ring[1] as f64 * 0.1 * 0.5);
        put(a.bow[1] != b.bow[1], 0x20, a.bow[1] as f64 * 0.01);
        // 0x44abe4..0x44ac58: the outer and, two degrees inside it, the inner edge.
        let deg = |d: f64| (d * std::f64::consts::PI * (1.0 / 180.0)).tan();
        put(a.bow[0] != b.bow[0], 0x21, deg(a.bow[0] as f64 * 18.0 * 0.01 + 2.0));
        put(a.bow[0] != b.bow[0], 0x22, deg(a.bow[0] as f64 * 18.0 * 0.01));
        put(a.vol != b.vol, 0x27, a.vol as f64 * 0.01);
        put(a.wind[0] != b.wind[0], 0x28, a.wind[0] as f64);
        put(a.wind[1] != b.wind[1], 0x29, a.wind[1] as f64 * 0.01);
        put(a.wind[2] != b.wind[2], 0x2a, a.wind[2] as f64 * 0.01);
        for (k, n) in COLS.iter().enumerate().filter(|(k, _)| a.cols[*k] != b.cols[*k]) {
            e.sky.push((*n, colour(a.cols[k])));
        }
        for (k, c) in [COL_SUN, COL_HALO].iter().enumerate().filter(|(_, c)| a.cols[**c] != b.cols[**c]) {
            e.sun.push((k, colour(a.cols[*c])));
        }
        if a.sun != b.sun {
            let l = 1.0 / (a.sun[2] * a.sun[2] + a.sun[1] * a.sun[1] + a.sun[0] * a.sun[0]).sqrt();
            e.sun.push((2, Val::V(a.sun.map(|v| v * l))));
        }
        e.stars = (a.stars != b.stars).then_some(a.stars);
        e.comets = (a.comets != b.comets).then_some(a.comets);
        e.no_sun = (a.no_sun != b.no_sun).then_some(a.no_sun);
        e
    }

    /// The sun control dragged by one mouse step (0x448290): the pointer moves the lit spot over
    /// the ball, and past its rim on to the far side.
    pub fn turn_sun(&mut self, dx: i32, dy: i32) {
        let [x, y, z] = self.sun;
        let back = if y < 0.0 { -1.0 } else { 1.0 };
        let (ax, az) = (0.005 * dx as f64 * back, 0.005 * dy as f64 * back);
        let (nx, nz) = (x + ax, z - az);
        let r = (nx * nx + nz * nz).sqrt();
        self.sun = if r > 1.0 {
            let k = (2.0 - r) / r;
            let (nx, nz) = (nx * k - ax, nz * k + az);
            let h = (1.0 - nx * nx - nz * nz).max(0.0).sqrt();
            [nx, -back * h, nz]
        } else {
            [nx, back * (1.0 - r * r).max(0.0).sqrt(), nz]
        };
    }

    /// The chips as the palette shows them: element name and its colours side by side.
    pub fn chips(&self) -> Vec<(&'static str, Vec<[u8; 3]>)> {
        let c = |k: usize| self.cols[k];
        let mut v = vec![
            ("shadow intensity picker", vec![c(COL_SHADOW)]),
            ("fog height & intensity picker", vec![c(COL_FOG)]),
            ("haze intensity picker", vec![c(COL_HAZE)]),
            ("cloud height picker", vec![c(COL_DOME)]),
            ("cloud cover picker", vec![c(COL_CLOUD)]),
            ("sun picker", vec![c(COL_SUN)]),
        ];
        match self.flags & 0xf {
            9 => v.push(("sky mode picker", vec![c(COL_HALO), c(COL_BASE), c(COL_HORIZON)])),
            0 => v.push(("sky mode picker", vec![c(COL_OFF)])),
            _ => {}
        }
        v
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn numbers_cut_off_in_doubles() {
        // The duck's rainbow opacity (real/ef7 s5) and a turbulence of 0.99 (real/ef8 s27).
        assert_eq!([super::trunc2(0.3, 100.0, 1.0), super::trunc2(0.99, 100.0, 1.0)], [30, 99]);
    }

    use super::*;

    /// The integers come back from the numbers they are written as (the palette would creep down
    /// at every reload).
    #[test]
    fn integers_come_back() {
        for n in 0..=100i64 {
            assert_eq!(trunc2(n as f64 * 0.05, 0.2, 100.0), n, "haze {n}");
        }
    }

    /// real/ua10: the duck's sun control dragged 10, 0 and then, the pointer put back to where it
    /// went down (the original warps it), 20, -10.
    #[test]
    fn sun_drag() {
        let w = [0.742781353, 0.557086015, -0.371390676];
        let mut p = Pal { env: [0; 6], freq: 0, amp: 0, sun: w, flags: 0, stars: false, comets: false, no_sun: false, cols: [[0; 3]; 10], earth: 0, soft: 0, moon: [0; 2], ill: 0, ring: [0; 2], bow: [0; 2], vol: 0, blend: [0; 2], wind: [0; 3] };
        p.turn_sun(10, 0);
        p.turn_sun(20, -10);
        for (a, b) in p.sun.iter().zip([0.892781, 0.315673, -0.321391]) {
            assert!((a - b).abs() < 2e-6, "{:?}", p.sun);
        }
    }
}
