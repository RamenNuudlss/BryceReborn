//! A material changed in the Materials Lab put into the file's own records.
//!
//! What the original does was read off its saves of the duck's skull (real/mt1 to mt6, against the
//! file as it was): with the lab opened on it the material has a track for every property but its
//! flags, with one key at 0 that holds the values as they were; a value changed at another time is a
//! key there (mt1: diffusion 1 at 0 and 0.4 at 10.13); the record itself holds what is shown. A
//! track's value is the stretch of the record it is for: a channel's textures, selector and colour
//! or value. Its textures' tracks (mapping, scale, offset, turn) go the same way.

use crate::br3write::{add_part, block_of, Inst, Writer};
use crate::matrec::{block_of as channel_at, MatRec, Tex};
use crate::tracks::Track;

/// One stretch of work on a material at one time of the document.
#[derive(Clone)]
pub struct Step {
    pub time: f64,
    pub old: MatRec,
    pub new: MatRec,
    /// Auto Key: what changed gets a key at `time`.
    pub key: bool,
    /// The key button: everything gets one.
    pub all: bool,
    /// The button that takes keys away: those at `time` go.
    pub drop: bool,
    /// Nothing gets a track it has not got (Edit Lights: real/na3, na5).
    pub still: bool,
}

/// A property with a track: the pointer's place, the class, and the stretch of the record.
pub(crate) type Prop = (usize, &'static str, usize, usize);

pub(crate) const PROPS: [Prop; 18] = [
    (900, "Mat_eDiffuseC", 272, 56),
    (904, "Mat_eAmbientC", 328, 56),
    (908, "Mat_eSpecularC", 384, 56),
    (912, "Mat_eSpecExp", 440, 56),
    (916, "Mat_eTransC", 496, 56),
    (920, "Mat_eDiffuse", 552, 40),
    (924, "Mat_eAmbient", 592, 40),
    (928, "Mat_eSpecular", 632, 40),
    (932, "Mat_eTrans", 672, 40),
    (936, "Mat_eReflect", 712, 40),
    (940, "Mat_eBump", 752, 40),
    (944, "Mat_eMetallic", 792, 40),
    (948, "Mat_eHTDensity", 832, 40),
    (956, "Mat_eVolC", 872, 12),
    (960, "Mat_eRefract", 884, 4),
    (964, "Mat_eHTEdge", 888, 4),
    (968, "Mat_eHTSharp", 892, 4),
    (972, "Mat_eHTQuality", 896, 4),
];

pub(crate) const TEXTURE_PROPS: [Prop; 4] = [(356, "Btx_eMapping", 0x10c, 8), (360, "Btx_eTrnScale", 0x114, 24), (364, "Btx_eTrnOffset", 0x12c, 24), (368, "Btx_eTrnRot", 0x144, 32)];

fn u32_at(d: &[u8], o: usize, le: bool) -> u32 {
    d.get(o..o + 4).map_or(0, |b| {
        let b: [u8; 4] = b.try_into().unwrap();
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    })
}

fn put_u32(d: &mut [u8], o: usize, v: u32, le: bool) {
    d[o..o + 4].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
}

/// The bytes in the other order, by words of `n`: tags too, which are words themselves.
fn swapped(v: &[u8], n: usize) -> Vec<u8> {
    v.chunks(n).flat_map(|c| c.iter().rev().copied()).collect()
}

fn instance(w: &Writer, ptr: u32, is: impl Fn(&str) -> bool) -> Option<(String, Inst)> {
    w.instances_owned().into_iter().filter(|(c, _)| is(c)).find_map(|(c, v)| v.into_iter().find(|i| i.ptr == ptr).map(|i| (c, i)))
}

/// The material of the object whose record is block `obj`.
pub fn material_of(w: &Writer, obj: u32) -> Option<Inst> {
    let rec = w.block(obj);
    let at = |le: bool| instance(w, u32_at(rec, 0x118, le), |c| c == "C3dBaseMaterial").map(|i| i.1);
    match crate::br3::record_endian(rec) {
        Some(le) => at(le),
        None => at(true).or_else(|| at(false)),
    }
}

fn material_le(m: &[u8]) -> bool {
    let tagged = |t: &[u8; 4]| (272..872.min(m.len().saturating_sub(3))).step_by(4).any(|k| &m[k..k + 4] == t);
    if tagged(b"xtrb") || tagged(b"xtcp") {
        true
    } else if tagged(b"brtx") || tagged(b"pctx") {
        false
    } else {
        crate::br3::record_le("C3dBaseMaterial", m)
    }
}

fn texture_le(class: &str, d: &[u8]) -> bool {
    if class == "C3dTexture" { d.first() == Some(&1) } else { d.get(4) == Some(&1) }
}

/// The tracks of record block `ib` follow it from `was` (its bytes before) to what it holds now.
/// `texture`: one without a track gets it only when it was changed, and the key buttons pass it by.
pub(crate) fn tracks(w: &mut Writer, ib: u32, le: bool, table: &[Prop], was: &[u8], s: &Step, texture: bool) -> Option<()> {
    let now = w.block(ib).to_vec();
    let old: Vec<Option<Inst>> = table.iter().map(|p| instance(w, u32_at(&now, p.0, le), |c| c == p.1).map(|i| i.1)).collect();
    for (p, t) in table.iter().zip(old) {
        let word = if p.1.starts_with("Btx_eTrn") || p.1 == "Light_Int" || p.1 == "ConL_eFallOff" { 8 } else { 4 };
        let part = |d: &[u8], tle: bool| if tle == le { d[p.2..p.2 + p.3].to_vec() } else { swapped(&d[p.2..p.2 + p.3], word) };
        // A turn's value has a word more, 0 (real/mt6; asteroidcloud's 308 bytes for two keys).
        let one = |mut v: Vec<u8>| {
            if p.1 == "Btx_eTrnRot" {
                v.extend([0; 4]);
            }
            v
        };
        let changed = was[p.2..p.2 + p.3] != now[p.2..p.2 + p.3];
        let (mut tr, had) = match t {
            Some(i) => {
                let Some(tr) = Track::parse(w.block(i.ib)) else { continue };
                (tr, Some(i))
            }
            // A material has all its tracks once the lab was on it (real/mt2), a texture those of
            // what was changed (real/mt6: scale and turn).
            None if texture && !changed || s.still => continue,
            // A light's own first key stands alone, whatever its time: with an intensity of 7 set at
            // the end of the duck's 20.05 s the light has it from the start (real/nb3 s17, and its
            // file). REBORN_LIGHT_KEY0: the old value kept at 0, as before.
            None if ["Light_", "ConL_", "CubeL_", "PyrL_"].iter().any(|n| p.1.starts_with(n)) && !crate::envflag::flag("REBORN_LIGHT_KEY0") => {
                (Track::single(s.time, one(part(&now, le)), le), None)
            }
            None => (Track::single(0.0, one(part(was, le)), le), None),
        };
        let start = tr.clone();
        let v = one(part(&now, tr.le()));
        // A value longer than the stretch (a turn's key can have four bytes more) keeps its end.
        let fit = |k: &mut Vec<u8>| k.splice(..v.len().min(k.len()), v.iter().copied()).for_each(drop);
        let here = tr.keys.iter().position(|k| (k.0 - s.time).abs() < 1e-4);
        if s.all && !texture || s.key && changed {
            match here {
                Some(k) => fit(&mut tr.keys[k].2),
                None => {
                    let n = tr.keys.partition_point(|k| k.0 < s.time);
                    tr.keys.insert(n, (s.time, 2, v));
                }
            }
        } else if changed && tr.keys.len() == 1 {
            // Without Auto Key the one key would undo the change on the next opening.
            fit(&mut tr.keys[0].2);
        }
        if s.drop && !texture && tr.keys.len() > 1 {
            if let Some(k) = here {
                tr.keys.remove(k);
            }
        }
        match had {
            Some(i) if tr != start => w.put_block(i.ib, &tr.bytes()),
            Some(_) => {}
            None => {
                let ptr = add_part(w, p.1, "", tr.bytes(), ib)?;
                let mut d = w.block(ib).to_vec();
                put_u32(&mut d, p.0, ptr, le);
                w.put_block(ib, &d);
            }
        }
    }
    Some(())
}

/// The texture records material block `m` names, in its channels and in its tracks' keys.
fn named(w: &Writer, m: &[u8], le: bool) -> Vec<(String, Inst)> {
    let mut words: Vec<u32> = (272..872).step_by(4).map(|o| u32_at(m, o, le)).collect();
    for p in &PROPS {
        if let Some((_, i)) = instance(w, u32_at(m, p.0, le), |c| c == p.1) {
            if let Some(t) = Track::parse(w.block(i.ib)) {
                words.extend(t.keys.iter().flat_map(|k| (0..k.2.len() / 4).map(|o| u32_at(&k.2, 4 * o, t.le())).collect::<Vec<_>>()));
            }
        }
    }
    let mut v: Vec<(String, Inst)> = Vec::new();
    for (c, l) in w.instances_owned().into_iter().filter(|(c, _)| c == "C3dTexture" || c == "CPictTexture") {
        v.extend(l.into_iter().filter(|i| words.contains(&i.ptr)).map(|i| (c.clone(), i)));
    }
    v
}

/// The record of texture `t` as it is to stand in the file, from the one it was made from.
pub fn texture_record(t: &Tex) -> Option<(Vec<u8>, bool)> {
    let (mut d, class) = match t {
        Tex::Proc(t) => (t.raw.clone(), "C3dTexture"),
        Tex::Pict(p) => (p.raw.clone(), "CPictTexture"),
    };
    if d.is_empty() && class == "CPictTexture" {
        // One made here: the words every file's have (animatecamera.br3's leo, stripes), and its name.
        d = vec![0; 636];
        for o in [0, 4, 0x108, 0x1f4] {
            put_u32(&mut d, o, 1, true);
        }
        d[8..40].iter_mut().zip(t.name().bytes().take(31)).for_each(|(a, b)| *a = b);
    }
    if d.len() < 0x1f8 {
        return None;
    }
    let le = texture_le(class, &d);
    if let Tex::Proc(t) = t {
        let file = crate::btexture::Texture::parse(&d, le)?;
        crate::btexture::write_diff(&file, t, &mut d, le);
    }
    t.mapping().put(&mut d, le);
    Some((d, le))
}

/// The steps of a material edit, in the record of the object at block `obj`. None when something
/// in it has no place in a file; `w` is then no longer to be used.
pub fn write(w: &mut Writer, obj: u32, steps: &[Step]) -> Option<()> {
    let ib = material_of(w, obj)?.ib;
    if w.block(ib).len() < 976 {
        return None;
    }
    // Which record each texture stands in: the one it was read from, unless that has gone to
    // another one or another material names it too.
    let mut at: Vec<(Tex, u32)> = Vec::new();
    for s in steps {
        let mut m = w.block(ib).to_vec();
        let le = material_le(&m);
        // The record as it stands at this time.
        for c in 0..13 {
            s.old.put_values(&mut m, le, c);
        }
        let was = m.clone();
        let here = named(w, &m, le);
        let mut new: Vec<(Tex, u32)> = Vec::new();
        for t in s.new.textures() {
            let ptr = match at.iter().find(|a| a.0.is(t)) {
                Some(a) => a.1,
                None => {
                    // The tray's texture of before, changed: its record goes on.
                    let home = t.home();
                    let own = here.iter().any(|(_, i)| i.ptr == home) && !shared(w, home, ib);
                    if home != 0 && (own || at.iter().any(|a| a.1 == home)) && !new.iter().any(|a| a.1 == home) {
                        home
                    } else {
                        let (mut d, le) = texture_record(t)?;
                        let class = if t.is_picture() { "CPictTexture" } else { "C3dTexture" };
                        // A copy starts without the tracks of what it was taken from.
                        d[356..372].fill(0);
                        if let Tex::Pict(p) = t {
                            if instance(w, u32_at(&d, 0x1f8, le), |c| c == "C3dCImage").is_none() {
                                let q = crate::br3write::add_picture(w, t.name(), &p.image, ib)?;
                                put_u32(&mut d, 0x1f8, q, le);
                            }
                        }
                        add_part(w, class, t.name(), d, ib)?
                    }
                }
            };
            new.push((t.clone(), ptr));
        }
        at.retain(|a| !new.iter().any(|n| n.1 == a.1));
        at.extend(new.iter().cloned());
        let ptr = |t: &Tex| new.iter().find(|a| a.0.is(t)).map_or(0, |a| a.1);
        // A texture of before that stands in the same record is the same one.
        let mut old = s.old.clone();
        for c in 0..13 {
            for k in 0..3 {
                let p = u32_at(&m, channel_at(c).0 + 8 * k + 4, le);
                if let (Some(n), true) = (new.iter().find(|n| n.1 == p), old.ch[c].tex[k].is_some()) {
                    old.ch[c].tex[k] = Some(n.0.clone());
                }
            }
        }
        s.new.put_changes(&old, &mut m, le, &ptr);
        w.put_block(ib, &m);
        tracks(w, ib, le, &PROPS, &was, s, false)?;
        for (t, p) in &new {
            let class = if t.is_picture() { "CPictTexture" } else { "C3dTexture" };
            let before = s.old.textures().into_iter().find(|o| o.is(t) || o.home() == *p).cloned();
            let same = before.as_ref().is_none_or(|o| o.equals(t));
            if same {
                continue;
            }
            let (Some(b), Some((mut d, tle))) = (block_of(w, *p), texture_record(t)) else { continue };
            let mut was = w.block(b).to_vec();
            if was.len() != d.len() || tle != texture_le(class, &was) {
                continue;
            }
            // Its tracks are the record's in the file, whatever the copy it was made from had.
            d[356..372].copy_from_slice(&was[356..372]);
            if let Some(o) = &before {
                o.mapping().put(&mut was, tle);
            }
            w.put_block(b, &d);
            tracks(w, b, tle, &TEXTURE_PROPS, &was, s, true)?;
        }
    }
    Some(())
}

/// The whole material of object `from` in `src` on the object at block `to`, its keys and all, as the
/// original's 0x563320 copies one: the textures stay the very same records (real/nc3: four objects
/// naming one), each track is one of its own. `src` is `w` or an earlier state of the same file. None
/// when something has no place; `w` is then no longer to be used.
pub fn copy(w: &mut Writer, to: u32, src: &Writer, from: u32) -> Option<()> {
    let ib = material_of(w, to)?.ib;
    let m = material_of(src, from)?.ib;
    let mut d = src.block(m).to_vec();
    if d.len() < 976 || w.block(ib).len() < 976 {
        return None;
    }
    let le = material_le(&d);
    let mut moved: Vec<(u32, u32)> = Vec::new();
    for (class, i) in named(src, &d, le) {
        if instance(w, i.ptr, |c| c == class).is_some() {
            continue;
        }
        let mut t = src.block(i.ib).to_vec();
        let tle = texture_le(&class, &t);
        for p in &TEXTURE_PROPS {
            let q = match instance(src, u32_at(&t, p.0, tle), |c| c == p.1) {
                Some((_, k)) => add_part(w, p.1, "", src.block(k.ib).to_vec(), ib)?,
                None => 0,
            };
            put_u32(&mut t, p.0, q, tle);
        }
        if class == "CPictTexture" && instance(w, u32_at(&t, 0x1f8, tle), |c| c == "C3dCImage").is_none() {
            return None;
        }
        let name = String::from_utf8_lossy(&t[8..40]).split('\0').next().unwrap_or("").to_string();
        moved.push((i.ptr, add_part(w, &class, &name, t, ib)?));
    }
    let renumber = |d: &mut [u8], le: bool| {
        for o in (0..d.len().saturating_sub(7)).step_by(4) {
            let tag = [d[o], d[o + 1], d[o + 2], d[o + 3]];
            if [b"xtrb", b"brtx", b"xtcp", b"pctx"].contains(&&tag) {
                let p = u32_at(d, o + 4, le);
                if let Some(q) = moved.iter().find(|a| a.0 == p) {
                    put_u32(d, o + 4, q.1, le);
                }
            }
        }
    };
    for p in &PROPS {
        let q = match instance(src, u32_at(&d, p.0, le), |c| c == p.1) {
            Some((_, k)) => {
                let mut t = src.block(k.ib).to_vec();
                if let Some(tle) = Track::parse(&t).map(|t| t.le()) {
                    renumber(&mut t[148..], tle);
                }
                add_part(w, p.1, "", t, ib)?
            }
            None => 0,
        };
        put_u32(&mut d, p.0, q, le);
    }
    renumber(&mut d[272..872], le);
    w.put_block(ib, &d);
    Some(())
}

/// Whether a material other than block `mine` names texture `ptr`.
fn shared(w: &Writer, ptr: u32, mine: u32) -> bool {
    w.instances().get("C3dBaseMaterial").into_iter().flatten().filter(|i| i.ib != mine).any(|i| {
        let m = w.block(i.ib);
        m.len() >= 900 && (272..872).step_by(4).any(|o| u32_at(m, o, true) == ptr || u32_at(m, o, false) == ptr)
    })
}

/// The times of the keys of the material of the object at block `obj`, and of its textures'.
pub fn key_times(w: &Writer, obj: u32) -> Option<Vec<f64>> {
    let m = w.block(material_of(w, obj)?.ib).to_vec();
    let le = material_le(&m);
    let of = |d: &[u8], le: bool, table: &[Prop]| -> Vec<f64> { table.iter().filter_map(|p| Track::parse(w.block(instance(w, u32_at(d, p.0, le), |c| c == p.1)?.1.ib))).flat_map(|t| t.times()).collect() };
    let mut v = if m.len() >= 976 { of(&m, le, &PROPS) } else { Vec::new() };
    for (c, i) in named(w, &m, le) {
        let d = w.block(i.ib);
        if d.len() >= 372 {
            v.extend(of(d, texture_le(&c, d), &TEXTURE_PROPS));
        }
    }
    Some(v)
}
