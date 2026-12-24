//! Animation tracks as records of their own, whatever they are keys of: their times, their play
//! mode and their velocity curve, for the Advanced Motion Lab.
//!
//! A track record is 192 bytes, then its keys' values with 44 bytes before each further one (the
//! key's time at their start, the word 2, zeros), then its curve when it has one: words 0 = 1,
//! 8 = how many keys, 16 = the curve's length in bytes (0 without one), 20 = the play mode, the
//! first key's time at 148. In all 87 scenes the length of a value is what is left, over the keys.
//! The curve is a time map: 44 bytes with the count of its points at 8, then 28 for each (x, y,
//! the word 2 for a point the curve is rounded at). Curve presets ("Accel Engine.tme") are the same.
use crate::br3::{Composite, PLAY_MODE};
use crate::br3write::Writer;
use std::collections::HashMap;

/// A point of a velocity curve; `f & 2`: rounded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
    pub f: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    head: Vec<u8>,
    /// Time, the word before the value (2; other words in some material tracks, kept), value.
    pub keys: Vec<(f64, u32, Vec<u8>)>,
    /// None: the straight line, which is not stored.
    pub curve: Option<Vec<Pt>>,
    pub mode: u32,
    le: bool,
}

fn u32_at(d: &[u8], o: usize, le: bool) -> u32 {
    d.get(o..o + 4).map_or(0, |b| {
        let b: [u8; 4] = b.try_into().unwrap();
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    })
}

fn f64_at(d: &[u8], o: usize, le: bool) -> f64 {
    let b: [u8; 8] = d[o..o + 8].try_into().unwrap();
    if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
}

fn w32(v: u32, le: bool) -> [u8; 4] {
    if le { v.to_le_bytes() } else { v.to_be_bytes() }
}

/// How a track record is cut up: its keys, the length of a value, that of its curve, its byte order.
pub fn layout(d: &[u8]) -> Option<(usize, usize, usize, bool)> {
    if d.len() < 196 {
        return None;
    }
    let le = u32_at(d, 0, true) == 1;
    if !le && u32_at(d, 0, false) != 1 {
        return None;
    }
    let (n, map) = (u32_at(d, 8, le) as usize, u32_at(d, 16, le) as usize);
    if !(1..100_000).contains(&n) {
        return None;
    }
    let body = d.len().checked_sub(192 + map + 44 * (n - 1))?;
    (body > 0 && body % n == 0).then_some((n, body / n, map, le))
}

/// The points of a time map.
fn points(m: &[u8], le: bool) -> Option<Vec<Pt>> {
    let n = u32_at(m, 8, le) as usize;
    if !(2..=1024).contains(&n) || m.len() < 44 + 28 * n {
        return None;
    }
    let f = |o: usize| f32::from_bits(u32_at(m, o, le)) as f64;
    Some((0..n).map(|k| 44 + 28 * k).map(|o| Pt { x: f(o), y: f(o + 4), f: u32_at(m, o + 8, le) }).collect())
}

/// A terrain's heights (HF_eHFMem): each key as long as its own grid says, whose sides can differ
/// from key to key (value: bytes of the grid, 0, 0, its side, the grid).
fn grids(d: &[u8]) -> Option<Track> {
    let le = u32_at(d, 0, true) == 1;
    if d.len() < 208 || !le && u32_at(d, 0, false) != 1 {
        return None;
    }
    let (n, map) = (u32_at(d, 8, le) as usize, u32_at(d, 16, le) as usize);
    let end = d.len().checked_sub(map)?;
    let (mut keys, mut o) = (Vec::new(), 192);
    for _ in 0..n {
        let (len, side) = (u32_at(d, o, le) as usize, u32_at(d, o + 12, le) as usize);
        if !(2..=4096).contains(&side) || len != 2 * side * side || o + 16 + len > end {
            return None;
        }
        keys.push((f64_at(d, o - 44, le), u32_at(d, o - 36, le), d[o..o + 16 + len].to_vec()));
        o += 16 + len + 44;
    }
    if o - 44 != end || !keys.iter().all(|k| k.0.is_finite() && k.0 >= 0.0) || !keys.windows(2).all(|w| w[1].0 >= w[0].0) {
        return None;
    }
    Some(Track { head: d[..192].to_vec(), keys, curve: (map > 0).then(|| points(&d[end..], le)).flatten(), mode: u32_at(d, PLAY_MODE, le), le })
}

impl Track {
    pub fn parse(d: &[u8]) -> Option<Track> {
        if let Some(t) = grids(d) {
            return Some(t);
        }
        let (n, v, map, le) = layout(d)?;
        let keys: Vec<(f64, u32, Vec<u8>)> = (0..n)
            .map(|k| {
                let o = 192 + k * (v + 44);
                (f64_at(d, o - 44, le), u32_at(d, o - 36, le), d[o..o + v].to_vec())
            })
            .collect();
        let sane = keys.iter().all(|k| k.0.is_finite() && k.0 >= 0.0) && keys.windows(2).all(|w| w[1].0 >= w[0].0);
        let curve = (map > 0).then(|| points(&d[d.len() - map..], le)).flatten();
        sane.then(|| Track { head: d[..192].to_vec(), keys, curve, mode: u32_at(d, PLAY_MODE, le), le })
    }

    /// A track with one key: the head is the words 1, 1, the count and, by the key, 2 (real/mt1).
    pub fn single(t: f64, v: Vec<u8>, le: bool) -> Track {
        let mut head = vec![0u8; 192];
        head[0..4].copy_from_slice(&w32(1, le));
        head[4..8].copy_from_slice(&w32(1, le));
        Track { head, keys: vec![(t, 2, v)], curve: None, mode: 0, le }
    }

    pub fn le(&self) -> bool {
        self.le
    }

    pub fn bytes(&self) -> Vec<u8> {
        let le = self.le;
        let mut d = self.head.clone();
        let time = |t: f64| if le { t.to_le_bytes() } else { t.to_be_bytes() };
        d[8..12].copy_from_slice(&w32(self.keys.len() as u32, le));
        d[PLAY_MODE..PLAY_MODE + 4].copy_from_slice(&w32(self.mode, le));
        d[148..156].copy_from_slice(&time(self.keys[0].0));
        d[156..160].copy_from_slice(&w32(self.keys[0].1, le));
        for (k, (t, m, v)) in self.keys.iter().enumerate() {
            if k > 0 {
                d.extend(time(*t));
                d.extend(w32(*m, le));
                d.extend([0u8; 32]);
            }
            d.extend(v);
        }
        let at = d.len();
        if let Some(c) = &self.curve {
            // Statue's camera Cam_eFOV: the words 1, 0, 9, then zeros up to the points.
            d.extend(w32(1, le));
            d.extend([0u8; 4]);
            d.extend(w32(c.len() as u32, le));
            d.extend([0u8; 32]);
            for p in c {
                d.extend(w32((p.x as f32).to_bits(), le));
                d.extend(w32((p.y as f32).to_bits(), le));
                d.extend(w32(p.f, le));
                d.extend([0u8; 16]);
            }
        }
        let map = (d.len() - at) as u32;
        d[16..20].copy_from_slice(&w32(map, le));
        d
    }

    pub fn times(&self) -> Vec<f64> {
        self.keys.iter().map(|k| k.0).collect()
    }

    /// Put the keys in order again.
    pub fn sort(&mut self) {
        self.keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
}

/// A property's row: its track's name in the lab (Data/tldescriptions.dat), its record block and
/// the times of its keys.
#[derive(Clone, Debug)]
pub struct Prop {
    pub name: &'static str,
    pub block: u32,
    pub times: Vec<f64>,
    pub mode: u32,
}

/// A record with tracks: an object, a light, the camera, a material, a texture, the sky or the sun.
#[derive(Clone, Debug)]
pub struct Item {
    pub block: u32,
    pub ptr: u32,
    pub class: String,
    pub name: String,
    pub props: Vec<Prop>,
    /// Records listed under this one: an object's material.
    pub parts: Vec<u32>,
    /// Its place in the list of what it hangs on.
    pub place: Option<usize>,
}

/// Where a record holds its tracks' pointers, with their names in the lab. The places are those
/// found in the 87 scenes (examples/trackptrs), the names the lists of Data/tldescriptions.dat in
/// the same order.
fn slots(class: &str) -> Vec<(usize, &'static str)> {
    let row = |at: usize, names: &[&'static str]| -> Vec<(usize, &'static str)> { names.iter().enumerate().filter(|(_, n)| !n.is_empty()).map(|(k, n)| (at + 4 * k, *n)).collect() };
    let own = || row(488, &["Path Position", "Position", "Rotation", "Scale", "Shear", "Origin"]);
    match class {
        "C3dBaseSky" => row(508, &[
            "Sky Level", "Cumulus Clr", "Stratus Clr", "CloudX", "CloudZ", "Cover", "Amplitude", "Frequency", "Base Color", "Horiz Color", "Dome Color", "Def Color", "Shad Intense", "Ambi Color", "Ambi Intense",
            "Haze Color", "Haze Amount", "Fog Color", "Fog Density", "Fog Amount", "Moon Angle", "Earthshine", "Moon Tilt", "Moon Hardns", "Illusion Min", "Illusion Max", "LnkClr Blend", "LnkVal Blend",
            "Ring Intense", "Ring 1 Width", "Ring 2 Width", "Rainbow Dist", "Rainbow Vis", "Rain 1 Width", "Rain 2 Width", "Rain G Fade", "Rain G Posi", "Rain C Fade", "Rain C Posi", "Visible Air", "Wind Dir",
            "Wind Speed", "Wind Turbu",
        ]),
        "C3dSunLight" => row(884, &["DiscColor", "HaloColor", "Sun Direction"]),
        "C3dBaseMaterial" => row(900, &[
            "Diff Color", "Ambi Color", "Spec Color", "Spec Halo", "Trans Color", "Diffusion", "Ambience", "Specularity", "Transparency", "Reflectivity", "Bumpiness", "Metallicity", "Vol Density", "Flags", "Vol Color",
            "Refraction", "Vol Softness", "Vol FuzFact", "Vol Quality",
        ]),
        "C3dTexture" => row(356, &["Mapping", "Scaling", "Offset", "Rotation"]),
        "C3dBaseCamera" => [own(), row(780, &["Rotation", "Banking", "Focal Length", "Pan X", "Pan Y", "Zoom X", "Zoom Y"])].concat(),
        "C3dHeightField" => [own(), row(752, &["Grad Shift", "Geometry", "Gradient", "Low Clip", "High Clip"])].concat(),
        "C3dTorusType" => [own(), row(660, &["Minor Radius", "Major Radius"])].concat(),
        "C3dConeLight" => [own(), row(844, &["Falloff"])].concat(),
        // A group's list goes by the group's own pointer: not a thing with tracks.
        c if c.contains("ObjList") || c == "C3dCImage" => Vec::new(),
        c if c.starts_with("C3d") => own(),
        _ => Vec::new(),
    }
}

/// Every record of the file that can have tracks, in the file's order, with those it has.
pub fn items(bytes: &[u8]) -> Vec<Item> {
    let Ok(all) = Composite::parse(bytes.to_vec()).map(|c| c.objects()) else { return Vec::new() };
    let tracks: HashMap<u32, usize> = all.iter().enumerate().filter(|(_, o)| o.class.contains("_e")).map(|(k, o)| (o.ptr, k)).collect();
    // Each list: its length at 8, then 16 bytes a member with its pointer at 8.
    let place: HashMap<u32, usize> = all
        .iter()
        .filter(|o| o.class == "C3dObjList" && o.data.len() >= 16)
        .flat_map(|o| {
            // Its byte order is the one whose length fits.
            let at = |le: bool| (u32_at(&o.data, 8, le) as usize, le);
            let (n, le) = at(true).min(at(false));
            let n = n.min((o.data.len() - 12) / 16);
            (0..n).map(move |k| (u32_at(&o.data, 20 + 16 * k, le), k))
        })
        .collect();
    let mats: std::collections::HashSet<u32> = all.iter().filter(|o| o.class == "C3dBaseMaterial").map(|o| o.ptr).collect();
    all.iter()
        .filter(|o| !o.class.contains("_e"))
        .filter_map(|o| {
            let s = slots(&o.class);
            if s.is_empty() {
                return None;
            }
            // The record says its byte order itself where it can; a pointer that is a track's says it too.
            let props = |le: bool| -> Vec<Prop> {
                s.iter()
                    .filter_map(|&(at, name)| {
                        let t = &all[*tracks.get(&u32_at(&o.data, at, le)).filter(|_| u32_at(&o.data, at, le) != 0)?];
                        let tr = Track::parse(&t.data)?;
                        Some(Prop { name, block: t.id, times: tr.times(), mode: tr.mode })
                    })
                    .collect()
            };
            let (a, b) = (props(false), props(true));
            let own = o.class != "C3dBaseMaterial" && o.class != "C3dTexture" && o.class != "C3dBaseSky" && o.data.len() >= 0x11c;
            let parts = [false, true].iter().filter(|_| own).map(|&le| u32_at(&o.data, 0x118, le)).filter(|p| mats.contains(p)).take(1).collect();
            Some(Item { block: o.id, ptr: o.ptr, class: o.class.clone(), name: o.name.clone(), place: place.get(&o.ptr).copied(), props: if b.len() > a.len() { b } else { a }, parts })
        })
        .collect()
}

/// The file with these tracks' records in place of theirs; a track of none is taken from its owner.
pub fn put(bytes: &[u8], change: &[(u32, Track)]) -> Option<Vec<u8>> {
    let mut w = Writer::new(bytes.to_vec())?;
    for (block, t) in change {
        w.put_block(*block, &t.bytes());
    }
    Some(w.serialize())
}

/// Track record `block` of the file.
pub fn get(bytes: &[u8], block: u32) -> Option<Track> {
    Composite::parse(bytes.to_vec()).ok()?.objects().iter().find(|o| o.id == block).and_then(|o| Track::parse(&o.data))
}

/// The curves in a preset file (Presets/Accel Engine.tme): every block that is a time map, in order.
pub fn presets(bytes: Vec<u8>) -> Vec<Vec<Pt>> {
    let Some(w) = Writer::new(bytes) else { return Vec::new() };
    let mut ids = w.ids();
    ids.sort_unstable();
    ids.iter()
        .filter_map(|&i| {
            let d = w.block(i);
            [true, false].iter().find_map(|&le| points(d, le).filter(|p| d.len() == 44 + 28 * p.len()))
        })
        .collect()
}

/// Segment `k` of the curve as a Bézier curve: its ends and its handles (0x51c660).
pub fn segment(c: &[Pt], k: usize) -> [(f64, f64); 4] {
    let v: Vec<(f64, f64, u32)> = c.iter().map(|p| (p.x, p.y, p.f)).collect();
    crate::br3::map_segment(&v, k).map(|p| (p.x, p.y))
}

/// The curve's y for `x` (0x51bf70).
pub fn eval(c: &Option<Vec<Pt>>, x: f64) -> f64 {
    match c {
        None => x.clamp(0.0, 1.0),
        Some(c) => crate::br3::time_map(&c.iter().map(|p| (p.x, p.y, p.f)).collect::<Vec<_>>(), x),
    }
}

/// Where in a track with keys from `a` to `b` a key made at `t` goes (0x520ef0): past them at the
/// time its play mode shows there, between them where its curve has it. Real og1's light, which goes
/// back and forth over 1.53 s, gets its key of 5.467 s at 0.653 s (real/ukb).
/// REBORN_KEYS_UNPLAYED: at `t` itself, as before.
pub fn played(mode: u32, curve: &Option<Vec<Pt>>, t: f64, a: f64, b: f64) -> f64 {
    if crate::envflag::flag("REBORN_KEYS_UNPLAYED") {
        return t;
    }
    let u = crate::br3::play_time(mode, t, a, b);
    if curve.is_some() && a < u && u < b { eval(curve, (u - a) / (b - a)) * (b - a) + a } else { u }
}

/// Put a rounded point at `x`, `y` (0x51b900): where one is already its height changes. Gives its place.
pub fn add_point(c: &mut Vec<Pt>, x: f64, y: f64) -> usize {
    if let Some(k) = c.iter().position(|p| (p.x - x).abs() < 1e-10) {
        c[k].y = y;
        return k;
    }
    let k = c.iter().position(|p| p.x > x).unwrap_or(c.len());
    c.insert(k, Pt { x, y, f: 2 });
    k
}

/// Move point `k` to `x`, `y`, past others if need be but not past the ends (0x51bd30). Gives its
/// new place.
pub fn move_point(c: &mut [Pt], mut k: usize, x: f64, y: f64) -> usize {
    while k > 1 && k + 1 < c.len() && c[k - 1].x > x {
        c.swap(k - 1, k);
        k -= 1;
    }
    while k > 0 && k + 2 < c.len() && c[k + 1].x < x {
        c.swap(k + 1, k);
        k += 1;
    }
    (c[k].x, c[k].y) = (x, y);
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_is_written_as_it_was_read() {
        let mut d = vec![0u8; 192];
        d[3] = 1;
        d[11] = 2;
        d[159] = 2;
        d.extend([7u8; 24]);
        d.extend(5.5f64.to_be_bytes());
        d.extend(2u32.to_be_bytes());
        d.extend([0u8; 32]);
        d.extend([9u8; 24]);
        let mut t = Track::parse(&d).unwrap();
        assert_eq!(t.times(), vec![0.0, 5.5]);
        assert_eq!(t.bytes(), d);
        t.curve = Some(vec![Pt { x: 0.0, y: 0.0, f: 2 }, Pt { x: 0.25, y: 0.5, f: 2 }, Pt { x: 1.0, y: 1.0, f: 0 }]);
        assert_eq!(Track::parse(&t.bytes()).unwrap(), Track { head: t.bytes()[..192].to_vec(), ..t });
    }

    #[test]
    fn points_keep_their_order() {
        let p = |x: f64| Pt { x, y: x, f: 2 };
        let mut c = vec![p(0.0), p(0.2), p(0.6), p(1.0)];
        assert_eq!(add_point(&mut c, 0.4, 0.1), 2);
        assert_eq!(move_point(&mut c, 2, 0.8, 0.3), 3);
        assert_eq!(c.iter().map(|p| p.x).collect::<Vec<_>>(), vec![0.0, 0.2, 0.6, 0.8, 1.0]);
    }
}
