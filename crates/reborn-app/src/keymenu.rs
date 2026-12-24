//! The time palette's + and - buttons.
//!
//! Let go within ten ticks of the press (0x453f7e, 0x454b40) they make or take away the keys at
//! this time: of what is selected its own seven properties (0x44fd40, 0x452280), with nothing
//! selected those of the sky, the sun and, in the camera's view, the camera (real/uk3, uk4). Held,
//! they open a menu of everything that can have a key, each with its properties (0x454040,
//! 0x454cf0: real/uk1, uk2, uk6). Shift with - takes whole tracks. Neither is a step to undo.
//! REBORN_KEYS_OBJONLY: only the selected objects' place, turn and size, and no menu, as before.
use crate::App;
use reborn_core::br3write::{self, Writer};
use reborn_core::propkeys::{self, Prop};
use reborn_core::scene::Shape;

pub fn off() -> bool {
    reborn_core::envflag::flag("REBORN_KEYS_OBJONLY")
}

/// Something with tracks: its record's pointer and, of a scene object, its number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thing {
    ptr: u32,
    obj: Option<usize>,
    camera: bool,
}

/// Names in the order the menu has them: by the number in them, then as they are (0x4fd6c0).
fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    let num = |s: &str| {
        let i = s.find(|c: char| c.is_ascii_digit())?;
        let j = s[i..].find(|c: char| !c.is_ascii_digit()).map_or(s.len(), |n| i + n);
        Some((s[..i].to_string(), s[i..j].parse::<u64>().ok()?))
    };
    match (num(a), num(b)) {
        (Some(x), Some(y)) if x.0 == y.0 => x.1.cmp(&y.1).then_with(|| a.cmp(b)),
        _ => a.cmp(b),
    }
}

impl App {
    /// Everything changed here into the file's records, as the keys are made there.
    fn settle_keys(&mut self) {
        let (sel, lit) = (self.sel_all(), self.lights_selected());
        self.give_records(&sel, &lit);
        self.commit_keys(false);
        self.commit_objects(&sel);
        self.commit_cameras();
        if !self.cam_edits.is_empty() {
            let out = self.source.as_ref().map(|s| self.with_cameras(s.0.clone(), self.file_view_ptrs));
            if out.is_some_and(|b| self.rebase_source(b).is_some()) {
                self.cam_edits.clear();
            }
        }
    }

    /// The sky as the palette has it, changed with Auto-Key off, into the file with a key now.
    fn settle_sky(&mut self) {
        use reborn_core::skyrec::{self, Pal};
        if self.auto_key {
            return;
        }
        let t = self.time;
        let out = self.sky_state.pal.as_ref().zip(self.source.as_ref()).and_then(|(p, s)| {
            let file = Pal::read(&reborn_core::br3::pose_records(s.0.clone(), t, |o| o.class == "C3dBaseSky" || o.class == "C3dSunLight"))?;
            let e = p.since(&file);
            if e.is_empty() { None } else { skyrec::write(s.0.clone(), &e, Some(t)) }
        });
        if let Some(b) = out {
            self.rebase_source(b);
        }
    }

    fn sky_things(&self, w: &Writer) -> [Option<Thing>; 3] {
        let one = |c: &str| w.instances().get(c).and_then(|v| v.first()).map(|i| Thing { ptr: i.ptr, obj: None, camera: false });
        [self.file_view_ptrs[0].map(|ptr| Thing { ptr, obj: None, camera: true }), one("C3dBaseSky"), one("C3dSunLight")]
    }

    /// The selected things with their names; a group picked whole stands for its members.
    fn key_things(&self, w: &Writer) -> Vec<(String, Thing)> {
        let mut v: Vec<(String, Thing)> = Vec::new();
        let tops = self.selected_file_groups();
        for g in &tops {
            v.push((self.group_names.get(g).cloned().unwrap_or_default(), Thing { ptr: *g, obj: None, camera: false }));
        }
        let Some(sc) = &self.scene_data else { return v };
        for i in self.sel_all() {
            if self.file_chains.get(i).and_then(|c| c.first()).is_some_and(|g| tops.contains(g)) {
                continue;
            }
            let b = self.links.get(i).copied().flatten().and_then(|k| self.source.as_ref()?.1.get(k)?.as_ref().map(|s| s.block));
            if let (Some(p), Some(o)) = (b.and_then(|b| br3write::ptr_of(w, b)), sc.objects.get(i)) {
                v.push((o.name.clone(), Thing { ptr: p, obj: Some(i), camera: false }));
            }
        }
        for k in self.lights_selected() {
            let b = self.light_file.get(k).copied().flatten();
            if b.is_some_and(|b| self.light_in_group(b) && matches!(self.file_light_links.get(&b).map(|l| l.parent), Some(reborn_core::links::Link::File(g)) if tops.contains(&g))) {
                continue;
            }
            if let (Some(p), Some(l)) = (b.and_then(|b| br3write::ptr_of(w, b)), sc.lights.get(k)) {
                v.push((l.name.clone(), Thing { ptr: p, obj: None, camera: false }));
            }
        }
        for k in self.sel_path.into_iter().chain(self.more_paths.iter().copied()) {
            if let Some(p) = self.path_lines.get(k).filter(|p| !v.iter().any(|t| t.1.ptr == p.ptr)) {
                v.push((p.name.clone(), Thing { ptr: p.ptr, obj: None, camera: false }));
            }
        }
        if self.picked_camera().is_some() {
            if let Some(ptr) = self.file_view_ptrs[0] {
                v.push((String::new(), Thing { ptr, obj: None, camera: true }));
            }
        }
        v
    }

    /// Make or take away the keys at this time of the things' properties `which` allows.
    fn key_records(&mut self, add: bool, things: &[Thing], which: &dyn Fn(Thing, &Prop) -> bool, back: bool) {
        let t = self.time;
        self.read_file_pose();
        let pose = self.file_pose.clone();
        let Some(mut bytes) = self.source.as_ref().map(|s| s.0.clone()) else { return };
        // What is left without a track stays as it is now (real/uka: duck's skull at its last place).
        if !add {
            let Some(w) = Writer::new(bytes.clone()) else { return };
            let blocks: Vec<u32> = things.iter().filter_map(|h| br3write::block_of(&w, h.ptr)).collect();
            bytes = reborn_core::br3::pose_records(bytes, t, |o| blocks.contains(&o.id));
        }
        let Some(mut w) = Writer::new(bytes) else { return };
        let whole = !add && self.modifiers.shift_key();
        let mut any = false;
        for &th in things {
            if add {
                let shape = th.obj.and_then(|i| match &self.scene_data.as_ref()?.objects.get(i)?.shape {
                    Shape::Terrain(s) => Some(s.clone()),
                    _ => None,
                });
                any |= propkeys::add(&mut w, th.ptr, t, |p| which(th, p), shape.as_ref());
            } else if let Some(b) = br3write::block_of(&w, th.ptr) {
                any |= propkeys::remove(&mut w, b, t, |p| which(th, p), whole);
            }
        }
        if !any || self.rebase_source(w.serialize()).is_none() {
            return;
        }
        // A key past the end makes the animation longer (0x515a70).
        if add && t > self.anim[0] as f64 {
            self.anim[0] = t;
        }
        self.motion_cache.borrow_mut().clear();
        self.light_paths.borrow_mut().clear();
        self.motion_keys.borrow_mut().clear();
        // What lost a key goes to where its tracks have it now.
        if !add && back {
            self.file_pose = pose;
            self.set_time(t);
        }
    }

    /// + or - let go at once.
    pub fn key_button(&mut self, add: bool) {
        self.settle_keys();
        let Some(w) = self.source.as_ref().and_then(|s| Writer::new(s.0.clone())) else { return };
        let things = self.key_things(&w);
        if things.is_empty() {
            self.settle_sky();
            let shown = self.view == 0 && !self.director;
            let all: Vec<Thing> = self.sky_things(&w).into_iter().flatten().filter(|t| !t.camera || shown).collect();
            self.key_records(add, &all, &|_, _| true, self.auto_key);
        } else {
            let all: Vec<Thing> = things.into_iter().map(|t| t.1).collect();
            self.key_records(add, &all, &|t, p| p.number <= 6 || (!add && t.camera), self.auto_key);
        }
        self.refresh();
    }

    /// + or - held: the menu, at the press.
    pub fn key_menu(&mut self, add: bool, x: i32, y: i32) {
        self.settle_keys();
        let Some(w) = self.source.as_ref().and_then(|s| Writer::new(s.0.clone())) else { return };
        let t = self.time;
        let list = |th: &Thing| -> Vec<Prop> { br3write::block_of(&w, th.ptr).map_or(Vec::new(), |b| propkeys::listed(&w, b, (!add).then_some(t))) };
        let mut rows: Vec<(String, Option<(Thing, Vec<Prop>)>)> = Vec::new();
        for (n, th) in ["Camera", "Sky", "Sun"].into_iter().zip(self.sky_things(&w)) {
            let p = th.map(|t| (t, list(&t))).filter(|p| !p.1.is_empty());
            rows.push((if p.is_some() { format!("{n}>") } else { format!("!{n}") }, p));
        }
        let mut own: Vec<_> = self.key_things(&w).into_iter().filter(|t| !t.1.camera).map(|(n, t)| (n, t, list(&t))).filter(|t| !t.2.is_empty()).collect();
        own.sort_by(|a, b| by_name(&a.0, &b.0));
        if !own.is_empty() {
            rows.push(("-".into(), None));
        }
        rows.extend(own.into_iter().map(|(n, t, p)| (format!("{n}>"), Some((t, p)))));
        self.popup = Some((if add { "keys add" } else { "keys del" }.into(), rows.iter().map(|r| r.0.clone()).collect(), x, y));
        self.popup_ticks.clear();
        self.popup_sub = None;
        self.key_rows = rows.into_iter().map(|r| r.1).collect();
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// The submenu of that menu's row `item`.
    pub fn key_submenu(&self, item: &str) -> Vec<String> {
        let Some(k) = self.popup.as_ref().and_then(|p| p.1.iter().position(|i| i == item)) else { return Vec::new() };
        let Some(Some((_, p))) = self.key_rows.get(k) else { return Vec::new() };
        ["All Timelines", "-"].into_iter().chain(p.iter().map(|p| p.name)).map(String::from).collect()
    }

    /// `item` of the submenu of row `row` (0x4549e0, 0x4556a0).
    pub fn key_choose(&mut self, add: bool, row: usize, item: &str) {
        let Some(Some((th, props))) = self.key_rows.get(row).cloned() else { return };
        let one = props.iter().find(|p| p.name == item).map(|p| p.number);
        if one.is_none() && item != "All Timelines" {
            return;
        }
        if add && (row == 1 || row == 2) {
            self.settle_sky();
        }
        self.key_records(add, &[th], &|_, p| one.is_none_or(|n| p.number == n), true);
        self.refresh();
    }
}
