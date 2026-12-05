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
    background: Image,
    /// Chosen family, 0..25.
    pub pick: usize,
}

fn opaque(i: &Image) -> Image {
    Image { w: i.w, h: i.h, px: i.px.iter().map(|p| [p[0], p[1], p[2], 255]).collect() }
}

impl Family {
    /// `colour`: the selection's present family colour (None: the default family).
    pub fn open(bryce: &std::path::Path, colour: Option<[u8; 3]>) -> Option<Family> {
        let ui = UiFile::load(&bryce.join("Data").join("editfamily.dat")).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        let mut bg = Image { w: W as usize, h: H as usize, px: vec![[255, 255, 255, 255]; (W * H) as usize] };
        for n in ["family title", "family background", "family color bar"] {
            let Some(e) = ui.elements.iter().find(|e| e.name == n) else { continue };
            if let Some(i) = ui.images.get(n) {
                blit(&mut bg.px, bg.w, bg.h, &opaque(i), e.rect.left, e.rect.top);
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
        Some(Family { ui, background: bg, pick })
    }

    fn rect(&self, name: &str) -> Option<(i32, i32, i32, i32)> {
        self.ui.elements.iter().find(|e| e.name == name).map(|e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    /// The name the status line shows: "Default Family" for family 0 (real capture); the others
    /// are numbered here, their real names are not captured yet.
    pub fn name(&self) -> String {
        if self.pick == 0 { "Default Family".into() } else { format!("Family {}", self.pick + 1) }
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, ftext: FText) {
        blit(px, w, h, &self.background, ox, oy);
        let mut fill = |r: (i32, i32, i32, i32), c: [u8; 3]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = [c[0], c[1], c[2], 255];
                }
            }
        };
        for (k, c) in COLOURS.iter().enumerate() {
            // Each swatch is its element's rectangle: a one-pixel outline, black, or red on the chosen
            // family, around the colour (real: family 0 red-edged, 16 x 14 of colour inside 18 x 16).
            if let Some(r) = self.rect(&format!("family {k}")) {
                fill(r, if k == self.pick { [255, 0, 0] } else { [0, 0, 0] });
                fill((r.0 + 1, r.1 + 1, r.2 - 1, r.3 - 1), *c);
            }
        }
        // The colour slot in the bottom bar shows the chosen family.
        if let Some(r) = self.rect("color picker") {
            fill(r, COLOURS[self.pick]);
        }
        if let Some(r) = self.rect("status text") {
            ftext(px, [ox + r.0, oy + r.1 + 1, ox + r.2, oy + r.3], &self.name(), "helvetica", 8.0, 0xff000000, 0x80);
        }
    }

    pub fn press(&mut self, x: i32, y: i32) -> LabResult {
        let inside = |r: Option<(i32, i32, i32, i32)>| r.is_some_and(|r| x >= r.0 && x < r.2 && y >= r.1 && y < r.3);
        if inside(self.rect("ok")) {
            return LabResult::Ok;
        }
        if inside(self.rect("cancel")) {
            return LabResult::Cancel;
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
