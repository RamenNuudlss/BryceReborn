//! Value-driven widgets of the Sky & Fog palette (Data/skyfogpalette.dat): the "cloud freq & amp"
//! graph and the "sun light control" ball, reproduced from Bryce 3D.exe (see
//! docs/re-notes/ui-blit.md, section "Sky & Fog palette widgets").
//!
//! Both are pure functions returning RGBA pixels for the element's rect (row-major, `w * h`).
//! Alpha 255 where Bryce writes the element image, 0 where it leaves it alone (the palette
//! background shows through there).

use crate::bnoise::Perm;
use crate::btexture::{Globals, Texture};

/// REBORN_NOSKYWIDGETS turns the reproduced widgets off (Import::sky_widgets stays None).
pub fn enabled() -> bool {
    std::env::var_os("REBORN_NOSKYWIDGETS").is_none()
}

/// What the two widgets read from a scene (Import::sky_widgets).
#[derive(Clone)]
pub struct SkyWidgetInputs {
    /// C3dBaseSky record 272 (cloud level, memory +0x168), 328 (amplitude, +0x1a0) and
    /// 336 (frequency, +0x1a8), f64.
    pub level: f64,
    pub amp: f64,
    pub freq: f64,
    /// The sky's high cloud texture (memory sky +0x5a8; found by its name "high cloud texture").
    pub cloud_tex: Option<std::sync::Arc<Texture>>,
    pub perm: Option<std::sync::Arc<Perm>>,
    /// C3dSunLight record 860 (memory +0xb80): the sun vector, f64.
    pub sun_vector: [f64; 3],
    /// C3dSunLight record 836 (memory +0xb68): the sun colour, f32 0..1.
    pub sun_color: [f32; 3],
}

/// Integer palette values the loader 0x449380 derives from the sky record (memory sky
/// = [[0x635018]+0x76c]; f64 arithmetic, `ftol` = truncation toward zero, 0x61fba0):
/// * 0x635188 = ftol(0.5 - ((level*1024 - 5000) * 6.25e-6) * -100)        (0x4496da..0x4496fe)
/// * 0x635194 = ftol(0.5 - (amp * 0.2) * -500)                               (0x449738..0x449758)
/// * 0x635190 = ftol(0.5 - (freq * 0.5) * -200)                              (0x44975c..0x449774)
/// Returns (0x635188, 0x635190 freq, 0x635194 amp).
pub fn cloud_ints(level: f64, amp: f64, freq: f64) -> (i32, i32, i32) {
    let h = (0.5 - ((level * 1024.0 - 5000.0) * 6.25e-6) * -100.0) as i32;
    let a = (0.5 - (amp * 0.2) * -500.0) as i32;
    let f = (0.5 - (freq * 0.5) * -200.0) as i32;
    (h, f, a)
}

const TEAL: [u8; 4] = [0x00, 0x4e, 0x58, 255]; // CImage::SetIVs(0x00004e58), 0x447fde
const LIGHT: [u8; 4] = [0xae, 0x73, 0x5a, 255]; // CImVector::Set(0, 0xae, 0x73, 0x5a), 0x447eff
const DARK: [u8; 4] = [0x57, 0x39, 0x25, 255]; // CImVector::Set(0, 0x57, 0x39, 0x25), 0x447f14

/// "cloud freq & amp" (Bryce 3D.exe 0x447EF0). Builds a 2w x 2h image filled with teal; for
/// x = -half..=half (half = (w/2)*2) evaluates the high cloud texture at
/// (x/half * freq*0.005*2, h188*0.01*160000 + 30000, 107) (0x5a8170, value T+0x3a0), turns it
/// into y = clamp(((2v - 1) * amp*0.002*5 + 1) * 0.5, 0, 1) and fills column x + half (clamped to
/// 2w-1) from row r = ftol(2h - y*2h) (clamped to 2h-1) down with the light brown, with one dark
/// pixel at r-1 when r != 0. Axiom's CImage::Resample filter 0 (0x10064750 -> 0x10076f40 ->
/// 0x10076bd0, exact 2:1) then keeps the even pixels: out(x, y) = big(2x, 2y). Fully opaque.
pub fn cloud_graph(inp: &SkyWidgetInputs, w: usize, h: usize) -> Vec<[u8; 4]> {
    let (h188, freq, amp) = cloud_ints(inp.level, inp.amp, inp.freq);
    let value = |p: [f64; 3]| -> f64 {
        match (&inp.cloud_tex, &inp.perm) {
            (Some(t), Some(pm)) => t.eval(pm, p, &Globals::default()).0,
            _ => 0.5,
        }
    };
    cloud_graph_with(h188, freq, amp, value, w, h)
}

/// cloud_graph with the integer palette values and the texture value function given.
pub fn cloud_graph_with(h188: i32, freq: i32, amp: i32, value: impl Fn([f64; 3]) -> f64, w: usize, h: usize) -> Vec<[u8; 4]> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let (bw, bh) = (2 * w, 2 * h);
    let mut big = vec![TEAL; bw * bh];
    // Rect (top 0, left 0, bottom h, right w): [esp+0x10] = ((right-left)/2)*2, [esp+0x14] = 2*(bottom-top),
    // [esp+0x28] = 2*bottom (0x447f5c..0x447fac).
    let half = ((w as i32) / 2) * 2;
    let two_h = (2 * h) as f64;
    let p1 = h188 as f64 * 0.01 * 160000.0 - -30000.0;
    let fk = freq as f64 * 0.005 * 2.0;
    let ak = amp as f64 * 0.002 * 5.0;
    let (maxx, maxy) = (bw as u32 - 1, bh as u32 - 1);
    let mut col = 0u32;
    for x in -half..=half {
        let p0 = x as f64 / half as f64 * fk;
        let v = value([p0, p1, 107.0]);
        let mut y = ((v + v - 1.0) * ak - -1.0) * 0.5;
        if y < 0.0 {
            y = 0.0;
        } else if y > 1.0 {
            y = 1.0;
        }
        let r = (two_h - y * two_h) as i32 as u32; // 0x4480e9..0x4480f4
        let c = col.min(maxx) as usize;
        let mut r = r.min(maxy);
        if r != 0 {
            big[(r - 1) as usize * bw + c] = DARK;
        }
        loop {
            big[r as usize * bw + c] = LIGHT;
            if r >= maxy {
                break;
            }
            r += 1;
        }
        col += 1;
    }
    let mut out = vec![[0u8; 4]; w * h];
    for yy in 0..h {
        for xx in 0..w {
            out[yy * w + xx] = big[2 * yy * bw + 2 * xx];
        }
    }
    out
}

fn isqrt(n: u32) -> u32 {
    // Axiom CMath::isqrt_(n, 0) 0x1003A1D0: bit-by-bit restoring square root = floor(sqrt(n)).
    let (mut rem, mut root, mut v) = (0u64, 0u64, n as u64);
    for _ in 0..16 {
        rem = (rem << 2) | (v >> 30);
        v = (v << 2) & 0xffff_ffff;
        root <<= 1;
        let t = (root << 1) | 1;
        if rem >= t {
            rem -= t;
            root += 1;
        }
    }
    root as u32
}

/// "sun light control" ball (Bryce 3D.exe 0x4484F0 set-up, 0x4485F0 colour ramps, 0x4488D0
/// draw), transcribed to integer-exact arithmetic and checked against the original routines run
/// in an emulator (identical words for 30 sun vectors / colours / widths 8..61) and against both
/// captures (0 differing pixels). `w` must be the element width (the radius is w/2; the ball is
/// centred on (w/2 - 1, w/2 - 1)). Pixels Bryce does not write get alpha 0.
pub fn sun_ball(sun_vector: [f64; 3], sun_color: [f32; 3], w: usize, h: usize) -> Vec<[u8; 4]> {
    let mut out = vec![[0u8; 4]; w * h];
    let words = sun_ball_words(sun_vector, sun_color, w, h);
    for (o, v) in out.iter_mut().zip(words) {
        if let Some(v) = v {
            *o = [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255];
        }
    }
    out
}

/// The drawn 0x00RRGGBB words (None = untouched), pitch = w.
pub fn sun_ball_words(sun_vector: [f64; 3], sun_color: [f32; 3], w: usize, h: usize) -> Vec<Option<u32>> {
    // The control object's words from this+0x138 to this+0x1a00: sqrt table at 0x138 (1024),
    // ramp A at 0x1138 (lit side), ramp B at 0x1584 (shadow side). Indices are clamped to 0x10e,
    // so A reaches 0x1570 and B 0x19bc; B beyond 0x1980 is never filled by Bryce (zero here, the
    // emulator's value; never reached in tests: the largest B index seen is 247).
    let mut mem = vec![0u32; (0x1a00 - 0x138) / 4];
    let at = |o: usize| (o - 0x138) / 4;
    let ww = w as i32;
    let r = ww >> 1; // 0x44852b: radius = width >> 1 (this+0x120)
    let mut pix: Vec<Option<u32>> = vec![None; w * h];
    if r == 0 {
        return pix;
    }
    // 0x4484F0
    let step = 0x40000 / r; // this+0x124
    let th = ((r - 2) << 20) / r; // this+0x12c
    let k128 = 0x40000 / (0x100000 - th); // this+0x128
    for i in 0..1024usize {
        mem[at(0x138 + 4 * i)] = isqrt(0xffdc0u32.wrapping_sub((i as u32) << 10));
    }
    // 0x4485F0: sun colour packed by the loader (0x449ca4..0x449cf7, ftol(c*255)), each channel
    // clamped to 0x20..0xe8.
    let c8 = |v: f32| (v as f64 * 255.0) as i32 as u8 as u32; // byte of the ftol result
    let cl = |v: u32| if v.wrapping_sub(0x20) <= 0xc8 { v } else if v < 0x20 { 0x20 } else { 0xe8 };
    let (cr, cg, cb) = (cl(c8(sun_color[0])), cl(c8(sun_color[1])), cl(c8(sun_color[2])));
    for i in 0..256u32 {
        let f = (i as f64 * 0.6666666666666666) as u32; // 0x622568
        let a = ((f * cr >> 8) & 255) << 16 | ((f * cg >> 8) & 255) << 8 | ((f * cb >> 8) & 255);
        let g = (f * 0x40 >> 8) & 255; // CImVector::Set(0, 0x40, 0x40, 0x40)
        mem[at(0x1138 + 4 * i as usize)] = a;
        mem[at(0x1584 + 4 * i as usize)] = g << 16 | g << 8 | g;
    }
    let toward_white = |v: u32, s: u32| -> u32 {
        let mut o = 0;
        for sh in [16, 8, 0] {
            let ch = (v >> sh) & 255;
            o |= ((ch + (((255 - ch) * s) >> 8)) & 255) << sh;
        }
        o
    };
    for k in 0..16usize {
        // 0x4487aa: A[256 + k] = A[255] toward white by (k*256)/16
        mem[at(0x1538 + 4 * k)] = toward_white(mem[at(0x1534)], ((k as u32) * 0x100) >> 4);
    }
    for k in 0..12usize {
        // 0x448835: B[244 + k] = B[255] (re-read each step) toward white by (k*256)/12
        mem[at(0x1954 + 4 * k)] = toward_white(mem[at(0x1980)], ((k as u32) * 0x100) / 12);
    }
    let kk = 0x400 - (r >> 10);
    let kk = (kk * kk) >> 10;
    let kk = (kk * kk) >> 10;
    let k134 = (0x600 - mem[at(0x138 + 4 * (1024 - kk) as usize)] as i32) << 6; // 0x4485ab..0x4485de
    // 0x4488D0: light from the sun vector (0x448260: ftol(x*100), ftol(z*100)).
    let ix = (sun_vector[0] * 100.0) as i32;
    let iz = (sun_vector[2] * 100.0) as i32;
    let f001 = 0.01f32 as f64; // 0x622510 (f32)
    let ax = ((ix.wrapping_mul(r - 8)) as f64 * f001) as i32;
    let az = ((iz.wrapping_mul(r - 8)) as f64 * f001) as i32;
    let mut lx = ((ax << 10) as f64 / r as f64) as i32;
    let mut lz = ((az << 10) as f64 / r as f64) as i32;
    let n = lx.wrapping_mul(lx).wrapping_add(lz.wrapping_mul(lz));
    if n > 0xffdc0 {
        let q = isqrt(n as u32) as i32;
        lx = (lx * 1000) / q;
        lz = (lz * 1000) / q;
    }
    let e = 0xffdc0 - lz * lz - lx * lx;
    let s = isqrt(e as u32) as i32;
    let rz = s.wrapping_mul(lz) >> 9;
    let rx = s.wrapping_mul(lx) >> 9;
    let mut d0 = (e >> 9) - 0x400;
    if sun_vector[1] < 0.0 {
        d0 = -d0;
    }
    let len = (w * h) as isize;
    let pitch = ww as isize;
    let look = |mem: &Vec<u32>, v: i32| -> u32 {
        if v < 0 {
            let k = (v.wrapping_neg() >> 12).min(0x10e);
            mem[at((0x1584 + 4 * k) as usize)]
        } else {
            mem[at((0x1138 + 4 * (v >> 12).min(0x10e)) as usize)]
        }
    };
    let dark = |v: u32, s: i32| -> u32 {
        let mut o = 0;
        for sh in [16, 8, 0] {
            let ch = (v >> sh) & 255;
            o |= ((ch as u8).wrapping_add(((ch as i32).wrapping_mul(s).wrapping_neg() as u32 >> 8) as u8) as u32) << sh;
        }
        o
    };
    let put = |pix: &mut Vec<Option<u32>>, i: isize, v: u32| {
        if i >= 0 && i < len {
            pix[i as usize] = Some(v);
        }
    };
    let rm = r as isize - 1;
    for j in (0..r).rev() {
        let m = (r - j) as isize;
        let jj = j as isize;
        let y = j.wrapping_mul(step) >> 8;
        let d = rx.wrapping_mul(y);
        let c = rz.wrapping_mul(y);
        let (mut pal, mut par) = ((m - 1) * pitch + rm, (m - 1) * pitch + rm);
        let (mut pbl, mut pbr) = ((m - 1 + 2 * jj) * pitch + rm, (m - 1 + 2 * jj) * pitch + rm);
        let (mut pc, mut pc2) = (rm * pitch + m - 1, rm * pitch + m - 1);
        let (mut pd, mut pd2) = (rm * pitch + m - 1 + 2 * jj, rm * pitch + m - 1 + 2 * jj);
        for i in 0..=j {
            let x = i.wrapping_mul(step) >> 8;
            let r2 = x * x + y * y;
            if r2 > 0x100000 {
                break;
            }
            let b = rz.wrapping_mul(x);
            let a = rx.wrapping_mul(x);
            let zt = (mem[at(0x138 + 4 * (r2 >> 10) as usize)] as i32).wrapping_mul(d0).wrapping_add(k134);
            put(&mut pix, pal, look(&mem, zt.wrapping_sub(a).wrapping_add(c)));
            pal -= 1;
            put(&mut pix, par, look(&mem, zt.wrapping_add(a).wrapping_add(c)));
            par += 1;
            put(&mut pix, pbl, look(&mem, zt.wrapping_sub(a).wrapping_sub(c)));
            pbl -= 1;
            put(&mut pix, pbr, look(&mem, zt.wrapping_add(a).wrapping_sub(c)));
            pbr += 1;
            put(&mut pix, pc, look(&mem, zt.wrapping_add(b).wrapping_sub(d)));
            put(&mut pix, pc2, look(&mem, zt.wrapping_sub(b).wrapping_sub(d)));
            put(&mut pix, pd, look(&mem, zt.wrapping_add(b).wrapping_add(d)));
            put(&mut pix, pd2, look(&mem, zt.wrapping_sub(b).wrapping_add(d)));
            if r2 > th {
                // Rim (0x448e8d..0x44916f): darken the eight pixels by (r2 - th)*k128 >> 10 / 256.
                let sd = (r2 - th).wrapping_mul(k128) >> 10;
                for q in [pal + 1, par - 1, pc, pd, pc2, pd2, pbl + 1, pbr - 1] {
                    if q >= 0 && q < len {
                        let old = pix[q as usize].unwrap_or(0);
                        pix[q as usize] = Some(dark(old, sd));
                    }
                }
            }
            pc -= pitch;
            pc2 += pitch;
            pd -= pitch;
            pd2 += pitch;
        }
    }
    pix
}
