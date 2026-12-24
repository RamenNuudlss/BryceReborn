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

/// The same picture as the original stores it: every one of the 17 different pictures of the sample
/// scenes comes out byte for byte. Runs of 3 to 126 equal bytes, literal stretches up to 125.
pub fn encode_rle2(i: &Image) -> Vec<u8> {
    let mut d = vec![0u8; 0x40];
    d[..4].copy_from_slice(b"rle2");
    // Planes: alpha, red, green less red, blue less red.
    let planes: [fn(&[u8; 4]) -> u8; 4] = [|p| p[3], |p| p[0], |p| p[1].wrapping_sub(p[0]), |p| p[2].wrapping_sub(p[0])];
    for f in planes {
        let b: Vec<u8> = i.px.iter().map(f).collect();
        let (mut at, mut from) = (0, 0);
        let flush = |d: &mut Vec<u8>, from: usize, to: usize| {
            for c in b[from..to].chunks(125) {
                d.push(0x80 | c.len() as u8);
                d.extend_from_slice(c);
            }
        };
        while at < b.len() {
            let n = b[at..].iter().take(126).take_while(|v| **v == b[at]).count();
            if n >= 3 {
                flush(&mut d, from, at);
                d.extend([n as u8, b[at]]);
                at += n;
                from = at;
            } else {
                at += 1;
            }
        }
        flush(&mut d, from, at);
    }
    d
}

/// The block after a picture's: its size.
pub fn size_block(w: usize, h: usize) -> Vec<u8> {
    let mut d = b"imgeiv32".to_vec();
    for v in [4, w, 4 * w, h, 0, 0, 0, 0, w, h, 0, 0, 0, 0, 0, 0, 0, 0] {
        d.extend((v as u32).to_be_bytes());
    }
    d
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
        if crate::envflag::flag("REBORN_PICTFLOAT") {
            return self.sample_bryce_float(u, v);
        }
        // 0x5c789a..0x5c7a64 and the texel blend 0x5c76f0: x = w u and y = h - h v are truncated toward
        // zero (ftol); the fractions x - trunc(x), y - trunc(y) are negative for negative coordinates; an
        // index i < 0 wraps to n - (-i mod n) - 1, the neighbour is that index + 1 (wrapped); the blend of
        // two texels returns the first when the fraction is <= 0, the second when it is >= 1, and else
        // a + trunc((b - a) f) per byte, first along x for both rows, then along y on those bytes.
        // gdb on materials1's ball (workdata/mixnear.sh, pictprobe.sh): at (u, v) = (1.09304, 1.48069) on
        // the 180 x 180 picture (x 16.747, y -86.52) the colour is (155, 154, 87, 146)/255, texels (16, 93)
        // = (153, 153, 79, 144) and (17, 93) = (156, 155, 91, 148) blended by 0.747, with no share of row
        // 94; at (1.02244, 1.44144) it is texel (4, 100) = (168, 166, 83, 157). REBORN_PICTFLOAT restores
        // the floating bilinear blend with Euclidean wrapping.
        let (x, y) = (self.w as f64 * u, self.h as f64 - self.h as f64 * v);
        let (x0, y0) = (x.trunc(), y.trunc());
        let (fx, fy) = (x - x0, y - y0);
        let (xi, yi) = (Self::wrap_bryce(x0 as i64, self.w), Self::wrap_bryce(y0 as i64, self.h));
        let (x1, y1) = ((xi + 1) % self.w, (yi + 1) % self.h);
        // The lower row's columns come from the wrapped x + 1 by "dec, wrap; inc, wrap" (0x5c797c..
        // 0x5c79df): normally x and x + 1 again, but when x + 1 wrapped to 0 the decrement gives -1, which
        // the negative wrap turns into w - 2, so the lower row reads columns w - 2 and w - 1. gdb on
        // arrangingobjectscompleted's blanket (workdata/chanspec.sh with FILT, 160 x 160 stripes: column
        // 159 (3, 124, 201, 96), column 0 white): at x 159.394, y 381.53 the colour is (50, 148, 211) and
        // the value 0.4941, a white share of 0.186 = 0.394 x (1 - 0.53); at x 159.973, y 381.549 (114,
        // 182, 225), 0.6510: 0.44 = 0.973 x (1 - 0.549). REBORN_PICTLOWERX reads x and x + 1 there too.
        let (x2, x3) = if crate::envflag::flag("REBORN_PICTLOWERX") {
            (xi, x1)
        } else {
            let x2 = Self::wrap_bryce(x1 as i64 - 1, self.w);
            (x2, (x2 + 1) % self.w)
        };
        let at = |xi: usize, yi: usize| self.px[yi * self.w + xi];
        let lerp = |a: [u8; 4], b: [u8; 4], f: f64| -> [u8; 4] {
            if f <= 0.0 {
                a
            } else if f >= 1.0 {
                b
            } else {
                std::array::from_fn(|k| (a[k] as i32 + ((b[k] as i32 - a[k] as i32) as f64 * f) as i32) as u8)
            }
        };
        let top = lerp(at(xi, yi), at(x1, yi), fx);
        let bot = lerp(at(x2, y1), at(x3, y1), fx);
        let c = lerp(top, bot, fy);
        std::array::from_fn(|k| c[k] as f32 / 255.0)
    }

    /// Bryce's wrap of a truncated texel index (0x5c78f1..0x5c7926): i mod n, or n - (-i mod n) - 1 below 0.
    pub fn wrap_bryce(i: i64, n: usize) -> usize {
        let n = n as i64;
        (if i >= 0 { i % n } else { n - ((-i) % n) - 1 }) as usize
    }

    fn sample_bryce_float(&self, u: f64, v: f64) -> [f32; 4] {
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
        if crate::envflag::flag("REBORN_PICTFLOAT") {
            let at = |xi: i64, yi: i64| {
                let xi = xi.rem_euclid(self.w as i64) as usize;
                let yi = yi.rem_euclid(self.h as i64) as usize;
                self.px[yi * self.w + xi][3] as f64
            };
            let a = at(x, y);
            return ((a - at(x + 1, y)) / 255.0, (at(x, y + 1) - a) / 255.0);
        }
        // The same wrapped texels as the lookup (pointers [esp+0x14], [esp+0x18] and ebx at 0x5c7adc).
        let (xi, yi) = (Self::wrap_bryce(x, self.w), Self::wrap_bryce(y, self.h));
        let at = |xi: usize, yi: usize| self.px[yi * self.w + xi][3] as f64;
        let a = at(xi, yi);
        let x1 = (xi + 1) % self.w;
        let x2 = if crate::envflag::flag("REBORN_PICTLOWERX") { xi } else { Self::wrap_bryce(x1 as i64 - 1, self.w) };
        ((a - at(x1, yi)) / 255.0, (at(x2, (yi + 1) % self.h) - a) / 255.0)
    }
}

/// CPictTexture: placement (same layout as procedural textures) plus the image pointer at 0x1f8.
#[derive(Clone, Debug)]
pub struct PictTexture {
    pub mapping: crate::btexture::Mapping,
    pub image: Arc<Image>,
    /// The record's name (the picture's), and the record itself; empty when made here.
    pub name: String,
    pub raw: Vec<u8>,
    pub home: crate::btexture::Home,
}
