//! Files written where the user says: Save As, Export Image and Render to Disk, each by a chooser
//! with a name in it, and the question before a file that is there already is replaced.
//!
//! Save (0x43ae4d..0x43ae9f) asks for a name only for a document that has none yet, Save As always.
//! Export Image (0x4274b0) writes the picture as it was last rendered, at 72 dpi. Render to Disk
//! first shows its own window (`open_disk`), then asks for the name and renders (0x427960).
//! REBORN_SAVE_NOASK: a fixed name beside the scene for all of them, as before.
use crate::{App, RENDER_RES, browser::Browser, form};
use reborn_core::render::RenderSettings;
use std::path::{Path, PathBuf};

/// What `App` keeps for all this.
#[derive(Default)]
pub struct Files {
    /// The open document's file is one the user named here, so Save writes over it.
    pub own: bool,
    /// The chooser's command and file, while the question whether to replace it is up.
    pending: Option<(String, PathBuf)>,
    /// The command that waits for Save As to be done (Quit, New, Open).
    pub then: Option<String>,
    /// Render to Disk as OK left it: width, height, dots per inch.
    pub disk: Option<(usize, usize, f32)>,
    /// Its pictures turned 90 degrees counterclockwise, for QuickTime VR.
    pub turned: bool,
    writing: Option<std::sync::mpsc::Receiver<(PathBuf, std::time::Duration, Result<(), String>)>>,
}

pub fn off() -> bool {
    reborn_core::envflag::flag("REBORN_SAVE_NOASK")
}

/// The mark of the copies Save makes, so that nobody's own scene is written over.
const MARK: &str = " (Bryce Reborn)";

/// Whether the chooser may save by the name `n`: "a:b" would be a file on drive A, "ab:c" a hidden
/// part of the file "ab".
pub fn good_name(n: &str) -> bool {
    let n = if Path::new(n).is_absolute() { n.get(2..).unwrap_or("") } else { n };
    !cfg!(windows) || !n.contains([':', '*', '?', '"', '<', '>', '|'])
}

/// Write a whole file or none of it: a full disk or a crash leaves the old one as it was.
pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, path)).inspect_err(|_| {
        std::fs::remove_file(&tmp).ok();
    })
}

/// A picture as .bmp or, by any other name, .png.
pub fn picture_bytes(path: &Path, w: usize, h: usize, rgb: &[u8], dpi: f32) -> Result<Vec<u8>, String> {
    let per_metre = (dpi as f64 / 0.0254).round() as u32;
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bmp")) {
        let row = (w * 3).div_ceil(4) * 4;
        let size = u32::try_from(54 + row * h).map_err(|_| "too large for a .bmp".to_string())?;
        let mut b = Vec::with_capacity(size as usize);
        b.extend(b"BM");
        for v in [size, 0, 54, 40, w as u32, h as u32, 1 | 24 << 16, 0, size - 54, per_metre, per_metre, 0, 0] {
            b.extend(v.to_le_bytes());
        }
        for y in (0..h).rev() {
            for c in rgb[y * w * 3..][..w * 3].chunks_exact(3) {
                b.extend([c[2], c[1], c[0]]);
            }
            b.resize(54 + (h - y) * row, 0);
        }
        return Ok(b);
    }
    let mut b = Vec::new();
    let mut enc = png::Encoder::new(&mut b, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_pixel_dims(Some(png::PixelDimensions { xppu: per_metre, yppu: per_metre, unit: png::Unit::Meter }));
    enc.write_header().and_then(|mut wr| wr.write_image_data(rgb)).map_err(|e| e.to_string())?;
    Ok(b)
}

/// The picture turned a quarter counterclockwise.
fn quarter(w: usize, h: usize, rgb: &[u8]) -> (usize, usize, Vec<u8>) {
    let mut out = Vec::with_capacity(rgb.len());
    for x in (0..w).rev() {
        for y in 0..h {
            out.extend(&rgb[(y * w + x) * 3..][..3]);
        }
    }
    (h, w, out)
}

/// The name the file gets: its kind added when the user left it out.
fn whole_name(cmd: &str, p: &Path) -> PathBuf {
    let exts: &[&str] = match cmd {
        "svas" => &["br3"],
        "expt" | "drnd" => &["png", "bmp"],
        _ => return p.to_path_buf(),
    };
    if p.extension().and_then(|e| e.to_str()).is_some_and(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x))) {
        return p.to_path_buf();
    }
    let mut n = p.as_os_str().to_owned();
    n.push(".");
    n.push(exts[0]);
    PathBuf::from(n)
}

impl App {
    /// The folder the choosers start in: the scene's, or the last one saved, or Documents.
    fn files_dir(&self) -> PathBuf {
        let of = |s: &Option<String>| s.as_ref().and_then(|p| Path::new(p).parent().map(Path::to_path_buf)).filter(|d| d.is_dir());
        of(&self.scene).or_else(|| of(&self.prefs.last_scene)).or_else(|| {
            let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
            Some(PathBuf::from(&home).join("Documents")).filter(|d| d.is_dir()).or(Some(PathBuf::from(home)))
        }).filter(|d| d.is_dir()).unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
    }

    fn files_stem(&self) -> String {
        self.scene.as_deref().and_then(|p| Path::new(p).file_stem()).map_or_else(|| "Untitled".into(), |s| s.to_string_lossy().into_owned())
    }

    /// Where Save writes: over a file named here or an earlier copy, else a copy beside the scene.
    pub fn save_dest(&self) -> PathBuf {
        let p = PathBuf::from(self.scene.clone().unwrap_or_else(|| "untitled.br3".into()));
        let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if !off() && self.scene.is_some() && (self.files.own || stem.ends_with(MARK)) {
            return p;
        }
        p.with_file_name(format!("{stem}{MARK}.br3"))
    }

    /// Render to Disk's window.
    pub fn open_disk(&mut self) {
        self.files.disk = None;
        // The size of the render on the screen (real duck: a document of 640 x 480 rendered at 1 : 0.50
        // gives 320 x 240, real/rte2).
        let (num, den) = crate::RENDER_RES[self.render_res.min(crate::RENDER_RES.len() - 1)];
        let (w, h) = ((self.doc_res.0 * num / den).max(1) as f32, (self.doc_res.1 * num / den).max(1) as f32);
        let f = [("size x", w), ("size y", h), ("dpi", 72.0), ("outsize x", w / 72.0), ("outsize y", h / 72.0)];
        let Some(mut form) = form::Form::open(&self.bryce, "exportrender.dat", &f, &[("auto rotate check", false)], &[]) else {
            return self.ask_name("drnd");
        };
        // The smallest whole numbers in that ratio (0x4aea00), else the ratio to 1.
        let r = w as f64 / h as f64;
        let n = (1..100).find(|n| (*n as f64 * r).fract() < 0.001);
        form.disk = Some(n.map_or([r as f32, 1.0], |n| [(n as f64 * r) as f32, n as f32]));
        form.labels.push(("doc title".into(), self.files_stem()));
        // Its texts stand in the middle of their boxes' height, the title in the middle.
        form.label_flags = vec![("doc title".into(), 0x4000_0080, 0), ("info text 1".into(), 0x4000_0000, 0), ("info text 2".into(), 0x4000_0000, 0)];
        form.disk_text();
        form.focus(0);
        self.form = Some(("drnd".into(), form));
        self.refresh();
    }

    /// Its window closed with OK (0x427960).
    pub fn disk_ok(&mut self, f: &form::Form) {
        self.files.disk = Some((f.get("size x") as usize, f.get("size y") as usize, f.get("dpi")));
        self.files.turned = f.check("auto rotate check");
        self.ask_name("drnd");
    }

    /// The chooser of a file to write for "svas", "expt" or "drnd".
    pub fn ask_name(&mut self, cmd: &str) {
        let (title, exts, name): (&str, &[&str], String) = match cmd {
            "svas" => ("Save As", &["br3"], format!("{}.br3", self.files_stem())),
            "expt" => ("Export Image", &["png", "bmp"], format!("{}.png", self.files_stem())),
            _ => ("Render to Disk", &["png", "bmp"], format!("{}.png", self.files_stem())),
        };
        self.browse = Some((cmd.to_string(), Browser::save_as(title, &self.files_dir(), exts, &name)));
        self.refresh();
    }

    /// A file named in a chooser: true when it is dealt with here, or its question is up.
    pub fn name_chosen(&mut self, cmd: &str, p: &Path, asked: bool) -> bool {
        let p = whole_name(cmd, p);
        // The film's own question comes when it is begun.
        if !asked && !off() && p.exists() && self.ask_over(cmd, &p) {
            return true;
        }
        match cmd {
            "svas" => {
                if self.save_to(&p).is_some() {
                    self.scene = Some(p.display().to_string());
                    self.files.own = true;
                    self.refresh();
                    if let Some(next) = self.files.then.take() {
                        self.command_here(&next);
                    }
                } else {
                    self.files.then = None;
                }
            }
            "expt" => self.export_to(&p),
            "drnd" => self.disk_to(&p),
            _ => return false,
        }
        true
    }

    /// "A file exists with this name, are you sure you want to replace it?", the film window's
    /// question (`ask_replace`), for the other files; the original has Windows ask.
    fn ask_over(&mut self, cmd: &str, p: &Path) -> bool {
        self.form = self.replace_form().map(|f| ("over".to_string(), f));
        if self.form.is_some() {
            self.files.pending = Some((cmd.into(), p.into()));
            self.refresh();
        }
        self.form.is_some()
    }

    /// The question answered: written, or the chooser again.
    pub fn over_answered(&mut self, ok: bool) {
        let Some((cmd, p)) = self.files.pending.take() else { return };
        // The library the question took the place of.
        if let Some(lib) = cmd.strip_prefix("libexp ") {
            self.lib_reopen(lib);
        }
        if ok {
            self.file_chosen_now(&cmd, &p, true);
        } else if matches!(cmd.as_str(), "svas" | "expt" | "drnd") {
            self.ask_name(&cmd);
        }
        self.refresh();
    }

    /// Export Image: the picture as last rendered; without one it is rendered now.
    fn export_to(&mut self, p: &Path) {
        let (w, h, rgb) = match &self.bitmap {
            Some((w, h, px)) => (*w, *h, px.iter().flat_map(|c| [c[0], c[1], c[2]]).collect()),
            None => {
                let (n, d) = RENDER_RES[self.render_res.min(RENDER_RES.len() - 1)];
                let (w, h) = ((self.doc_res.0 * n / d).max(8), (self.doc_res.1 * n / d).max(8));
                let Some(sc) = self.visible_scene() else { return };
                (w, h, sc.render(&RenderSettings { width: w, height: h, aa: 1, max_depth: reborn_core::render::bryce_max_depth() }))
            }
        };
        self.said("EXPORT IMAGE", p, picture_bytes(p, w, h, &rgb, 72.0).and_then(|b| write_whole(p, &b).map_err(|e| e.to_string())));
    }

    /// Render to Disk in the background, the window alive meanwhile.
    fn disk_to(&mut self, p: &Path) {
        let (w, h, dpi) = self.files.disk.unwrap_or((self.doc_res.0, self.doc_res.1, 72.0));
        let Some(scene) = self.visible_scene().map(|s| s.into_owned()) else { return };
        let aa = if self.doc_aa == 2 && !reborn_core::envflag::flag("REBORN_AA_SUPER") { 1 } else { self.doc_aa.max(1) as usize };
        let threads = crate::render_threads(self.prefs.render_share);
        let (tx, rx) = std::sync::mpsc::channel();
        let (path, turned) = (p.to_path_buf(), std::mem::take(&mut self.files.turned));
        let work = move || {
            let t0 = std::time::Instant::now();
            let run = || scene.render(&RenderSettings { width: w, height: h, aa, max_depth: reborn_core::render::bryce_max_depth() });
            let rgb = match reborn_core::rayon::ThreadPoolBuilder::new().num_threads(threads).build() {
                Ok(pool) => pool.install(run),
                Err(_) => run(),
            };
            let took = t0.elapsed();
            let (w, h, rgb) = if turned { quarter(w, h, &rgb) } else { (w, h, rgb) };
            let r = picture_bytes(&path, w, h, &rgb, dpi).and_then(|b| write_whole(&path, &b).map_err(|e| e.to_string()));
            let _ = tx.send((path, took, r));
        };
        self.files.writing = Some(rx);
        if std::env::var("REBORN_SCRIPT").is_ok() {
            work();
            self.disk_step();
        } else {
            self.overlay = Some(format!("RENDER TO DISK\nRendering {w} x {h} to {}", p.display()));
            std::thread::spawn(work);
        }
        self.refresh();
    }

    /// Whether a render to disk still runs; says so when it has ended.
    pub fn disk_step(&mut self) -> bool {
        use std::sync::mpsc::TryRecvError;
        let Some(rx) = &self.files.writing else { return false };
        let (p, took, r) = match rx.try_recv() {
            Ok(v) => v,
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Disconnected) => (PathBuf::new(), Default::default(), Err("the render stopped".into())),
        };
        self.files.writing = None;
        let ok = r.is_ok();
        self.said("RENDER TO DISK", &p, r);
        if ok {
            self.overlay = Some(format!("RENDER TO DISK\nFinished in {:.1} s\n{}", took.as_secs_f32(), p.display()));
        }
        self.refresh();
        false
    }

    /// A file that could not be written is said so on the screen, not only in the console.
    pub fn said(&mut self, what: &str, p: &Path, r: Result<(), String>) {
        match r {
            Ok(()) => eprintln!("bryce-reborn: wrote {}", p.display()),
            Err(e) => {
                eprintln!("bryce-reborn: {}: {e}", p.display());
                self.overlay = Some(format!("{what}\nCould not write {}\n{e}", p.display()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn names_that_go_elsewhere() {
        assert!(good_name("a b.br3") && good_name(r"C:\a\b.br3") && good_name("C:/a/b.br3"));
        assert!(!good_name("a:b.br3") && !good_name("ab:c.br3") && !good_name(r"C:\a\b:c.br3") && !good_name("a*.br3"));
    }

    #[test]
    fn a_bmp_reads_back() {
        let rgb: Vec<u8> = (0..5 * 3 * 3).map(|i| i as u8 * 5).collect();
        let b = picture_bytes(Path::new("a.BMP"), 5, 3, &rgb, 150.0).unwrap();
        assert_eq!(b.len(), 54 + 16 * 3);
        let i = reborn_core::import::decode_bmp(&b).unwrap();
        assert_eq!((i.w, i.h), (5, 3));
        assert_eq!(i.px.iter().flat_map(|c| [c[0], c[1], c[2]]).collect::<Vec<u8>>(), rgb);
    }

    #[test]
    fn a_quarter_turn() {
        // 2 x 1, left dark: turned, the right one is on top.
        assert_eq!(quarter(2, 1, &[0, 0, 0, 9, 9, 9]), (1, 2, vec![9, 9, 9, 0, 0, 0]));
    }

    #[test]
    fn names_get_their_kind() {
        assert_eq!(whole_name("svas", Path::new("a.b")), Path::new("a.b.br3"));
        assert_eq!(whole_name("svas", Path::new("a.BR3")), Path::new("a.BR3"));
        assert_eq!(whole_name("expt", Path::new("a.bmp")), Path::new("a.bmp"));
        assert_eq!(whole_name("drnd", Path::new("a.br3")), Path::new("a.br3.png"));
    }
}
