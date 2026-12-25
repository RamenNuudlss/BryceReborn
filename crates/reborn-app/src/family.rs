//! Family dialog (the selection's family chiclet): 25 colour swatches, one per family. Art and
//! layout come from Data/editfamily.dat at runtime.

use crate::attrs::FText;
use crate::matlab::LabResult;
use reborn_core::picture::Image;
use reborn_core::ui::{blit, UiFile};

pub const W: i32 = 129;
pub const H: i32 = 167;

/// The 25 family colours, row by row, as real Bryce 3D shows them in this dialog (duck scene, new
/// ellipsoid, family chiclet clicked; each swatch is one flat colour). Family 0 is the default grey
/// every new object gets (record word 0x1e0 0x555555).
pub const COLOURS: [[u8; 3]; 25] = [
    [85, 85, 85], [31, 253, 244], [217, 31, 255], [252, 239, 7], [252, 252, 252],
    [220, 162, 208], [167, 170, 222], [156, 218, 207], [202, 208, 132], [213, 187, 144],
    [166, 61, 161], [70, 71, 181], [62, 167, 149], [95, 185, 74], [167, 115, 62],
    [254, 23, 121], [0, 11, 244], [0, 79, 134], [76, 255, 39], [252, 136, 7],
    [126, 0, 57], [0, 8, 102], [0, 102, 83], [54, 21, 0], [54, 21, 0],
];

pub struct Family {
    ui: UiFile,
    /// OK or Cancel, while the button is held.
    pub held: Option<crate::form::Held>,
    background: Image,
    /// Chosen family, 0..25.
    pub pick: usize,
    /// The 25 colours as edited in this dialog (the colour slot recolours the chosen family).
    pub colours: [[u8; 3]; 25],
    /// Data/colorpicker.dat's "color picker image" (None: the slot does nothing).
    picker: Option<Image>,
    /// The colour slot held down: the cursor (dialog coordinates) and the colour under it, read
    /// off the drawn screen (real/famd: held over the swatches, the slot shows the swatch's colour).
    picking: Option<(i32, i32)>,
    seen: std::cell::Cell<Option<[u8; 3]>>,
}

impl Family {
    /// `colour`: the selection's present family colour (None: the default family).
    pub fn open(bryce: &std::path::Path, colour: Option<[u8; 3]>) -> Option<Family> {
        let ui = UiFile::load(&bryce.join("Data").join("editfamily.dat")).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        let mut bg = Image { w: W as usize, h: H as usize, px: vec![[255, 255, 255, 255]; (W * H) as usize] };
        for n in ["family title", "family background", "family color bar"] {
            let Some(e) = ui.elements.iter().find(|e| e.name == n) else { continue };
            if let Some(i) = ui.images.get(n) {
                reborn_core::ui::copy_art(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top);
            }
        }
        for (n, e) in [("cancel normal", "cancel"), ("ok normal", "ok")] {
            if let (Some(i), Some(e)) = (ui.images.get(n), ui.elements.iter().find(|x| x.name == e)) {
                blit(&mut bg.px, bg.w, bg.h, i, e.rect.left, e.rect.top);
            }
        }
        // The nearest family to the object's colour (an imported colour may be none of the 25).
        let pick = colour.map_or(0, |c| {
            let d = |f: &[u8; 3]| (0..3).map(|k| (f[k] as i32 - c[k] as i32).pow(2)).sum::<i32>();
            (0..25).min_by_key(|&k| d(&COLOURS[k])).unwrap_or(0)
        });
        // REBORN_FAMILY_NOPICKER: the colour slot does nothing, as before.
        let picker = if reborn_core::envflag::flag("REBORN_FAMILY_NOPICKER") {
            None
        } else {
            UiFile::load(&bryce.join("Data").join("colorpicker.dat")).ok().and_then(|p| p.images.get("color picker image").map(|i| i.as_ref().clone()))
        };
        Some(Family { ui, background: bg, pick, colours: COLOURS, picker, picking: None, seen: Default::default(), held: None })
    }

    fn rect(&self, name: &str) -> Option<(i32, i32, i32, i32)> {
        self.ui.elements.iter().find(|e| e.name == name).map(|e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    /// The name the status line shows: "Default Family" for family 0, "Family N" (N = index + 1)
    /// for the others (real/fama and real/famb: every swatch clicked in turn, labels 2-25).
    pub fn name(&self) -> String {
        if self.pick == 0 { "Default Family".into() } else { format!("Family {}", self.pick + 1) }
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, ftext: FText) {
        reborn_core::ui::copy_art(px, w, h, &self.background, ox, oy);
        if let Some(n) = self.held.as_ref().filter(|h| h.on).map(|h| h.name.as_str()) {
            if let (Some(r), Some(i)) = (self.rect(n), crate::form::lit(&self.ui, n)) {
                blit(px, w, h, i, ox + r.0, oy + r.1);
            }
        }
        let fill = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), c: [u8; 3]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = [c[0], c[1], c[2], 255];
                }
            }
        };
        for (k, c) in self.colours.iter().enumerate() {
            // Each swatch is its element's rectangle: a one-pixel outline, black, or red on the chosen
            // family, around the colour (real: family 0 red-edged, 16 x 14 of colour inside 18 x 16).
            if let Some(r) = self.rect(&format!("family {k}")) {
                fill(px, r, if k == self.pick { [255, 0, 0] } else { [0, 0, 0] });
                fill(px, (r.0 + 1, r.1 + 1, r.2 - 1, r.3 - 1), *c);
            }
        }
        // While the slot is held, the colour under the cursor: the picker strip's, or the screen's
        // as drawn so far (the dialog included).
        if let Some((cx, cy)) = self.picking {
            let (sx, sy) = (ox + cx, oy + cy);
            let c = self.sample(cx, cy).or_else(|| (sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h).then(|| {
                let p = px[sy as usize * w + sx as usize];
                [p[0], p[1], p[2]]
            }));
            self.seen.set(c);
        }
        // The colour slot in the bottom bar shows the chosen family; while it is held, its right
        // half shows the colour under the cursor (real/famd: slot 739..768, preview from 754).
        if let Some(r) = self.rect("color picker") {
            fill(px, r, self.colours[self.pick]);
            if let (Some(_), Some(c)) = (self.picking, self.seen.get()) {
                fill(px, ((r.0 + r.2) / 2, r.1, r.2, r.3), c);
            }
        }
        if let Some(r) = self.rect("status text") {
            ftext(px, [ox + r.0, oy + r.1 + 1, ox + r.2, oy + r.3], &self.name(), "helvetica", 8.0, 0xff000000, 0x80);
        }
        if let (Some(_), Some((x0, y0, _, _)), Some(img)) = (self.picking, self.picker_rect(), self.picker.as_ref()) {
            blit(px, w, h, img, ox + x0, oy + y0);
        }
    }

    /// Where the picker strip opens, in dialog coordinates: its left edge on the slot's, its top
    /// 2 px below the slot (real/famd: slot (739, 680)-(769, 691), picker from (739, 693)).
    pub fn picker_rect(&self) -> Option<(i32, i32, i32, i32)> {
        let (r, img) = (self.rect("color picker")?, self.picker.as_ref()?);
        Some((r.0, r.3 + 2, r.0 + img.w as i32, r.3 + 2 + img.h as i32))
    }

    fn sample(&self, x: i32, y: i32) -> Option<[u8; 3]> {
        let ((x0, y0, x1, y1), img) = (self.picker_rect()?, self.picker.as_ref()?);
        if x < x0 || x >= x1 || y < y0 || y >= y1 {
            return None;
        }
        let p = img.px[(y - y0) as usize * img.w + (x - x0) as usize];
        Some([p[0], p[1], p[2]])
    }

    /// The colour slot held: the colour under the cursor previews in the slot.
    pub fn motion(&mut self, x: i32, y: i32) -> LabResult {
        if self.picking.is_none() {
            return LabResult::None;
        }
        self.picking = Some((x, y));
        LabResult::Redraw
    }

    /// Letting go recolours the chosen family with the colour under the cursor (real/famd: let
    /// go over family 2's magenta swatch, family 0's swatch and the slot turn magenta). Off the
    /// picker the colour is the one last read off the screen.
    pub fn release(&mut self, x: i32, y: i32) -> LabResult {
        if self.picking.take().is_none() {
            return LabResult::None;
        }
        if let Some(c) = self.sample(x, y).or(self.seen.take()) {
            self.colours[self.pick] = c;
        }
        LabResult::Redraw
    }

    pub fn is_picking(&self) -> bool {
        self.picking.is_some()
    }

    /// The pointer is on OK or Cancel.
    pub fn over(&self, name: &str, x: i32, y: i32) -> bool {
        self.rect(name).is_some_and(|r| crate::form::within(r, x, y))
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        let inside = |r: Option<(i32, i32, i32, i32)>| r.is_some_and(|r| x >= r.0 && x < r.2 && y >= r.1 && y < r.3);
        if inside(self.rect("ok")) {
            return LabResult::Ok;
        }
        if inside(self.rect("cancel")) {
            return LabResult::Cancel;
        }
        // Pressing the colour slot opens the picker under it (real/famc: a plain click shows
        // nothing, the strip is up only while the button is held, real/famd).
        if self.picker.is_some() && inside(self.rect("color picker")) {
            self.picking = Some((x, y));
            self.seen.set(None);
            return LabResult::Redraw;
        }
        for k in 0..25 {
            if inside(self.rect(&format!("family {k}"))) {
                self.pick = k;
                return LabResult::Redraw;
            }
        }
        LabResult::Redraw
    }
}
