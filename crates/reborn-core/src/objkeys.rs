//! An object's own keys, one track per property as the file holds them (Obj_ePosition,
//! Obj_eOrient, Obj_eScale), so that what is moved at another time gets a key there and goes back
//! into the file as the original writes it.
//!
//! Real Bryce 3D makes the key by itself and only in the track that changed: the duck with a new
//! sphere moved up at the last frame and saved (real/kk5) has a position track of two keys,
//! (0, 1, 0) at 0 and (0, 2, 0) at 20.05, 92 bytes longer than before, and one key in the others;
//! its skull moved at time 0 (real/kk1) has the first of its three keys replaced, moved on the
//! last frame (real/kk4) a key more.

use crate::br3::{self, SaveInfo};
use crate::br3write::Writer;
use glam::{Mat3, Vec3};

/// Per track (position, orientation, scale, shear, origin): the doubles of a value and the words after them
/// (real/kk5's inserted position key: three zeros, -1, two zeros; the orientation's spin count).
const SHAPE: [(usize, &[f32]); 5] = [(3, &[0.0, 0.0, 0.0, -1.0, 0.0, 0.0]), (4, &[0.0]), (3, &[]), (3, &[]), (3, &[0.0, 0.0, 0.0, -1.0, 0.0, 0.0])];
const CLASS: [&str; 5] = ["Obj_ePosition", "Obj_eOrient", "Obj_eScale", "Obj_eShear", "Obj_eOrigin"];
/// Record offset of the five track pointers (position, orientation, scale, shear, origin).
const TRACKS: usize = 0x1ec;
/// Two times this close are the same key when keys are looked for, moved or taken away.
const SAME: f64 = 1e-6;
/// A key made at a time replaces one only at that very time: the original's times are floats, and
/// at 1.4 s (1.399999976) it puts a new key before the one at 1.4 (real/hg4, Radial Light 4; the
/// same in real/kk4, tb1). The search for a key, 0x51ce60, takes 1e-10 (0x6270b0) for the same.
/// REBORN_KEYS_NEAR: within SAME, as before.
fn very_same(a: f64, b: f64) -> bool {
    (a - b).abs() < if crate::envflag::flag("REBORN_KEYS_NEAR") { SAME } else { 1e-10 }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub t: f64,
    pub v: [f64; 4],
    /// The words after the doubles, as numbers.
    rest: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
struct Track {
    keys: Vec<Key>,
    /// What follows the last key in the file (a time map), in the file's byte order.
    tail: Vec<u8>,
    /// What it does past its last key (`br3::play_time`).
    mode: u32,
}

/// The first offset (record 0x164) of the object with record `block` at `t`, by its own track.
pub fn offset_at(w: &Writer, block: u32, t: f64) -> Option<Vec3> {
    let v = Track::parse(4, w.block(track_blocks(w, block)?[4]?))?.0.at(4, t);
    let v = Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32);
    v.is_finite().then_some(v)
}

/// Whether everything the record `block` stands in is a group that stays where it is: its place at
/// any time is then its own keys' inside that group.
pub fn in_still_groups(w: &Writer, block: u32) -> bool {
    let inst = w.instances();
    let Some(mut p) = inst.values().flatten().find(|i| i.ib == block).map(|i| i.ptr) else { return false };
    for _ in 0..64 {
        let Some(q) = crate::br3write::parent_of(w, p) else { return true };
        let Some(g) = inst.get("C3dGroupType").and_then(|v| v.iter().find(|i| i.ptr == q)) else { return false };
        let Some(d) = track_blocks(w, g.ib) else { return false };
        if d.iter().flatten().any(|b| br3::track_key_offsets(w.block(*b)).is_none_or(|(o, _, _)| o.len() > 1)) {
            return false;
        }
        p = q;
    }
    false
}

/// The places the position keys of the record `block` give at its key times and at `between` them,
/// in the world: what a motion path is drawn from. None with fewer than two keys, or where the
/// frame it stands in moves too.
pub fn track_path(w: &Writer, block: u32, between: impl Fn(&[f64]) -> Vec<f64>) -> Option<(Vec<Vec3>, Vec<Vec3>)> {
    in_still_groups(w, block).then_some(())?;
    let d = track_blocks(w, block)?;
    let (tr, _) = Track::parse(0, w.block(d[0]?))?;
    let times: Vec<f64> = tr.keys.iter().map(|k| k.t).collect();
    times.last().filter(|t| **t > 0.0 && times.len() > 1)?;
    let f = crate::br3write::frame_of(w, crate::br3write::ptr_of(w, block)?);
    let at = |t: &f64| (f.0 * glam::DVec3::from_slice(&tr.at(0, *t)[..3]) + f.1).as_vec3();
    Some((between(&times).iter().map(at).collect(), times.iter().map(at).collect()))
}

/// The keys of one object, with what turns them into a place: its first matrix and offset.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjKeys {
    base: Mat3,
    t1: Vec3,
    /// The first offset's own track, which counts over the record's `t1`.
    off: Option<Track>,
    /// The shear keys: the file's when they are not all zero, or made here.
    sh: Option<Track>,
    /// That track was changed here and goes into the file.
    bent: bool,
    /// When the file's shear keys are, for a track made here in place of one of zeros.
    sht: Vec<f64>,
    /// That track was changed here and goes into the file.
    moved: bool,
    tr: [Track; 3],
    /// Tracks the record has none of: what stands in for one here is the record's own value, and a
    /// change makes the track, with one key at its time. Real statue's plane and mesh, which have
    /// no tracks, moved at 10 s have a position track with one key at 10 and no other
    /// (real/tq5); arrangingobjectscompleted's Group 4 likewise (real/gr1).
    gone: [bool; 3],
    /// The record's second matrix, which counts while it has neither turn nor size track.
    m2: Option<Mat3>,
    /// Times that get a key in the shear and origin tracks as well (`key_all`).
    all: Vec<f64>,
}

fn u32_at(d: &[u8], o: usize, le: bool) -> u32 {
    let b = [d[o], d[o + 1], d[o + 2], d[o + 3]];
    if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
}

fn f64_at(d: &[u8], o: usize, le: bool) -> f64 {
    let b: [u8; 8] = d[o..o + 8].try_into().unwrap();
    if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
}

fn put_u32(d: &mut Vec<u8>, v: u32, le: bool) {
    d.extend(if le { v.to_le_bytes() } else { v.to_be_bytes() });
}

fn put_f64(d: &mut Vec<u8>, v: f64, le: bool) {
    d.extend(if le { v.to_le_bytes() } else { v.to_be_bytes() });
}

/// A track's curve block with its words the other way round unless `le`: kept in one order.
fn words(d: &[u8], le: bool) -> Vec<u8> {
    if le { d.to_vec() } else { d.chunks(4).flat_map(|c| c.iter().rev().copied()).collect() }
}

impl Track {
    fn single(which: usize, v: [f64; 4]) -> Track {
        Track { keys: vec![Key { t: 0.0, v, rest: SHAPE[which].1.iter().map(|f| f.to_bits()).collect() }], tail: Vec::new(), mode: 0 }
    }

    fn parse(which: usize, d: &[u8]) -> Option<(Track, bool)> {
        let (offs, vlen, le) = br3::track_key_offsets(d)?;
        let nd = SHAPE[which].0;
        if vlen < 8 * nd || vlen % 4 != 0 {
            return None;
        }
        let keys = offs
            .iter()
            .enumerate()
            .map(|(k, &o)| {
                let mut v = [0.0; 4];
                (0..nd).for_each(|j| v[j] = f64_at(d, o + 8 * j, le));
                Key { t: if k == 0 { br3::first_key_time(d, offs.get(1).map(|o| f64_at(d, o - 44, le)), le) } else { f64_at(d, o - 44, le) }, v, rest: (8 * nd..vlen).step_by(4).map(|j| u32_at(d, o + j, le)).collect() }
            })
            .collect::<Vec<_>>();
        let end = offs.last()? + vlen;
        let sane = keys.windows(2).all(|w| w[1].t.is_finite() && w[1].t >= w[0].t) && keys.iter().all(|k| k.v.iter().all(|x| x.is_finite()));
        sane.then(|| (Track { keys, tail: words(&d[end..], le), mode: u32_at(d, br3::PLAY_MODE, le) }, le))
    }

    /// The record: `head` is the 192 bytes before the first key.
    fn bytes(&self, which: usize, head: &[u8], le: bool) -> Vec<u8> {
        let mut d = head[..192].to_vec();
        let n = self.keys.len() as u32;
        d[8..12].copy_from_slice(&if le { n.to_le_bytes() } else { n.to_be_bytes() });
        d[16..20].copy_from_slice(&if le { (self.tail.len() as u32).to_le_bytes() } else { (self.tail.len() as u32).to_be_bytes() });
        d[br3::PLAY_MODE..br3::PLAY_MODE + 4].copy_from_slice(&if le { self.mode.to_le_bytes() } else { self.mode.to_be_bytes() });
        d[148..156].copy_from_slice(&if le { self.keys[0].t.to_le_bytes() } else { self.keys[0].t.to_be_bytes() });
        for (k, key) in self.keys.iter().enumerate() {
            if k > 0 {
                put_f64(&mut d, key.t, le);
                put_u32(&mut d, 2, le);
                d.extend([0u8; 32]);
            }
            let nd = SHAPE[which].0;
            key.v[..nd].iter().for_each(|&v| put_f64(&mut d, v, le));
            key.rest.iter().for_each(|&w| put_u32(&mut d, w, le));
        }
        d.extend(words(&self.tail, le));
        d
    }

    /// The value at `t`, worked out from the record by the reader's own code.
    fn at(&self, which: usize, t: f64) -> [f64; 4] {
        let mut head = [0u8; 192];
        head[0] = 1;
        head[4] = 1;
        br3::track_doubles_at(&self.bytes(which, &head, true), which == 1, SHAPE[which].0, t).unwrap_or(self.keys[0].v)
    }

    fn set(&mut self, which: usize, t: f64, v: [f64; 4]) {
        let mut head = [0u8; 192];
        (head[0], head[4]) = (1, 1);
        let curve = if self.tail.is_empty() { None } else { crate::tracks::Track::parse(&self.bytes(which, &head, true)).and_then(|t| t.curve) };
        let t = crate::tracks::played(self.mode, &curve, t, self.keys[0].t, self.keys[self.keys.len() - 1].t);
        if let Some(k) = self.keys.iter_mut().find(|k| very_same(k.t, t)) {
            k.v = v;
            return;
        }
        let at = self.keys.iter().position(|k| k.t > t).unwrap_or(self.keys.len());
        // As many words after the value as the track's other keys have.
        let mut rest: Vec<u32> = SHAPE[which].1.iter().map(|f| f.to_bits()).collect();
        rest.resize(self.keys.first().map_or(rest.len(), |k| k.rest.len()), 0);
        self.keys.insert(at, Key { t, v, rest });
    }
}

/// The one of q and -q the original's conversion of the rows `r` gives (0x5c9480): w positive when
/// their trace is not negative, else the component of the largest diagonal word. Real rd1's copies
/// of duck's skull: (0, -0.8554, 0, 0.518), then (0, 0.9933, 0, -0.1157). REBORN_TURN_ANYSIDE: as
/// it comes.
fn side(r: glam::DMat3, q: [f64; 4]) -> [f64; 4] {
    let d = [r.x_axis.x, r.y_axis.y, r.z_axis.z];
    let k = if d[0] + d[1] + d[2] >= 0.0 {
        3
    } else {
        let k = (d[1] > d[0]) as usize;
        if d[2] > d[k] { 2 } else { k }
    };
    if q[k] < 0.0 && !crate::envflag::flag("REBORN_TURN_ANYSIDE") { q.map(|v| -v) } else { q }
}

/// Rotation and scale of a matrix whose columns are scale_i times rotation column i. A sheared one
/// (an object linked to a flattened one) keeps its first column's way, and the others' lengths are
/// what stands square to those before: real/oa5's Beach Ball linked to Cone 1, record columns of
/// length 0.3411, 0.8474, 0.8280, has the scale keys (0.3411, 0.8461, 0.4559), the turn
/// (-0.1294, -0.2449, 0.0652, 0.9587) and no shear in its keys. REBORN_SPLIT_LENGTHS: the lengths.
pub(crate) fn split(m: Mat3) -> ([f64; 4], [f64; 4]) {
    if !crate::envflag::flag("REBORN_SPLIT_LENGTHS") {
        let m = m.as_dmat3();
        // A mirrored one has all three sizes negative and its axes turned round (0x604a54).
        // REBORN_SPLIT_MIRRORX: only x, as before.
        let mirrored = m.determinant() < 0.0;
        if mirrored && !crate::envflag::flag("REBORN_SPLIT_MIRRORX") {
            let (q, s) = split((m * -1.0).as_mat3());
            return (q, s.map(|v| -v));
        }
        let sign = if mirrored { -1.0 } else { 1.0 };
        let a = m.x_axis.length().max(1e-12) * sign;
        let x = m.x_axis / a;
        let y = m.y_axis - x * m.y_axis.dot(x);
        let b = y.length().max(1e-12);
        let y = y / b;
        let z = x.cross(y);
        let c = m.z_axis.dot(z).max(1e-12);
        if x.is_normalized() && y.is_normalized() {
            return (side(glam::DMat3::from_cols(x, y, z), br3::rows_quat(glam::DMat3::from_cols(x, y, z).as_mat3()).map(|v| v as f64)), [a, b, c, 0.0]);
        }
    }
    let c = [m.x_axis, m.y_axis, m.z_axis];
    let mut s = c.map(|v| v.length().max(1e-12));
    if m.determinant() < 0.0 {
        s[0] = -s[0];
    }
    let q = br3::rows_quat(Mat3::from_cols(c[0] / s[0], c[1] / s[1], c[2] / s[2]));
    (q.map(|v| v as f64), [s[0] as f64, s[1] as f64, s[2] as f64, 0.0])
}

/// Turn, size and shear of rows = diag(S) [[1, 0, 0], [h0, 1, 0], [h1, h2, 1]] R, the way `br3` reads
/// them back. The original keys all three when a turned object is sized along other axes than its
/// own: real/sp2's Mesh 2, in Camera space, (-0.0492, 0.0155, -0.1231) at that time and none at its
/// other keys'.
pub fn skew(m: Mat3) -> ([f64; 4], [f64; 4], [f64; 3]) {
    let (q, s) = split(m);
    let r = br3::quat_rows(q.map(|v| v as f32));
    let h = [m.y_axis.dot(r.x_axis) / s[1] as f32, m.z_axis.dot(r.x_axis) / s[2] as f32, m.z_axis.dot(r.y_axis) / s[2] as f32];
    (q, s, h.map(|v| if v.is_finite() { v as f64 } else { 0.0 }))
}

/// Take the keys at `t` out, the last one staying when all are there: two keys can be a float's
/// width apart (`very_same`).
fn drop_at(tr: &mut Track, t: f64) {
    let last = tr.keys.last().cloned();
    tr.keys.retain(|k| (k.t - t).abs() >= SAME);
    if tr.keys.is_empty() {
        tr.keys.extend(last);
    }
}

/// REBORN_KEYS_NOSHEAR: edits key no shear, and objects that have one have no keys here, as before.
fn no_shear() -> bool {
    crate::envflag::flag("REBORN_KEYS_NOSHEAR")
}

impl ObjKeys {
    /// Keys for an object made here: one of each, holding its place.
    pub fn new(m: Mat3, p: Vec3, plain: bool) -> ObjKeys {
        // A terrain's record has no first matrix in force: its whole shape is in the keys.
        let base = if plain { Mat3::IDENTITY } else { m };
        let (q, s) = split(m * base.inverse());
        ObjKeys { gone: [false; 3], m2: None, all: Vec::new(), base, off: None, sh: None, bent: false, sht: Vec::new(), moved: false, t1: Vec3::ZERO, tr: [Track::single(0, [p.x as f64, p.y as f64, p.z as f64, 0.0]), Track::single(1, q), Track::single(2, s)] }
    }

    /// The keys of a file's object. None when its shear or its origin takes part: those are not
    /// keyed here.
    pub fn from_file(w: &Writer, s: &SaveInfo) -> Option<ObjKeys> {
        Self::read(w, s).filter(|r| !r.1).map(|r| r.0)
    }

    /// The keys of a file's object, and whether its shear or its origin moves too: the origin's own
    /// path (`origin_at`) is right all the same.
    pub fn read(w: &Writer, s: &SaveInfo) -> Option<(ObjKeys, bool)> {
        let mut more = false;
        let d = track_blocks(w, s.block)?;
        let get = |k: usize| Track::parse(k, w.block(d[k]?)).map(|t| t.0);
        // An origin that moves is taken along. REBORN_KEYS_NOORIGIN: such an object has no keys
        // here, as before.
        let old = crate::envflag::flag("REBORN_KEYS_NOORIGIN");
        let off = if old { None } else { get(4) };
        let sh = if no_shear() { None } else { get(3).filter(|t| t.keys.iter().any(|k| k.v.iter().any(|v| v.abs() > 1e-9))) };
        let sht = if no_shear() { Vec::new() } else { get(3).map_or(Vec::new(), |t| t.keys.iter().map(|k| k.t).collect()) };
        for k in 3..if old || off.is_none() { 5 } else { 4 } {
            if k == 3 && sh.is_some() {
                continue;
            }
            let Some(b) = d[k] else { continue };
            let (offs, vlen, le) = br3::track_key_offsets(w.block(b))?;
            let v = |o: usize| (0..3).map(|j| f64_at(w.block(b), o + 8 * j, le)).collect::<Vec<f64>>();
            if vlen < 24 || offs.iter().any(|&o| v(o).iter().zip(v(offs[0])).any(|(a, b)| (a - b).abs() > 1e-9 || (k == 3 && a.abs() > 1e-9))) {
                more = true;
            }
        }
        let base = s.m1 * s.k;
        (base.determinant().abs() > crate::scene::tiny_det()).then_some(())?;
        // REBORN_KEYS_ALLTRACKS: an object lacking one of the three has no keys, as before.
        if d[..3].iter().all(|b| b.is_some()) || crate::envflag::flag("REBORN_KEYS_ALLTRACKS") {
            return Some((ObjKeys { gone: [false; 3], m2: None, all: Vec::new(), base, off, sh, bent: false, sht, moved: false, t1: s.t1, tr: [get(0)?, get(1)?, get(2)?] }, more));
        }
        let rec = w.block(s.block);
        let le = br3::record_endian(rec)?;
        let v: Vec<f64> = (0..12).map(|k| f64_at(rec, 0x17c + 8 * k, le)).collect();
        let m2 = glam::DMat3::from_cols_slice(&v[..9]).as_mat3();
        m2.is_finite().then_some(())?;
        let (q, sz) = split(m2);
        let own = [[v[9], v[10], v[11], 0.0], q, sz];
        let gone = [0, 1, 2].map(|k| d[k].is_none());
        let one = |k: usize| if gone[k] { Some(Track::single(k, own[k])) } else { get(k) };
        Some((ObjKeys { gone, m2: (gone[1] && gone[2]).then_some(m2), all: Vec::new(), base, off, sh, bent: false, sht, moved: false, t1: s.t1, tr: [one(0)?, one(1)?, one(2)?] }, more))
    }

    /// What the keys make of the first matrix's size at `t`.
    pub fn second_size(&self, t: f64) -> Vec3 {
        let s = split(self.local(t).0).1;
        Vec3::new(s[0] as f32, s[1] as f32, s[2] as f32)
    }

    /// The same keys for another object that stands at `m` at `t`: what the keys do not say of its
    /// size goes into the first matrix (Convert Object: real/cs4, Mesh 1's ten position and nine
    /// scale keys unchanged in the pyramid's record, its matrix 4 times larger).
    pub fn handed_over(&self, t: f64, m: Mat3, group: Option<(Mat3, Vec3)>) -> Option<ObjKeys> {
        let m2 = group.map_or(Mat3::IDENTITY, |g| g.0) * self.local(t).0;
        let base = m2.inverse() * m;
        (m2.determinant().abs() > crate::scene::tiny_det() && base.is_finite()).then(|| ObjKeys { base, moved: true, ..self.clone() })
    }

    /// Second matrix and position at `t`, as the record holds them.
    fn local(&self, t: f64) -> (Mat3, Vec3) {
        let (p, q, s) = (self.tr[0].at(0, t), self.tr[1].at(1, t), self.tr[2].at(2, t));
        if let Some(m) = self.m2 {
            return (m, Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32));
        }
        let mut r = br3::quat_rows(q.map(|v| v as f32));
        if let Some(sh) = &self.sh {
            let h = sh.at(3, t).map(|v| v as f32);
            (r.y_axis, r.z_axis) = (r.y_axis + r.x_axis * h[0], r.z_axis + r.x_axis * h[1] + r.y_axis * h[2]);
        }
        (Mat3::from_cols(r.x_axis * s[0] as f32, r.y_axis * s[1] as f32, r.z_axis * s[2] as f32), Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32))
    }

    /// World matrix and place at `t`, inside `group` if the object is in one.
    pub fn at(&self, t: f64, group: Option<(Mat3, Vec3)>) -> (Mat3, Vec3) {
        let (m2, t2) = self.local(t);
        let (m, p) = (m2 * self.base, m2 * self.t1_at(t) + t2);
        group.map_or((m, p), |(g, gt)| (g * m, g * p + gt))
    }

    /// The first offset and the position at `t`, as the record holds them.
    pub fn offsets(&self, t: f64) -> (Vec3, Vec3) {
        (self.t1_at(t), self.local(t).1)
    }

    /// The first offset at `t`.
    fn t1_at(&self, t: f64) -> Vec3 {
        self.off.as_ref().map_or(self.t1, |o| {
            let v = o.at(4, t);
            Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32)
        })
    }

    /// The origin put `o` further and the object's middle `p` further at `t` (in the world), as
    /// Object Attributes' Origin and Position do: the origin is what the position key holds, and
    /// the first offset takes up the difference, turned and sized as the object is. Real duck's
    /// skull at (0.1464, ..), size 2.088, turned 68.5 degrees: Origin X typed as 100 gives the position
    /// key x 9.7656 and the offset (-1.6884, 0, -4.2863) (real/rb1), Position X as 100 leaves the
    /// position key and gives the offset (1.6884, 0, 4.2863) (real/rb2).
    pub fn shift_origin(&mut self, t: f64, o: Vec3, p: Vec3, group: Option<(Mat3, Vec3)>) -> bool {
        let g = group.map_or(Mat3::IDENTITY, |g| g.0.inverse());
        let (o, p) = (g * o, g * p);
        let (m2, t2) = self.local(t);
        let d = m2.inverse() * (p - o);
        if !d.is_finite() {
            return false;
        }
        if o != Vec3::ZERO {
            let v = t2 + o;
            self.put(0, t, [v.x as f64, v.y as f64, v.z as f64, 0.0]);
        }
        if d != Vec3::ZERO {
            let v = self.t1_at(t) + d;
            let v = [v.x as f64, v.y as f64, v.z as f64, 0.0];
            match &mut self.off {
                Some(tr) => tr.set(4, t, v),
                None => {
                    let mut tr = Track::single(4, v);
                    tr.keys[0].t = t;
                    self.off = Some(tr);
                }
            }
            self.moved = true;
        }
        true
    }

    /// The object's origin at `t` in the world, what its position keys hold.
    pub fn origin_at(&self, t: f64, group: Option<(Mat3, Vec3)>) -> Vec3 {
        let p = self.local(t).1;
        group.map_or(p, |(g, gt)| g * p + gt)
    }

    /// The keys as the path in the view is drawn from them: through their places, whatever curve says
    /// when each is reached. A statue nudged a hair before its last key and saved in the original,
    /// Sphere 1's position track with a curve of four points, shows its squares at the three keys'
    /// own places (real/fx13). REBORN_MOTION_CURVED: where the curve puts the object at the keys'
    /// times, as before.
    pub fn drawn(&self) -> ObjKeys {
        let mut k = self.clone();
        if !crate::envflag::flag("REBORN_MOTION_CURVED") {
            k.tr[0].tail.clear();
        }
        k
    }

    fn parts(&self, t: f64, m: Mat3, p: Vec3, group: Option<(Mat3, Vec3)>) -> [[f64; 4]; 3] {
        let (m, p) = group.map_or((m, p), |(g, gt)| (g.inverse() * m, g.inverse() * (p - gt)));
        let m2 = m * self.base.inverse();
        let t2 = p - m2 * self.t1_at(t);
        let (q, s) = split(m2);
        [[t2.x as f64, t2.y as f64, t2.z as f64, 0.0], q, s]
    }

    /// Take the object's place at `t` into the keys: a key there in each track whose value
    /// changed. True when one did.
    pub fn set(&mut self, t: f64, m: Mat3, p: Vec3, group: Option<(Mat3, Vec3)>) -> bool {
        self.set_some(t, m, p, group, true)
    }

    /// `set`, leaving the turn's keys alone unless `turns`: an object that tracks another is turned
    /// by that and not by its keys (real/oa6: the Beach Ball's stay (0, 0, 0, 1)).
    pub fn set_some(&mut self, t: f64, m: Mat3, p: Vec3, group: Option<(Mat3, Vec3)>, turns: bool) -> bool {
        let new = self.parts(t, m, p, group);
        let mut any = turns && !no_shear() && self.bend(t, m, group);
        for (k, v) in new.into_iter().enumerate().filter(|(k, _)| turns || *k != 1) {
            let was = self.tr[k].at(k, t);
            let size = was.iter().fold(1.0f64, |a, b| a.max(b.abs()));
            // Turned by what it tracks, a thing's size comes out of another turn than its keys have, a
            // little less exactly: storm's Cone 245 got a size key from a change of time and a save.
            // REBORN_KEYS_TRACKTIGHT: told as finely as the rest, as before.
            let tol = if turns || crate::envflag::flag("REBORN_KEYS_TRACKTIGHT") { 5e-5 } else { 3e-4 };
            let far = |sg: f64| (0..4).any(|j| (sg * v[j] - was[j]).abs() > tol * size);
            if far(1.0) && !(k == 1 && !far(-1.0)) {
                self.put(k, t, v);
                any = true;
            }
        }
        any
    }

    /// The shear of the object standing at `m` into its track at `t`, where it is another than the
    /// keys have.
    fn bend(&mut self, t: f64, m: Mat3, group: Option<(Mat3, Vec3)>) -> bool {
        let h = skew(group.map_or(m, |g| g.0.inverse() * m) * self.base.inverse()).2;
        let was = self.sh.as_ref().map_or([0.0; 4], |s| s.at(3, t));
        if (0..3).all(|j| (h[j] - was[j]).abs() <= 5e-5) {
            return false;
        }
        let at = if self.sht.is_empty() { self.track_times()[1].clone() } else { self.sht.clone() };
        self.shear_key(t, h, &at);
        true
    }

    fn shear_key(&mut self, t: f64, h: [f64; 3], at: &[f64]) {
        let none = || {
            let mut tr = Track::single(3, [0.0; 4]);
            tr.keys[0].t = at.first().copied().unwrap_or(t);
            at.iter().for_each(|&a| tr.set(3, a, [0.0; 4]));
            tr
        };
        self.sh.get_or_insert_with(none).set(3, t, [h[0], h[1], h[2], 0.0]);
        self.bent = true;
    }

    /// `set` with what `split` leaves out in the shear track, as Multi-Replicate's copies have it:
    /// real/rd1's Mesh 3, sized along its axes after a turn, (0, -0.6495, 0) at 0 and none at the
    /// other keys' times (the way `br3` reads them: rows = diag(S) [[1, 0, 0], [h0, 1, 0], [h1, h2, 1]] R).
    pub fn set_sheared(&mut self, t: f64, m: Mat3, p: Vec3, group: Option<(Mat3, Vec3)>, at: &[f64]) {
        let m2 = group.map_or(m, |g| g.0.inverse() * m) * self.base.inverse();
        self.set(t, m, p, group);
        let h = skew(m2).2;
        if self.sh.is_none() && h.iter().all(|v| v.abs() < 1e-5) {
            return;
        }
        self.shear_key(t, h, at);
    }

    /// The value of track `k` at `t`: a key there, the track's first when it had none.
    fn put(&mut self, k: usize, t: f64, v: [f64; 4]) {
        if std::mem::take(&mut self.gone[k]) {
            (self.tr[k].keys[0].t, self.tr[k].keys[0].v) = (t, v);
            if k > 0 {
                self.m2 = None;
            }
        } else {
            self.tr[k].set(k, t, v);
        }
    }

    /// A key at `t` in all five tracks, those the object has none of made for it: what a copy gets
    /// when it is first moved (real pendulum's cylinder, duplicated and nudged at 1.4 s, has a key
    /// there in every track, where the cylinder nudged itself has one in its position track only:
    /// real/pn2, pn3; statue's copies, which had no tracks, have five of one key each, real/tq6).
    pub fn key_all(&mut self, t: f64) {
        self.add(t);
        if !self.all.iter().any(|a| very_same(*a, t)) {
            self.all.push(t);
        }
    }

    /// It was made at `t`: its keys at the start are there.
    pub fn made_at(mut self, t: f64) -> ObjKeys {
        for tr in &mut self.tr {
            if let [k] = &mut tr.keys[..] {
                k.t = t;
            }
        }
        self
    }

    /// The time of its first position key.
    pub fn first(&self) -> f64 {
        self.tr[0].keys.first().map_or(0.0, |k| k.t)
    }

    /// Its position keys, in the frame it stands in.
    pub fn stops(&self) -> Vec<glam::DVec3> {
        self.tr[0].keys.iter().map(|k| glam::DVec3::new(k.v[0], k.v[1], k.v[2])).collect()
    }

    /// Whether there is something for the file: more than the one key each object starts with, or
    /// a track made here.
    pub fn to_save(&self) -> bool {
        self.animated() || !self.all.is_empty() || self.tr.iter().zip(self.gone).any(|(t, g)| !g && t.keys[0].t != 0.0)
    }

    /// What the object's place does past its last key (`br3::PLAY_MODE`).
    pub fn play(&self) -> u32 {
        self.tr[0].mode
    }

    pub fn set_play(&mut self, mode: u32) {
        self.tr[0].mode = mode;
    }

    /// The object was inside `old` and is now inside `new` (linked, unlinked, grouped): every key
    /// is put into the new frame, the places in the world staying.
    pub fn regroup(&mut self, old: Option<(Mat3, Vec3)>, new: Option<(Mat3, Vec3)>) {
        let id = (Mat3::IDENTITY, Vec3::ZERO);
        let ((a, at), (b, bt)) = (old.unwrap_or(id), new.unwrap_or(id));
        if b.determinant().abs() < crate::scene::tiny_det() {
            return;
        }
        let d = b.inverse() * a;
        let v = b.inverse() * (at - bt);
        let was = self.clone();
        for k in &mut self.tr[0].keys {
            let p = d * Vec3::new(k.v[0] as f32, k.v[1] as f32, k.v[2] as f32) + v;
            k.v = [p.x as f64, p.y as f64, p.z as f64, 0.0];
        }
        for w in 1..3 {
            for k in &mut self.tr[w].keys {
                let (q, s) = split(d * was.local(k.t).0);
                k.v = if w == 1 { q } else { s };
            }
        }
        // The new frame takes the shear out of the keys (`split`, real/oa5).
        if !d.abs_diff_eq(Mat3::IDENTITY, 1e-6) {
            if let Some(sh) = &mut self.sh {
                sh.keys.iter_mut().for_each(|k| k.v = [0.0; 4]);
                self.bent = true;
            }
        }
        self.m2 = self.m2.map(|m| d * m);
    }

    /// A key at `t` in every track, holding the value there now.
    pub fn add(&mut self, t: f64) {
        for k in 0..3 {
            let v = self.tr[k].at(k, t);
            self.put(k, t, v);
        }
    }

    /// Take the keys at `t` away; a track keeps its last one.
    pub fn remove(&mut self, t: f64) {
        if let Some(sh) = self.sh.as_mut().filter(|s| s.keys.len() > 1) {
            drop_at(sh, t);
            self.bent = true;
        }
        for tr in &mut self.tr {
            if tr.keys.len() > 1 {
                drop_at(tr, t);
                // The first key left keeps its time, as pendulum's Radial Light 1 with its one key
                // at 1.53 s. REBORN_FIRSTKEY0: it goes to the start, as before.
                if crate::envflag::flag("REBORN_FIRSTKEY0") {
                    tr.keys[0].t = 0.0;
                }
            }
        }
    }

    /// Move the keys at `from` to `to`. The ones at the start stay.
    pub fn shift(&mut self, from: f64, to: f64) {
        self.bent |= self.sh.is_some();
        for tr in self.tr.iter_mut().chain(&mut self.sh) {
            for k in tr.keys.iter_mut().skip(1).filter(|k| (k.t - from).abs() < SAME) {
                k.t = to;
            }
            tr.keys[1..].sort_by(|a, b| a.t.total_cmp(&b.t));
        }
    }

    /// Every position key put `d` further, what the object hangs on being at `group`.
    pub fn slide(&mut self, d: Vec3, group: Option<(Mat3, Vec3)>) {
        let d = group.map_or(d, |g| g.0.inverse() * d);
        for k in &mut self.tr[0].keys {
            (0..3).for_each(|j| k.v[j] += d[j] as f64);
        }
    }

    /// Key times of each track: position, orientation, scale.
    pub fn track_times(&self) -> [Vec<f64>; 3] {
        [0, 1, 2].map(|k| self.tr[k].keys.iter().filter(|_| !self.gone[k]).map(|k| k.t).collect())
    }

    /// Every key's time multiplied by `r`.
    pub fn stretch(&mut self, r: f64) {
        self.tr.iter_mut().chain(&mut self.off).chain(&mut self.sh).flat_map(|t| &mut t.keys).for_each(|k| k.t *= r);
        self.all.iter_mut().for_each(|t| *t *= r);
        self.moved |= self.off.is_some();
        self.bent |= self.sh.is_some();
        self.sht.iter_mut().for_each(|t| *t *= r);
    }

    /// Every time that has a key.
    pub fn times(&self) -> Vec<f64> {
        let mut v: Vec<f64> = self.track_times().concat();
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < SAME);
        v
    }

    pub fn animated(&self) -> bool {
        self.tr.iter().any(|t| t.keys.len() > 1)
    }

    /// Write the keys into object record `block`'s tracks. `made` is set for an object made here:
    /// the record's matrix at `now` as the save worked it out, and the reader's factor; its first
    /// matrix is then written so that the keys give that place.
    pub fn write(&self, w: &mut Writer, block: u32, made: Option<(Mat3, f32, bool, f64)>) -> bool {
        let Some(ids) = track_blocks(w, block) else { return false };
        let mut tr = self.tr.clone();
        if let Some((now_m, k, plain, now)) = made {
            let mut rec = w.block(block).to_vec();
            let Some(le) = br3::record_endian(&rec) else { return false };
            let (mut m2, t2) = self.local(now);
            let mut first = None;
            let m1 = if plain {
                // now_m = f x (second matrix): the file's shape against ours.
                let f = now_m.x_axis.length() / (m2 * self.base).x_axis.length().max(1e-12) / k;
                m2 = m2 * f;
                tr[2].keys.iter_mut().for_each(|key| key.v.iter_mut().for_each(|v| *v *= f as f64));
                // A terrain's is its height map's scale, 1/side and 1/65535: with the identity the
                // original showed a new terrain moved at 10 s nowhere (real/ha4).
                // REBORN_TERRAIN_KEYM1: the identity, as before.
                let own = glam::DMat3::from_cols_array(&std::array::from_fn(|j| f64_at(&rec, 0x11c + 8 * j, le)));
                let terrain = w.instances().get("C3dHeightField").is_some_and(|v| v.iter().any(|i| i.ib == block));
                if terrain && own.is_finite() && !crate::envflag::flag("REBORN_TERRAIN_KEYM1") {
                    first = Some(own);
                }
                Mat3::IDENTITY
            } else {
                m2.inverse() * now_m * (1.0 / k)
            };
            let mut put = |o: usize, b: f64| {
                rec[o..o + 8].copy_from_slice(&if le { b.to_le_bytes() } else { b.to_be_bytes() });
            };
            for (o, m) in [(0x11c, first.unwrap_or(m1.as_dmat3())), (0x17c, m2.as_dmat3())] {
                m.to_cols_array().iter().enumerate().for_each(|(j, v)| put(o + 8 * j, *v));
            }
            (0..3).for_each(|j| put(0x164 + 8 * j, 0.0));
            (0..3).for_each(|j| put(0x1c4 + 8 * j, t2[j] as f64));
            w.put_block(block, &rec);
        }
        let mut ok = true;
        for k in (0..3).filter(|&k| !self.gone[k]) {
            ok &= put_track(w, block, k, ids[k], &tr[k]).is_some();
        }
        if let Some(t) = self.sh.as_ref().filter(|_| self.bent || made.is_some()) {
            ok &= put_track(w, block, 3, ids[3], t).is_some();
        }
        if let Some(t) = self.off.as_ref().filter(|_| self.moved && made.is_none()) {
            ok &= put_track(w, block, 4, ids[4], t).is_some();
        }
        if !self.all.is_empty() {
            ok &= key_rest(w, block, track_blocks(w, block).map_or([ids[3], ids[4]], |d| [d[3], d[4]]), &self.all).is_some();
        }
        ok
    }
}

/// Keys at `times` in the shear and origin tracks of the record at block `ib`, with the values there.
fn key_rest(w: &mut Writer, ib: u32, ids: [Option<u32>; 2], times: &[f64]) -> Option<()> {
    for k in 3..5 {
        let t = match ids[k - 3] {
            Some(b) => {
                let mut t = Track::parse(k, w.block(b))?.0;
                for &a in times {
                    let v = t.at(k, a);
                    t.set(k, a, v);
                }
                t
            }
            // No shear, and the origin's offset of the record (0x164).
            None => {
                // A group's record has no byte order tag, and its copy gets these too (real/th3).
                let le = crate::br3write::endian_at(w, ib)?;
                let rec = w.block(ib);
                let v = if k == 4 { [0, 1, 2].map(|j| f64_at(rec, 0x164 + 8 * j, le)) } else { [0.0; 3] };
                let mut t = Track::single(k, [v[0], v[1], v[2], 0.0]);
                t.keys[0].t = *times.first()?;
                t
            }
        };
        put_track(w, ib, k, ids[k - 3], &t)?;
    }
    Some(())
}

/// Put track `k` of the record at block `ib` into the file: over the one it has, block `at`, else
/// a new one like any of its class, which the record then points at.
fn put_track(w: &mut Writer, ib: u32, k: usize, at: Option<u32>, t: &Track) -> Option<()> {
    if let Some(b) = at {
        let old = w.block(b).to_vec();
        let le = br3::track_key_offsets(&old)?.2;
        w.put_block(b, &t.bytes(k, old.get(..192)?, le));
        return Some(());
    }
    let i = w.instances().get(CLASS[k]).and_then(|v| v.first().copied())?;
    let old = w.block(i.ib).to_vec();
    let tle = br3::track_key_offsets(&old)?.2;
    // A new track has a head of its own: the words 1, 1, and 2 by its key (real/tq5's Mesh 1). Another
    // track's says how long the time map after the keys is (word 4: 0 or just that in each of the
    // 6049 placement tracks of the 87 scenes), and with statue's Sphere 1's, 156 bytes for a map that
    // was not there, the original did not open the file (real/gzb, gze). REBORN_TRACK_HEADS: the head of
    // the first track of the class, as before.
    let head = if crate::envflag::flag("REBORN_TRACK_HEADS") { old.get(..192)?.to_vec() } else { crate::tracks::Track::single(0.0, vec![0; 4], tle).bytes()[..192].to_vec() };
    let ptr = crate::br3write::add_track(w, CLASS[k], &i, t.bytes(k, &head, tle), ib)?;
    let mut rec = w.block(ib).to_vec();
    // A group's record has no byte order tag.
    let le = crate::br3write::endian_at(w, ib)?;
    rec[TRACKS + 4 * k..TRACKS + 4 * k + 4].copy_from_slice(&if le { ptr.to_le_bytes() } else { ptr.to_be_bytes() });
    w.put_block(ib, &rec);
    Some(())
}

/// A key at `t` in every track of the record at block `ib` but its position's: a copy that rides a
/// path, first taken along it (`ObjKeys::key_all`; real/hz2's Sphere 3).
pub fn key_turn(w: &mut Writer, ib: u32, t: f64) -> Option<()> {
    let ids = track_blocks(w, ib)?;
    let le = crate::br3write::endian_at(w, ib)?;
    let rec = w.block(ib);
    let v: Vec<f64> = (0..9).map(|k| f64_at(rec, 0x17c + 8 * k, le)).collect();
    let (q, s, _) = skew(glam::DMat3::from_cols_slice(&v).as_mat3());
    for (k, v) in [(1, q), (2, s)] {
        let tr = match ids[k] {
            Some(b) => {
                let mut tr = Track::parse(k, w.block(b))?.0;
                let v = tr.at(k, t);
                tr.set(k, t, v);
                tr
            }
            None => {
                let mut tr = Track::single(k, v);
                tr.keys[0].t = t;
                tr
            }
        };
        put_track(w, ib, k, ids[k], &tr)?;
    }
    key_rest(w, ib, [ids[3], ids[4]], &[t])
}

/// The record at block `ib` was made at `t`: the one key each of its tracks has at the start is
/// there. Real bouncingbal's new Plane 3 at 5 s has all five at 5 (real/hz2), a new sphere too (xa).
pub fn made_at(w: &mut Writer, ib: u32, t: f64) {
    for (k, b) in track_blocks(w, ib).into_iter().flatten().enumerate() {
        let Some((b, (mut tr, _))) = b.and_then(|b| Some((b, Track::parse(k, w.block(b))?))) else { continue };
        if let ([key], true) = (&mut tr.keys[..], t > 0.0) {
            if key.t == 0.0 {
                key.t = t;
                put_track(w, ib, k, Some(b), &tr);
            }
        }
    }
}

/// Put the rows `m` (in the frame it stands in) into the record at block `ib`, its keys left alone:
/// how a light that tracks something is saved turned (real/tq5).
pub fn turn_record(w: &mut Writer, ib: u32, m: glam::DMat3) -> bool {
    let mut rec = w.block(ib).to_vec();
    let Some(le) = crate::br3write::endian_at(w, ib).filter(|_| rec.len() >= TRACKS + 20) else { return false };
    for (j, v) in m.to_cols_array().iter().enumerate() {
        rec[0x17c + 8 * j..0x184 + 8 * j].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
    w.put_block(ib, &rec);
    true
}

/// Move the group whose record is block `ib` by `d` (in the frame the record stands in) at time
/// `t`, as the original does: the group's own record and keys change and nothing in it does. Real
/// arrangingobjectscompleted's Group 4, whose record has no tracks at all, dragged and saved
/// (real/gr1): the new place at 0x1c4 and a position track with one key, no other track; resized
/// (real/gr3): the rows at 0x17c and a key in all five tracks (REBORN_GROUP_SCALEONLY: in the
/// position's and the scale's only, as before). `all`: a key in every track, as a copy gets when it
/// is first moved (`ObjKeys::key_all`). `t0`: the time the record itself is kept at. False
/// (nothing changed) when an origin away from its place is keyed. A shear that comes out of it is
/// keyed too (real/gsk2: duck grouped, turned about two axes, then sized in World space: (-0.1327, 0, 0)).
/// REBORN_KEYS_NOSHEAR: nothing changed for that either, as before.
pub fn move_group(w: &mut Writer, ib: u32, t: f64, t0: f64, d: (glam::DMat3, glam::DVec3), all: bool) -> bool {
    use glam::{DMat3, DVec3};
    let mut rec = w.block(ib).to_vec();
    let Some(le) = crate::br3write::endian_at(w, ib).filter(|_| rec.len() >= TRACKS + 20) else { return false };
    let Some(ids) = track_blocks(w, ib) else { return false };
    let v: Vec<f64> = (0..12).map(|k| f64_at(&rec, 0x17c + 8 * k, le)).collect();
    let (m, p) = (DMat3::from_cols_slice(&v[..9]), DVec3::from_slice(&v[9..]));
    let (q, s, h) = skew(m.as_mat3());
    let flat = no_shear();
    let whole = |q: [f64; 4], s: [f64; 4], h: [f64; 4]| {
        let r = br3::quat_rows(q.map(|v| v as f32)).as_dmat3();
        let h = if flat { [0.0; 4] } else { h };
        DMat3::from_cols(r.x_axis * s[0], (r.x_axis * h[0] + r.y_axis) * s[1], (r.x_axis * h[1] + r.y_axis * h[2] + r.z_axis) * s[2])
    };
    let h = [h[0], h[1], h[2], 0.0];
    let of = |k: usize, v: [f64; 4]| match ids[k] {
        Some(b) => Track::parse(k, w.block(b)).map(|t| t.0),
        None => Some(Track::single(k, v)),
    };
    // A track it had none of starts with the key made here (`ObjKeys::gone`): statue's path and
    // lights have one at 10 s and none at the start (real/tq5).
    let key = |ks: &mut [Track; 3], k: usize, v: [f64; 4]| {
        if ids[k].is_none() && !crate::envflag::flag("REBORN_KEYS_ALLTRACKS") {
            (ks[k].keys[0].t, ks[k].keys[0].v) = (t, v);
        } else {
            ks[k].set(k, t, v);
        }
    };
    let mut made = [true, false, false];
    let (Some(a), Some(b), Some(c)) = (of(0, [p.x, p.y, p.z, 0.0]), of(1, q), of(2, s)) else { return false };
    let mut ks = [a, b, c];
    let Some(mut sk) = of(3, h) else { return false };
    let held: &[usize] = if flat { &[3, 4] } else { &[4] };
    let sheared = ids[3].or(ids[4]).is_some_and(|_| held.iter().filter_map(|&k| ids[k]).any(|b| {
        br3::track_key_offsets(w.block(b)).is_none_or(|(offs, vlen, le)| vlen < 24 || offs.iter().any(|&o| (0..3).any(|j| f64_at(w.block(b), o + 8 * j, le).abs() > 1e-6)))
    }));
    let near = |a: DMat3, b: DMat3| a.abs_diff_eq(b, 1e-4 * b.to_cols_array().iter().fold(1e-6f64, |a, v| a.max(v.abs())));
    // Without tracks for them the rows count as they are, sheared or not, until they change.
    let turned = !d.0.abs_diff_eq(DMat3::IDENTITY, 1e-6);
    if turned && (sheared || (ids[1].is_none() && !near(whole(q, s, h), m))) {
        return false;
    }
    let (p1, q1, s1, h1) = (ks[0].at(0, t), ks[1].at(1, t), ks[2].at(2, t), sk.at(3, t));
    let mut bent = false;
    let to = d.0 * DVec3::new(p1[0], p1[1], p1[2]) + d.1;
    key(&mut ks, 0, [to.x, to.y, to.z, 0.0]);
    if turned {
        let want = d.0 * whole(q1, s1, h1);
        let (q, s, h) = skew(want.as_mat3());
        let h = [h[0], h[1], h[2], 0.0];
        if !near(whole(q, s, h), want) {
            return false;
        }
        if !flat && (0..3).any(|j| (h[j] - h1[j]).abs() > 5e-5) {
            if ids[3].is_none() {
                (sk.keys[0].t, sk.keys[0].v) = (t, h);
            } else {
                sk.set(3, t, h);
            }
            bent = true;
        }
        let far = |a: [f64; 4], b: [f64; 4]| (0..4).any(|j| (a[j] - b[j]).abs() > 5e-5 * b.iter().fold(1.0f64, |m, v| m.max(v.abs())));
        if far(q, q1) && far(q.map(|v| -v), q1) {
            key(&mut ks, 1, q);
            made[1] = true;
        }
        if far(s, s1) {
            key(&mut ks, 2, s);
            made[2] = true;
        }
    }
    let all = all || made[2] && !crate::envflag::flag("REBORN_GROUP_SCALEONLY");
    // With a track for one part and none for another, the original takes that one as nothing when
    // it next goes by the tracks: rendertut's chair, a group 2.6 times its own size, turned and
    // saved with two tracks, shrank to size 1 there (real/xr1). It does so to groups it moved
    // itself, with the position's track alone (Group 4 of 0.95 in rf1 and sg2). So one with a turn
    // or size of its own gets all five here. REBORN_GROUP_POSONLY: those that change, as before.
    let all = all || ids[1].is_none() && ids[2].is_none() && !near(m, DMat3::IDENTITY) && !crate::envflag::flag("REBORN_GROUP_POSONLY");
    if all {
        for k in 1..3 {
            let v = ks[k].at(k, t);
            key(&mut ks, k, v);
            made[k] = true;
        }
    }
    // The record as the keys have it at its own time; rows that did not change stay to the bit.
    let p = ks[0].at(0, t0);
    let mut put = |o: usize, v: f64| rec[o..o + 8].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    (0..3).for_each(|j| put(0x1c4 + 8 * j, p[j]));
    if turned {
        whole(ks[1].at(1, t0), ks[2].at(2, t0), sk.at(3, t0)).to_cols_array().iter().enumerate().for_each(|(j, v)| put(0x17c + 8 * j, *v));
    }
    w.put_block(ib, &rec);
    let old = crate::envflag::flag("REBORN_KEYS_ALLTRACKS");
    for k in 0..3 {
        if (k == 0 || made[k] || (turned && (old || ids[k].is_some()))) && put_track(w, ib, k, ids[k], &ks[k]).is_none() {
            return false;
        }
    }
    if bent && put_track(w, ib, 3, ids[3], &sk).is_none() {
        return false;
    }
    let Some(ids) = track_blocks(w, ib) else { return false };
    !all || key_rest(w, ib, [ids[3], ids[4]], &[t]).is_some()
}

/// When the shear keys of the object with record `block` are.
pub fn shear_times(w: &Writer, block: u32) -> Vec<f64> {
    track_blocks(w, block).and_then(|d| Track::parse(3, w.block(d[3]?))).map_or(Vec::new(), |t| t.0.keys.iter().map(|k| k.t).collect())
}

/// Slide the record at block `ib` and every one of its position keys by `d` (world), when it has
/// any. False: nothing changed.
pub fn slide_record(w: &mut Writer, ib: u32, d: glam::DVec3) -> bool {
    let Some([Some(t), ..]) = track_blocks(w, ib) else { return false };
    let mut keys = w.block(t).to_vec();
    let Some((offs, vlen, le)) = br3::track_key_offsets(&keys).filter(|(o, v, _)| !o.is_empty() && *v >= 24) else { return false };
    let (Some(p), Some(rle)) = (crate::br3write::ptr_of(w, ib), crate::br3write::endian_at(w, ib)) else { return false };
    let d = crate::br3write::frame_of(w, p).0.inverse() * d;
    if !d.is_finite() {
        return false;
    }
    let _ = vlen;
    let add = |b: &mut [u8], at: usize, le: bool| {
        for j in 0..3 {
            let v = f64_at(b, at + 8 * j, le) + d[j];
            b[at + 8 * j..at + 8 * j + 8].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        }
    };
    offs.iter().for_each(|&o| add(&mut keys, o, le));
    let mut rec = w.block(ib).to_vec();
    add(&mut rec, 0x1c4, rle);
    w.put_block(t, &keys);
    w.put_block(ib, &rec);
    true
}

/// The record blocks of an object's five tracks.
pub fn track_blocks(w: &Writer, block: u32) -> Option<[Option<u32>; 5]> {
    let rec = w.block(block);
    if rec.len() < TRACKS + 20 {
        return None;
    }
    let le = crate::br3write::endian_at(w, block)?;
    let inst = w.instances();
    Some([0, 1, 2, 3, 4].map(|k| {
        let p = u32_at(rec, TRACKS + 4 * k, le);
        let class = ["Obj_ePosition", "Obj_eOrient", "Obj_eScale", "Obj_eShear", "Obj_eOrigin"][k];
        (p != 0).then(|| inst.get(class)?.iter().find(|i| i.ptr == p).map(|i| i.ib)).flatten()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    #[test]
    fn moving_at_a_later_time_keys_only_the_position() {
        let m = Mat3::from_diagonal(Vec3::splat(2.0));
        let mut k = ObjKeys::new(m, Vec3::Y, false);
        assert!(!k.set(20.05, m, Vec3::Y, None));
        assert!(k.set(20.05, m, Vec3::Y * 2.0, None));
        assert_eq!(k.track_times().map(|t| t.len()), [2, 1, 1]);
        assert!((k.at(0.0, None).1 - Vec3::Y).length() < 1e-5);
        assert!((k.at(20.05, None).1 - Vec3::Y * 2.0).length() < 1e-5);
        // Two keys only: the middle is half way.
        assert!((k.at(10.025, None).1 - Vec3::Y * 1.5).length() < 1e-4);
    }

    #[test]
    fn a_turn_is_kept_and_read_back() {
        let m = Mat3::from_diagonal(Vec3::new(1.0, 2.0, 3.0));
        let r = Mat3::from_quat(Quat::from_rotation_y(0.7));
        let mut k = ObjKeys::new(m, Vec3::ZERO, false);
        assert!(k.set(5.0, r * m, Vec3::ZERO, None));
        assert_eq!(k.track_times().map(|t| t.len()), [1, 2, 1]);
        assert!(k.at(5.0, None).0.abs_diff_eq(r * m, 1e-4), "{:?}", k.at(5.0, None).0);
        k.shift(5.0, 7.0);
        assert_eq!(k.times(), vec![0.0, 7.0]);
        k.remove(7.0);
        assert!(!k.animated());
    }

    #[test]
    fn a_record_reads_back_in_both_byte_orders() {
        let mut k = ObjKeys::new(Mat3::IDENTITY, Vec3::X, false);
        k.set(3.0, Mat3::IDENTITY, Vec3::Z, None);
        for le in [true, false] {
            let mut head = [0u8; 192];
            head[if le { 0 } else { 3 }] = 1;
            for w in 0..3 {
                let d = k.tr[w].bytes(w, &head, le);
                let (t, e) = Track::parse(w, &d).unwrap();
                assert_eq!((t, e), (k.tr[w].clone(), le));
            }
        }
        assert_eq!(k.tr[0].bytes(0, &[0u8; 192], true).len(), 192 + 48 + 92);
    }
}
