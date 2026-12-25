//! Bryce 3D procedural noise, reimplemented from observed behaviour and verified value-for-value
//! against the original program.
//!
//! Clean-room rule: Bryce's 256-entry lattice permutation is not part of this source. It is read
//! at runtime from the user's own `Bryce 3D.exe`, where a start-up routine writes it one entry at
//! a time (`mov dword ptr [table + 4*i], imm32`).

use std::path::Path;

/// Scale applied to raw 0..255 lattice values (Bryce stores the truncated decimal, not 1/255).
const K255: f64 = 0.003921568627;
/// The sine of 60 degrees and a third, as noise types 3 and 13 have them.
const SIN60: f64 = 0.866025;
const THIRD: f64 = 0.3333333333;
/// Domain-warp constants used by noise type 10.
const WARP_K: f64 = 0.001953125;
const WARP_CY: f64 = -125.37;
const WARP_CX: f64 = -205.55;

/// Bryce's runtime noise data: the lattice permutation (values 0..=255, all distinct) and the
/// six ripple centres used by noise type 17 (x, y and z arrays).
#[derive(Clone)]
pub struct Perm(pub [i32; 256], pub [[f64; 6]; 3]);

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
                        // The ripple-centre doubles are stored by the same routine, 0x240 bytes
                        // below the permutation: x[6], y[6], z[6].
                        let cbase = base.wrapping_sub(0x240);
                        let mut words = [None::<u32>; 36];
                        let mut o = i;
                        while o < end {
                            if is_store(o) {
                                let a = rd(o + 2).wrapping_sub(cbase);
                                if a % 4 == 0 && a / 4 < 36 {
                                    words[(a / 4) as usize] = Some(rd(o + 6));
                                }
                            }
                            o += 1;
                        }
                        let mut c = [[0.0; 6]; 3];
                        for (k, v) in c.iter_mut().flatten().enumerate() {
                            let (lo, hi) = (words[2 * k].unwrap_or(0) as u64, words[2 * k + 1].unwrap_or(0) as u64);
                            *v = f64::from_bits(hi << 32 | lo);
                        }
                        return Some(Perm(p, c));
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

    /// Find `Bryce 3D.exe` from REBORN_BRYCE (file or folder) or a few customary locations.
    /// The install's lattice table, located once.
    pub fn shared() -> Option<&'static Perm> {
        static P: std::sync::OnceLock<Option<Perm>> = std::sync::OnceLock::new();
        P.get_or_init(Perm::locate).as_ref()
    }

    pub fn locate() -> Option<Perm> {
        let mut cands: Vec<std::path::PathBuf> = Vec::new();
        if let Some(p) = std::env::var_os("REBORN_BRYCE") {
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

/// Sparse 1D lattice (Bryce's type 21 helper): lattice values only at multiples of `step`
/// (4 or 8), smoothstep between neighbours; truncation toward zero as Bryce's _ftol.
fn sparse1(pm: &Perm, u: f64, mask: i32) -> f64 {
    let i = u as i32;
    let f = u - i as f64;
    let s = -((2.0 * f - 3.0) * f * f);
    let at = |k: i32| if k & mask == 0 { pm.p(pm.a(k)) as f64 } else { 0.0 };
    let (a, b) = (at(i), at(i + 1));
    a + (b - a) * s
}

/// Noise type 21 (Bryce 0x5ab0d0): ridges from sparse lattice lines warped by value noise.
fn noise21(pm: &Perm, x: f64, y: f64, z: f64, mode: i32) -> f64 {
    let n6 = |a: f64, b: f64, c: f64, m: i32| value_raw(pm, a, b, c, m, true) * K255;
    let n1 = n6(x * 0.5, z * 0.5, y * 0.5, 1);
    let r = n1 + 8.0 * n6(z * 0.1, x * 0.1, y * 0.1, 2);
    let s = n1 + 7.0 * n6(x * 0.1, z * 0.1, y * 0.1 + 12.7, 2);
    let mut v = sparse1(pm, s + y * 0.5, 3).max(sparse1(pm, r + y * 0.5 + 2.5, 7));
    if mode > 0 {
        v = v.max(sparse1(pm, x * 0.5 + s, 3));
    }
    if mode == 2 {
        v = v.max(sparse1(pm, z * 0.5 + r, 3));
    }
    let t = (255.0 - v) * 0.01568627451;
    let g = 1.0 - (-(t * t)).exp();
    let h = g - 0.2 * n6(x, y, z, 2);
    let hv = sparse1(pm, (r + x) * 0.2, 3);
    (h - n6(x * 0.75, z * 0.75, y * 0.75, 2) * hv * K255).max(0.0)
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
/// Vortex cell of noise type 8 (Bryce 0x5aea80): each `n`-sized cell holds one vortex at a hashed
/// centre, as large as fits in the cell. A point inside it is turned about the centre by
/// `k`·u⁴ radians (u = 1 at the centre, 0 at the rim); the displacement is added to `off[0..2]`.
fn swirl_cell(pm: &Perm, x: f64, y: f64, n: i32, k: i32, off: &mut [f64; 3]) {
    let (hn, qn) = (n / 2, n / 4);
    let nf = n as f64;
    let (lx, ly) = (cell_local(x, nf), cell_local(y, nf));
    let (ix, iy) = (floor_div_i(x / nf), floor_div_i(y / nf));
    let h = pm.p(pm.a(ix) + iy);
    let (ox, oy) = (h % hn + qn, pm.p(h + 1) % hn + qn);
    let (dx, dy) = (lx - ox as f64, ly - oy as f64);
    // Vortex radius: cell half-size minus the centre's distance from the cell's middle, truncated
    // to an integer (_ftol). Never below 11 for the sizes used, so the division is safe.
    let (ex, ey) = (hn - ox, hn - oy);
    let rad = (hn as f64 - ((ex * ex + ey * ey) as f64).sqrt()) as i32 as f64;
    let d = (dx * dx + dy * dy).sqrt();
    if d > rad {
        return;
    }
    let u = (rad - d) / rad;
    let u = u * u;
    let a = u * u * k as f64;
    let (c, s) = (a.cos(), a.sin());
    off[0] += c * dx - s * dy - dx;
    off[1] += s * dx + dy * c - dy;
}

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

/// Blocky cell noise (type 4): unscaled lattice hash, no interpolation.
fn cell_noise(pm: &Perm, x: f64, y: f64, z: f64, mode: i32) -> f64 {
    const KA: f64 = 0.31830988618;
    const KB: f64 = -0.31830988618;
    match mode {
        0 => {
            let ix = (x * KA) as i32;
            pm.p(pm.a(ix)) as f64 * K255
        }
        1 => {
            let (ix, iy) = ((x * KA) as i32, (y * KB) as i32);
            pm.p(pm.p(ix) - iy + (ix >> 8)) as f64 * K255
        }
        2 => {
            let (ix, iy, iz) = ((x * KA) as i32, (y * KA) as i32, (z * KB) as i32);
            let h = pm.p(pm.a(ix) + iy);
            pm.p(h - iz + (iy >> 8)) as f64 * K255
        }
        _ => 0.0,
    }
}

/// Triangle wave of period 2*pi, 0..1 (types 7 and 19).
fn tri(v: f64) -> f64 {
    const TWO_PI: f64 = 6.2831853072;
    const INV: f64 = 0.15915494309137826;
    let w = if v > 0.0 {
        v - floor_div_i(v * INV) as f64 * TWO_PI
    } else {
        let t = -v;
        TWO_PI - (t - floor_div_i(t * INV) as f64 * TWO_PI)
    };
    let u = w * 0.31830988618;
    if w > 3.141592653589763 { 2.0 - u } else { u }
}

fn fold(f: f64) -> f64 {
    if f > 0.5 { 1.0 - f } else { f }
}

/// Recursive tile-edge distance (types 24 and 17 helper).
fn tiles(pm: &Perm, x: f64, y: f64, z: f64, mode: i32, depth: i32) -> f64 {
    let ix = floor_div_i(x);
    let fx = fold(x - ix as f64);
    if mode == 0 {
        if pm.p(pm.a(ix)) > 128 && depth < 3 {
            return tiles(pm, x + x, y + y, z + z, 0, depth + 1);
        }
        return fx;
    }
    let iy = floor_div_i(y);
    if mode == 1 {
        if pm.p(pm.a(ix) + iy) > 128 && depth < 3 {
            return tiles(pm, x + x, y + y, z + z, 1, depth + 1);
        }
        let fy = fold(y - iy as f64);
        return if fx < fy { fx } else { fy };
    }
    let iz = floor_div_i(z);
    if pm.p(pm.p(pm.a(ix) + iy) + (iy >> 8) + iz) > 128 && depth < 3 {
        return tiles(pm, x + x, y + y, z + z, 2, depth + 1);
    }
    let (fy, fz) = (fold(y - iy as f64), fold(z - iz as f64));
    let m = if fx < fy { fx } else { fy };
    if m < fz { m } else { fz }
}

fn frac_fold(v: f64) -> f64 {
    let f = v - -0.5;
    let f = f - floor_div_i(f) as f64;
    if f > 0.5 { 1.0 - f } else { f }
}

/// Leopard spot helper (type 23): jittered cells, every other cell empty, soft round spots.
fn spots(pm: &Perm, x: f64, y: f64, z: f64, mode: i32) -> f64 {
    let (h, d2) = match mode {
        2 => {
            let (ix, iy, iz) = (floor_div_i(x * 0.5), floor_div_i(y * 0.5), floor_div_i(z * 0.5));
            let (a, b) = (iz ^ ix, ix ^ iy);
            let off = pm.p(42i32.wrapping_mul(b).wrapping_sub(107i32.wrapping_mul(a))) as f64 * 0.00390625;
            let (x, y, z) = (x - off, y - off, z - off);
            let (jx, jy, jz) = (floor_div_i(x), floor_div_i(y), floor_div_i(z));
            if (jx | jy | jz) & 1 != 0 {
                return 0.0;
            }
            let h = pm.p(pm.p(pm.a(jx) + jy) + (jy >> 8) + jz);
            let (fx, fy, fz) = (frac_fold(x), frac_fold(y), frac_fold(z));
            (h, (fz * fz + fy * fy + fx * fx) * 4.0)
        }
        1 => {
            let (ix, iy) = (floor_div_i(x * 0.5), floor_div_i(y * 0.5));
            let off = pm.p(42i32.wrapping_mul(iy ^ ix)) as f64 * 0.00390625;
            let (x, y) = (x - off, y - off);
            let (jx, jy) = (floor_div_i(x), floor_div_i(y));
            if (jx | jy) & 1 != 0 {
                return 0.0;
            }
            let h = pm.p(pm.a(jx) + jy);
            let (fx, fy) = (frac_fold(x), frac_fold(y));
            (h, (fy * fy + fx * fx) * 4.0)
        }
        0 => {
            let ix = floor_div_i(x * 0.5);
            let x = x - pm.p(pm.a(ix)) as f64 * 0.00390625;
            let jx = floor_div_i(x);
            if jx & 1 != 0 {
                return 0.0;
            }
            let fx = frac_fold(x);
            (pm.p(pm.a(jx)), fx * fx * 4.0)
        }
        _ => return 0.0,
    };
    let s = 0.5 - h as f64 * -0.001953125;
    if !(d2 < 1.0) {
        return 0.0;
    }
    let mut r = (1.0 - d2).sqrt();
    if r < 0.5 {
        r *= r - -0.5;
    }
    r * s
}

/// Two-stage swirl of the point by value-noise angles (type 23).
fn swirl(pm: &Perm, x: f64, y: f64, z: f64) -> (f64, f64, f64) {
    const TWO_PI: f64 = 6.2831853072;
    let a = value_raw(pm, x * 0.125, y * 0.125, z * 0.125, 2, true) * K255 * TWO_PI;
    let (x, y) = (x + a.cos(), y - a.sin());
    let b = value_raw(pm, x * 0.06, y * 0.06, z * 0.06, 2, true) * K255 * TWO_PI;
    (x + b.cos(), y - b.sin(), z)
}

fn c01(t: f64) -> f64 {
    if t < 0.0 {
        0.0
    } else if t > 1.0 {
        1.0
    } else {
        t
    }
}

/// Is a noise type implemented (verified) here?
pub fn supported(t: u32) -> bool {
    t <= 26 && !(matches!(t, 3 | 13) && (crate::envflag::flag("REBORN_TEX_APPROX") || crate::envflag::flag("REBORN_NOISE_NOTRI")))
}

/// Evaluate Bryce noise type `t` at (x, y, z) with dimension mode 0 (1D), 1 (2D) or 2 (3D).
pub fn noise(pm: &Perm, t: u32, x: f64, y: f64, z: f64, mode: i32) -> f64 {
    // Debug: REBORN_NOISEDEBUG lists every noise call (to compare with workdata/texnoise.py).
    static DBG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *DBG.get_or_init(|| crate::envflag::flag("REBORN_NOISEDEBUG")) {
        eprintln!("noise{t} mode {mode} p {x:.6} {y:.6} {z:.6}");
    }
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
        // Bryce 0x5aabd0: stripes half a wave wide along three directions 60 degrees apart, the
        // cells where one or all three are up: a tiling of triangles (Basic textures' second
        // "Basic Sin", flat before; real/tx9 s12). REBORN_NOISE_NOTRI: 0, as before.
        3 if !crate::envflag::flag("REBORN_NOISE_NOTRI") => {
            let up = |v: f64| {
                const TURN: f64 = 6.2831853072;
                let part = |v: f64| {
                    let t = v * 0.159_154_943_091_378_26;
                    v - (t as i32 - (t < 0.0) as i32) as f64 * TURN
                };
                let w = if v > 0.0 { part(v) } else { TURN - part(-v) };
                (w < std::f64::consts::PI) as i32
            };
            if mode == 0 {
                return up(x) as f64;
            }
            let h = x * 0.5;
            ((up(h + y * SIN60) + up(h - y * SIN60) + up(x)) & 1) as f64
        }
        4 => cell_noise(pm, x, y, z, mode),
        // Bryce 0x5aaed0: type 4's hashed stripes along the same three directions, averaged.
        13 if !crate::envflag::flag("REBORN_NOISE_NOTRI") => {
            let at = |v: f64| cell_noise(pm, v, 0.0, 0.0, 0);
            if mode == 0 {
                return at(x);
            }
            let h = x * 0.5;
            (at(x) + at(h + y * SIN60) + at(h - y * SIN60)) * THIRD
        }
        21 => noise21(pm, x, y, z, mode),
        22 => {
            // Bryce 0x5ae810: two value noises blended by a third (in 2D / 3D after two warps on
            // axes turned 60 degrees).
            let n6 = |a: f64, b: f64, c: f64| value_raw(pm, a, b, c, mode, true) * K255;
            if mode == 0 {
                let n1 = n6(x, y, z);
                let n2 = n6(77.33 + 1.2 * x, y, z);
                return n1 + n6(177.66 + 0.075 * x, y, z) * (n2 - n1);
            }
            if !(1..=2).contains(&mode) {
                return 0.0;
            }
            let (a, b, c) = ((0.5 * x + 0.866025 * y) * 0.0333, (-0.866025 * x + 0.5 * y) * 0.0333, z * 0.0333);
            let w1 = (n6(a, b, c) + 1.0) * 0.5;
            let w2 = (n6(a + 123.15, b + 123.15, c + 123.15) + 2.0) * 0.5;
            let n3 = n6(x * w2, y * w2, z * w2);
            let n4 = n6((0.5 * x - 0.866025 * y) * w1, (0.866025 * x + 0.5 * y) * w1, z * w1);
            let n5 = n6((0.5 * x + 0.866025 * y) * 0.33, (0.5 * x - 0.866025 * y) * 0.33, z * 0.33);
            n3 + n5 * (n4 - n3)
        }
        14 => {
            // Bryce 0x5ab5d0: the smallest 1D lattice value over the active axes, through a bell.
            let v = match mode {
                0 => n1raw(pm, x),
                1 => n1raw(pm, x).min(n1raw(pm, y)),
                2 => n1raw(pm, x).min(n1raw(pm, y)).min(n1raw(pm, z)),
                _ => return 0.0,
            } * 0.01176470586;
            1.0 - (-(v * v)).exp()
        }
        18 => {
            // Bryce 0x5ad120: two value noises (the second on axes turned 120 degrees) summed,
            // scaled by 12 and read through a 1D lattice.
            let n6 = |a: f64, b: f64, c: f64| value_raw(pm, a, b, c, mode, true) * K255;
            let v = (n6(x, y, z) + n6(-0.25 * x + 0.433018 * y, -0.25 * y - 0.433018 * x, z)) * 12.0;
            let i = v as i32;
            let f = v - i as f64;
            let (a, b) = (pm.p(pm.a(i)) as f64, pm.p(pm.a(i + 1)) as f64);
            ((a + (b - a) * smooth(f)) * K255).clamp(0.0, 1.0)
        }
        7 => {
            const K: f64 = -0.03137254902;
            let s = match mode {
                0 => x - n1raw(pm, x) * K,
                1 => (x - (n1raw(pm, x) + n1raw(pm, y)) * K) + y,
                2 => ((x - (n1raw(pm, x) + n1raw(pm, y) + n1raw(pm, z)) * K) + y) + z,
                _ => return 0.0,
            };
            tri(s)
        }
        9 => {
            let v = |a: f64, b: f64, c: f64| value_raw(pm, a, b, c, mode, true) * K255;
            let mut r = v(2.0 * x, 2.0 * y, 2.0 * z) * 0.06666666667;
            r -= v(0.5 * x - (-0.866025) * y, 0.5 * y - 0.866025 * x, z) * -0.13333333333;
            r -= v(x * -0.25 - y * -0.433, y * -0.25 - x * 0.433, z * 0.5) * -0.26666666667;
            r -= v(x * -0.17675 - y * 0.17675, x * 0.17675 - y * 0.17675, z * 0.25) * -0.53333333333;
            r
        }
        12 => {
            let (mut a, mut b, mut c) = ((x - -1.0) * 0.5, (y - -1.0) * 0.5, (z - -1.0) * 0.5);
            for th in [0.1, 0.6, 0.9] {
                if !(cell_noise(pm, a, b, c, mode) > th) {
                    break;
                }
                a += a;
                b += b;
                c += c;
            }
            let r = match mode {
                0 => a.sin(),
                1 => a.sin() * b.sin(),
                2 => a.sin() * c.sin() * b.sin(),
                _ => return 0.0,
            };
            r.abs()
        }
        15 => {
            let v = |a: f64, b: f64, c: f64| value_raw(pm, a, b, c, mode, true) * K255;
            let a = v(x * 0.25, y * 0.25, z * 0.25);
            let b = v(x, y, z);
            let mut s = c01(b * 0.4 - a * -1.5 - 0.5);
            s = smooth(smooth(smooth(s)));
            s = ((s - 0.5) * 2.3).abs();
            smooth(smooth(c01(s)))
        }
        17 => {
            let [cx, cy, cz] = &pm.1;
            let (mut s, mut amp, mut f) = (0.0, 0.2, 0.7);
            for k in 0..6 {
                let d = match mode {
                    0 => ((x - cx[k]) * (x - cx[k])).sqrt(),
                    1 => {
                        let (dx, dy) = (x - cx[k], y - cy[k]);
                        (dx * dx + dy * dy).sqrt()
                    }
                    2 => {
                        let (dx, dy, dz) = (x - cx[k], y - cy[k], z - cz[k]);
                        (dx * dx + dy * dy + dz * dz).sqrt()
                    }
                    _ => return 0.0,
                };
                s += ((d * f).sin() - -1.0) * amp;
                f *= 1.4285714285714286;
                amp *= 0.7;
            }
            if s > 1.0 { 1.0 } else { s }
        }
        19 => match mode {
            0 => tri(x),
            1 => tri(x) * tri(y),
            2 => tri(x) * tri(y) * tri(z),
            _ => 0.0,
        },
        20 => {
            let v = |a: f64, b: f64, c: f64| value_raw(pm, a, b, c, mode, true) * K255;
            let a = v(x * 0.25, y * 0.25, z * 0.25) * 1.5;
            let b = v(x, y, z) * -0.5;
            smooth(smooth(smooth(c01(a - b - 0.5))))
        }
        23 => {
            let s = |ox: f64, oy: f64, oz: f64| {
                let (a, b, c) = swirl(pm, x - ox, y - oy, z - oz);
                spots(pm, a, b, c, mode)
            };
            let mut r = s(0.0, 0.0, 0.0);
            let mut take = |v: f64| {
                if r < v {
                    r = v;
                }
            };
            take(s(-9.0, -120.0, -332.0));
            if mode >= 2 {
                take(s(-822.5, -821.5, -441.0));
                take(s(-321.5, -555.5, -842.5));
            }
            r
        }
        24 => tiles(pm, 0.5 - x * -0.25, 0.5 - y * -0.25, 0.875 - z * -0.25, mode, 1) * 2.0,
        25 => {
            let r = match mode {
                0 => x.abs(),
                1 => (x * x + y * y).sqrt(),
                2 => (x * x + y * y + z * z).sqrt(),
                _ => return 0.0,
            };
            r.clamp(0.0, 1.0)
        }
        8 => {
            // Bryce 0x5aed40: the point is pushed around by vortex cells of several sizes
            // (0x5aea80), then read through noise type 9 (0x5acfb0); in 1D through two 1D
            // lattice reads of the displaced y.
            let mut off = [0.0f64; 3];
            if mode == 0 {
                for (n, k) in [(80, 8), (170, 6), (280, 7), (120, -9)] {
                    swirl_cell(pm, x, y, n, k, &mut off);
                }
                let v = y + off[1];
                return (n1raw(pm, v * 0.5) - n1raw(pm, v * 0.25) * -2.0) * 0.00130718954248366;
            }
            let mut y = y;
            if mode == 2 {
                // A twist of (x, z) about the y axis by 0.2·r + 2 radians, a fifth of it added,
                // then three vortex layers in the (z, y + 40) plane. Bryce adds their first
                // component to the x displacement (off[0]), as here.
                let a = (x * x + z * z).sqrt() * 0.2 - -2.0;
                let (c, s) = (a.cos(), a.sin());
                off[0] -= (c * x - s * z) * -0.2;
                off[2] -= (s * x + z * c) * -0.2;
                y -= -40.0;
                for (n, k) in [(80, 8), (170, 6), (120, 9)] {
                    swirl_cell(pm, z, y, n, k, &mut off);
                }
                // Bryce shifts y in the caller's buffer and shifts it back: keep the round trip.
                y -= 40.0;
            }
            for (n, k) in [(80, 8), (170, 6), (280, 7), (120, -9), (320, 12)] {
                swirl_cell(pm, x, y, n, k, &mut off);
            }
            noise(pm, 9, x + off[0], y + off[1], z + off[2], mode)
        }
        // Noise type 0 is the constant 0.5: Bryce's evaluator on a memory dump (workdata/texhook.py) hands
        // the colour map of eteggs' Bizarr26 second component (type 0, filter 9, bias 0.21789883) the value
        // 0.10895 = bias × 0.5 at every point, and the texture's colours (89, 98, 106), (94, 103, 111), (96,
        // 105, 112) follow from it; with 0 ours were (108, 119, 128), (113, 124, 133), (114, 126, 135).
        // REBORN_NOISE0ZERO keeps 0.
        0 if !crate::envflag::flag("REBORN_NOISE0ZERO") => 0.5,
        _ => 0.0,
    }
}

/// Bryce octave accumulators (the digit above the octave count in a component's noise word).
/// `buf` is scaled/rotated in place exactly like the original, which matters for turbulence.
pub fn accumulate(pm: &Perm, t: u32, buf: &mut [f64; 3], mode: i32, n: u32, acc: u32) -> Option<f64> {
    // 4, 5, 6 and 11 go through a copy of the point (0x5af8b0, 0x5af750, 0x5af520, 0x5b0280), as 9 and
    // 10 do: what reads it afterwards (the next axis of a turbulence, blend mode 14, colour mode 7) has
    // it as it was ("jupiter21", real/txd s24). REBORN_ACC_MOVES: left where the last octave was, as before.
    if matches!(acc, 4 | 5 | 6 | 11) && !crate::envflag::flag("REBORN_ACC_MOVES") {
        let mut own = *buf;
        return accumulate_in(pm, t, &mut own, mode, n, acc);
    }
    accumulate_in(pm, t, buf, mode, n, acc)
}

fn accumulate_in(pm: &Perm, t: u32, buf: &mut [f64; 3], mode: i32, n: u32, acc: u32) -> Option<f64> {
    let nz = |b: &[f64; 3]| noise(pm, t, b[0], b[1], b[2], mode);
    let mut r = if matches!(acc, 4 | 9 | 10 | 11) { 0.0 } else { nz(buf) };
    match acc {
        0 | 1 | 2 => {
            if n == 0 {
                return Some(r);
            }
            let gain = [2.0, 1.8, 1.5][acc as usize];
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
        4 => {
            // Multifractal: each octave term = noise * (previous term + 0.1) * 0.65^k.
            // The original evaluates (and discards) the unscaled point first.
            let first = nz(buf);
            if n == 0 {
                return Some(first);
            }
            let mut s = 0.5;
            for _ in 2..n {
                s *= 0.5;
            }
            buf.iter_mut().for_each(|v| *v *= s);
            let mut prev = nz(buf);
            r = prev;
            let (mut k, mut wsum) = (1.0, 1.0);
            for _ in 0..n {
                let (x, y) = (buf[0], buf[1]);
                buf[0] = (x * 0.9396 - y * 0.342) * 2.0;
                buf[1] = (y * 0.9396 - x * -0.342) * 2.0;
                buf[2] *= 2.0;
                k *= 0.65;
                let t = nz(buf) * (prev - -0.1) * k;
                prev = t;
                r += t;
                wsum += k;
            }
            Some(r / wsum)
        }
        8 => {
            // 0x5afa60: how much the noise changes over a step of 0.15 along the diagonal, times the
            // octave count and 8, at most 1; octaves as accumulator 1, the shifted point halved by itself.
            let k = (n + 8) as f64;
            let mut q = buf.map(|v| v - -0.15);
            let edge = |a: f64, q: &[f64; 3]| ((a - nz(q)) * k).abs().min(1.0);
            r = edge(r, &q);
            if n == 0 {
                return Some(r);
            }
            let (mut amp, mut wsum) = (1.0, 1.0);
            for _ in 0..n {
                buf.iter_mut().for_each(|v| *v *= 0.5);
                q.iter_mut().for_each(|v| *v *= 0.5);
                amp *= 1.8;
                r += edge(nz(buf), &q) * amp;
                wsum += amp;
            }
            Some(r / wsum)
        }
        11 => {
            // 0x5b0280: the point is displaced by 12 along an angle 2π·(noise type 10 of point/4, 3-D),
            // halved, then octaves as accumulator 1 (gain 1.8, scale 0.5).
            let a = noise(pm, 10, buf[0] * 0.25, buf[1] * 0.25, buf[2] * 0.25, 2) * 6.2831853072;
            buf[0] = (a.cos() * 12.0 + buf[0]) * 0.5;
            buf[1] = (a.sin() * 12.0 + buf[1]) * 0.5;
            buf[2] *= 0.5;
            let mut r = nz(buf);
            if n == 0 {
                return Some(r);
            }
            let (mut amp, mut wsum) = (1.0, 1.0);
            for _ in 0..n {
                buf.iter_mut().for_each(|v| *v *= 0.5);
                amp *= 1.8;
                r += nz(buf) * amp;
                wsum += amp;
            }
            Some(r / wsum)
        }
        9 | 10 => {
            // Extreme (9: max, 10: min) over the point and two swizzles; from n >= 3 a second
            // group at half scale is averaged in. Octaves are capped at 5.
            let max = acc == 9;
            let n = n.min(5);
            let group = |b: [f64; 3], count: u32| {
                let mut cur = nz(&b);
                let sw = [[-b[2], b[1], b[0]], if mode == 0 { [-b[1], b[0], b[2]] } else { [b[0], b[2], b[1]] }];
                for q in sw.iter().take(count as usize) {
                    let v = nz(q);
                    if if max { !(v < cur) } else { !(v > cur) } {
                        cur = v;
                    }
                }
                cur
            };
            let r1 = group(*buf, n.min(2));
            if n <= 2 {
                return Some(r1);
            }
            let r2 = group([buf[0] * 0.5, buf[1] * 0.5, buf[2] * 0.5], n - 3);
            Some((r1 + r2) * 0.5)
        }
        7 => {
            // 0x5af450: product of the samples along accumulator 5's spiral, scale 0.6.
            for _ in 0..n {
                let (x, y, z) = (buf[0], buf[1], buf[2]);
                buf[0] = ((425.0 - x * -0.984) - y * 0.173) * 0.6;
                buf[1] = ((x * 0.173 - y * -0.984) - -733.0) * 0.6;
                buf[2] = (z - -523.0) * 0.6;
                r = nz(buf) * r;
            }
            Some(r)
        }
        12 => {
            // 0x5b04f0: the largest sample over p, 0.95·p + 331.33, ... (n more points). Bryce
            // restores only x afterwards; y and z stay moved (matters for turbulence and for
            // colour mode 7, which read the buffer back).
            if n == 0 {
                return Some(r);
            }
            let x0 = buf[0];
            for _ in 0..n {
                buf.iter_mut().for_each(|v| *v = *v * 0.95 - -331.33);
                let v = nz(buf);
                if r < v {
                    r = v;
                }
            }
            buf[0] = x0;
            Some(r)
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
        let (Some(pm), Ok(v)) = (Perm::locate(), std::env::var("REBORN_NOISE_VECTORS")) else { return };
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
                "a" => {
                    let mut buf = [num(5), num(6), num(7)];
                    let acc: u32 = f[1].parse().unwrap();
                    (accumulate(&pm, f[2].parse().unwrap(), &mut buf, f[3].parse().unwrap(), f[4].parse().unwrap(), acc).unwrap(), num(8))
                }
                _ => continue,
            };
            worst = worst.max((got - want).abs());
        }
        eprintln!("bnoise: {} vectors, max error {worst:e}", text.lines().count());
        assert!(worst < 1e-9, "max error {worst}");
    }
}
