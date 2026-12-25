//! Changes made to the open file's own bytes while it is being edited: whole copies of its records
//! (Duplicate, Paste, Merge, library presets) and moves of its groups. The original keeps such
//! things in the records themselves, and with them in the file everything that reads it (keys at
//! other times, group boxes, motion paths, the save) goes by them.
//! REBORN_NOBAKE: none of it: copies are new objects of their kind, a moved group is moved members,
//! as before.
use crate::*;
use reborn_core::br3::{Import, SaveInfo};
use reborn_core::br3write::{self, Writer};
use reborn_core::scene::Object;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub fn off() -> bool {
    reborn_core::envflag::flag("REBORN_NOBAKE")
}

/// What is known of the file's groups, by their pointers (br3::Import's group_hung, group_on,
/// group_words, group_blocks, path_chains and light_chains).
#[derive(Clone, Default)]
pub struct GroupTables {
    hung: std::collections::HashSet<u32>,
    on: HashMap<u32, (u32, u32)>,
    words: HashMap<u32, [u32; 2]>,
    blocks: HashMap<u32, u32>,
    paths: HashMap<u32, Vec<u32>>,
    lights: HashMap<u32, Vec<u32>>,
}

/// What the app keeps of the file by the file's own object numbers, for Undo.
pub struct Base {
    source: (Vec<u8>, Vec<Option<SaveInfo>>),
    orig_materials: Vec<reborn_core::material::Material>,
    key_times: HashMap<u32, Vec<f64>>,
    track_times: HashMap<u32, Vec<(String, Vec<f64>)>>,
    link_parent: Vec<Option<usize>>,
    file_links: Vec<reborn_core::links::ObjLink>,
    file_light_links: HashMap<u32, reborn_core::links::ObjLink>,
    file_light_blocks: Vec<u32>,
    link_names: HashMap<u32, String>,
    group_names: HashMap<u32, String>,
    groups: GroupTables,
    file_info: (i64, i64),
    own_way: Vec<usize>,
}

/// An object taken up to be put down again: what the session holds of it.
#[derive(Clone)]
pub struct Lifted {
    object: reborn_core::scene::Object,
    /// Its record in the file it was taken from.
    block: Option<u32>,
    keys: Option<reborn_core::objkeys::ObjKeys>,
    la: Option<tabs::LinkAnim>,
    flags: Option<[bool; 4]>,
    as_box: bool,
    time_edit: Option<(f64, Mat3, Vec3)>,
    /// The file's own material, when it was changed here.
    orig_material: Option<reborn_core::material::Material>,
    terrain_edited: bool,
    origin: Option<Vec3>,
    /// Linked here, not in the file, to that one of the clipboard's items, and copied with it.
    hung: Option<usize>,
}

/// A light on the clipboard, its record and its lit volume.
#[derive(Clone)]
pub struct LiftedLight {
    pub light: reborn_core::scene::Light,
    pub block: Option<u32>,
    pub glow: Option<Object>,
    pub la: Option<tabs::LinkAnim>,
}

/// The Edit menu's clipboard.
#[derive(Clone, Default)]
pub struct Clip {
    pub items: Vec<Lifted>,
    pub lights: Vec<LiftedLight>,
    /// Paths: the line and, for one with a record in the file, its block; else what it was merged from.
    pub paths: Vec<(reborn_core::wire::PathLine, Option<(std::path::PathBuf, (u32, u32))>)>,
    /// Whole file groups among them: record and name.
    groups: Vec<(u32, String)>,
    /// The record of what was selected first.
    first: Option<u32>,
    /// The file they came from.
    bytes: Option<Arc<Vec<u8>>>,
    doc: u32,
    /// Made by Cut or Copy: what hangs on another thing taken goes with it alone.
    pub once: bool,
    /// What hangs on them without being selected, as it was then.
    below: Vec<Lifted>,
    below_lights: Vec<LiftedLight>,
}

pub fn file_info(imp: &Import) -> (i64, i64) {
    imp.info.map_or((0, 0), |(n, p)| (n as i64 - imp.scene.objects.len() as i64, p as i64 - imp.scene.objects.iter().map(|o| shape_polys(&o.shape)).sum::<i64>()))
}

/// The lit volume of the light with record `b`, among the file's objects.
pub fn volume_of(imp: &Import, b: u32) -> Option<usize> {
    let k = imp.light_blocks.iter().position(|&i| i == b)?;
    imp.scene.light_slots.iter().find(|&&(l, v)| l == k && imp.scene.light_volumes.contains(&v)).map(|s| s.1)
}

/// Move the object with record `b` by `v` in the world, at time `t`: `on` is where what it hangs on
/// stands now, which its record need not say (torusballet's Torus 1, turned by its tracks as the
/// document wakes: the key of Torus 2 on it goes by that turn, real/tp2). REBORN_KEYS_FROMRECORD:
/// by the records.
pub fn move_in(w: &mut Writer, b: u32, t: f64, v: Vec3, on: Option<(Mat3, Vec3)>, all: bool) -> bool {
    let Some((g, _)) = on.filter(|g| g.0.determinant().abs() > reborn_core::scene::tiny_det() && !reborn_core::envflag::flag("REBORN_KEYS_FROMRECORD")) else { return move_light(w, b, t, Mat3::IDENTITY, v, all) };
    let t0 = reborn_core::br3::Composite::parse(w.serialize()).ok().and_then(|c| c.anim_settings()).map_or(0.0, |a| a[2] as f64);
    reborn_core::objkeys::move_group(w, b, t, t0, (reborn_core::glam::DMat3::IDENTITY, g.as_dmat3().inverse() * v.as_dvec3()), all)
}

/// Move the light with record `b` by `m` and `v` in the world, at time `t`.
pub fn move_light(w: &mut Writer, b: u32, t: f64, m: Mat3, v: Vec3, all: bool) -> bool {
    let t0 = reborn_core::br3::Composite::parse(w.serialize()).ok().and_then(|c| c.anim_settings()).map_or(0.0, |a| a[2] as f64);
    let Some(p) = br3write::ptr_of(w, b) else { return false };
    let f = br3write::frame_of(w, p);
    let inv = f.0.inverse();
    // A plain move leaves the rows to the bit.
    let m = if m.abs_diff_eq(Mat3::IDENTITY, 1e-6) { reborn_core::glam::DMat3::IDENTITY } else { m.as_dmat3() };
    let d = (inv * m * f.0, inv * (m * f.1 + v.as_dvec3() - f.1));
    reborn_core::objkeys::move_group(w, b, t, t0, d, all)
}

thread_local! {
    /// The names given to copies not in the scene yet (`copy_name`).
    static GIVEN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl App {
    /// Whether the file's light with record block `b` hangs in a group.
    pub fn light_in_group(&self, b: u32) -> bool {
        self.file_light_links.get(&b).is_some_and(|l| matches!(l.parent, reborn_core::links::Link::File(p) if self.group_names.contains_key(&p)))
    }

    /// An object of the group that light hangs in.
    pub fn light_group_member(&self, b: u32) -> Option<usize> {
        let reborn_core::links::Link::File(p) = self.file_light_links.get(&b)?.parent else { return None };
        self.file_chains.iter().position(|c| c.contains(&p))
    }

    /// The open file's records, to read or change. They are taken apart once per file: Select All
    /// did so for each of storm's 441 cones, three seconds.
    pub fn writer(&self) -> Option<Writer> {
        let b = &self.source.as_ref()?.0;
        let key = (b.as_ptr() as usize, b.len(), self.loaded_at);
        let mut kept = self.parsed.borrow_mut();
        if kept.as_ref().is_none_or(|k| k.0 != key) {
            *kept = Some((key, Writer::new(b.clone())?));
        }
        kept.as_ref().map(|k| k.1.clone())
    }

    /// Put `bytes`, the open file with records added or moved (none taken away), in its place.
    /// Everything kept by the file's object numbers follows; the steps to undo keep the old one.
    pub fn rebase_source(&mut self, bytes: Vec<u8>) -> Option<Import> {
        let imp = reborn_core::br3::import(bytes.clone()).map_err(|e| eprintln!("bryce-reborn: {e}")).ok()?;
        let old = self.source.take()?;
        let by: HashMap<u32, usize> = imp.sources.iter().enumerate().filter_map(|(k, s)| Some((s.as_ref()?.block, k))).collect();
        // Those without a record of their own (light volumes) by their order.
        let plain: Vec<usize> = imp.sources.iter().enumerate().filter(|(_, s)| s.is_none()).map(|(k, _)| k).collect();
        let mut n = 0;
        let mut map: Vec<Option<usize>> = old
            .1
            .iter()
            .map(|s| match s {
                Some(s) => by.get(&s.block).copied(),
                None => {
                    n += 1;
                    plain.get(n - 1).copied()
                }
            })
            .collect();
        // A light's lit volume is its light's, whatever else came or went (Edit Lights).
        if plain.len() != old.1.iter().filter(|s| s.is_none()).count() {
            old.1.iter().zip(&mut map).filter(|(s, _)| s.is_none()).for_each(|(_, m)| *m = None);
        }
        if let Some(sc) = &self.scene_data {
            for &(l, v) in sc.light_slots.iter().filter(|s| sc.light_volumes.contains(&s.1)) {
                if let (Some(k), Some(b)) = (self.links.get(v).copied().flatten(), self.light_file.get(l).copied().flatten()) {
                    if let Some(m) = map.get_mut(k) {
                        *m = volume_of(&imp, b);
                    }
                }
            }
        }
        let mut mats: Vec<_> = imp.scene.objects.iter().map(|o| o.material.clone()).collect();
        for (k, m) in self.orig_materials.iter().enumerate() {
            if let Some(Some(j)) = map.get(k) {
                mats[*j] = m.clone();
            }
        }
        let base = Base {
            source: old,
            orig_materials: std::mem::replace(&mut self.orig_materials, mats),
            key_times: std::mem::replace(&mut self.key_times, imp.key_times.clone()),
            track_times: std::mem::replace(&mut self.track_times, imp.track_times.clone()),
            link_parent: std::mem::replace(&mut self.link_parent, imp.link_parent.clone()),
            file_links: std::mem::replace(&mut self.file_links, imp.links.clone()),
            file_light_links: std::mem::replace(&mut self.file_light_links, imp.light_blocks.iter().copied().zip(imp.light_links.iter().cloned()).collect()),
            file_light_blocks: std::mem::replace(&mut self.file_light_blocks, imp.light_blocks.clone()),
            link_names: std::mem::replace(&mut self.link_names, imp.link_names.clone()),
            group_names: std::mem::replace(&mut self.group_names, imp.group_names.clone()),
            groups: self.swap_groups(GroupTables {
                hung: imp.group_hung.clone(),
                on: imp.group_on.clone(),
                words: imp.group_words.clone(),
                blocks: imp.group_blocks.clone(),
                paths: imp.path_chains.clone(),
                lights: imp.light_chains.clone(),
            }),
            file_info: std::mem::replace(&mut self.file_info, file_info(&imp)),
            own_way: std::mem::replace(&mut self.own_way, imp.own_way.clone()),
        };
        self.keep_base(base);
        self.source = Some((bytes, imp.sources.clone()));
        let to = |k: usize| map.get(k).copied().flatten();
        self.links.iter_mut().for_each(|l| *l = l.and_then(to));
        self.mat_edited = self.mat_edited.iter().filter_map(|k| to(*k)).collect();
        self.marked = self.marked.iter().filter_map(|k| to(*k)).collect();
        self.terrain_edited = self.terrain_edited.iter().filter_map(|k| to(*k)).collect();
        self.file_pose = None;
        self.motion_cache.borrow_mut().clear();
        self.light_paths.borrow_mut().clear();
        self.motion_keys.borrow_mut().clear();
        self.loaded_at += 1;
        // It is still the same document: the key indicator stays (real/du3 s3).
        if let Some(k) = self.key_shown.as_mut().filter(|_| !reborn_core::envflag::flag("REBORN_KEYIND_BYSEL")) {
            k.0 .4 = self.loaded_at;
        }
        Some(imp)
    }

    /// Give the groups `gs` this boolean role: it is their records', what is in them keeps its own
    /// (real/rl2: Group 1 has 0x50000010, its members 0).
    pub fn set_group_roles(&mut self, gs: &[u32], role: Option<reborn_core::scene::Role>) {
        let Some(mut w) = self.writer() else { return };
        for g in gs {
            let (Some(ib), Some(name)) = (br3write::block_of(&w, *g), self.group_names.get(g)) else { continue };
            if let Some([a, v]) = br3write::words_of(&w, ib) {
                br3write::put_name_words(&mut w, ib, name, [a, reborn_core::br3::with_role(v, role)]);
            }
        }
        if let Some(imp) = self.rebase_source(w.serialize()) {
            self.group_roles_shown(gs, &imp);
        }
    }

    /// The boolean roles given to objects here go into their records, for what goes by them there: the
    /// corner triangles of a group's box (real/rl5 s6: duck all Positive, then grouped, has them).
    /// REBORN_GROUPTICKS_FILE: with Save only, as before.
    pub fn commit_roles(&mut self) {
        if off() || reborn_core::envflag::flag("REBORN_GROUPTICKS_FILE") {
            return;
        }
        let (Some((bytes, recs)), Some(sc)) = (&self.source, &self.scene_data) else { return };
        let Some(mut w) = Writer::new(bytes.clone()) else { return };
        let mut changed = false;
        for (i, o) in sc.objects.iter().enumerate() {
            if let Some(s) = self.links.get(i).copied().flatten().and_then(|k| recs.get(k)?.as_ref()) {
                changed |= br3write::put_role(&mut w, s.block, o.csg.map(|c| c.1));
            }
        }
        if changed {
            if let Some(imp) = self.rebase_source(w.serialize()) {
                self.group_roles_shown(&[], &imp);
            }
        }
    }

    /// The groups' roles as file `imp` has them, in the scene: their boxes' lines, and the groups in
    /// others that are solids there.
    pub fn group_roles_shown(&mut self, gs: &[u32], imp: &Import) {
        let Some(sc) = self.scene_data.as_mut() else { return };
        let first = sc.wire_only.len().saturating_sub(sc.group_boxes);
        for (b, g) in sc.wire_only[first..].iter_mut().zip(&self.box_chains).filter_map(|(b, c)| Some((b, c.last().filter(|g| gs.contains(g))?))) {
            b.csg = imp.group_words.get(g).and_then(|w| reborn_core::br3::role_bits(w[1])).map(|r| (0, r));
        }
        sc.group_ticks.resize(sc.group_boxes, false);
        for (t, c) in sc.group_ticks.iter_mut().zip(&self.box_chains) {
            if let Some(j) = imp.box_chains.iter().position(|b| b.last() == c.last()) {
                *t = imp.scene.group_ticks.get(j).copied().unwrap_or(false);
            }
        }
        sc.csg_sub.retain(|s| !gs.contains(&s.0));
        sc.csg_sub.extend(imp.scene.csg_sub.iter().filter(|s| gs.contains(&s.0)));
    }

    /// The undo and redo steps that go by the file as it was get it to hold.
    fn keep_base(&mut self, base: Base) {
        let base = Arc::new(base);
        for s in self.undo.iter_mut().chain(self.redo.iter_mut()).filter(|s| s.base.is_none()) {
            s.base = Some(base.clone());
        }
    }

    /// Go back to the file an undo step was made with.
    fn swap_groups(&mut self, g: GroupTables) -> GroupTables {
        GroupTables {
            hung: std::mem::replace(&mut self.group_hung, g.hung),
            on: std::mem::replace(&mut self.group_on, g.on),
            words: std::mem::replace(&mut self.group_words, g.words),
            blocks: std::mem::replace(&mut self.group_blocks, g.blocks),
            paths: std::mem::replace(&mut self.path_chains, g.paths),
            lights: std::mem::replace(&mut self.light_chains, g.lights),
        }
    }

    pub fn take_base(&mut self, base: &Arc<Base>) {
        let b = Base {
            source: base.source.clone(),
            orig_materials: base.orig_materials.clone(),
            key_times: base.key_times.clone(),
            track_times: base.track_times.clone(),
            link_parent: base.link_parent.clone(),
            file_links: base.file_links.clone(),
            file_light_links: base.file_light_links.clone(),
            file_light_blocks: base.file_light_blocks.clone(),
            link_names: base.link_names.clone(),
            group_names: base.group_names.clone(),
            groups: base.groups.clone(),
            file_info: base.file_info,
            own_way: base.own_way.clone(),
        };
        // An empty one stands for a document without a file (`give_records`).
        let source = self.source.take().unwrap_or_default();
        let now = Base {
            source,
            orig_materials: std::mem::replace(&mut self.orig_materials, b.orig_materials),
            key_times: std::mem::replace(&mut self.key_times, b.key_times),
            track_times: std::mem::replace(&mut self.track_times, b.track_times),
            link_parent: std::mem::replace(&mut self.link_parent, b.link_parent),
            file_links: std::mem::replace(&mut self.file_links, b.file_links),
            file_light_links: std::mem::replace(&mut self.file_light_links, b.file_light_links),
            file_light_blocks: std::mem::replace(&mut self.file_light_blocks, b.file_light_blocks),
            link_names: std::mem::replace(&mut self.link_names, b.link_names),
            group_names: std::mem::replace(&mut self.group_names, b.group_names),
            groups: self.swap_groups(b.groups),
            file_info: std::mem::replace(&mut self.file_info, b.file_info),
            own_way: std::mem::replace(&mut self.own_way, b.own_way),
        };
        self.keep_base(now);
        self.source = Some(b.source).filter(|s| !s.0.is_empty());
        self.file_pose = None;
        self.motion_cache.borrow_mut().clear();
        self.light_paths.borrow_mut().clear();
        self.motion_keys.borrow_mut().clear();
        self.loaded_at += 1;
        // It is still the same document: the key indicator stays (real/du3 s3).
        if let Some(k) = self.key_shown.as_mut().filter(|_| !reborn_core::envflag::flag("REBORN_KEYIND_BYSEL")) {
            k.0 .4 = self.loaded_at;
        }
    }

    /// The outermost groups of the file that were moved, turned or resized whole since the file
    /// was read at this time go into its records, as the original has them
    /// (`objkeys::move_group`): the group's own place and keys, nothing in it.
    pub fn commit_groups(&mut self) {
        self.commit_carriers();
        self.commit_whole_groups();
        self.commit_lights();
        self.commit_paths();
    }

    /// An object that a group hangs on and that was moved goes into its record first: what the group
    /// itself was moved by is what is left then. Real calypso, everything moved half a unit: the
    /// spheres' records and their groups' both change by half and the lamps in them go a whole
    /// unit (real/hg5). REBORN_GROUP_STAYS: groups do not go with what they hang on.
    fn commit_carriers(&mut self) {
        if off() || self.group_on.is_empty() || reborn_core::envflag::flag("REBORN_GROUP_STAYS") {
            return;
        }
        let mut on: Vec<(u32, usize)> = self.group_on.iter().filter(|(g, _)| !self.ungrouped.contains(g)).filter_map(|(g, _)| Some((*g, self.carrier(*g)?))).collect();
        on.sort_unstable();
        let mut seen: Vec<usize> = Vec::new();
        for &(_, i) in &on {
            if seen.contains(&i) {
                continue;
            }
            seen.push(i);
            self.read_file_pose();
            let k = self.links.get(i).copied().flatten();
            let (Some(k), Some(x)) = (k, self.scene_data.as_ref().and_then(|s| s.objects.get(i)?.xform)) else { continue };
            let Some(f) = self.file_pose.as_ref().and_then(|p| p.1.get(k).copied().flatten()) else { continue };
            let Some(b) = self.source.as_ref().and_then(|s| s.1.get(k)?.as_ref()).map(|s| s.block) else { continue };
            let m = x.to_local.inverse() * f.to_local;
            let m = if m.abs_diff_eq(Mat3::IDENTITY, 1e-5) { Mat3::IDENTITY } else { m };
            let v = x.origin - m * f.origin;
            if !m.is_finite() || !v.is_finite() || (m == Mat3::IDENTITY && v.length() <= 1e-4) {
                continue;
            }
            let Some(mut w) = self.writer() else { return };
            let hung: Vec<u32> = on.iter().filter(|h| h.1 == i).map(|h| h.0).collect();
            let was: Vec<_> = hung.iter().map(|&g| br3write::frame_of(&w, g)).collect();
            let done = match self.keys.get(&i) {
                Some(ks) => ks.write(&mut w, b, None),
                None => move_light(&mut w, b, self.time, m, v, self.fresh.contains(&b)),
            };
            if !done {
                continue;
            }
            let now: Vec<_> = hung.iter().map(|&g| br3write::frame_of(&w, g)).collect();
            let ptr = |l: &Option<u32>| l.and_then(|b| br3write::ptr_of(&w, b));
            let inside: Vec<Option<usize>> = self.light_file.iter().map(|l| ptr(l).and_then(|p| hung.iter().position(|&g| br3write::is_inside(&w, p, g)))).collect();
            if self.rebase_source(w.serialize()).is_none() {
                continue;
            }
            self.keys.remove(&i);
            self.fresh.remove(&b);
            // Its lights went along: what they were moved by themselves is what is left.
            let Some(sc) = self.scene_data.as_mut() else { return };
            for (l, h) in sc.lights.iter_mut().zip(&inside) {
                let (Some(h), Some((a, d))) = (*h, l.moved) else { continue };
                let (f0, f1) = (was[h], now[h]);
                let back = f0.0 * f1.0.inverse();
                let to = back * (d.as_dvec3() - f1.1) + f0.1;
                let left = ((back * a.as_dmat3()).as_mat3(), to.as_vec3());
                l.moved = (!left.0.abs_diff_eq(Mat3::IDENTITY, 1e-5) || left.1.length() > 1e-4).then_some(left);
            }
        }
    }

    /// Moved paths too, with a position key at this time: statue's path has none, and one at 10 s
    /// after it was moved there (real/tq5). REBORN_PATH_NOKEYS: its record and the key that was
    /// there on Save, as before.
    fn commit_paths(&mut self) {
        if off() || reborn_core::envflag::flag("REBORN_PATH_NOKEYS") {
            return;
        }
        let moved: Vec<usize> = (0..self.path_base.min(self.path_lines.len())).filter(|&k| self.path_lines[k].moved != Vec3::ZERO).collect();
        let Some(mut w) = self.source.as_ref().filter(|_| !moved.is_empty()).and_then(|(b, _)| Writer::new(b.clone())) else { return };
        let done: Vec<usize> = moved.into_iter().filter(|&k| move_light(&mut w, self.path_lines[k].id, self.time, Mat3::IDENTITY, self.path_lines[k].moved, self.fresh.contains(&self.path_lines[k].id))).collect();
        if done.is_empty() || self.rebase_source(w.serialize()).is_none() {
            return;
        }
        for k in done {
            let p = &mut self.path_lines[k];
            self.fresh.remove(&p.id);
            let d = std::mem::replace(&mut p.moved, Vec3::ZERO);
            if let Some(b) = &mut p.stored_box {
                b.iter_mut().for_each(|c| *c += d);
            }
        }
    }

    /// The file's lights that were moved, turned or resized go into their records the same way, with
    /// a key at this time: a light is the same kind of record as an object, and a moved object gets
    /// its key there (real/kk5). The save put the new place into every key of a light that has one
    /// key and only into the record of one that has more, so pendulum's second light went back.
    /// REBORN_LIGHT_NOKEYS: so, as before.
    fn commit_lights(&mut self) {
        if off() || reborn_core::envflag::flag("REBORN_LIGHT_NOKEYS") || self.lights_linked() {
            return;
        }
        let Some(sc) = &self.scene_data else { return };
        let moved: Vec<(usize, u32, Mat3, Vec3)> = sc.lights.iter().enumerate().filter_map(|(k, l)| {
            let (m, v) = l.moved?;
            Some((k, self.light_file.get(k).copied().flatten()?, m, v))
        }).filter(|(_, _, m, v)| m.is_finite() && v.is_finite()).collect();
        let Some(mut w) = Some(()).filter(|_| !moved.is_empty()).and_then(|_| self.writer()) else { return };
        let mut done = Vec::new();
        // A group with nothing but lights in it that went as one is what gets the key, and its
        // lights keep theirs: discorock's Group 1, moved with everything (real/hk3).
        // REBORN_LIGHTGROUP_KEYSMEMBERS: each light, as before.
        let tops: std::collections::BTreeSet<u32> = moved.iter().filter_map(|m| self.light_top(m.0)).collect();
        for g in tops.into_iter().filter(|_| !reborn_core::envflag::flag("REBORN_LIGHTGROUP_KEYSMEMBERS")) {
            let of = |k: usize| self.light_top(k) == Some(g);
            let ours: Vec<_> = moved.iter().filter(|m| of(m.0)).collect();
            let (m, v) = (ours[0].2, ours[0].3);
            let whole = (0..self.light_file.len()).filter(|&k| of(k)).count() == ours.len()
                && ours.iter().all(|o| o.2.abs_diff_eq(m, 1e-5) && o.3.abs_diff_eq(v, 1e-4 * (1.0 + v.length())))
                && (0..self.path_lines.len()).all(|k| self.path_top(k) != Some(g))
                && self.file_chains.iter().enumerate().all(|(i, c)| c.first() != Some(&g) || self.is_glow(i));
            let Some(b) = br3write::block_of(&w, g).filter(|_| whole) else { continue };
            if move_light(&mut w, b, self.time, m, v, self.fresh.contains(&b)) {
                self.fresh.remove(&b);
                done.extend(ours.iter().map(|o| o.0));
            }
        }
        for (k, b, m, v) in moved {
            if done.contains(&k) {
                continue;
            }
            if move_light(&mut w, b, self.time, m, v, self.fresh.contains(&b)) {
                self.fresh.remove(&b);
                done.push(k);
            }
        }
        if done.is_empty() {
            return;
        }
        if let Some(imp) = self.rebase_source(w.serialize()) {
            if let Some(sc) = self.scene_data.as_mut() {
                done.iter().filter_map(|&k| sc.lights.get_mut(k).map(|l| l.moved = None)).count();
            }
            self.saved_lights(&imp);
        }
    }

    /// The lights' places at the document's saved time (`SavedTime`), of the file as it is now:
    /// for each light here its record's, for one without a record its own.
    fn saved_lights(&mut self, imp: &Import) {
        let (Some(sc), Some(st)) = (self.scene_data.as_mut(), &imp.scene.saved_time) else { return };
        let Some(old) = sc.saved_time.clone().filter(|_| !reborn_core::envflag::flag("REBORN_SAVEDTIME_ALL")) else { return };
        let mut new = (*old).clone();
        (new.view_lights, new.lights) = sc
            .lights
            .iter()
            .enumerate()
            .map(|(k, l)| {
                let j = self.light_file.get(k).copied().flatten().and_then(|b| imp.light_blocks.iter().position(|x| *x == b));
                let there = j.and_then(|j| Some((*st.view_lights.get(j)?, st.lights.get(j)?))).filter(|(p, _)| (*p - l.position).length() <= 1e-5 * (1.0 + p.length()));
                (l.position, there.map_or_else(|| l.clone(), |t| t.1.clone()))
            })
            .unzip();
        sc.saved_time = Some(std::sync::Arc::new(new));
    }

    fn commit_whole_groups(&mut self) {
        if off() || self.group_names.is_empty() {
            return;
        }
        let Some(sc) = &self.scene_data else { return };
        let mut tops: Vec<u32> = Vec::new();
        for (i, c) in self.file_chains.iter().enumerate().take(sc.objects.len()) {
            if let Some(g) = c.first().filter(|g| self.links.get(i).copied().flatten().is_some() && self.group_names.contains_key(g) && !self.ungrouped.contains(g) && !tops.contains(g)) {
                tops.push(*g);
            }
        }
        if tops.is_empty() {
            return;
        }
        self.read_file_pose();
        let (Some(sc), Some(pose)) = (&self.scene_data, &self.file_pose) else { return };
        let mut moved: Vec<(u32, Mat3, Vec3)> = Vec::new();
        for g in tops {
            let mut d: Option<(Mat3, Vec3)> = None;
            let mut whole = true;
            for (i, o) in sc.objects.iter().enumerate().filter(|(i, _)| self.file_chains.get(*i).and_then(|c| c.first()) == Some(&g)) {
                let was = self.links.get(i).copied().flatten().and_then(|k| pose.1.get(k).copied().flatten());
                let (Some(x), Some(f)) = (o.xform, was) else {
                    whole &= o.xform.is_none();
                    continue;
                };
                if self.keys.contains_key(&i) || self.time_edits.contains_key(&i) {
                    whole = false;
                    break;
                }
                let m = x.to_local.inverse() * f.to_local;
                let e = (m, x.origin - m * f.origin);
                // Compared by where it takes the object, so a small one far off does not blur it.
                let same = d.is_none_or(|(a, b)| {
                    let (now, want) = (x.to_local.inverse(), a * f.to_local.inverse());
                    let s = now.to_cols_array().iter().fold(1e-6f32, |s, v| s.max(v.abs()));
                    now.abs_diff_eq(want, 1e-3 * s) && (a * f.origin + b - x.origin).length() <= 1e-3 * (1.0 + x.origin.length())
                });
                whole &= same && m.is_finite() && e.1.is_finite();
                d = d.or(Some(e));
            }
            if let (Some((m, v)), true) = (d, whole) {
                let still = m.abs_diff_eq(Mat3::IDENTITY, 1e-5);
                if !still || v.length() > 1e-4 {
                    // A plain move leaves the rows to the bit.
                    moved.push((g, if still { Mat3::IDENTITY } else { m }, v));
                }
            }
        }
        if moved.is_empty() {
            return;
        }
        let Some(mut w) = self.writer() else { return };
        let t0 = reborn_core::br3::Composite::parse(self.source.as_ref().unwrap().0.clone()).ok().and_then(|c| c.anim_settings()).map_or(0.0, |a| a[2] as f64);
        let mut done: Vec<(u32, Mat3, Vec3)> = Vec::new();
        for (g, m, v) in moved {
            let Some(ib) = br3write::block_of(&w, g) else { continue };
            let f = br3write::frame_of(&w, g);
            let inv = f.0.inverse();
            let d = (inv * m.as_dmat3() * f.0, inv * (m.as_dmat3() * f.1 + v.as_dvec3() - f.1));
            if reborn_core::objkeys::move_group(&mut w, ib, self.time, t0, d, self.fresh.contains(&ib)) {
                done.push((g, m, v));
            }
        }
        if done.is_empty() {
            return;
        }
        let lights: Vec<usize> = self
            .light_file
            .iter()
            .enumerate()
            .filter(|(_, b)| b.and_then(|b| br3write::ptr_of(&w, b)).is_some_and(|p| done.iter().any(|(g, _, _)| br3write::is_inside(&w, p, *g))))
            .map(|(k, _)| k)
            .collect();
        let tops: HashSet<u32> = done.iter().map(|d| d.0).collect();
        let rebased = self.rebase_source(w.serialize());
        if let Some(new) = &rebased {
            self.read_file_pose();
            // Its members stand where the file now has them, to the last bit: lighttut's lighthouse
            // moved 0.3 stood 1e-7 off, enough to show its lamp's two faces the other way round.
            for i in 0..self.file_chains.len() {
                let (true, Some(k)) = (self.file_chains[i].first().is_some_and(|g| tops.contains(g)), self.links.get(i).copied().flatten()) else { continue };
                let (Some(x), Some(o)) = (self.file_pose.as_ref().and_then(|p| p.1.get(k).copied().flatten()), self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i))) else { continue };
                if o.xform.is_some() {
                    o.xform = Some(x);
                }
                if let Some(sc) = self.scene_data.as_mut() {
                    sc.render_poses.retain(|r| r.0 != i);
                    sc.render_poses.extend(new.scene.render_poses.iter().filter(|r| r.0 == k).map(|r| (i, r.1, r.2)));
                }
            }
        }
        if rebased.is_some() {
            // The lights in them went along on the screen already, or should have.
            self.read_file_pose();
            let Some(imp) = self.source.as_ref().and_then(|(b, _)| self.import_here(b.clone()).ok()) else { return };
            let Some(sc) = self.scene_data.as_mut() else { return };
            for k in lights {
                let (Some(l), Some(b)) = (sc.lights.get_mut(k), self.light_file.get(k).copied().flatten()) else { continue };
                let Some(n) = imp.light_blocks.iter().position(|&i| i == b).and_then(|j| imp.scene.lights.get(j)) else { continue };
                let mut n = n.clone();
                if l.relit {
                    n.relight(l);
                }
                *l = n;
            }
            self.saved_lights(&imp);
        }
    }

    /// Whether object `i` hangs elsewhere than in the file.
    fn moved_link(&self, i: usize) -> bool {
        use reborn_core::links::Link;
        let file = self.links.get(i).copied().flatten().and_then(|k| self.file_links.get(k)).map_or(Link::None, |l| l.parent);
        match (file, self.obj_la.get(&i).map_or(Link::None, |l| l.parent)) {
            (Link::Obj(q), Link::Obj(p)) => self.links.get(p).copied().flatten() != Some(q),
            (a, b) => a != b,
        }
    }

    /// The object `i` was linked to here, when the file has it elsewhere.
    fn hung_here(&self, i: usize) -> Option<usize> {
        use reborn_core::links::Link;
        let Link::Obj(p) = self.obj_la.get(&i)?.parent else { return None };
        let k = self.links.get(i).copied().flatten();
        let file = k.and_then(|k| self.file_links.get(k)).map_or(Link::None, |l| l.parent);
        let same = matches!((file, self.links.get(p).copied().flatten()), (Link::Obj(q), Some(pk)) if q == pk);
        (!same).then_some(p)
    }

    fn lift(&self, i: usize) -> Option<Lifted> {
        let object = self.scene_data.as_ref()?.objects.get(i)?.clone();
        let k = self.links.get(i).copied().flatten();
        Some(Lifted {
            object,
            block: k.filter(|_| !off()).and_then(|k| self.source.as_ref()?.1.get(k)?.as_ref()).map(|s| s.block),
            keys: self.keys.get(&i).cloned(),
            la: self.obj_la.get(&i).cloned(),
            flags: self.obj_flags.get(&i).copied(),
            as_box: self.as_box.contains(&i),
            time_edit: self.time_edits.get(&i).copied(),
            orig_material: k.filter(|k| self.mat_edited.contains(k)).and_then(|k| self.orig_materials.get(k).cloned()),
            terrain_edited: k.is_some_and(|k| self.terrain_edited.contains(&k)),
            origin: self.scene_data.as_ref()?.origin_lines.iter().find(|l| l.0 == i).map(|l| l.1),
            hung: None,
        })
    }

    /// The selection, to be copied.
    pub fn lift_selected(&mut self) -> Clip {
        self.commit_groups();
        let w = self.writer();
        let tops = if off() { Vec::new() } else { self.selected_file_groups() };
        let sel = self.sel_all();
        let mut items: Vec<Lifted> = sel.iter().filter_map(|&i| self.lift(i)).collect();
        // What was hung on them here comes along as what hangs on them in the file does.
        let mut who = sel;
        let mut at = 0;
        while at < who.len() && who.len() == items.len() {
            let n = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
            for j in 0..n {
                if self.hung_here(j) == Some(who[at]) && (at >= self.sel_all().len() || !self.sel_all().contains(&j)) && !who.contains(&j) {
                    if let Some(mut l) = self.lift(j) {
                        l.hung = Some(at);
                        items.push(l);
                        who.push(j);
                    }
                }
            }
            at += 1;
        }
        let lit = self.lights_edited();
        let whose: Vec<reborn_core::links::Link> = {
            use reborn_core::links::Link;
            who.iter().map(|&i| Link::Obj(i)).chain(tops.iter().map(|&g| Link::File(g))).chain(lit.iter().map(|&k| Link::Light(k))).chain(self.paths_selected().into_iter().map(|k| Link::File(self.path_lines[k].ptr))).collect()
        };
        let (n, nl) = self.scene_data.as_ref().map_or((0, 0), |s| (s.objects.len(), s.lights.len()));
        let hangs = |l: reborn_core::links::Link| !off() && whose.iter().any(|w| self.hangs_on(l, *w));
        let below = (0..n).filter(|i| !who.contains(i) && !self.is_glow(*i) && hangs(reborn_core::links::Link::Obj(*i))).filter_map(|i| self.lift(i)).collect();
        let below_lights = (0..nl).filter(|k| !lit.contains(k) && hangs(reborn_core::links::Link::Light(*k))).filter_map(|k| self.lift_light(k)).collect();
        Clip {
            once: false,
            below,
            below_lights,
            items,
            lights: lit.iter().filter_map(|&k| self.lift_light(k)).collect(),
            paths: self.paths_selected().into_iter().filter(|_| !off()).map(|k| (self.path_lines[k].clone(), self.merged_paths.iter().find(|m| m.0 == k).map(|m| (m.1.clone(), m.2)))).collect(),
            groups: tops.iter().filter_map(|g| Some((br3write::block_of(w.as_ref()?, *g)?, self.group_names.get(g)?.clone()))).collect(),
            bytes: self.source.as_ref().map(|(b, _)| Arc::new(b.clone())),
            doc: self.doc_no,
            first: self.first_selected().and_then(|l| match l {
                reborn_core::links::Link::Obj(i) => Some(self.source.as_ref()?.1.get(self.links.get(i).copied().flatten()?)?.as_ref()?.block),
                reborn_core::links::Link::Light(k) => self.light_file.get(k).copied().flatten(),
                _ => None,
            }),
        }
    }

    fn lift_light(&self, k: usize) -> Option<LiftedLight> {
        let sc = self.scene_data.as_ref()?;
        Some(LiftedLight {
            light: sc.lights.get(k)?.clone(),
            block: self.light_file.get(k).copied().flatten().filter(|_| !off()),
            glow: self.light_volume(k).and_then(|v| sc.objects.get(v).cloned()),
            la: self.light_la.get(&k).cloned(),
        })
    }

    /// The links and options of a copied light: `was`, the original's as set here, but where its
    /// record `to` hangs, in the copied group or beside the original (real/hg2: Group 7 of calypso
    /// duplicated is Group 9 with both its cone lights in it).
    fn copied_options(&self, imp: Option<&Import>, to: Option<u32>, was: Option<tabs::LinkAnim>) -> Option<tabs::LinkAnim> {
        use reborn_core::links::Link;
        let file = imp.zip(to).and_then(|(i, b)| i.light_links.get(i.light_blocks.iter().position(|x| *x == b)?));
        let Some(file) = file else { return was };
        let here = |l: Link| match l {
            Link::Obj(q) => self.links.iter().position(|x| *x == Some(q)).map_or(Link::None, Link::Obj),
            Link::Light(j) => imp.and_then(|i| i.light_blocks.get(j)).and_then(|b| self.light_file.iter().position(|f| f == &Some(*b))).map_or(Link::None, Link::Light),
            l => l,
        };
        let mut v = was.unwrap_or_else(|| tabs::LinkAnim::from_file(file));
        if !matches!(v.parent, Link::Obj(_) | Link::Light(_) | Link::Camera) || matches!(file.parent, Link::File(_)) {
            v.parent = here(file.parent);
        }
        Some(v)
    }

    /// A copy's name: the object's own with the next number (real/du1: the duck's "Mesh 2" copied
    /// is "Mesh 3"; du4: "Water Plane 1" gives "Water Plane 2"; du2: "Group 4" gives "Group 5";
    /// du3: a group without a name " 1", then " 2").
    pub fn copy_name(&mut self, name: &str) -> String {
        if !reborn_core::envflag::flag("REBORN_COPYNAME_MAX") {
            // 0x575cb0: the number behind the name and one, or 1 where there is none (with a blank
            // before it, if the name does not end in one), and on while the document has the name.
            let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
            let n = name[stem.len()..].parse::<usize>().map_or(1, |n| n + 1);
            let stem = if stem.len() == name.len() && !name.ends_with(' ') { format!("{stem} ") } else { stem.to_string() };
            let n = (n..n + 100_000).find(|n| !self.has_name(&format!("{stem}{n}"))).unwrap_or(n);
            let s = format!("{stem}{n}");
            GIVEN.with(|g| g.borrow_mut().push(s.clone()));
            return s;
        }
        let kind = name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
        let number = |s: &str| s.strip_prefix(kind)?.trim().parse::<usize>().ok();
        let scene = self.scene_data.iter();
        let used = scene.clone().flat_map(|s| s.objects.iter()).filter_map(|o| number(&o.name)).chain(scene.flat_map(|s| s.lights.iter()).filter_map(|l| number(&l.name))).chain(self.group_names.values().filter_map(|n| number(n))).chain(self.path_lines.iter().filter_map(|p| number(&p.name))).max().unwrap_or(0);
        let mut seq = NAME_SEQ.lock().unwrap();
        let e = seq.entry(kind.to_string()).or_insert(0);
        *e = (*e + 1).max(used + 1);
        format!("{kind} {e}")
    }

    /// Something in the document, or a copy about to be put there, is called this.
    fn has_name(&self, s: &str) -> bool {
        self.scene_data.iter().any(|d| d.objects.iter().any(|o| o.name == s) || d.lights.iter().any(|l| l.name == s))
            || self.group_names.values().any(|n| n == s)
            || self.path_lines.iter().any(|p| p.name == s)
            || GIVEN.with(|g| g.borrow().iter().any(|n| n == s))
    }

    /// The name of a new thing: the count of its kind since the document was opened goes up by one,
    /// and on while the document has the name (0x41d710, 0x575cb0).
    pub fn new_name(&mut self, kind: &str) -> String {
        if reborn_core::envflag::flag("REBORN_COPYNAME_MAX") {
            return self.copy_name(&format!("{kind} 1"));
        }
        GIVEN.with(|g| g.borrow_mut().clear());
        let mut n = {
            let mut seq = NAME_SEQ.lock().unwrap();
            let e = seq.entry(kind.to_string()).or_insert(0);
            *e += 1;
            *e
        };
        while self.has_name(&format!("{kind} {n}")) {
            n += 1;
        }
        format!("{kind} {n}")
    }

    /// Put copies of `clip` into the scene; the new objects and lights.
    pub fn put_down(&mut self, clip: &Clip, rename: bool) -> (Vec<usize>, Vec<usize>, Vec<usize>) {
        let same = clip.doc == self.doc_no;
        GIVEN.with(|g| g.borrow_mut().clear());
        let from = if same { None } else { clip.bytes.as_ref().and_then(|b| Writer::new(b.to_vec())) };
        let mut names: Vec<Option<String>> = clip.items.iter().map(|_| None).collect();
        // Records to copy: the groups, then what is not in one, in the file's order as they stand.
        let mut units: Vec<(u32, Option<String>)> = Vec::new();
        let own;
        let w = match &from {
            Some(w) => Some(w),
            None => {
                own = self.writer();
                own.as_ref()
            }
        };
        // Paste puts everything down once, whatever hangs on it as it was and under its old name:
        // heirspinner and calypso, all cut and pasted, are the trees they were, the outermost things
        // numbered (real/hy3, hy5), and heirspinner copied has one more of it beside (real/hi2).
        // REBORN_PASTE_EACH: each thing selected by itself besides, as before.
        let under: HashSet<u32> = w.filter(|_| clip.once && !reborn_core::envflag::flag("REBORN_PASTE_EACH")).map_or_else(HashSet::new, |w| {
            let blocks: Vec<u32> = clip.groups.iter().map(|g| g.0).chain(clip.items.iter().filter_map(|o| o.block)).chain(clip.lights.iter().filter_map(|l| l.block)).chain(clip.paths.iter().filter(|p| p.1.is_none()).map(|p| p.0.id)).collect();
            let ptrs: HashSet<u32> = blocks.iter().filter_map(|b| br3write::ptr_of(w, *b)).collect();
            let below = |b: &u32| {
                let (mut p, mut n) = (br3write::ptr_of(w, *b).and_then(|p| br3write::parent_of(w, p)), 0);
                while let Some(q) = p.filter(|_| n < 64) {
                    if ptrs.contains(&q) {
                        return true;
                    }
                    (p, n) = (br3write::parent_of(w, q), n + 1);
                }
                false
            };
            blocks.iter().copied().filter(below).collect()
        });
        // The names that come back with one: calypso's Sphere 5, pasted after Sphere 2 with its Sphere
        // 6, is Sphere 7 (real/hy5).
        let mut with: HashMap<u32, Vec<String>> = HashMap::new();
        if let Some(w) = w.filter(|_| !under.is_empty()) {
            let tops: HashMap<u32, u32> = clip.groups.iter().map(|g| g.0).chain(clip.items.iter().filter_map(|o| o.block)).filter(|b| !under.contains(b)).filter_map(|b| Some((br3write::ptr_of(w, b)?, b))).collect();
            let all = clip.groups.iter().map(|g| (g.0, &g.1)).chain(clip.items.iter().chain(&clip.below).filter_map(|o| Some((o.block?, &o.object.name)))).chain(clip.lights.iter().chain(&clip.below_lights).filter_map(|l| Some((l.block?, &l.light.name))));
            for (b, name) in all {
                let (mut p, mut n) = (br3write::ptr_of(w, b).and_then(|p| br3write::parent_of(w, p)), 0);
                while let Some(q) = p.filter(|_| n < 64) {
                    if let Some(t) = tops.get(&q) {
                        with.entry(*t).or_default().push(name.clone());
                    }
                    (p, n) = (br3write::parent_of(w, q), n + 1);
                }
            }
        }
        let give = |b: u32| GIVEN.with(|g| g.borrow_mut().extend(with.get(&b).into_iter().flatten().cloned()));
        for (b, name) in clip.groups.iter().filter(|g| !under.contains(&g.0)) {
            let n = rename.then(|| self.copy_name(name));
            give(*b);
            units.push((*b, n));
        }
        let ng = units.len();
        // The members of the groups, each with the record of its group.
        let inner: HashMap<u32, u32> = {
            w.map_or_else(HashMap::new, |w| {
                let tops: Vec<(u32, u32)> = clip.groups.iter().filter_map(|(b, _)| Some((*b, br3write::ptr_of(w, *b)?))).collect();
                let blocks = clip.items.iter().filter_map(|o| o.block).chain(clip.lights.iter().filter_map(|l| l.block));
                // What hangs on a member is no member: heirspinner, all copied, has each selected
                // sphere of its chains copied once more where it hangs (Sphere 16 to 65) beside the
                // chains of Group 2 (real/gq3). REBORN_COPY_GROUPDEEP: not, as before.
                let deep = reborn_core::envflag::flag("REBORN_COPY_GROUPDEEP");
                let groups: HashSet<u32> = w.instances().get("C3dGroupType").into_iter().flatten().map(|g| g.ptr).collect();
                let member = |p: u32, g: u32| {
                    let mut q = br3write::parent_of(w, p);
                    while let Some(x) = q.filter(|x| *x != g && groups.contains(x)) {
                        q = br3write::parent_of(w, x);
                    }
                    q == Some(g)
                };
                blocks.filter_map(|b| br3write::ptr_of(w, b).and_then(|p| tops.iter().find(|g| if deep { br3write::is_inside(w, p, g.1) } else { member(p, g.1) })).map(|g| (b, g.0))).collect()
            })
        };
        for (i, l) in clip.items.iter().enumerate() {
            if l.block.is_some_and(|b| inner.contains_key(&b) || under.contains(&b)) {
                continue;
            }
            let n = (rename && l.hung.is_none()).then(|| self.copy_name(&l.object.name));
            names[i] = n.clone();
            if let Some(b) = l.block {
                give(b);
                units.push((b, n));
            }
        }
        let mut light_names: Vec<Option<String>> = Vec::new();
        for LiftedLight { light: l, block: b, .. } in &clip.lights {
            let n = b.is_none_or(|b| !inner.contains_key(&b) && !under.contains(&b)).then(|| self.copy_name(&l.name));
            light_names.push(n.clone());
            if let (Some(b), true) = (b, n.is_some()) {
                units.push((*b, n));
            }
        }
        // Real statue's path, copied with everything else, is "Path 2" (real/tq6).
        let path_names: Vec<String> = clip.paths.iter().map(|(p, _)| self.copy_name(&p.name)).collect();
        for ((p, merged), n) in clip.paths.iter().zip(&path_names) {
            if merged.is_none() && !under.contains(&p.id) {
                units.push((p.id, Some(n.clone())));
            }
        }
        // In the document's order, what was selected first before the rest (`first_selected`); a group
        // that hangs on something after it: Sphere 1 of calypso duplicated is Sphere 8 with Group 6
        // alone, then Group 9 is made beside that on Sphere 1 (real/hy1).
        // REBORN_COPY_GROUPSFIRST: the groups before everything, as before.
        let mut turn: Vec<usize> = (0..units.len()).collect();
        if let (true, Some((b, _)), false) = (same, &self.source, reborn_core::envflag::flag("REBORN_COPY_BYKIND")) {
            if let Some(w) = Writer::new(b.clone()) {
                let order = br3write::blocks_in_order(&w);
                // A member of a group stands for that: brycetitleart opens with its Group 1 selected,
                // which is pasted before the rest (real/hi8).
                let first = clip.first.map(|b| {
                    let (mut p, mut n) = (br3write::ptr_of(&w, b), 0);
                    while let Some(q) = p.filter(|_| n < 64) {
                        if let Some(u) = units.iter().find(|u| br3write::ptr_of(&w, u.0) == Some(q)) {
                            return u.0;
                        }
                        (p, n) = (br3write::parent_of(&w, q), n + 1);
                    }
                    b
                });
                let at = |b: u32| if Some(b) == first { 0 } else { order.iter().position(|o| *o == b).map_or(usize::MAX, |k| k + 1) };
                units[ng..].sort_by_key(|u| at(u.0));
                if !reborn_core::envflag::flag("REBORN_COPY_GROUPSFIRST") {
                    turn.sort_by_key(|&u| at(units[u].0));
                }
            }
        }
        let made = if units.is_empty() { None } else { self.adopt(from.as_ref(), &turn.iter().map(|&u| units[u].clone()).collect::<Vec<_>>(), None) };
        // Which copy is whose: one with a unit of its own is that unit's first, one in a group is in
        // the group's; the rest came along with what they hang on.
        let mut pairs: Vec<Vec<(u32, u32)>> = vec![Vec::new(); if made.is_some() { units.len() } else { 0 }];
        for (p, &u) in made.iter().flat_map(|m| &m.1).zip(&turn) {
            pairs[u] = p.clone();
        }
        let new_block = |b: u32| -> Option<u32> {
            match units.iter().skip(ng).position(|u| u.0 == b) {
                Some(u) => pairs.get(u + ng)?.first().map(|p| p.1),
                None => pairs.iter().take(if under.contains(&b) { pairs.len() } else { ng }).flatten().find(|p| p.0 == b).map(|p| p.1),
            }
        };
        // Copies get a key in every track when they are first moved (`ObjKeys::key_all`).
        // REBORN_COPY_FEWKEYS: only in those that change, as before.
        if !reborn_core::envflag::flag("REBORN_COPY_FEWKEYS") {
            self.fresh.extend(pairs.iter().filter_map(|p| p.first()).map(|p| p.1));
        }
        let used: HashSet<u32> = clip.items.iter().filter_map(|l| l.block).chain(clip.lights.iter().filter_map(|l| l.block)).filter_map(new_block).collect();
        let imp = made.map(|m| m.0);
        let by: HashMap<u32, usize> = imp.iter().flat_map(|i| i.sources.iter().enumerate()).filter_map(|(k, s)| Some((s.as_ref()?.block, k))).collect();
        let (mut along, mut picked) = (Vec::new(), Vec::new());
        let mut objs = Vec::new();
        for (l, name) in clip.items.iter().zip(names) {
            let k = l.block.and_then(new_block).and_then(|b| by.get(&b)).copied();
            let Some(sc) = self.scene_data.as_mut() else { break };
            let i = sc.objects.len();
            let mut o = l.object.clone();
            if let Some(n) = name {
                o.name = n;
            }
            if let (Some(k), Some(imp)) = (k, &imp) {
                o.csg = match (o.csg, imp.scene.objects[k].csg) {
                    (Some((_, r)), Some((g, _))) => Some((g, r)),
                    (o, n) => n.or(o.map(|(_, r)| (0, r))),
                };
                self.links.push(Some(k));
                if let Some(m) = &l.orig_material {
                    self.mat_edited.insert(k);
                    self.orig_materials[k] = m.clone();
                }
                if l.terrain_edited {
                    self.terrain_edited.insert(k);
                }
            } else {
                if let Some((g, _)) = &mut o.csg {
                    *g = 0;
                }
                self.links.push(None);
            }
            sc.push_object(o);
            sc.origin_lines.extend(l.origin.map(|p| (i, p)));
            self.groups.push(0);
            self.merged.push(false);
            if let Some(v) = &l.keys {
                self.keys.insert(i, v.clone());
            }
            if let Some(v) = l.la.as_ref().filter(|_| same) {
                let mut v = v.clone();
                // In a copied group it hangs on the copy.
                if let (Some(k), true) = (k, matches!(v.parent, reborn_core::links::Link::File(_))) {
                    v.parent = self.file_links.get(k).map_or(reborn_core::links::Link::None, |f| f.parent);
                }
                self.obj_la.insert(i, v);
            }
            if let Some(v) = l.flags {
                self.obj_flags.insert(i, v);
            }
            if let Some(v) = l.time_edit {
                self.time_edits.insert(i, v);
            }
            if l.as_box {
                self.as_box.push(i);
            }
            objs.push(i);
        }
        for (l, &i) in clip.items.iter().zip(&objs.clone()) {
            if let Some(&p) = l.hung.and_then(|h| objs.get(h)) {
                self.obj_la.entry(i).or_insert_with(|| tabs::LinkAnim::from_file(&Default::default())).parent = reborn_core::links::Link::Obj(p);
            }
        }
        // What hangs on them in the file was copied along with them, also when it is gone from the
        // document since (cut with them) or was never in this one.
        if let Some(imp) = &imp {
            // A copy just made of one is selected when what it hangs on is copied after it: both balls
            // on bouncingbal's copied path keep the mark (real/hz2).
            let own = clip.items.iter().filter_map(|l| l.block);
            let taken: HashSet<u32> = own.clone().chain(own.filter_map(&new_block)).collect();
            let rest: Vec<(u32, u32)> = pairs.iter().flatten().filter(|p| !used.contains(&p.1)).copied().collect();
            for (k, s) in imp.sources.iter().enumerate().filter(|(k, _)| !imp.scene.light_volumes.contains(k)) {
                let Some((b, new)) = s.as_ref().and_then(|s| rest.iter().find(|p| p.1 == s.block)) else { continue };
                let of = imp.sources.iter().position(|s| s.as_ref().is_some_and(|s| s.block == *b));
                let here = of.filter(|_| same).and_then(|o| self.links.iter().position(|l| *l == Some(o)));
                let kept = clip.below.iter().find(|l| l.block == Some(*b));
                let l = match here {
                    Some(j) if self.moved_link(j) => None,
                    Some(j) => self.lift(j),
                    None => kept.cloned(),
                };
                let Some(mut l) = l else {
                    self.deleted.push(*new);
                    continue;
                };
                l.la = l.la.filter(|_| same);
                let Some(sc) = self.scene_data.as_mut() else { continue };
                let i = sc.objects.len();
                sc.push_object(l.object);
                sc.origin_lines.extend(l.origin.map(|p| (i, p)));
                self.links.push(Some(k));
                self.groups.push(0);
                self.merged.push(false);
                self.keys.extend(l.keys.map(|v| (i, v)));
                self.obj_flags.extend(l.flags.map(|v| (i, v)));
                self.time_edits.extend(l.time_edit.map(|v| (i, v)));
                if let Some(m) = l.orig_material {
                    self.mat_edited.insert(k);
                    self.orig_materials[k] = m;
                }
                if l.terrain_edited {
                    self.terrain_edited.insert(k);
                }
                if let Some(mut la) = l.la {
                    let f = imp.links.get(k).map_or(reborn_core::links::Link::None, |f| f.parent);
                    if let reborn_core::links::Link::Obj(q) = f {
                        if let Some(p) = self.links.iter().position(|x| *x == Some(q)) {
                            la.parent = reborn_core::links::Link::Obj(p);
                        }
                    }
                    // A member of the copied group is in the copy (it went back into the first one:
                    // calypso's Sphere 6, all duplicated). REBORN_COPY_OLDGROUP: so, as before.
                    if matches!(f, reborn_core::links::Link::File(_)) && !reborn_core::envflag::flag("REBORN_COPY_OLDGROUP") {
                        la.parent = f;
                    }
                    self.obj_la.insert(i, la);
                }
                // It is not selected, even when what it was copied from was: only the copies made for
                // the selection themselves are (0x5d0448). Real duck, all copied and nudged right
                // twice: the Sphere 1 on Mesh 3 went one unit with it, not two, and the next
                // Replicate makes no copy of its own of it (real/rp4). REBORN_COPY_CHILDSEL: selected.
                // Its record keeps the mark (`wire_drawn`). REBORN_COPY_NOMARK: not, as before.
                if (taken.contains(b) || of.is_some_and(|o| self.marked.contains(&o))) && !reborn_core::envflag::flag("REBORN_COPY_NOMARK") {
                    self.marked.insert(k);
                }
                if taken.contains(b) && reborn_core::envflag::flag("REBORN_COPY_CHILDSEL") { &mut picked } else { &mut along }.push(i);
            }
        }
        let (mut lit, mut glows) = (Vec::new(), Vec::new());
        for (LiftedLight { light: l, block: b, glow, la }, name) in clip.lights.iter().zip(light_names) {
            let to = b.and_then(new_block);
            let n = self.scene_data.as_ref().map_or(0, |s| s.lights.len());
            if let Some(v) = self.copied_options(imp.as_ref(), to, la.clone().filter(|_| same)) {
                self.light_la.insert(n, v);
            }
            let Some(sc) = self.scene_data.as_mut() else { break };
            let mut l = l.clone();
            if let Some(n) = name {
                l.name = n;
            }
            if to.is_none() {
                (l.moved, l.relit) = (None, true);
            }
            let k = sc.lights.len();
            self.light_pos.resize(k, None);
            self.light_pos.push(Some(sc.objects.len()));
            self.light_file.resize(k, None);
            self.light_file.push(to);
            sc.lights.push(l);
            lit.push(k);
            let Some(o) = glow else {
                sc.light_made.push((k, usize::MAX));
                continue;
            };
            let own = imp.as_ref().and_then(|i| volume_of(i, to?).map(|v| (v, i.scene.objects[v].csg)));
            glows.push(sc.objects.len());
            self.push_glow(k, o.clone(), own);
        }
        // Lights that hang on them in the file, too.
        if let Some(imp) = &imp {
            let taken: HashSet<u32> = clip.lights.iter().filter_map(|l| l.block).collect();
            for &(b, new) in pairs.iter().flatten().filter(|p| !used.contains(&p.1)) {
                if !imp.light_blocks.contains(&new) {
                    continue;
                }
                if !clip.once && (taken.contains(&b) || self.marked_lights.contains(&b)) && !reborn_core::envflag::flag("REBORN_COPY_NOMARK") {
                    self.marked_lights.insert(new);
                }
                let here = self.light_file.iter().position(|f| *f == Some(b)).filter(|_| same).and_then(|j| self.lift_light(j));
                let kept = || clip.below_lights.iter().find(|l| l.block == Some(b));
                let Some(l) = here.or_else(|| kept().map(|l| LiftedLight { light: l.light.clone(), block: l.block, glow: l.glow.clone(), la: l.la.clone().filter(|_| same) })) else {
                    self.deleted.push(new);
                    continue;
                };
                let Some(n) = self.scene_data.as_ref().map(|s| s.lights.len()) else { break };
                if let Some(v) = self.copied_options(Some(imp), Some(new), l.la) {
                    self.light_la.insert(n, v);
                }
                let Some(sc) = self.scene_data.as_mut() else { break };
                self.light_pos.resize(n, None);
                self.light_pos.push(Some(sc.objects.len()));
                self.light_file.resize(n, None);
                self.light_file.push(Some(new));
                sc.lights.push(l.light);
                match l.glow {
                    Some(o) => {
                        glows.push(sc.objects.len());
                        self.push_glow(n, o, volume_of(imp, new).map(|v| (v, imp.scene.objects[v].csg)));
                    }
                    None => sc.light_made.push((n, usize::MAX)),
                }
            }
        }
        if let Some(imp) = &imp {
            let all: Vec<usize> = objs.iter().chain(&along).chain(&picked).chain(&glows).copied().collect();
            self.settle(imp, &all);
        }
        // The links of what came with something are to the things pasted now. All that was selected is
        // again, so a move adds up along the chains (real/hi2, hi3), unlike a duplicate's.
        for (l, &i) in clip.items.iter().zip(&objs) {
            use reborn_core::links::Link;
            if !l.block.is_some_and(|b| under.contains(&b)) {
                continue;
            }
            let Some(k) = self.links.get(i).copied().flatten() else { continue };
            let p = match self.file_links.get(k).map_or(Link::None, |f| f.parent) {
                Link::Obj(q) => self.links.iter().position(|x| *x == Some(q)).map_or(Link::None, Link::Obj),
                p => p,
            };
            if let Some(la) = self.obj_la.get_mut(&i) {
                la.parent = p;
            }
        }
        objs.extend(picked);
        // So do groups that came along (Group 6 on calypso's Sphere 8, real/hy1).
        if !clip.once && !reborn_core::envflag::flag("REBORN_COPY_NOMARK") {
            let tops: Vec<u32> = units[..ng].iter().zip(&pairs).filter_map(|(_, p)| p.first()).map(|p| p.1).collect();
            let old = |b: u32| clip.groups.iter().any(|g| g.0 == b) || self.group_blocks.iter().any(|(g, x)| *x == b && self.marked_groups.contains(g));
            let new: Vec<u32> = pairs.iter().flatten().filter(|p| !tops.contains(&p.1) && old(p.0)).map(|p| p.1).collect();
            let ptrs: Vec<u32> = self.group_blocks.iter().filter(|(_, b)| new.contains(b)).map(|(g, _)| *g).collect();
            self.marked_groups.extend(ptrs);
            // What is in such a group has no mark of its own, as a selected group's members have none:
            // calypso's dishes keep their 32 wire steps, everything duplicated (real/hk6 s4; the bit
            // is clear in real/hy1's file). REBORN_COPY_MARKMEMBERS: marked too, as before.
            if !reborn_core::envflag::flag("REBORN_COPY_MARKMEMBERS") {
                let on = |c: &Vec<u32>| c.iter().any(|g| self.marked_groups.contains(g));
                let inside: Vec<usize> = self.links.iter().zip(&self.file_chains).filter(|(_, c)| on(c)).filter_map(|(l, _)| *l).collect();
                self.marked.retain(|k| !inside.contains(k));
                self.marked_lights.retain(|b| !self.light_chains.get(b).is_some_and(on));
            }
        }
        // Paths with a record come before the merged ones.
        let mut paths = Vec::new();
        for ((p, merged), n) in clip.paths.iter().zip(path_names) {
            let mut p = p.clone();
            (p.name, p.selected) = (n, false);
            if let Some((file, ids)) = merged {
                self.merged_paths.push((self.path_lines.len(), file.clone(), *ids));
                paths.push(self.path_lines.len());
                self.path_lines.push(p);
                continue;
            }
            let Some(q) = new_block(p.id).and_then(|b| imp.as_ref()?.path_lines.iter().find(|q| q.id == b)) else { continue };
            (p.id, p.ptr) = (q.id, q.ptr);
            let k = self.path_base;
            self.path_lines.insert(k, p);
            self.path_base += 1;
            self.merged_paths.iter_mut().filter(|m| m.0 >= k).for_each(|m| m.0 += 1);
            paths.iter_mut().filter(|q| **q >= k).for_each(|q| *q += 1);
            paths.push(k);
        }
        (objs, lit, paths)
    }

    /// Copy the records `units` (block, new name) into the open file: the file as it is then, and
    /// for each which block became which, itself first.
    fn adopt(&mut self, from: Option<&Writer>, units: &[(u32, Option<String>)], range: Option<(u32, u32)>) -> Option<(Import, Vec<Vec<(u32, u32)>>)> {
        let mut w = self.writer()?;
        let mut pairs = Vec::new();
        for (b, n) in units {
            match br3write::copy_from(&mut w, from, *b, n.as_deref(), range) {
                Some(p) => {
                    // Copied by itself, a member that was a thing of its own is an ordinary one: the
                    // box of wetdune2's group takes the copy of its sphere in (real/vi2 s4). In a
                    // copied group it stays one (real/vi3).
                    if let Some(new) = p.first() {
                        br3write::clear_own_way(&mut w, new.1);
                    }
                    pairs.push(p);
                }
                None => {
                    eprintln!("bryce-reborn: record {b} could not be copied");
                    pairs.push(Vec::new());
                }
            }
        }
        if pairs.iter().all(|p| p.is_empty()) {
            return None;
        }
        // Boxes with lights and group records count in the status text, objects by themselves.
        let was = self.file_info;
        let imp = self.rebase_source(w.serialize())?;
        if let Some((n, p)) = &mut self.info_base {
            (*n, *p) = (*n + self.file_info.0 - was.0, *p + self.file_info.1 - was.1);
        }
        Some((imp, pairs))
    }

    /// Add the lit volume `o` of the new light `k`; `own`: its number among the file's objects.
    pub fn push_glow(&mut self, k: usize, mut o: Object, own: Option<(usize, Option<(u32, reborn_core::scene::Role)>)>) {
        // It is a member of the group its record is in, not of the original's (calypso's dish
        // duplicated: the four beams were one solid, 691 pixels off).
        o.csg = match own {
            Some((_, c)) => c,
            None => o.csg.map(|(_, r)| (0, r)),
        };
        let own = own.map(|v| v.0);
        let Some(sc) = self.scene_data.as_mut() else { return };
        let v = sc.objects.len();
        sc.push_object(o);
        sc.light_volumes.push(v);
        sc.light_slots.push((k, v));
        self.links.push(own);
        self.groups.push(0);
        self.merged.push(false);
    }

    /// The new objects' groups, their boxes and the draw order, from the file as it is now.
    pub fn settle(&mut self, imp: &Import, new: &[usize]) {
        self.pad();
        self.saved_lights(imp);
        if let Some(sc) = self.scene_data.as_mut() {
            for &i in new {
                let Some(k) = self.links.get(i).copied().flatten() else { continue };
                sc.render_poses.extend(imp.scene.render_poses.iter().filter(|r| r.0 == k).map(|r| (i, r.1, r.2)));
            }
        }
        let first = self.file_groups.iter().chain(self.box_groups.iter()).copied().max().unwrap_or(0) + 1;
        let mut tops: Vec<u32> = Vec::new();
        let mut number = |g: u32| {
            let k = tops.iter().position(|t| *t == g).unwrap_or_else(|| {
                tops.push(g);
                tops.len() - 1
            });
            first + k as u32
        };
        let mut groups: HashSet<u32> = HashSet::new();
        for &i in new {
            let Some(k) = self.links.get(i).copied().flatten() else { continue };
            self.file_chains[i] = imp.object_chains.get(k).cloned().unwrap_or_default();
            self.file_groups[i] = match (imp.object_groups.get(k), self.file_chains[i].first()) {
                (Some(&n), Some(&g)) if n != 0 => number(g),
                _ => 0,
            };
            groups.extend(self.file_chains[i].iter().filter(|g| imp.group_names.contains_key(g)));
        }
        // Groups with nothing but lights in them have boxes too.
        if !reborn_core::envflag::flag("REBORN_LIGHTGROUP_LOOSE") {
            let here = self.light_file.iter().flatten().filter_map(|b| imp.light_chains.get(b)).flatten();
            let missing: Vec<u32> = here.filter(|g| imp.group_names.contains_key(g) && !self.ungrouped.contains(g) && !self.box_chains.iter().any(|c| c.last() == Some(g))).copied().collect();
            groups.extend(missing);
        }
        // The boxes stand where the document's time has them, like the things in them: syncrovelo's
        // turning group duplicated at 13 s has its copy's box on its own (real/is9 s12).
        // REBORN_COPYBOX_RECORD: as the records have them, as before.
        let posed = self.source.as_ref().filter(|_| self.timed && !groups.is_empty() && !reborn_core::envflag::flag("REBORN_COPYBOX_RECORD"));
        let posed = posed.and_then(|(b, _)| self.import_here(b.clone()).ok()).filter(|h| h.box_chains == imp.box_chains && h.scene.wire_only.len() == imp.scene.wire_only.len());
        let stand = posed.as_ref().map_or(&imp.scene.wire_only, |h| &h.scene.wire_only);
        let Some(sc) = self.scene_data.as_mut() else { return };
        let was = sc.objects.len() + sc.wire_only.len();
        let ordered = sc.wire_order.len() == was;
        let from = imp.scene.wire_only.len().saturating_sub(imp.scene.group_boxes);
        let mut boxes: HashMap<usize, usize> = HashMap::new();
        for (j, c) in imp.box_chains.iter().enumerate().filter(|(_, c)| c.last().is_some_and(|g| groups.contains(g))) {
            let Some(b) = stand.get(from + j) else { continue };
            boxes.insert(imp.scene.objects.len() + from + j, sc.objects.len() + sc.wire_only.len());
            sc.wire_only.push(b.clone());
            sc.group_ticks.resize(sc.group_boxes, false);
            sc.group_ticks.push(imp.scene.group_ticks.get(j).copied().unwrap_or(false));
            sc.group_boxes += 1;
            self.box_groups.push(number(c[0]));
            self.box_chains.push(c.clone());
        }
        for s in &imp.scene.csg_sub {
            if !sc.csg_sub.contains(s) {
                sc.csg_sub.push(*s);
            }
        }
        let at: HashMap<usize, usize> = new.iter().filter_map(|&i| Some((self.links.get(i).copied().flatten()?, i))).collect();
        // A light the file has before one of the new things is drawn before it here as well.
        for (j, b) in imp.light_blocks.iter().enumerate() {
            let Some(k) = self.light_file.iter().position(|f| *f == Some(*b)) else { continue };
            let item = imp.scene.light_made.iter().find(|m| m.0 == j).and_then(|m| at.get(&m.1).or(boxes.get(&m.1)));
            if let (Some(&item), false) = (item, sc.light_slots.iter().any(|s| s.0 == k)) {
                sc.light_made.retain(|m| m.0 != k);
                sc.light_made.push((k, item));
            }
        }
        if ordered && !boxes.is_empty() {
            let order: Vec<usize> = imp.scene.wire_order.iter().filter_map(|i| at.get(i).or(boxes.get(i)).copied()).collect();
            sc.wire_order.retain(|i| !order.contains(i));
            sc.wire_order.extend(order);
        }
    }

    /// Another file's objects and lights as records of the open one, with everything they have
    /// there; the new objects. `range`: the blocks of one preset of a preset file.
    pub fn merge_records(&mut self, bytes: &[u8], imp: &Import, range: Option<(u32, u32)>) -> Option<(Vec<usize>, Vec<usize>, HashSet<u32>)> {
        let from = Writer::new(bytes.to_vec())?;
        let inst = from.instances();
        let real: HashSet<u32> = inst.iter().filter(|(c, _)| c.starts_with("C3d") && !c.contains("List") && *c != "C3dBaseCamera").flat_map(|(_, v)| v).map(|i| i.ptr).collect();
        let mut units: Vec<(u32, Option<String>)> = Vec::new();
        for b in imp.sources.iter().flatten().map(|s| s.block).chain(imp.light_blocks.iter().copied()) {
            let Some(mut p) = br3write::ptr_of(&from, b) else { continue };
            let mut top = b;
            for _ in 0..64 {
                match br3write::parent_of(&from, p).filter(|q| real.contains(q)) {
                    Some(q) => p = q,
                    None => break,
                }
                top = inst.iter().filter(|(c, _)| c.starts_with("C3d") && !c.contains("List")).flat_map(|(_, v)| v).filter(|i| i.ptr == p).max_by_key(|i| (range.is_none_or(|(lo, hi)| (lo..=hi).contains(&i.ib)), i.ib))?.ib;
            }
            if !units.iter().any(|u| u.0 == top) {
                units.push((top, None));
            }
        }
        let (now, pairs) = self.adopt(Some(&from), &units, range)?;
        let pairs: Vec<(u32, u32)> = pairs.into_iter().flatten().collect();
        let new: HashSet<u32> = pairs.iter().map(|p| p.1).collect();
        // As they stand at the document's time.
        let posed = self.source.as_ref().filter(|_| self.timed).and_then(|(b, _)| self.import_here(b.clone()).ok());
        let at = posed.as_ref().unwrap_or(&now);
        let sc = self.scene_data.as_mut()?;
        let mut objs = Vec::new();
        for (k, s) in now.sources.iter().enumerate() {
            if !s.as_ref().is_some_and(|s| new.contains(&s.block)) || now.scene.light_volumes.contains(&k) {
                continue;
            }
            objs.push(sc.objects.len());
            sc.origin_lines.extend(at.scene.origin_lines.iter().find(|l| l.0 == k).map(|l| (sc.objects.len(), l.1)));
            sc.push_object(at.scene.objects[k].clone());
            self.links.push(Some(k));
            self.groups.push(0);
            self.merged.push(false);
        }
        let (mut lit, mut glows) = (Vec::new(), Vec::new());
        for (j, b) in now.light_blocks.iter().enumerate().filter(|(_, b)| new.contains(b)) {
            let sc = self.scene_data.as_mut()?;
            let k = sc.lights.len();
            self.light_pos.resize(k, None);
            self.light_pos.push(Some(sc.objects.len()));
            self.light_file.resize(k, None);
            self.light_file.push(Some(*b));
            sc.lights.push(at.scene.lights[j].clone());
            lit.push(k);
            match volume_of(&now, *b).and_then(|v| Some((v, at.scene.objects.get(v)?.clone()))) {
                Some((v, o)) => {
                    glows.push(sc.objects.len());
                    self.push_glow(k, o, Some((v, now.scene.objects[v].csg)));
                }
                None => sc.light_made.push((k, usize::MAX)),
            }
        }
        let all: Vec<usize> = objs.iter().chain(&glows).copied().collect();
        self.settle(&now, &all);
        for &i in &objs {
            let l = self.links[i].and_then(|k| now.links.get(k)).map(tabs::LinkAnim::from_file);
            if let Some(mut l) = l.filter(|l| l.parent != reborn_core::links::Link::None || l.play != 0) {
                // Links among them by the scene's own numbers.
                if let reborn_core::links::Link::Obj(k) = l.parent {
                    l.parent = self.links.iter().position(|x| *x == Some(k)).map_or(reborn_core::links::Link::None, reborn_core::links::Link::Obj);
                }
                self.obj_la.insert(i, l);
            }
        }
        Some((objs, lit, pairs.iter().map(|p| p.0).collect()))
    }

    /// Give the objects `who` and lights `lit` that are new here a record in the file: the ones
    /// Save would write, copied in now. A document without a file gets one. False when one of them
    /// cannot be saved.
    pub fn give_records(&mut self, who: &[usize], lit: &[usize]) -> bool {
        let who: Vec<usize> = who.iter().copied().filter(|&i| self.links.get(i).copied().flatten().is_none()).collect();
        let lit: Vec<usize> = lit.iter().copied().filter(|&k| self.light_file.get(k).copied().flatten().is_none()).collect();
        if who.is_empty() && lit.is_empty() && self.source.is_some() {
            return true;
        }
        let tags = std::mem::take(&mut self.groups);
        self.groups = vec![0; tags.len()];
        let out = self.scene_bytes();
        self.groups = tags;
        let Some((_, out)) = out else { return false };
        let (objs, lights) = self.added_blocks.borrow().clone();
        if who.iter().any(|i| !objs.iter().any(|a| a.0 == *i)) || lit.iter().any(|k| !lights.iter().any(|a| a.0 == *k)) {
            return false;
        }
        let new = self.source.is_none();
        let (imp, to): (Import, HashMap<u32, u32>) = if new {
            self.source = Some(Default::default());
            let Some(imp) = self.rebase_source(out) else { return false };
            self.cam_mode_file = self.cam_modes;
            self.info_base = self.info_base.map(|(n, p)| (n + self.file_info.0, p + self.file_info.1));
            (imp, objs.iter().chain(&lights).map(|a| (a.1, a.1)).collect())
        } else {
            let from = Writer::new(out);
            let units: Vec<(u32, Option<String>)> = objs.iter().filter(|a| who.contains(&a.0)).chain(lights.iter().filter(|a| lit.contains(&a.0))).map(|a| (a.1, None)).collect();
            let Some((imp, pairs)) = self.adopt(from.as_ref(), &units, None) else { return false };
            // What hangs on them was copied along; here it is something of its own.
            self.deleted.extend(pairs.iter().flat_map(|p| p.iter().skip(1)).filter(|p| imp.sources.iter().flatten().any(|s| s.block == p.1) || imp.light_blocks.contains(&p.1)).map(|p| p.1));
            (imp, units.iter().zip(&pairs).filter_map(|(u, p)| Some((u.0, p.first()?.1))).collect())
        };
        let mut had: Vec<usize> = Vec::new();
        for &(i, b) in objs.iter().filter(|a| new || who.contains(&a.0)) {
            let Some(k) = to.get(&b).and_then(|b| imp.sources.iter().position(|s| s.as_ref().is_some_and(|s| s.block == *b))) else { return false };
            self.links[i] = Some(k);
            had.push(i);
            // A cube, pyramid or torus made here has other units than its record, the placement
            // making up for it. From now on it has its record's, or Save would write this
            // placement for that shape: a cube half as large, a torus four times.
            if let (Some(o), Some(src)) = (self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)), imp.scene.objects.get(k)) {
                use reborn_core::scene::Shape;
                let kind = |s: &Shape| match s {
                    Shape::Cube { .. } => 1,
                    Shape::Torus { .. } => 2,
                    Shape::Mesh(m) if m.primitive == Some("C3dPyramid") => 3,
                    _ => 0,
                };
                let ((a, b), (c, d)) = (Self::world_box(o), Self::world_box(src));
                let near = 1e-3 * (b - a).length().max(1e-6);
                if kind(&o.shape) != 0 && kind(&o.shape) == kind(&src.shape) && a.distance(c) < near && b.distance(d) < near {
                    (o.shape, o.xform) = (src.shape.clone(), src.xform);
                }
            }
        }
        let glows: Vec<Option<usize>> = (0..self.light_file.len().max(lights.len())).map(|k| self.light_volume(k)).collect();
        for &(k, b) in lights.iter().filter(|a| new || lit.contains(&a.0)) {
            let Some(&b) = to.get(&b) else { return false };
            let n = self.light_file.len().max(k + 1);
            self.light_file.resize(n, None);
            self.light_file[k] = Some(b);
            if let (Some(v), Some(Some(i))) = (volume_of(&imp, b), glows.get(k)) {
                self.links[*i] = Some(v);
            }
        }
        // Their keys are in their records now.
        had.iter().for_each(|i| drop(self.keys.remove(i)));
        true
    }

    /// Put where the objects `who` stand, and their keys, into their records.
    pub fn commit_objects(&mut self, who: &[usize]) {
        self.read_file_pose();
        let (Some(sc), Some(pose)) = (&self.scene_data, &self.file_pose) else { return };
        let Some(mut w) = self.writer() else { return };
        let mut done: Vec<(usize, u32)> = Vec::new();
        for &i in who {
            let Some(k) = self.links.get(i).copied().flatten() else { continue };
            let (Some(x), Some(f)) = (sc.objects.get(i).and_then(|o| o.xform), pose.1.get(k).copied().flatten()) else { continue };
            let Some(b) = self.source.as_ref().and_then(|s| s.1.get(k)?.as_ref()).map(|s| s.block) else { continue };
            // Woken, it stands where its tracks have it, which is no change made here (`set_time`):
            // torusballet's Torus 2 got a second key at 10.04 s with Group, the original's has three
            // (real/gq1). REBORN_KEYS_FROMRECORD: against the record, as before.
            let f = if self.awake && !reborn_core::envflag::flag("REBORN_KEYS_FROMRECORD") { sc.track_pose(i, &f).unwrap_or(f) } else { f };
            let m = x.to_local.inverse() * f.to_local;
            let m = if m.abs_diff_eq(Mat3::IDENTITY, 1e-5) { Mat3::IDENTITY } else { m };
            let v = x.origin - m * f.origin;
            let still = m == Mat3::IDENTITY && v.length() <= 1e-4;
            let keyed = self.keys.get(&i).filter(|k| !still || k.to_save());
            if (still && keyed.is_none()) || !m.is_finite() || !v.is_finite() {
                continue;
            }
            let ok = match keyed {
                Some(ks) => ks.write(&mut w, b, None),
                None => move_light(&mut w, b, self.time, m, v, self.fresh.contains(&b)),
            };
            if ok {
                done.push((i, b));
            }
        }
        if !done.is_empty() && self.rebase_source(w.serialize()).is_some() {
            for (i, b) in done {
                self.keys.remove(&i);
                self.fresh.remove(&b);
            }
        }
    }

    /// Object Attributes' Origin put `o` further and its Position `p` further for object `i`
    /// (`ObjKeys::shift_origin`): into the file at once, record and tracks. False when it could not
    /// be done.
    pub fn shift_origin(&mut self, i: usize, o: Vec3, p: Vec3) -> bool {
        if off() {
            return false;
        }
        self.commit_keys(false);
        if self.links.get(i).copied().flatten().is_none() {
            self.commit_objects(&[i]);
        }
        let t = self.time;
        let group = self.group_of(i);
        let Some(info) = self.links.get(i).copied().flatten().and_then(|k| self.source.as_ref()?.1.get(k)?.clone()) else { return false };
        let Some(mut w) = self.writer() else { return false };
        let Some(mut ks) = self.keys.get(&i).cloned().or_else(|| reborn_core::objkeys::ObjKeys::from_file(&w, &info)) else { return false };
        if !ks.shift_origin(t, o, p, group) || !ks.write(&mut w, info.block, None) {
            return false;
        }
        let (t1, t2) = ks.offsets(t);
        if !br3write::put_offsets(&mut w, info.block, t1, t2) || self.rebase_source(w.serialize()).is_none() {
            return false;
        }
        self.keys.remove(&i);
        if let Some(x) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)).and_then(|o| o.xform.as_mut()) {
            x.origin += p;
            x.hi = None;
        }
        true
    }

    /// All the position keys of the objects put further by so much, for those with several: what
    /// Multi-Replicate's offset does to a copy (0x5d0f38: real/rd1's Mesh 3 has the skull's keys at
    /// 7.85 and 20.05 s moved by the whole offset). The objects themselves are not moved. A lone key
    /// goes too: real og1's Radial Light 1 with its one key at 1.53 s, replicated at 1.4 s (real/th5).
    /// REBORN_SLIDE_SEVERAL: only with several, as before.
    pub fn slide_keys(&mut self, by: &[(usize, Vec3)]) {
        let lone = usize::from(reborn_core::envflag::flag("REBORN_SLIDE_SEVERAL"));
        if off() {
            return;
        }
        let Some(mut w) = self.writer() else { return };
        let mut done = Vec::new();
        for &(i, d) in by {
            let group = self.group_of(i);
            if let Some(ks) = self.keys.get_mut(&i) {
                if ks.track_times()[0].len() > lone {
                    ks.slide(d, group);
                }
                continue;
            }
            let Some(info) = self.links.get(i).copied().flatten().and_then(|k| self.source.as_ref()?.1.get(k)?.clone()) else { continue };
            let Some(mut ks) = reborn_core::objkeys::ObjKeys::from_file(&w, &info) else { continue };
            if ks.track_times()[0].len() > lone {
                ks.slide(d, group);
                if ks.write(&mut w, info.block, None) {
                    done.push(i);
                }
            }
        }
        if !done.is_empty() {
            self.rebase_source(w.serialize());
        }
    }

    /// `slide_keys` for lights, at once with their places: real og1's two moving radial lights,
    /// replicated 5 to the side, take their whole trails along (real/th5 s7). Called when the light
    /// has been moved, the step included. REBORN_MREP_LIGHTTRAIL: a key now, as before.
    pub fn slide_light_keys(&mut self, by: &[(usize, Vec3)]) {
        if off() || reborn_core::envflag::flag("REBORN_MREP_LIGHTTRAIL") {
            return;
        }
        let Some(mut w) = self.writer() else { return };
        let done: Vec<(usize, Vec3)> = by
            .iter()
            .copied()
            .filter(|&(k, d)| self.light_file.get(k).copied().flatten().is_some_and(|b| reborn_core::objkeys::slide_record(&mut w, b, d.as_dvec3())))
            .collect();
        if done.is_empty() {
            return;
        }
        self.rebase_source(w.serialize());
        for (k, d) in done {
            if let Some(l) = self.scene_data.as_mut().and_then(|s| s.lights.get_mut(k)) {
                // Kept though it comes to nothing: a key is made now in every track (the same save).
                l.moved = l.moved.map(|(m, v)| (m, v - m * d));
            }
        }
        self.light_paths.borrow_mut().clear();
    }

    /// The keys of the objects as they stand now, their shear among them (`ObjKeys::set_sheared`).
    pub fn key_sheared(&mut self, who: &[usize]) {
        if off() || !self.auto_key {
            return;
        }
        let Some(w) = self.writer() else { return };
        for &i in who {
            let Some(x) = self.scene_data.as_ref().and_then(|s| s.objects.get(i)?.xform) else { continue };
            let group = self.group_of(i);
            let info = self.links.get(i).copied().flatten().and_then(|k| self.source.as_ref()?.1.get(k)?.clone());
            let Some(mut ks) = self.keys.get(&i).cloned().or_else(|| reborn_core::objkeys::ObjKeys::from_file(&w, info.as_ref()?)) else { continue };
            let times = info.as_ref().map_or(Vec::new(), |s| reborn_core::objkeys::shear_times(&w, s.block));
            let times = if times.is_empty() { ks.track_times()[1].clone() } else { times };
            ks.set_sheared(self.time, x.to_local.inverse(), x.origin, group, &times);
            if info.as_ref().is_some_and(|s| self.fresh.remove(&s.block)) {
                ks.key_all(self.time);
            }
            self.keys.insert(i, ks);
        }
    }

    /// Objects > Create Path: a path of its own through each selected object's position keys, which
    /// is then selected instead of it (real/mk8: "Path 1", the skull no longer selected, no status
    /// text). False when no path was made.
    pub fn new_paths(&mut self) -> bool {
        let none = self.sel_all().is_empty();
        if off() || self.source.is_none() && !(none && self.give_records(&[], &[])) {
            return false;
        }
        // Of several objects only the first makes one: real duck, Select All, Create Path: one path,
        // Mesh 1's, and it alone is selected (real/re3). REBORN_PATH_EACH: each makes one, as before.
        let mut who = self.sel_all();
        if !reborn_core::envflag::flag("REBORN_PATH_EACH") {
            who.truncate(1);
        }
        let Some(mut w) = self.writer() else { return false };
        let library = br3write::library(&self.bryce);
        let mut made = Vec::new();
        if none {
            let name = self.new_name("Path");
            made.extend(br3write::new_default_path(&mut w, Some(&library), &name));
        }
        for i in who {
            let file = || {
                let (b, s) = self.source.as_ref()?;
                reborn_core::objkeys::ObjKeys::from_file(&Writer::new(b.clone())?, s.get(self.links.get(i).copied().flatten()?)?.as_ref()?)
            };
            let Some(keys) = self.keys.get(&i).cloned().or_else(file) else { continue };
            let g = self.group_of(i).map_or((reborn_core::glam::DMat3::IDENTITY, reborn_core::glam::DVec3::ZERO), |g| (g.0.as_dmat3(), g.1.as_dvec3()));
            let nodes: Vec<_> = keys.stops().into_iter().map(|p| g.0 * p + g.1).collect();
            let name = self.new_name("Path");
            match br3write::new_path(&mut w, Some(&library), &name, &nodes) {
                Some(b) => made.push(b),
                None => eprintln!("bryce-reborn: no path for object {i}: {} position keys", nodes.len()),
            }
        }
        if made.is_empty() {
            return false;
        }
        let was = self.file_info;
        let Some(imp) = self.rebase_source(w.serialize()) else { return false };
        if let Some((n, p)) = &mut self.info_base {
            (*n, *p) = (*n + self.file_info.0 - was.0, *p + self.file_info.1 - was.1);
        }
        self.set_selection(Vec::new());
        let at = self.path_base;
        let new: Vec<_> = made.iter().filter_map(|b| imp.path_lines.iter().find(|p| p.id == *b).cloned()).collect();
        self.path_base += new.len();
        self.merged_paths.iter_mut().filter(|m| m.0 >= at).for_each(|m| m.0 += new.len());
        let n = new.len();
        self.path_lines.splice(at..at, new);
        self.add_paths((at..at + n).collect());
        true
    }

    /// Groups ungrouped here leave the file's lists now, their members where they stood.
    pub fn commit_ungrouped(&mut self) {
        if self.ungrouped.is_empty() {
            return;
        }
        let Some(mut w) = self.writer() else { return };
        let gone = std::mem::take(&mut self.ungrouped);
        for &g in &gone {
            br3write::ungroup_in_place(&mut w, g);
        }
        for la in self.obj_la.values_mut().chain(self.light_la.values_mut()) {
            if matches!(la.parent, reborn_core::links::Link::File(g) if gone.contains(&g)) {
                la.parent = reborn_core::links::Link::None;
            }
        }
        // The group is not counted any more: duck grouped, ungrouped and all of it deleted leaves
        // "1 objects", the camera (real/un4 s13). REBORN_UNGROUP_COUNT: it still is, as before.
        let was = self.file_info;
        if self.rebase_source(w.serialize()).is_some() && !reborn_core::envflag::flag("REBORN_UNGROUP_COUNT") {
            if let Some((n, p)) = &mut self.info_base {
                (*n, *p) = (*n + self.file_info.0 - was.0, *p + self.file_info.1 - was.1);
            }
        }
    }

    /// Group the objects `sel`, with the lights and paths selected, as a record of the file: the
    /// file's groups among them go in whole. The objects stay where they are. False when that
    /// cannot be done; what was written of them until then does no harm.
    pub fn group_in_file(&mut self, sel: &[usize]) -> bool {
        use reborn_core::links::Link;
        if off() || reborn_core::envflag::flag("REBORN_GROUP_TAGS") {
            return false;
        }
        let paths = self.paths_selected();
        if paths.iter().any(|&k| k >= self.path_base) {
            return false;
        }
        let lit = self.lights_edited();
        let sel: Vec<usize> = sel.iter().copied().filter(|&i| !self.is_glow(i)).collect();
        self.commit_keys(false);
        self.commit_ungrouped();
        if !self.give_records(&sel, &lit) {
            return false;
        }
        self.commit_roles();
        let tops = self.selected_file_groups();
        let own: Vec<usize> = sel.iter().copied().filter(|&i| !self.file_chains.get(i).and_then(|c| c.first()).is_some_and(|g| tops.contains(g))).collect();
        self.commit_objects(&own);
        let block = |s: &Self, i: usize| s.source.as_ref()?.1.get(s.links.get(i).copied().flatten()?)?.as_ref().map(|s| s.block);
        // The records as they are at this time: a member that hung on another comes out of its frame
        // there (real/gq1: Torus 2's keys go by Torus 1's turn at 10.04 s, not its record's).
        let Some(mut w) = self.source.as_ref().and_then(|(b, _)| Writer::new(self.records_now(b))) else { return false };
        let mut blocks: Vec<u32> = tops.iter().filter_map(|&g| br3write::block_of(&w, g)).collect();
        for &i in &own {
            let Some(b) = block(self, i) else { return false };
            blocks.push(b);
        }
        for b in lit.iter().filter_map(|&k| self.light_file.get(k).copied().flatten()).chain(paths.iter().map(|&k| self.path_lines[k].id)) {
            if !br3write::ptr_of(&w, b).is_some_and(|p| tops.iter().any(|&g| br3write::is_inside(&w, p, g))) {
                blocks.push(b);
            }
        }
        let order = br3write::blocks_in_order(&w);
        blocks.sort_by_key(|b| order.iter().position(|o| o == b));
        blocks.dedup();
        // What was selected first is the group's first: bouncingbal's ball and torusballet's Torus 2,
        // selected as the scenes open, stand before the plane (real/gq5, gq1).
        // REBORN_GROUP_DOCORDER: all in the document's order, as before.
        let lead = self.first_selected().filter(|_| !reborn_core::envflag::flag("REBORN_GROUP_DOCORDER")).and_then(|l| match l {
            Link::Obj(i) => block(self, i),
            Link::Light(k) => self.light_file.get(k).copied().flatten(),
            _ => None,
        });
        if let Some(k) = lead.and_then(|b| blocks.iter().position(|x| *x == b)) {
            blocks[..=k].rotate_right(1);
        }
        if blocks.len() < 2 {
            return false;
        }
        // The middle of all their boxes.
        let Some(sc) = &self.scene_data else { return false };
        let corners = |c: [Vec3; 8]| c.into_iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |a, p| (a.0.min(p), a.1.max(p)));
        // What hangs on them counts too (0x6055f0 goes down each one's list; real/rd4 s2, statue's
        // camera, which rides the path). A light and a camera by the corners of their own box
        // (0x611730 over vtable +0x184: 0x636f38, 0x637218 and 0x636e88, one unit each way; 0x637160
        // and 0x636f70, half a unit). REBORN_GROUP_CENTREOLD: them alone, a light by its points.
        let old = reborn_core::envflag::flag("REBORN_GROUP_CENTREOLD");
        let ptrs: Vec<Link> = sel.iter().map(|&i| Link::Obj(i)).chain(lit.iter().map(|&k| Link::Light(k))).chain(paths.iter().map(|&k| Link::File(self.path_lines[k].ptr))).chain(tops.iter().map(|&g| Link::File(g))).collect();
        let below = |l: Link| !old && ptrs.iter().any(|p| self.hangs_on(l, *p));
        let hung: Vec<usize> = (0..sc.objects.len()).filter(|&i| !sel.contains(&i) && !self.is_glow(i) && below(Link::Obj(i))).collect();
        let shone: Vec<usize> = (0..sc.lights.len()).filter(|&k| !lit.contains(&k) && below(Link::Light(k))).collect();
        let cube = |m: Mat3, t: Vec3| corners(std::array::from_fn(|c| m * Vec3::new(if c & 1 == 0 { -1.0 } else { 1.0 }, if c & 2 == 0 { -1.0 } else { 1.0 }, if c & 4 == 0 { -1.0 } else { 1.0 }) + t));
        let light = |l: &reborn_core::scene::Light| {
            let (m, c) = reborn_core::wire::light_record(l);
            let half = matches!(l.kind, reborn_core::scene::LightKind::SquareSpot | reborn_core::scene::LightKind::Parallel);
            if old { corners(reborn_core::wire::light_box(l)) } else { cube(if half { m * 0.5 } else { m }, c) }
        };
        let camera = below(Link::Camera).then(|| {
            let p = reborn_core::wire::Projector::new(&sc.camera, 640, 480);
            cube(Mat3::from_cols(p.right, p.up, p.fwd), p.pos)
        });
        // A plane by the corners it is drawn with, as in the group's box (`nested_box`): torusballet's
        // group stands at (0, 4.7056, 0) (real/gq1), its ground reaching past the tori on every side.
        // REBORN_GROUP_CENTRE_PLANE1: half a unit each way, as before.
        let wide = |o: &reborn_core::scene::Object| match (&o.shape, &o.xform) {
            (reborn_core::scene::Shape::Plane { y }, Some(x)) if !reborn_core::envflag::flag("REBORN_GROUP_CENTRE_PLANE1") => {
                let m = x.to_local.inverse();
                corners(std::array::from_fn(|c| m * Vec3::new(if c & 1 == 0 { -5.0 } else { 5.0 }, *y, if c & 2 == 0 { -5.0 } else { 5.0 }) + x.origin))
            }
            _ => Self::world_box_of(o, true),
        };
        let boxes = sel.iter().chain(&hung).filter_map(|&i| sc.objects.get(i)).map(wide).chain(camera);
        let more = lit.iter().chain(&shone).filter_map(|&k| sc.lights.get(k)).map(light);
        let lines = paths.iter().filter_map(|&k| reborn_core::wire::path_box(&self.path_lines[k])).map(corners);
        let centre = boxes.chain(more).chain(lines).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).map(|(a, b)| ((a + b) * 0.5).as_dvec3().to_array());
        let library = br3write::library(&self.bryce);
        let name = self.new_name("Group");
        // What rode a path stays where it stands here, in its record alone (real/gq5: no key made).
        let rode: Vec<(u32, Mat3, Vec3)> = own
            .iter()
            .filter_map(|&i| {
                let p = br3write::ptr_of(&w, block(self, i)?)?;
                let q = br3write::parent_of(&w, p)?;
                let on = w.instances().get("C3dPath")?.iter().any(|g| g.ptr == q);
                let x = self.own_frame(i, &self.places())?;
                (on && !reborn_core::envflag::flag("REBORN_PATHT_STAYS")).then_some((p, x.0, x.1))
            })
            .collect();
        let Some(gib) = br3write::make_group(&mut w, Some(&library), &name, &blocks, centre) else { return false };
        for (p, m, t) in rode {
            br3write::stand_own(&mut w, p, (m.as_dmat3(), t.as_dvec3()));
        }
        let Some(g) = br3write::ptr_of(&w, gib) else { return false };
        let was = self.file_info;
        let frames: Vec<(usize, Option<(Mat3, Vec3)>)> = own.iter().filter(|i| self.keys.contains_key(i)).map(|&i| (i, self.group_of(i))).collect();
        let Some(imp) = self.rebase_source(w.serialize()) else { return false };
        self.pad();
        if let Some((n, p)) = &mut self.info_base {
            (*n, *p) = (*n + self.file_info.0 - was.0, *p + self.file_info.1 - was.1);
        }
        // Whose group is what now.
        let number = self.file_groups.iter().chain(self.box_groups.iter()).copied().max().unwrap_or(0) + 1;
        let mut in_it: Vec<usize> = Vec::new();
        for i in 0..self.links.len() {
            let Some(k) = self.links[i] else { continue };
            let Some(c) = imp.object_chains.get(k).filter(|c| c.first() == Some(&g)) else { continue };
            self.file_chains[i] = c.clone();
            self.file_groups[i] = number;
            self.groups[i] = 0;
            in_it.push(i);
            if let Some(o) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)) {
                o.csg = match (o.csg, imp.scene.objects[k].csg) {
                    (Some((_, r)), Some((g, _))) => Some((g, r)),
                    (Some((a, r)), None) => Some((c.last().copied().unwrap_or(a), r)),
                    (None, n) => n,
                };
            }
            let l = imp.links.get(k).cloned().unwrap_or_default();
            if l.parent != Link::None && matches!(l.parent, Link::File(_)) {
                self.obj_la.entry(i).or_insert_with(|| tabs::LinkAnim::from_file(&l)).parent = l.parent;
            }
        }
        for (j, b) in imp.light_blocks.iter().enumerate() {
            let (Some(k), Some(l)) = (self.light_file.iter().position(|f| *f == Some(*b)), imp.light_links.get(j)) else { continue };
            if l.parent == Link::File(g) {
                self.light_la.entry(k).or_insert_with(|| tabs::LinkAnim::from_file(l)).parent = l.parent;
            }
        }
        for (i, f) in frames {
            self.keys_relink(i, f);
        }
        // The boxes: those of the groups that went in, and its own, round its things where they
        // stand at this time (animatetutorcompleted's at 0.9 s had the ball where it was opened).
        let from = imp.scene.wire_only.len().saturating_sub(imp.scene.group_boxes);
        let here = self.source.as_ref().filter(|_| self.timed).and_then(|s| self.import_here(s.0.clone()).ok());
        let here = here.filter(|h| h.box_chains == imp.box_chains && h.scene.wire_only.len() == imp.scene.wire_only.len());
        let boxes = here.as_ref().map_or(&imp.scene.wire_only, |h| &h.scene.wire_only);
        for k in 0..self.box_chains.len().min(self.box_groups.len()) {
            if let Some(c) = imp.box_chains.iter().find(|c| c.last() == self.box_chains[k].last() && c.first() == Some(&g)) {
                self.box_chains[k] = c.clone();
                self.box_groups[k] = number;
            }
        }
        let Some(sc) = self.scene_data.as_mut() else { return true };
        let ordered = sc.wire_order.len() == sc.objects.len() + sc.wire_only.len();
        if let Some((j, b)) = imp.box_chains.iter().position(|c| c.last() == Some(&g)).and_then(|j| Some((j, boxes.get(from + j)?.clone()))) {
            sc.group_ticks.resize(sc.group_boxes, false);
            sc.group_ticks.push(imp.scene.group_ticks.get(j).copied().unwrap_or(false));
            sc.wire_only.push(b);
            sc.group_boxes += 1;
            self.box_groups.push(number);
            self.box_chains.push(vec![g]);
        }
        for s in &imp.scene.csg_sub {
            if !sc.csg_sub.contains(s) {
                sc.csg_sub.push(*s);
            }
        }
        // Drawn in the file's order, what has no record after it.
        let first = sc.objects.len() + sc.wire_only.len() - sc.group_boxes;
        let mut at: HashMap<usize, usize> = self.links.iter().enumerate().filter_map(|(i, l)| Some(((*l)?, i))).collect();
        for (j, c) in imp.box_chains.iter().enumerate() {
            if let Some(k) = self.box_chains.iter().position(|b| b.last() == c.last()) {
                at.insert(imp.scene.objects.len() + from + j, first + k);
            }
        }
        if ordered {
            let mut order: Vec<usize> = imp.scene.wire_order.iter().filter_map(|i| at.get(i).copied()).collect();
            order.extend((0..sc.objects.len() + sc.wire_only.len()).filter(|i| !order.contains(i)).collect::<Vec<_>>());
            sc.wire_order = order;
        }
        for (j, b) in imp.light_blocks.iter().enumerate() {
            let Some(k) = self.light_file.iter().position(|f| *f == Some(*b)) else { continue };
            let item = imp.scene.light_made.iter().find(|m| m.0 == j).and_then(|m| at.get(&m.1));
            if let (Some(&item), false) = (item, sc.light_slots.iter().any(|s| s.0 == k)) {
                sc.light_made.retain(|m| m.0 != k);
                sc.light_made.push((k, item));
            }
        }
        self.saved_lights(&imp);
        true
    }
}
