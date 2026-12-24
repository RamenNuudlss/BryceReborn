//! Bryce interface resources (Data/*.dat): images, element layout and state image sets.
//! Read at runtime from the user's own Bryce 3D install; nothing is embedded in Bryce Reborn.

use crate::br3::Composite;
use crate::picture::{decode_rle2, image_headers, rle2_pixels, Image};
use std::collections::HashMap;
use std::sync::Arc;

/// Mac-style rectangle (top, left, bottom, right) in palette pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub top: i32,
    pub left: i32,
    pub bottom: i32,
    pub right: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

/// One interface element ("elem" record) with its resource id, name and rectangle.
#[derive(Clone, Debug)]
pub struct Element {
    pub id: u32,
    pub name: String,
    pub rect: Rect,
    /// Flag word at 0x1cc and kind at 0x1d4 (meanings still being decoded).
    pub flags: u32,
    pub kind: u32,
    /// State image names from the element's "ixim" record (normal, selected, ...), if any.
    pub states: Vec<String>,
    /// From the element's "imel" record (docs/re-notes/ui-blit.md section 2): opacity (0xC8)
    /// and flags (0xD0; bit 8 UseAlpha).
    pub imel: Option<(f32, u32)>,
    /// Image layer (imel 0x98): Axiom draws layer 0 of every element, then layer 1, ...
    pub layer: u32,
    /// The image the imel names (0x1C, flags bit 1), e.g. "plopup menu" for the tab arrows.
    pub image: Option<String>,
    /// Entry 0 of the ixim named after the element (its resting image), if any.
    pub rest: Option<String>,
    /// Positioning options (elem 0x190), position (0x194) and scaling (0x19C) fractions, and
    /// the element's own priority (0x1C4). See `place`.
    pub opts: u32,
    pub pos: [f32; 2],
    pub scale: [f32; 2],
    pub priority: i32,
}

/// One entry of an "eset" record: a child created inside the element the eset is named after.
#[derive(Clone, Debug)]
pub struct Child {
    pub name: String,
    pub priority: i32,
    /// Entry flag bit 0: created with the parent (0 for the progress bar, made on demand).
    pub create: bool,
}

/// An element instance placed in palette coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub elem: usize,
    pub rect: Rect,
}

impl Element {
    /// (weight, use alpha) for drawing the element's image, as Axiom's CImElement::Render does.
    pub fn blend(&self) -> (u32, bool) {
        match self.imel {
            Some((op, fl)) => (opacity_weight(op), fl & 0x100 != 0),
            None => (256, true),
        }
    }
}

/// A decoded resource file.
pub struct UiFile {
    /// The element drawn at full weight whatever its own: the button held down.
    pub lit: Option<usize>,
    /// Canvas size (from the "canv" record: height at 0x20, width at 0x24).
    pub canvas: (i32, i32),
    pub elements: Vec<Element>,
    pub images: HashMap<String, Arc<Image>>,
    pub images_by_id: HashMap<u32, Arc<Image>>,
    /// Children per parent element name, from the "eset" records (each eset is named after the
    /// element that owns it; entries name their children).
    pub esets: HashMap<String, Vec<Child>>,
    /// Colour elements ("coel"): name -> RGBA. The record holds ARGB at 0x18 (editlight.dat's
    /// "bottom color strip": ff 71 71 71, the 113 grey of the real Light Lab's bottom bar).
    pub colors: HashMap<String, [u8; 4]>,
    /// Rectangles (palette coordinates) set by the application, as Bryce's own palette code
    /// moves elements at run time (the time guide's scrubber and recorded span). They replace
    /// the computed placement; children are placed inside them.
    pub overrides: HashMap<String, Rect>,
    /// Text elements ("txel"): name -> (text, font style name, flags). Text at 0x18, style at
    /// 0x88, flags at 0x108 (0x80 set on the centred multiplex texts, clear on the
    /// left-aligned time readout: read as "centre", inferred from data and captures).
    pub texts: HashMap<String, (String, String, u32)>,
    /// Help strings ("ixtx", named after their element): u16-length-prefixed strings from 0x18,
    /// each NUL-terminated and padded to an even offset,
    /// each starting with the size of the multiplex line it goes to ("25Create", "12Sphere").
    pub help: HashMap<String, Vec<String>>,
    /// Font styles ("fost", 104 bytes): name -> style (docs/re-notes/ui-blit.md section 5).
    pub styles: HashMap<String, FontStyle>,
}

/// A "fost" record: font name (0x1C), size from the 2x2 matrix's diagonal (0x3C), ARGB colour
/// (0x4C), justification (0x50).
#[derive(Clone, Debug)]
pub struct FontStyle {
    pub font: String,
    pub size: f32,
    pub argb: u32,
    pub justify: [f32; 2],
    /// The width lines are broken at (record word 0x60, 0x1008b750), 0 for none.
    pub wrap: u32,
}

fn be32(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

fn cstr(b: &[u8]) -> String {
    let raw: Vec<u8> = b.iter().take_while(|&&c| c != 0).copied().collect();
    String::from_utf8_lossy(&raw).into_owned()
}

/// (resource id, name, meta block, data block) for every record of a class.
fn records<'a>(c: &'a Composite, class: &str) -> Vec<(u32, String, &'a [u8], &'a [u8])> {
    let mut out = Vec::new();
    for (cl, _, list) in c.classes() {
        if cl != class {
            continue;
        }
        for e in c.block(list).chunks_exact(60) {
            let (ia, ib) = (be32(e, 4), be32(e, 8));
            if ia == 0 && ib == 0 {
                continue;
            }
            out.push((be32(e, 0), cstr(&e[12..44]), c.block(ia), c.block(ib)));
        }
    }
    out
}

/// Printable strings of at least 4 characters inside a record (state image names in "ixim").
fn strings(d: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    for &b in d {
        if (32..127).contains(&b) {
            cur.push(b);
        } else {
            if cur.len() >= 4 {
                out.push(String::from_utf8_lossy(&cur).into_owned());
            }
            cur.clear();
        }
    }
    out
}

impl UiFile {
    /// A file with nothing in it (placeholder while swapping palettes).
    pub fn empty() -> UiFile {
        UiFile { lit: None, canvas: (0, 0), elements: Vec::new(), images: HashMap::new(), images_by_id: HashMap::new(), esets: HashMap::new(), colors: HashMap::new(), overrides: HashMap::new(), texts: HashMap::new(), styles: HashMap::new(), help: HashMap::new() }
    }

    pub fn load(path: &std::path::Path) -> Result<UiFile, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let c = Composite::parse(bytes)?;
        // Images: rle2 planes sized by an "imge" header (in the record's meta block, or matched by
        // pixel count against the file's headers in order).
        let headers = image_headers(c.raw());
        let mut used = vec![false; headers.len()];
        let (mut images, mut images_by_id) = (HashMap::new(), HashMap::new());
        // The header that sizes an image is the block after its data (block id + 1); the record's
        // own "meta" block is the header of the image stored before it. Seen with
        // examples/uiimgs.rs on createpalette.dat: "stretched cone normal" (336 pixels) has meta
        // 19x13 and the next record's meta, 12x28, is its size; "pyramid normal" is 23x22, not
        // the 22x23 a pixel-count match picks.
        let next_header: HashMap<u32, u32> = c
            .classes()
            .into_iter()
            .filter(|(cl, _, _)| cl == "ImageIV32ARGB")
            .flat_map(|(_, _, list)| c.block(list).chunks_exact(60).map(|e| (be32(e, 0), be32(e, 8) + 1)).collect::<Vec<_>>())
            .collect();
        for (id, name, meta, data) in records(&c, "ImageIV32ARGB") {
            let Some(n) = rle2_pixels(data) else { continue };
            let mut wh = None;
            let after = next_header.get(&id).map(|&b| c.block(b)).unwrap_or(&[]);
            for m in [after, meta] {
                if wh.is_none() && m.len() >= 24 && &m[..8] == b"imgeiv32" {
                    let (w, h) = (be32(m, 12) as usize, be32(m, 20) as usize);
                    if w * h == n {
                        wh = Some((w, h));
                    }
                }
            }
            if wh.is_none() {
                if let Some(k) = (0..headers.len()).find(|&k| !used[k] && headers[k].0 * headers[k].1 == n) {
                    used[k] = true;
                    wh = Some(headers[k]);
                }
            }
            let Some((w, h)) = wh else { continue };
            if let Some(img) = decode_rle2(data, w, h) {
                let img = Arc::new(img);
                images.insert(name, img.clone());
                images_by_id.insert(id, img);
            }
        }
        let ixim: HashMap<u32, Vec<String>> = records(&c, "ixim")
            .into_iter()
            .map(|(id, _, _, d)| (id, strings(d).into_iter().filter(|s| !s.starts_with("ixim")).collect()))
            .collect();
        // ixim entry 0's image (name at 0x1C), by the ixim's own record name: ids are shared
        // across classes (timepalette.dat "background blank" has the id of the scrubber's ixim).
        let rest_by_name: HashMap<String, String> = records(&c, "ixim")
            .into_iter()
            .filter(|(_, _, _, d)| d.len() >= 0x3c)
            .map(|(_, name, _, d)| (name, cstr(&d[0x1c..0x3c])))
            .filter(|(_, r)| !r.is_empty())
            .collect();
        // imel: image name at 0x1C when flags bit 1 is set, image layer 0x98, opacity 0xC8,
        // flags 0xD0.
        #[allow(clippy::type_complexity)]
        let imels: Vec<(u32, String, (f32, u32), u32, Option<String>)> = records(&c, "imel")
            .into_iter()
            .filter(|(_, _, _, d)| d.len() >= 0xd4)
            .map(|(id, name, _, d)| {
                let fl = be32(d, 0xd0);
                let img = (fl & 2 != 0).then(|| cstr(&d[0x1c..0x3c])).filter(|n| !n.is_empty());
                (id, name, (f32::from_bits(be32(d, 0xc8)), fl), be32(d, 0x98), img)
            })
            .collect();
        // eset: "eset0100", count at 0x48, 80-byte entries from 0x4C (class tag, id at 0x10, name
        // at 0x14, priority at 0x34, flags at 0x3C); docs/re-notes/ui-blit.md section 3.
        let esets: HashMap<String, Vec<Child>> = records(&c, "eset")
            .into_iter()
            .filter(|(_, _, _, d)| d.len() >= 0x4c)
            .map(|(_, name, _, d)| {
                let n = be32(d, 0x48) as usize;
                let kids = (0..n)
                    .map(|k| 0x4c + k * 80)
                    .take_while(|&o| o + 80 <= d.len())
                    .map(|o| Child { name: cstr(&d[o + 0x14..o + 0x34]), priority: be32(d, o + 0x34) as i32, create: be32(d, o + 0x3c) & 1 != 0 })
                    .collect();
                (name, kids)
            })
            .collect();
        let elements = records(&c, "elem")
            .into_iter()
            .filter(|(_, _, _, d)| d.len() >= 0x1d8)
            .map(|(id, name, _, d)| {
                let im = imels.iter().find(|i| i.0 == id && i.1 == name).or_else(|| imels.iter().find(|i| i.1 == name)).or_else(|| imels.iter().find(|i| i.0 == id));
                let imel = im.map(|i| i.2);
                let rest = rest_by_name.get(&name).cloned();
                let f = |o| f32::from_bits(be32(d, o));
                let r = |o| be32(d, o) as i32;
                Element {
                    id,
                    name,
                    rect: Rect { top: r(0x180), left: r(0x184), bottom: r(0x188), right: r(0x18c) },
                    flags: be32(d, 0x1cc),
                    kind: be32(d, 0x1d4),
                    states: ixim.get(&id).cloned().unwrap_or_default(),
                    imel,
                    layer: im.map(|i| i.3).unwrap_or(0),
                    image: im.and_then(|i| i.4.clone()),
                    rest,
                    opts: be32(d, 0x190),
                    pos: [f(0x194), f(0x198)],
                    scale: [f(0x19c), f(0x1a0)],
                    priority: be32(d, 0x1c4) as i32,
                }
            })
            .collect();
        let canvas = records(&c, "canv")
            .first()
            .filter(|(_, _, _, d)| d.len() >= 0x28)
            .map(|(_, _, _, d)| (be32(d, 0x24) as i32, be32(d, 0x20) as i32))
            .unwrap_or((0, 0));
        let texts = records(&c, "txel")
            .into_iter()
            .filter(|(_, _, _, d)| d.len() >= 0xa8)
            .map(|(_, name, _, d)| {
                // An empty style name means the fost named after the element itself
                // (controlpalette.dat: "top/bottom multiplex text" have both).
                let style = Some(cstr(&d[0x88..0xa8])).filter(|s| !s.is_empty()).unwrap_or_else(|| name.clone());
                (name, (cstr(&d[0x18..0x88]), style, if d.len() >= 0x10c { be32(d, 0x108) } else { 0 }))
            })
            .collect();
        let help = records(&c, "ixtx")
            .into_iter()
            .map(|(_, name, _, d)| {
                let mut v = Vec::new();
                // From 0x18: u16 length, the bytes, a NUL, padded to an even offset
                // (createpalette.dat "sphere": 0008 "25Create" 00 00 0008 "12Sphere";
                // controlpalette.dat: 0009 "25Control" 00 000e "12Nano Preview").
                let mut o = 0x18;
                while o + 2 <= d.len() {
                    let n = u16::from_be_bytes([d[o], d[o + 1]]) as usize;
                    if n == 0 || o + 2 + n > d.len() {
                        break;
                    }
                    // The bytes are Mac Roman (0xC9 ends "Render Options", controlpalette.dat: real
                    // draws an ellipsis there, real/hov2) and the outline fonts' character maps are
                    // indexed by byte (font.rs), so each byte passes as the char of that value.
                    v.push(d[o + 2..o + 2 + n].iter().map(|&b| b as char).collect());
                    o += (2 + n + 1 + 1) & !1;
                }
                (name, v)
            })
            .collect();
        let styles = records(&c, "fost")
            .into_iter()
            .filter(|(_, _, _, d)| d.len() >= 0x58)
            .map(|(_, name, _, d)| {
                let f = |o| f32::from_bits(be32(d, o));
                (name, FontStyle { font: cstr(&d[0x1c..0x3c]), size: f(0x3c), argb: be32(d, 0x4c), justify: [f(0x50), f(0x54)], wrap: d.get(0x60..0x64).map_or(0, |_| be32(d, 0x60)) })
            })
            .collect();
        let colors = records(&c, "coel")
            .into_iter()
            .filter(|(_, _, _, d)| d.len() >= 0x1c)
            .map(|(_, name, _, d)| (name, [d[0x19], d[0x1a], d[0x1b], d[0x18]]))
            .collect();
        Ok(UiFile { lit: None, canvas, elements, images, images_by_id, esets, colors, overrides: HashMap::new(), texts, styles, help })
    }

    /// The image an element shows in state `state` (0 = normal): its ixim state image, else an
    /// image with the element's own name.
    pub fn element_image(&self, e: &Element, state: usize) -> Option<&Arc<Image>> {
        if state > 0 {
            if let Some(img) = e.states.get(state).and_then(|n| self.images.get(n)) {
                return Some(img);
            }
        }
        // Resting look: ixim entry 0 when it names an image (the edit tools: "resize" holds the
        // whole tool, with alpha 0 only where the axis parts go, and is copied opaque;
        // st-tab-edit.png), else a "... normal" state, else the image the imel names, else the
        // element's own image, else the first state. REBORN_UI_NORMAL_FIRST=1 skips entry 0.
        if !crate::envflag::flag("REBORN_UI_NORMAL_FIRST") {
            if let Some(img) = e.rest.as_ref().and_then(|n| self.images.get(n)) {
                return Some(img);
            }
        }
        if let Some(img) = e.states.iter().find(|n| n.ends_with("normal")).and_then(|n| self.images.get(n)) {
            return Some(img);
        }
        if let Some(img) = e.image.as_ref().and_then(|n| self.images.get(n)) {
            return Some(img);
        }
        e.states
            .iter()
            .find(|n| n.ends_with("normal"))
            .and_then(|n| self.images.get(n))
            .or_else(|| self.images.get(&e.name))
            .or_else(|| e.states.first().and_then(|n| self.images.get(n)))
    }

    /// The file's largest picture (e.g. the splash art of splashscreen.dat, which has no canvas).
    pub fn largest_image(&self) -> Option<&Arc<Image>> {
        self.images.values().max_by_key(|i| i.w * i.h)
    }

    /// The root element: id 0 when it owns an eset (timepalette.dat lists "time controls"
    /// first), else the first element.
    pub fn root(&self) -> Option<usize> {
        if self.elements.is_empty() {
            return None;
        }
        Some(self.elements.iter().position(|e| e.id == 0 && self.esets.contains_key(&e.name)).unwrap_or(0))
    }

    /// Every shown element instance in the order Axiom draws them, placed for a root of w×h
    /// (CElement::RenderAnalysis 0x1004B9B0): children sorted by eset priority (MSVCRT qsort), those
    /// below the parent's own priority first, then the parent, then the rest; an element that
    /// is not Visible (kind bit 0) or does not want Render (mask 0x10000) is left out with
    /// everything inside it. Then by image layer, list order within a layer
    /// (CHoElement::RenderRasterizeRange 0x10051D30).
    pub fn tree(&self, w: i32, h: i32) -> Vec<Placed> {
        let mut out = Vec::new();
        if let Some(r) = self.root() {
            self.walk(r, Rect { top: 0, left: 0, bottom: h, right: w }, 0, &mut out);
        }
        out.sort_by_key(|p| self.elements[p.elem].layer);
        out
    }

    fn walk(&self, i: usize, at: Rect, depth: u32, out: &mut Vec<Placed>) {
        let e = &self.elements[i];
        if depth > 16 || e.kind & 1 == 0 || e.flags & 0x10000 == 0 {
            return;
        }
        let kids: Vec<(i32, usize)> = if crate::envflag::flag("REBORN_UI_STABLESORT") {
            let mut kids: Vec<(i32, usize)> = self
                .esets
                .get(&e.name)
                .into_iter()
                .flatten()
                .filter(|c| c.create)
                .filter_map(|c| self.elements.iter().position(|x| x.name == c.name).map(|k| (c.priority, k)))
                .collect();
            kids.sort_by_key(|k| k.0);
            kids
        } else {
            // Axiom keeps the children in an array of 32-byte entries sorted by qsort with the
            // comparator 0x10092c90 (a.priority - b.priority), re-sorted when a priority changes
            // (0x1002d330: dirty byte +0x14, array [+0x10], count [+0x28]). qsort is not stable:
            // equal priorities come out in the order MSVCRT's quicksort leaves them (msvc_qsort).
            // Fixes the Create palette's spotlight / square spotlight overlap (column 891 of the
            // wireframe captures): pixels more than 3 off 12 fewer in each of the seven scenes, no
            // other change (sorting the eset's entries without Create gives the same).
            // REBORN_UI_STABLESORT: a stable sort, file order for equal priorities, as before.
            let mut kids: Vec<(i32, usize)> = self
                .esets
                .get(&e.name)
                .into_iter()
                .flatten()
                .filter(|c| c.create)
                .filter_map(|c| self.elements.iter().position(|x| x.name == c.name).map(|k| (c.priority, k)))
                .collect();
            msvc_qsort(&mut kids, |a, b| a.0 - b.0);
            kids
        };
        // How much wider the parent is than it was designed (the stretched time guide).
        let grow = at.width() - e.rect.width();
        let child = |k: usize, out: &mut Vec<Placed>| {
            let c = &self.elements[k];
            let mut r = place(c, at.width(), at.height());
            // A tiled filler (imel AutoTile, bit 16) with no size option of its own widens with
            // its parent: "guide back fill" covers the gap between the guide's pinned left and
            // right ends on the original (open-calypsospacebase.png). Inferred from the capture;
            // the code that sizes it has not been read.
            if c.opts & 0x01 == 0 && c.imel.is_some_and(|(_, f)| f & 0x10000 != 0) && grow > 0 {
                r.right += grow;
            }
            let abs = match self.overrides.get(&c.name) {
                Some(&o) => o,
                None => Rect { top: at.top + r.top, left: at.left + r.left, bottom: at.top + r.bottom, right: at.left + r.right },
            };
            self.walk(k, abs, depth + 1, out);
        };
        for &(_, k) in kids.iter().filter(|k| k.0 < e.priority) {
            child(k, out);
        }
        out.push(Placed { elem: i, rect: at });
        for &(_, k) in kids.iter().filter(|k| k.0 >= e.priority) {
            child(k, out);
        }
    }

    /// The palette's size: its canvas, else the root element's rectangle.
    pub fn size(&self) -> Option<(usize, usize)> {
        let root = self.elements.first()?;
        let (cw, ch) = if self.canvas.0 > 0 && self.canvas.1 > 0 { self.canvas } else { (root.rect.width(), root.rect.height()) };
        Some((cw.max(1) as usize, ch.max(1) as usize))
    }

    /// Draw the palette straight onto a screen buffer at (x, y), clipped to its canvas. Axiom
    /// renders every element into the offscreen that already holds what is behind the palette
    /// (CHoElement::RenderRasterizeRange 0x10051D30) and then copies it out unblended, so the
    /// blend's rounding acts on the real backdrop, not on a transparent layer.
    pub fn compose_onto(&self, dst: &mut [[u8; 4]], dw: usize, dh: usize, x: i32, y: i32) {
        let Some((w, h)) = self.size() else { return };
        self.compose_onto_sized(dst, dw, dh, x, y, w, h)
    }

    /// compose_onto with the root sized w×h (the time palette stretches with the view area).
    #[allow(clippy::too_many_arguments)]
    pub fn compose_onto_sized(&self, dst: &mut [[u8; 4]], dw: usize, dh: usize, x: i32, y: i32, w: usize, h: usize) {
        let mut px = vec![[0u8, 0, 0, 0]; w * h];
        for py in 0..h {
            for qx in 0..w {
                let (sx, sy) = (x + qx as i32, y + py as i32);
                if sx >= 0 && sy >= 0 && (sx as usize) < dw && (sy as usize) < dh {
                    px[py * w + qx] = dst[sy as usize * dw + sx as usize];
                }
            }
        }
        let Some(img) = self.compose_over(px, w, h) else { return };
        for py in 0..h {
            for qx in 0..w {
                let (sx, sy) = (x + qx as i32, y + py as i32);
                if sx >= 0 && sy >= 0 && (sx as usize) < dw && (sy as usize) < dh {
                    dst[sy as usize * dw + sx as usize] = img.px[py * w + qx];
                }
            }
        }
    }

    /// Compose the palette (element 0 is the whole palette) into RGBA pixels.
    pub fn compose(&self) -> Option<Image> {
        let (w, h) = self.size()?;
        self.compose_over(vec![[0u8, 0, 0, 0]; w * h], w, h)
    }

    fn compose_over(&self, mut px: Vec<[u8; 4]>, w: usize, h: usize) -> Option<Image> {
        let root = &self.elements[self.root()?];
        // A palette whose background is not an element of its own (create, edit, sky & fog) has
        // an image named after it: "create palette background", "sky&fog background".
        let stem = root.name.trim_end_matches(" root").trim_end_matches(" palette");
        for n in [format!("{} background", root.name), format!("{stem} palette background"), format!("{stem} background")] {
            if self.elements.iter().all(|e| e.name != n) {
                if let Some(img) = self.images.get(&n) {
                    blit_exact255(&mut px, w, h, img, 0, 0);
                    break;
                }
            }
        }
        // The element tree from the esets (REBORN_UI_FLAT: the earlier flat file-order drawing).
        if !self.esets.is_empty() && !crate::envflag::flag("REBORN_UI_FLAT") {
            for p in self.tree(w as i32, h as i32) {
                let e = &self.elements[p.elem];
                // Only image elements draw a picture; containers and text elements have no imel.
                // Tab labels ("edit text") are shown by the palette's code only while the cursor
                // is over the tab; at rest the label is part of the background (measured,
                // workdata/ui/open-*.png and st-hover-edit.png).
                if e.imel.is_none() || e.name.ends_with(" text") {
                    continue;
                }
                let Some(img) = self.element_image(e, 0) else { continue };
                let (k, use_alpha) = e.blend();
                let k = if self.lit == Some(p.elem) { 256 } else { k };
                if k == 0 {
                    continue;
                }
                // AutoTile (imel flags bit 16): the image repeats over the element's rectangle
                // ("guide back fill" is 1×17 and fills the stretched guide).
                if e.imel.is_some_and(|(_, f)| f & 0x10000 != 0) && img.w > 0 && img.h > 0 {
                    let r = p.rect;
                    let mut tile = Image { w: r.width().max(0) as usize, h: r.height().max(0) as usize, px: Vec::new() };
                    tile.px = (0..tile.w * tile.h).map(|i| img.px[(i / tile.w.max(1)) % img.h * img.w + (i % tile.w.max(1)) % img.w]).collect();
                    // The tiled blend (BlendTiledScaledAlphaIVs) has not been read; at full
                    // weight it copies exactly at alpha 255 on the original (the stretched guide
                    // fill shows 136 where the packed blend would give 135). REBORN_TILE_PACKED
                    // uses the packed rule instead.
                    if k >= 256 && use_alpha && !crate::envflag::flag("REBORN_TILE_PACKED") {
                        blit_exact255(&mut px, w, h, &tile, r.left, r.top);
                    } else {
                        blit_k(&mut px, w, h, &tile, r.left, r.top, k, use_alpha);
                    }
                    continue;
                }
                blit_k(&mut px, w, h, img, p.rect.left, p.rect.top, k, use_alpha);
            }
            return Some(Image { w, h, px });
        }
        for e in self.draw_order() {
            // Pop-up items (kind 0x100e) are laid out in their own menu, not on the palette.
            if e.kind & 0xf == 0xe {
                continue;
            }
            // Tab labels ("edit text") only show while the cursor is over them; the resting
            // label is part of the background. The pop-up arrows rest at about 15 % (measured
            // on the original: 50 over 183 shows 163, 40 over 181 shows 160, 55 over 185 shows 166).
            if e.name.ends_with(" text") {
                continue;
            }
            let img = if e.name.ends_with(" plopup") { self.images.get("plopup menu") } else { self.element_image(e, 0) };
            let Some(img) = img else { continue };
            // Weight and copy-or-blend from the element's imel record (CImElement::Render
            // 0x1007C1B7): the plopups are 0.15 with UseAlpha, the camera XZ control has no
            // UseAlpha and is copied whole. REBORN_BLEND_LEGACY keeps the earlier measured fit.
            if crate::envflag::flag("REBORN_BLEND_LEGACY") {
                let k = if e.name.ends_with(" plopup") { 37 * 256 / 255 } else if e.name == "camera XZ control" { OPAQUE } else { 256 };
                blit_alpha(&mut px, w, h, img, e.rect.left, e.rect.top, k);
            } else {
                let (k, use_alpha) = e.blend();
                blit_k(&mut px, w, h, img, e.rect.left, e.rect.top, k, use_alpha);
            }
        }
        Some(Image { w, h, px })
    }

    /// Elements after the root in the order they are painted. File order, except the camera XZ
    /// control, which the original paints before the YZ and XY controls that overlap its top
    /// edge (their arrows show in front of it; workdata/ui/pcomp.py on the control palette).
    fn draw_order(&self) -> Vec<&Element> {
        let mut v: Vec<&Element> = self.elements.iter().skip(1).collect();
        if let (Some(xz), Some(yz)) = (v.iter().position(|e| e.name == "camera XZ control"), v.iter().position(|e| e.name == "camera YZ control")) {
            if xz > yz {
                let e = v.remove(xz);
                v.insert(yz, e);
            }
        }
        v
    }
}

/// An element's rectangle in its parent's frame (0, 0, pw, ph), as CElement::EvaluateLocation
/// (0x10043140) computes it from the stored rect and the positioning options: 0x01/0x02 width /
/// height = scale × parent; 0x04 (0x08) left (top) = pos × parent, 0x10 (0x20) also minus
/// pos × own size; pins 0x40 top, 0x80 left, 0x100 bottom, 0x200 right; 0x400/0x800 centre
/// (halves truncated). Fractions convert with truncation (_ftol). 0x1000/0x2000 are not used by
/// any palette seen.
pub fn place(e: &Element, pw: i32, ph: i32) -> Rect {
    let o = e.opts;
    if o == 0 {
        return e.rect;
    }
    let Rect { mut top, mut left, mut bottom, mut right } = e.rect;
    let (wf, hf) = (pw as f32, ph as f32);
    if o & 0x01 != 0 {
        right = left + (e.scale[0] * wf) as i32;
    }
    if o & 0x02 != 0 {
        bottom = top + (e.scale[1] * hf) as i32;
    }
    if o & 0x14 != 0 {
        let w = right - left;
        left = (wf * e.pos[0]) as i32;
        if o & 0x10 != 0 {
            left -= (w as f32 * e.pos[0]) as i32;
        }
        right = left + w;
    }
    if o & 0x28 != 0 {
        let h = bottom - top;
        top = (hf * e.pos[1]) as i32;
        if o & 0x20 != 0 {
            top -= (h as f32 * e.pos[1]) as i32;
        }
        bottom = top + h;
    }
    if o & 0x40 != 0 {
        (top, bottom) = (0, bottom - top);
    }
    if o & 0x80 != 0 {
        (left, right) = (0, right - left);
    }
    if o & 0x100 != 0 {
        (top, bottom) = (ph - (bottom - top), ph);
    }
    if o & 0x200 != 0 {
        (left, right) = (pw - (right - left), pw);
    }
    if o & 0x400 != 0 {
        let w = right - left;
        left = pw / 2 - w / 2;
        right = left + w;
    }
    if o & 0x800 != 0 {
        let h = bottom - top;
        top = ph / 2 - h / 2;
        bottom = top + h;
    }
    Rect { top, left, bottom, right }
}

/// Alpha-blend `img` onto an RGBA buffer at (x, y).
pub fn blit(dst: &mut [[u8; 4]], w: usize, h: usize, img: &Image, x: i32, y: i32) {
    blit_alpha(dst, w, h, img, x, y, 256)
}

/// Lay window art down the way Axiom draws a window's own background: a plain copy of its colour
/// (BlendIVs at weight 256), whatever the art's alpha. Blending it with alpha 255 instead gives
/// d + (s - d) * 255 / 256, a level or two toward whatever was underneath; real Bryce shows the
/// art's own values (Deep Texture Editor, real/dte3: art 96 shows as 96, the blend gave 94).
/// REBORN_BLENDBG blends with alpha as before.
pub fn copy_art(dst: &mut [[u8; 4]], w: usize, h: usize, img: &Image, x: i32, y: i32) {
    if crate::envflag::flag("REBORN_BLENDBG") {
        let o = Image { w: img.w, h: img.h, px: img.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() };
        blit(dst, w, h, &o, x, y);
    } else {
        blit_k(dst, w, h, img, x, y, OPAQUE, false);
    }
}

/// `blit_alpha` opacity that ignores the image's alpha plane and copies every pixel.
pub const OPAQUE: u32 = u32::MAX;

/// The element weight Axiom derives from an imel opacity (0x1007BAD5): (int)(opacity*256 + 0.5).
pub fn opacity_weight(opacity: f32) -> u32 {
    (opacity.clamp(0.0, 1.0) * 256.0 + 0.5) as u32
}

/// Blend `img` with element weight `k` (256 = the element at full opacity; OPAQUE copies and
/// ignores the alpha plane, as Axiom does for imels without UseAlpha).
///
/// Axiom's BlendScaledAlphaIVs (0x10067DA0, docs/re-notes/ui-blit.md): a = (srcA * k) >> 8 and
/// each channel d + floor((s - d) * a / 256), with no 255 -> 256 remap. Each clipped row is done
/// four pixels at a time by a packed helper (0x10068060); only the last 1-4 pixels go through
/// Blend255_ (0x10005A20), which copies exactly at a = 255.
/// REBORN_BLEND_LEGACY keeps the earlier fit (a stretched to 0..=256 everywhere).
pub fn blit_alpha(dst: &mut [[u8; 4]], w: usize, h: usize, img: &Image, x: i32, y: i32, k: u32) {
    blit_k(dst, w, h, img, x, y, k, true)
}

/// Draw `img` the way an imel draws itself: with UseAlpha, BlendScaledAlphaIVs (see
/// blit_alpha); without, BlendIVs (0x100671E0): weight 256 copies the colour exactly and any
/// other weight blends every pixel by k / 256, the alpha plane ignored.
#[allow(clippy::too_many_arguments)]
pub fn blit_k(dst: &mut [[u8; 4]], w: usize, h: usize, img: &Image, x: i32, y: i32, k: u32, use_alpha: bool) {
    blit_inner(dst, w, h, img, x, y, k, use_alpha, false)
}

/// Blend that copies exactly wherever alpha is 255 (Blend255_ 0x10005A20 for every pixel). The
/// palette background, which is the canvas's own picture and not an element, comes out this way
/// on the original: "create palette background" over the grey 106 backdrop shows 219 where the
/// image is 219, not the 218 the packed helper would give (workdata/ui/open-calypsospacebase.png).
pub fn blit_exact255(dst: &mut [[u8; 4]], w: usize, h: usize, img: &Image, x: i32, y: i32) {
    blit_inner(dst, w, h, img, x, y, 256, true, true)
}

#[allow(clippy::too_many_arguments)]
fn blit_inner(dst: &mut [[u8; 4]], w: usize, h: usize, img: &Image, x: i32, y: i32, k: u32, use_alpha: bool, exact_all: bool) {
    let legacy = crate::envflag::flag("REBORN_BLEND_LEGACY");
    let k = if !use_alpha && k >= 256 { OPAQUE } else { k };
    let (x0, x1) = (x.max(0), (x + img.w as i32).min(w as i32));
    if x1 <= x0 {
        return;
    }
    let n = (x1 - x0) as usize;
    let tail_from = n - ((n - 1) % 4 + 1);
    for sy in 0..img.h {
        let dy = y + sy as i32;
        if dy < 0 || dy >= h as i32 {
            continue;
        }
        for (i, dx) in (x0..x1).enumerate() {
            let sx = (dx - x) as usize;
            let s = img.px[sy * img.w + sx];
            let d = &mut dst[dy as usize * w + dx as usize];
            let a = if k == OPAQUE {
                256
            } else if !use_alpha {
                k as i32
            } else if legacy {
                if k >= 256 { s[3] as i32 + (s[3] as i32 >> 7) } else { s[3] as i32 * k as i32 / 256 }
            } else {
                let a = (s[3] as i32 * k.min(256) as i32) >> 8;
                if a == 255 && (exact_all || i >= tail_from) { 256 } else { a }
            };
            for c in 0..3 {
                d[c] = (d[c] as i32 + (((s[c] as i32 - d[c] as i32) * a) >> 8)) as u8;
            }
            d[3] = d[3].max(s[3]);
        }
    }
}

/// One menu item from menus.dat: 40-byte records with a 32-byte name, flags, key equivalent,
/// modifier byte and a four-character command code ("rndr", "quit", "sepr" for separators).
#[derive(Clone, Debug)]
pub struct MenuItem {
    pub name: String,
    pub key: char,
    /// Bytes 34–35, big-endian. Read the way Bryce 3D.exe builds its menu text (code at
    /// 0x4fc8c6): 0x02 greyed, 0x10 has a key equivalent, 0x20 "Ctrl+", 0x40 or 0x80 "Alt+",
    /// 0x100 "Shift+"; the key is byte 33 upper-cased.
    pub flags: u16,
    pub command: String,
}

impl MenuItem {
    /// (ctrl, alt, shift, key) when the item has a key equivalent.
    pub fn shortcut(&self) -> Option<(bool, bool, bool, char)> {
        let f = self.flags;
        (f & 0x10 != 0 && self.key.is_ascii_graphic()).then(|| (f & 0x20 != 0, f & 0xc0 != 0, f & 0x100 != 0, self.key.to_ascii_uppercase()))
    }

    /// The accelerator text the original shows ("Ctrl+Alt+N").
    pub fn shortcut_text(&self) -> String {
        let Some((c, a, s, k)) = self.shortcut() else { return String::new() };
        format!("{}{}{}{k}", if c { "Ctrl+" } else { "" }, if a { "Alt+" } else { "" }, if s { "Shift+" } else { "" })
    }
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub id: u32,
    pub title: String,
    pub items: Vec<MenuItem>,
}

/// The raw "elem" records of a .dat file by name (for the examples).
pub fn element_records(path: &std::path::Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let c = Composite::parse(std::fs::read(path).map_err(|e| e.to_string())?)?;
    Ok(records(&c, "elem").into_iter().map(|(_, n, _, d)| (n, d.to_vec())).collect())
}

/// A UI file's records of one class ("fost", "txel", "ixtx", ...) as stored, by name.
pub fn raw_records(path: &std::path::Path, class: &str) -> Vec<(String, Vec<u8>)> {
    let c = std::fs::read(path).ok().and_then(|b| Composite::parse(b).ok());
    c.map_or(Vec::new(), |c| records(&c, class).into_iter().map(|(_, n, _, d)| (n, d.to_vec())).collect())
}

/// Read the menu bar from Data/menus.dat (ids below 100; the 1xx copies are the Mac variants).
pub fn load_menus(path: &std::path::Path) -> Result<Vec<Menu>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let c = Composite::parse(bytes)?;
    let mut menus: Vec<Menu> = records(&c, "menu")
        .into_iter()
        .filter(|(id, _, _, _)| *id < 100)
        .map(|(id, title, _, d)| {
            let items = d
                .chunks_exact(40)
                .map(|it| MenuItem {
                    name: cstr(&it[..32]),
                    key: (it[33] as char),
                    flags: u16::from_be_bytes([it[34], it[35]]),
                    command: String::from_utf8_lossy(&it[36..40]).into_owned(),
                })
                .collect();
            Menu { id, title, items }
        })
        .collect();
    menus.sort_by_key(|m| m.id);
    Ok(menus)
}

/// MSVCRT's qsort (the VC 4-6 CRT qsort.c that msvcrt.dll ships): quicksort on the middle element
/// swapped to the front, sub-arrays of 8 or fewer by a selection sort that moves the largest
/// (first found) to the end. Not stable; Axiom's child lists rely on its order for equal keys.
pub fn msvc_qsort<T>(v: &mut [T], cmp: impl Fn(&T, &T) -> i32) {
    fn shortsort<T>(v: &mut [T], lo: usize, mut hi: usize, cmp: &impl Fn(&T, &T) -> i32) {
        while hi > lo {
            let mut max = lo;
            for p in lo + 1..=hi {
                if cmp(&v[p], &v[max]) > 0 {
                    max = p;
                }
            }
            v.swap(max, hi);
            hi -= 1;
        }
    }
    if v.len() < 2 {
        return;
    }
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let (mut lo, mut hi) = (0usize, v.len() - 1);
    loop {
        let size = hi - lo + 1;
        if size <= 8 {
            shortsort(v, lo, hi, &cmp);
        } else {
            let mid = lo + size / 2;
            v.swap(mid, lo);
            let (mut loguy, mut higuy) = (lo, hi + 1);
            loop {
                loop {
                    loguy += 1;
                    if !(loguy <= hi && cmp(&v[loguy], &v[lo]) <= 0) {
                        break;
                    }
                }
                loop {
                    higuy -= 1;
                    if !(higuy > lo && cmp(&v[higuy], &v[lo]) >= 0) {
                        break;
                    }
                }
                if higuy < loguy {
                    break;
                }
                v.swap(loguy, higuy);
            }
            v.swap(lo, higuy);
            // Recurse into the smaller part first, the larger one is pushed (as qsort.c).
            if higuy as isize - 1 - lo as isize >= hi as isize - loguy as isize {
                if lo + 1 < higuy {
                    stack.push((lo, higuy - 1));
                }
                if loguy < hi {
                    lo = loguy;
                    continue;
                }
            } else {
                if loguy < hi {
                    stack.push((loguy, hi));
                }
                if lo + 1 < higuy {
                    hi = higuy - 1;
                    continue;
                }
            }
        }
        match stack.pop() {
            Some((l, h)) => {
                lo = l;
                hi = h;
            }
            None => break,
        }
    }
}
