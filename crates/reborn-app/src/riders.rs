//! Objects that ride a path (bouncingbal's ball), moved: they stay on the path and go along it.
//!
//! Bryce 3D.exe 0x60dc20, what the Reposition tool and the arrow keys end in: the place along the
//! path, in nodes, goes on by 0.05 for every unit moved, along whichever axis (the amount alone is
//! looked at, 0x5f0306), and stops at its ends (0x57f8b0). Dragged in the document (0x60ff80), by 0.005 a pixel across.
//! With Ctrl the object is moved as any other. The new place is a key of its path track at the time
//! shown (real/rp1 .. rp3). REBORN_RIDERS_MOVED: moved off the path, as before.
use crate::App;
use reborn_core::br3::{key_path, ride_of, Ride};

impl App {
    /// Object `i`'s ride, if it has one: read when it is first moved, kept until its key is made.
    fn ride(&mut self, i: usize) -> Option<&mut Ride> {
        if !self.rides.contains_key(&i) {
            let k = self.links.get(i).copied().flatten()?;
            let (bytes, info) = self.source.as_ref()?;
            let block = info.get(k)?.as_ref()?.block;
            if !self.track_times.get(&block)?.iter().any(|t| t.0 == "Obj_ePathT") {
                return None;
            }
            let r = ride_of(bytes, block, self.time)?;
            self.rides.insert(i, r);
        }
        self.rides.get_mut(&i)
    }

    /// Whether a move takes object `i` along its path.
    pub fn rides(&mut self, i: usize) -> bool {
        !self.modifiers.control_key() && !reborn_core::envflag::flag("REBORN_RIDERS_MOVED") && self.ride(i).is_some()
    }

    /// Take rider `i` on by `ds` nodes.
    pub fn ride_on(&mut self, i: usize, ds: f64) {
        let Some(r) = self.ride(i) else { return };
        let (s, p) = r.at(r.s + ds);
        r.s = s;
        if let Some(x) = self.scene_data.as_mut().and_then(|s| s.objects.get_mut(i)?.xform.as_mut()) {
            x.origin = p;
            x.hi = None;
        }
    }

    /// Give the riders that were moved their keys.
    pub fn key_rides(&mut self) {
        let rides = std::mem::take(&mut self.rides);
        if rides.is_empty() {
            return;
        }
        let Some(mut w) = self.writer() else { return };
        for r in rides.values() {
            if let Some(d) = key_path(w.block(r.track), self.time, r.s) {
                w.put_block(r.track, &d);
            }
            // A copy gets its other keys too, but no position (real/hz2).
            if self.fresh.remove(&r.block) {
                reborn_core::objkeys::key_turn(&mut w, r.block, self.time);
            }
        }
        self.rebase_source(w.serialize());
    }
}
