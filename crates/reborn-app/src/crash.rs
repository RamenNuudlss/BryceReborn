//! What keeps a fault from costing the user their work. None of it is the original's: Bryce 3D
//! simply went down.
//!
//! A panic while the window is up is noted in `crash.log`, the scene goes into the `Recovery` folder
//! and the program goes on; a changed scene is also put there every few minutes, and offered at the
//! next start if the program ended without saying goodbye. Headless runs have none of this, so
//! that the tests see every panic. REBORN_NOGUARD: nowhere.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How often a changed scene is put aside.
const EVERY: Duration = Duration::from_secs(300);
/// Two faults closer than this and the program gives up.
const TOO_SOON: Duration = Duration::from_secs(2);

static LAST: Mutex<String> = Mutex::new(String::new());

pub fn off() -> bool {
    reborn_core::envflag::flag("REBORN_NOGUARD")
}

fn log_path() -> PathBuf {
    crate::texio::settings_dir().join("crash.log")
}

fn folder() -> PathBuf {
    crate::texio::settings_dir().join("Recovery")
}

/// Every panic from now on is written down with the place it happened and the way there.
pub fn watch() {
    if off() {
        return;
    }
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let what = p.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let line = format!("{what} at {}", p.location().map_or_else(String::new, |l| l.to_string()));
        if let Ok(mut l) = LAST.lock() {
            l.clone_from(&line);
        }
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        std::fs::create_dir_all(crate::texio::settings_dir()).ok();
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log_path()) {
            use std::io::Write;
            // The address is for the .pdb kept by tools/package.sh, which the package goes without.
            writeln!(f, "--- {secs} version {}, watch at {:p}\n{line}\n{:#}", env!("CARGO_PKG_VERSION"), watch as fn(), std::backtrace::Backtrace::force_capture()).ok();
        }
        old(p);
    }));
}

/// The scene put aside while the program runs, gone again when it ends in good order.
#[derive(Default)]
pub struct Aside {
    last: Option<Instant>,
    /// Held open as long as we run: what cannot be removed belongs to a program still running.
    lock: Option<std::fs::File>,
    fault: Option<Instant>,
}

impl Aside {
    fn file() -> PathBuf {
        folder().join(format!("autosave-{}.br3", std::process::id()))
    }

    /// Time to put the scene aside?
    pub fn due(&mut self) -> bool {
        let last = *self.last.get_or_insert_with(Instant::now);
        !off() && last.elapsed() >= EVERY
    }

    pub fn put(&mut self, name: &str, bytes: Vec<u8>) {
        self.last = Some(Instant::now());
        let f = Self::file();
        std::fs::create_dir_all(folder()).ok();
        if self.lock.is_none() {
            self.lock = hold(&f.with_extension("lock"));
        }
        std::fs::write(f.with_extension("txt"), name).ok();
        // Beside it first, so that a fault while writing leaves the one before.
        let new = f.with_extension("new");
        std::thread::spawn(move || {
            if std::fs::write(&new, bytes).is_ok() {
                std::fs::rename(&new, &f).ok();
            }
        });
    }

    /// Nothing to put aside for now.
    pub fn later(&mut self) {
        self.last = Some(Instant::now());
    }

    /// The program ends in good order.
    pub fn done(&mut self) {
        self.lock = None;
        clear(&Self::file());
    }

    /// Something went wrong. False: again already, better to stop.
    pub fn again(&mut self) -> bool {
        self.fault.replace(Instant::now()).is_none_or(|t| t.elapsed() > TOO_SOON)
    }
}

fn clear(f: &std::path::Path) {
    for e in ["lock", "txt", "new", "br3"] {
        std::fs::remove_file(f.with_extension(e)).ok();
    }
}

#[cfg(windows)]
fn hold(p: &std::path::Path) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().create(true).write(true).truncate(true).share_mode(0).open(p).ok()
}

#[cfg(not(windows))]
fn hold(p: &std::path::Path) -> Option<std::fs::File> {
    std::fs::File::create(p).ok()
}

/// A scene left by a program that did not end in good order: the file and what it was called.
pub fn left() -> Option<(PathBuf, String)> {
    if off() { None } else { left_in(&folder()) }
}

fn left_in(folder: &std::path::Path) -> Option<(PathBuf, String)> {
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "br3") && p.file_stem().is_some_and(|s| s.to_string_lossy().starts_with("autosave-")))
        .filter(|p| {
            let l = p.with_extension("lock");
            std::fs::remove_file(&l).is_ok() || !l.exists()
        })
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    v.sort();
    let (_, p) = v.pop()?;
    let name = std::fs::read_to_string(p.with_extension("txt")).unwrap_or_default();
    let stem = std::path::Path::new(&name).file_stem().map_or_else(|| "scene".into(), |s| s.to_string_lossy().into_owned());
    // Under a name of its own, so that it is asked about once only.
    let to = free(folder, &stem);
    std::fs::rename(&p, &to).ok()?;
    for (_, q) in v {
        clear(&q);
    }
    clear(&p);
    Some((to, name))
}

/// `<folder>/<stem> (recovered).br3`, or with a number when there is one.
fn free(folder: &std::path::Path, stem: &str) -> PathBuf {
    let f = |k: usize| folder.join(if k == 0 { format!("{stem} (recovered).br3") } else { format!("{stem} (recovered {k}).br3") });
    (0..).map(f).find(|p| !p.exists()).unwrap()
}

/// The scene saved after a fault, and what to tell the user.
pub fn rescue(scene: Option<(String, Vec<u8>)>) -> String {
    let what = LAST.lock().map(|l| l.clone()).unwrap_or_default();
    let kept = scene.and_then(|(name, bytes)| {
        std::fs::create_dir_all(folder()).ok();
        let to = free(&folder(), &std::path::Path::new(&name).file_stem()?.to_string_lossy());
        std::fs::write(&to, bytes).ok()?;
        Some(to)
    });
    let kept = kept.map_or("Your scene could not be saved.".to_string(), |p| format!("Your scene was saved as\n{}", p.display()));
    format!("Something went wrong in Bryce Reborn.\n\n{kept}\n\nDetails: {what}\nThey are also in\n{}", log_path().display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_faults_in_a_row_stop_the_program() {
        let mut a = Aside::default();
        assert!(a.again());
        assert!(!a.again());
    }

    /// The newest copy of a program that went down is found once, under the scene's own name, the
    /// older ones go, and the one of a program still running is left alone.
    #[test]
    fn a_kept_scene_is_found_once() {
        let dir = std::env::temp_dir().join(format!("reborn-crash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |k: u32, text: &str| {
            let f = dir.join(format!("autosave-{k}.br3"));
            std::fs::write(f.with_extension("txt"), "C:/scenes/My Island.br3").unwrap();
            std::fs::write(&f, text).unwrap();
            f
        };
        let old = put(1, "old");
        std::thread::sleep(Duration::from_millis(30));
        let new = put(2, "new");
        std::fs::write(new.with_extension("lock"), "").unwrap();
        let running = put(3, "running");
        let lock = hold(&running.with_extension("lock"));
        let got = left_in(&dir);
        if cfg!(windows) {
            let (p, name) = got.unwrap();
            assert_eq!((p.file_name().unwrap().to_str(), name.as_str()), (Some("My Island (recovered).br3"), "C:/scenes/My Island.br3"));
            assert_eq!(std::fs::read_to_string(p).unwrap(), "new");
            assert!(!old.exists() && !new.exists() && running.exists());
            assert_eq!(left_in(&dir), None);
        }
        drop(lock);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nothing_is_due_at_the_start() {
        assert!(!Aside::default().due());
    }
}
