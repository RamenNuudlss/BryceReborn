//! Randomize on the Edit palette (Bryce 3D.exe 0x432f20, 0x433120, 0x610290, 0x610460).
//!
//! The icon only shows and picks the way: a click takes the next of the eight (2D or 3D, with
//! Rotate, with Size, with both), a drag goes back or on one every 4 pixels (0x432f20; real
//! duck, clicked once: real/bt1 s13). The ball at its corner does it, while it is dragged left or
//! right. At the press each selected thing draws a direction (each part -0.5..0.5), a size factor
//! (0.95..1.05, the same on all axes) and a turn (0x610290). Then every move of the pointer by dx
//! pixels (0x610460)
//! - moves it dx / 10 along its direction, in 2D not up or down;
//! - with Size, scales it by its factor, or by one over it for a move to the left;
//! - with Rotate, turns it to where the way from its own turn to the drawn one is 1 % a pixel of
//!   the whole drag, on past the drawn one.
//! With Ctrl and Shift held at the press the directions all point up, twice as far.
//! What is in a selected group moves with the group, which counts once.

use crate::{msvc_rand, App};
use reborn_core::glam::{Mat3, Quat, Vec3};
use reborn_core::scene::Xform;

struct Unit {
    objs: Vec<usize>,
    boxes: Vec<usize>,
    lights: Vec<usize>,
    /// Its place and turn at the press.
    at: Vec3,
    turn: Quat,
    dir: Vec3,
    factor: f32,
    to: Quat,
    /// Placed so far: moved by, scaled by, turned by.
    moved: Vec3,
    scaled: f32,
    turned: Quat,
}

pub struct Disperse {
    units: Vec<Unit>,
    dragged: i32,
}

/// The turn in a matrix whose columns may be stretched and sheared.
fn turn_of(m: Mat3) -> Quat {
    let x = m.x_axis.normalize_or(Vec3::X);
    let y = (m.y_axis - x * m.y_axis.dot(x)).normalize_or(x.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y)))
}

/// 0x514c90: from `a` to `b` by `t`, the short way, `t` not kept within 0 and 1.
fn slerp(a: Quat, b: Quat, t: f32) -> Quat {
    let mut d = a.dot(b) as f64;
    let neg = d < 0.0;
    if neg {
        d = -d;
    }
    let (mut u, mut v) = (1.0 - t as f64, t as f64);
    if 1.0 - d >= 1e-10 {
        let w = d.acos();
        u = (w - t as f64 * w).sin() / w.sin();
        v = (t as f64 * w).sin() / w.sin();
    }
    if neg {
        v = -v;
    }
    let (a, b) = (reborn_core::glam::Vec4::from(a), reborn_core::glam::Vec4::from(b));
    Quat::from_vec4(a * u as f32 + b * v as f32).normalize()
}

impl App {
    /// The icon's picture is the way that is picked.
    pub fn show_disperse(&mut self) {
        let k = self.opts.disperse;
        self.ws.states.insert("randomize".into(), k);
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// The icon held and moved to `x`: a way on or back every 4 pixels.
    pub fn disperse_pick(&mut self, x: i32) {
        let Some((from, _)) = self.disperse_from else { return };
        let k = self.opts.disperse;
        let to = match x - from {
            d if d < -4 => k.saturating_sub(1),
            d if d > 4 => (k + 1).min(7),
            _ => return,
        };
        self.disperse_from = Some((x, self.disperse_from.is_some_and(|f| f.1) || to != k));
        self.opts.disperse = to;
        self.show_disperse();
    }

    /// The icon let go: the next way, unless a drag has picked one.
    pub fn disperse_picked(&mut self) {
        if let Some((_, false)) = self.disperse_from.take() {
            self.opts.disperse = (self.opts.disperse + 1) % 8;
            self.show_disperse();
        }
    }

    /// The ball pressed.
    pub fn disperse_start(&mut self) {
        self.disperse = None;
        let whole = self.selected_file_groups();
        let of = |i: usize| self.file_chains.get(i).and_then(|c| c.first()).copied().filter(|g| whole.contains(g));
        let nobj = self.scene_data.as_ref().map_or(0, |s| s.objects.len());
        let boxes: Vec<usize> = self.wire_sel().into_iter().filter(|&i| i >= nobj).map(|i| i - nobj).filter(|&k| !self.box_locked(k)).collect();
        let Some(sc) = &self.scene_data else { return };
        let first = sc.wire_only.len().saturating_sub(sc.group_boxes);
        let chain = |k: usize| k.checked_sub(first).and_then(|j| self.box_chains.get(j));
        // What moves as one: a file's group, one made here, or a thing by itself.
        let mut parts: Vec<((u32, u32, usize), Vec<usize>)> = Vec::new();
        for i in self.movable().into_iter().filter(|&i| i < nobj) {
            let key = match (of(i), self.groups.get(i).copied().unwrap_or(0)) {
                (Some(g), _) => (g, 0, 0),
                (None, g) if g != 0 => (0, g, 0),
                _ => (0, 0, i + 1),
            };
            match parts.iter_mut().find(|p| p.0 == key) {
                Some(p) => p.1.push(i),
                None => parts.push((key, vec![i])),
            }
        }
        let place = |x: Option<Xform>| x.map_or((Mat3::IDENTITY, Vec3::ZERO), |x| (x.to_local.inverse(), x.origin));
        let one = reborn_core::envflag::flag("REBORN_DISPERSE_ONERAND");
        let bryce = self.bryce.clone();
        let flying = self.modifiers.control_key() && self.modifiers.shift_key();
        let mut draw = |objs: Vec<usize>, boxes: Vec<usize>, lights: Vec<usize>, m: Mat3, at: Vec3| {
            // 0x610290, in its order.
            let mut r = || msvc_rand() as f32 / 32767.0;
            let factor = r() * 0.1 + 0.95;
            let mut dir = Vec3::new(r() - 0.5, r() - 0.5, r() - 0.5);
            if flying {
                dir.y = dir.y.abs() * 2.0;
            }
            // 0x514b80, from the other generator (Axiom's CMath::gs).
            // REBORN_DISPERSE_ONERAND: the same one.
            let mut r = || (!one).then(|| crate::session_unit(&bryce)).flatten().unwrap_or_else(|| msvc_rand() as f32 / 32767.0);
            let (z, a, h) = (r(), r() * std::f32::consts::TAU, r() * std::f32::consts::PI);
            let w = (1.0 - z * z).max(0.0).sqrt();
            let to = Quat::from_xyzw(w * a.cos() * h.sin(), w * a.sin() * h.sin(), z * h.sin(), h.cos());
            Unit { objs, boxes, lights, at, turn: turn_of(m), dir, factor, to, moved: Vec3::ZERO, scaled: 1.0, turned: Quat::IDENTITY }
        };
        let mut units = Vec::new();
        for ((file, made, _), objs) in parts {
            if file != 0 {
                let own: Vec<usize> = boxes.iter().copied().filter(|&k| chain(k).is_some_and(|c| c.contains(&file))).collect();
                let head = own.iter().copied().find(|&k| chain(k).is_some_and(|c| c.len() == 1));
                let (m, at) = head.and_then(|k| sc.wire_only.get(k)).map_or_else(|| place(sc.objects[objs[0]].xform), |o| place(o.xform));
                units.push(draw(objs, own, Vec::new(), m, at));
            } else if made != 0 {
                let (a, b) = objs.iter().map(|&i| Self::world_box(&sc.objects[i])).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap_or_default();
                units.push(draw(objs, Vec::new(), Vec::new(), Mat3::IDENTITY, (a + b) * 0.5));
            } else {
                let (m, at) = place(sc.objects[objs[0]].xform);
                units.push(draw(objs, Vec::new(), Vec::new(), m, at));
            }
        }
        for k in self.lights_edited() {
            let (m, at) = reborn_core::wire::light_record(&sc.lights[k]);
            units.push(draw(Vec::new(), Vec::new(), vec![k], m, at));
        }
        if !units.is_empty() {
            self.disperse = Some(Disperse { units, dragged: 0 });
        }
    }

    /// The ball dragged by `dx`.
    pub fn disperse_drag(&mut self, dx: i32) {
        if dx == 0 {
            return;
        }
        let Some(mut d) = self.disperse.take() else { return };
        self.edited = true;
        self.nano_stale.get_or_insert_default();
        self.tool_drag = !reborn_core::envflag::flag("REBORN_TOOL_FULLWIRE");
        d.dragged += dx;
        // The eight ways: 2D, then with Rotate, with Size, with both; the same in 3D.
        let (flat, turns, sizes) = (self.opts.disperse < 4, self.opts.disperse % 4 % 2 == 1, self.opts.disperse % 4 >= 2);
        for u in &mut d.units {
            let mut by = u.dir * (dx as f32 * 0.1);
            if flat {
                by.y = 0.0;
            }
            let (was, had, spun) = (u.at + u.moved, u.scaled, u.turned);
            u.moved += by;
            if sizes {
                u.scaled *= if dx < 0 { 1.0 / u.factor } else { u.factor };
            }
            if turns {
                u.turned = (slerp(u.turn, u.to, d.dragged as f32 * 0.01) * u.turn.inverse()).normalize();
            }
            let now = u.at + u.moved;
            let m = Mat3::from_quat((u.turned * spun.inverse()).normalize()) * (u.scaled / had);
            let mut done: Vec<(usize, Xform, Xform)> = Vec::new();
            let Some(sc) = &mut self.scene_data else { break };
            let set = |x: &mut Option<Xform>| {
                let (m0, t0) = x.map_or((Mat3::IDENTITY, Vec3::ZERO), |x| (x.to_local.inverse(), x.origin));
                let n = Xform::from_world(m * m0, now + m * (t0 - was))?;
                Some((x.replace(n).or(Xform::from_world(m0, t0))?, n))
            };
            for &i in &u.objs {
                if let Some((a, b)) = sc.objects.get_mut(i).and_then(|o| set(&mut o.xform)) {
                    done.push((i, a, b));
                }
            }
            for &k in &u.boxes {
                sc.wire_only.get_mut(k).and_then(|o| set(&mut o.xform));
            }
            for &k in &u.lights {
                self.edit_light(k, m, now);
            }
            for (i, a, b) in done {
                self.propagate(i, a.to_local.inverse(), a.origin, b.to_local.inverse(), b.origin, 0);
            }
        }
        self.disperse = Some(d);
        self.apply_links();
        self.rendered = false;
        self.refresh();
    }
}
