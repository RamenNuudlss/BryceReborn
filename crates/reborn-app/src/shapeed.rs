//! The Edit Mesh and Edit Torus windows (Edit on a mesh or a torus): editpoly.dat and edittori.dat,
//! after the original's code (0x49b120..0x49c270 and 0x4ab0e0..0x4acde0).

use reborn_core::ui::{blit, UiFile};

/// The smoothing angle the window was left with; 85 degrees at first.
static ANGLE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(85);

pub enum Kind {
    Mesh {
        angle: i32,
        /// Solid in booleans: no, yes, or some of the selected are (0x49b9..: a click makes that yes).
        solid: u8,
        objects: usize,
        polygons: usize,
    },
    /// Radii in 256ths of the record's units, which sum to 4 as a torus is made.
    Torus { tube: f64, ring: f64, sum: f64, was: (f64, f64) },
}

type Ft<'a> = &'a dyn Fn(&mut [[u8; 4]], [i32; 4], &str, &str, f32, u32, u32) -> bool;

#[derive(Clone, Copy, PartialEq)]
enum Held {
    /// With the pointer's last place down that counted.
    Slider(i32),
    /// The torus or the bead, with the pointer's last place across.
    Radius(i32, bool),
}

pub struct ShapeEd {
    ui: UiFile,
    pub kind: Kind,
    held: Option<Held>,
    /// The mesh window's line while something is done ("85°", "Done.").
    pub status: Option<String>,
}

/// What a press asks of the program.
#[derive(Debug, PartialEq)]
pub enum Ask {
    Nothing,
    Redraw,
    /// Smooth at this angle in degrees, or unsmooth.
    Smooth(Option<f64>),
}

impl ShapeEd {
    pub fn open(bryce: &std::path::Path, kind: Kind) -> Option<ShapeEd> {
        let file = if matches!(kind, Kind::Mesh { .. }) { "editpoly.dat" } else { "edittori.dat" };
        let ui = UiFile::load(&bryce.join("Data").join(file)).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        let s = ShapeEd { ui, kind, held: None, status: None };
        Some(s)
    }

    pub fn mesh(solid: u8, objects: usize, polygons: usize) -> Kind {
        Kind::Mesh { angle: ANGLE.load(std::sync::atomic::Ordering::Relaxed) as i32, solid, objects, polygons }
    }

    /// Of radii in the record's units.
    pub fn torus(tube: f64, ring: f64) -> Kind {
        let (t, r) = (tube * 256.0, ring * 256.0);
        Kind::Torus { tube: t, ring: r, sum: t + r, was: (t, r) }
    }

    /// The radii to put in the record, when they were changed.
    pub fn radii(&self) -> Option<(f64, f64)> {
        match self.kind {
            Kind::Torus { tube, ring, was, .. } if (tube, ring) != was => Some((tube / 256.0, ring / 256.0)),
            _ => None,
        }
    }

    fn rect(&self, name: &str) -> (i32, i32, i32, i32) {
        self.ui.elements.iter().find(|e| e.name == name).map_or((0, 0, 0, 0), |e| (e.rect.left, e.rect.top, e.rect.right, e.rect.bottom))
    }

    fn over(&self, name: &str, x: i32, y: i32) -> bool {
        let r = self.rect(name);
        x >= r.0 && x < r.2 && y >= r.1 && y < r.3
    }

    /// The tube's radius, 1 .. 512 (0x4abf24); the ring's makes up the sum, or with Alt stays
    /// as it is and is the tube's most (0x4ab33a, 0x4ac364).
    pub fn set_tube(&mut self, v: f64, typed: bool) {
        let alt = crate::numbox::MODS.with(|m| m.get()).alt;
        if let Kind::Torus { tube, ring, sum, .. } = &mut self.kind {
            *tube = v.clamp(1.0, if typed { 512.0 } else if alt { *ring } else { (*sum / 2.0).floor() }.max(1.0));
            if !alt {
                *ring = *sum - *tube;
            }
        }
    }

    pub fn tube(&self) -> Option<f64> {
        match self.kind {
            Kind::Torus { tube, .. } => Some(tube),
            _ => None,
        }
    }

    pub fn press(&mut self, x: i32, y: i32) -> Ask {
        if let Kind::Mesh { angle, solid, .. } = &mut self.kind {
            let (a, s) = (*angle, *solid);
            if self.over("slider", x, y) {
                self.held = Some(Held::Slider(y));
                return Ask::Nothing;
            }
            if self.over("smooth", x, y) || self.over("unsmooth", x, y) {
                return Ask::Smooth(self.over("smooth", x, y).then_some(a as f64));
            }
            if self.over("check solid", x, y) {
                if let Kind::Mesh { solid, .. } = &mut self.kind {
                    *solid = u8::from(s != 1);
                }
                return Ask::Redraw;
            }
            return Ask::Nothing;
        }
        let bead = self.over("slider radius", x, y);
        if bead || self.over("torus", x, y) {
            self.held = Some(Held::Radius(x, bead));
            return Ask::Redraw;
        }
        Ask::Nothing
    }

    pub fn motion(&mut self, x: i32, y: i32) -> Ask {
        match self.held {
            Some(Held::Slider(was)) => {
                // From where it stands, 180 degrees for the bar's height (0x49ba08; real/me1 s8, s10).
                let r = self.rect("slider");
                let step = (y - was) * 180 / (r.3 - r.1).max(1);
                if let (Kind::Mesh { angle, .. }, true) = (&mut self.kind, step != 0) {
                    *angle = (*angle - step).clamp(0, 180);
                    ANGLE.store(*angle as u32, std::sync::atomic::Ordering::Relaxed);
                    // The degree sign where the fonts have it.
                    self.status = Some(format!("{angle}\u{a1}"));
                    self.held = Some(Held::Slider(y));
                    return Ask::Redraw;
                }
                Ask::Nothing
            }
            Some(Held::Radius(was, bead)) if x != was => {
                self.held = Some(Held::Radius(x, bead));
                self.set_tube(self.tube().unwrap_or(0.0).trunc() + (x - was) as f64, false);
                Ask::Redraw
            }
            _ => Ask::Nothing,
        }
    }

    pub fn release(&mut self) -> bool {
        let was = self.held.take();
        if matches!(was, Some(Held::Slider(_))) {
            self.status = None;
        }
        was.is_some()
    }

    /// The mesh window's text: the number of meshes when there are several, and of polygons.
    fn line(&self) -> String {
        match (&self.status, &self.kind) {
            (Some(s), _) => s.clone(),
            (_, Kind::Mesh { objects, polygons, .. }) if *objects > 1 => format!("{objects} Objects, {polygons}  polygons"),
            (_, Kind::Mesh { polygons, .. }) => format!("{polygons}  polygons"),
            _ => String::new(),
        }
    }

    /// Over the window's art. `ft` draws text as `Workspace::ftext`.
    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, ft: Ft) {
        let fill = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), c: [u8; 4]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = c;
                }
            }
        };
        match self.kind {
            Kind::Mesh { angle, solid, .. } => {
                let r = self.rect("slider");
                fill(px, (r.0, r.3 - (r.3 - r.1) * angle / 180, r.2, r.3), [0x7f, 0x20, 0x20, 255]);
                let r = self.rect("check solid");
                if let Some(i) = [None, Some("check on"), Some("check both")][solid.min(2) as usize].and_then(|n| self.ui.images.get(n)) {
                    blit(px, w, h, i, ox + r.0, oy + r.1);
                }
                self.text("status text", &self.line(), px, ox, oy, ft);
            }
            Kind::Torus { tube, ring, .. } => {
                let r = self.rect("torus");
                torus_picture(px, w, h, (ox + r.0, oy + r.1, ox + r.2, oy + r.3), tube, ring);
                if matches!(self.held, Some(Held::Radius(_, true))) {
                    let r = self.rect("slider radius");
                    if let Some(i) = self.ui.images.get("value bead") {
                        blit(px, w, h, i, ox + r.0, oy + r.1);
                    }
                }
            }
        }
    }

    fn text(&self, elem: &str, s: &str, px: &mut [[u8; 4]], ox: i32, oy: i32, ft: Ft) {
        let Some((_, style, flags)) = self.ui.texts.get(elem) else { return };
        let Some(st) = self.ui.styles.get(style) else { return };
        let r = self.rect(elem);
        // At the left, 5 pixels in (0x49bd5e; real/me0), whatever the element says.
        ft(px, [ox + r.0 + 5, oy + r.1, ox + r.2, oy + r.3], s, &st.font, st.size, st.argb, *flags & !0xa0);
    }
}

/// The torus of the window's picture, seen along its axis: a sum of radii of 4 is 2 units there, 1
/// past the stage's centre 4.596 away and 0.05 under the eye, in a field of 48 degrees across (0x4ac800,
/// 0x4ac8f0; the rings of real/to0 s6 lie there within a tenth of a pixel). 16 sections of 16.
fn torus_picture(px: &mut [[u8; 4]], w: usize, h: usize, r: (i32, i32, i32, i32), tube: f64, ring: f64) {
    let f = (r.2 - r.0) as f64 / 2.0 / 24f64.to_radians().tan();
    let (cx, cy) = ((r.0 + r.2) as f64 / 2.0, (r.1 + r.3) as f64 / 2.0);
    let turn = |k: usize| k as f64 * std::f64::consts::TAU / 16.0;
    let at = |a: usize, t: usize| {
        let d = ring / 512.0 + tube / 512.0 * turn(t).cos();
        let z = 5.596 - tube / 512.0 * turn(t).sin();
        ((cx + f * d * turn(a).cos() / z) as f32, (cy + f * (0.05 - d * turn(a).sin()) / z) as f32)
    };
    for a in 0..16 {
        for t in 0..16 {
            for b in [at(a, t + 1), at(a + 1, t)] {
                reborn_core::wire::smooth_line(px, w, h, at(a, t), b, [239, 59, 59, 255], 0);
            }
        }
    }
}
