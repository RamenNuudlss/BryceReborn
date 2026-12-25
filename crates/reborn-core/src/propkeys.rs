//! Keys by property, for anything that has tracks: what the time palette's + and - buttons and the
//! menus they open when held do (0x44fd40, 0x452280; 0x454040, 0x454cf0).
//!
//! Everything numbers its properties alike: 0 to 6 are an object's own (the plain buttons touch
//! these alone on a selection), 7 and on its kind's. A key is made of the value the thing has at
//! that time, in a track made for it when there is none (real/uk1..ukg).

use crate::br3;
use crate::br3write::{add_part, endian_at, Writer};
use crate::skyrec::{SKY, SUN};
use crate::terrsave;
use crate::tracks::Track;

/// Where a property's value stands in its record while it has no track.
#[derive(Clone, Copy, Debug, PartialEq)]
enum From {
    /// So many doubles there.
    D(usize, usize),
    /// So many floats.
    F(usize, usize),
    /// One of an object's own tracks (position, turn, size, shear, origin).
    Pose(usize),
    /// One of a terrain's (`terrsave`).
    Ground(usize),
    /// Has no value of its own.
    None,
}

#[derive(Clone, Debug)]
pub struct Prop {
    pub number: usize,
    pub name: &'static str,
    /// Where the record points at the track.
    at: usize,
    class: &'static str,
    from: From,
}

/// A key this near the time is the one at it when it is looked for or taken away (0x6276f8).
const NEAR: f64 = 1e-4;
/// One is replaced only at the very time (0x51ce60).
const SAME: f64 = 1e-10;

const SKY_NAMES: [&str; 43] = [
    "Sky Level", "Cumulus Clr", "Stratus Clr", "CloudX", "CloudZ", "Cover", "Amplitude", "Frequency", "Base Color", "Horiz Color", "Dome Color", "Def Color", "Shad Intense", "Ambi Color", "Ambi Intense",
    "Haze Color", "Haze Amount", "Fog Color", "Fog Density", "Fog Amount", "Moon Angle", "Earthshine", "Moon Tilt", "Moon Hardns", "Illusion Min", "Illusion Max", "LnkClr Blend", "LnkVal Blend",
    "Ring Intense", "Ring 1 Width", "Ring 2 Width", "Rainbow Dist", "Rainbow Vis", "Rain 1 Width", "Rain 2 Width", "Rain G Fade", "Rain G Posi", "Rain C Fade", "Rain C Posi", "Visible Air", "Wind Dir",
    "Wind Speed", "Wind Turbu",
];

/// Sky properties that get no track: real/uk3's save has 35 of the 43, and its menu lists those
/// (uk6).
const SKY_NONE: [&str; 8] = ["Sky_eCloudX", "Sky_eCloudZ", "Sky_eBaseIllScl", "Sky_eRBowDist", "Sky_eRBowGndFad", "Sky_eRBowGndPos", "Sky_eRBowCldFad", "Sky_eRBowCldPos"];

/// The properties of a record of `class`, in their menu's order (Data/tldescriptions.dat).
fn props(class: &str) -> Vec<Prop> {
    let p = |number, name, at, class, from| Prop { number, name, at, class, from };
    if class == "C3dBaseSky" {
        return SKY
            .iter()
            .enumerate()
            .filter(|(_, s)| !SKY_NONE.contains(&s.0))
            .map(|(k, &(c, o))| p(k, SKY_NAMES[k], 508 + 4 * k, c, if c.ends_with('C') { From::F(o, 3) } else { From::D(o, 1) }))
            .collect();
    }
    let light = [p(7, "Color", 688, "Light_C", From::F(644, 3)), p(8, "Intensity", 692, "Light_Int", From::D(656, 1))];
    if class == "C3dSunLight" {
        let own = SUN.iter().zip(["DiscColor", "HaloColor", "Sun Direction"]).map(|(&(n, c, o), name)| p(n, name, 840 + 4 * n, c, if n == 0xd { From::D(o[0], 3) } else { From::F(o[0], 3) }));
        return light.into_iter().chain(own).collect();
    }
    let mut v = Vec::new();
    // Only what stands on a path has this one's track.
    v.push(p(1, "Path Position", 488, "Obj_ePathT", From::None));
    // A camera's turn, size and shear are not its own (real/uk1: Position, Origin, then Rotation).
    let own = [(2, "Position", "Obj_ePosition"), (3, "Rotation", "Obj_eOrient"), (4, "Scale", "Obj_eScale"), (5, "Shear", "Obj_eShear"), (6, "Origin", "Obj_eOrigin")];
    for (k, (n, name, c)) in own.into_iter().enumerate() {
        if !(class == "C3dBaseCamera" && (3..6).contains(&n)) {
            v.push(p(n, name, 484 + 4 * n, c, From::Pose(k)));
        }
    }
    match class {
        "C3dBaseCamera" => {
            v.push(p(7, "Rotation", 780, "Cam_eCraOrient", From::D(0x284, 3)));
            v.extend([("Banking", "Cam_eBank", 0x2cc), ("Focal Length", "Cam_eFOV", 0x2d4), ("Pan X", "Cam_ePanX", 0x2ec), ("Pan Y", "Cam_ePanY", 0x2f4), ("Zoom X", "Cam_eZoomX", 0x2fc), ("Zoom Y", "Cam_eZoomY", 0x304)].into_iter().enumerate().map(|(k, (n, c, o))| p(8 + k, n, 784 + 4 * k, c, From::D(o, 1))));
        }
        "C3dHeightField" => v.extend(["Grad Shift", "Geometry", "Gradient", "Low Clip", "High Clip"].into_iter().enumerate().map(|(k, n)| p(7 + k, n, 752 + 4 * k, terrsave::class(k), From::Ground(k)))),
        "C3dTorusType" => {
            v.push(p(7, "Minor Radius", 660, "Tor_eMinorRad", From::D(0x284, 1)));
            v.push(p(8, "Major Radius", 664, "Tor_eMajorRad", From::D(0x28c, 1)));
        }
        c if c.ends_with("Light") => {
            v.extend(light);
            match c {
                "C3dConeLight" => v.push(p(11, "Falloff", 844, "ConL_eFallOff", From::D(836, 1))),
                "C3dCubeLight" => v.extend([p(11, "Falloff X", 844, "CubeL_eFalloffX", From::F(836, 1)), p(12, "Falloff Y", 848, "CubeL_eFalloffY", From::F(840, 1))]),
                "C3dPyramidLight" => v.extend([p(11, "Falloff X", 844, "PyrL_eFallOffX", From::F(836, 1)), p(12, "Falloff Y", 848, "PyrL_eFallOffY", From::F(840, 1))]),
                _ => {}
            }
        }
        _ => {}
    }
    v
}

fn u32_at(d: &[u8], o: usize, le: bool) -> u32 {
    d.get(o..o + 4).map_or(0, |b| {
        let b: [u8; 4] = b.try_into().unwrap();
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    })
}

fn swapped(v: &[u8], n: usize) -> Vec<u8> {
    v.chunks(n).flat_map(|c| c.iter().rev().copied()).collect()
}

/// The class of the record at block `ib`.
pub fn class_of(w: &Writer, ib: u32) -> Option<String> {
    w.instances_owned().into_iter().find_map(|(c, v)| v.iter().any(|i| i.ib == ib).then_some(c))
}

/// The byte order of the record at block `ib`.
fn order(w: &Writer, ib: u32, class: &str) -> Option<bool> {
    match class {
        "C3dBaseSky" | "C3dSunLight" => Some(w.block(ib).get(264).is_some_and(|b| *b != 0)),
        "C3dBaseCamera" => Some(br3::record_le(class, w.block(ib))),
        _ => endian_at(w, ib),
    }
}

fn track_of(w: &Writer, ib: u32, le: bool, p: &Prop) -> Option<(u32, Track)> {
    let ptr = u32_at(w.block(ib), p.at, le);
    let i = w.instances().get(p.class)?.iter().find(|i| ptr != 0 && i.ptr == ptr).copied()?;
    Some((i.ib, Track::parse(w.block(i.ib))?))
}

/// The key a removal at `t` finds: the last one not after it, else the first (0x51ce60), if it is
/// near enough: duck's skull at the end of its time, 0.0000003 s before its last key, has none
/// (real/uk9 s5).
fn here(tr: &Track, t: f64) -> Option<usize> {
    let k = tr.keys.iter().rposition(|k| k.0 <= t + SAME).unwrap_or(0);
    (tr.keys.get(k)?.0 - t).abs().lt(&NEAR).then_some(k)
}

/// The properties of the record at block `ib` its menu lists: all, or those with a key at `keyed`
/// (0x4544d0, 0x4551a0). What stands on a path has that place for its position (0x5c98f0's names).
pub fn listed(w: &Writer, ib: u32, keyed: Option<f64>) -> Vec<Prop> {
    let Some(class) = class_of(w, ib) else { return Vec::new() };
    let Some(le) = order(w, ib, &class) else { return Vec::new() };
    let all = props(&class);
    let rides = all.iter().any(|p| p.number == 1 && track_of(w, ib, le, p).is_some());
    all.into_iter().filter(|p| p.number != if rides { 2 } else { 1 }).filter(|p| keyed.is_none_or(|t| track_of(w, ib, le, p).is_some_and(|t1| here(&t1.1, t).is_some()))).collect()
}

/// What the property is without a track, as the bytes of a key.
fn still(w: &Writer, ib: u32, le: bool, p: &Prop) -> Option<Vec<u8>> {
    let d = w.block(ib);
    let f = |o: usize| {
        let b: [u8; 8] = d.get(o..o + 8)?.try_into().ok()?;
        Some(if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) })
    };
    let put = |v: &[f64]| v.iter().flat_map(|v| if le { v.to_le_bytes() } else { v.to_be_bytes() }).collect::<Vec<u8>>();
    Some(match p.from {
        From::D(o, n) => d.get(o..o + 8 * n)?.to_vec(),
        From::F(o, n) => d.get(o..o + 4 * n)?.to_vec(),
        From::Pose(k) => {
            let m: Vec<f64> = (0..9).map(|j| f(0x17c + 8 * j)).collect::<Option<_>>()?;
            let m = glam::DMat3::from_cols_slice(&m);
            let (q, s) = crate::objkeys::split(m.as_mat3());
            match k {
                0 | 4 => {
                    let at = if k == 0 { 0x1c4 } else { 0x164 };
                    put(&[f(at)?, f(at + 8)?, f(at + 16)?])
                }
                1 => put(&q),
                2 => put(&s[..3]),
                _ => {
                    let r = br3::quat_rows(q.map(|v| v as f32)).as_dmat3();
                    let h = [m.y_axis.dot(r.x_axis) / s[1], m.z_axis.dot(r.x_axis) / s[2], m.z_axis.dot(r.y_axis) / s[2]];
                    put(&h.map(|v| if v.abs() < 1e-6 { 0.0 } else { v }))
                }
            }
        }
        From::Ground(_) | From::None => return None,
    })
}

/// The words after a key's own numbers (`objkeys`): six floats by a place, one by a turn.
fn rest(class: &str, le: bool) -> Vec<u8> {
    let v: &[f32] = match class {
        "Obj_ePosition" | "Obj_eOrigin" => &[0.0, 0.0, 0.0, -1.0, 0.0, 0.0],
        "Obj_eOrient" => &[0.0],
        _ => &[],
    };
    v.iter().flat_map(|v| if le { v.to_le_bytes() } else { v.to_be_bytes() }).collect()
}

/// A key at `t` for each property `which` says (0x51ec20, 0x51eca0). True when something was made.
pub fn add(w: &mut Writer, ptr: u32, t: f64, which: impl Fn(&Prop) -> bool, ground: Option<&crate::scene::TerrainShape>) -> bool {
    let at = |w: &Writer| w.instances_owned().into_iter().find_map(|(c, v)| v.iter().find(|i| i.ptr == ptr && (c.starts_with("C3d") && !c.contains("List"))).map(|i| (c, i.ib)));
    let Some((class, _)) = at(w) else { return false };
    let mut any = false;
    for p in props(&class).into_iter().filter(|p| which(p)) {
        // Making a track can number the blocks anew.
        let Some((_, ib)) = at(w) else { return any };
        let Some(le) = order(w, ib, &class) else { return any };
        if let From::Ground(k) = p.from {
            if let Some(g) = ground {
                let mut keys = terrsave::Keys::read(w, ib);
                let now = keys.at(t, &terrsave::Now::of(g));
                keys.set_one(k, t, &now);
                any |= terrsave::write_keys(w, ib, &keys).is_some();
            }
            continue;
        }
        if let Some((tb, mut tr)) = track_of(w, ib, le, &p) {
            let Some((v, vle)) = br3::track_now(p.class, w.block(tb), t) else { continue };
            let word = if matches!(p.from, From::F(..)) { 4 } else { 8 };
            let mut v = if vle == tr.le() { v } else { swapped(&v, word) };
            v.extend(rest(p.class, tr.le()));
            v.resize(tr.keys[0].2.len(), 0);
            let at = crate::tracks::played(tr.mode, &tr.curve, t, tr.keys[0].0, tr.keys[tr.keys.len() - 1].0);
            match tr.keys.iter().position(|k| (k.0 - at).abs() < SAME) {
                Some(k) => tr.keys[k].2 = v,
                None => {
                    let n = tr.keys.partition_point(|k| k.0 <= at);
                    tr.keys.insert(n, (at, 2, v));
                }
            }
            w.put_block(tb, &tr.bytes());
            any = true;
            continue;
        }
        let Some(mut v) = still(w, ib, le, &p) else { continue };
        v.extend(rest(p.class, le));
        let Some(q) = add_part(w, p.class, "", Track::single(t, v, le).bytes(), ib) else { continue };
        let Some((_, ib)) = at(w) else { return any };
        point(w, ib, le, p.at, q);
        any = true;
    }
    any
}

/// Property `number` of the thing `ptr`, a double, is `v` at `t`: a key there, made if there is
/// none, has it. True when it could be.
pub fn put(w: &mut Writer, ptr: u32, number: usize, t: f64, v: f64) -> bool {
    if !add(w, ptr, t, |p| p.number == number, None) {
        return false;
    }
    let at = w.instances_owned().into_iter().find_map(|(c, l)| l.iter().find(|i| i.ptr == ptr && c.starts_with("C3d") && !c.contains("List")).map(|i| (c.to_string(), i.ib)));
    let Some((class, ib)) = at else { return false };
    let Some(le) = order(w, ib, &class) else { return false };
    let Some(p) = props(&class).into_iter().find(|p| p.number == number) else { return false };
    let Some((tb, mut tr)) = track_of(w, ib, le, &p) else { return false };
    let Some(k) = here(&tr, t) else { return false };
    let v = if tr.le() { v.to_le_bytes() } else { v.to_be_bytes() };
    let Some(d) = tr.keys[k].2.get_mut(..8) else { return false };
    d.copy_from_slice(&v);
    w.put_block(tb, &tr.bytes());
    true
}

fn point(w: &mut Writer, ib: u32, le: bool, at: usize, ptr: u32) {
    let mut d = w.block(ib).to_vec();
    if let Some(s) = d.get_mut(at..at + 4) {
        s.copy_from_slice(&if le { ptr.to_le_bytes() } else { ptr.to_be_bytes() });
        w.put_block(ib, &d);
    }
}

/// The keys at `t` of the properties `which` says go, or with `whole` those tracks; a track left
/// without a key goes with it (0x51fb10, 0x51fbe0; 0x51fa70, 0x51fab0).
pub fn remove(w: &mut Writer, ib: u32, t: f64, which: impl Fn(&Prop) -> bool, whole: bool) -> bool {
    let Some(class) = class_of(w, ib) else { return false };
    let Some(le) = order(w, ib, &class) else { return false };
    let mut any = false;
    for p in props(&class).into_iter().filter(|p| which(p)) {
        let Some((tb, mut tr)) = track_of(w, ib, le, &p) else { continue };
        if whole {
            tr.keys.clear();
        } else {
            let Some(k) = here(&tr, t) else { continue };
            tr.keys.remove(k);
        }
        any = true;
        if tr.keys.is_empty() {
            point(w, ib, le, p.at, 0);
        } else {
            w.put_block(tb, &tr.bytes());
        }
    }
    any
}
