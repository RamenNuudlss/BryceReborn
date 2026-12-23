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

/// Per track (position, orientation, scale): the doubles of a value and the words after them
/// (real/kk5's inserted position key: three zeros, -1, two zeros; the orientation's spin count).
const SHAPE: [(usize, &[f32]); 3] = [(3, &[0.0, 0.0, 0.0, -1.0, 0.0, 0.0]), (4, &[0.0]), (3, &[])];
/// Record offset of the five track pointers (position, orientation, scale, shear, origin).
const TRACKS: usize = 0x1ec;
/// Two times this close are the same key.
const SAME: f64 = 1e-6;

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
}

/// The keys of one object, with what turns them into a place: its first matrix and offset.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjKeys {
    base: Mat3,
    t1: Vec3,
    tr: [Track; 3],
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

impl Track {
    fn single(which: usize, v: [f64; 4]) -> Track {
        Track { keys: vec![Key { t: 0.0, v, rest: SHAPE[which].1.iter().map(|f| f.to_bits()).collect() }], tail: Vec::new() }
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
                Key { t: if k == 0 { 0.0 } else { f64_at(d, o - 44, le) }, v, rest: (8 * nd..vlen).step_by(4).map(|j| u32_at(d, o + j, le)).collect() }
            })
            .collect::<Vec<_>>();
        let end = offs.last()? + vlen;
        let sane = keys.windows(2).all(|w| w[1].t.is_finite() && w[1].t >= w[0].t) && keys.iter().all(|k| k.v.iter().all(|x| x.is_finite()));
        sane.then(|| (Track { keys, tail: d[end..].to_vec() }, le))
    }

    /// The record: `head` is the 192 bytes before the first key.
    fn bytes(&self, head: &[u8], le: bool) -> Vec<u8> {
        let mut d = head[..192].to_vec();
        let n = self.keys.len() as u32;
        d[8..12].copy_from_slice(&if le { n.to_le_bytes() } else { n.to_be_bytes() });
        for (k, key) in self.keys.iter().enumerate() {
            if k > 0 {
                put_f64(&mut d, key.t, le);
                put_u32(&mut d, 2, le);
                d.extend([0u8; 32]);
            }
            let nd = if key.rest.len() == 1 { 4 } else { 3 };
            key.v[..nd].iter().for_each(|&v| put_f64(&mut d, v, le));
            key.rest.iter().for_each(|&w| put_u32(&mut d, w, le));
        }
        d.extend(&self.tail);
        d
    }

    /// The value at `t`, worked out from the record by the reader's own code.
    fn at(&self, which: usize, t: f64) -> [f64; 4] {
        let mut head = [0u8; 192];
        head[0] = 1;
        head[4] = 1;
        br3::track_doubles_at(&self.bytes(&head, true), which == 1, SHAPE[which].0, t).unwrap_or(self.keys[0].v)
    }

    fn set(&mut self, which: usize, t: f64, v: [f64; 4]) {
        if let Some(k) = self.keys.iter_mut().find(|k| (k.t - t).abs() < SAME) {
            k.v = v;
            return;
        }
        let at = self.keys.iter().position(|k| k.t > t).unwrap_or(self.keys.len());
        self.keys.insert(at, Key { t, v, rest: SHAPE[which].1.iter().map(|f| f.to_bits()).collect() });
    }
}

/// Rotation and scale of a matrix whose columns are scale_i times rotation column i.
fn split(m: Mat3) -> ([f64; 4], [f64; 4]) {
    let c = [m.x_axis, m.y_axis, m.z_axis];
    let mut s = c.map(|v| v.length().max(1e-12));
    if m.determinant() < 0.0 {
        s[0] = -s[0];
    }
    let q = br3::rows_quat(Mat3::from_cols(c[0] / s[0], c[1] / s[1], c[2] / s[2]));
    (q.map(|v| v as f64), [s[0] as f64, s[1] as f64, s[2] as f64, 0.0])
}

impl ObjKeys {
    /// Keys for an object made here: one of each, holding its place.
    pub fn new(m: Mat3, p: Vec3, plain: bool) -> ObjKeys {
        // A terrain's record has no first matrix in force: its whole shape is in the keys.
        let base = if plain { Mat3::IDENTITY } else { m };
        let (q, s) = split(m * base.inverse());
        ObjKeys { base, t1: Vec3::ZERO, tr: [Track::single(0, [p.x as f64, p.y as f64, p.z as f64, 0.0]), Track::single(1, q), Track::single(2, s)] }
    }

    /// The keys of a file's object. None when its shear or its origin takes part: those are not
    /// keyed here.
    pub fn from_file(w: &Writer, s: &SaveInfo) -> Option<ObjKeys> {
        let d = track_blocks(w, s.block)?;
        let get = |k: usize| Track::parse(k, w.block(d[k]?)).map(|t| t.0);
        for k in 3..5 {
            let Some(b) = d[k] else { continue };
            let (offs, vlen, le) = br3::track_key_offsets(w.block(b))?;
            let v = |o: usize| (0..3).map(|j| f64_at(w.block(b), o + 8 * j, le)).collect::<Vec<f64>>();
            if vlen < 24 || offs.iter().any(|&o| v(o).iter().zip(v(offs[0])).any(|(a, b)| (a - b).abs() > 1e-9 || (k == 3 && a.abs() > 1e-9))) {
                return None;
            }
        }
        let base = s.m1 * s.k;
        (base.determinant().abs() > 1e-9).then_some(())?;
        Some(ObjKeys { base, t1: s.t1, tr: [get(0)?, get(1)?, get(2)?] })
    }

    /// Second matrix and position at `t`, as the record holds them.
    fn local(&self, t: f64) -> (Mat3, Vec3) {
        let (p, q, s) = (self.tr[0].at(0, t), self.tr[1].at(1, t), self.tr[2].at(2, t));
        let r = br3::quat_rows(q.map(|v| v as f32));
        (Mat3::from_cols(r.x_axis * s[0] as f32, r.y_axis * s[1] as f32, r.z_axis * s[2] as f32), Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32))
    }

    /// World matrix and place at `t`, inside `group` if the object is in one.
    pub fn at(&self, t: f64, group: Option<(Mat3, Vec3)>) -> (Mat3, Vec3) {
        let (m2, t2) = self.local(t);
        let (m, p) = (m2 * self.base, m2 * self.t1 + t2);
        group.map_or((m, p), |(g, gt)| (g * m, g * p + gt))
    }

    fn parts(&self, m: Mat3, p: Vec3, group: Option<(Mat3, Vec3)>) -> [[f64; 4]; 3] {
        let (m, p) = group.map_or((m, p), |(g, gt)| (g.inverse() * m, g.inverse() * (p - gt)));
        let m2 = m * self.base.inverse();
        let t2 = p - m2 * self.t1;
        let (q, s) = split(m2);
        [[t2.x as f64, t2.y as f64, t2.z as f64, 0.0], q, s]
    }

    /// Take the object's place at `t` into the keys: a key there in each track whose value
    /// changed. True when one did.
    pub fn set(&mut self, t: f64, m: Mat3, p: Vec3, group: Option<(Mat3, Vec3)>) -> bool {
        let new = self.parts(m, p, group);
        let mut any = false;
        for (k, v) in new.into_iter().enumerate() {
            let was = self.tr[k].at(k, t);
            let size = was.iter().fold(1.0f64, |a, b| a.max(b.abs()));
            let far = |sg: f64| (0..4).any(|j| (sg * v[j] - was[j]).abs() > 5e-5 * size);
            if far(1.0) && !(k == 1 && !far(-1.0)) {
                self.tr[k].set(k, t, v);
                any = true;
            }
        }
        any
    }

    /// A key at `t` in every track, holding the value there now.
    pub fn add(&mut self, t: f64) {
        for k in 0..3 {
            let v = self.tr[k].at(k, t);
            self.tr[k].set(k, t, v);
        }
    }

    /// Take the keys at `t` away; a track keeps its last one.
    pub fn remove(&mut self, t: f64) {
        for tr in &mut self.tr {
            if tr.keys.len() > 1 {
                tr.keys.retain(|k| (k.t - t).abs() >= SAME);
                // The first key is at the start whatever its time.
                tr.keys[0].t = 0.0;
            }
        }
    }

    /// Move the keys at `from` to `to`. The ones at the start stay.
    pub fn shift(&mut self, from: f64, to: f64) {
        for tr in &mut self.tr {
            for k in tr.keys.iter_mut().skip(1).filter(|k| (k.t - from).abs() < SAME) {
                k.t = to;
            }
            tr.keys[1..].sort_by(|a, b| a.t.total_cmp(&b.t));
        }
    }

    /// Key times of each track: position, orientation, scale.
    pub fn track_times(&self) -> [Vec<f64>; 3] {
        [0, 1, 2].map(|k| self.tr[k].keys.iter().map(|k| k.t).collect())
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
            let m1 = if plain {
                // now_m = f x (second matrix): the file's shape against ours.
                let f = now_m.x_axis.length() / (m2 * self.base).x_axis.length().max(1e-12) / k;
                m2 = m2 * f;
                tr[2].keys.iter_mut().for_each(|key| key.v.iter_mut().for_each(|v| *v *= f as f64));
                Mat3::IDENTITY
            } else {
                m2.inverse() * now_m * (1.0 / k)
            };
            let mut put = |o: usize, v: f32| {
                let b = v as f64;
                rec[o..o + 8].copy_from_slice(&if le { b.to_le_bytes() } else { b.to_be_bytes() });
            };
            for (o, m) in [(0x11c, m1), (0x17c, m2)] {
                m.to_cols_array().iter().enumerate().for_each(|(j, v)| put(o + 8 * j, *v));
            }
            (0..3).for_each(|j| put(0x164 + 8 * j, 0.0));
            (0..3).for_each(|j| put(0x1c4 + 8 * j, t2[j]));
            w.put_block(block, &rec);
        }
        let mut ok = true;
        for k in 0..3 {
            let done = ids[k].and_then(|b| {
                let old = w.block(b).to_vec();
                let le = br3::track_key_offsets(&old)?.2;
                w.put_block(b, &tr[k].bytes(old.get(..192)?, le));
                Some(())
            });
            ok &= done.is_some();
        }
        ok
    }
}

/// The record blocks of an object's five tracks.
fn track_blocks(w: &Writer, block: u32) -> Option<[Option<u32>; 5]> {
    let rec = w.block(block);
    if rec.len() < TRACKS + 20 {
        return None;
    }
    let le = br3::record_endian(rec)?;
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
                let d = k.tr[w].bytes(&head, le);
                let (t, e) = Track::parse(w, &d).unwrap();
                assert_eq!((t, e), (k.tr[w].clone(), le));
            }
        }
        assert_eq!(k.tr[0].bytes(&[0u8; 192], true).len(), 192 + 48 + 92);
    }
}
