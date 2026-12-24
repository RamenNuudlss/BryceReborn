//! Edit Lights in the program: opening it, its menu and gels, and what its OK writes into the
//! records of every selected light (`reborn_core::lightsave`).

use super::*;
use crate::lightlab::{Ask, Gel, LightLab};
use reborn_core::br3write::Writer;
use reborn_core::lightsave;
use reborn_core::matrec::Tex;

impl App {
    /// Edit Lights on light `k`, with a file that has it: the one open, or for a new light the one
    /// Save would write. The document itself is left alone (0x48dec0).
    pub fn open_lightlab(&mut self, k: usize) {
        let Some(l) = self.scene_data.as_ref().and_then(|s| s.lights.get(k)).cloned() else { return };
        let body = self.light_volume(k).and_then(|v| self.scene_data.as_ref()?.objects.get(v).cloned());
        let file = match (self.light_file.get(k).copied().flatten(), &self.source) {
            (Some(b), Some((bytes, _))) if !l.relit => Some((bytes.clone(), b)),
            _ => {
                let tags = std::mem::take(&mut self.groups);
                self.groups = vec![0; tags.len()];
                let out = self.scene_bytes();
                self.groups = tags;
                let b = self.light_file.get(k).copied().flatten().or_else(|| self.added_blocks.borrow().1.iter().find(|a| a.0 == k).map(|a| a.1));
                out.map(|o| o.1).zip(b)
            }
        };
        let scene = self.scene_data.as_ref().map(|s| (s.clone(), k));
        self.lightlab = LightLab::open(&self.bryce, &l, body, file, scene).map(|lab| (k, lab));
        // Nothing is said while it is open (real/na1). REBORN_LL_KEEPTEXT: the counts stay.
        if self.lightlab.is_some() && !reborn_core::envflag::flag("REBORN_LL_KEEPTEXT") {
            self.ws.info = Vec::new();
        }
    }

    pub fn lightlab_result(&mut self, r: matlab::LabResult) {
        match r {
            matlab::LabResult::None => return,
            matlab::LabResult::Redraw => match self.lightlab.as_mut().and_then(|l| l.1.request.take()) {
                Some(Ask::Menu { items, ticks, x, y }) => {
                    let (lx, ly) = self.lightlab_xy();
                    self.popup = Some(("light options".into(), items, lx + x, ly + y));
                    self.popup_ticks = ticks;
                    self.popup_sub = None;
                }
                Some(Ask::Picture) => self.open_pictures(None),
                Some(Ask::Materials) => {
                    self.command_core("matlib");
                }
                None => {}
            },
            matlab::LabResult::Ok => {
                if let Some((k, lab)) = self.lightlab.take() {
                    if lab.touched {
                        self.checkpoint();
                        // Every selected light gets all of it (0x48e870). REBORN_LL_ONELIGHT: the first alone.
                        let mut who = vec![k];
                        if !reborn_core::envflag::flag("REBORN_LL_ONELIGHT") {
                            who.extend(self.lights_edited().into_iter().filter(|&j| j != k));
                        }
                        self.put_lights(&lab, &who);
                        self.rendered = false;
                    }
                    self.refresh();
                    self.lightlab_said();
                }
            }
            matlab::LabResult::Cancel => {
                self.lightlab = None;
                self.refresh();
                self.lightlab_said();
            }
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// The status text stays empty once it is closed, as with the other labs.
    fn lightlab_said(&mut self) {
        if !reborn_core::envflag::flag("REBORN_CANCEL_COUNTS") {
            self.ws.info = Vec::new();
        }
    }

    /// Where the dialog's corner is: centred, odd sizes rounding to the right and down (real 239 x
    /// 175 lab at (521, 425)).
    pub fn lightlab_xy(&self) -> (i32, i32) {
        self.lightlab.as_ref().map_or((0, 0), |(_, l)| ((ws_w() as i32 - l.w + 1) / 2, (ws_h() as i32 - l.h + 1) / 2))
    }

    /// The dialog has the mouse and the keys: none of what it opened is over it.
    pub fn lightlab_open(&self) -> bool {
        self.lightlab.is_some() && self.browse.is_none() && self.pictedit.is_none() && self.form.is_none() && self.popup.is_none()
    }

    pub fn lightlab_choose(&mut self, item: &str) {
        if let Some((_, l)) = self.lightlab.as_mut() {
            l.choose(item);
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// The picture editor opened from here is done.
    pub fn lightlab_picture(&mut self, p: Option<&pictedit::Pict>) {
        let Some((_, l)) = self.lightlab.as_mut() else { return };
        l.want_picture = false;
        if let Some(p) = p {
            l.take_picture(pictui::texture_of(p));
        }
    }

    /// What the dialog holds into the lights `who`: their records, with keys at this time where Auto
    /// Key is on, and the scene's lights and what shows of them read back from there.
    fn put_lights(&mut self, lab: &LightLab, who: &[usize]) {
        let given = !bake::off() && !reborn_core::envflag::flag("REBORN_LL_OLDSAVE") && self.give_records(&[], who);
        let key = self.auto_key && lab.set != lab.first;
        // A key past the end makes the animation as long (0x48e44c, 0x515a70).
        if key && self.time > self.anim[0] as f64 {
            self.anim[0] = self.time;
        }
        let mut done: Vec<(usize, u32)> = Vec::new();
        if let (true, Some((bytes, _))) = (given, self.source.clone()) {
            let mut now = bytes;
            for &k in who {
                let Some(b) = self.light_file.get(k).copied().flatten() else { continue };
                let own = lightsave::alone(now.clone(), b, None).and_then(|a| a.2);
                let new = own.clone().map(|m| match lab.gel {
                    Gel::Whole => lab.mat.clone().unwrap_or(m),
                    g => {
                        let mut m = m;
                        if g == Gel::Remove {
                            lightsave::bare(&mut m);
                        }
                        lab.looks.iter().for_each(|l| lightsave::dress(&mut m, *l));
                        m
                    }
                });
                let mats = own.as_ref().zip(new.as_ref()).filter(|_| lab.dressed());
                match lightlab::written(&now, b, &lab.set, &lab.first, mats, self.time, key) {
                    Some(n) => {
                        now = n;
                        done.push((k, b));
                    }
                    None => eprintln!("bryce-reborn: this light could not be put into the file yet"),
                }
            }
            let was = self.file_info;
            if done.is_empty() || self.rebase_source(now).is_none() {
                done.clear();
            } else if let Some((n, p)) = &mut self.info_base {
                (*n, *p) = (*n + self.file_info.0 - was.0, *p + self.file_info.1 - was.1);
            }
        }
        let read = (!done.is_empty()).then(|| self.source.as_ref().and_then(|(b, _)| Some((reborn_core::br3::import(b.clone()).ok()?, self.import_here(b.clone()).ok()?)))).flatten();
        let Some((base, imp)) = read else {
            for &k in who {
                let Some(l) = self.scene_data.as_mut().and_then(|s| s.lights.get_mut(k)) else { continue };
                l.relight(&lab.light);
            }
            return;
        };
        for (k, b) in done {
            let Some(j) = imp.light_blocks.iter().position(|&i| i == b) else { continue };
            let Some(l) = self.scene_data.as_mut().and_then(|s| s.lights.get_mut(k)) else { continue };
            let place = reborn_core::wire::light_record(l);
            let mut n = imp.scene.lights[j].clone();
            let (m, c) = reborn_core::wire::light_record(&n);
            (n.position, n.cone, n.parallel, n.apex, n.mat_frame, n.moved) = (l.position, l.cone, l.parallel, l.apex, l.mat_frame, l.moved);
            (n.name, n.relit, n.gel) = (l.name.clone(), false, lab.light.gel.clone());
            *l = n;
            // What shows of it, standing where the light is now.
            let to = place.0 * m.inverse();
            let glow = bake::volume_of(&imp, b).zip(bake::volume_of(&base, b)).map(|(v, own)| {
                let mut o = imp.scene.objects[v].clone();
                if to.is_finite() {
                    o.xform = o.xform.and_then(|x| Xform::from_world(to * x.to_local.inverse(), place.1 + to * (x.origin - c)));
                    o.place_textures();
                }
                (o, own, base.scene.objects[own].csg)
            });
            match (self.light_volume(k), glow) {
                (Some(v), Some((mut o, own, _))) => {
                    if let Some(sc) = self.scene_data.as_mut() {
                        (o.csg, o.name) = (sc.objects[v].csg, sc.objects[v].name.clone());
                        sc.objects[v] = o;
                    }
                    self.links[v] = Some(own);
                }
                (Some(v), None) => {
                    // Its record is the light's, which stays.
                    self.pad();
                    self.links[v] = None;
                    self.drop_object(v);
                    if let Some(sc) = self.scene_data.as_mut() {
                        sc.light_made.push((k, usize::MAX));
                    }
                }
                (None, Some((o, own, csg))) => {
                    self.pad();
                    if let Some(sc) = self.scene_data.as_mut() {
                        sc.light_made.retain(|m| m.0 != k);
                    }
                    let v = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
                    self.push_glow(k, o, Some((own, csg)));
                    self.settle(&base, &[v]);
                }
                (None, None) => {}
            }
        }
    }
}
