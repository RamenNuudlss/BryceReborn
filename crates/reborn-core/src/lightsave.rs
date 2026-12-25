//! A light changed in Edit Lights put into the file's own records (0x48db00 to 0x490100).
//!
//! The dialog holds whole numbers, 0 to 100 for its two knobs, and any change writes all it has
//! into every selected light (0x48e870). With Auto Key on its OK gives the brightness, the colour
//! and the softness a key when they are not what they were (0x48e4f5; real/na1, na5 to na7: a
//! track for just those). A light that shows keeps its look in its material (0x490020).

use crate::br3write::{Inst, Writer};
use crate::matrec::{MatRec, V_DENSITY, V_TRANSPARENCY};
use crate::matsave::{self, Prop, Step};
use crate::scene::{Light, Object};

/// How a light shows itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    None,
    Volume,
    Surface,
}

/// The dialog's fields (its object's +0xb0 to +0xcc).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Set {
    pub look: Look,
    pub no_shadow: bool,
    pub infinite: bool,
    /// 0 none, 1 linear, 2 squared.
    pub falloff: u8,
    pub intensity: i32,
    pub softness: i32,
    pub colour: [u8; 3],
}

const NO_SHADOW: u32 = 0x800;
const INFINITE: u32 = 0x2000;
const SQUARED: u32 = 0x8000_0000;
const NO_FALLOFF: u32 = 0x400;
const SHOWS: u32 = 0x200;

const COLOUR: Prop = (688, "Light_C", 644, 12);
const INTENSITY: Prop = (692, "Light_Int", 656, 8);

/// A class's softness and its tracks (memory 0xb60 is file 832).
fn softness(class: &str) -> &'static [Prop] {
    match class {
        "C3dConeLight" => &[(844, "ConL_eFallOff", 836, 8)],
        "C3dCubeLight" => &[(844, "CubeL_eFalloffX", 836, 4), (848, "CubeL_eFalloffY", 840, 4)],
        "C3dPyrLightType" => &[(844, "PyrL_eFallOffX", 836, 4), (848, "PyrL_eFallOffY", 840, 4)],
        _ => &[],
    }
}

fn u32_at(d: &[u8], o: usize, le: bool) -> u32 {
    d.get(o..o + 4).map_or(0, |b| {
        let b: [u8; 4] = b.try_into().unwrap();
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    })
}

fn f64_at(d: &[u8], o: usize, le: bool) -> f64 {
    d.get(o..o + 8).map_or(0.0, |b| {
        let b: [u8; 8] = b.try_into().unwrap();
        if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
    })
}

fn put(d: &mut [u8], o: usize, v: &[u8], le: bool) {
    let n = v.len();
    d[o..o + n].copy_from_slice(v);
    if !le {
        d[o..o + n].reverse();
    }
}

fn light(w: &Writer, block: u32) -> Option<(String, Inst)> {
    w.instances_owned().into_iter().filter(|(c, _)| c.contains("Light") && !c.contains("_e")).find_map(|(c, v)| v.into_iter().find(|i| i.ib == block).map(|i| (c, i)))
}

/// The dialog's fields as it opens on the light at record block `block`, whose material is `mat`
/// (0x48e0a0 to 0x48e23a: the numbers cut off to whole ones).
pub fn read(w: &Writer, block: u32, mat: Option<&MatRec>) -> Option<Set> {
    let (class, _) = light(w, block)?;
    let d = w.block(block);
    let le = crate::br3::record_endian(d)?;
    if d.len() < 696 {
        return None;
    }
    let word = u32_at(d, 0x110, le);
    let soft = match softness(&class).first() {
        Some(p) if d.len() < p.2 + 8 => 0.0,
        Some(p) if p.3 == 8 => f64_at(d, p.2, le),
        Some(p) => f32::from_bits(u32_at(d, p.2, le)) as f64,
        None => 0.0,
    };
    // The products are taken in singles' constants and doubles between; a hair keeps 5.2 at 26.
    let whole = |v: f64| if v.is_finite() { (v + 1e-5) as i32 } else { 0 };
    Some(Set {
        look: match mat {
            _ if word & SHOWS == 0 => Look::None,
            Some(m) if m.is_volume() => Look::Volume,
            Some(_) => Look::Surface,
            None => Look::None,
        },
        no_shadow: word & NO_SHADOW != 0,
        infinite: word & INFINITE != 0,
        falloff: if word & SQUARED != 0 { 2 } else { (word & NO_FALLOFF == 0) as u8 },
        intensity: whole(f64_at(d, 656, le) * 5.0),
        softness: whole(soft * 20.0),
        colour: std::array::from_fn(|k| whole(f32::from_bits(u32_at(d, 644 + 4 * k, le)) as f64 * 255.0).clamp(0, 255) as u8),
    })
}

/// The light's material made to look as `look` says (0x490020).
pub fn dress(m: &mut MatRec, look: Look) {
    match look {
        Look::None => return,
        Look::Volume => {
            m.flags = m.flags & 0xffff_fcff | 0x2400;
            m.ch[V_DENSITY].value = f32::from_bits(0x3f58_d4fe);
            (m.edge, m.fuzz, m.quality) = (0.0, 1.0, f32::from_bits(0x3efb_e76d));
        }
        Look::Surface => {
            m.flags = m.flags & 0xffff_f8ff | 4;
            m.ch[V_TRANSPARENCY].value = 0.5;
        }
    }
    m.mark_textured();
}

/// Remove Gel (0x48e6b5): no textures, and a white colour.
pub fn bare(m: &mut MatRec) {
    for c in &mut m.ch {
        (c.tex, c.sel) = ([None, None, None], 0);
    }
    m.ch[crate::matrec::DIFFUSE].colour = crate::glam::Vec3::ONE;
    m.mark_textured();
}

/// `set` into the light at `block`, and its material `mat` from the one it had, `was_mat`.
/// `first`: the fields as the dialog opened. None when some of it has no place in a file; `w` is
/// then no longer to be used.
pub fn write(w: &mut Writer, block: u32, set: &Set, first: &Set, mats: Option<(&MatRec, &MatRec)>, time: f64, key: bool) -> Option<()> {
    let (class, _) = light(w, block)?;
    let was = w.block(block).to_vec();
    let le = crate::br3::record_endian(&was)?;
    if was.len() < 696 {
        return None;
    }
    let mut d = was.clone();
    for k in 0..3 {
        put(&mut d, 644 + 4 * k, &(set.colour[k] as f32 * f32::from_bits(0x3b80_8081)).to_le_bytes(), le);
    }
    put(&mut d, 656, &(set.intensity as f64 * 0.2).to_le_bytes(), le);
    let mut word = u32_at(&d, 0x110, le) & !(NO_SHADOW | INFINITE | SQUARED | NO_FALLOFF | SHOWS);
    for (on, bit) in [(set.no_shadow, NO_SHADOW), (set.infinite, INFINITE), (set.falloff == 2, SQUARED), (set.falloff == 0, NO_FALLOFF), (set.look != Look::None, SHOWS)] {
        word |= if on { bit } else { 0 };
    }
    put(&mut d, 0x110, &word.to_le_bytes(), le);
    let soft = softness(&class);
    let v = set.softness as f64 * 0.05;
    for p in soft.iter().filter(|p| p.2 + p.3 <= was.len()) {
        if p.3 == 8 { put(&mut d, p.2, &v.to_le_bytes(), le) } else { put(&mut d, p.2, &(v as f32).to_le_bytes(), le) }
    }
    w.put_block(block, &d);
    let mut keyed: Vec<Prop> = Vec::new();
    if set.colour != first.colour {
        keyed.push(COLOUR);
    }
    if set.intensity != first.intensity {
        keyed.push(INTENSITY);
    }
    if set.softness != first.softness {
        keyed.extend(soft.iter().filter(|p| p.0 + 4 <= was.len()));
    }
    let step = Step { time, old: MatRec::default(), new: MatRec::default(), key, all: false, drop: false, still: false };
    matsave::tracks(w, block, le, &keyed, &was, &step, true)?;
    if let Some((old, new)) = mats {
        matsave::write(w, block, &[Step { time, old: old.clone(), new: new.clone(), key: false, all: false, drop: false, still: true }])?;
    }
    Some(())
}

/// The light at `block` of a file alone, as opening the file would give it: itself, what shows of
/// it, and its material's record.
pub fn alone(bytes: Vec<u8>, block: u32, at: Option<f64>) -> Option<(Light, Option<Object>, Option<MatRec>)> {
    let imp = crate::br3::import_light(bytes, block, at)?;
    let k = imp.light_blocks.iter().position(|b| *b == block)?;
    let body = imp.scene.light_slots.iter().find(|s| s.0 == k && imp.scene.light_volumes.contains(&s.1)).map(|s| imp.scene.objects[s.1].clone());
    Some((imp.scene.lights[k].clone(), body, imp.light_mats.get(k).cloned().flatten()))
}
