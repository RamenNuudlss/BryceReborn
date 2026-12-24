//! The app around the Terrain Editor: what is held, its menus, pictures and clipboard.

use crate::tedit::{Ask, Mods, TerrainEd};
use crate::*;
use reborn_core::br3write::Writer;
use reborn_core::terrsave::{self, Keys, Now};

impl App {
    /// An event for the editor, with the keys as they are now.
    pub fn tedit_event(&mut self, f: impl FnOnce(&mut TerrainEd) -> matlab::LabResult) {
        let mods = Mods { shift: self.modifiers.shift_key(), ctrl: self.modifiers.control_key(), alt: self.modifiers.alt_key(), space: self.space };
        let Some(ed) = self.tedit.as_mut() else { return };
        ed.mods = mods;
        let r = f(ed);
        // A key past the end makes the animation as long (0x515a70).
        if ed.keys.has(ed.time()) && ed.time() > self.anim[0] as f64 {
            self.anim[0] = ed.time();
            ed.guide.0 = self.anim[0] as f32;
        }
        self.tedit_asks();
        self.lab_result(r);
    }

    pub fn tedit_asks(&mut self) {
        match self.tedit.as_mut().and_then(|e| e.ask.take()) {
            None => {}
            Some(Ask::Menu { owner, items, ticks, x, y }) => {
                self.popup = Some((owner.into(), items, lab_x() + x, lab_y() + y));
                self.popup_ticks = ticks;
                self.popup_sub = None;
            }
            Some(Ask::Load(k)) => {
                self.tpic_src = k;
                // With Ctrl held one of the document's pictures (0x4e2347: [+0xf0]); with Alt too
                // the original draws a texture for it in the Deep Texture Editor (not done).
                // REBORN_TPIC_FILE: always from a file, as before.
                if self.modifiers.control_key() && !reborn_core::envflag::flag("REBORN_TPIC_FILE") {
                    self.open_pictures(None);
                } else {
                    self.command_core("tpic");
                }
            }
            Some(Ask::Rip) => {
                if let Some(ed) = self.tedit.as_mut() {
                    ed.rip(ws_w(), ws_h());
                }
            }
            Some(Ask::Time(n)) => {
                let alt = self.modifiers.alt_key();
                match n {
                    "stop" => self.playing = None,
                    "add key" | "del key" => {
                        if let Some(ed) = self.tedit.as_mut() {
                            ed.key_button(n == "add key" && !alt);
                        }
                    }
                    n if n.starts_with("memory dot ") => {
                        if let Some(k) = n[11..].parse::<usize>().ok().filter(|k| (1..=7).contains(k)) {
                            self.press_time_dot(k - 1, alt);
                        }
                    }
                    n => {
                        self.time_button(n);
                    }
                }
                self.tedit_clock();
            }
            Some(Ask::Scrub(dx)) => {
                self.scrub(dx);
                self.tedit_clock();
            }
            Some(Ask::Copy(i)) => clipboard::copy(i),
            Some(Ask::Paste(k)) => {
                if let (Some(i), Some(ed)) = (clipboard::paste(), self.tedit.as_mut()) {
                    ed.set_source(k, &i);
                }
            }
        }
    }

    /// The editor's guide, clock and memory dots, and the terrain, for the document's time.
    pub fn tedit_clock(&mut self) {
        let (t, clock, dots) = (self.time, timecode(self.time, self.anim[1] as f32), self.time_dots.shown());
        let long = self.anim[0] as f32;
        if let Some(ed) = self.tedit.as_mut() {
            if ed.time() != t {
                ed.at_time(t);
            }
            (ed.guide, ed.clock, ed.dots) = ((long, t), clock, dots);
        }
    }

    /// The keys of terrain `i` as its record has them, or those it was made with here.
    pub fn terrain_keys(&self, i: usize) -> Keys {
        let own = self.links.get(i).copied().flatten().and_then(|k| self.source.as_ref()?.1.get(k)?.as_ref().map(|s| s.block));
        if let (Some(b), Some(w)) = (own, self.source.as_ref().and_then(|s| Writer::new(s.0.clone()))) {
            return Keys::read(&w, b);
        }
        match self.scene_data.as_ref().and_then(|s| s.objects.get(i)).map(|o| &o.shape) {
            Some(reborn_core::scene::Shape::Terrain(t)) if t.born.is_some() => Keys::new(t.born.unwrap(), &Now::of(t)),
            _ => Keys::default(),
        }
    }

    /// Terrain `i` as it is now, with `keys`, into the file's own record (0x4e1c60). False when it
    /// cannot have one yet; the save then writes its shape alone.
    pub fn put_terrain(&mut self, i: usize, keys: &Keys) -> bool {
        if bake::off() || reborn_core::envflag::flag("REBORN_TERR_NOKEYS") || !self.give_records(&[i], &[]) {
            return false;
        }
        let done = (|| {
            let k = self.links.get(i).copied().flatten()?;
            let s = self.source.as_ref()?;
            let b = s.1.get(k)?.as_ref()?.block;
            let mut w = Writer::new(s.0.clone())?;
            let sc = self.scene_data.as_ref()?;
            let reborn_core::scene::Shape::Terrain(t) = &sc.objects.get(i)?.shape else { return None };
            terrsave::write(&mut w, b, t, keys)?;
            Some((k, w.serialize()))
        })();
        let Some((k, bytes)) = done else { return false };
        let was = self.file_info;
        if self.rebase_source(bytes).is_none() {
            return false;
        }
        if let Some((n, p)) = &mut self.info_base {
            (*n, *p) = (*n + self.file_info.0 - was.0, *p + self.file_info.1 - was.1);
        }
        self.terrain_edited.remove(&self.links.get(i).copied().flatten().unwrap_or(k));
        true
    }

    /// The editor's own time: turning, and what repeats while the button is held. When to come
    /// back.
    pub fn tedit_ticks(&mut self) -> Option<std::time::Duration> {
        let (shift, ctrl) = (self.modifiers.shift_key(), self.modifiers.control_key());
        let ed = self.tedit.as_mut()?;
        (ed.mods.shift, ed.mods.ctrl) = (shift, ctrl);
        if !ed.ticks() {
            return None;
        }
        if ed.tick() {
            self.redraw_window();
        }
        Some(std::time::Duration::from_millis(30))
    }
}
