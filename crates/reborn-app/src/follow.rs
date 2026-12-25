//! Linking in the open scene: children go with their parents and trackers turn to what they track,
//! whatever moved it (a drag, the nudge keys, a dialog, the time). `links_follow` runs before every
//! redraw and compares where everything is with where it was, so no edit has to know about links.
//! The original does it by messages from object to object (Bryce 3D.exe 0x604db0 for a parent,
//! 0x572c96 for a track object); the rules are `reborn_core::links`.
//! REBORN_LINKS_OLD: options typed as names, objects only, a file's own links not live, as before.

use crate::{tabs, App};
use reborn_core::glam::{Mat3, Vec3};
use reborn_core::links::{self, Link};
use reborn_core::scene::{Camera, Xform};

pub type Place = (Mat3, Vec3);

pub fn old_links() -> bool {
    reborn_core::envflag::flag("REBORN_LINKS_OLD")
}

/// Where the scene's things are, and what each tracker was last turned to.
#[derive(Clone, Default)]
pub struct Places {
    obj: Vec<Option<Place>>,
    light: Vec<Place>,
    cam: Place,
    /// How far each path of the file was moved, by its pointer.
    path: std::collections::HashMap<u32, Vec3>,
    /// Where the file's groups stand, by their pointers.
    group: std::collections::HashMap<u32, Place>,
    aim: std::collections::HashMap<Link, (Link, u32)>,
}

impl Places {
    fn get(&self, l: Link) -> Option<Place> {
        match l {
            Link::Obj(i) => self.obj.get(i).copied().flatten(),
            Link::Light(k) => self.light.get(k).copied(),
            Link::Camera => Some(self.cam),
            _ => None,
        }
    }

    /// Where a tracked thing is; the camera of syncrovelo tracks a group.
    /// REBORN_TRACK_NOGROUP: only things that are no groups, as before.
    fn target(&self, l: Link) -> Option<Place> {
        match l {
            Link::File(g) => self.group.get(&g).copied().filter(|_| !reborn_core::envflag::flag("REBORN_TRACK_NOGROUP")),
            _ => self.get(l),
        }
    }
}

fn after(a: Place, b: Place) -> Place {
    (a.0 * b.0, a.0 * b.1 + a.1)
}

fn undo(a: Place) -> Option<Place> {
    let m = a.0.inverse();
    (a.0.determinant().abs() > reborn_core::scene::tiny_det() && m.is_finite()).then(|| (m, -(m * a.1)))
}

fn same(a: Place, b: Place) -> bool {
    let s = a.0.to_cols_array().iter().fold(1e-6f32, |x, v| x.max(v.abs()));
    a.0.abs_diff_eq(b.0, 2e-6 * s) && (a.1 - b.1).length() <= 2e-6 * (1.0 + a.1.length())
}

/// The camera's axes (right, up, forward) and place.
fn camera_place(c: &Camera) -> Place {
    let z = (c.target - c.position).normalize_or(Vec3::Z);
    let x = c.up.unwrap_or(Vec3::Y).cross(z).try_normalize().unwrap_or(Vec3::X);
    (Mat3::from_cols(x, z.cross(x), z), c.position)
}

impl App {
    /// What object `i` hangs on. A file group it was taken out of no longer counts.
    pub fn parent_link(&self, i: usize) -> Link {
        match self.obj_la.get(&i).map_or(Link::None, |l| l.parent) {
            Link::File(g) if self.link_names.contains_key(&g) && self.file_chains.get(i).is_some_and(|c| !c.contains(&g)) && self.ungrouped.contains(&g) => Link::None,
            l => l,
        }
    }

    pub fn options(&self, l: Link) -> Option<&tabs::LinkAnim> {
        match l {
            Link::Obj(i) => self.obj_la.get(&i),
            Link::Light(k) => self.light_la.get(&k),
            Link::Camera => Some(&self.camera_la),
            _ => None,
        }
    }

    /// The options word of an object, light or camera.
    pub fn option_word(&self, l: Link) -> u32 {
        if let Link::File(g) = l {
            if let Some(o) = self.group_on.get(&g) {
                return o.1;
            }
        }
        self.options(l).map_or(links::SHOW_SELECTED | links::AXIS_Z, |v| v.word())
    }

    fn parent_any(&self, l: Link) -> Link {
        match l {
            Link::Obj(i) => self.parent_link(i),
            Link::File(g) => self.carrier(g).map_or(Link::None, Link::Obj),
            _ => self.options(l).map_or(Link::None, |v| v.parent),
        }
    }

    /// The object the file's group `g` hangs on.
    pub fn carrier(&self, g: u32) -> Option<usize> {
        let b = self.group_on.get(&g).filter(|_| !old_links() && !self.ungrouped.contains(&g) && !reborn_core::envflag::flag("REBORN_GROUP_STAYS"))?.0;
        let s = &self.source.as_ref()?.1;
        self.links.iter().position(|k| k.and_then(|k| s.get(k)?.as_ref()).is_some_and(|s| s.block == b))
    }

    /// Whether `a` is `b` or hangs on it, however far down.
    pub fn hangs_on(&self, a: Link, b: Link) -> bool {
        let mut l = a;
        for _ in 0..64 {
            if l == b {
                return true;
            }
            l = self.parent_any(l);
            if l == Link::None {
                return false;
            }
        }
        true
    }

    /// Take the options of a file just opened.
    pub fn load_links(&mut self, imp: &reborn_core::br3::Import) {
        for m in [&mut self.obj_la, &mut self.light_la] {
            m.clear();
        }
        self.camera_la = Default::default();
        self.track_rest.clear();
        self.seen = None;
        self.file_links = imp.links.clone();
        self.file_light_links = imp.light_blocks.iter().copied().zip(imp.light_links.iter().cloned()).collect();
        self.file_camera_link = imp.camera_link.clone();
        self.file_light_blocks = imp.light_blocks.clone();
        self.file_camera_ptr = imp.camera_ptr;
        self.file_view_ptrs = imp.view_ptrs;
        self.cam_edits.clear();
        self.cam_known = [None, None];
        self.cam_mode_file = self.cam_modes;
        self.link_names = imp.link_names.clone();
        if old_links() {
            return;
        }
        let plain = links::ObjLink::default();
        let keep = |l: &links::ObjLink| l.play != 0 || (l.word ^ plain.word) & links::ALL != 0 || l.parent != Link::None || l.track != Link::None;
        self.obj_la = imp.links.iter().enumerate().filter(|(_, l)| keep(l)).map(|(i, l)| (i, tabs::LinkAnim::from_file(l))).collect();
        self.light_la = imp.light_links.iter().enumerate().filter(|(_, l)| keep(l)).map(|(k, l)| (k, tabs::LinkAnim::from_file(l))).collect();
        self.camera_la = tabs::LinkAnim::from_file(&imp.camera_link);
    }

    /// The parent and track lists of `of`: the camera, then everything else by name (real/oa4,
    /// real/ul1 s6: groups among the objects, the object itself left out).
    pub fn link_choices(&self, of: Link) -> Vec<(String, Link)> {
        let mut v: Vec<(String, Link)> = Vec::new();
        if let Some(s) = &self.scene_data {
            v.extend(s.objects.iter().enumerate().filter(|(i, _)| !s.light_volumes.contains(i)).map(|(i, o)| (o.name.clone(), Link::Obj(i))));
            v.extend(s.lights.iter().enumerate().map(|(k, l)| (l.name.clone(), Link::Light(k))));
        }
        v.extend(self.group_names.iter().filter(|(g, _)| !self.ungrouped.contains(g)).map(|(g, n)| (n.clone(), Link::File(*g))));
        for l in [self.options(of).map(|o| o.parent), self.options(of).map(|o| o.track)].into_iter().flatten() {
            if let (Link::File(p), true) = (l, v.iter().all(|x| x.1 != l)) {
                v.extend(self.link_names.get(&p).map(|n| (n.clone(), l)));
            }
        }
        v.retain(|x| x.1 != of);
        v.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        if of != Link::Camera {
            v.insert(0, ("Perspective Camera".into(), Link::Camera));
        }
        v
    }

    pub fn places(&self) -> Places {
        let Some(s) = &self.scene_data else { return Places::default() };
        Places {
            obj: s.objects.iter().map(|o| o.xform.map(|x| (x.to_local.inverse(), x.origin))).collect(),
            light: s.lights.iter().map(reborn_core::wire::light_record).collect(),
            cam: camera_place(self.apart_cam().or(self.doc_camera.as_ref()).unwrap_or(&s.camera)),
            path: self.path_lines.iter().map(|p| (p.ptr, p.shift)).collect(),
            group: self
                .box_chains
                .iter()
                .zip(&s.wire_only[s.wire_only.len().saturating_sub(s.group_boxes)..])
                .filter_map(|(c, b)| Some((*c.last()?, b.xform.map(|x| (x.to_local.inverse(), x.origin))?)))
                .collect(),
            aim: Default::default(),
        }
    }

    /// The scene's camera while the Director's View is up: what tracks and carries is the camera's own,
    /// the director stays (syncrovelo opens so, its camera on the Sphere).
    /// REBORN_DIRECTOR_FOLLOWS: the director went instead, as before.
    fn apart_cam(&self) -> Option<&reborn_core::scene::Camera> {
        self.other_cam.as_ref().filter(|_| self.director && !reborn_core::envflag::flag("REBORN_DIRECTOR_FOLLOWS"))
    }

    /// The first matrix and offset of an object: what its record holds before its own turn, scale
    /// and place, which are all a child takes from it.
    fn base_of(&self, i: usize) -> Place {
        if let Some(s) = self.links.get(i).copied().flatten().and_then(|k| self.source.as_ref()?.1.get(k)?.as_ref()) {
            return (s.m1 * s.k, s.t1);
        }
        let name = self.scene_data.as_ref().and_then(|s| s.objects.get(i)).map(|o| &o.name);
        (self.made.iter().rev().find(|m| Some(&m.name) == name).map_or(Mat3::IDENTITY, |m| m.to_local.inverse()), Vec3::ZERO)
    }

    /// The Origin that Object Attributes shows for object `i` standing at `at`: its middle less its
    /// record's first offset as its track has it now, neither turned nor scaled. Real torusballet's
    /// Torus 2 reads -82.97, 44.84, -49.39 beside its Position -29.69, 49.44, 21.29 (real/ra1 s1),
    /// 10.24 times (5.203, 0.449, 6.902) apart. REBORN_ATTRS_NOORIGIN: its middle, as before.
    pub fn origin_of(&self, i: usize, at: Place) -> Option<Vec3> {
        let rec = self.base_of(i).1;
        let block = self.links.get(i).copied().flatten().and_then(|k| self.source.as_ref()?.1.get(k)?.as_ref()).map(|s| s.block);
        let track = block.and_then(|b| reborn_core::objkeys::offset_at(&self.writer()?, b, self.time));
        let off = track.unwrap_or(rec);
        (off != Vec3::ZERO && !reborn_core::envflag::flag("REBORN_ATTRS_NOORIGIN")).then(|| at.1 - off)
    }

    /// An object's own turn, scale and place in the world, without its first matrix.
    pub fn own_frame(&self, i: usize, at: &Places) -> Option<Place> {
        Some(after(at.get(Link::Obj(i))?, undo(self.base_of(i))?))
    }

    /// What `l`'s record is relative to: its parent's frame with what is not passed on left out.
    pub fn frame_of(&self, l: Link, at: &Places) -> Option<Place> {
        self.frame_deep(l, at, 0)
    }

    fn frame_deep(&self, l: Link, at: &Places, depth: usize) -> Option<Place> {
        if depth > 32 {
            return None;
        }
        let p = self.parent_any(l);
        let world = match p {
            Link::Obj(i) => self.own_frame(i, at)?,
            Link::Camera | Link::Light(_) => at.get(p)?,
            // On a path: with it (real statue's camera, real/tq5 s2).
            Link::File(p) if at.path.contains_key(&p) && !matches!(l, Link::Obj(_)) => (Mat3::IDENTITY, at.path[&p]),
            Link::File(_) => {
                return match l {
                    Link::Obj(i) => self.group_of(i),
                    _ => None,
                }
            }
            Link::None => return None,
        };
        let outer = self.frame_deep(p, at, depth + 1);
        let local = match outer {
            Some(o) => after(undo(o)?, world),
            None => world,
        };
        let part = links::passed_on(self.option_word(l), local.0, local.1);
        Some(outer.map_or(part, |o| after(o, part)))
    }

    /// The objects and lights in the file's group `g`, those that hang on them left out.
    fn group_things(&self, g: u32) -> Vec<Link> {
        let Some(s) = &self.scene_data else { return Vec::new() };
        // A selected light's volume is not moved by `edit_light`.
        let sel = self.sel_all();
        let inside = |i: usize| self.file_chains.get(i).is_some_and(|c| c.contains(&g)) && !matches!(self.parent_link(i), Link::Obj(_) | Link::Camera | Link::Light(_));
        let lit: Vec<Link> = (0..s.lights.len()).filter(|&k| self.light_volume(k).is_some_and(inside)).map(Link::Light).collect();
        let mut v: Vec<Link> = (0..s.objects.len()).filter(|i| (!s.light_volumes.contains(i) || sel.contains(i)) && inside(*i)).map(Link::Obj).collect();
        v.extend(lit);
        v
    }

    fn put_place(&mut self, l: Link, to: Place, now: &mut Places) {
        let Some(s) = &mut self.scene_data else { return };
        match l {
            Link::Obj(i) => {
                if let (Some(o), Some(x)) = (s.objects.get_mut(i), Xform::from_world(to.0, to.1)) {
                    o.xform = Some(x);
                    now.obj[i] = Some(to);
                }
            }
            Link::Light(k) => {
                let Some(old) = now.light.get(k).copied() else { return };
                self.edit_light(k, to.0 * old.0.inverse(), to.1);
                now.light[k] = to;
            }
            Link::Camera => {
                let fov = self.camera_fov.take();
                let apart = self.director && !reborn_core::envflag::flag("REBORN_DIRECTOR_FOLLOWS");
                let shown = self.doc_camera.iter_mut().chain((self.view == 0).then_some(&mut s.camera)).filter(|_| !apart);
                for c in self.other_cam.iter_mut().filter(|_| apart).chain(shown) {
                    let far = (c.target - c.position).length().max(1e-3);
                    let (x, z) = (to.0.x_axis.normalize_or(Vec3::X), to.0.z_axis.normalize_or(Vec3::Z));
                    c.position = to.1;
                    c.target = to.1 + z * far;
                    c.up = Some(z.cross(x));
                    c.hi = None;
                    c.fov_deg = fov.unwrap_or(c.fov_deg);
                }
                now.cam = to;
            }
            _ => {}
        }
    }

    /// Everything was put where its keys have it: nothing goes along, and nothing turns until what
    /// it tracks moves again. Real statue's sphere goes a hair to its keys' place on Select All and
    /// the camera, which tracks it, stays (real/tq5 s1); it turns with the first move (s2).
    pub fn links_settled(&mut self) {
        if let Some(was) = self.seen.take() {
            let mut now = self.places();
            now.aim = was.aim;
            self.seen = Some(now);
        }
    }

    /// What tracks one of the objects `of` turns to it at the next `links_follow` though neither moved.
    pub fn links_aim_again(&mut self, of: &[usize]) {
        if let Some(p) = &mut self.seen {
            p.aim.retain(|_, (to, _)| !matches!(to, Link::Obj(i) if of.contains(i)));
        }
        self.links_follow();
    }

    /// Take children and trackers along after a change.
    pub fn links_follow(&mut self) {
        if old_links() || self.scene_data.is_none() {
            return;
        }
        // REBORN_PATH_STAYS: what hangs on a path stays where it is when the path is moved, as before.
        let ride = |p: Link| matches!(p, Link::File(q) if !reborn_core::envflag::flag("REBORN_PATH_STAYS") && self.path_lines.iter().any(|l| l.ptr == q));
        let some = |v: &tabs::LinkAnim| !matches!(v.parent, Link::None | Link::File(_)) || ride(v.parent) || v.track != Link::None;
        let who: Vec<Link> = self
            .obj_la
            .iter()
            .filter(|(_, v)| some(v))
            .map(|(i, _)| Link::Obj(*i))
            .chain(self.light_la.iter().filter(|(_, v)| some(v)).map(|(k, _)| Link::Light(*k)))
            .chain(some(&self.camera_la).then_some(Link::Camera))
            .chain(self.group_on.keys().filter(|g| self.carrier(**g).is_some()).map(|g| Link::File(*g)))
            .collect();
        let mut now = self.places();
        if who.is_empty() {
            self.placed = false;
            // Kept for the first link: what it is linked to is new against this (real/oa6).
            self.seen = Some(now);
            return;
        }
        let aims: std::collections::HashMap<Link, (Link, u32)> = who
            .iter()
            .filter_map(|l| {
                let v = self.options(*l)?;
                (v.track != Link::None).then(|| (*l, (v.track, v.word() & (links::AXIS_X | links::AXIS_Y | links::AXIS_Z | links::AXIS_NEG))))
            })
            .collect();
        let first = match self.seen.take() {
            Some(p) if p.obj.len() == now.obj.len() && p.light.len() == now.light.len() => p,
            // Just opened, or something came or went: nothing to compare with.
            _ => {
                now.aim = aims;
                self.seen = Some(now);
                self.placed = false;
                return;
            }
        };
        let mut order: Vec<(usize, Link)> = who
            .iter()
            .map(|l| {
                let (mut n, mut p) = (0, self.parent_any(*l));
                while p != Link::None && n < 64 {
                    (n, p) = (n + 1, self.parent_any(p));
                }
                (n, *l)
            })
            .collect();
        order.sort_by_key(|o| o.0);
        let mut was = first.clone();
        let mut lags = false;
        let twice = !std::mem::take(&mut self.placed) && !reborn_core::envflag::flag("REBORN_LINK_ONCE");
        for _ in 0..3 {
            for &(_, l) in &order {
                let on = self.parent_any(l);
                if let Link::File(g) = l {
                    // A group goes with the object it hangs on, and everything in it with it: real
                    // calypso's lamps, moved with everything else, go twice as far (real/hg5 s2).
                    let (Some(f0), Some(f1)) = (self.frame_of(l, &was), self.frame_of(l, &now)) else { continue };
                    let Some(back) = undo(f0).filter(|_| !same(f0, f1)) else { continue };
                    let d = after(f1, back);
                    let who = self.group_things(g);
                    if !twice && who.iter().any(|&m| was.get(m).zip(now.get(m)).is_some_and(|(a, b)| !same(a, b))) {
                        continue;
                    }
                    for m in who {
                        if let Some(at) = now.get(m) {
                            self.put_place(m, after(d, at), &mut now);
                        }
                    }
                    if let Some(s) = &mut self.scene_data {
                        let first = s.wire_only.len().saturating_sub(s.group_boxes);
                        for (b, _) in s.wire_only[first..].iter_mut().zip(&self.box_chains).filter(|(_, c)| c.contains(&g)) {
                            b.xform = b.xform.as_ref().and_then(|x| {
                                let n = after(d, (x.to_local.inverse(), x.origin));
                                Xform::from_world(n.0, n.1)
                            });
                        }
                        for c in self.box_chains.iter().filter(|c| c.contains(&g)) {
                            if let Some(p) = c.last().and_then(|g| now.group.get_mut(g)) {
                                *p = after(d, *p);
                            }
                        }
                    }
                    continue;
                }
                let path = if let Link::File(p) = on { now.path.get(&p).copied().zip(was.path.get(&p).copied()) } else { None };
                if matches!(on, Link::None | Link::File(_)) && (path.is_none() || reborn_core::envflag::flag("REBORN_PATH_STAYS")) {
                    continue;
                }
                let (Some(a), Some(b)) = (was.get(l), now.get(l)) else { continue };
                // What was moved itself is carried as well: real duck's Sphere 1, linked to Mesh 1,
                // with everything selected and moved half a unit goes a whole one (real/dm1: its
                // own position key and its parent's both change by half); so do statue's lights
                // (real/tq5). Not when a new time placed both. REBORN_LINK_ONCE: once, as before.
                if !same(a, b) && !twice {
                    continue;
                }
                let frames = path.map_or_else(|| (self.frame_of(l, &was), self.frame_of(l, &now)), |(v1, v0)| (Some((Mat3::IDENTITY, v0)), Some((Mat3::IDENTITY, v1))));
                let (Some(f0), Some(f1)) = frames else { continue };
                if let (false, Some(back)) = (same(f0, f1), undo(f0)) {
                    self.put_place(l, after(f1, after(back, b)), &mut now);
                }
            }
            was = now.clone();
            let mut turned = false;
            for (l, aim) in &aims {
                let (Some(me), Some(to)) = (now.get(*l), now.target(aim.0)) else { continue };
                let still = first.aim.get(l) == Some(aim) && first.get(*l).is_some_and(|p| same(p, me)) && first.target(aim.0).is_some_and(|p| (p.1 - to.1).length() <= 1e-6 * (1.0 + to.1.length()));
                if still {
                    continue;
                }
                // The wireframe's camera is aimed at where it stood before (`refresh_doc`).
                let from = if self.late && *l == Link::Camera && self.view == 0 && !self.director && !reborn_core::envflag::flag("REBORN_TRACK_PROMPT") {
                    let at = first.get(Link::Camera).filter(|c| same(*c, me)).and_then(|_| self.aimed(*l, me, first.target(aim.0)?.1, aim.1, &now));
                    at.map(|at| {
                        (self.late, lags) = (false, true);
                        at
                    })
                } else {
                    None
                };
                if let Some(at) = from {
                    self.put_place(*l, at, &mut now);
                    self.cam_late = self.scene_data.as_ref().map(|s| (s.camera.clone(), s.camera.clone()));
                    self.put_place(*l, me, &mut now);
                }
                if let Some(new) = self.aimed(*l, me, to.1, aim.1, &now).filter(|n| !same(*n, me)) {
                    if let Link::Obj(i) = l {
                        self.track_rest.entry(*i).or_insert(me.0);
                    }
                    self.put_place(*l, new, &mut now);
                    turned = true;
                }
            }
            if !turned {
                break;
            }
        }
        if let (Some(c), Some(s)) = (&mut self.cam_late, &self.scene_data) {
            if lags {
                c.1 = s.camera.clone();
            }
        }
        self.track_rest.retain(|i, _| aims.contains_key(&Link::Obj(*i)));
        now.aim = aims;
        self.motion_cache.borrow_mut().clear();
        self.light_paths.borrow_mut().clear();
        self.motion_keys.borrow_mut().clear();
        self.seen = Some(now);
    }

    /// How far what hangs on path `on` has yet to go with it (`links_follow`).
    pub fn yet_to_go(&self, on: Link) -> Vec3 {
        let Link::File(p) = on else { return Vec3::ZERO };
        let was = self.seen.as_ref().and_then(|s| s.path.get(&p).copied());
        let now = self.path_lines.iter().find(|l| l.ptr == p).map(|l| l.shift);
        now.zip(was).map_or(Vec3::ZERO, |(n, w)| n - w)
    }

    /// Where what the camera tracks stands.
    pub fn camera_target(&self) -> Option<Vec3> {
        if old_links() || self.camera_la.track == Link::None {
            return None;
        }
        self.places().target(self.camera_la.track).map(|p| p.1)
    }

    /// Turn the camera to what it tracks.
    pub fn aim_camera(&mut self) {
        if old_links() || self.scene_data.is_none() || self.camera_la.track == Link::None {
            return;
        }
        let mut now = self.places();
        let axis = self.camera_la.word() & (links::AXIS_X | links::AXIS_Y | links::AXIS_Z | links::AXIS_NEG);
        let to = now.target(self.camera_la.track).and_then(|t| self.aimed(Link::Camera, now.cam, t.1, axis, &now));
        if let Some(to) = to.filter(|t| !same(*t, now.cam)) {
            self.put_place(Link::Camera, to, &mut now);
        }
    }

    /// `l`, standing at `me`, turned to `to`.
    ///
    /// The turn is worked out in the space of what it hangs on: real statue's spotlights hang on the
    /// camera, and their records keep a level first row (-0.9909, -0.1348, 0) there (real/tq5).
    /// REBORN_TRACK_WORLD: in the world, as before.
    fn aimed(&self, l: Link, me: Place, to: Vec3, axis: u32, at: &Places) -> Option<Place> {
        match l {
            Link::Camera => {
                let z = (to - me.1).try_normalize()?;
                let x = Vec3::Y.cross(z).try_normalize().unwrap_or(me.0.x_axis);
                Some((Mat3::from_cols(x, z.cross(x), z), me.1))
            }
            _ => {
                let base = match l {
                    Link::Obj(i) => self.base_of(i),
                    _ => (Mat3::IDENTITY, Vec3::ZERO),
                };
                let own = after(me, undo(base)?);
                let on = self.frame_of(l, at).filter(|_| !reborn_core::envflag::flag("REBORN_TRACK_WORLD")).and_then(|f| Some((f, undo(f)?)));
                let (own, to) = on.map_or((own, to), |(_, b)| (after(b, own), b.0 * to + b.1));
                let r = links::track_turn(axis, to - own.1)?;
                let s = Vec3::new(own.0.x_axis.length(), own.0.y_axis.length(), own.0.z_axis.length());
                let new = (r * Mat3::from_diagonal(s), own.1);
                Some(after(on.map_or(new, |(f, _)| after(f, new)), base))
            }
        }
    }

    /// Object `i` changed parents: its keys, which were inside `old`, are put into the new frame.
    pub fn keys_relink(&mut self, i: usize, old: Option<Place>) {
        let new = self.group_of(i);
        // A file object's keys come along when it has more than its first ones.
        if !self.keys.contains_key(&i) && old != new && !old_links() {
            let info = self.links.get(i).copied().flatten().and_then(|k| self.source.as_ref()?.1.get(k)?.clone());
            if let (Some(s), Some((b, _))) = (info, &self.source) {
                if let Some(k) = reborn_core::br3write::Writer::new(b.clone()).and_then(|w| reborn_core::objkeys::ObjKeys::from_file(&w, &s)).filter(|k| k.animated()) {
                    self.keys.insert(i, k);
                }
            }
        }
        if let (Some(k), false) = (self.keys.get_mut(&i), old == new || old_links()) {
            k.regroup(old, new);
        }
        self.motion_cache.borrow_mut().clear();
        self.light_paths.borrow_mut().clear();
        self.motion_keys.borrow_mut().clear();
    }

    /// The Animation tab's play mode of object `i`, as its keys have it: a file's object gets them
    /// here when the mode is no longer the file's.
    pub fn keys_play(&mut self, i: usize) {
        let mode = self.obj_la.get(&i).map_or(0, |v| v.play_word());
        let link = self.links.get(i).copied().flatten();
        if !self.keys.contains_key(&i) && link.is_some_and(|k| self.file_links.get(k).map_or(0, |f| f.play) != mode) {
            let info = link.and_then(|k| self.source.as_ref()?.1.get(k)?.clone());
            if let (Some(s), Some((b, _))) = (info, &self.source) {
                if let Some(k) = reborn_core::br3write::Writer::new(b.clone()).and_then(|w| reborn_core::objkeys::ObjKeys::from_file(&w, &s)).filter(|k| k.animated()) {
                    self.keys.insert(i, k);
                }
            }
        }
        if let Some(k) = self.keys.get_mut(&i) {
            k.set_play(mode);
        }
    }

    /// The camera and the director's as they stand, whichever is shown and in whatever view.
    pub fn view_pair(&self) -> [Option<reborn_core::scene::Camera>; 2] {
        let shown = self.doc_camera.clone().or_else(|| self.scene_data.as_ref().map(|s| s.camera.clone()));
        if self.director { [self.other_cam.clone(), shown] } else { [shown, self.other_cam.clone()] }
    }

    /// The document's camera stands otherwise than when its keys were last noted.
    pub fn camera_changed(&self) -> bool {
        let now = self.view_pair();
        matches!((&now[0], &self.cam_known[0]), (Some(c), Some(w)) if !same_camera(w, c)) && self.camera_la.track == Link::None && self.cam_at == self.time
    }

    /// Note which of the two cameras was moved since the file was read or the last note, and when:
    /// their keys (`camsave`). REBORN_NOCAMSAVE: a moved camera is not saved, as before.
    pub fn commit_cameras(&mut self) {
        if reborn_core::envflag::flag("REBORN_NOCAMSAVE") {
            return;
        }
        let now = self.view_pair();
        for (k, c) in now.iter().enumerate() {
            let Some(c) = c else { continue };
            if self.cam_known[k].as_ref().is_some_and(|w| same_camera(w, c)) {
                continue;
            }
            let first = self.cam_known[k].is_none();
            // Turned alone, by the object it tracks: its record takes the new aim and its keys stay
            // as they were (real/cl1: calib1's sphere moved twice and saved). No time: no keys.
            let aimed = k == 0 && self.camera_la.track != Link::None && self.cam_known[k].as_ref().is_some_and(|w| same_camera(&reborn_core::scene::Camera { target: w.target, up: w.up, ..c.clone() }, w));
            self.cam_known[k] = Some(c.clone());
            if first {
                continue;
            }
            if aimed && !reborn_core::envflag::flag("REBORN_CAMKEYS_AIMED") {
                if !self.cam_edits.iter().any(|e| e.0 == k) {
                    self.cam_edits.push((k, f64::NAN, c.clone()));
                }
                continue;
            }
            let t = self.time;
            self.cam_edits.retain(|e| e.0 != k || (e.1 - t).abs() >= 1e-6);
            self.cam_edits.push((k, t, c.clone()));
        }
    }

    /// The file's bytes with the noted cameras in it, for its poses at another time.
    pub fn with_cameras(&self, bytes: Vec<u8>, ptrs: [Option<u32>; 2]) -> Vec<u8> {
        if self.cam_edits.is_empty() {
            return bytes;
        }
        let Some(mut w) = reborn_core::br3write::Writer::new(bytes.clone()) else { return bytes };
        self.write_cameras(&mut w, ptrs, false);
        w.serialize()
    }

    /// The noted cameras into the records and keys at `ptrs`; `all`: a new document, whose cameras
    /// are the ones of the file it starts from.
    pub fn write_cameras(&self, w: &mut reborn_core::br3write::Writer, ptrs: [Option<u32>; 2], all: bool) {
        use reborn_core::camsave;
        if reborn_core::envflag::flag("REBORN_NOCAMSAVE") {
            return;
        }
        let now = self.view_pair();
        for k in 0..2 {
            let Some(b) = ptrs[k].and_then(|p| reborn_core::br3write::block_of(w, p)) else { continue };
            let Some(c) = &now[k] else { continue };
            let edits: Vec<_> = self.cam_edits.iter().filter(|e| e.0 == k).collect();
            if edits.is_empty() && !all {
                // One that tracked something when the file was opened has been aimed since, whatever
                // the record says: drsaved's looks at its sphere, and goes on looking there when that
                // is cut (real/ja2, ja3). REBORN_CAMAIM_LOST: the record's own, as before.
                if k == 0 && self.file_camera_link.track != Link::None && !reborn_core::envflag::flag("REBORN_CAMAIM_LOST") {
                    camsave::write_record(w, b, c);
                }
                continue;
            }
            camsave::write_record(w, b, c);
            let turns = k == 1 || self.camera_la.track == Link::None;
            if edits.is_empty() {
                camsave::write_keys(w, b, 0.0, c, turns);
            }
            for e in edits.into_iter().filter(|e| e.1.is_finite()) {
                camsave::write_keys(w, b, e.1, &e.2, turns);
            }
        }
    }

    /// The file `b` as if it had been saved at this time: every record but the cameras' and those
    /// that track something as its tracks have it, and the document's time. As it is while the time
    /// is the file's and nothing was woken. REBORN_WAKE_RECORDS: as it is, as before.
    pub fn records_now(&self, b: &[u8]) -> Vec<u8> {
        use reborn_core::{br3, br3write as bw};
        let Some(w) = bw::Writer::new(b.to_vec()).filter(|_| self.timed && !reborn_core::envflag::flag("REBORN_WAKE_RECORDS")) else { return b.to_vec() };
        let track = bw::tracks(&w);
        let out = br3::pose_records(b.to_vec(), self.time, |o, _| o.class != "C3dBaseCamera" && !track.iter().any(|t| t.0 == o.ptr));
        br3::put_time(out, self.time as f32)
    }

    /// A document saved at another time than it was opened at has its records as its tracks have
    /// them there: real pendulum, Next Keyframe and saved, has the sky's, the sun's, a material's,
    /// a cylinder's and a light's values at 1.53 s (real/tm1, all 38 as `br3::pose_records` makes
    /// them; examples/posecmp). What was edited here has its record already.
    /// REBORN_SAVE_OLDPOSES: the records as the file had them, as before.
    pub fn pose_saved(&self, out: &mut Vec<u8>) {
        use reborn_core::{br3, br3write as bw, camsave};
        let Some((bytes, _)) = self.source.as_ref().filter(|_| self.timed && !reborn_core::envflag::flag("REBORN_SAVE_OLDPOSES")) else { return };
        let Ok(comp) = br3::Composite::parse(bytes.clone()) else { return };
        // The same at the time it was saved at, when its records are not what its tracks have there
        // (syncrovelo grouped at 13 s, real/gq2). REBORN_WAKE_RECORDS: the records, as before.
        if comp.anim_settings().is_none_or(|a| (a[2] as f64 - self.time).abs() < 1e-6) && reborn_core::envflag::flag("REBORN_WAKE_RECORDS") {
            return;
        }
        let was: std::collections::HashMap<(String, u32), Vec<u8>> = comp.objects().into_iter().filter(|o| o.class.starts_with("C3d")).map(|o| ((o.class, o.ptr), o.data)).collect();
        let Some(w) = bw::Writer::new(out.clone()) else { return };
        let track = bw::tracks(&w);
        // Whether it is selected does not count: brycetitleart's Group 1, deselected, was saved as it
        // stood at the time the scene had been opened.
        let bare = |d: &[u8], j: usize| (0x10c..0x114).contains(&j) && d.len() > 0x1dc;
        let same = |a: &[u8], b: &[u8]| a.len() == b.len() && (0..a.len()).all(|j| a[j] == b[j] || bare(a, j));
        let tracks_something = |p: u32| track.iter().any(|t| t.0 == p);
        // One edited here that stands as its keys have it takes what else they say: the origin of
        // torusballet's Torus 2, put into a group (5.2036 at 10.04 s, real/gq1).
        *out = br3::pose_records(std::mem::take(out), self.time, |o, now| {
            o.class != "C3dBaseCamera" && !tracks_something(o.ptr) && was.get(&(o.class.clone(), o.ptr)).is_some_and(|d| same(d, &o.data) || br3::stands_same(o, now))
        });
        let Some(mut w) = bw::Writer::new(out.clone()) else { return };
        // The cameras, by the pose they have here.
        let now = self.view_pair();
        let paths: Vec<u32> = w.instances().get("C3dPath").map_or(Vec::new(), |v| v.iter().map(|i| i.ptr).collect());
        for k in 0..2 {
            let (Some(p), Some(c)) = (self.file_view_ptrs[k], &now[k]) else { continue };
            let on_path = bw::parent_of(&w, p).is_some_and(|q| paths.contains(&q));
            if let Some(b) = bw::block_of(&w, p).filter(|b| !on_path && !bw::tracks_of(&w, *b).is_empty()) {
                camsave::write_record(&mut w, b, c);
            }
        }
        // What tracks something, aimed as it is here.
        for (p, _) in &track {
            let Some(i) = self.source.as_ref().and_then(|(_, s)| s.iter().position(|s| s.as_ref().is_some_and(|s| bw::ptr_of(&w, s.block) == Some(*p)))) else { continue };
            let Some(x) = self.links.iter().position(|l| *l == Some(i)).and_then(|k| self.scene_data.as_ref()?.objects.get(k)?.xform) else { continue };
            // By its own turn and size: a sphere's record holds half of what it measures.
            // REBORN_STAND_WHOLE: the whole of it, as before.
            let k = self.links.iter().position(|l| *l == Some(i));
            match k.filter(|_| !reborn_core::envflag::flag("REBORN_STAND_WHOLE")).and_then(|k| self.own_frame(k, &self.places())) {
                Some((m, t)) => bw::stand_own(&mut w, *p, (m.as_dmat3(), t.as_dvec3())),
                None => bw::stand(&mut w, *p, (x.to_local.inverse().as_dmat3(), x.origin.as_dvec3())),
            }
        }
        *out = w.serialize();
    }

    /// The Linking tab of the dialog that is up.
    pub fn link_tabs(&mut self) -> Option<&mut tabs::Tabs> {
        match &mut self.attrs {
            Some(a) => Some(&mut a.tabs),
            None => self.form.as_mut().and_then(|f| f.1.tabs.as_mut()),
        }
    }

    /// Put up the list a click on the parent or track field asked for.
    pub fn link_menu(&mut self, x: i32, y: i32) {
        let Some((k, (items, tick))) = self.link_tabs().and_then(|t| t.menu.take().map(|k| (k, t.menu_items(k)))) else { return };
        self.popup = Some((format!("link list {k}"), items, x, y));
        self.popup_ticks = vec![tick];
        self.popup_sub = None;
        self.native_popup();
    }

    /// Whether the motion path of `i` is on show, selected or not (0x572860).
    pub fn shows_path(&self, i: usize, selected: bool) -> bool {
        let w = self.option_word(Link::Obj(i));
        w & links::SHOW_ALWAYS != 0 || (selected && w & links::SHOW_SELECTED != 0)
    }

    /// A keyed object turned along its path (Align to trajectory).
    pub fn along_path(&self, i: usize, t: f64, at: Place) -> Place {
        let d = 1e-3;
        let (Some(a), Some(b)) = (self.keyed_at(i, (t - d).max(0.0)), self.keyed_at(i, t + d)) else { return at };
        let v = b.1 - a.1;
        if v.length() < 1e-7 {
            return at;
        }
        let base = self.base_of(i);
        let Some(own) = undo(base).map(|b| after(at, b)) else { return at };
        let s = Vec3::new(own.0.x_axis.length(), own.0.y_axis.length(), own.0.z_axis.length());
        if s.min_element() <= 0.0 {
            return at;
        }
        let r = links::align_turn(own.0 * Mat3::from_diagonal(s.recip()), v);
        after((r * Mat3::from_diagonal(s), own.1), base)
    }

    pub fn link_depth(&self, i: usize) -> usize {
        let (mut n, mut p) = (0, self.parent_link(i));
        while p != Link::None && n < 64 {
            (n, p) = (n + 1, self.parent_any(p));
        }
        n
    }

    /// The object each object hangs on, for the save.
    pub fn object_parents(&self) -> Vec<Option<usize>> {
        let n = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
        (0..n)
            .map(|i| match self.parent_link(i) {
                Link::Obj(p) if !old_links() && self.groups.get(i).is_none_or(|g| *g == 0) => Some(p),
                _ => None,
            })
            .collect()
    }

    /// Some light hangs on something or tracks something, or did when the file was opened.
    pub fn lights_linked(&self) -> bool {
        let on = |p: Link, t: Link| !matches!(p, Link::None | Link::File(_)) || t != Link::None;
        !old_links() && (self.light_la.values().any(|v| on(v.parent, v.track)) || self.file_light_links.values().any(|v| on(v.parent, v.track)))
    }

    /// Put the links and options into the file's records: object lists, options words, track list.
    #[allow(clippy::too_many_arguments)]
    pub fn write_links(&self, w: &mut reborn_core::br3write::Writer, library: &[reborn_core::br3write::Writer], added: &[(usize, u32)], added_lights: &[(usize, u32)], from: &[Option<usize>], sources: &[Option<reborn_core::br3::SaveInfo>], fresh: bool) {
        use reborn_core::br3write as bw;
        if old_links() {
            return;
        }
        let Some(sc) = &self.scene_data else { return };
        let block = |l: Link| match l {
            Link::Obj(i) => match from.get(i).copied().flatten() {
                Some(k) => sources.get(k).and_then(|s| s.as_ref()).map(|s| s.block),
                None => added.iter().find(|a| a.0 == i).map(|a| a.1),
            },
            Link::Light(k) => self.light_file.get(k).copied().flatten().filter(|_| !fresh).or_else(|| added_lights.iter().find(|a| a.0 == k).map(|a| a.1)),
            _ => None,
        };
        // A lit volume is its light's own record: only the light says what it hangs on.
        // REBORN_VOLUME_LINKS: both, as before (a copied light left its group).
        let own = |i: &usize| reborn_core::envflag::flag("REBORN_VOLUME_LINKS") || !sc.light_volumes.contains(i);
        let all: Vec<Link> = (0..sc.objects.len()).filter(own).map(Link::Obj).chain((0..sc.lights.len()).map(Link::Light)).collect();
        // The families given to lights, paths, groups and the camera (`family_for_rest`).
        if !reborn_core::envflag::flag("REBORN_FAMILY_OBJECTS") {
            let first = sc.wire_only.len().saturating_sub(sc.group_boxes);
            let lit = sc.lights.iter().enumerate().filter_map(|(k, l)| Some((block(Link::Light(k))?, l.wire?)));
            let groups = self.box_chains.iter().enumerate().filter_map(|(k, c)| Some((bw::block_of(w, *c.last()?)?, sc.wire_only.get(first + k)?.wire?)));
            let paths = self.path_lines.iter().filter_map(|p| Some((bw::block_of(w, p.ptr)?, p.colour?)));
            let camera = self.file_camera_ptr.filter(|_| !fresh).and_then(|p| Some((bw::block_of(w, p)?, self.camera_colour?)));
            let want: Vec<(u32, [u8; 3])> = lit.chain(groups).chain(paths).chain(camera).collect();
            for (b, c) in want {
                let mut d = w.block(b).to_vec();
                if let (Some(le), Some(n)) = (bw::endian_at(w, b), self.family_of(c)) {
                    if reborn_core::br3::put_family(&mut d, le, n, c) {
                        w.put_block(b, &d);
                    }
                }
            }
        }
        let ids: std::collections::HashMap<Link, (u32, u32)> = all.iter().filter_map(|l| block(*l).and_then(|b| Some((*l, (b, bw::ptr_of(w, b)?))))).collect();
        let ptr = |l: Link| match l {
            Link::Camera => self.file_camera_ptr.filter(|_| !fresh),
            Link::File(p) => Some(p),
            _ => ids.get(&l).map(|i| i.1),
        };
        // What the file has, in today's numbers.
        let here = |l: Link| match l {
            Link::Obj(k) => from.iter().position(|f| *f == Some(k)).map_or(Link::None, Link::Obj),
            Link::Light(k) => self.file_light_blocks.get(k).and_then(|b| self.light_file.iter().position(|f| *f == Some(*b))).map_or(Link::None, Link::Light),
            l => l,
        };
        let filed = |l: Link| -> Option<&links::ObjLink> {
            match l {
                Link::Obj(i) => from.get(i).copied().flatten().and_then(|k| self.file_links.get(k)),
                Link::Light(k) => self.light_file.get(k).copied().flatten().filter(|_| !fresh).and_then(|b| self.file_light_links.get(&b)),
                Link::Camera => (!fresh).then_some(&self.file_camera_link),
                _ => None,
            }
        };
        let order: Vec<u32> = all.iter().filter_map(|l| ids.get(l).map(|i| i.1)).collect();
        let mut tracks = bw::tracks(w);
        let was = tracks.clone();
        for l in all.iter().copied().chain([Link::Camera]) {
            let Some(me) = ptr(l) else { continue };
            let (v, f) = (self.options(l), filed(l));
            let (parent, track) = v.map_or((Link::None, Link::None), |v| (v.parent, v.track));
            let had = f.map_or((Link::None, Link::None), |f| (here(f.parent), here(f.track)));
            let grouped = matches!(l, Link::Obj(i) if self.groups.get(i).is_some_and(|g| *g != 0));
            let old = bw::frame_of(w, me);
            if parent != had.0 && !grouped && !bw::relink(w, Some(library), me, ptr(parent), &order) {
                eprintln!("bryce-reborn: a link could not be saved");
            }
            if track != had.1 {
                tracks.retain(|t| t.0 != me);
                tracks.extend(ptr(track).map(|t| (me, t)));
            }
            // The options word, where it differs from the record's.
            let word = self.option_word(l);
            let same = v.is_none() && f.is_none_or(|f| (f.word ^ word) & links::ALL == 0);
            // The camera's own record has the word too: Edit Camera's trajectory and Align options were
            // lost on saving. REBORN_CAMWORD_LOST: so, as before.
            let at = ids.get(&l).map(|i| i.0).or_else(|| if reborn_core::envflag::flag("REBORN_CAMWORD_LOST") { None } else { bw::block_of(w, me) });
            if let Some(b) = at.filter(|_| !same) {
                let mut d = w.block(b).to_vec();
                if let Some(le) = reborn_core::br3write::endian_at(w, b) {
                    if links::word(&d, 0, le).is_some_and(|x| (x ^ word) & links::ALL != 0) {
                        links::put_word(&mut d, 0, le, word);
                        w.put_block(b, &d);
                    }
                }
            }
            // It stays where it was, at all times.
            // The camera too: real duck's, linked to Mesh 2, has its record's matrix and place and
            // its position key inside the skull's frame, its angles as they were (real/sv3).
            if !grouped && matches!(l, Link::Obj(_) | Link::Camera) && bw::frame_of(w, me) != old {
                bw::rebase(w, me, old);
            }
        }
        // The Animation tab's play mode, in each of the tracks.
        for l in all.iter().copied().chain([Link::Camera]) {
            let mode = self.options(l).map_or(0, |v| v.play_word());
            if mode == filed(l).map_or(0, |f| f.play) || reborn_core::envflag::flag("REBORN_NOPLAYMODE") {
                continue;
            }
            let b = ids.get(&l).map(|i| i.0).or_else(|| bw::block_of(w, ptr(l)?));
            if let Some(b) = b {
                bw::set_play(w, b, mode);
            }
        }
        if tracks != was && !bw::set_tracks(w, &tracks) {
            eprintln!("bryce-reborn: the track links could not be saved");
        }
    }
}

/// Two cameras alike to what can be seen.
fn same_camera(a: &reborn_core::scene::Camera, b: &reborn_core::scene::Camera) -> bool {
    let near = |x: f32, y: f32| (x - y).abs() <= 2e-6 * (1.0 + x.abs().max(y.abs()));
    let near3 = |x: Vec3, y: Vec3| (0..3).all(|k| near(x[k], y[k]));
    let axes = |c: &reborn_core::scene::Camera| {
        let f = (c.target - c.position).normalize_or_zero();
        let r = c.up.unwrap_or(Vec3::Y).cross(f).normalize_or_zero();
        (f, r)
    };
    let ((fa, ra), (fb, rb)) = (axes(a), axes(b));
    let turn = |x: Vec3, y: Vec3| (x - y).length() < 1e-5;
    near3(a.position, b.position) && turn(fa, fb) && turn(ra, rb) && near(a.fov_deg, b.fov_deg) && near(a.pan.0, b.pan.0) && near(a.pan.1, b.pan.1) && near(a.zoom.0, b.zoom.0) && near(a.zoom.1, b.zoom.1) && (a.pivot == b.pivot || a.pivot.zip(b.pivot).is_some_and(|(x, y)| (x - y).length() < 1e-4))
}
