//! The display strip's tools that work on the view itself (Bryce 3D.exe 0x40ddb0, the strip's
//! dispatcher): the marker pen and the view's background.

use reborn_core::{picture::Image, ui::UiFile};

/// The marker pen (0x40e3d0 opens it, 0x4fb630 its window, 0x4fbdb0 the window's procedure): a
/// see-through window over the whole screen that is drawn on until a key, or a press within the
/// 20 x 20 pixels from the button's top left corner. Real duck: real/ds1. Under Wine its window
/// is black, which is only that system's want of see-through windows.
pub struct Marker {
    /// The button's top left corner.
    button: (i32, i32),
    color: [u8; 3],
    /// Of 40 pixels, the widest pen.
    size: f32,
    w: i32,
    h: i32,
    ink: Vec<Option<[u8; 3]>>,
    last: Option<(i32, i32)>,
    /// The colours and the size bar, up while the right button is.
    strip: bool,
}

/// The swatches, 45 apart (0x4fbdb0's right button).
const INKS: [[u8; 3]; 8] = [[0, 0, 0], [255, 255, 255], [255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0], [0, 255, 255], [255, 0, 255]];
const SLIDER: (i32, i32) = (360, 600);

impl Marker {
    pub fn new(button: (i32, i32), w: usize, h: usize) -> Marker {
        Marker { button, color: INKS[2], size: 0.1, w: w as i32, h: h as i32, ink: vec![None; w * h], last: None, strip: false }
    }

    /// The left button goes down: false when that is the button, which ends it.
    pub fn press(&mut self, x: i32, y: i32) -> bool {
        let (dx, dy) = (x - self.button.0, y - self.button.1);
        if (0..20).contains(&dx) && (0..20).contains(&dy) {
            return false;
        }
        self.last = Some((x, y));
        self.dab(x, y);
        true
    }

    /// The right button goes down or up.
    pub fn palette(&mut self, down: bool, x: i32, y: i32) {
        if down {
            self.strip = true;
            self.last = None;
            self.slide(x, y);
        } else if std::mem::take(&mut self.strip) && (0..15).contains(&y) && x >= 0 && x % 45 < 30 {
            if let Some(c) = INKS.get(x as usize / 45) {
                self.color = *c;
            }
        }
    }

    fn slide(&mut self, x: i32, y: i32) {
        if (0..15).contains(&y) && (SLIDER.0..SLIDER.1).contains(&x) {
            self.size = (x - SLIDER.0).max(1) as f32 / (SLIDER.1 - SLIDER.0) as f32;
        }
    }

    /// The pointer moves; true when something changed.
    pub fn motion(&mut self, x: i32, y: i32) -> bool {
        if self.strip {
            self.slide(x, y);
            return true;
        }
        let Some((ax, ay)) = self.last else { return false };
        self.dab(x, y);
        // The system's wide line: every pixel within 0.55 of the pen's width of the line, a
        // little right of it (22 of the 1026 pixels of real/ds1 s10 are otherwise).
        let d = ((self.size * 40.0) as i32).max(1) as f32;
        let (r, m) = (0.55 * d, d as i32 + 1);
        let (dx, dy) = ((x - ax) as f32, (y - ay) as f32);
        let len = (dx * dx + dy * dy).max(1.0);
        for py in ay.min(y) - m..=ay.max(y) + m {
            for px in ax.min(x) - m..=ax.max(x) + m {
                let (u, v) = (px as f32 - ax as f32 - 0.25, py as f32 - ay as f32 - 0.1);
                let t = ((u * dx + v * dy) / len).clamp(0.0, 1.0);
                if (u - t * dx).powi(2) + (v - t * dy).powi(2) <= r * r && (0..self.w).contains(&px) && (0..self.h).contains(&py) {
                    self.ink[(py * self.w + px) as usize] = Some(self.color);
                }
            }
        }
        self.last = Some((x, y));
        true
    }

    /// The left button goes up; false when no line was being drawn (the click that opened this).
    pub fn lift(&mut self) -> bool {
        self.last.take().is_some()
    }

    /// The round pen at one place: at 4 pixels a square without its corners, from 2 before the
    /// point to 1 past it (real/ds1).
    fn dab(&mut self, x: i32, y: i32) {
        let d = ((self.size * 40.0) as i32).max(1);
        let c = d as f32 / 2.0;
        for j in 0..d {
            for i in 0..d {
                let (u, v) = (i as f32 + 0.5 - c, j as f32 + 0.5 - c);
                let (px, py) = (x - d / 2 + i, y - d / 2 + j);
                if u * u + v * v <= c * c && (0..self.w).contains(&px) && (0..self.h).contains(&py) {
                    self.ink[(py * self.w + px) as usize] = Some(self.color);
                }
            }
        }
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize) {
        if (w as i32, h as i32) == (self.w, self.h) {
            for (p, c) in px.iter_mut().zip(&self.ink) {
                if let Some(c) = c {
                    *p = [c[0], c[1], c[2], 255];
                }
            }
        }
        if !self.strip {
            return;
        }
        let mut put = |x: i32, y: i32, c: [u8; 3]| {
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                px[y as usize * w + x as usize] = [c[0], c[1], c[2], 255];
            }
        };
        (0..22).for_each(|y| (0..w as i32).for_each(|x| put(x, y, [0; 3])));
        // A white line round each, corners turned with an ellipse 15 across.
        let inside = |x: i32, y: i32, a: i32| {
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            let (r, a) = (7.5 - a as f32, a as f32);
            let (cx, cy) = (x.clamp(7.5, 22.5), 7.5f32);
            x > a && x < 30.0 - a && (x - cx).powi(2) + (y - cy).powi(2) <= r * r
        };
        for (k, c) in INKS.iter().enumerate() {
            for y in 0..15 {
                for x in 0..30 {
                    if inside(x, y, 0) {
                        put(k as i32 * 45 + x, y, if inside(x, y, 1) { *c } else { [255; 3] });
                    }
                }
            }
        }
        let full = SLIDER.0 + ((SLIDER.1 - SLIDER.0) as f32 * self.size) as i32;
        for y in 0..15 {
            for x in SLIDER.0..SLIDER.1 {
                let edge = y == 0 || y == 14 || x == SLIDER.0 || x == SLIDER.1 - 1;
                put(x, y, if edge { [255; 3] } else if x < full { [128; 3] } else { [0; 3] });
            }
        }
    }
}

/// The background selector's menu (displaypalette.dat menu 200; real/ds3), "-" its line. The
/// first nine are Ctrl+Alt+1 to 9 as well (0x40c740).
pub const PAPERS: [&str; 12] = ["Paper", "Streak Paper", "Gray", "Black", "Grid", "Legal Pad", "White", "Paper Grid", "Grain", "-", "Select Color...", "No Texture"];

/// The picture behind a choice, tiled from the view's corner: docwindow.dat's, or one flat pixel
/// (0x40e1b0). None: not one of them.
pub fn paper(docwin: Option<&UiFile>, item: &str) -> Option<Image> {
    let flat = |c: [u8; 3]| Some(flat(c));
    let pic = |n: &str| docwin.and_then(|d| d.images.get(n)).filter(|t| t.w > 0 && t.h > 0).map(|t| (**t).clone());
    match item {
        "Paper" => pic("paper"),
        "Streak Paper" => pic("streak paper"),
        "Grid" => pic("grid"),
        "Legal Pad" => pic("legal pad"),
        "Paper Grid" => pic("paper grid"),
        "Grain" => pic("grain large"),
        "Gray" | "No Texture" => flat([0xca; 3]),
        "Black" => flat([0; 3]),
        "White" => flat([255; 3]),
        _ => None,
    }
}

pub fn flat(c: [u8; 3]) -> Image {
    Image { w: 1, h: 1, px: vec![[c[0], c[1], c[2], 255]] }
}
