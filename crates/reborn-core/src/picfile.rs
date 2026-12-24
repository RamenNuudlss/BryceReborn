//! Picture files besides BMP and PNG that Bryce opens ("All Formats(*.bmp; *.psd; *.tif)", Bryce
//! 3D.exe): TIFF and Photoshop's own, read after their published descriptions (TIFF 6.0; Adobe
//! Photoshop File Formats). A damaged file gives None.

use crate::picture::Image;

/// More than this many pixels is taken for a damaged header.
const MOST: usize = 1 << 28;

fn sized(w: usize, h: usize) -> Option<usize> {
    let n = w.checked_mul(h)?;
    (n > 0 && n <= MOST).then_some(n)
}

/// By what the file begins with.
pub fn decode(d: &[u8]) -> Option<Image> {
    match d.get(..4)? {
        b"II*\0" | b"MM\0*" => tiff(d),
        b"8BPS" => psd(d),
        _ => None,
    }
}

/// PackBits: `n` bytes out of `d`.
fn packbits(d: &[u8], n: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(n.min(MOST));
    let mut i = 0;
    while v.len() < n && i < d.len() {
        let k = d[i] as i8 as i32;
        i += 1;
        if k >= 0 {
            let e = (i + k as usize + 1).min(d.len());
            v.extend_from_slice(&d[i..e]);
            i = e;
        } else if k != -128 {
            let Some(&b) = d.get(i) else { break };
            v.extend(std::iter::repeat_n(b, (1 - k) as usize));
            i += 1;
        }
    }
    v.truncate(n);
    v
}

/// TIFF's LZW: codes from the high bit down, one longer a code early.
fn lzw(d: &[u8], n: usize) -> Vec<u8> {
    let mut v: Vec<u8> = Vec::with_capacity(n.min(MOST));
    // Each entry: where its bytes stand in `v`, and how many.
    let mut table: Vec<(usize, usize)> = Vec::new();
    let (mut at, mut bits) = (0usize, 9usize);
    let mut last: Option<(usize, usize)> = None;
    while v.len() < n && at + bits <= d.len() * 8 {
        let code = (0..bits).fold(0usize, |c, k| c << 1 | (d[(at + k) / 8] >> (7 - (at + k) % 8) & 1) as usize);
        at += bits;
        match code {
            256 => {
                table.clear();
                (bits, last) = (9, None);
                continue;
            }
            257 => break,
            _ => {}
        }
        let here = v.len();
        if code < 256 {
            v.push(code as u8);
        } else if let Some(&(p, l)) = table.get(code - 258) {
            v.extend_from_within(p..p + l);
        } else if let (Some((p, l)), true) = (last, code - 258 == table.len()) {
            v.extend_from_within(p..p + l);
            let b = v[p];
            v.push(b);
        } else {
            break;
        }
        if let Some((p, l)) = last {
            // The one before with the first byte of this one, which follows it in `v`.
            table.push((p, l + 1));
        }
        last = Some((here, v.len() - here));
        bits = match table.len() + 258 + 1 {
            0..=511 => 9,
            512..=1023 => 10,
            1024..=2047 => 11,
            _ => 12,
        };
    }
    v.truncate(n);
    v
}

/// CMYK as Photoshop's files have it (0 = full ink) or TIFF's (255 = full ink).
fn cmyk(c: [u8; 4], full: bool) -> [u8; 3] {
    let v = |x: u8| if full { 255 - x as u32 } else { x as u32 };
    std::array::from_fn(|i| (v(c[i]) * v(c[3]) / 255) as u8)
}

fn tiff(d: &[u8]) -> Option<Image> {
    let le = d[0] == b'I';
    let u16_ = |o: usize| -> Option<usize> { let b = d.get(o..o.checked_add(2)?)?.try_into().ok()?; Some(if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) } as usize) };
    let u32_ = |o: usize| -> Option<usize> { let b = d.get(o..o.checked_add(4)?)?.try_into().ok()?; Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as usize) };
    let dir = u32_(4)?;
    // A tag's whole numbers.
    let tag = |want: usize| -> Option<Vec<usize>> {
        for k in 0..u16_(dir)? {
            let e = dir + 2 + 12 * k;
            if u16_(e)? != want {
                continue;
            }
            let (kind, n) = (u16_(e + 2)?, u32_(e + 4)?);
            let size = match kind { 1 | 2 | 6 | 7 => 1, 3 | 8 => 2, 4 | 9 => 4, _ => return None };
            if n.checked_mul(size)? > d.len() {
                return None;
            }
            let at = if n * size <= 4 { e + 8 } else { u32_(e + 8)? };
            return (0..n).map(|i| match size { 1 => d.get(at + i).map(|b| *b as usize), 2 => u16_(at + 2 * i), _ => u32_(at + 4 * i) }).collect();
        }
        None
    };
    let one = |t: usize, or: usize| tag(t).and_then(|v| v.first().copied()).unwrap_or(or);
    let (w, h) = (one(256, 0), one(257, 0));
    let count = sized(w, h)?;
    let (bits, spp, pack, kind) = (one(258, 1), one(277, 1), one(259, 1), one(262, 1));
    let (planar, predictor) = (one(284, 1) == 2, one(317, 1) == 2);
    if !matches!(bits, 1 | 2 | 4 | 8 | 16) || spp == 0 || spp > 16 {
        return None;
    }
    let inks = match kind { 0 | 1 | 3 => 1, 2 => 3, 5 => 4, _ => return None };
    if spp < inks {
        return None;
    }
    let map = tag(320).unwrap_or_default();
    if kind == 3 && map.len() < 3 << bits {
        return None;
    }
    let tiles = tag(324);
    let (bw, bh) = if tiles.is_some() { (one(322, 0), one(323, 0)) } else { (w, one(278, h).min(h)) };
    sized(bw, bh)?;
    let (from, sizes) = match &tiles { Some(t) => (t.clone(), tag(325)?), None => (tag(273)?, tag(279).unwrap_or_default()) };
    let across = w.div_ceil(bw);
    let each = across * h.div_ceil(bh);
    let in_one = if planar { 1 } else { spp };
    let row = (bw * in_one * bits).div_ceil(8);
    let mut all = vec![0u16; count.checked_mul(spp).filter(|n| *n <= 4 * MOST)?];
    for (b, &at) in from.iter().enumerate() {
        let (plane, k) = if planar { (b / each, b % each) } else { (0, b) };
        if plane >= spp || k >= each {
            break;
        }
        let (x0, y0) = (k % across * bw, k / across * bh);
        let rows = if tiles.is_some() { bh } else { bh.min(h - y0) };
        let size = sizes.get(b).copied().unwrap_or(d.len());
        let src = d.get(at..at.saturating_add(size).min(d.len()))?;
        let mut raw = match pack {
            1 => src.to_vec(),
            5 => lzw(src, row * rows),
            32773 => packbits(src, row * rows),
            _ => return None,
        };
        raw.resize(row * rows, 0);
        for y in 0..rows.min(h - y0) {
            let line = &raw[y * row..(y + 1) * row];
            let mut before = vec![0u16; in_one];
            for x in 0..bw {
                for s in 0..in_one {
                    let i = x * in_one + s;
                    let mut v = match bits {
                        16 if le => u16::from_le_bytes([line[2 * i], line[2 * i + 1]]),
                        16 => u16::from_be_bytes([line[2 * i], line[2 * i + 1]]),
                        8 => line[i] as u16,
                        n => (line[i * n / 8] >> (8 - n - i * n % 8) & ((1 << n) - 1)) as u16,
                    };
                    if predictor {
                        v = v.wrapping_add(before[s]);
                        if bits == 8 {
                            v &= 255;
                        }
                        before[s] = v;
                    }
                    if x0 + x < w {
                        all[((y0 + y) * w + x0 + x) * spp + if planar { plane } else { s }] = v;
                    }
                }
            }
        }
    }
    let level = |v: u16| -> u8 { if bits == 16 { (v >> 8) as u8 } else { (v as u32 * 255 / ((1 << bits) - 1)) as u8 } };
    let px = all.chunks_exact(spp).map(|s| {
        let c = match kind {
            0 => [255 - level(s[0]); 3],
            1 => [level(s[0]); 3],
            2 => [level(s[0]), level(s[1]), level(s[2])],
            3 => std::array::from_fn(|k| (map[(k << bits) + s[0] as usize] >> 8) as u8),
            _ => cmyk([level(s[0]), level(s[1]), level(s[2]), level(s[3])], true),
        };
        [c[0], c[1], c[2], if spp > inks { level(s[inks]) } else { 255 }]
    }).collect();
    Some(Image { w, h, px })
}

/// The picture of all layers together, which every such file ends with.
fn psd(d: &[u8]) -> Option<Image> {
    let u16_ = |o: usize| Some(u16::from_be_bytes(d.get(o..o.checked_add(2)?)?.try_into().ok()?) as usize);
    let u32_ = |o: usize| Some(u32::from_be_bytes(d.get(o..o.checked_add(4)?)?.try_into().ok()?) as usize);
    let (chans, h, w, bits, mode) = (u16_(12)?, u32_(14)?, u32_(18)?, u16_(22)?, u16_(24)?);
    if u16_(4)? != 1 || !matches!(bits, 1 | 8 | 16) || chans == 0 || chans > 56 {
        return None;
    }
    let count = sized(w, h)?;
    // Bitmap, grey, palette, RGB, CMYK, duotone (its grey).
    let inks = match mode { 0 | 1 | 2 | 8 => 1, 3 => 3, 4 => 4, _ => return None };
    if chans < inks {
        return None;
    }
    let mut at = 26usize;
    let palette = d.get(at + 4..(at + 4).checked_add(u32_(at)?)?)?;
    if mode == 2 && palette.len() < 768 {
        return None;
    }
    for _ in 0..3 {
        at = at.checked_add(4)?.checked_add(u32_(at)?)?;
    }
    let (pack, take, row) = (u16_(at)?, chans.min(inks + 1), (w * bits).div_ceil(8));
    at += 2;
    let mut planes: Vec<Vec<u8>> = Vec::with_capacity(take);
    match pack {
        0 => {
            for c in 0..take {
                planes.push(d.get(at + c * row * h..at + (c + 1) * row * h)?.to_vec());
            }
        }
        1 => {
            let mut from = at + 2 * chans * h;
            for c in 0..take {
                let mut p = Vec::with_capacity(row * h);
                for y in 0..h {
                    let n = u16_(at + 2 * (c * h + y))?;
                    let mut l = packbits(d.get(from..from + n)?, row);
                    l.resize(row, 0);
                    p.extend(l);
                    from += n;
                }
                planes.push(p);
            }
        }
        _ => return None,
    }
    let value = |c: usize, i: usize| -> u8 {
        let (x, y) = (i % w, i / w);
        match bits {
            8 => planes[c][i],
            16 => planes[c][y * row + 2 * x],
            // In a bitmap 1 is black.
            _ => if planes[c][y * row + x / 8] >> (7 - x % 8) & 1 == 1 { 0 } else { 255 },
        }
    };
    let px = (0..count).map(|i| {
        let c = match mode {
            3 => [value(0, i), value(1, i), value(2, i)],
            4 => cmyk([value(0, i), value(1, i), value(2, i), value(3, i)], false),
            2 => { let k = value(0, i) as usize; [palette[k], palette[256 + k], palette[512 + k]] }
            _ => [value(0, i); 3],
        };
        [c[0], c[1], c[2], if take > inks { value(inks, i) } else { 255 }]
    }).collect();
    Some(Image { w, h, px })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packbits_of_the_apple_note() {
        let d = [0xfe, 0xaa, 2, 0x80, 0, 0x2a, 0xfd, 0xaa, 3, 0x80, 0, 0x2a, 0x22, 0xf7, 0xaa];
        let mut want = vec![0xaa, 0xaa, 0xaa, 0x80, 0, 0x2a, 0xaa, 0xaa, 0xaa, 0xaa, 0x80, 0, 0x2a, 0x22];
        want.extend([0xaa; 10]);
        assert_eq!(packbits(&d, 24), want);
    }

    #[test]
    fn small_files() {
        // 2 x 1, 24 bits, one strip.
        let mut t = b"II*\0\x08\0\0\0".to_vec();
        let tags = [(256u16, 2u32), (257, 1), (258, 8), (259, 1), (262, 2), (273, 104), (277, 3), (279, 6)];
        t.extend((tags.len() as u16).to_le_bytes());
        for (k, v) in tags {
            t.extend(k.to_le_bytes());
            t.extend(4u16.to_le_bytes());
            t.extend(1u32.to_le_bytes());
            t.extend(v.to_le_bytes());
        }
        t.resize(104, 0);
        t.extend([1, 2, 3, 4, 5, 6]);
        assert_eq!(decode(&t).unwrap().px, [[1, 2, 3, 255], [4, 5, 6, 255]]);
        let mut p = b"8BPS\0\x01\0\0\0\0\0\0\0\x03\0\0\0\x01\0\0\0\x02\0\x08\0\x03".to_vec();
        p.extend([0; 14]);
        p.extend([1, 4, 2, 5, 3, 6]);
        assert_eq!(decode(&p).unwrap().px, [[1, 2, 3, 255], [4, 5, 6, 255]]);
        assert!((0..t.len()).all(|n| { decode(&t[..n]); decode(&p[..n.min(p.len())]); true }));
    }
}
