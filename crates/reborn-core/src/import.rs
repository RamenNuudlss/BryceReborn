//! File ▸ Import Object: Wavefront OBJ and AutoCAD DXF (3DFACE) meshes, and BMP images for
//! File ▸ Open Image. Imported meshes are centred and scaled to fit a 2-unit box like the
//! objects Bryce creates.

use crate::mesh::{MeshShape, Tri};
use crate::picture::Image;
use glam::{Vec2, Vec3};

const NONE: u32 = u32::MAX;

/// A coordinate; one that is no number ("nan", 1e99) counts 0, or the whole mesh would have no place.
fn number(s: &str) -> Option<f32> {
    s.parse::<f32>().ok().map(|v| if v.is_finite() { v } else { 0.0 })
}

/// Parse a Wavefront OBJ: v / vn / vt and f (polygons are fanned into triangles).
pub fn parse_obj(text: &str) -> Result<MeshShape, String> {
    let (mut v, mut n, mut t, mut tris) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let idx = |s: &str, len: usize| -> Option<u32> {
        let k: i64 = s.parse().ok()?;
        let k = if k < 0 { len as i64 + k } else { k - 1 };
        (0..len as i64).contains(&k).then_some(k as u32)
    };
    for line in text.lines() {
        let mut it = line.split_whitespace();
        let nums = |it: std::str::SplitWhitespace| it.filter_map(number).collect::<Vec<_>>();
        match it.next() {
            Some("v") => {
                let p = nums(it);
                if p.len() >= 3 {
                    v.push(Vec3::new(p[0], p[1], p[2]));
                }
            }
            Some("vn") => {
                let p = nums(it);
                if p.len() >= 3 {
                    n.push(Vec3::new(p[0], p[1], p[2]));
                }
            }
            Some("vt") => {
                let p = nums(it);
                if p.len() >= 2 {
                    t.push(Vec2::new(p[0], p[1]));
                }
            }
            Some("f") => {
                let corners: Vec<(u32, u32, i32)> = it
                    .filter_map(|c| {
                        let mut parts = c.split('/');
                        let vi = idx(parts.next()?, v.len())?;
                        let ti = parts.next().and_then(|s| idx(s, t.len())).map_or(-1, |k| k as i32);
                        let ni = parts.next().and_then(|s| idx(s, n.len())).unwrap_or(NONE);
                        Some((vi, ni, ti))
                    })
                    .collect();
                for k in 1..corners.len().saturating_sub(1) {
                    let (a, b, c) = (corners[0], corners[k], corners[k + 1]);
                    tris.push(Tri { v: [a.0, b.0, c.0], n: [a.1, b.1, c.1], uv: [a.2, b.2, c.2], flat: false, fnorm: None });
                }
            }
            _ => {}
        }
    }
    if tris.is_empty() {
        return Err("no faces in OBJ file".into());
    }
    Ok(normalized(v, n, t, tris))
}

/// Parse an ASCII DXF: every 3DFACE entity (group codes 10-13 / 20-23 / 30-33) becomes one or
/// two triangles. DXF is Z-up; Bryce is Y-up.
pub fn parse_dxf(text: &str) -> Result<MeshShape, String> {
    let lines: Vec<&str> = text.lines().map(|l| l.trim()).collect();
    let (mut v, mut tris) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i + 1 < lines.len() {
        if lines[i] == "0" && lines[i + 1] == "3DFACE" {
            let mut c = [[0f32; 3]; 4];
            let mut j = i + 2;
            while j + 1 < lines.len() && lines[j] != "0" {
                if let (Ok(code), Ok(val)) = (lines[j].parse::<u32>(), number(lines[j + 1]).ok_or(())) {
                    if (10..=13).contains(&code) {
                        c[(code - 10) as usize][0] = val;
                    } else if (20..=23).contains(&code) {
                        c[(code - 20) as usize][1] = val;
                    } else if (30..=33).contains(&code) {
                        c[(code - 30) as usize][2] = val;
                    }
                }
                j += 2;
            }
            let base = v.len() as u32;
            for p in c {
                v.push(Vec3::new(p[0], p[2], -p[1]));
            }
            tris.push(Tri { v: [base, base + 1, base + 2], n: [NONE; 3], uv: [-1; 3], flat: false, fnorm: None });
            if c[3] != c[2] {
                tris.push(Tri { v: [base, base + 2, base + 3], n: [NONE; 3], uv: [-1; 3], flat: false, fnorm: None });
            }
            i = j;
        } else {
            i += 1;
        }
    }
    if tris.is_empty() {
        return Err("no 3DFACE entities in DXF file".into());
    }
    Ok(normalized(v, Vec::new(), Vec::new(), tris))
}

/// Centre on the origin and scale so that the box its record keeps, 1 % wider each way than the
/// vertices', is 4 units along its largest side: the meshes imported into duck, dockworld4, statue
/// and thelight all have a largest side of 3.9215687 in a stored box of 4. REBORN_IMPORT_HALF: the
/// largest side is 2 units, as before.
fn normalized(mut v: Vec<Vec3>, n: Vec<Vec3>, t: Vec<Vec2>, tris: Vec<Tri>) -> MeshShape {
    let (lo, hi) = v.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
    let c = (lo + hi) * 0.5;
    let s = if crate::envflag::flag("REBORN_IMPORT_HALF") { 2.0 } else { 4.0 / 1.02 } / (hi - lo).max_element().max(1e-6);
    for p in &mut v {
        *p = (*p - c) * s;
    }
    MeshShape::new(v, n, t, tris)
}

/// Import by file extension.
pub fn import_mesh(path: &std::path::Path) -> Result<MeshShape, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("obj") => parse_obj(&text),
        Some("dxf") => parse_dxf(&text),
        _ => Err(format!("{}: Bryce Reborn imports .obj and .dxf objects", path.display())),
    }
}

/// Decode an uncompressed Windows BMP (8-bit paletted, 24- or 32-bit).
pub fn decode_bmp(d: &[u8]) -> Option<Image> {
    let u16le = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]) as usize;
    let u32le = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) as usize;
    if d.len() < 54 || &d[..2] != b"BM" {
        return None;
    }
    let off = u32le(10);
    let hsize = u32le(14);
    let w = u32le(18) as i32;
    let hraw = u32le(22) as i32;
    let bpp = u16le(28);
    if u32le(30) != 0 || w <= 0 || hraw == 0 {
        return None;
    }
    let (h, top_down) = (hraw.unsigned_abs() as usize, hraw < 0);
    let w = w as usize;
    let stride = (w * bpp).div_ceil(32) * 4;
    let pal = 14 + hsize;
    // As large as its header says, or nothing: a damaged one could ask for any amount of memory.
    if !matches!(bpp, 8 | 24 | 32) || h.checked_mul(stride).and_then(|n| n.checked_add(off)).is_none_or(|n| n > d.len() + 3) {
        return None;
    }
    let mut px = vec![[0u8, 0, 0, 255]; w * h];
    for y in 0..h {
        let row = off + (if top_down { y } else { h - 1 - y }) * stride;
        for x in 0..w {
            let p = match bpp {
                24 | 32 => {
                    let o = row + x * bpp / 8;
                    [*d.get(o + 2)?, *d.get(o + 1)?, *d.get(o)?, 255]
                }
                8 => {
                    let k = *d.get(row + x)? as usize;
                    let o = pal + k * 4;
                    [*d.get(o + 2)?, *d.get(o + 1)?, *d.get(o)?, 255]
                }
                _ => return None,
            };
            px[y * w + x] = p;
        }
    }
    Some(Image { w, h, px })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_quad_and_dxf_face() {
        let m = parse_obj("v 0 0 0\nv 4 0 0\nv 4 2 0\nv 0 2 0\nf 1 2 3 4\n").unwrap();
        assert_eq!(m.tris.len(), 2);
        let (lo, hi) = m.bounds();
        // 4 units with the 1 % of its stored box on each side (`normalized`).
        assert!((hi.x - lo.x - 4.0 / 1.02).abs() < 1e-5 && (hi.y - lo.y - 2.0 / 1.02).abs() < 1e-5);
        let d = "0\nSECTION\n0\n3DFACE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n1\n21\n0\n31\n0\n12\n1\n22\n1\n32\n0\n13\n1\n23\n1\n33\n0\n0\nEOF\n";
        assert_eq!(parse_dxf(d).unwrap().tris.len(), 1);
    }

    #[test]
    fn bmp_24bit() {
        let mut b = vec![0u8; 54];
        b[..2].copy_from_slice(b"BM");
        b[10] = 54;
        b[14] = 40;
        b[18] = 1;
        b[22] = 1;
        b[26] = 1;
        b[28] = 24;
        b.extend_from_slice(&[10, 20, 30, 0]);
        let i = decode_bmp(&b).unwrap();
        assert_eq!(i.px[0], [30, 20, 10, 255]);
        // A width of 64 K in the header with one pixel behind it.
        (b[20], b[24]) = (1, 1);
        assert!(decode_bmp(&b).is_none());
    }

    #[test]
    fn mesh_with_no_numbers() {
        let m = parse_obj("v nan 0 0\nv 4 inf 0\nv 4 2 1e99\nf 1 2 3\nf 7 8 9\nf 0 1 2\n").unwrap();
        assert!(m.tris.len() == 1 && m.verts.iter().all(|v| v.is_finite()));
        assert!(parse_obj("v 1 2 3\nf").is_err() && parse_dxf("0\n3DFACE\n10").is_ok());
    }
}
