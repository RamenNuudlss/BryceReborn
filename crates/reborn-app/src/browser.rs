//! File chooser for File ▸ Open, Merge, Import Object and Open Image: a list of the folders and
//! matching files in one folder. Click a row to select it, click it again (or OK / Enter) to open.
//! In save mode (`save_as`, the preset libraries' Export) a name field sits under the list: typing
//! edits it, a click on a file takes its name, Save / Enter chooses the folder plus that name.

pub const W: i32 = 420;
pub const H: i32 = 340;
const ROW: i32 = 12;
const LIST_Y: i32 = 40;
const ROWS: usize = ((H - LIST_Y - 30) / ROW) as usize;

pub enum BrowseResult {
    None,
    Redraw,
    Chosen(std::path::PathBuf),
    Cancel,
}

pub struct Browser {
    pub title: String,
    pub dir: std::path::PathBuf,
    exts: Vec<String>,
    /// (name, is folder); the first entry is ".." when there is a parent.
    entries: Vec<(String, bool)>,
    sel: Option<usize>,
    top: usize,
    /// Save mode: the file name being typed.
    pub save: Option<String>,
}

impl Browser {
    pub fn open(title: &str, dir: &std::path::Path, exts: &[&str]) -> Browser {
        let mut b = Browser { title: title.into(), dir: dir.to_path_buf(), exts: exts.iter().map(|e| e.to_ascii_lowercase()).collect(), entries: Vec::new(), sel: None, top: 0, save: None };
        b.read();
        b
    }

    /// A chooser for a file to write, its name field holding `name`.
    pub fn save_as(title: &str, dir: &std::path::Path, exts: &[&str], name: &str) -> Browser {
        let mut b = Browser::open(title, dir, exts);
        b.save = Some(name.into());
        b
    }

    fn rows(&self) -> usize {
        if self.save.is_some() { ROWS - 2 } else { ROWS }
    }

    /// Save mode: the folder plus the typed name.
    fn save_now(&self) -> BrowseResult {
        match self.save.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) if !crate::files::good_name(n) => BrowseResult::None,
            Some(n) if self.dir.is_dir() || std::path::Path::new(n).is_absolute() => BrowseResult::Chosen(self.dir.join(n)),
            Some(_) => BrowseResult::None,
            None => BrowseResult::None,
        }
    }

    fn read(&mut self) {
        // Above a drive's top folder: the drives.
        if self.dir.as_os_str().is_empty() {
            self.entries = (b'A'..=b'Z').map(|c| format!("{}:\\", c as char)).filter(|d| std::path::Path::new(d).is_dir()).map(|d| (d, true)).collect();
            (self.sel, self.top) = (None, 0);
            return;
        }
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                if e.path().is_dir() {
                    dirs.push((name, true));
                } else if e.path().extension().and_then(|x| x.to_str()).is_some_and(|x| self.exts.contains(&x.to_ascii_lowercase())) {
                    files.push((name, false));
                }
            }
        }
        dirs.sort_by_key(|d| d.0.to_lowercase());
        files.sort_by_key(|f| f.0.to_lowercase());
        self.entries = Vec::new();
        if self.dir.parent().is_some() || cfg!(windows) {
            self.entries.push(("..".into(), true));
        }
        self.entries.extend(dirs);
        self.entries.extend(files);
        self.sel = None;
        self.top = 0;
    }

    /// Open entry `k`: enter a folder or choose a file.
    fn activate(&mut self, k: usize) -> BrowseResult {
        let Some((name, is_dir)) = self.entries.get(k).cloned() else { return BrowseResult::None };
        if is_dir {
            self.dir = if name == ".." { self.dir.parent().map(|p| p.to_path_buf()).unwrap_or_default() } else { self.dir.join(name) };
            self.read();
            BrowseResult::Redraw
        } else {
            BrowseResult::Chosen(self.dir.join(name))
        }
    }

    /// Choose a file by name in the current folder (scripts).
    pub fn choose(&mut self, name: &str) -> BrowseResult {
        match self.entries.iter().position(|e| e.0 == name) {
            Some(k) => self.activate(k),
            None if self.save.is_some() && crate::files::good_name(name) => {
                self.save = Some(name.into());
                self.save_now()
            }
            None => BrowseResult::None,
        }
    }

    fn button(&self, k: usize) -> (i32, i32, i32, i32) {
        // 0 = Cancel, 1 = Open.
        let x = W - 150 + k as i32 * 75;
        (x, H - 24, x + 68, H - 6)
    }

    pub fn draw(&self, px: &mut [[u8; 4]], w: usize, h: usize, ox: i32, oy: i32, text: &dyn Fn(&mut [[u8; 4]], i32, i32, &str, [u8; 4])) {
        let fill = |px: &mut [[u8; 4]], r: (i32, i32, i32, i32), c: [u8; 4]| {
            for y in (oy + r.1).max(0)..(oy + r.3).min(h as i32) {
                for x in (ox + r.0).max(0)..(ox + r.2).min(w as i32) {
                    px[y as usize * w + x as usize] = c;
                }
            }
        };
        fill(px, (0, 0, W, H), [40, 40, 40, 255]);
        fill(px, (1, 1, W - 1, H - 1), [206, 202, 194, 255]);
        fill(px, (1, 1, W - 1, 18), [92, 96, 110, 255]);
        text(px, ox + 8, oy + 6, &self.title, [255, 255, 255, 255]);
        let d = self.dir.display().to_string();
        let d = if d.len() > 50 { format!("...{}", &d[d.len() - 47..]) } else { d };
        text(px, ox + 8, oy + 25, &d, [0, 0, 0, 255]);
        let rows = self.rows();
        fill(px, (6, LIST_Y - 2, W - 6, LIST_Y + rows as i32 * ROW + 2), [255, 255, 255, 255]);
        if let Some(n) = &self.save {
            let y = LIST_Y + rows as i32 * ROW + 8;
            fill(px, (6, y, W - 6, y + ROW + 4), [40, 40, 40, 255]);
            fill(px, (7, y + 1, W - 7, y + ROW + 3), [255, 255, 255, 255]);
            text(px, ox + 10, oy + y + 4, &format!("{n}_"), [0, 0, 0, 255]);
        }
        for (r, k) in (self.top..self.entries.len()).take(rows).enumerate() {
            let (name, dir) = &self.entries[k];
            let y = LIST_Y + r as i32 * ROW;
            if self.sel == Some(k) {
                fill(px, (6, y, W - 6, y + ROW), [60, 100, 170, 255]);
            }
            let c = if self.sel == Some(k) { [255, 255, 255, 255] } else { [0, 0, 0, 255] };
            let label = if *dir { format!("[{name}]") } else { name.clone() };
            text(px, ox + 10, oy + y + 2, &label, c);
        }
        let ok = if self.save.is_some() { "Save" } else { "Open" };
        for (k, l) in ["Cancel", ok].iter().enumerate() {
            let b = self.button(k);
            fill(px, b, [40, 40, 40, 255]);
            fill(px, (b.0 + 1, b.1 + 1, b.2 - 1, b.3 - 1), [232, 230, 224, 255]);
            text(px, ox + b.0 + (68 - l.len() as i32 * 8) / 2, oy + b.1 + 5, l, [0, 0, 0, 255]);
        }
    }

    pub fn press(&mut self, x: i32, y: i32) -> BrowseResult {
        let inside = |r: (i32, i32, i32, i32)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3;
        if inside(self.button(0)) {
            return BrowseResult::Cancel;
        }
        if inside(self.button(1)) {
            if self.save.is_some() && !self.sel.is_some_and(|k| self.entries[k].1) {
                return self.save_now();
            }
            return self.sel.map_or(BrowseResult::None, |k| self.activate(k));
        }
        if x >= 6 && x < W - 6 && y >= LIST_Y && y < LIST_Y + self.rows() as i32 * ROW {
            let k = self.top + ((y - LIST_Y) / ROW) as usize;
            if k < self.entries.len() {
                if self.sel == Some(k) {
                    if self.save.is_some() && !self.entries[k].1 {
                        return self.save_now();
                    }
                    return self.activate(k);
                }
                self.sel = Some(k);
                if self.save.is_some() && !self.entries[k].1 {
                    self.save = Some(self.entries[k].0.clone());
                }
                return BrowseResult::Redraw;
            }
        }
        BrowseResult::None
    }

    /// Up / Down move the selection, Enter opens it, Escape cancels, Backspace goes up a folder.
    /// In save mode typed text and Backspace edit the name, and Enter saves.
    pub fn key(&mut self, up: bool, down: bool, enter: bool, escape: bool, back: bool, typed: &str) -> BrowseResult {
        let n = self.entries.len();
        if escape {
            return BrowseResult::Cancel;
        }
        if let Some(name) = self.save.as_mut() {
            if back {
                name.pop();
                return BrowseResult::Redraw;
            }
            if enter && !self.sel.is_some_and(|k| self.entries[k].1) {
                return self.save_now();
            }
            let t: String = typed.chars().filter(|c| !c.is_control() && !r#"/\:*?"<>|"#.contains(*c)).collect();
            if !t.is_empty() {
                name.push_str(&t);
                return BrowseResult::Redraw;
            }
        }
        if enter {
            return self.sel.map_or(BrowseResult::None, |k| self.activate(k));
        }
        if back && self.entries.first().is_some_and(|e| e.0 == "..") {
            return self.activate(0);
        }
        if n == 0 {
            return BrowseResult::None;
        }
        if up || down {
            let k = match self.sel {
                None => 0,
                Some(k) if up => k.saturating_sub(1),
                Some(k) => (k + 1).min(n - 1),
            };
            self.sel = Some(k);
            if k < self.top {
                self.top = k;
            } else if k >= self.top + self.rows() {
                self.top = k + 1 - self.rows();
            }
            return BrowseResult::Redraw;
        }
        BrowseResult::None
    }

    /// Mouse wheel.
    pub fn scroll(&mut self, rows: i32) {
        let max = self.entries.len().saturating_sub(self.rows()) as i32;
        self.top = (self.top as i32 + rows).clamp(0, max) as usize;
    }
}
