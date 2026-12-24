//! A new length with the keys stretched to it: Animation Setup's "Scale", and the end of the time
//! line dragged with Ctrl, or with Shift while Scale is the choice last made.
//!
//! Bryce 3D.exe 0x515670 keeps a factor, the length the document came with over the new one, and
//! reads every track at the shown time times that; keys go in at that time too. The tracks stay as
//! they are, and neither the factor nor the first length is saved, so a stretched document opens
//! with its keys at the old times under the new length (real/sc1's file). Here the keys' times are
//! changed instead, which shows the same and is still there when the file is opened again: a
//! difference made on purpose. REBORN_NOTIMESCALE: only the length changes, as before.
use crate::App;

/// The document's first length (+0x28) and the factor (+0x68).
#[derive(Clone, Copy)]
pub struct Stretch {
    pub first: f64,
    pub factor: f64,
}

impl Default for Stretch {
    fn default() -> Self {
        Stretch { first: 0.0, factor: 1.0 }
    }
}

impl App {
    /// The factor for a length of `d` (0x515740..0x515771).
    pub fn factor_for(&mut self, d: f64) -> f64 {
        if self.stretch.first <= 0.0 {
            self.stretch.first = self.anim[0];
        }
        if d > 0.0 && self.stretch.first > 0.0 { self.stretch.first / d } else { self.stretch.factor }
    }

    /// Something is keyed at the present time: past the first length, that is the new one
    /// (0x515a70).
    pub fn stretch_reach(&mut self) {
        if self.stretch.first <= 0.0 {
            self.stretch.first = self.anim[0];
        }
        self.stretch.first = self.stretch.first.max(self.time * self.stretch.factor);
    }

    /// Put the keys where the factor `f` has them; the time shown goes along (0x515774).
    pub fn stretch_to(&mut self, f: f64) {
        let r = self.stretch.factor / f;
        if !r.is_finite() || r <= 0.0 || (r - 1.0).abs() < 1e-12 || reborn_core::envflag::flag("REBORN_NOTIMESCALE") {
            return;
        }
        self.commit_keys(true);
        self.commit_cameras();
        self.stretch.factor = f;
        self.stretch_keys(r);
        self.cam_edits.iter_mut().for_each(|e| e.1 *= r);
        self.time *= r;
    }

    fn stretch_keys(&mut self, r: f64) {
        if let Some(mut w) = self.source.as_ref().and_then(|(b, _)| reborn_core::br3write::Writer::new(b.clone())) {
            let left = reborn_core::br3write::stretch_times(&mut w, r);
            if left > 0 {
                eprintln!("bryce-reborn: {left} tracks keep their times");
            }
            // Where the objects stood when opened stays what an unmoved one is known by.
            let stood: std::collections::HashMap<u32, _> = self.source.iter().flat_map(|s| s.1.iter().flatten()).map(|s| (s.block, s.loaded)).collect();
            self.rebase_source(w.serialize());
            for s in self.source.iter_mut().flat_map(|s| s.1.iter_mut().flatten()) {
                if let Some(l) = stood.get(&s.block) {
                    s.loaded = *l;
                }
            }
        }
        self.keys.values_mut().for_each(|k| k.stretch(r));
        self.time_edits.values_mut().for_each(|e| e.0 *= r);
        self.file_pose = None;
        self.motion_cache.borrow_mut().clear();
        self.light_paths.borrow_mut().clear();
        self.motion_keys.borrow_mut().clear();
    }

    /// An undo step made when the factor was `f` has been taken: its keys to where they are now.
    pub fn stretch_step(&mut self, f: f64) {
        let r = f / self.stretch.factor;
        if (r - 1.0).abs() > 1e-12 {
            self.stretch_keys(r);
        }
    }
}
