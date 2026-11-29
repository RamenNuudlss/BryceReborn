//! Picture textures: Axiom "rle2" images (C3dCImage records) and CPictTexture placements.
//! The pixels come from the user's own scene files at runtime.

use std::sync::Arc;

/// Decoded image, row-major, RGBA.
#[derive(Clone, Debug)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 4]>,
}

/// Pixel count of an rle2 stream (sum over the four channel planes / 4).
pub fn rle2_pixels(d: &[u8]) -> Option<usize> {
    if d.len() < 0x40 || &d[..4] != b"rle2" {
        return None;
    }
    let (mut o, mut n) = (0x40, 0usize);
    while o < d.len() {
        let k = d[o];
        if k & 0x80 != 0 {
            let k = (k & 0x7f) as usize;
            o += 1 + k;
            n += k;
        } else {
            o += 2;
            n += k as usize;
        }
    }
    (n % 4 == 0).then_some(n / 4)
}

/// Decode an rle2 image (Axiom 0x100744e0): four planes, each RLE coded as
/// n < 0x80: n copies of the next byte, 0x80 | n: n literal bytes. Plane k fills byte 3 - k of each
/// little-endian 0xAARRGGBB dword; afterwards blue and green are stored as offsets from red.
pub fn decode_rle2(d: &[u8], w: usize, h: usize) -> Option<Image> {
    let npix = w * h;
    let mut px = vec![[0u8; 4]; npix];
    let mut o = 0x40;
    for ch in 0..4 {
        let col = 3 - ch;
        let mut i = 0;
        while i < npix {
            let k = *d.get(o)?;
            if k & 0x80 != 0 {
                let k = (k & 0x7f) as usize;
                let src = d.get(o + 1..o + 1 + k)?;
                for (j, &b) in src.iter().enumerate() {
                    if i + j < npix {
                        px[i + j][col] = b;
                    }
                }
                o += 1 + k;
                i += k;
            } else {
                let v = *d.get(o + 1)?;
                for j in 0..k as usize {
                    if i + j < npix {
                        px[i + j][col] = v;
                    }
                }
                o += 2;
                i += k as usize;
            }
        }
    }
    // Bytes (b0 b1 b2 b3) = (B G R A); B and G were stored relative to R.
    let px = px
        .into_iter()
        .map(|[b, g, r, a]| [r, g.wrapping_add(r), b.wrapping_add(r), a])
        .collect();
    Some(Image { w, h, px })
}

/// Image headers ("imge" "iv32", channels, width, row bytes, height) found anywhere in the file.
pub fn image_headers(file: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = file[i..].windows(8).position(|w| w == b"imgeiv32") {
        let at = i + p;
        if at + 24 <= file.len() {
            let be = |o: usize| u32::from_be_bytes([file[o], file[o + 1], file[o + 2], file[o + 3]]) as usize;
            let (w, rb, h) = (be(at + 12), be(at + 16), be(at + 20));
            if w > 0 && h > 0 && rb == w * 4 {
                out.push((w, h));
            }
        }
        i = at + 8;
    }
    out
}

impl Image {
    /// Bilinear sample with wrap-around; (u, v) in image units of [0, 1], v = 0 at the top row.
    pub fn sample(&self, u: f64, v: f64) -> [f32; 4] {
        let x = u.rem_euclid(1.0) * self.w as f64 - 0.5;
        let y = v.rem_euclid(1.0) * self.h as f64 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = ((x - x0) as f32, (y - y0) as f32);
        let at = |xi: f64, yi: f64| {
            let xi = (xi as i64).rem_euclid(self.w as i64) as usize;
            let yi = (yi as i64).rem_euclid(self.h as i64) as usize;
            self.px[yi * self.w + xi]
        };
        let (a, b, c, d) = (at(x0, y0), at(x0 + 1.0, y0), at(x0, y0 + 1.0), at(x0 + 1.0, y0 + 1.0));
        std::array::from_fn(|k| {
            let top = a[k] as f32 * (1.0 - fx) + b[k] as f32 * fx;
            let bot = c[k] as f32 * (1.0 - fx) + d[k] as f32 * fx;
            (top * (1.0 - fy) + bot * fy) / 255.0
        })
    }
}

impl Image {
    /// The renderer's picture lookup (0x5c789a): x = w·u, y = h·(1 − v) (row 0 at the top, so v runs
    /// up the image), truncated to the pixel, wrapped, and blended bilinearly with pixels x + 1 and
    /// y + 1 by the fractions.
    pub fn sample_bryce(&self, u: f64, v: f64) -> [f32; 4] {
        let x = self.w as f64 * u;
        let y = self.h as f64 - self.h as f64 * v;
        let (x0, y0) = (x.trunc(), y.trunc());
        let (fx, fy) = ((x - x0) as f32, (y - y0) as f32);
        let at = |xi: i64, yi: i64| {
            let xi = xi.rem_euclid(self.w as i64) as usize;
            let yi = yi.rem_euclid(self.h as i64) as usize;
            self.px[yi * self.w + xi]
        };
        let (xi, yi) = (x0 as i64, y0 as i64);
        let (a, b, c, d) = (at(xi, yi), at(xi + 1, yi), at(xi, yi + 1), at(xi + 1, yi + 1));
        std::array::from_fn(|k| {
            let top = a[k] as f32 * (1.0 - fx) + b[k] as f32 * fx;
            let bot = c[k] as f32 * (1.0 - fx) + d[k] as f32 * fx;
            (top * (1.0 - fy) + bot * fy) / 255.0
        })
    }
}

impl Image {
    /// The picture's bump pair (0x5c7adc): with a = fourth byte at the looked-up pixel (x, y),
    /// du = (a − a(x + 1, y)) / 255 and dv = (a(x, y + 1) − a) / 255 (y + 1 is one row down, i.e. lower v).
    pub fn bump_bryce(&self, u: f64, v: f64) -> (f64, f64) {
        let x = (self.w as f64 * u).trunc() as i64;
        let y = (self.h as f64 - self.h as f64 * v).trunc() as i64;
        let at = |xi: i64, yi: i64| {
            let xi = xi.rem_euclid(self.w as i64) as usize;
            let yi = yi.rem_euclid(self.h as i64) as usize;
            self.px[yi * self.w + xi][3] as f64
        };
        let a = at(x, y);
        ((a - at(x + 1, y)) / 255.0, (at(x, y + 1) - a) / 255.0)
    }
}

/// CPictTexture: placement (same layout as procedural textures) plus the image pointer at 0x1f8.
pub struct PictTexture {
    pub mapping: crate::btexture::Mapping,
    pub image: Arc<Image>,
}
