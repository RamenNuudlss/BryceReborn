//! Bryce 3D procedural noise, reimplemented from observed behaviour and verified value-for-value
//! against the original program.
//!
//! Clean-room rule: Bryce's 256-entry lattice permutation is not part of this source. It is read
//! at runtime from the user's own `Bryce 3D.exe`, where a start-up routine writes it one entry at
//! a time (`mov dword ptr [table + 4*i], imm32`).

use std::path::Path;

/// Scale applied to raw 0..255 lattice values (Bryce stores the truncated decimal, not 1/255).
const K255: f64 = 0.003921568627;
/// Domain-warp constants used by noise type 10.
const WARP_K: f64 = 0.001953125;
const WARP_CY: f64 = -125.37;
const WARP_CX: f64 = -205.55;

/// Lattice permutation (values 0..=255, all distinct).
#[derive(Clone)]
pub struct Perm(pub [i32; 256]);

impl Perm {
    /// Locate the permutation initialiser in a Bryce 3D executable image (raw file bytes): 256
    /// consecutive `C7 05 <addr> <imm32>` stores to ascending, 4-byte-spaced addresses whose
    /// values form a permutation of 0..=255.
    /// Locate the permutation initialiser in a Bryce 3D executable (raw file bytes): a run of
    /// `C7 05 <addr> <imm32>` stores filling 256 consecutive dwords with a permutation of 0..=255
    /// (other instructions may be interleaved).
    pub fn from_exe_bytes(bytes: &[u8]) -> Option<Perm> {
        let rd = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
        let is_store = |o: usize| o + 10 <= bytes.len() && bytes[o] == 0xc7 && bytes[o + 1] == 0x05;
        let mut i = 0;
        while i + 10 * 64 <= bytes.len() {
            // A candidate start: eight back-to-back stores to ascending dwords.
            if (0..8).all(|k| is_store(i + 10 * k) && rd(i + 10 * k + 2) == rd(i + 2).wrapping_add(4 * k as u32)) {
                let base = rd(i + 2);
                let mut p = [-1i32; 256];
                let end = (i + 16 * 1024).min(bytes.len().saturating_sub(10));
                let mut o = i;
                while o < end {
                    if is_store(o) {
                        let slot = rd(o + 2).wrapping_sub(base);
                        if slot % 4 == 0 && slot / 4 < 256 && rd(o + 6) < 256 {
                            p[(slot / 4) as usize] = rd(o + 6) as i32;
                            o += 10;
                            continue;
                        }
                    }
                    o += 1;
                }
                let mut seen = [false; 256];
                if p.iter().all(|&v| v >= 0) {
                    p.iter().for_each(|&v| seen[v as usize] = true);
                    if seen.iter().all(|&s| s) {
                        return Some(Perm(p));
                    }
                }
                i += 80;
                continue;
            }
            i += 1;
        }
        None
    }

    pub fn from_exe(path: &Path) -> Option<Perm> {
        Perm::from_exe_bytes(&std::fs::read(path).ok()?)
    }

    /// Find `Bryce 3D.exe` from HOODOO_BRYCE (file or folder) or a few customary locations.
    pub fn locate() -> Option<Perm> {
        let mut cands: Vec<std::path::PathBuf> = Vec::new();
        if let Some(p) = std::env::var_os("HOODOO_BRYCE") {
            let p = std::path::PathBuf::from(p);
            cands.push(p.join("Bryce 3D.exe"));
            cands.push(p);
        }
        for d in ["C:\\Program Files\\Bryce3D", "C:\\Program Files (x86)\\Bryce3D", "C:\\Bryce3D", "D:\\untitledBryce3drecomp\\Bryce3D"] {
            cands.push(std::path::PathBuf::from(d).join("Bryce 3D.exe"));
        }
        cands.iter().filter(|p| p.is_file()).find_map(|p| Perm::from_exe(p))
    }

    #[inline]
    fn p(&self, i: i32) -> i32 {
        self.0[(i & 255) as usize]
    }
    #[inline]
    fn a(&self, i: i32) -> i32 {
        self.p(i) + (i >> 8)
    }
}

/// Bryce's float-to-int: truncation toward zero, then one less for negative inputs.
#[inline]
fn floor_i(x: f64) -> i32 {
    let t = x as i32;
    if x < 0.0 { t - 1 } else { t }
}

#[inline]
fn smooth(f: f64) -> f64 {
    -((2.0 * f - 3.0) * f * f)
}

/// Value noise on Bryce's lattice; `smoothstep` selects type 6 (true) or type 5 (false).
/// Returns raw 0..255 (callers scale by K255).
fn value_raw(pm: &Perm, x: f64, y: f64, z: f64, mode: i32, smoothstep: bool) -> f64 {
    let s = |f: f64| if smoothstep { smooth(f) } else { f };
    let ix = floor_i(x);
    let sx = s(x - ix as f64);
    let lx = |u: i32, v: i32| (v - u) as f64 * sx + u as f64;
    if mode == 0 {
        return lx(pm.p(pm.a(ix)), pm.p(pm.a(ix + 1)));
    }
    let iy = floor_i(y);
    let sy = s(y - iy as f64);
    if mode == 1 {
        let (a0, a1) = (pm.a(ix) + iy, pm.a(ix + 1) + iy);
        let a = lx(pm.p(a0), pm.p(a1));
        let b = lx(pm.p(a0 + 1), pm.p(a1 + 1));
        return (b - a) * sy + a;
    }
    if mode != 2 {
        return 0.0;
    }
    let iz = floor_i(z);
    let sz = s(z - iz as f64);
    let (ax0, ax1) = (pm.a(ix), pm.a(ix + 1));
    let b00 = pm.p(ax0 + iy) + (iy >> 8) + iz;
    let b10 = pm.p(ax1 + iy) + (iy >> 8) + iz;
    let b01 = pm.p(ax0 + iy + 1) + ((iy + 1) >> 8) + iz;
    let b11 = pm.p(ax1 + iy + 1) + ((iy + 1) >> 8) + iz;
    let ly = |u: f64, v: f64| (v - u) * sy + u;
    let z0 = ly(lx(pm.p(b00), pm.p(b10)), lx(pm.p(b01), pm.p(b11)));
    let z1 = ly(lx(pm.p(b00 + 1), pm.p(b10 + 1)), lx(pm.p(b01 + 1), pm.p(b11 + 1)));
    (z1 - z0) * sz + z0
}

/// Two-pass domain warp used by type 10.
fn warp(pm: &Perm, x: f64, y: f64, a: f64, b: f64) -> (f64, f64) {
    let kb = b * WARP_K;
    let x = x + value_raw(pm, x * a, y * a, 0.0, 1, true) * kb;
    let y = y + value_raw(pm, (y - WARP_CY) * a, (x - WARP_CX) * a, 0.0, 1, true) * kb;
    (x, y)
}

/// Square-wave cell of noise type 2 (period 2*pi; integer arithmetic as in the original).
fn cell(v: f64) -> i32 {
    let q = (v * 512.0) as i32;
    let m = if q >= 0 { q % 3217 } else { 3216 - (-q) % 3217 };
    (m < 1608) as i32
}

/// 1D lattice noise with truncation-based lattice (0..255), as used by type 16.
fn n1raw(pm: &Perm, x: f64) -> f64 {
    let i = x as i32;
    let f = x - i as f64;
    let a = pm.p(pm.a(i)) as f64;
    let b = pm.p(pm.a(i + 1)) as f64;
    a + (b - a) * smooth(f)
}

fn floor_div_i(v: f64) -> i32 {
    let t = v as i32;
    if v < 0.0 { t - 1 } else { t }
}

/// Position inside a cell of size `n` (p <= 0 maps into (0, n]).
fn cell_local(p: f64, n: f64) -> f64 {
    if p > 0.0 {
        p - floor_div_i(p / n) as f64 * n
    } else {
        let t = -p;
        n - (t - floor_div_i(t / n) as f64 * n)
    }
}

/// Cellular spot helper: exp(-d * 9.5 / (N/2)) to the hashed feature point of the cell.
fn cellular(pm: &Perm, x: f64, y: f64, z: f64, mode: i32, n: i32) -> f64 {
    let (hn, qn) = (n / 2, n / 4);
    let nf = n as f64;
    let off = |h: i32| (h % hn + qn) as f64;
    let d = match mode {
        2 => {
            let (lx, ly, lz) = (cell_local(x, nf), cell_local(y, nf), cell_local(z, nf));
            let (ix, iy, iz) = (floor_div_i(x / nf), floor_div_i(y / nf), floor_div_i(z / nf));
            let a = pm.a(ix) + iy;
            let b = pm.p(a) + (iy >> 8) + iz;
            let h = pm.p(b);
            let h2 = pm.p(iz + h + 1);
            let h3 = pm.p(h2 + 1);
            let (dx, dy, dz) = (lx - off(h), ly - off(h2), lz - off(h3));
            (dx * dx + dy * dy + dz * dz).sqrt()
        }
        1 => {
            let (lx, ly) = (cell_local(x, nf), cell_local(y, nf));
            let (ix, iy) = (floor_div_i(x / nf), floor_div_i(y / nf));
            let h = pm.p(pm.a(ix) + iy);
            let h2 = pm.p(h + 1);
            let (dx, dy) = (lx - off(h), ly - off(h2));
            (dx * dx + dy * dy).sqrt()
        }
        0 => {
            let lx = cell_local(x, nf);
            let h = pm.p(pm.a(floor_div_i(x / nf)));
            (lx - off(h)).abs()
        }
        _ => return 0.0,
    };
    (-(d * (9.5 / hn as f64))).exp()
}

/// Is a noise type implemented (verified) here?
pub fn supported(t: u32) -> bool {
    matches!(t, 0 | 1 | 2 | 5 | 6 | 10 | 11 | 16 | 25 | 26)
}

/// Evaluate Bryce noise type `t` at (x, y, z) with dimension mode 0 (1D), 1 (2D) or 2 (3D).
pub fn noise(pm: &Perm, t: u32, x: f64, y: f64, z: f64, mode: i32) -> f64 {
    match t {
        1 => {
            let s = |v: f64| 1.0 - v.sin();
            match mode {
                0 => s(x) * 0.5,
                1 => s(y) * s(x) * 0.25,
                2 => s(y) * s(x) * s(z) * 0.125,
                _ => 0.0,
            }
        }
        2 => match mode {
            0 => cell(x) as f64,
            1 | 2 => {
                let k = cell(x) + cell(y) + if mode == 2 { cell(z) } else { 0 };
                if k & 1 == 1 { 0.0 } else { 1.0 }
            }
            _ => 0.0,
        },
        5 => value_raw(pm, x, y, z, mode, false) * K255,
        6 | 26 => value_raw(pm, x, y, z, mode, true) * K255,
        10 => {
            let (u1, v1) = warp(pm, 0.5 * x - (-0.866025) * y, 0.5 * y - 0.866025 * x, 1.2, 2.0);
            let r1 = value_raw(pm, u1, v1, z, mode, true) * K255 * 0.33333333335;
            let (u2, v2) = warp(pm, 0.17675 * x - 0.17675 * y, -0.17675 * x - 0.17675 * y, 1.2, 3.0);
            let r2 = value_raw(pm, v2, u2, z * 0.25, mode, true) * K255 * -0.66666666667;
            r1 - r2
        }
        11 => {
            let (x, y, z) = (x * 2.5, y * 2.5, z * 2.5);
            let r = cellular(pm, x, y, z, mode, 20) + cellular(pm, x - -210.31, y - 210.35, z - -210.37, mode, 20);
            if r > 1.0 { 1.0 } else { r }
        }
        16 => {
            let a = x * 0.5;
            let m = match mode {
                0 => n1raw(pm, x),
                1 | 2 => {
                    let (b, c) = (y * 0.866025, y * -0.866025);
                    let mut m = n1raw(pm, x).min(n1raw(pm, a - c)).min(n1raw(pm, a - b));
                    if mode == 2 {
                        let zc = z * 0.5;
                        m = m.min(n1raw(pm, z)).min(n1raw(pm, zc - c)).min(n1raw(pm, zc + c));
                    }
                    m
                }
                _ => return 0.0,
            };
            let v = m * 0.01176470586;
            1.0 - (-(v * v)).exp()
        }
        25 => {
            let r = match mode {
                0 => x.abs(),
                1 => (x * x + y * y).sqrt(),
                2 => (x * x + y * y + z * z).sqrt(),
                _ => return 0.0,
            };
            r.clamp(0.0, 1.0)
        }
        _ => 0.0,
    }
}

/// Bryce octave accumulators (the digit above the octave count in a component's noise word).
/// `buf` is scaled/rotated in place exactly like the original, which matters for turbulence.
pub fn accumulate(pm: &Perm, t: u32, buf: &mut [f64; 3], mode: i32, n: u32, acc: u32) -> Option<f64> {
    let nz = |b: &[f64; 3]| noise(pm, t, b[0], b[1], b[2], mode);
    let mut r = nz(buf);
    match acc {
        0 | 1 => {
            if n == 0 {
                return Some(r);
            }
            let gain = if acc == 0 { 2.0 } else { 1.8 };
            let (mut amp, mut wsum) = (1.0, 1.0);
            for _ in 0..n {
                buf.iter_mut().for_each(|v| *v *= 0.5);
                amp *= gain;
                r += nz(buf) * amp;
                wsum += amp;
            }
            Some(r / wsum)
        }
        5 | 6 => {
            let s = if acc == 6 { 0.75 } else { 0.65 };
            if acc == 5 && n == 0 {
                return Some(r);
            }
            let (mut amp, mut wsum) = (1.0, 1.0);
            for _ in 0..n {
                let (x, y, z) = (buf[0], buf[1], buf[2]);
                buf[0] = ((425.0 - x * -0.984) - y * 0.173) * s;
                buf[1] = ((x * 0.173 - y * -0.984) - -733.0) * s;
                buf[2] = (z - -523.0) * s;
                let v = nz(buf);
                if acc == 6 {
                    if !(v > r) {
                        r = v;
                    }
                } else {
                    amp *= 1.8;
                    r += v * amp;
                    wsum += amp;
                }
            }
            Some(if acc == 6 { r } else { r / wsum })
        }
        3 => {
            if n == 0 {
                return Some(r);
            }
            let mut amp = 1.0;
            for _ in 0..n {
                let (x, y, z) = (buf[0], buf[1], buf[2]);
                buf[0] = (425.0 - x * -0.656) - y * 0.11533333333;
                buf[1] = (y * 0.656 - x * -0.11533333333) - -733.0;
                buf[2] = 523.0 - z * -0.6666;
                amp *= 1.5;
                let v = nz(buf) * amp;
                if r < v {
                    r = v;
                }
            }
            Some(r / amp)
        }
        _ => None,
    }
}

/// Octave accumulation (Bryce accumulators 0 and 1): each octave halves the frequency and
/// multiplies its weight by `gain` (2.0 or 1.8); the sum is normalised by the total weight.
pub fn octaves(pm: &Perm, t: u32, mut x: f64, mut y: f64, mut z: f64, mode: i32, n: u32, gain: f64) -> f64 {
    let mut r = noise(pm, t, x, y, z, mode);
    if n == 0 {
        return r;
    }
    let (mut amp, mut wsum) = (1.0, 1.0);
    for _ in 0..n {
        x *= 0.5;
        y *= 0.5;
        z *= 0.5;
        amp *= gain;
        r += noise(pm, t, x, y, z, mode) * amp;
        wsum += amp;
    }
    r / wsum
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ground-truth vectors produced by running the original routines in an emulator
    /// (tools/noise_vectors.py). Skipped when the user's Bryce install or vectors are absent.
    #[test]
    fn matches_original() {
        let (Some(pm), Ok(v)) = (Perm::locate(), std::env::var("HOODOO_NOISE_VECTORS")) else { return };
        let text = std::fs::read_to_string(v).unwrap();
        let mut worst = 0f64;
        for l in text.lines() {
            let f: Vec<&str> = l.split_whitespace().collect();
            let num = |i: usize| f[i].parse::<f64>().unwrap();
            let (got, want) = match f[0] {
                "n" => (noise(&pm, f[1].parse().unwrap(), num(3), num(4), num(5), f[2].parse().unwrap()), num(6)),
                "o" => {
                    let gain = if f[1] == "0" { 2.0 } else { 1.8 };
                    (octaves(&pm, f[2].parse().unwrap(), num(5), num(6), num(7), f[3].parse().unwrap(), f[4].parse().unwrap(), gain), num(8))
                }
                _ => continue,
            };
            worst = worst.max((got - want).abs());
        }
        eprintln!("bnoise: {} vectors, max error {worst:e}", text.lines().count());
        assert!(worst < 1e-9, "max error {worst}");
    }
}
