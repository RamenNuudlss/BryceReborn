//! The Materials Lab in the app: opening it on the selection, serving what it asks for (menus,
//! editors, the time controls) and putting its material back.

use super::*;
use reborn_core::matrec::{self, MatRec, Tex};
use reborn_core::matsave::{self, Step};
use reborn_core::br3write;

/// A material taken whole, with its keys, from an object as the file stood then: Copy Material's, and
/// the document's default ([document+0x764] and [+0x768]).
#[derive(Clone)]
pub struct WholeMat {
    pub mat: reborn_core::material::Material,
    from: Option<(std::rc::Rc<Vec<u8>>, u32)>,
    /// It has no keys: neither has what it is put on (real/pa1's new face).
    bare: bool,
}

impl WholeMat {
    /// One that no object has.
    pub fn plain(mat: reborn_core::material::Material) -> WholeMat {
        WholeMat { mat, from: None, bare: true }
    }
}

impl App {
    /// The object the lab is on: the first selected one, unless that is a group, which has no
    /// material of its own (0x4b864d; real/nc3, labgrp).
    fn lab_object(&self) -> Option<usize> {
        if reborn_core::envflag::flag("REBORN_LAB_MULTIDEF") {
            return self.selected.filter(|_| self.sel_all().len() == 1);
        }
        match self.first_selected() {
            Some(reborn_core::links::Link::Obj(i)) if self.groups.get(i).is_none_or(|g| *g == 0) => Some(i),
            _ => None,
        }
    }

    /// What a new object wears, and the lab opens on with no object's: the lab's own grey until the
    /// lab's OK or a pick from the library makes its material the document's (0x4b8a56, 0x4c2b53).
    /// REBORN_DEFMAT_FIXED: the grey always, as before.
    pub fn default_material(&self) -> reborn_core::material::Material {
        match &self.def_mat {
            Some(m) if !reborn_core::envflag::flag("REBORN_DEFMAT_FIXED") => m.mat.clone(),
            _ => matlab::MatLab::lab_default(),
        }
    }

    pub fn whole_material(&self, i: usize) -> Option<WholeMat> {
        let mat = self.scene_data.as_ref()?.objects.get(i)?.material.clone();
        let from = self.record_of(i).zip(self.source.as_ref()).map(|(b, s)| (std::rc::Rc::new(s.0.clone()), b));
        Some(WholeMat { mat, from, bare: false })
    }

    /// `m` on the objects `who` with its keys (`matsave::copy`), or, where it has no record to be
    /// taken from, as it looks. REBORN_MATCOPY_BARE: always so, as before.
    pub fn put_whole(&mut self, who: &[usize], m: &WholeMat) {
        let bodies = |i: &usize| self.scene_data.as_ref().is_some_and(|s| s.light_volumes.contains(i));
        let Some((bytes, b)) = m.from.clone().filter(|_| !who.iter().any(bodies) && !bake::off() && !reborn_core::envflag::flag("REBORN_MATCOPY_BARE") && !reborn_core::envflag::flag("REBORN_MATSAVE_OLD")) else {
            return if m.bare { self.put_unkeyed(who, &m.mat) } else { self.put_materials(who, &m.mat, None) };
        };
        for &i in who {
            self.put_material(i, m.mat.clone());
        }
        let made = self.give_records(who, &[]).then(|| {
            let mut w = br3write::Writer::new(self.source.as_ref()?.0.clone())?;
            let src = br3write::Writer::new(bytes.to_vec())?;
            let mut done = Vec::new();
            for &i in who {
                let to = self.record_of(i)?;
                matsave::copy(&mut w, to, &src, b)?;
                done.push((i, to));
            }
            Some((w, done))
        });
        match made.flatten() {
            Some((w, done)) => self.adopt_materials(w, done),
            None => self.put_materials(who, &m.mat, None),
        }
    }

    /// Objects ▸ Edit Material…: open the Materials Lab on the selected object.
    pub fn open_matlab(&mut self) {
        // Nothing selected: real Bryce still opens the lab (Ctrl+M), on its own sphere with its
        // default material (dockworld4, a click that selected nothing; real/labcube/labdump.bin:
        // the selection slot holds the lab sphere, identity m1, m2 1.25 at y 1.26, material 0.498
        // grey, diffusion 1, ambience 0.1965; lab.png shows 100 / 19.7). close_matlab applies
        // nothing without a selection. REBORN_LAB_NEEDSEL refuses as before.
        let need_sel = reborn_core::envflag::flag("REBORN_LAB_NEEDSEL");
        let Some(sc) = self.scene_data.as_ref().filter(|_| self.selected.is_some() || !need_sel) else {
            eprintln!("bryce-reborn: select an object to edit its material");
            return;
        };
        let o = self.selected.and_then(|i| sc.objects.get(i));
        // A group: real Bryce opens the lab on the document's default material, not the first
        // member's (lighttut, the lighthouse group selected; the lab copy's material in
        // labgrp/labdump.bin is 0.498 grey, diffusion 1, ambience 0.1965; the base's own is 0.953
        // white). Several objects: on the first one's (real/nc3).
        // REBORN_LAB_MULTIDEF: on the default for them too, as before.
        let on = self.lab_object();
        let mat = match on.and_then(|i| sc.objects.get(i)) {
            Some(o) => o.material.clone(),
            None if o.is_none() && self.def_mat.is_none() => matlab::MatLab::lab_floor(),
            None => self.default_material(),
        };
        let Some(mut l) = matlab::MatLab::open(&self.bryce, &mat) else { return };
        l.own_sky = Some(sc.sky.clone());
        if sc.sky.flags & 0x200 != 0 && !reborn_core::envflag::flag("REBORN_SUNLINK_WORLD") {
            let f = (sc.camera.target - sc.camera.position).normalize();
            let r = sc.camera.up.unwrap_or(Vec3::Y).cross(f).normalize();
            let s = sc.sky.sun_dir;
            l.own_sun = Some(Vec3::new(s.dot(r), s.dot(f.cross(r)), s.dot(f))).filter(|v| v.is_finite());
        }
        if let Some(o) = o.filter(|_| !reborn_core::envflag::flag("REBORN_LAB_SPHEREPREVIEW")) {
            l.sel_shape = Some(o.shape.clone());
            if let Some(x) = &o.xform {
                let w = x.to_local.inverse();
                l.sel_size = Vec3::new(w.x_axis.length(), w.y_axis.length(), w.z_axis.length());
            }
            l.preview_shape = 3;
            l.update_preview();
        }
        // The status line is for where the pointer is, without its moving (real/li2 s1).
        let (cx, cy) = self.ws_cursor();
        l.motion(cx - lab_x(), cy - lab_y());
        l.at_time = self.time;
        l.key_times = on.and_then(|i| self.record_of(i)).and_then(|b| {
            let w = br3write::Writer::new(self.source.as_ref()?.0.clone())?;
            matsave::key_times(&w, b)
        }).unwrap_or_default();
        l.pictures = self.lab_pictures();
        self.matlab = Some(l);
        self.lab_clock();
    }

    /// The lab's guide, clock, key and memory dots, after the time or they changed.
    pub fn lab_clock(&mut self) {
        let t = self.time;
        if self.matlab.as_ref().is_some_and(|l| l.at_time != t) {
            self.mat_time();
        }
        let key = self.mat_key();
        let (guide, clock, dots) = ((self.anim[0], self.time), timecode(self.time, self.anim[1] as f32), self.time_dots.shown());
        if let Some(l) = self.matlab.as_mut() {
            l.guide = (guide.0 as f32, guide.1);
            l.clock = clock;
            l.dots = dots;
            l.key_here = key;
        }
    }

    /// The document's time has moved under the open lab: what was done at the last one is kept, as
    /// keys with Auto Key on, and the lab shows the material as it is now (real/lj5 s22: back at 0
    /// after 40 typed at 25 s the diffusion is 100 again).
    fn mat_time(&mut self) {
        let (t, auto) = (self.time, self.auto_key);
        let Some(l) = self.matlab.as_mut() else { return };
        l.end_step(auto, false);
        let steps = l.steps.clone();
        let one = self.lab_object();
        let rec = one.and_then(|i| self.rec_after(i, &steps));
        if let Some(l) = self.matlab.as_mut() {
            l.at_other_time(t, rec);
        }
    }

    /// Object `i`'s material at this time once `steps` are done.
    fn rec_after(&mut self, i: usize, steps: &[Step]) -> Option<MatRec> {
        if steps.is_empty() {
            return self.scene_data.as_ref()?.objects.get(i).map(|o| MatRec::of(&o.material));
        }
        let (bytes, b) = self.with_steps(i, steps)?;
        let imp = reborn_core::br3::import_at(bytes, Some(self.time)).ok()?;
        let k = imp.sources.iter().position(|s| s.as_ref().is_some_and(|s| s.block == b))?;
        Some(MatRec::of(&imp.scene.objects[k].material))
    }

    /// The open file with `steps` on object `i`'s material, and the object's record.
    fn with_steps(&mut self, i: usize, steps: &[Step]) -> Option<(Vec<u8>, u32)> {
        if !self.give_records(&[i], &[]) {
            return None;
        }
        let b = self.record_of(i)?;
        let mut w = br3write::Writer::new(self.source.as_ref()?.0.clone())?;
        matsave::write(&mut w, b, steps)?;
        Some((w.serialize(), b))
    }

    fn record_of(&self, i: usize) -> Option<u32> {
        let k = self.links.get(i).copied().flatten()?;
        self.source.as_ref()?.1.get(k)?.as_ref().map(|s| s.block)
    }

    /// Whether the lab's material has a key at this time: its own tracks count, and one without any
    /// has got them with keys at 0 by the lab's opening (`matsave`).
    fn mat_key(&self) -> bool {
        let Some(l) = &self.matlab else { return false };
        let on = |t: f64| (t - self.time).abs() < 1e-4;
        if l.key_drop {
            return false;
        }
        if l.key_all || self.auto_key && l.touched() || l.steps.iter().rev().find(|s| on(s.time)).is_some_and(|s| !s.drop && (s.key || s.all)) {
            return true;
        }
        if l.key_times.is_empty() { on(0.0) } else { l.key_times.iter().any(|t| on(*t)) }
    }

    /// A menu over the lab has gone: its status line goes by the pointer again (real/lj1 s5).
    pub fn lab_pointer(&mut self) {
        let (cx, cy) = self.ws_cursor();
        if let Some(l) = self.matlab.as_mut() {
            l.motion(cx - lab_x(), cy - lab_y());
        }
    }

    /// The lab's key icon and guide after anything done in it, by the mouse or by keys.
    pub fn mat_keyed(&mut self) {
        // With Auto Key a change is a key at once, and the icon lights (real/lj5 s18).
        let key = self.mat_key();
        let auto = self.auto_key;
        if let Some(l) = self.matlab.as_mut() {
            l.key_here = key;
            // A key past the end makes the animation as long (0x4b7779, 0x515a70; real/lj5 s18).
            if key && l.at_time == self.time && self.time > self.anim[0] as f64 && (l.key_all || auto && l.touched()) {
                self.anim[0] = self.time;
                l.guide.0 = self.time as f32;
            }
        }
    }

    /// What the lab asked for: a menu, an editor on one of its trays, the time.
    pub fn lab_request(&mut self) {
        use matlab::Ask;
        let ask = self.matlab.as_mut().and_then(|l| l.request.take());
        self.mat_keyed();
        let Some(ask) = ask else { return };
        match ask {
            Ask::Menu { owner, items, ticks, x, y } => {
                self.popup = Some((owner, items, lab_x() + x, lab_y() + y));
                self.popup_ticks = ticks;
                self.popup_sub = None;
            }
            // The T and P buttons' editors: a texture's in the Deep Texture Editor, a picture's in
            // the picture editor (0x4bd180).
            Ask::Deep(k) => match self.matlab.as_ref().and_then(|l| l.tray(k).cloned()) {
                Some(Tex::Proc(t)) => {
                    if let Some(p) = reborn_core::bnoise::Perm::shared() {
                        self.dte = dte::Dte::open(&self.bryce, &t, std::sync::Arc::new(p.clone()));
                        self.dte_slot = Some(k);
                    }
                }
                Some(Tex::Pict(p)) => self.lab_picture(k, Some(p.image.clone())),
                None => {}
            },
            Ask::Picture(k) => self.lab_picture(k, None),
            Ask::Materials => {
                self.command_core("matlib");
            }
            Ask::Textures(k) => {
                if let Some(Tex::Proc(t)) = self.matlab.as_ref().and_then(|l| l.tray(k).cloned()) {
                    if let Some(mut l) = objlib::ObjLib::load(&self.bryce, objlib::Kind::Textures) {
                        l.current = objlib::texture_preview(&t);
                        l.tray = (k, matsave::texture_record(&Tex::Proc(t)).map_or(Vec::new(), |r| r.0));
                        let fonts = &self.ws.fonts;
                        self.form = l.open(&self.bryce, &|f, s, z| objlib::measure(fonts, f, s, z)).map(|f| ("texlib".to_string(), f));
                        self.objlib = Some(l);
                    }
                }
            }
            Ask::Time(n) => {
                let alt = self.modifiers.alt_key();
                match n {
                    "stop" => self.playing = None,
                    "add key" | "del key" => {
                        if let Some(l) = self.matlab.as_mut() {
                            (l.key_all, l.key_drop) = if n == "add key" && !alt { (true, false) } else { (false, true) };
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
                self.lab_clock();
            }
            Ask::Scrub(dx) => {
                self.scrub(dx);
                self.lab_clock();
            }
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn lab_picture(&mut self, k: usize, cur: Option<std::sync::Arc<reborn_core::picture::Image>>) {
        self.open_pictures(cur);
        if let Some(l) = self.matlab.as_mut() {
            l.pict_tray = Some(k);
        }
    }

    /// An item of one of the lab's menus.
    pub fn mat_choose(&mut self, owner: &str, item: &str, row: Option<usize>, group: Option<usize>) {
        if owner == "mat time" {
            self.command_core("aset");
        } else if let Some(l) = self.matlab.as_mut() {
            l.choose(owner, item, row, group);
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Close the lab; `apply` puts the edited material on every selected object (0x4b89a0). One
    /// left as it was changes nothing. REBORN_LAB_ONEOBJ: on the first one alone, as before.
    pub fn close_matlab(&mut self, apply: bool) {
        let Some(mut lab) = self.matlab.take() else { return };
        lab.end_step(self.auto_key, true);
        let sel = if reborn_core::envflag::flag("REBORN_LAB_ONEOBJ") { self.selected.into_iter().collect() } else { self.sel_all() };
        // OK writes the material whatever was done, which gives it all its tracks (real/nc2).
        // REBORN_LAB_OKBARE: nothing with nothing changed, as before.
        let bare = reborn_core::envflag::flag("REBORN_LAB_OKBARE");
        if apply && !sel.is_empty() && (lab.changed() || sel.len() > 1 || !bare) {
            self.checkpoint();
            let m = lab.material();
            let on = self.lab_object().filter(|i| sel.contains(i));
            let first = on.unwrap_or(sel[0]);
            let mut steps = std::mem::take(&mut lab.steps);
            if steps.is_empty() {
                steps.push(Step { time: self.time, old: lab.start.clone(), new: lab.rec.clone(), key: false, all: false, drop: false, still: false });
            }
            // What the lab began with was not this object's own: all of it is put on it.
            self.put_materials(&[first], &m, on.map(|_| steps));
            let whole = self.whole_material(first);
            let rest: Vec<usize> = sel.iter().copied().filter(|&i| i != first).collect();
            if let (Some(w), false) = (&whole, rest.is_empty()) {
                self.put_whole(&rest, w);
            }
            self.def_mat = whole;
            self.rendered = false;
        } else if apply && sel.is_empty() {
            self.def_mat = Some(WholeMat { mat: lab.material(), from: None, bare: false });
        }
        self.refresh();
        // The status text is empty until something else is said (real/lj3 s14, lj4 s18, lj2 s15).
        // REBORN_CANCEL_COUNTS: the counts, as before.
        if !reborn_core::envflag::flag("REBORN_CANCEL_COUNTS") {
            self.ws.info = Vec::new();
        }
    }

    /// Material `m` on object `i`, placed as the importer places a file's.
    pub fn put_material(&mut self, i: usize, m: reborn_core::material::Material) {
        let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) else { return };
        // The share of its size a cone light's beam reaches stays the object's own.
        let unit = o.material.volume.as_ref().and_then(|v| v.exact.as_ref()).map(|e| e.unit);
        o.material = m;
        if let (Some(u), Some(e)) = (unit, o.material.volume.as_mut().and_then(|v| v.exact.as_mut())) {
            e.unit = u;
        }
        o.place_textures();
        if let Some(Some(k)) = self.links.get(i) {
            self.mat_edited.insert(*k);
        }
    }

    /// Material `m` on the objects `who`, in the file's records at once with its textures and, with
    /// Auto Key on, keys at this time; `steps`: what was done to it in the lab. What has no place
    /// in the file yet stays as it is here (a picture from the disk).
    /// REBORN_MATSAVE_OLD: values only, on Save, as before.
    pub fn put_materials(&mut self, who: &[usize], m: &reborn_core::material::Material, steps: Option<Vec<Step>>) {
        let new = MatRec::of(m);
        let was: Vec<(usize, MatRec)> = who.iter().filter_map(|&i| Some((i, MatRec::of(&self.scene_data.as_ref()?.objects.get(i)?.material)))).collect();
        for &i in who {
            self.put_material(i, m.clone());
        }
        // A light's body has no record of its own.
        let was: Vec<_> = was.into_iter().filter(|(i, _)| self.scene_data.as_ref().is_none_or(|s| !s.light_volumes.contains(i))).collect();
        if was.is_empty() || bake::off() || reborn_core::envflag::flag("REBORN_MATSAVE_OLD") {
            return;
        }
        let ids: Vec<usize> = was.iter().map(|w| w.0).collect();
        if !self.give_records(&ids, &[]) {
            return;
        }
        let Some(mut w) = self.source.as_ref().and_then(|(b, _)| br3write::Writer::new(b.clone())) else { return };
        let mut done = Vec::new();
        for (i, old) in was {
            let one = [Step { time: self.time, old, new: new.clone(), key: self.auto_key, all: false, drop: false, still: false }];
            let Some(b) = self.record_of(i) else { continue };
            let mut to = br3write::Writer::new(w.serialize());
            let ok = to.as_mut().and_then(|to| matsave::write(to, b, steps.as_deref().unwrap_or(&one)));
            match (ok, to) {
                (Some(()), Some(to)) => {
                    w = to;
                    done.push((i, b));
                }
                _ => eprintln!("bryce-reborn: this material could not be put into the file yet"),
            }
        }
        self.adopt_materials(w, done);
    }

    /// Material `m` on the objects `who` without any track they have not got.
    pub fn put_unkeyed(&mut self, who: &[usize], m: &reborn_core::material::Material) {
        for &i in who {
            let Some(old) = self.scene_data.as_ref().and_then(|s| s.objects.get(i)).map(|o| MatRec::of(&o.material)) else { continue };
            self.put_materials(&[i], m, Some(vec![Step { time: self.time, old, new: MatRec::of(m), key: false, all: false, drop: false, still: true }]));
        }
    }

    /// The file `w`, in which the materials of these objects (and their records) are new.
    fn adopt_materials(&mut self, w: br3write::Writer, done: Vec<(usize, u32)>) {
        if done.is_empty() || self.rebase_source(w.serialize()).is_none() {
            return;
        }
        let Some(imp) = self.source.as_ref().and_then(|(b, _)| self.import_here(b.clone()).ok()) else { return };
        for (i, b) in done {
            let Some(k) = self.links.get(i).copied().flatten() else { continue };
            let Some(j) = imp.sources.iter().position(|s| s.as_ref().is_some_and(|s| s.block == b)) else { continue };
            self.put_material(i, imp.scene.objects[j].material.clone());
            if let Some(o) = self.orig_materials.get_mut(k) {
                *o = imp.scene.objects[j].material.clone();
            }
            self.mat_edited.remove(&k);
        }
    }

    /// Texture `t` for object `i` from an editor opened on it by itself: in place of the one that
    /// drives its colour, or in tray A where there was none.
    pub fn put_texture(&mut self, i: usize, t: Tex) {
        let Some(o) = self.scene_data.as_ref().and_then(|s| s.objects.get(i)) else { return };
        let mut rec = MatRec::of(&o.material);
        let c = &mut rec.ch[matrec::DIFFUSE];
        match c.tex[0].clone() {
            Some(old) => rec.replace(&old, &t),
            None => {
                c.sel = matrec::SEL_ONE[0];
                c.tex[0] = Some(t);
                rec.mark_textured();
            }
        }
        self.put_materials(&[i], &rec.material(), None);
    }
}
