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
}

/// A decoded resource file.
pub struct UiFile {
    /// Canvas size (from the "canv" record: height at 0x20, width at 0x24).
    pub canvas: (i32, i32),
    pub elements: Vec<Element>,
    pub images: HashMap<String, Arc<Image>>,
    pub images_by_id: HashMap<u32, Arc<Image>>,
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
        UiFile { canvas: (0, 0), elements: Vec::new(), images: HashMap::new(), images_by_id: HashMap::new() }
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
        let elements = records(&c, "elem")
            .into_iter()
            .filter(|(_, _, _, d)| d.len() >= 0x1d8)
            .map(|(id, name, _, d)| {
                let r = |o| be32(d, o) as i32;
                Element {
                    id,
                    name,
                    rect: Rect { top: r(0x180), left: r(0x184), bottom: r(0x188), right: r(0x18c) },
                    flags: be32(d, 0x1cc),
                    kind: be32(d, 0x1d4),
                    states: ixim.get(&id).cloned().unwrap_or_default(),
                }
            })
            .collect();
        let canvas = records(&c, "canv")
            .first()
            .filter(|(_, _, _, d)| d.len() >= 0x28)
            .map(|(_, _, _, d)| (be32(d, 0x24) as i32, be32(d, 0x20) as i32))
            .unwrap_or((0, 0));
        Ok(UiFile { canvas, elements, images, images_by_id })
    }

    /// The image an element shows in state `state` (0 = normal): its ixim state image, else an
    /// image with the element's own name.
    pub fn element_image(&self, e: &Element, state: usize) -> Option<&Arc<Image>> {
        if state > 0 {
            if let Some(img) = e.states.get(state).and_then(|n| self.images.get(n)) {
                return Some(img);
            }
        }
        // Resting look: a "... normal" state, else the element's own image, else the first state.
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

    /// Compose the palette (element 0 is the whole palette) into RGBA pixels.
    pub fn compose(&self) -> Option<Image> {
        let root = self.elements.first()?;
        let (cw, ch) = if self.canvas.0 > 0 && self.canvas.1 > 0 { self.canvas } else { (root.rect.width(), root.rect.height()) };
        let (w, h) = (cw.max(1) as usize, ch.max(1) as usize);
        let mut px = vec![[0u8, 0, 0, 0]; w * h];
        // A palette whose background is not an element of its own (create, edit, sky & fog) has
        // an image named after it: "create palette background", "sky&fog background".
        let stem = root.name.trim_end_matches(" root").trim_end_matches(" palette");
        for n in [format!("{} background", root.name), format!("{stem} palette background"), format!("{stem} background")] {
            if self.elements.iter().all(|e| e.name != n) {
                if let Some(img) = self.images.get(&n) {
                    blit(&mut px, w, h, img, 0, 0);
                    break;
                }
            }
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
            if e.name.ends_with(" plopup") {
                if let Some(img) = self.images.get("plopup menu") {
                    blit_alpha(&mut px, w, h, img, e.rect.left, e.rect.top, 37);
                }
                continue;
            }
            let Some(img) = self.element_image(e, 0) else { continue };
            if e.name == "camera XZ control" {
                // Copied whole (its alpha plane is not an opacity: the cross itself is 1..3).
                blit_alpha(&mut px, w, h, img, e.rect.left, e.rect.top, OPAQUE);
            } else {
                blit(&mut px, w, h, img, e.rect.left, e.rect.top);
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

/// Alpha-blend `img` onto an RGBA buffer at (x, y).
pub fn blit(dst: &mut [[u8; 4]], w: usize, h: usize, img: &Image, x: i32, y: i32) {
    blit_alpha(dst, w, h, img, x, y, 255)
}

/// `blit_alpha` opacity that ignores the image's alpha plane and copies every pixel.
pub const OPAQUE: u32 = u32::MAX;

/// Blend `img` at an overall opacity (255 = the image's own alpha). The blend is
/// dst + ((src - dst) * a >> 8) with a stretched to 0..=256, so alpha 255 copies the source
/// exactly (camera XY control over the XZ control on the original: 180 over 175 shows 180).
pub fn blit_alpha(dst: &mut [[u8; 4]], w: usize, h: usize, img: &Image, x: i32, y: i32, opacity: u32) {
    for sy in 0..img.h {
        let dy = y + sy as i32;
        if dy < 0 || dy >= h as i32 {
            continue;
        }
        for sx in 0..img.w {
            let dx = x + sx as i32;
            if dx < 0 || dx >= w as i32 {
                continue;
            }
            let s = img.px[sy * img.w + sx];
            let d = &mut dst[dy as usize * w + dx as usize];
            let a = match opacity {
                OPAQUE => 256,
                255.. => s[3] as i32 + (s[3] as i32 >> 7),
                _ => s[3] as i32 * opacity as i32 / 255,
            };
            for k in 0..3 {
                d[k] = (d[k] as i32 + (((s[k] as i32 - d[k] as i32) * a) >> 8)) as u8;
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
    pub command: String,
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub id: u32,
    pub title: String,
    pub items: Vec<MenuItem>,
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
                    command: String::from_utf8_lossy(&it[36..40]).into_owned(),
                })
                .collect();
            Menu { id, title, items }
        })
        .collect();
    menus.sort_by_key(|m| m.id);
    Ok(menus)
}
