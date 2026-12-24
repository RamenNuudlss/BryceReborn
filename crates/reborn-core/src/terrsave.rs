//! A terrain's own keys, and a terrain changed in the Terrain Editor put into its records.
//!
//! A terrain (heightfield, vtable 0x6290c0) has five timelines of its own, properties 7 to 11
//! (0x558970): how far its gradient is shifted, its heights, its gradient and the two altitudes it
//! is cut at. The editor never keys one of them alone: with Auto-Key on, what changes the terrain
//! calls the editor's own "add key" (0x4f3050 -> 0x4ef190), a key for all of them at the time
//! (0x5c98f3, which makes the tracks that are missing without a key at 0). The gradient's is only
//! kept when there is a gradient. A terrain or lattice just made gets the same keys, with Auto-Key
//! off too (0x41a0b9, 0x41a529; real/uh2: nothing but "Smooth" changed, and four tracks saved).

use crate::br3write::{add_part, Inst, Writer};
use crate::hfops::Heights;
use crate::scene::TerrainShape;
use crate::tracks::{eval, Track};
use std::sync::Arc;

pub type Colours = [[u8; 3]; 256];

/// Pointer's place in the record and class, in the order of the properties 7 to 11.
const TRACKS: [(usize, &str); 5] = [(752, "HF_eGradShift"), (756, "HF_eHFMem"), (760, "HF_eGradient"), (764, "HF_eClipMin"), (768, "HF_eClipMax")];
/// Keys this near are at the same time (0x51dda0, 0x51fbe0).
const NEAR: f64 = 1e-4;

/// What a terrain is at one time.
#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub shift: i32,
    pub heights: Heights,
    pub gradient: Option<Colours>,
    pub low: f64,
    pub high: f64,
}

/// A terrain's five tracks, those it has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keys([Option<Track>; 5]);

fn u32_at(d: &[u8], o: usize, le: bool) -> u32 {
    d.get(o..o + 4).map_or(0, |b| {
        let b: [u8; 4] = b.try_into().unwrap();
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    })
}

fn w32(v: u32, le: bool) -> [u8; 4] {
    if le { v.to_le_bytes() } else { v.to_be_bytes() }
}

fn real(v: &[u8], le: bool) -> f64 {
    v.get(..8).map_or(0.0, |b| {
        let b: [u8; 8] = b.try_into().unwrap();
        if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
    })
}

/// A height key's grid: big-endian whatever the file's own order (real/uj4's save).
pub(crate) fn heights(v: &[u8], le: bool) -> Option<Heights> {
    let n = u32_at(v, 12, le) as usize;
    let g: Vec<u16> = v.get(16..)?.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
    (n >= 2 && g.len() == n * n).then_some(Heights { n, v: g })
}

fn colours(v: &[u8]) -> Option<Colours> {
    (v.len() >= 16 + 1024).then(|| std::array::from_fn(|i| [v[17 + 4 * i], v[18 + 4 * i], v[19 + 4 * i]]))
}

/// The way between two keys' heights (0x515b40): the greater side of the two, the nearest rows and
/// columns of each, a + ((b - a) f >> 16) with f in 65536ths.
pub fn between(a: &Heights, b: &Heights, f: f64) -> Heights {
    let n = a.n.max(b.n);
    let (sa, sb, f) = ((a.n << 8) / n, (b.n << 8) / n, (f * 65536.0) as i64);
    let mix = |i: usize| {
        let (x, y) = (i % n, i / n);
        let p = a.v[(y * sa >> 8) * a.n + (x * sa >> 8)] as i64;
        let q = b.v[(y * sb >> 8) * b.n + (x * sb >> 8)] as i64;
        (p + ((q - p) * f >> 16)) as u16
    };
    Heights { n, v: (0..n * n).map(mix).collect() }
}

/// The key at or before `t` and how far it is to the next one.
pub(crate) fn way(t: &Track, at: f64) -> (usize, f64) {
    let (first, last) = (t.keys[0].0, t.keys[t.keys.len() - 1].0);
    if at <= first || t.keys.len() < 2 {
        return (0, 0.0);
    }
    if at >= last {
        return (t.keys.len() - 1, 0.0);
    }
    let at = if t.curve.is_some() { first + eval(&t.curve, (at - first) / (last - first)) * (last - first) } else { at };
    let k = t.keys.partition_point(|k| k.0 <= at).clamp(1, t.keys.len() - 1) - 1;
    let long = t.keys[k + 1].0 - t.keys[k].0;
    (k, if long > 0.0 { ((at - t.keys[k].0) / long).clamp(0.0, 1.0) } else { 0.0 })
}

impl Now {
    pub fn of(t: &TerrainShape) -> Now {
        let high = |v: f32| v as f64;
        Now {
            shift: t.gradient.as_ref().map_or(0, |g| g.1),
            heights: Heights { n: t.field.res, v: t.field.h.iter().map(|h| (h.clamp(0.0, 1.0) * 65535.0).round() as u16).collect() },
            gradient: t.gradient.as_ref().map(|g| g.0),
            low: if t.clip.0 <= 0.0 { -0.00001 } else { high(t.clip.0) },
            high: if t.clip.1 >= 1.0 { 1.00001 } else { high(t.clip.1) },
        }
    }

    fn value(&self, k: usize, le: bool) -> Option<Vec<u8>> {
        let real = |v: f64| if le { v.to_le_bytes() } else { v.to_be_bytes() }.to_vec();
        Some(match k {
            0 => w32(self.shift as u32, le).to_vec(),
            1 => {
                let h = &self.heights;
                let mut v = Vec::with_capacity(16 + 2 * h.v.len());
                for w in [2 * h.v.len() as u32, 0, 0, h.n as u32] {
                    v.extend(w32(w, le));
                }
                h.v.iter().for_each(|x| v.extend(x.to_be_bytes()));
                v
            }
            2 => {
                let mut v = w32(0x400, le).to_vec();
                v.resize(16, 0);
                self.gradient.as_ref()?.iter().for_each(|c| v.extend([0xff, c[0], c[1], c[2]]));
                v
            }
            3 => real(self.low),
            _ => real(self.high),
        })
    }
}

impl Keys {
    /// Those of the terrain at record block `block`.
    pub fn read(w: &Writer, block: u32) -> Keys {
        let d = w.block(block);
        let Some(le) = crate::br3::record_endian(d) else { return Keys::default() };
        let all = w.instances();
        Keys(std::array::from_fn(|k| {
            let i = all.get(TRACKS[k].1)?.iter().find(|i| i.ptr == u32_at(d, TRACKS[k].0, le))?;
            Track::parse(w.block(i.ib))
        }))
    }

    /// A new terrain's (0x41a0b9).
    pub fn new(t: f64, now: &Now) -> Keys {
        let mut k = Keys::default();
        k.set(t, now);
        k
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|t| t.is_none())
    }

    /// Is there a key at `t` (0x51f9d0)?
    pub fn has(&self, t: f64) -> bool {
        self.0.iter().flatten().any(|k| k.keys.iter().any(|k| (k.0 - t).abs() < NEAR))
    }

    pub fn times(&self) -> Vec<f64> {
        let mut v: Vec<f64> = self.0.iter().flatten().flat_map(|t| t.times()).collect();
        v.sort_by(|a, b| a.total_cmp(b));
        v.dedup_by(|a, b| (*a - *b).abs() < NEAR);
        v
    }

    /// Every track's own key times.
    pub fn track_times(&self) -> Vec<Vec<f64>> {
        self.0.iter().flatten().map(|t| t.times()).collect()
    }

    /// Everything gets a key at `t` (0x4ef190, 0).
    pub fn set(&mut self, t: f64, now: &Now) {
        for (k, tr) in self.0.iter_mut().enumerate() {
            let le = tr.as_ref().is_none_or(|t| t.le());
            let Some(v) = now.value(k, le) else { continue };
            // The word by a heights' or gradient's key is 0, by a number's 2 (real/te1, ufa).
            let word = if k == 1 || k == 2 { 0 } else { 2 };
            match tr {
                None => {
                    let mut n = Track::single(t, v, le);
                    n.keys[0].1 = word;
                    *tr = Some(n);
                }
                Some(tr) => match tr.keys.iter().position(|k| (k.0 - t).abs() < NEAR) {
                    Some(k) => tr.keys[k].2 = v,
                    None => {
                        let n = tr.keys.partition_point(|k| k.0 < t);
                        let word = tr.keys.get(n.max(1)).map_or(word, |k| k.1);
                        tr.keys.insert(n, (t, word, v));
                    }
                },
            }
        }
    }

    /// One property's key at `t`: a choice in the + button's menu (0x4549e0).
    pub fn set_one(&mut self, k: usize, t: f64, now: &Now) {
        let mut all = self.clone();
        all.set(t, now);
        self.0[k] = all.0[k].take();
    }

    /// The keys at `t` go; a track left without any goes with them (0x51fbe0).
    pub fn unset(&mut self, t: f64) {
        for tr in &mut self.0 {
            if let Some(x) = tr {
                x.keys.retain(|k| (k.0 - t).abs() >= NEAR);
                if x.keys.is_empty() {
                    *tr = None;
                }
            }
        }
    }

    /// The tracks go (0x51fab0: the minus button with Shift).
    pub fn clear(&mut self) {
        *self = Keys::default();
    }

    /// The gradient's track goes (0x51fd60: OK without "Keep Gradient").
    pub fn drop_gradient(&mut self) {
        self.0[2] = None;
    }

    /// What the terrain is at `t`; `was` for what has no track.
    pub fn at(&self, t: f64, was: &Now) -> Now {
        let mut now = was.clone();
        for (k, tr) in self.0.iter().enumerate() {
            let Some(tr) = tr else { continue };
            let (i, f) = way(tr, t);
            let (le, a) = (tr.le(), &tr.keys[i].2);
            let b = tr.keys.get(i + 1).filter(|_| f > 0.0).map(|k| &k.2);
            let num = |v: &[u8]| real(v, le);
            let mix = |a: f64, b: Option<f64>| b.map_or(a, |b| a + (b - a) * f);
            match k {
                0 => now.shift = mix(u32_at(a, 0, le) as i32 as f64, b.map(|b| u32_at(b, 0, le) as i32 as f64)) as i32,
                1 => {
                    if let Some(h) = heights(a, le) {
                        now.heights = match b.and_then(|b| heights(b, le)) {
                            Some(b) => between(&h, &b, f),
                            None => h,
                        };
                    }
                }
                2 => {
                    if let Some(c) = colours(a) {
                        // 256ths of the way, each byte's step >> 8 (0x5163d0).
                        let w = (f * 256.0) as i32;
                        now.gradient = Some(match b.and_then(|b| colours(b)) {
                            Some(b) => std::array::from_fn(|i| std::array::from_fn(|j| (c[i][j] as i32 + ((b[i][j] as i32 - c[i][j] as i32) * w >> 8)) as u8)),
                            None => c,
                        });
                    }
                }
                3 => now.low = mix(num(a), b.map(|b| num(b))),
                _ => now.high = mix(num(a), b.map(|b| num(b))),
            }
        }
        now
    }

    /// The tracks into the file, for the terrain at record block `block`.
    fn write(&self, w: &mut Writer, block: u32, le: bool) -> Option<()> {
        for (k, tr) in self.0.iter().enumerate() {
            let (at, class) = TRACKS[k];
            let had: Option<Inst> = {
                let p = u32_at(w.block(block), at, le);
                w.instances().get(class).and_then(|v| v.iter().find(|i| i.ptr == p)).cloned()
            };
            let ptr = match (tr, had) {
                (Some(t), Some(i)) => {
                    let new = t.bytes();
                    if w.block(i.ib) != new {
                        w.put_block(i.ib, &new);
                    }
                    continue;
                }
                (Some(t), None) => add_part(w, class, "", t.bytes(), block)?,
                (None, Some(_)) => {
                    // Its record stays, as those of deleted things do (`remove_object`).
                    0
                }
                (None, None) => continue,
            };
            let mut d = w.block(block).to_vec();
            d[at..at + 4].copy_from_slice(&w32(ptr, le));
            w.put_block(block, &d);
        }
        Some(())
    }
}

/// The class of property 7 + `k`'s track.
pub(crate) fn class(k: usize) -> &'static str {
    TRACKS[k].1
}

/// Only the keys, the record's own terrain left as it is.
pub fn write_keys(w: &mut Writer, block: u32, keys: &Keys) -> Option<()> {
    let le = crate::br3::record_endian(w.block(block)).filter(|_| w.block(block).len() >= 900)?;
    keys.write(w, block, le)
}

/// The terrain `t` with `keys` into the file's record at block `block`.
pub fn write(w: &mut Writer, block: u32, t: &TerrainShape, keys: &Keys) -> Option<()> {
    let old = w.block(block).to_vec();
    let le = crate::br3::record_endian(&old).filter(|_| old.len() >= 900)?;
    let rec = crate::br3::heightfield_record(&old, le, &t.field);
    let rec = crate::br3::sided_record(crate::br3::clipped_record(rec, le, t.clip), le, t);
    w.put_block(block, &rec);
    keys.write(w, block, le)
}

/// The keys a terrain made at `t` starts with, for its record at block `block` if that has none.
pub fn write_new(w: &mut Writer, block: u32, t: &TerrainShape) -> Option<()> {
    let at = t.born.filter(|_| !crate::envflag::flag("REBORN_TERR_NOKEYS"))?;
    let le = crate::br3::record_endian(w.block(block)).filter(|_| w.block(block).len() >= 900)?;
    if Keys::read(w, block).is_empty() {
        Keys::new(at, &Now::of(t)).write(w, block, le)?;
    }
    Some(())
}

/// The shape as it is with `now`.
pub fn shaped(t: &TerrainShape, now: &Now) -> TerrainShape {
    let field = crate::terrain::HeightField { res: now.heights.n, h: now.heights.v.iter().map(|&v| v as f32 / 65535.0).collect() };
    let mut s = TerrainShape::new(field, t.min, t.size);
    (s.mirror, s.faces, s.made, s.flat, s.born) = (t.mirror, t.faces, t.made, t.flat, t.born);
    s.clip = (now.low as f32, now.high as f32);
    s.gradient = now.gradient.map(|g| Arc::new((g, now.shift)));
    s
}
