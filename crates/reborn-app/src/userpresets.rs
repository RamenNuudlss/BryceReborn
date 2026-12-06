//! The preset libraries' Add and Delete, kept apart from the user's Bryce install.
//!
//! Real Bryce writes an added preset into its own preset file (real/madd: OK in Add Preset puts
//! "preset name 48" at the end of Simple&Fast) and removes a deleted one from it. Bryce Reborn
//! never writes into the Bryce folder, so each library file gets an overlay in the settings
//! folder's "Presets" (REBORN_USERPRESETS: another folder):
//! - `<file>.txt`, one line per change: `add\t<id>\t<name>\t<description>\t<object indices>` or
//!   `hide\t<index in the Bryce file>` or `drop\t<id>`; object entries are `<index>:<name>`
//!   joined by U+001F;
//! - `<file>.<id>.br3`, the document as File ▸ Save would write it when the preset was added
//!   (its sky, the material of its first listed object, or its listed objects are the preset);
//! - `<file>.<id>.rgb`, the preview: width and height (u32 little-endian) then RGB rows;
//! - `<file>.<id>.imp`, a preset file brought in by Import (real/limp3: the chosen .bsk's
//!   presets go on the end of the library), listed as `imp	<id>`; a deleted preset of it is
//!   `hideimp	<id>	<index>`.

use reborn_core::picture::Image;
use std::path::PathBuf;

pub struct Added {
    pub id: u32,
    pub name: String,
    pub desc: String,
    /// The listed objects: index in the document when added, and name (the saved file's order
    /// may differ; the name settles it).
    pub objects: Vec<(usize, String)>,
}

pub enum Entry {
    Add(Added),
    /// An imported preset file and the indices of its presets deleted since.
    Imp(u32, Vec<usize>),
}

#[derive(Default)]
pub struct Overlay {
    /// Added presets and imported files, in the order they came.
    pub entries: Vec<Entry>,
    /// Presets of the Bryce file not shown (their index in the file's own order).
    pub hidden: Vec<usize>,
}

pub fn dir() -> PathBuf {
    match std::env::var_os("REBORN_USERPRESETS") {
        Some(d) => d.into(),
        None => crate::texio::settings_dir().join("Presets"),
    }
}

fn clean(s: &str) -> String {
    s.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect()
}

pub fn load(file: &str) -> Overlay {
    let mut o = Overlay::default();
    let Ok(t) = std::fs::read_to_string(dir().join(format!("{file}.txt"))) else { return o };
    for l in t.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        match f.as_slice() {
            ["add", id, name, desc, objs] => {
                if let Ok(id) = id.parse() {
                    o.entries.push(Entry::Add(Added { id, name: name.to_string(), desc: desc.to_string(), objects: objs.split('\u{1f}').filter_map(|x| x.split_once(':')).filter_map(|(i, n)| Some((i.parse().ok()?, n.to_string()))).collect() }));
                }
            }
            ["hide", i] => {
                if let Ok(i) = i.parse() {
                    o.hidden.push(i);
                }
            }
            ["drop", id] => {
                if let Ok(id) = id.parse::<u32>() {
                    o.entries.retain(|e| !matches!(e, Entry::Add(a) if a.id == id));
                }
            }
            ["imp", id] => {
                if let Ok(id) = id.parse() {
                    o.entries.push(Entry::Imp(id, Vec::new()));
                }
            }
            ["hideimp", id, i] => {
                if let (Ok(id), Ok(i)) = (id.parse::<u32>(), i.parse()) {
                    for e in &mut o.entries {
                        if let Entry::Imp(k, h) = e {
                            if *k == id {
                                h.push(i);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    o
}

fn append(file: &str, line: &str) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir())?;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir().join(format!("{file}.txt")))?;
    writeln!(f, "{line}")
}

pub fn scene_path(file: &str, id: u32) -> PathBuf {
    dir().join(format!("{file}.{id}.br3"))
}

pub fn preview(file: &str, id: u32) -> Option<Image> {
    let b = std::fs::read(dir().join(format!("{file}.{id}.rgb"))).ok()?;
    let w = u32::from_le_bytes(b.get(0..4)?.try_into().ok()?) as usize;
    let h = u32::from_le_bytes(b.get(4..8)?.try_into().ok()?) as usize;
    let px = b.get(8..8 + w * h * 3)?.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect();
    Some(Image { w, h, px })
}

/// Keep a new preset; returns its id.
pub fn add(file: &str, name: &str, desc: &str, prev: &Image, scene: &[u8], objects: &[(usize, String)]) -> std::io::Result<u32> {
    std::fs::create_dir_all(dir())?;
    let id = (1..).find(|i| !scene_path(file, *i).exists()).unwrap_or(1);
    std::fs::write(scene_path(file, id), scene)?;
    let mut b = Vec::with_capacity(8 + prev.px.len() * 3);
    b.extend_from_slice(&(prev.w as u32).to_le_bytes());
    b.extend_from_slice(&(prev.h as u32).to_le_bytes());
    for p in &prev.px {
        b.extend_from_slice(&p[..3]);
    }
    std::fs::write(dir().join(format!("{file}.{id}.rgb")), b)?;
    let objs: Vec<String> = objects.iter().map(|(i, n)| format!("{i}:{}", clean(n).replace('\u{1f}', " "))).collect();
    append(file, &format!("add\t{id}\t{}\t{}\t{}", clean(name), clean(desc), objs.join("\u{1f}")))?;
    Ok(id)
}

/// Delete a preset of the Bryce file (by its index there) from the library.
pub fn hide(file: &str, index: usize) -> std::io::Result<()> {
    append(file, &format!("hide\t{index}"))
}

/// Delete an added preset.
pub fn drop(file: &str, id: u32) -> std::io::Result<()> {
    append(file, &format!("drop\t{id}"))?;
    for ext in ["br3", "rgb"] {
        let p = dir().join(format!("{file}.{id}.{ext}"));
        if p.exists() {
            std::fs::remove_file(p)?;
        }
    }
    Ok(())
}

/// The listed objects of an added preset found in its saved document: by index when the name
/// there agrees, else the first object of that name.
pub fn pick(scene: &reborn_core::scene::Scene, objects: &[(usize, String)]) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, n) in objects {
        let k = if scene.objects.get(*i).is_some_and(|o| &o.name == n) { Some(*i) } else { scene.objects.iter().position(|o| &o.name == n) };
        if let Some(k) = k.filter(|k| !out.contains(k)) {
            out.push(k);
        }
    }
    out
}

pub fn import_path(file: &str, id: u32) -> PathBuf {
    dir().join(format!("{file}.{id}.imp"))
}

/// Import: a copy of the chosen preset file joins the library's end.
pub fn import(file: &str, from: &std::path::Path) -> std::io::Result<u32> {
    std::fs::create_dir_all(dir())?;
    let id = (1..).find(|i| !import_path(file, *i).exists()).unwrap_or(1);
    std::fs::copy(from, import_path(file, id))?;
    append(file, &format!("imp	{id}"))?;
    Ok(id)
}

/// Delete a preset of an imported file (by its index there).
pub fn hide_imported(file: &str, id: u32, index: usize) -> std::io::Result<()> {
    append(file, &format!("hideimp	{id}	{index}"))
}
