//! The Pictures window in the app: the document's list of pictures, what opens the window, and what
//! its OK does.

use super::*;
use crate::pictedit::{Pict, PictEdit, Want};
use matui::WholeMat;
use reborn_core::matrec::{self, MatRec, Tex};
use reborn_core::picture::PictTexture;
use std::sync::Arc;

/// Buttons whose work waits for an answer, by the dialog's command.
const ASK: &str = "pictask ";
/// The extension of a picture list file, and the name one is offered to be saved under.
const LIST: (&str, &str) = ("lst", "2DTexture.lst");

/// A new texture of a picture (0x5c81a0): laid across the object as it is, under the picture's name.
pub fn texture_of(p: &Pict) -> Tex {
    let mapping = reborn_core::btexture::Mapping { mode: 2, flags: 0, scale: [0.0; 3], offset: [0.0; 3], quat: [0.0, 0.0, 0.0, 1.0], picture: true };
    Tex::Pict(Arc::new(PictTexture { mapping, image: p.image.clone(), name: p.name.clone(), raw: Vec::new(), home: Default::default() }))
}

/// What OK does to a material (0x4cff30): the picture gives its diffuse and ambient colour and, by
/// its alpha, how clear it is, and the clear parts are blended (flag 8).
fn wear(m: &reborn_core::material::Material, t: &Tex) -> reborn_core::material::Material {
    let mut r = MatRec::of(m);
    for c in [matrec::DIFFUSE, matrec::AMBIENT, matrec::V_TRANSPARENCY] {
        r.ch[c].sel = matrec::SEL_ONE[0];
        r.ch[c].tex[0] = Some(t.clone());
    }
    r.mark_textured();
    r.flags |= 8;
    r.material()
}

impl App {
    /// The document's pictures: the file's, or the one every document starts with (0x4211a0).
    pub fn take_pictures(&mut self, file: &[(String, Arc<reborn_core::picture::Image>)]) {
        self.pict_list = file.iter().map(|(name, image)| Pict { name: name.clone(), image: image.clone() }).collect();
        self.first_picture();
    }

    fn first_picture(&mut self) {
        if self.pict_list.is_empty() {
            self.pict_list.extend(pictedit::default_picture(&self.bryce));
        }
    }

    /// The 2D Picture icon: the window first, the face at its OK.
    pub fn new_picture(&mut self) {
        self.open_pictures(None);
        PICT_NEW.store(self.pictedit.is_some(), std::sync::atomic::Ordering::Relaxed);
    }

    /// The window has the mouse: none of what it opened is over it.
    pub fn pictures_open(&self) -> bool {
        self.pictedit.is_some() && self.browse.is_none() && self.form.is_none() && self.overlay.is_none() && self.popup.is_none()
    }

    /// Where the pointer is counts without its moving: a dialog over the window is gone (real/pa2
    /// s5, pa9 s7).
    pub fn pictures_hover(&mut self) {
        if self.pictures_open() {
            let (x, y) = self.pictures_at();
            self.pictedit.as_mut().unwrap().motion(x, y);
        }
    }

    /// The pointer's place in the window.
    pub fn pictures_at(&self) -> (i32, i32) {
        let (x, y) = self.ws_cursor();
        (x - (ws_w() as i32 - pictedit::W) / 2, y - (ws_h() as i32 - pictedit::H) / 2)
    }

    pub fn open_pictures(&mut self, on: Option<Arc<reborn_core::picture::Image>>) {
        self.first_picture();
        self.pictedit = PictEdit::open(&self.bryce, self.pict_list.clone(), on.as_ref());
    }

    /// The pictures the lab's menus and P button choose among.
    pub fn lab_pictures(&mut self) -> Vec<(String, Tex)> {
        self.first_picture();
        self.pict_list.iter().map(|p| (p.name.clone(), texture_of(p))).collect()
    }

    pub fn pictedit_result(&mut self, r: matlab::LabResult) {
        if let Some(w) = self.pictedit.as_mut().and_then(|p| p.want.take()) {
            self.picture_want(w);
        }
        match r {
            matlab::LabResult::None => return,
            matlab::LabResult::Redraw => {}
            matlab::LabResult::Ok => {
                let made = PICT_NEW.swap(false, std::sync::atomic::Ordering::Relaxed);
                let p = self.close_pictures();
                if self.tedit.is_some() {
                    p.iter().for_each(|p| self.terrain_picture(&p.image));
                    return self.redraw_window();
                }
                if self.lightlab.as_ref().is_some_and(|l| l.1.want_picture) {
                    self.lightlab_picture(p.as_ref());
                } else if let Some(k) = self.matlab.as_mut().and_then(|l| l.pict_tray.take()) {
                    // Opened from the Materials Lab: into the tray it came from, laid as the picture
                    // that was there (0x4b72f4).
                    if let (Some(p), Some(l)) = (&p, self.matlab.as_mut()) {
                        l.set_tray(k, texture_of(p), true);
                    }
                    self.mat_keyed();
                } else if let Some(p) = p {
                    self.wear_picture(&p, made);
                }
            }
            matlab::LabResult::Cancel => {
                PICT_NEW.store(false, std::sync::atomic::Ordering::Relaxed);
                self.close_pictures();
                self.lightlab_picture(None);
                if let Some(l) = self.matlab.as_mut() {
                    l.pict_tray = None;
                }
            }
        }
        self.redraw_window();
    }

    fn redraw_window(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// A picture's brightness as the heights of the Terrain Editor's source it was asked for.
    pub fn terrain_picture(&mut self, img: &reborn_core::picture::Image) {
        let k = self.tpic_src;
        if let Some(ed) = self.tedit.as_mut() {
            let n = ed.field.res;
            ed.set_source(k, tedit::heights_from_image(img, n));
        }
    }

    /// The window goes; what it did to the list stays, cancelled or not. The chosen picture.
    fn close_pictures(&mut self) -> Option<Pict> {
        let pe = self.pictedit.take()?;
        let p = pe.chosen();
        self.pict_list = pe.list;
        self.swap_pictures(&pe.changed);
        let l = self.lab_pictures();
        if let Some(lab) = self.matlab.as_mut() {
            lab.pictures = l;
        }
        p
    }

    /// OK in the main window: every selected object and the document's own material wear the picture
    /// (0x4cfd20), the new face of the 2D Picture icon first made to its proportions (0x41be80). One
    /// step for Undo (real/pict_c_ok s6).
    fn wear_picture(&mut self, p: &Pict, made: bool) {
        if made {
            PICT_SHAPE.with(|s| s.set((p.image.w as f64, p.image.h as f64)));
            self.checkpoint();
            if !self.create("2d pict") {
                return;
            }
        }
        let who = self.sel_all();
        if !made && !who.is_empty() {
            self.checkpoint();
        }
        // The document's own material is 0.499 grey in a file (real/ns_cub, pa1).
        let own = self.def_mat.as_ref().map_or_else(matlab::MatLab::lab_floor, |m| m.mat.clone());
        if made && self.def_mat.is_none() && self.give_records(&who, &[]) {
            who.iter().for_each(|&i| self.put_material(i, own.clone()));
        }
        let t = texture_of(p);
        for i in who {
            if let Some(m) = self.scene_data.as_ref().and_then(|s| s.objects.get(i)).map(|o| wear(&o.material, &t)) {
                self.put_unkeyed(&[i], &m);
            }
        }
        self.def_mat = Some(WholeMat::plain(wear(&own, &t)));
        self.rendered = false;
        self.refresh();
    }

    /// Pictures changed in the window change wherever they are used, in the file too.
    fn swap_pictures(&mut self, changed: &[(Arc<reborn_core::picture::Image>, Arc<reborn_core::picture::Image>)]) {
        if changed.is_empty() {
            return;
        }
        let swap = |m: &reborn_core::material::Material| {
            let mut r = MatRec::of(m);
            let olds: Vec<Tex> = r.textures().into_iter().cloned().collect();
            let mut any = false;
            for t in olds {
                let Tex::Pict(p) = &t else { continue };
                if let Some((_, new)) = changed.iter().find(|c| Arc::ptr_eq(&c.0, &p.image)) {
                    let mut q = (**p).clone();
                    q.image = new.clone();
                    r.replace(&t, &Tex::Pict(Arc::new(q)));
                    any = true;
                }
            }
            any.then(|| r.material())
        };
        let new: Vec<_> = self.scene_data.iter().flat_map(|s| s.objects.iter().enumerate()).filter_map(|(i, o)| Some((i, swap(&o.material)?))).collect();
        self.rendered &= new.is_empty();
        for (i, m) in new {
            self.put_material(i, m);
        }
        if let Some(m) = self.def_mat.as_ref().and_then(|d| swap(&d.mat)) {
            self.def_mat = Some(WholeMat::plain(m));
        }
        if let Some((b, _)) = &mut self.source {
            if let Some(mut w) = reborn_core::br3write::Writer::new(b.clone()) {
                if changed.iter().filter(|c| reborn_core::br3write::change_picture(&mut w, &c.0, &c.1)).count() > 0 {
                    *b = w.serialize();
                }
            }
        }
        self.update_doc();
    }

    fn picture_want(&mut self, w: Want) {
        let dialog = |f: Option<form::Form>, cmd: String| f.map(|f| (cmd, f));
        match w {
            Want::Load(which) => {
                self.command_core(&format!("pe_{which}"));
            }
            Want::OpenList => {
                self.browse = Some(("pe_list".into(), browser::Browser::open("Open List", &self.list_folder(), &[LIST.0])));
            }
            Want::SaveList => {
                self.browse = Some(("pe_save".into(), browser::Browser::save_as("Save List", &self.list_folder(), &[LIST.0], LIST.1)));
            }
            // The question the preset libraries ask too (real/pa9).
            Want::Ask(n) => {
                let f = form::Form::open_on(&self.bryce, "deletepreset.dat", &[], &[], &[], &[], [236, 236, 236, 255]).map(|mut f| {
                    f.overlay_own("delete", "delete normal");
                    f.overlay_own("cancel", "cancel normal");
                    f
                });
                self.form = dialog(f, format!("{ASK}{n}"));
            }
            Want::Rename(name) => {
                let f = form::Form::open_on(&self.bryce, "savereplacetxt.dat", &[], &[], &[], &["replace"], [255, 255, 255, 255]).map(|mut f| {
                    f.set_buttons("save ok", "save cancel");
                    f.overlay_own("save ok", "ok normal");
                    f.overlay_own("save cancel", "cancel normal");
                    f.labels.push(("save info text".into(), "Rename Pict".into()));
                    f.texts.push(("save text edit".into(), name));
                    f.text_left = vec!["save text edit".into()];
                    f.focus_text("save text edit");
                    f
                });
                self.form = dialog(f, "pictname".into());
            }
        }
    }

    fn list_folder(&self) -> std::path::PathBuf {
        let d = userpresets::dir();
        std::fs::create_dir_all(&d).ok();
        d
    }

    /// A dialog of the window's was closed. False: `cmd` is not one of its.
    pub fn picture_answer(&mut self, cmd: &str, f: &form::Form, ok: bool) -> bool {
        let name = cmd == "pictname";
        if !name && !cmd.starts_with(ASK) {
            return false;
        }
        if let (true, Some(pe)) = (ok, self.pictedit.as_mut()) {
            if name {
                pe.rename(&f.text_now("save text edit"));
            } else {
                pe.agreed(&cmd[ASK.len()..]);
            }
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
        true
    }

    /// A file was chosen for the window: a picture for one of its three, or a list.
    pub fn picture_file(&mut self, which: &str, p: &std::path::Path) {
        let said = |s: String| Some(format!("PICTURES\n{s}"));
        if which == "save" {
            let list: Vec<_> = self.pictedit.iter().flat_map(|e| e.list.iter()).map(|p| (p.name.clone(), p.image.clone())).collect();
            let p = p.with_extension(LIST.0);
            let made = self.source.as_ref().and_then(|(b, _)| reborn_core::presetfile::pictures(b, &list)).ok_or_else(|| std::io::Error::other("no document to write it from"));
            if let Err(e) = made.and_then(|b| std::fs::write(&p, b)) {
                self.overlay = said(format!("Can't write {}: {e}", p.display()));
            }
            return;
        }
        let Some(pe) = self.pictedit.as_mut() else { return };
        if which == "list" {
            match std::fs::read(p).ok().and_then(|b| reborn_core::br3::pictures_in(&b)) {
                Some(l) => pe.append(l.into_iter().map(|(name, image)| Pict { name, image }).collect()),
                None => self.overlay = said(format!("Can't read {}", p.display())),
            }
        } else if let Some(img) = load_image(p) {
            pe.loaded(which, &p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), img);
        } else {
            self.overlay = said(format!("Can't read {}", p.display()));
        }
    }
}
