//! Convert Object, the double arrow at the top right of the Edit palette (Bryce 3D.exe 0x433670).
//!
//! Held, it shows a strip of sixteen shapes, its right end on the button's (duck: x 574..860;
//! real/bt1 s8). The one under the pointer lights up, and the button let go on it converts the
//! selection; let go elsewhere it does nothing (s10).
//!
//! The conversion (0x4305c0) makes a new object of the shape for every selected one that is not
//! of it already, nor a camera or path (a group's members are converted, the group stays). The new
//! one takes the material, the attributes, the family, the tracks, the place and turn, the links and
//! the group of the old (0x435dc0, 0x4363a0) and a size that makes it as wide, high and deep
//! (0x435f90): the sizes of the two shapes' own boxes are divided, a side of none counting as the
//! smaller of the other two, a torus made as high as its smaller factor (real/cs1: 2.008 where the
//! factors are 2.088 and 2.008) and one converted taken for a quarter as thick as it is wide. The old ones are deleted, the new ones selected.
//! Alt held makes a slab where Plane is picked (0x433d0e).
//! REBORN_CONVERT_OLD: a menu of six shapes put in the old one's place, as before.

use crate::App;
use reborn_core::glam::{Mat3, Vec3};
use reborn_core::links::Link;
use reborn_core::scene::{Shape, Xform};

/// The strip's shapes: what the palette calls them and the Create palette's icon for each.
pub const TO: [(&str, &str); 16] = [
    ("convert to plane", "ground plane"),
    ("convert to terrain", "terrain"),
    ("convert to stone", "stone"),
    ("convert to sym lattice", "sym lattice"),
    ("convert to sphere", "sphere"),
    ("convert to torus", "torus"),
    ("convert to cylinder", "cylinder"),
    ("convert to cube", "cube"),
    ("convert to pyramid", "pyramid"),
    ("convert to cone", "cone"),
    ("convert to disk", "2d Hdisk"),
    ("convert to square", "2d Hface"),
    ("convert to radial light", "radial light"),
    ("convert to spot light", "spotlight"),
    ("convert to square spot light", "square spotlight"),
    ("convert to parallel light", "parallel light"),
];

pub fn off() -> bool {
    reborn_core::envflag::flag("REBORN_CONVERT_OLD")
}

/// The strip while it is up.
#[derive(Clone, Copy)]
pub struct Strip {
    pub palette: usize,
    /// Its top left corner.
    pub x: i32,
    pub y: i32,
    /// The lit shape's element.
    pub lit: Option<usize>,
}

/// The turn (and shear) without the size, and the size, of a matrix of columns.
fn parts(m: Mat3) -> (Mat3, Vec3) {
    let x = m.x_axis;
    let ex = x.normalize_or(Vec3::X);
    let y = m.y_axis - ex * m.y_axis.dot(ex);
    let ey = y.normalize_or(ex.any_orthonormal_vector());
    let ez = ex.cross(ey);
    let s = Vec3::new(x.length(), y.length(), m.z_axis.dot(ez));
    let d = |v: f32| if v.abs() < 1e-9 { 1.0 } else { 1.0 / v };
    (m * Mat3::from_diagonal(Vec3::new(d(s.x), d(s.y), d(s.z))), s)
}

/// 0x435f90: the sizes of the new object, from the old one's (size, box) and the new one's box. It
/// goes by the first matrix alone; `by`, what the keys make of it, stays: the duck's water plane, its
/// box 20 across and flat, its keys 0.8, 2 and 0.8, makes a pyramid 16 x 40 x 16 (real/cs4). A new
/// object's own first matrix has size 1 (the skull made a sphere, a disk, then a cylinder is 8.032
/// high, as deep as it is, real/cs3).
fn sizes(old: (Vec3, Vec3), new: Vec3, by: Vec3, was_torus: bool, torus: bool) -> Vec3 {
    let fill = |mut v: Vec3| {
        for k in 0..3 {
            if v[k] == 0.0 {
                v[k] = v[(k + 1) % 3].min(v[(k + 2) % 3]);
            }
        }
        v
    };
    let o = (old.0 * old.1 / by).abs();
    let mut n = fill(new.abs());
    if was_torus {
        n.y = n.x.min(n.z) * 0.25;
    }
    let mut r = fill(o / n);
    if torus {
        r.y = r.x.min(r.z);
    }
    by * r
}

/// The new light `k` in the family of what it was.
fn b_family(sc: &mut reborn_core::scene::Scene, from: Link, k: usize) {
    let wire = match from {
        Link::Obj(i) => Some(sc.objects[i].wire.unwrap_or(crate::family::COLOURS[0])),
        Link::Light(j) => sc.lights[j].wire,
        _ => return,
    };
    sc.lights[k].wire = wire;
}

/// The size of a shape's own box. Endless planes count 10 x 10 (see `fit_box`).
fn extent(o: &reborn_core::scene::Object) -> Vec3 {
    match &o.shape {
        Shape::Plane { .. } => Vec3::new(10.0, 0.0, 10.0),
        Shape::Cube { min, max } if min.x <= -1000.0 => Vec3::new(10.0, max.y - min.y, 10.0),
        Shape::Disk | Shape::Square => Vec3::new(1.0, 0.0, 1.0),
        Shape::Cube { min, max } => *max - *min,
        _ => {
            let (a, b) = App::local_box_of(o, true);
            b - a
        }
    }
}

impl App {
    /// The object's keys, made here or the file's, and whether there is more to them (`ObjKeys::read`).
    fn keys_of(&self, i: usize) -> Option<(reborn_core::objkeys::ObjKeys, bool)> {
        self.keys.get(&i).cloned().map(|k| (k, false)).or_else(|| {
            let (b, v) = self.source.as_ref()?;
            let s = v.get(self.links.get(i).copied().flatten()?)?.as_ref()?;
            reborn_core::objkeys::ObjKeys::read(&reborn_core::br3write::Writer::new(b.clone())?, s)
        })
    }

    /// The arrow pressed: the strip comes up.
    pub fn convert_press(&mut self, pi: usize, ei: usize) {
        let p = &self.ws.palettes[pi];
        let r = p.rect(ei);
        let w = p.ui.images.get("convert object selected").map_or(286, |i| i.w as i32);
        self.ws.convert = Some(Strip { palette: pi, x: p.x + r.right - w, y: p.y + r.top, lit: None });
        self.convert_move();
    }

    /// The pointer over the strip.
    pub fn convert_move(&mut self) {
        let (x, y) = self.ws_cursor();
        let Some(mut s) = self.ws.convert else { return };
        let els = &self.ws.palettes[s.palette].ui.elements;
        // From the last to the first, both edges in (0x433761).
        s.lit = (0..els.len()).rev().find(|&k| {
            let r = &els[k].rect;
            els[k].name.starts_with("convert to ") && (r.left..=r.right).contains(&(x - s.x)) && (r.top..=r.bottom).contains(&(y - s.y))
        });
        self.ws.convert = Some(s);
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// The arrow let go.
    pub fn convert_release(&mut self) {
        let Some(s) = self.ws.convert.take() else { return };
        if let Some(k) = s.lit {
            let name = self.ws.palettes[s.palette].ui.elements[k].name.clone();
            self.convert_to(&name);
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    pub fn convert_to(&mut self, name: &str) {
        let Some(&(_, icon)) = TO.iter().find(|t| t.0 == name) else { return };
        let icon = if icon == "ground plane" && self.modifiers.alt_key() { "ground slab" } else { icon };
        let (objs, lights) = (self.sel_all(), self.lights_selected());
        // A step even where nothing changes (real/cv2 s15: Convert with nothing selected, then
        // Ctrl+Z, and the conversion undone before stays undone).
        self.checkpoint();
        if objs.is_empty() && lights.is_empty() {
            return;
        }
        self.pad();
        let light_kind = |l: &reborn_core::scene::Light| match l.kind {
            reborn_core::scene::LightKind::Radial => "radial light",
            reborn_core::scene::LightKind::Spot => "spotlight",
            reborn_core::scene::LightKind::SquareSpot => "square spotlight",
            _ => "parallel light",
        };
        // The selection palette's types, in its icons' order.
        let kind = ["ground slab", "ground plane", "terrain", "stone", "sym lattice", "sphere", "torus", "cylinder", "cube", "pyramid", "cone", "2d Hdisk", "2d Hface"].iter().position(|n| *n == icon);
        // Any mesh will do for a stone (0x434131).
        let same: Vec<usize> = objs.iter().copied().filter(|&i| self.sel_type_of(i) == kind && kind.is_some() || icon == "stone" && self.sel_type_of(i).is_none()).collect();
        let frame = |l: &reborn_core::scene::Light| {
            let (m, c) = reborn_core::wire::light_record(l);
            (if matches!(l.kind, reborn_core::scene::LightKind::Radial | reborn_core::scene::LightKind::Spot) { m * 2.0 } else { m }, c)
        };
        let place = |o: &reborn_core::scene::Object| o.xform.map_or((Mat3::IDENTITY, Vec3::ZERO), |x| (x.to_local.inverse(), x.origin));
        let Some(sc) = &self.scene_data else { return };
        // What there is of each old one: its number, box, matrix, place.
        let volumes: Vec<usize> = sc.light_volumes.to_vec();
        let mut old: Vec<(Link, Vec3, Mat3, Vec3, bool)> = Vec::new();
        for &i in &objs {
            let Some(o) = sc.objects.get(i).filter(|_| !same.contains(&i) && !volumes.contains(&i)) else { continue };
            let (m, c) = place(o);
            old.push((Link::Obj(i), extent(o), m, c, matches!(o.shape, Shape::Torus { .. })));
        }
        for &k in &lights {
            let Some(l) = sc.lights.get(k).filter(|l| light_kind(l) != icon) else { continue };
            let (m, c) = frame(l);
            old.push((Link::Light(k), Vec3::ONE, m, c, false));
        }
        // Nothing of another shape: all stays as it is, selected (real/cv3 s7, the skull to Stone).
        if old.is_empty() {
            return;
        }
        // Undone, the old ones are back and nothing is selected (real/cv2 s9, s15).
        let steps = self.undo.len();
        if let Some(s) = self.undo.last_mut() {
            (s.selected, s.also, s.lit) = (None, Vec::new(), (None, Vec::new()));
            s.unselects = true;
        }
        // The original goes through its list from the last to the first.
        old.reverse();
        let (mut made, mut lit) = (Vec::new(), Vec::new());
        let mut take: Vec<(Link, Link)> = Vec::new();
        for (from, ext, m, c, torus) in old {
            crate::CONVERTING.store(true, std::sync::atomic::Ordering::Relaxed);
            let ok = self.create(icon);
            crate::CONVERTING.store(false, std::sync::atomic::Ordering::Relaxed);
            if !ok {
                continue;
            }
            let (turn, size) = parts(m);
            let ks = if let Link::Obj(i) = from { self.keys_of(i) } else { None };
            let by = ks.as_ref().map(|k| k.0.second_size(self.time).abs()).filter(|b| b.is_finite() && b.min_element() > 1e-9).unwrap_or(Vec3::ONE);
            self.pad();
            let Some(sc) = &mut self.scene_data else { break };
            let light = matches!(icon, "radial light" | "spotlight" | "square spotlight" | "parallel light");
            let to = if light { Link::Light(sc.lights.len() - 1) } else { Link::Obj(sc.objects.len() - 1) };
            match to {
                Link::Light(k) => {
                    let (m0, _) = frame(&sc.lights[k]);
                    let s = sizes((size, ext), Vec3::ONE, by, torus, false);
                    let n = turn * Mat3::from_diagonal(s);
                    // The family goes with it: the skull's grey, not a new light's yellow (real/cs5).
                    b_family(sc, from, k);
                    if let Link::Light(j) = from {
                        let (a, b) = (sc.lights[j].clone(), &mut sc.lights[k]);
                        (b.color, b.intensity, b.falloff, b.softness, b.gel) = (a.color, a.intensity, a.falloff, a.softness, a.gel);
                    }
                    self.edit_light(k, n * m0.inverse(), c);
                    lit.push(k);
                }
                Link::Obj(k) => {
                    let o = &sc.objects[k];
                    let s = sizes((size, ext), extent(o), by, torus, matches!(o.shape, Shape::Torus { .. }));
                    let o = &mut sc.objects[k];
                    if let Some(x) = Xform::from_world(turn * Mat3::from_diagonal(s), c) {
                        o.xform = Some(x);
                    }
                    if let Link::Obj(i) = from {
                        let (mat, wire) = (sc.objects[i].material.clone(), sc.objects[i].wire);
                        (sc.objects[k].material, sc.objects[k].wire) = (mat, wire);
                    }
                    made.push(k);
                }
                _ => {}
            }
            // The attributes and links; a group's member stays one.
            match (from, to) {
                (Link::Obj(i), Link::Obj(k)) => {
                    if let Some(f) = self.obj_flags.get(&i).copied() {
                        self.obj_flags.insert(k, f);
                    }
                    if let Some(l) = self.obj_la.get(&i).cloned() {
                        self.obj_la.insert(k, l);
                    }
                    let now = self.scene_data.as_ref().and_then(|s| s.objects.get(k)?.xform).map(|x| x.to_local.inverse());
                    if let Some(v) = ks.filter(|k| !k.1).zip(now).and_then(|(ks, m)| ks.0.handed_over(self.time, m, self.group_of(i))) {
                        self.keys.insert(k, v);
                    }
                    if self.as_box.contains(&i) {
                        self.as_box.push(k);
                    }
                    self.groups[k] = self.groups[i];
                    self.file_groups[k] = self.file_groups[i];
                    self.file_chains[k] = self.file_chains[i].clone();
                }
                (Link::Obj(i), Link::Light(k)) => {
                    if let Some(l) = self.obj_la.get(&i).cloned() {
                        self.light_la.insert(k, l);
                    }
                }
                (Link::Light(i), Link::Obj(k)) => {
                    if let Some(l) = self.light_la.get(&i).cloned() {
                        self.obj_la.insert(k, l);
                    }
                }
                (Link::Light(i), Link::Light(k)) => {
                    if let Some(l) = self.light_la.get(&i).cloned() {
                        self.light_la.insert(k, l);
                    }
                }
                _ => {}
            }
            take.push((from, to));
        }
        // What hung on an old one hangs on its new one.
        for v in self.obj_la.values_mut().chain(self.light_la.values_mut()).chain([&mut self.camera_la]) {
            for l in [&mut v.parent, &mut v.track] {
                if let Some(t) = take.iter().find(|t| t.0 == *l) {
                    *l = t.1;
                }
            }
        }
        // The old ones go.
        let gone: Vec<usize> = take.iter().filter_map(|t| if let Link::Obj(i) = t.0 { Some(i) } else { None }).collect();
        let dark: Vec<usize> = take.iter().filter_map(|t| if let Link::Light(k) = t.0 { Some(k) } else { None }).collect();
        self.set_selection(Vec::new());
        self.more_lights = dark.clone();
        self.sel_light = None;
        self.selected = gone.first().copied();
        self.also = gone.iter().skip(1).copied().collect();
        if !take.is_empty() {
            self.delete_selected();
        }
        self.undo.truncate(steps);
        let down = |k: usize, gone: &[usize]| k - gone.iter().filter(|&&g| g < k).count();
        let made: Vec<usize> = made.into_iter().map(|k| down(k, &gone)).collect();
        let lit: Vec<usize> = lit.into_iter().map(|k| down(k, &dark)).collect();
        self.select_mixed(made, lit);
        self.rendered = false;
        self.refresh();
    }
}
