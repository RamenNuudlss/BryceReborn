//! Texture presets: Bryce procedural textures saved as small text files in the user's Bryce Reborn
//! settings folder (Textures/<name>.htx), listed in the Materials Lab tray name popup.

use reborn_core::btexture::{ColourMap, Component, Filter, Mapping, Texture};

pub fn folder() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("REBORN_TEXTURES") {
        return p.into();
    }
    settings_dir().join("Textures")
}

/// The user's settings folder (%APPDATA%\Bryce Reborn). Settings from before the rename, in the
/// old "Bryce Reborn" folder, are moved over the first time (only when the new folder doesn't exist yet).
pub fn settings_dir() -> std::path::PathBuf {
    let base = std::env::var("APPDATA").or_else(|_| std::env::var("XDG_CONFIG_HOME")).or_else(|_| std::env::var("HOME").map(|h| format!("{h}/.config"))).unwrap_or_else(|_| ".".into());
    let dir = std::path::Path::new(&base).join("Bryce Reborn");
    let old = std::path::Path::new(&base).join("Bryce Reborn");
    if !dir.exists() && old.is_dir() && std::fs::rename(&old, &dir).is_err() {
        return old;
    }
    dir
}

fn nums<T: std::fmt::Display>(v: &[T]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" ")
}

fn cmap(c: &ColourMap) -> String {
    format!("{} {}", c.mode, nums(&c.c.iter().flatten().copied().collect::<Vec<u8>>()))
}

fn filt(f: &Filter) -> String {
    format!("{} {} {} {}", f.kind, f.n, f.gain, f.bias)
}

pub fn to_text(t: &Texture) -> String {
    let mut s = String::from("bryce-reborn-texture 1\n");
    s += &format!("head {} {} {} {}\n", t.ncomp, t.outputs, nums(&t.blend), nums(&t.ops));
    if let Some(f) = &t.gfilter {
        s += &format!("gfilter {}\n", filt(f));
    }
    s += &format!("colour {}\n", cmap(&t.colour));
    s += &format!("stored {}\n", nums(&t.stored_colour));
    let m = &t.mapping;
    s += &format!("mapping {} {} {} {} {} {}\n", m.mode, m.flags, nums(&m.scale), nums(&m.offset), nums(&m.quat), m.picture as u8);
    for c in &t.comps {
        s += &format!(
            "comp {} {} {} {} {} {} {} {} {} {} {} {} | {} | {} | {}\n",
            c.has_colour as u8, c.ntype, c.mode, c.octaves, c.acc, c.turb, c.t_type, c.t_mode, c.t_oct, c.t_acc, nums(&c.m), nums(&c.t), filt(&c.filter), cmap(&c.colour), ""
        );
    }
    s
}

pub fn from_text(s: &str) -> Option<Texture> {
    let mut lines = s.lines();
    // Presets saved before the rename start with "hoodoo-texture 1"; both read the same.
    if !matches!(lines.next()?, "bryce-reborn-texture 1" | "hoodoo-texture 1") {
        return None;
    }
    let f64s = |s: &str| s.split_whitespace().filter_map(|x| x.parse::<f64>().ok()).collect::<Vec<_>>();
    let mut t = crate::dte::new_texture();
    t.comps.clear();
    let parse_map = |v: &[f64]| -> Option<ColourMap> {
        let mut c = [[0u8; 3]; 3];
        for (i, x) in v.get(1..10)?.iter().enumerate() {
            c[i / 3][i % 3] = *x as u8;
        }
        Some(ColourMap { mode: *v.first()? as i32, c })
    };
    let parse_filter = |v: &[f64]| -> Option<Filter> { Some(Filter { kind: *v.first()? as i32, n: *v.get(1)? as i32, gain: *v.get(2)? as f32, bias: *v.get(3)? as f32 }) };
    for l in lines {
        let (key, rest) = l.split_once(' ').unwrap_or((l, ""));
        match key {
            "head" => {
                let v = f64s(rest);
                t.ncomp = *v.first()? as usize;
                t.outputs = *v.get(1)? as i32;
                t.blend = [*v.get(2)? as i32, *v.get(3)? as i32];
                t.ops = [*v.get(4)? as i32, *v.get(5)? as i32];
            }
            "gfilter" => t.gfilter = parse_filter(&f64s(rest)),
            "colour" => t.colour = parse_map(&f64s(rest))?,
            "stored" => {
                let v = f64s(rest);
                t.stored_colour = [*v.first()? as u8, *v.get(1)? as u8, *v.get(2)? as u8];
            }
            "mapping" => {
                let v = f64s(rest);
                if v.len() >= 13 {
                    t.mapping = Mapping { mode: v[0] as i32, flags: v[1] as u32, scale: [v[2], v[3], v[4]], offset: [v[5], v[6], v[7]], quat: [v[8], v[9], v[10], v[11]], picture: v[12] != 0.0 };
                }
            }
            "comp" => {
                let parts: Vec<&str> = rest.split('|').collect();
                let a = f64s(parts.first()?);
                let filter = parse_filter(&f64s(parts.get(1)?))?;
                let colour = parse_map(&f64s(parts.get(2)?))?;
                if a.len() < 28 {
                    return None;
                }
                let mut m = [0.0; 9];
                m.copy_from_slice(&a[10..19]);
                let mut tm = [0.0; 9];
                tm.copy_from_slice(&a[19..28]);
                t.comps.push(Component {
                    has_colour: a[0] != 0.0,
                    flags: if a[0] != 0.0 { 2 } else { 0 },
                    bump_on: false,
                    ntype: a[1] as u32,
                    mode: a[2] as i32,
                    octaves: a[3] as u32,
                    acc: a[4] as u32,
                    turb: a[5],
                    t_type: a[6] as u32,
                    t_mode: a[7] as i32,
                    t_oct: a[8] as u32,
                    t_acc: a[9] as u32,
                    np: reborn_core::btexture::noise_params(m),
                    tp: reborn_core::btexture::noise_params(tm),
                    m,
                    t: tm,
                    filter,
                    colour,
                });
            }
            _ => {}
        }
    }
    (!t.comps.is_empty() && t.ncomp >= 1 && t.ncomp <= t.comps.len()).then_some(t)
}

/// Saved presets: (name, texture), sorted by name.
pub fn presets() -> Vec<(String, Texture)> {
    let mut v: Vec<(String, Texture)> = std::fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "htx"))
        .filter_map(|e| Some((e.path().file_stem()?.to_string_lossy().into_owned(), from_text(&std::fs::read_to_string(e.path()).ok()?)?)))
        .collect();
    v.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    v
}

/// A file-system-safe preset name.
pub fn safe_name(n: &str) -> String {
    n.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect::<String>().trim().to_string()
}

pub fn exists(name: &str) -> bool {
    folder().join(format!("{}.htx", safe_name(name))).exists()
}

pub fn save(name: &str, t: &Texture) -> std::io::Result<()> {
    let d = folder();
    std::fs::create_dir_all(&d)?;
    std::fs::write(d.join(format!("{}.htx", safe_name(name))), to_text(t))
}

#[cfg(test)]
mod tests {
    #[test]
    fn round_trip() {
        let t = crate::dte::new_texture();
        let back = super::from_text(&super::to_text(&t)).expect("parse");
        assert_eq!(super::to_text(&back), super::to_text(&t));
    }
}
