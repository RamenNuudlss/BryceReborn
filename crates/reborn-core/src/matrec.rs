//! A material as the original keeps it: a flag word and thirteen channels, each with three
//! texture slots, a selector word and a colour or value (Bryce 3D.exe: the Materials Lab works on
//! this, lab object +0x98; colours at +0x168 + 44 c, values at +0x1b8 + 28 c; file record blocks at
//! 272 + 56 c and 552 + 40 (c - 5)). The Materials Lab here edits this record; the importer turns
//! it into the renderer's `Material` as it does a file's, and the saver writes it back whole.

use crate::btexture::{Mapping, Texture};
use crate::material::Material;
use crate::picture::PictTexture;
use glam::Vec3;
use std::sync::Arc;

pub const DIFFUSE: usize = 0;
pub const AMBIENT: usize = 1;
pub const SPECULAR: usize = 2;
pub const HALO: usize = 3;
pub const TRANSPARENT: usize = 4;
pub const V_DIFFUSION: usize = 5;
pub const V_AMBIENCE: usize = 6;
pub const V_SPECULARITY: usize = 7;
pub const V_TRANSPARENCY: usize = 8;
pub const V_REFLECTION: usize = 9;
pub const V_BUMP: usize = 10;
pub const V_METALLICITY: usize = 11;
pub const V_DENSITY: usize = 12;

/// Selector words: no texture, tray A..D alone, A and B, A B and C (0x4bb0b0, 0x4bb980).
pub const SEL_NONE: u32 = 0;
pub const SEL_ONE: [u32; 4] = [0x1000_0000, 0x2000_0000, 0x4000_0000, 0x8000_0000];
pub const SEL_AB: u32 = 2;
pub const SEL_ABC: u32 = 4;

/// The size of the file's material record as far as it is read here.
pub const RECORD: usize = 976;

/// A texture in a channel: procedural (C3dTexture) or a picture (CPictTexture).
#[derive(Clone)]
pub enum Tex {
    Proc(Arc<Texture>),
    Pict(Arc<PictTexture>),
}

impl Tex {
    pub fn mapping(&self) -> &Mapping {
        match self {
            Tex::Proc(t) => &t.mapping,
            Tex::Pict(p) => &p.mapping,
        }
    }
    /// The same texture placed another way.
    pub fn with_mapping(&self, mut m: Mapping) -> Tex {
        match self {
            Tex::Proc(t) => {
                let mut t = (**t).clone();
                m.picture = false;
                t.mapping = m;
                Tex::Proc(Arc::new(t))
            }
            Tex::Pict(p) => {
                let mut p = (**p).clone();
                m.picture = true;
                p.mapping = m;
                Tex::Pict(Arc::new(p))
            }
        }
    }
    pub fn name(&self) -> &str {
        match self {
            Tex::Proc(t) => &t.name,
            Tex::Pict(p) => &p.name,
        }
    }
    /// The pointer of the record it was read from; 0: none in the file.
    pub fn home(&self) -> u32 {
        match self {
            Tex::Proc(t) => t.home.0,
            Tex::Pict(p) => p.home.0,
        }
    }
    pub fn is_picture(&self) -> bool {
        matches!(self, Tex::Pict(_))
    }
    /// One and the same texture (not only equal ones).
    pub fn is(&self, o: &Tex) -> bool {
        match (self, o) {
            (Tex::Proc(a), Tex::Proc(b)) => Arc::ptr_eq(a, b),
            (Tex::Pict(a), Tex::Pict(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
    /// The same texture, or another copy with the same settings.
    pub fn equals(&self, o: &Tex) -> bool {
        self.is(o)
            || match (self, o) {
                (Tex::Proc(a), Tex::Proc(b)) => a == b,
                (Tex::Pict(a), Tex::Pict(b)) => a.mapping == b.mapping && a.raw == b.raw && (Arc::ptr_eq(&a.image, &b.image) || (a.image.w, a.image.h) == (b.image.w, b.image.h) && a.image.px == b.image.px),
                _ => false,
            }
    }
}

#[derive(Clone)]
pub struct Channel {
    pub tex: [Option<Tex>; 3],
    pub sel: u32,
    pub colour: Vec3,
    pub value: f32,
}

impl Channel {
    fn plain(colour: Vec3, value: f32) -> Channel {
        Channel { tex: [None, None, None], sel: 0, colour, value }
    }
    /// The slot of this channel that holds tray `k`'s texture (0x4bb402, 0x567ed0).
    pub fn slot_of_tray(&self, k: usize) -> Option<usize> {
        match self.sel {
            SEL_AB => (k < 2).then_some(k),
            SEL_ABC => (k < 3).then_some(k),
            s => (SEL_ONE.get(k) == Some(&s)).then_some(0),
        }
    }
    pub fn same_textures(&self, o: &Channel) -> bool {
        self.sel == o.sel
            && self.tex.iter().zip(&o.tex).all(|(a, b)| match (a, b) {
                (None, None) => true,
                (Some(a), Some(b)) => a.is(b),
                _ => false,
            })
    }
}

#[derive(Clone)]
pub struct MatRec {
    /// The flag word (file 268, memory +0x324).
    pub flags: u32,
    pub ch: [Channel; 13],
    pub volume_colour: Vec3,
    pub refraction: f32,
    pub edge: f32,
    pub fuzz: f32,
    pub quality: f32,
}

impl Default for MatRec {
    /// The original's default material (0x4be190's Reset; `br3write::new_object_material` has the
    /// file's words): diffuse 127/255 grey, ambience 0.1965, halo 0.8 grey, fuzziness 1,
    /// quality 0.75.
    fn default() -> MatRec {
        let w = Vec3::ONE;
        let mut ch: [Channel; 13] = std::array::from_fn(|_| Channel::plain(w, 0.0));
        ch[DIFFUSE].colour = Vec3::splat(127.0 / 255.0);
        ch[HALO].colour = Vec3::splat(0.8);
        ch[V_DIFFUSION].value = 1.0;
        ch[V_AMBIENCE].value = f32::from_bits(0x3e49_374c);
        MatRec { flags: 0x10000, ch, volume_colour: w, refraction: 1.0, edge: 0.0, fuzz: 1.0, quality: 0.75 }
    }
}

/// Where channel `c`'s block starts in the file record, and where its colour or value is in it.
pub fn block_of(c: usize) -> (usize, usize) {
    if c < 5 { (272 + 56 * c, 300 + 56 * c) } else { (552 + 40 * (c - 5), 580 + 40 * (c - 5)) }
}

impl MatRec {
    /// The record of a material made by this program, which has none of its own.
    pub fn of(m: &Material) -> MatRec {
        use crate::material::{Texture as T, TexRef, TexSpace};
        if let Some(r) = &m.rec {
            return (**r).clone();
        }
        let mut r = MatRec::default();
        type Pict = Option<(Arc<PictTexture>, TexSpace)>;
        let tex = |t: &Option<TexRef>, p: &Pict| t.as_ref().map(|t| Tex::Proc(t.0.clone())).or_else(|| p.as_ref().map(|p| Tex::Pict(p.0.clone())));
        let base = match &m.texture {
            T::Solid(c) => *c,
            T::Bryce { fallback, .. } => *fallback,
            _ => m.base_color.unwrap_or(Vec3::splat(0.5)),
        };
        r.ch[DIFFUSE].colour = m.base_color.unwrap_or(base);
        r.ch[AMBIENT].colour = m.ambient_color.unwrap_or(base);
        r.ch[SPECULAR].colour = m.specular_color;
        r.ch[HALO].colour = m.spec_exp.unwrap_or(Vec3::splat(0.8));
        r.ch[TRANSPARENT].colour = m.trans_color;
        let refl = if m.fresnel { m.min_reflect } else { m.reflection };
        let bump = m.bump.as_ref().map_or(0.0, |b| if b.tex.is_some() { b.amount / 20.0 } else { b.amount / 0.15 });
        let v = m.lab.unwrap_or([m.diffuse, m.ambient, m.specular, m.metallic, bump, m.transparency, refl]);
        for (c, x) in [V_DIFFUSION, V_AMBIENCE, V_SPECULARITY, V_METALLICITY, V_BUMP, V_TRANSPARENCY, V_REFLECTION].into_iter().zip(v) {
            r.ch[c].value = x;
        }
        r.refraction = if m.transparency > 0.0 { m.ior } else { m.ior_raw };
        let diffuse = match &m.texture {
            T::Bryce { tex, .. } => Some(Tex::Proc(tex.clone())),
            T::Picture { pict, .. } => Some(Tex::Pict(pict.clone())),
            _ => None,
        };
        let all = [
            (DIFFUSE, diffuse),
            (AMBIENT, tex(&m.ambient_tex, &m.ambient_pict)),
            (SPECULAR, tex(&m.spec_col_tex, &m.spec_col_pict)),
            (TRANSPARENT, tex(&m.trans_col_tex, &m.trans_col_pict)),
            (V_DIFFUSION, tex(&m.diff_val, &m.val_picts[0])),
            (V_AMBIENCE, tex(&m.amb_val, &m.val_picts[1])),
            (V_SPECULARITY, tex(&m.spec_val, &m.val_picts[2])),
            (V_REFLECTION, tex(&m.refl_val, &m.val_picts[3])),
            (V_METALLICITY, tex(&m.metal_val, &None)),
            (V_TRANSPARENCY, tex(&m.trans_tex, &m.trans_pict)),
            (V_BUMP, tex(&m.bump.as_ref().and_then(|b| b.tex.clone()), &None)),
            (V_DENSITY, tex(&m.volume.as_ref().and_then(|v| v.density_tex.clone()), &None)),
        ];
        let mut trays: Vec<Tex> = Vec::new();
        for (c, t) in all {
            let Some(t) = t else { continue };
            let k = trays.iter().position(|x| x.equals(&t)).unwrap_or_else(|| {
                trays.push(t.clone());
                trays.len() - 1
            });
            if let Some(&s) = SEL_ONE.get(k) {
                r.ch[c].sel = s;
                r.ch[c].tex[0] = Some(trays[k].clone());
            }
        }
        r.flags = m.bflags;
        if let Some(v) = &m.volume {
            r.volume_colour = v.color;
            r.ch[V_DENSITY].value = v.base;
            if let Some(e) = &v.exact {
                (r.edge, r.fuzz, r.quality) = (e.edge, e.fuzz, e.quality);
            } else {
                r.flags |= 0x100;
            }
        }
        r.mark_textured();
        r
    }

    pub fn is_volume(&self) -> bool {
        self.flags & 0x700 != 0
    }

    /// Flag 0x40, on while a channel has a texture (0x567e40); a selector without one goes out.
    pub fn mark_textured(&mut self) {
        self.flags &= !0x40;
        for c in &mut self.ch {
            if c.sel != 0 && c.tex.iter().all(|t| t.is_none()) {
                c.sel = 0;
            }
            if c.sel != 0 {
                self.flags |= 0x40;
            }
        }
    }

    /// The texture tray `k` shows: that of the first channel that uses it (0x4bb402).
    pub fn tray(&self, k: usize) -> Option<&Tex> {
        self.ch.iter().find_map(|c| c.slot_of_tray(k).and_then(|s| c.tex[s].as_ref()))
    }

    /// Put `t` into every channel that uses tray `k` (0x567f90).
    pub fn put_in_tray(&mut self, k: usize, t: &Tex) {
        for c in &mut self.ch {
            if let Some(s) = c.slot_of_tray(k) {
                c.tex[s] = Some(t.clone());
            }
        }
        self.mark_textured();
    }

    /// Change texture `old` to `new` in every channel that holds it.
    pub fn replace(&mut self, old: &Tex, new: &Tex) {
        for s in self.ch.iter_mut().flat_map(|c| c.tex.iter_mut()) {
            if s.as_ref().is_some_and(|t| t.is(old)) {
                *s = Some(new.clone());
            }
        }
    }

    /// Every different texture the channels hold. The renderer uses slot A even of a channel whose
    /// selector is 0 (0x562331: selector, or slot A's pointer); the lab shows such a one as off.
    pub fn textures(&self) -> Vec<&Tex> {
        let mut v: Vec<&Tex> = Vec::new();
        for t in self.ch.iter().flat_map(|c| c.tex.iter().flatten()) {
            if !v.iter().any(|x| x.is(t)) {
                v.push(t);
            }
        }
        v
    }

    /// Write channel `c` into a file record `d` of the given byte order; `ptr` gives each
    /// texture's runtime pointer.
    pub fn put_channel(&self, d: &mut [u8], le: bool, c: usize, ptr: &dyn Fn(&Tex) -> u32) {
        let ch = &self.ch[c];
        let b = block_of(c).0;
        let w = |x: u32| if le { x.to_le_bytes() } else { x.to_be_bytes() };
        for (k, t) in ch.tex.iter().enumerate() {
            let o = b + 8 * k;
            match t {
                Some(t) => {
                    let tag: &[u8; 4] = match (t.is_picture(), le) {
                        (false, true) => b"xtrb",
                        (false, false) => b"brtx",
                        (true, true) => b"xtcp",
                        (true, false) => b"pctx",
                    };
                    d[o..o + 4].copy_from_slice(tag);
                    d[o + 4..o + 8].copy_from_slice(&w(ptr(t)));
                }
                None => d[o..o + 8].fill(0),
            }
        }
        d[b + 24..b + 28].copy_from_slice(&w(ch.sel));
        self.put_values(d, le, c);
    }

    /// Write channel `c`'s colour or value alone.
    pub fn put_values(&self, d: &mut [u8], le: bool, c: usize) {
        let v = block_of(c).1;
        let w = |x: f32| if le { x.to_le_bytes() } else { x.to_be_bytes() };
        if c < 5 {
            for k in 0..3 {
                d[v + 4 * k..v + 4 * k + 4].copy_from_slice(&w(self.ch[c].colour[k]));
            }
        } else {
            d[v..v + 4].copy_from_slice(&w(self.ch[c].value));
        }
    }

    /// Write what differs from `old` into the file record `d`: whole channels where a texture or
    /// selector changed, else only the colour or value.
    pub fn put_changes(&self, old: &MatRec, d: &mut [u8], le: bool, ptr: &dyn Fn(&Tex) -> u32) {
        if d.len() < 900 {
            return;
        }
        let w = |x: f32| if le { x.to_le_bytes() } else { x.to_be_bytes() };
        for c in 0..13 {
            let (a, b) = (&old.ch[c], &self.ch[c]);
            if !b.same_textures(a) {
                self.put_channel(d, le, c, ptr);
            } else if a.colour != b.colour && c < 5 || a.value != b.value && c >= 5 {
                self.put_values(d, le, c);
            }
        }
        if (self.flags ^ old.flags) & !0x10000 != 0 {
            let b = [d[268], d[269], d[270], d[271]];
            let was = if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) };
            let v = was & 0x10000 | self.flags & !0x10000;
            d[268..272].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        }
        if self.volume_colour != old.volume_colour {
            for k in 0..3 {
                d[872 + 4 * k..876 + 4 * k].copy_from_slice(&w(self.volume_colour[k]));
            }
        }
        for (o, a, b) in [(884, old.refraction, self.refraction), (888, old.edge, self.edge), (892, old.fuzz, self.fuzz), (896, old.quality, self.quality)] {
            if a != b {
                d[o..o + 4].copy_from_slice(&w(b));
            }
        }
    }

    /// The whole file record, little-endian.
    pub fn record(&self, ptr: &dyn Fn(&Tex) -> u32) -> Vec<u8> {
        let mut d = vec![0u8; RECORD];
        d[268..272].copy_from_slice(&self.flags.to_le_bytes());
        for c in 0..13 {
            self.put_channel(&mut d, true, c, ptr);
        }
        for (o, v) in [(872, self.volume_colour.x), (876, self.volume_colour.y), (880, self.volume_colour.z), (884, self.refraction), (888, self.edge), (892, self.fuzz), (896, self.quality)] {
            d[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
        d
    }

    /// The renderer's material, by the importer.
    pub fn material(&self) -> Material {
        crate::br3::material_of(self)
    }
}
