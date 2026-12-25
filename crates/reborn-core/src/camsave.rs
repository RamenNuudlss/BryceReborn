//! A camera's pose back into its record and its tracks, as the original has them after a save.
//!
//! Real Bryce 3D, duck with one control dragged 6 pixels right and 3 down and saved:
//! - trackball (real/cmtb): yaw 2.35619 -> 2.41619 at record 0x28c, second matrix Rx(pitch) Ry(yaw),
//!   key (0.03, 2.41619, 0) in Cam_eCraOrient;
//! - XZ cross (real/cmxz): second position and the first Obj_ePosition key;
//! - banking (real/cmbk): 0.06 at record 0x2cc and in Cam_eBank, and the first matrix is
//!   Rz(-0.06), the second and Cam_eCraOrient without it.
//! The field of view is at 0x2d4 (radians), pan at 0x2ec and 0x2f4, zoom at 0x2fc and 0x304, each
//! with a track of its own.

use crate::br3;
use crate::br3write::{self as bw, Writer};
use crate::scene::Camera;
use glam::{DMat3, DVec3};

/// The bit of record word 0x10c that is set when the document was saved in the camera's own view.
const LIVE_VIEW: u32 = 0x2000_0000;
/// The trackball modes' bits there, as the camera dialog's OK writes them (0x483e2b): Trackball,
/// Center to Selection, Tripod, Free.
const MODES: [u32; 4] = [0x2000, 0x4000, 0x8000, 0x10000];
/// Set on the camera while the document is seen through it.
const NOT_DRAWN: u32 = 4;
/// Set beside every mode but Free (0x483e87).
const NOT_FREE: u32 = 0x20000;
/// The words of an inserted position key after its three doubles (`objkeys`).
const POSITION_REST: [f32; 6] = [0.0, 0.0, 0.0, -1.0, 0.0, 0.0];

/// What the record holds: place, pitch and yaw, bank, field of view, pan and zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub pos: DVec3,
    /// The trackball's pivot, where it is not the camera's own place.
    pub pivot: Option<DVec3>,
    pub pitch: f64,
    pub yaw: f64,
    pub bank: f64,
    pub fov: f64,
    pub pan: [f64; 2],
    pub zoom: [f64; 2],
}

fn get(d: &[u8], o: usize, le: bool) -> f64 {
    d.get(o..o + 8).map_or(0.0, |b| {
        let b: [u8; 8] = b.try_into().unwrap();
        if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
    })
}

fn put(d: &mut [u8], o: usize, v: f64, le: bool) {
    if let Some(b) = d.get_mut(o..o + 8) {
        b.copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
}

/// Rx(pitch) then Ry(yaw), the record's second matrix.
fn turn(pitch: f64, yaw: f64) -> DMat3 {
    DMat3::from_rotation_y(yaw) * DMat3::from_rotation_x(pitch)
}

fn near_turn(v: f64, to: f64) -> f64 {
    v + ((to - v) / std::f64::consts::TAU).round() * std::f64::consts::TAU
}

impl Pose {
    /// `cam` inside `frame` (what the camera is linked to); of the angles that give its way the
    /// ones next to `was`.
    pub fn of(cam: &Camera, frame: bw::Frame, was: [f64; 3]) -> Option<Pose> {
        let inv = frame.0.inverse();
        // The doubles count only while the camera stands where they say.
        let hi = cam.hi.filter(|h| {
            let fwd = (cam.target - cam.position).normalize_or_zero();
            h.pos.as_vec3().abs_diff_eq(cam.position, 1e-5 * (1.0 + cam.position.length())) && h.fwd.as_vec3().abs_diff_eq(fwd, 1e-5)
        });
        let fwd = hi.map_or((cam.target.as_dvec3() - cam.position.as_dvec3()).normalize_or_zero(), |h| h.fwd);
        let z = (inv * fwd).normalize_or_zero();
        let y = inv * cam.up.map_or(DVec3::Y, |u| u.as_dvec3());
        let x = y.cross(z).normalize_or_zero();
        if z == DVec3::ZERO || x == DVec3::ZERO || !z.is_finite() || !x.is_finite() {
            return None;
        }
        let y = z.cross(x);
        let mut best: Option<(f64, [f64; 3])> = None;
        let (p, w) = (-z.y.clamp(-1.0, 1.0).asin(), z.x.atan2(z.z));
        for (p, w) in [(p, w), (std::f64::consts::PI - p, w + std::f64::consts::PI)] {
            let r = turn(p, w);
            // Up leans by the bank toward the camera's right.
            let b = y.dot(r.x_axis).atan2(y.dot(r.y_axis));
            let a = [near_turn(p, was[0]), near_turn(w, was[1]), near_turn(b, was[2])];
            let far: f64 = (0..3).map(|k| (a[k] - was[k]).abs()).sum();
            if best.is_none_or(|q| far < q.0 - 1e-9) {
                best = Some((far, a));
            }
        }
        let [pitch, yaw, bank] = best?.1;
        let pos = inv * (hi.map_or(cam.position.as_dvec3(), |h| h.pos) - frame.1);
        let two = |v: (f32, f32)| [v.0 as f64, v.1 as f64];
        let pivot = cam.pivot.map(|p| inv * (p.as_dvec3() - frame.1)).filter(|p| p.is_finite() && (*p - pos).length() > 1e-5);
        Some(Pose { pos, pivot, pitch, yaw, bank, fov: (cam.fov_deg as f64).to_radians(), pan: two(cam.pan), zoom: two(cam.zoom) })
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 2e-6 * (1.0 + a.abs().max(b.abs()))
}

/// Write `cam` as the pose record `ib` holds. What it has already to single precision stays.
pub fn write_record(w: &mut Writer, ib: u32, cam: &Camera) -> bool {
    let Some(ptr) = bw::ptr_of(w, ib) else { return false };
    let frame = bw::frame_of(w, ptr);
    let mut d = w.block(ib).to_vec();
    if d.len() < 0x30c {
        return false;
    }
    let le = br3::record_le("C3dBaseCamera", &d);
    let was = [get(&d, 0x284, le), get(&d, 0x28c, le), get(&d, 0x2cc, le)].map(|v| if v.is_finite() && v.abs() < 1e4 { v } else { 0.0 });
    let Some(p) = Pose::of(cam, frame, was) else { return false };
    let mut any = false;
    let mut set = |d: &mut Vec<u8>, o: usize, v: f64| {
        if !close(get(d, o, le), v) {
            put(d, o, v, le);
            any = true;
        }
    };
    let m = turn(p.pitch, p.yaw);
    for (o, v) in [(0x284, p.pitch), (0x28c, p.yaw), (0x2cc, p.bank), (0x2d4, p.fov), (0x2ec, p.pan[0]), (0x2f4, p.pan[1]), (0x2fc, p.zoom[0]), (0x304, p.zoom[1])] {
        set(&mut d, o, v);
    }
    m.to_cols_array().iter().enumerate().for_each(|(k, v)| set(&mut d, 0x17c + 8 * k, *v));
    DMat3::from_rotation_z(-p.bank).to_cols_array().iter().enumerate().for_each(|(k, v)| set(&mut d, 0x11c + 8 * k, *v));
    // The first translation is the camera's offset from its pivot before the turn (real/cmt: the
    // director after a trackball drag holds the scene's centre as the second).
    let t1 = p.pivot.map_or(DVec3::ZERO, |v| m.inverse() * (p.pos - v));
    t1.to_array().iter().enumerate().for_each(|(k, v)| set(&mut d, 0x164 + 8 * k, *v));
    let t2 = p.pos - m * t1;
    t2.to_array().iter().enumerate().for_each(|(k, v)| set(&mut d, 0x1c4 + 8 * k, *v));
    if any {
        w.put_block(ib, &d);
    }
    true
}

/// `v` as the value of the track `b` at `t`: into the key there, or a new one, which a track that
/// has the value there already gets only when `all`.
fn set_key(w: &mut Writer, b: u32, t: f64, v: &[f64], rest: &[f32], all: bool) {
    let d = w.block(b).to_vec();
    let Some((offs, vlen, le)) = br3::track_key_offsets(&d).filter(|o| o.1 >= 8 * v.len()) else { return };
    if !all && br3::track_doubles_at(&d, false, v.len(), t).is_some_and(|now| v.iter().zip(now).all(|(a, b)| close(*a, b))) {
        return;
    }
    let time = |k: usize| if k == 0 { 0.0 } else { get(&d, offs[k] - 44, le) };
    let mut d2 = d.clone();
    if let Some(k) = (0..offs.len()).find(|&k| (time(k) - t).abs() < 1e-6) {
        v.iter().enumerate().for_each(|(j, x)| put(&mut d2, offs[k] + 8 * j, *x, le));
        w.put_block(b, &d2);
        return;
    }
    // A key's head (time, the word 2, 32 zero bytes) stands before its value.
    let k = (0..offs.len()).rposition(|k| time(k) < t).unwrap_or(0);
    let mut key = vec![0u8; 44 + vlen];
    put(&mut key, 0, t, le);
    key[8..12].copy_from_slice(&if le { 2u32.to_le_bytes() } else { 2u32.to_be_bytes() });
    v.iter().enumerate().for_each(|(j, x)| put(&mut key, 44 + 8 * j, *x, le));
    for (j, x) in rest.iter().enumerate() {
        if let Some(s) = key.get_mut(44 + 8 * v.len() + 4 * j..48 + 8 * v.len() + 4 * j) {
            s.copy_from_slice(&if le { x.to_le_bytes() } else { x.to_be_bytes() });
        }
    }
    let at = offs[k] + vlen;
    d2.splice(at..at, key);
    let n = offs.len() as u32 + 1;
    d2[8..12].copy_from_slice(&if le { n.to_le_bytes() } else { n.to_be_bytes() });
    w.put_block(b, &d2);
}

/// Take `cam` into the keys of record `ib`'s tracks at `t`. `turns`: false for a camera that
/// tracks something, which turns it and not its keys.
pub fn write_keys(w: &mut Writer, ib: u32, t: f64, cam: &Camera, turns: bool) -> bool {
    let Some(ptr) = bw::ptr_of(w, ib) else { return false };
    let frame = bw::frame_of(w, ptr);
    let tr = bw::tracks_of(w, ib);
    let d = w.block(ib).to_vec();
    if d.len() < 0x30c {
        return false;
    }
    let le = br3::record_le("C3dBaseCamera", &d);
    let now = |c: &str, n: usize| tr.get(c).and_then(|b| br3::track_doubles_at(w.block(*b), false, n, t));
    let o = now("Cam_eCraOrient", 3).unwrap_or([get(&d, 0x284, le), get(&d, 0x28c, le), 0.0, 0.0]);
    let bank = now("Cam_eBank", 1).map_or(get(&d, 0x2cc, le), |b| b[0]);
    let was = [o[0], o[1], bank].map(|v| if v.is_finite() && v.abs() < 1e4 { v } else { 0.0 });
    let Some(p) = Pose::of(cam, frame, was) else { return false };
    let t1 = DVec3::new(get(&d, 0x164, le), get(&d, 0x16c, le), get(&d, 0x174, le));
    let t2 = p.pos - turn(p.pitch, p.yaw) * t1;
    let one = |c: &'static str, v: f64| (c, vec![v], &[][..]);
    let mut list: Vec<(&str, Vec<f64>, &[f32])> = vec![
        ("Obj_ePosition", t2.to_array().to_vec(), &POSITION_REST[..]),
        ("Obj_eOrigin", t1.to_array().to_vec(), &POSITION_REST[..]),
        one("Cam_eFOV", p.fov),
        one("Cam_ePanX", p.pan[0]),
        one("Cam_ePanY", p.pan[1]),
        one("Cam_eZoomX", p.zoom[0]),
        one("Cam_eZoomY", p.zoom[1]),
    ];
    if turns {
        list.push(("Cam_eCraOrient", vec![p.pitch, p.yaw, o[2]], &[]));
        list.push(one("Cam_eBank", p.bank));
    }
    for (c, v, rest) in list {
        if let Some(b) = tr.get(c) {
            // A camera moved at a later time gets a key there on every track it has, changed or
            // not (real/cmt4, cmt5: at 20.05 s, the end). REBORN_CAMKEYS_CHANGED: the changed ones.
            set_key(w, *b, t, &v, rest, t > 1e-6 && !crate::envflag::flag("REBORN_CAMKEYS_CHANGED"));
        }
    }
    true
}

/// The ticks of the camera dialog's General tab (real/ce1: all four turned round and saved).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Checks {
    /// Invisible: 1 at 0x2a0 and bit 2 of word 0x110.
    pub hidden: bool,
    /// Locked: bit 2 of word 0x10c.
    pub locked: bool,
    /// Show FOV, on in a new camera: off is 1 at 0x29c.
    pub fov: bool,
    /// Show Origin Handle: bit 0x1000 of word 0x10c.
    pub origin: bool,
}

impl Default for Checks {
    fn default() -> Self {
        Checks { hidden: false, locked: false, fov: true, origin: false }
    }
}

fn word(d: &[u8], o: usize, le: bool) -> u32 {
    d.get(o..o + 4).map_or(0, |b| {
        let b: [u8; 4] = b.try_into().unwrap();
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    })
}

/// The ticks in a camera's record.
pub fn checks_of(d: &[u8]) -> Checks {
    let le = br3::record_le("C3dBaseCamera", d);
    let w = |o| word(d, o, le);
    Checks { hidden: w(0x2a0) == 1, locked: w(0x10c) & 2 != 0, fov: w(0x29c) != 1, origin: w(0x10c) & 0x1000 != 0 }
}

/// Whether the camera is saved selected: bit 1 of word 0x10c, as an object's (real/sc1).
pub fn selected(d: &[u8]) -> bool {
    word(d, 0x10c, br3::record_le("C3dBaseCamera", d)) & 1 != 0
}

/// That bit into record `ib`.
pub fn write_selected(w: &mut Writer, ib: u32, on: bool) {
    let mut d = w.block(ib).to_vec();
    if d.len() >= 0x30c && selected(&d) != on {
        let le = br3::record_le("C3dBaseCamera", &d);
        let v = word(&d, 0x10c, le) ^ 1;
        d[0x10c..0x110].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        w.put_block(ib, &d);
    }
}

/// Whether the camera is left out of the drawing (word 0x10c, bit 4); the dialog's OK sets it as
/// its Invisible is (0x483f49; real/ce3: 0x28010044 -> 0x28010060).
pub fn write_drawn(w: &mut Writer, ib: u32, hidden: bool) {
    let mut d = w.block(ib).to_vec();
    if d.len() < 0x30c {
        return;
    }
    let le = br3::record_le("C3dBaseCamera", &d);
    let was = word(&d, 0x10c, le);
    let v = if hidden { was | NOT_DRAWN } else { was & !(NOT_DRAWN | 0x10) };
    if v != was {
        d[0x10c..0x110].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        w.put_block(ib, &d);
    }
}

/// The ticks into record `ib`.
pub fn write_checks(w: &mut Writer, ib: u32, c: Checks) {
    let mut d = w.block(ib).to_vec();
    if d.len() < 0x30c || checks_of(&d) == c {
        return;
    }
    let le = br3::record_le("C3dBaseCamera", &d);
    let bit = |v: u32, b: u32, on: bool| if on { v | b } else { v & !b };
    let (a, b) = (word(&d, 0x10c, le), word(&d, 0x110, le));
    for (o, v) in [(0x10c, bit(bit(a, 2, c.locked), 0x1000, c.origin)), (0x110, bit(b, 2, c.hidden)), (0x29c, !c.fov as u32), (0x2a0, c.hidden as u32)] {
        d[o..o + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    }
    w.put_block(ib, &d);
}

/// Whether the document is saved in this camera's view, and its trackball's mode, in word 0x10c.
/// The camera itself (`own`) is not drawn while it is the view (bit 4), and is in the director's
/// (real/cmdv: 0x28010044 -> 0x08010060; the director 0x08022024 -> 0x28022024).
pub fn write_view(w: &mut Writer, ib: u32, own: bool, shown: Option<bool>, mode: Option<usize>) {
    let mut d = w.block(ib).to_vec();
    if d.len() < 0x30c {
        return;
    }
    let le = br3::record_le("C3dBaseCamera", &d);
    let b: [u8; 4] = d[0x10c..0x110].try_into().unwrap();
    let was = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
    let mut v = was;
    if let Some(on) = shown {
        let bits = LIVE_VIEW | if own { NOT_DRAWN } else { 0 };
        v = if on { v | bits } else { v & !bits };
    }
    if let Some(m) = mode.and_then(|m| MODES.get(m)) {
        v = (v & !(MODES.iter().fold(NOT_FREE, |a, b| a | b))) | m | if *m == MODES[3] { 0 } else { NOT_FREE };
    }
    if v != was {
        d[0x10c..0x110].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        w.put_block(ib, &d);
    }
}

/// The camera renders all round, in word 0x110; every other camera has `FLAT` there instead
/// (0x4184d7..0x418524, on the camera and the director: real/rnk4).
pub const PANORAMA: u32 = 0x10000;
const FLAT: u32 = 0x4000;

pub fn write_panorama(w: &mut Writer, ib: u32, on: bool) {
    let mut d = w.block(ib).to_vec();
    if d.len() < 0x30c {
        return;
    }
    let le = br3::record_le("C3dBaseCamera", &d);
    let was = word(&d, 0x110, le);
    let v = was & !(PANORAMA | FLAT) | if on { PANORAMA } else { FLAT };
    if v != was {
        d[0x110..0x114].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        w.put_block(ib, &d);
    }
}

/// A side view's camera (top, right, front, ...) as it was left: only its shift and size change, and
/// where it stands (real/sd1: the top view dragged and saved has the shift 1.2, 0.8 and nothing else).
pub fn write_side(w: &mut Writer, ib: u32, cam: &Camera, was: &Camera) {
    let mut d = w.block(ib).to_vec();
    if d.len() < 0x30c {
        return;
    }
    let le = br3::record_le("C3dBaseCamera", &d);
    let n = |v: (f32, f32), o: (f32, f32)| (v != o).then_some([v.0 as f64, v.1 as f64]);
    for (at, v) in [(0x2ec, n(cam.pan, was.pan)), (0x2fc, n(cam.zoom, was.zoom))] {
        for (k, v) in v.into_iter().flatten().enumerate() {
            put(&mut d, at + 8 * k, v, le);
        }
    }
    let by = cam.position - was.position;
    if by != crate::glam::Vec3::ZERO {
        for (k, v) in by.to_array().into_iter().enumerate() {
            let at = 0x1c4 + 8 * k;
            let now = get(&d, at, le);
            put(&mut d, at, now + v as f64, le);
        }
    }
    w.put_block(ib, &d);
}

/// Held memories have this bit in word 0x110 (0x4137cc).
const HELD: u32 = 0x80000;

/// The camera record of memory `name`: the first of that name, or one that a recall in the
/// original has left with a view's name (`views`: the cameras that are views).
pub fn dot_record(w: &Writer, name: &str, views: &[Option<u32>]) -> Option<u32> {
    let cams: Vec<(u32, u32, String)> = w.instances().get("C3dBaseCamera")?.iter().map(|i| {
        let d = w.block(i.ib);
        (i.ptr, i.ib, d.get(8..40).map_or(String::new(), |b| b.iter().take_while(|c| **c != 0).map(|c| *c as char).collect()))
    }).filter(|c| w.block(c.1).len() >= 0x30c).collect();
    cams.iter().find(|c| c.2 == name).or_else(|| cams.iter().find(|c| matches!(c.2.as_str(), "perspective" | "director") && !views.contains(&Some(c.0)))).map(|c| c.1)
}

/// Memory `name` into record `ib`: a copy of the view's record with the camera as it was kept
/// (real/vd1, vd2: no tracks, not the live view), or emptied.
pub fn write_dot(w: &mut Writer, ib: u32, name: &str, held: Option<(u32, &br3::ViewDot)>) {
    let own = w.block(ib).to_vec();
    let mut d = match held {
        Some((from, _)) => w.block(from).to_vec(),
        None => own.clone(),
    };
    if own.len() < 0x30c || d.len() < 0x30c {
        return;
    }
    let le = br3::record_le("C3dBaseCamera", &d);
    d[..8].copy_from_slice(&own[..8]);
    let set = |d: &mut Vec<u8>, o: usize, v: u32| d[o..o + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    let was = word(&d, 0x110, le);
    if let Some((_, dot)) = held {
        for o in (0x1ec..0x200).step_by(4).chain((0x30c..d.len().min(0x328) - 3).step_by(4)) {
            set(&mut d, o, 0);
        }
        let modes = MODES.iter().fold(NOT_FREE, |a, b| a | b);
        let mode = dot.flags & modes & !NOT_FREE;
        let live = word(&d, 0x10c, le);
        set(&mut d, 0x10c, live & !(LIVE_VIEW | modes) | mode | if mode == MODES[3] { 0 } else { NOT_FREE });
        // The director put into the first one has no such bit (real/vd1).
        set(&mut d, 0x110, if name == "dot0" { was & !HELD } else { was | HELD });
    } else {
        set(&mut d, 0x110, was & !HELD);
    }
    w.put_block(ib, &d);
    let words = [word(&d, 0x10c, le), word(&d, 0x110, le)];
    bw::put_name_words(w, ib, name, words);
    if let Some((_, dot)) = held {
        write_record(w, ib, &dot.cam);
        write_checks(w, ib, dot.checks);
    }
}
