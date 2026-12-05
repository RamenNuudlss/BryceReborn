//! Materials Lab texture-tray thumbnails (colour, value/alpha, bump), as Bryce 3D draws them.
//!
//! Derived from Bryce 3D.exe (static reading of the disassembly):
//!
//! * 0x5b0b30 (thiscall, `ret 0x14`) renders one row of all three thumbnails:
//!   args (colour image, value image, bump image, row, step); `this` holds the texture
//!   evaluator block at this+0x1d0 (T). Its caller 0x4b32bc..0x4b32ef loops rows with a step
//!   (first a coarse pass, step 4: each sample fills a 4x4 block, 0x5b0c59..0x5b0f01; then
//!   step 1, one sample per pixel, 0x5b0f06..0x5b105b). The final image is the step-1 pass,
//!   which is what this module produces.
//! * Set-up (0x5b0b39..0x5b0be0): T+4 (the texture's output word) |= 2, so the evaluator
//!   always produces a colour; the component bump words (T+0x54/0x164/0x274) and T+0x420 are
//!   rewritten from the components' flag bit 4 (what `Component::bump_on` already models).
//!   N = width of the colour image (navigator +0x18, fild at 0x5b0b74).
//! * Per row (0x5b0c2e..0x5b0c4d): v = 1 - row / N (0x62b6d8 = 1.0), stored to global
//!   0x637500 (`Globals::g500`).
//! * Per pixel (0x5b0f0e..0x5b0f72): u = col / N; point = (u * 0.2, v * 0.2, 0.0)
//!   (0x62b728 = 0.2; z pushed as two zero words); global 0x637358 = |u| (`g358`, fchs when
//!   below 0x62b6a0 = 0.0) and 0x637388 = 1 - |u| (`g388`); then the evaluator 0x5a8170(p, T).
//!   The texture's own mapping (scale / offset / rotation, applied by the renderer's 0x55f440)
//!   is not used.
//! * Bump pixel (0x5b0f7e..0x5b0fe9): when any used component has a bump (flag bit 4),
//!   e = ftol(128 - (n.x - (n.y * -8 + n.z * -5)) * -64) (0x62bc40 = 128, 0x62b740 = -64,
//!   0x62b980 = -8, 0x62bc30 = -5; n = T+0x388/0x390/0x398, the bump vector), clamped to
//!   0..255, grey = 255 - e; with no bump the pixel is 0x7f7f7f. (ftol = truncation, 0x61fba0.)
//! * Colour pixel (0x5b0fef..0x5b1009): T+0x380 (0x00RRGGBB) since T+4 bit 1 is set (else
//!   0x7f7f7f). No dithering, no conversion.
//! * Value pixel (0x5b100f..0x5b1041): grey = ftol(value * 254) & 0xff (0x62b818 = 254.0;
//!   value = T+0x3a0). No clamp: the low byte is kept.

use crate::bnoise::Perm;
use crate::btexture::{Globals, Texture};

/// Thumbnail side in pixels (the tray's thumbnail images).
pub const SIZE: usize = 44;

/// The exe's method is used unless REBORN_OLDTHUMBS is set.
pub fn enabled() -> bool {
    std::env::var_os("REBORN_OLDTHUMBS").is_none()
}

/// ftol (0x61fba0): truncation toward zero, as a 32-bit int.
fn ftol(x: f64) -> i32 {
    if x.is_nan() { i32::MIN } else { x.trunc().clamp(i32::MIN as f64, i32::MAX as f64) as i32 }
}

/// The three 44x44 RGBA thumbnails (colour, value, bump), rows top to bottom.
pub fn tray_thumbnails(tex: &Texture, perm: &Perm) -> [Vec<[u8; 4]>; 3] {
    thumbnails_sized(tex, perm, SIZE)
}

/// As `tray_thumbnails`, for an N x N image.
pub fn thumbnails_sized(tex: &Texture, perm: &Perm, n: usize) -> [Vec<[u8; 4]>; 3] {
    thumbnails_scaled(tex, perm, n, 0.2)
}

/// As `thumbnails_sized`, the point being (u * scale, v * scale, 0).
pub fn thumbnails_scaled(tex: &Texture, perm: &Perm, n: usize, scale: f64) -> [Vec<[u8; 4]>; 3] {
    // 0x5b0b64: the output word gets bit 1 (colour) for the thumbnail evaluation.
    let mut t = tex.clone();
    t.outputs |= 2;
    let has_bump = t.comps[..t.ncomp].iter().any(|c| c.bump_on);
    let mut out = [vec![[0u8, 0, 0, 255]; n * n], vec![[0u8, 0, 0, 255]; n * n], vec![[0u8, 0, 0, 255]; n * n]];
    let nf = n as f64;
    for row in 0..n {
        let v = 1.0 - row as f64 / nf;
        for col in 0..n {
            let u = col as f64 / nf;
            let g = Globals { g358: u.abs(), g500: v, g388: 1.0 - u.abs() };
            let p = [u * scale, v * scale, 0.0];
            let (val, bgr) = t.eval(perm, p, &g);
            let i = row * n + col;
            out[0][i] = [bgr[2], bgr[1], bgr[0], 255];
            let a = (ftol(val * 254.0) & 0xff) as u8;
            out[1][i] = [a, a, a, 255];
            let b = if has_bump {
                let nv = t.bump(perm, p, &g);
                let e = ftol(128.0 - (nv[0] - (nv[1] * -8.0 + nv[2] * -5.0)) * -64.0).clamp(0, 255);
                (255 - e) as u8
            } else {
                0x7f
            };
            out[2][i] = [b, b, b, 255];
        }
    }
    out
}
