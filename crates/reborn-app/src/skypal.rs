//! The Sky & Fog palette's state and how it reaches the document: `reborn_core::skyrec::Pal` holds
//! the numbers, colours and flags as the original does; a drag shows on the palette alone, and
//! when it ends the sky's records (and, with Auto Key, its tracks) are written and the sky is read
//! back from them. Real duck (real/ua5-ua10): while the mouse is down only the thumbnail and the
//! help text change, the nano preview at the release.
//!
//! REBORN_SKYPAL_OLD: the sky changed in the scene alone, at guessed rates, and saved field by
//! field (`br3::save_sky`), as before.

use crate::App;
use reborn_core::br3::Import;
use reborn_core::skyrec::{self, Pal};
use reborn_core::skywidgets;

pub fn off() -> bool {
    reborn_core::envflag::flag("REBORN_SKYPAL_OLD")
}

/// A colour chip with the mouse held down on it. The strip opens 2 px under the chip at its left
/// edge (real/ua12, ua13: 382, 305 and 436, 305); the colour under the pointer, off the strip any
/// colour on the screen, shows in the chip's right half, or in the third or the whole of the sky
/// mode's.
pub struct ChipPick {
    /// `Pal::cols` index of the colour.
    col: usize,
    at: (i32, i32),
    pointer: (i32, i32),
    /// The part of the chip that shows the colour.
    part: (i32, i32, i32, i32),
    /// Where it was pressed.
    pub press: i32,
    strip: std::sync::Arc<reborn_core::picture::Image>,
    seen: std::cell::Cell<Option<[u8; 3]>>,
}

impl ChipPick {
    fn strip_colour(&self) -> Option<[u8; 3]> {
        let (x, y) = (self.pointer.0 - self.at.0, self.pointer.1 - self.at.1);
        let i = &self.strip;
        (x >= 0 && y >= 0 && (x as usize) < i.w && (y as usize) < i.h).then(|| {
            let p = i.px[y as usize * i.w + x as usize];
            [p[0], p[1], p[2]]
        })
    }

    /// Over the finished picture.
    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize) {
        let (x, y) = self.pointer;
        let screen = || (x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h).then(|| px[y as usize * w + x as usize]).map(|p| [p[0], p[1], p[2]]);
        self.seen.set(self.strip_colour().or_else(screen));
        reborn_core::ui::blit_k(px, w, h, &self.strip, self.at.0, self.at.1, reborn_core::ui::OPAQUE, false);
        if let Some(c) = self.seen.get() {
            for y in self.part.1.max(0)..self.part.3.min(h as i32) {
                for x in self.part.0.max(0)..self.part.2.min(w as i32) {
                    px[y as usize * w + x as usize][..3].copy_from_slice(&c);
                }
            }
        }
    }
}

/// What the palette's widgets are drawn from besides the numbers.
#[derive(Clone, Default)]
pub struct SkyState {
    pub pal: Option<Pal>,
    inputs: Option<skywidgets::SkyWidgetInputs>,
    /// The state before the drag under way.
    from: Option<Pal>,
    /// The cloud height the graph was drawn at: it is drawn anew with its own two numbers, not
    /// with the height (real/ua8: height from 3 to 23, the graph as it was).
    graph: Option<(i64, i64, i64)>,
    /// The memory dots 1..5: skies kept while the program runs.
    dots: [Option<Pal>; 5],
    /// The dot last pressed, shown with a white bead until the sky changes.
    bead: Option<usize>,
    /// The dot pressed last (0x635170), and whether the top one has been since.
    last: Option<usize>,
    top: bool,
    /// The mode's thumbnail under way across its four pictures, 0..100.
    slide: Option<i64>,
}

/// The picture at `v` of 0..100 (0x4469f0: v·3·0.01 + 1, 0 at 0): Soft, Darker, Custom, Off.
fn mode_at(v: i64) -> usize {
    if v == 0 { 0 } else { ((v as f64 * 3.0 * 0.01f32 as f64 + 1.0) as usize).min(3) }
}
/// Their flags.
const MODES: [u32; 4] = [3, 5, 9, 0];

impl SkyState {
    /// What the thumbnails are drawn from, after the clouds' textures changed.
    pub fn set_inputs(&mut self, imp: &Import) {
        self.inputs = imp.sky_widgets.clone();
    }
}

impl App {
    /// The palette of a document just opened.
    pub fn read_sky_palette(&mut self, imp: &Import) {
        self.sky_state = SkyState { inputs: imp.sky_widgets.clone(), dots: std::mem::take(&mut self.sky_state.dots), ..SkyState::default() };
        self.put_sky_palette(imp.sky_pal.clone());
    }

    /// The palette's numbers changed from elsewhere (another time, a step undone).
    pub fn put_sky_palette(&mut self, pal: Option<Pal>) {
        self.sky_state.from = None;
        self.sky_state.graph = None;
        self.sky_state.bead = None;
        self.sky_state.pal = pal.filter(|_| !off());
        self.show_sky_palette();
    }

    /// Chips, thumbnails, the cloud graph and the sun's ball from the palette's numbers.
    pub fn show_sky_palette(&mut self) {
        let Some(p) = self.sky_state.pal.clone() else { return };
        if !reborn_core::envflag::flag("REBORN_NOSKYCHIPS") {
            self.ws.chips = p.chips().into_iter().map(|(n, c)| (n.to_string(), c)).collect();
        }
        // The sun, or with it on or under the horizon the moon (0x447c33: pictures "day", "night").
        let pic = if p.sun[1] > 0.0 { "day" } else { "night" };
        for u in self.ws.tabs.iter_mut().chain(self.ws.palettes.iter_mut().map(|p| &mut p.ui)) {
            if u.images.contains_key("night") {
                for e in u.elements.iter_mut().filter(|e| e.name == "sun / moon") {
                    e.states = vec![pic.to_string()];
                    e.rest = Some(pic.to_string());
                }
            }
        }
        if let Some(i) = self.sky_state.inputs.as_mut() {
            // The graph takes the integers back out of these (`cloud_ints`).
            let graph = self.sky_state.graph.filter(|g| (g.1, g.2) == (p.amp, p.freq)).unwrap_or((p.env[2], p.amp, p.freq));
            self.sky_state.graph = Some(graph);
            i.level = 4.8828125 + graph.0 as f64 * 1.5625;
            (i.amp, i.freq) = (p.amp as f64 * 0.01, p.freq as f64 * 0.01);
            i.sun_vector = p.sun;
            i.sun_color = p.cols[skyrec::COL_SUN].map(|b| b as f32 / 255.0);
            let i = i.clone();
            let size = |n: &str| self.ws.tabs.iter().chain(self.ws.palettes.iter().map(|p| &p.ui)).flat_map(|u| u.elements.iter()).find(|e| e.name == n).map(|e| (e.rect.width().max(0) as usize, e.rect.height().max(0) as usize));
            let mut w = Vec::new();
            if let Some((x, y)) = size("cloud freq & amp") {
                w.push(("cloud freq & amp".to_string(), x, skywidgets::cloud_graph(&i, x, y)));
            }
            if let Some((x, y)) = size("sun light control") {
                w.push(("sun light control".to_string(), x, skywidgets::sun_ball(i.sun_vector, i.sun_color, x, y)));
            }
            self.ws.widgets = w;
        }
        for k in 0..6 {
            // The top one always stands lit (the panel's art has it so).
            let st = if self.sky_state.bead == Some(k) { 2 } else { (k == 0 || self.sky_state.dots[k - 1].is_some()) as usize };
            self.ws.states.insert(format!("sky {k} dot"), st);
        }
        self.sync_sky_states();
    }

    /// The top memory dot and Reset Sky: the default sky, all its keys gone (0x445a50).
    pub fn reset_sky(&mut self) -> bool {
        if self.sky_state.pal.is_none() {
            return false;
        }
        let Some(imp) = self.source.as_ref().and_then(|s| skyrec::reset(s.0.clone())).and_then(|b| self.rebase_source(b)) else { return false };
        self.put_sky_palette(imp.sky_pal.clone());
        self.take_sky(&imp);
        self.rendered = false;
        self.refresh();
        true
    }

    /// A memory dot pressed (0x447160, 0x447230): an empty one takes the sky, a filled one brings
    /// its own back; with Alt it is emptied. The top one resets the sky.
    pub fn press_sky_dot(&mut self, k: usize, alt: bool) -> bool {
        let Some(p) = self.sky_state.pal.clone() else { return false };
        // Alt on a dot that is not lit beeps, and the top one is not until it was pressed
        // (real/sd1 s19).
        if alt {
            if if k == 0 { !self.sky_state.top } else { self.sky_state.dots[k - 1].is_none() } {
                return true;
            }
            if k == 0 {
                self.sky_state.top = false;
            } else {
                self.sky_state.dots[k - 1] = None;
            }
            if self.sky_state.last == Some(k) {
                self.sky_state.last = None;
            }
            // The top one keeps its bead (real/sd3 s7).
            if k > 0 && self.sky_state.bead == Some(k) {
                self.sky_state.bead = None;
            }
            self.show_sky_palette();
            self.refresh();
            return true;
        }
        if k == 0 {
            self.reset_sky();
        } else if let Some(d) = self.sky_state.dots[k - 1].clone() {
            self.set_sky(d);
        } else {
            self.sky_state.dots[k - 1] = Some(p);
        }
        self.sky_state.top |= k == 0;
        // The one pressed gets the bead, then the one pressed before loses it: pressed twice in a
        // row a dot stays lit without (0x4471ce, real/sd1 s9).
        self.sky_state.bead = (self.sky_state.last != Some(k)).then_some(k);
        self.sky_state.last = Some(k);
        self.show_sky_palette();
        self.refresh();
        true
    }

    /// Randomize Sky (0x44b420): either kind of cloud and the mode by lot, the numbers evenly up to
    /// their limits, but fog, its height, haze and cloud cover only half way and the graph's height
    /// never negative, every colour, and a sun anywhere on the side toward +z.
    pub fn random_sky(&mut self) -> bool {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64);
        let mut r = reborn_core::noise::Rng::new(seed);
        self.change_sky(|p| {
            let mut n = |top: f64| (r.next_f32() as f64 * top) as i64;
            let bits = n(2.0) as u32 * 0x20 | n(2.0) as u32 * 0x40 | [3, 5, 9, 0][n(4.0).min(3) as usize];
            p.flags = p.flags & !0x6f | bits;
            p.env = [n(100.0), n(50.0), n(100.0), n(50.0), n(50.0), n(50.0)];
            (p.amp, p.freq) = (n(500.0), n(200.0));
            for c in &mut p.cols {
                *c = [0; 3].map(|_: i32| n(256.0).min(255) as u8);
            }
            let (x, y) = (2.0 * r.next_f32() as f64 - 1.0, 2.0 * r.next_f32() as f64 - 1.0);
            // Its square root gives 0 for what is below (Axiom's CMath::sqrt_).
            let z = (1.0 - (x * x + y * y)).max(0.0).sqrt();
            let l = (x * x + y * y + z * z).sqrt();
            p.sun = [x / l, y / l, z / l];
        })
    }

    /// The palette set to `new` and written into the document.
    pub fn set_sky(&mut self, new: Pal) {
        let old = self.sky_state.from.take().or_else(|| self.sky_state.pal.clone());
        let Some(old) = old else { return };
        self.sky_state.pal = Some(new.clone());
        if new == old {
            self.show_sky_palette();
            self.refresh();
            return;
        }
        self.sky_state.bead = None;
        let t = self.auto_key.then_some(self.time);
        let edit = new.since(&old);
        // The sky mode and the other ticks have no track, so choosing one makes no key and leaves
        // the key icon alone (real/sg6 s3, s9). REBORN_SKY_MODEKEY: lit all the same, as before.
        let keyed = !edit.sky.is_empty() || !edit.sun.is_empty() || reborn_core::envflag::flag("REBORN_SKY_MODEKEY");
        let out = self.source.as_ref().and_then(|s| skyrec::write(s.0.clone(), &edit, t));
        let Some(imp) = out.and_then(|b| self.rebase_source(b)) else {
            eprintln!("bryce-reborn: the sky could not be changed");
            self.sky_state.pal = Some(old);
            self.show_sky_palette();
            self.refresh();
            return;
        };
        // Later than the saved time the other tracks count as well.
        let imp = if self.timed { self.source.as_ref().and_then(|s| self.import_here(s.0.clone()).ok()).unwrap_or(imp) } else { imp };
        // The flag word as it now stands, for the menus' ticks.
        self.sky_state.pal = Some(Pal { flags: new.word(), ..new });
        self.take_sky(&imp);
        self.show_sky_palette();
        self.rendered = false;
        // A key was made now (real/uc2: the key icon dark after a drag on the last frame).
        self.key_keep = (self.auto_key && keyed).then_some(true);
        self.refresh();
        // Auto Update presses "clear & render button" after every change (0x44a01c, 0x44b320).
        // REBORN_SKY_NOAUTO: only its tick, as before.
        if self.opts.sky_auto && !reborn_core::envflag::flag("REBORN_SKY_NOAUTO") {
            self.command_core("rndr");
        }
    }

    /// The scene's sky from the document's records.
    pub fn take_sky(&mut self, imp: &Import) {
        self.sky_save = imp.sky_save;
        self.orig_sky = imp.scene.sky.raw;
        self.orig_floor = imp.scene.sky.diffuse_floor;
        if let Some(sc) = self.scene_data.as_mut() {
            sc.sky = imp.scene.sky.clone();
            // A sun linked to the view stands as the file's camera has it; `link_sun` turns it to
            // the one in use.
            self.sun_link = Some(imp.scene.camera.clone());
        }
        self.link_sun();
    }

    /// The mouse went down on the element `h` at `x`: a colour chip opens its strip.
    pub fn hold_chip(&mut self, h: (usize, usize), x: i32) -> bool {
        let Some(p) = self.sky_state.pal.as_ref() else { return false };
        let pal = &self.ws.palettes[h.0];
        let r = pal.rect(h.1);
        let r = (pal.x + r.left, pal.y + r.top, pal.x + r.right, pal.y + r.bottom);
        let half = ((r.0 + r.2) / 2, r.1, r.2, r.3);
        let (col, part) = match pal.ui.elements[h.1].name.as_str() {
            "shadow intensity picker" => (skyrec::COL_SHADOW, half),
            "fog height & intensity picker" => (skyrec::COL_FOG, half),
            "haze intensity picker" => (skyrec::COL_HAZE, half),
            "cloud height picker" => (skyrec::COL_DOME, half),
            "cloud cover picker" => (skyrec::COL_CLOUD, half),
            "sun picker" => (skyrec::COL_SUN, half),
            // Custom Sky's three, by thirds of the width; the one colour of Atmosphere Off.
            "sky mode picker" if p.flags & 0xf == 9 => {
                let w = r.2 - r.0;
                let k = ((x - r.0) * 3 / w.max(1)).clamp(0, 2);
                ([skyrec::COL_HALO, skyrec::COL_BASE, skyrec::COL_HORIZON][k as usize], (r.0 + w * k / 3, r.1, r.0 + w * (k + 1) / 3, r.3))
            }
            "sky mode picker" if p.flags & 0xf == 0 => (skyrec::COL_OFF, r),
            _ => return false,
        };
        let Some(strip) = reborn_core::ui::UiFile::load(&self.bryce.join("Data").join("colorpicker.dat")).ok().and_then(|p| p.images.get("color picker image").cloned()) else { return false };
        let pointer = self.ws_cursor();
        // Kept on the screen at the right.
        let at = (r.0.min(crate::ws_w() as i32 - strip.w as i32), r.3 + 2);
        self.ws.help_under = false;
        self.ws.chip_pick = Some(ChipPick { col, at, pointer, part, press: x, strip, seen: Default::default() });
        self.ask_redraw();
        true
    }

    /// A drag step on one of the palette's controls. Every slider follows the pointer pixel by
    /// pixel (0x446600..): the four thumbnails only across, fog as amount across and height up,
    /// the graph as frequency across and, doubled, amplitude up (0x446be5, 0x446dbd).
    pub fn drag_sky_palette(&mut self, el: &str, dx: i32, dy: i32) -> Option<bool> {
        if self.ws.chip_pick.is_some() {
            let at = self.ws_cursor();
            if let Some(k) = self.ws.chip_pick.as_mut() {
                k.pointer = at;
            }
            self.ask_redraw();
            return Some(true);
        }
        if el == "sky mode" && self.sky_state.pal.is_some() {
            // It starts at 99 whatever the mode is (0x446983: 3 times 100 / 3).
            if dx != 0 {
                let v = (self.sky_state.slide.unwrap_or(99) + dx as i64).clamp(0, 100);
                self.sky_state.slide = Some(v);
                self.ws.states.insert("sky mode".into(), mode_at(v));
                // The chip is drawn again at the end only: black below the two shorter pictures
                // (real/uc9 s3, s4).
                self.ws.chips.retain(|c| c.0 != "sky mode picker");
                if mode_at(v) > 1 {
                    self.ws.chips.push(("sky mode picker".into(), vec![[0; 3]]));
                }
                self.ask_redraw();
            }
            return Some(true);
        }
        let mut p = self.sky_state.pal.clone()?;
        let (dx64, dy64) = (dx as i64, dy as i64);
        let k = match el {
            "shadow intensity" => 0,
            "cloud cover" => 1,
            "cloud height" => 2,
            "fog height & intensity" => 3,
            "haze intensity" => 5,
            "cloud freq & amp" => 6,
            "sun light control" => 7,
            _ => return Some(false),
        };
        match k {
            3 => {
                p.env[3] = (p.env[3] + dx64).clamp(0, 100);
                p.env[4] = (p.env[4] - dy64).clamp(0, 100);
            }
            6 => {
                p.freq = (p.freq + dx64).clamp(0, 200);
                p.amp = (p.amp - 2 * dy64).clamp(-500, 500);
            }
            7 => p.turn_sun(dx, dy),
            k => p.env[k] = (p.env[k] + dx64).clamp(0, 100),
        }
        self.sky_state.from = self.sky_state.from.take().or_else(|| self.sky_state.pal.clone());
        self.sky_state.pal = Some(p);
        self.show_sky_palette();
        self.show_sky_value(el);
        self.ask_redraw();
        Some(true)
    }

    fn ask_redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// The number a slider stands at, large in the place of the help while it is held ("22%ld",
    /// "22%ld  %ld" and "02 ", 0x446cb6: fog as amount and height, the graph as frequency and
    /// amplitude; real/ua7 s2-s4, ua9 s2).
    pub fn show_sky_value(&mut self, el: &str) {
        let Some(p) = &self.sky_state.pal else { return };
        let t = match el {
            "shadow intensity" => format!("22{}", p.env[0]),
            "cloud cover" => format!("22{}", p.env[1]),
            "cloud height" => format!("22{}", p.env[2]),
            "fog height & intensity" => format!("22{}  {}", p.env[3], p.env[4]),
            "haze intensity" => format!("22{}", p.env[5]),
            "cloud freq & amp" => format!("22{}  {}", p.freq, p.amp),
            _ => return,
        };
        self.ws.readout = Some(vec![t, "02 ".into()]);
    }

    /// The mouse let go of the control `el`.
    pub fn end_sky_drag(&mut self, el: &str) {
        self.ws.readout = None;
        if let Some(mut k) = self.ws.chip_pick.take() {
            k.pointer = self.ws_cursor();
            match k.strip_colour().or(k.seen.get()) {
                Some(c) => {
                    self.change_sky(|p| p.cols[k.col] = c);
                }
                None => self.refresh(),
            }
            return;
        }
        if el == "sky mode" {
            // Let go where it was pressed: the next one round (0x446a8e).
            let slide = self.sky_state.slide.take();
            self.change_sky(|p| {
                let k = slide.map_or_else(|| MODES.iter().position(|m| *m == p.flags & 0xf).map_or(0, |k| (k + 1) % 4), mode_at);
                p.flags = p.flags & !0xf | MODES[k];
            });
            return;
        }
        if self.sky_state.from.is_none() {
            return;
        }
        let Some(mut p) = self.sky_state.pal.clone() else { return };
        // Cloud cover let go of with neither kind of cloud on turns Cumulus on (0x444f4a; the
        // height does not, real/ua8 s5).
        if el == "cloud cover" && p.flags & 0x60 == 0 {
            p.flags |= 0x50;
        }
        self.set_sky(p);
    }

    /// One change made at a click: `f` alters the palette. False without one.
    pub fn change_sky(&mut self, f: impl FnOnce(&mut Pal)) -> bool {
        let Some(mut p) = self.sky_state.pal.clone() else { return false };
        f(&mut p);
        self.set_sky(p);
        true
    }
}
