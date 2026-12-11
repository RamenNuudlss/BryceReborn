//! Windows bitmap fonts (.fon): the FNT strikes in an NE file's RT_FONT resources.
//!
//! Bryce 3D's dialog edit fields are Windows EDIT controls drawn with the stock ANSI_VAR_FONT
//! (Bryce 3D.exe 0x50b1a5: GetStockObject(12), WM_SETFONT), which on Windows is MS Sans Serif,
//! a raster font. Its strikes are read at run time from the user's own sserife.fon.
//!
//! Format (Microsoft "Windows 3.x font file", NE resource table): the NE header at the offset in
//! 0x3c; its resource table at NE + 0x24 (relative): an alignment shift, then type blocks
//! (type id, count, 4 reserved bytes, then count entries of offset, length, flags, id, 4
//! reserved; offsets and lengths in units of 1 << shift) until type 0. RT_FONT is 0x8008. Each
//! FNT: version (0x200 or 0x300), ascent at 74, pixel height at 88, first / last char at 95 / 96,
//! default char at 97; the char table at 118 (version 2: width u16, offset u16) or 148
//! (version 3: width u16, offset u32), one entry per char from first to last. A glyph is stored
//! in columns of 8 pixels: for each column the bytes of every row, the high bit leftmost.

/// One FNT strike.
pub struct Strike {
    pub pix_height: usize,
    pub ascent: usize,
    first: u8,
    last: u8,
    default: u8,
    /// Per char: (width, offset of its bits in `data`).
    table: Vec<(usize, usize)>,
    data: Vec<u8>,
}

fn u16le(d: &[u8], o: usize) -> Option<usize> {
    Some(u16::from_le_bytes([*d.get(o)?, *d.get(o + 1)?]) as usize)
}

fn u32le(d: &[u8], o: usize) -> Option<usize> {
    Some(u32::from_le_bytes([*d.get(o)?, *d.get(o + 1)?, *d.get(o + 2)?, *d.get(o + 3)?]) as usize)
}

impl Strike {
    fn parse(d: &[u8]) -> Option<Strike> {
        let ver = u16le(d, 0)?;
        let (table_at, entry, v3) = match ver {
            0x200 => (118, 4, false),
            0x300 => (148, 6, true),
            _ => return None,
        };
        let (first, last, default) = (*d.get(95)?, *d.get(96)?, *d.get(97)?);
        if last < first {
            return None;
        }
        let mut table = Vec::new();
        for k in 0..=(last - first) as usize {
            let o = table_at + k * entry;
            let w = u16le(d, o)?;
            let off = if v3 { u32le(d, o + 2)? } else { u16le(d, o + 2)? };
            table.push((w, off));
        }
        Some(Strike { pix_height: u16le(d, 88)?, ascent: u16le(d, 74)?, first, last, default, table, data: d.to_vec() })
    }

    fn glyph(&self, c: u8) -> Option<(usize, usize)> {
        let c = if c < self.first || c > self.last { self.default.saturating_add(self.first) } else { c };
        self.table.get((c.checked_sub(self.first)?) as usize).copied()
    }

    /// Advance width of `s` in pixels.
    pub fn width(&self, s: &str) -> i32 {
        s.bytes().map(|c| self.glyph(c).map_or(0, |g| g.0 as i32)).sum()
    }

    /// Whether pixel (x, y) of char c's cell is set.
    fn bit(&self, g: (usize, usize), x: usize, y: usize) -> bool {
        let o = g.1 + (x / 8) * self.pix_height + y;
        self.data.get(o).is_some_and(|b| b & (0x80 >> (x % 8)) != 0)
    }

    /// Draw `s` with its cell's top-left at (x, y), every set pixel in `rgba`, clipped to `clip`
    /// (left, top, right, bottom, exclusive).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, dst: &mut [[u8; 4]], dw: usize, dh: usize, x: i32, y: i32, s: &str, rgba: [u8; 4], clip: [i32; 4]) {
        let mut pen = x;
        for c in s.bytes() {
            let Some(g) = self.glyph(c) else { continue };
            for gy in 0..self.pix_height {
                for gx in 0..g.0 {
                    if !self.bit(g, gx, gy) {
                        continue;
                    }
                    let (px, py) = (pen + gx as i32, y + gy as i32);
                    if px < clip[0].max(0) || py < clip[1].max(0) || px >= clip[2].min(dw as i32) || py >= clip[3].min(dh as i32) {
                        continue;
                    }
                    dst[py as usize * dw + px as usize] = rgba;
                }
            }
            pen += g.0 as i32;
        }
    }
}

/// Every FNT strike in a .fon file.
pub fn load(path: &std::path::Path) -> Vec<Strike> {
    let Ok(d) = std::fs::read(path) else { return Vec::new() };
    parse_fon(&d).unwrap_or_default()
}

fn parse_fon(d: &[u8]) -> Option<Vec<Strike>> {
    let ne = u32le(d, 0x3c)?;
    if d.get(ne..ne + 2)? != b"NE" {
        return None;
    }
    let rt = ne + u16le(d, ne + 0x24)?;
    let shift = u16le(d, rt)?;
    let mut p = rt + 2;
    let mut out = Vec::new();
    loop {
        let ty = u16le(d, p)?;
        if ty == 0 {
            break;
        }
        let n = u16le(d, p + 2)?;
        p += 8;
        for _ in 0..n {
            if ty == 0x8008 {
                let (off, len) = (u16le(d, p)? << shift, u16le(d, p + 2)? << shift);
                if let Some(s) = d.get(off..(off + len).min(d.len())).and_then(Strike::parse) {
                    out.push(s);
                }
            }
            p += 12;
        }
    }
    Some(out)
}

/// MS Sans Serif's strike for ANSI_VAR_FONT: the 13 px (8 point) one, from REBORN_FIELD_FONT or
/// %WINDIR%\Fonts\sserife.fon.
pub fn ms_sans_serif() -> Option<Strike> {
    let path = std::env::var_os("REBORN_FIELD_FONT").map(std::path::PathBuf::from).unwrap_or_else(|| {
        let win = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
        win.join("Fonts").join("sserife.fon")
    });
    let mut v = load(&path);
    v.sort_by_key(|s| s.pix_height);
    let k = v.iter().position(|s| s.pix_height == 13).unwrap_or(0);
    (!v.is_empty()).then(|| v.swap_remove(k))
}
