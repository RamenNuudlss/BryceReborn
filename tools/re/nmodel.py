"""Independent models of Bryce texture noise, checked against emu.py ground truth."""
import math
class Noise:
    def __init__(self, perm):
        self.P = list(perm)
    def lat1(self, i):
        P = self.P
        return P[(P[i & 255] + (i >> 8)) & 255]
    def n1(self, x):
        i = int(x)  # truncation toward zero, like _ftol
        f = x - i
        a, b = self.lat1(i), self.lat1(i + 1)
        return a + (b - a) * (3 - 2 * f) * f * f

def _cell(v):
    """Square-wave cell parity used by noise type 2 (period 2*pi in input units)."""
    q = int(v * 512.0)
    m = q % 3217 if q >= 0 else 3216 - ((-q) % 3217)
    return 1 if m < 1608 else 0

def t1(x, y, z, mode):  # sine bands
    s = lambda v: 1.0 - math.sin(v)
    if mode == 0: return s(x) * 0.5
    if mode == 1: return s(y) * s(x) * 0.25
    if mode == 2: return s(y) * s(x) * s(z) * 0.125
    return 0.0

def t2(x, y, z, mode):  # checker
    if mode == 0: return float(_cell(x))
    if mode == 1: k = _cell(x) + _cell(y)
    elif mode == 2: k = _cell(x) + _cell(y) + _cell(z)
    else: return 0.0
    return 0.0 if k & 1 else 1.0

def t25(x, y, z, mode):  # radial distance, clamped to [0, 1]
    if mode == 0: r = abs(x)
    elif mode == 1: r = math.sqrt(x * x + y * y)
    elif mode == 2: r = math.sqrt(x * x + y * y + z * z)
    else: return 0.0
    return min(max(r, 0.0), 1.0)

class VNoise:
    """Value noise (Bryce noise type 6/26 smooth; linear=True for type 5). P: permutation from Bryce 3D.exe."""
    K = 0.003921568627
    def __init__(self, P, linear=False):
        self.P = list(P)
        if linear: self.sm = lambda f: f
    def A(self, i): return self.P[i & 255] + (i >> 8)
    @staticmethod
    def sm(f): return -((2 * f - 3.0) * f * f)
    def __call__(self, x, y, z, mode):
        P = self.P
        ix = math.floor(x); fx = x - ix; sx = self.sm(fx)
        if mode == 0:
            v0 = P[self.A(ix) & 255]; v1 = P[self.A(ix + 1) & 255]
            return ((v1 - v0) * sx + v0) * self.K
        iy = math.floor(y); fy = y - iy; sy = self.sm(fy)
        if mode == 1:
            a0 = self.A(ix) + iy; a1 = self.A(ix + 1) + iy
            v00, v10 = P[a0 & 255], P[a1 & 255]
            v01, v11 = P[(a0 + 1) & 255], P[(a1 + 1) & 255]
            a = (v10 - v00) * sx + v00; b = (v11 - v01) * sx + v01
            return ((b - a) * sy + a) * self.K
        if mode != 2: return 0.0
        iz = math.floor(z); fz = z - iz; sz = self.sm(fz)
        ax0, ax1 = self.A(ix), self.A(ix + 1)
        b00 = P[(ax0 + iy) & 255] + (iy >> 8) + iz
        b10 = P[(ax1 + iy) & 255] + (iy >> 8) + iz
        b01 = P[(ax0 + iy + 1) & 255] + ((iy + 1) >> 8) + iz
        b11 = P[(ax1 + iy + 1) & 255] + ((iy + 1) >> 8) + iz
        c = lambda b, dz: P[(b + dz) & 255]
        lx = lambda u, v: (v - u) * sx + u
        ly = lambda u, v: (v - u) * sy + u
        z0 = ly(lx(c(b00, 0), c(b10, 0)), lx(c(b01, 0), c(b11, 0)))
        z1 = ly(lx(c(b00, 1), c(b10, 1)), lx(c(b01, 1), c(b11, 1)))
        return ((z1 - z0) * sz + z0) * self.K

    def raw2(self, x, y):
        """2D value noise without the 1/255 scale (0..255)."""
        P = self.P
        ix = math.floor(x); sx = self.sm(x - ix)
        iy = math.floor(y); sy = self.sm(y - iy)
        a0 = self.A(ix) + iy; a1 = self.A(ix + 1) + iy
        v00, v10 = P[a0 & 255], P[a1 & 255]
        v01, v11 = P[(a0 + 1) & 255], P[(a1 + 1) & 255]
        a = (v10 - v00) * sx + v00; b = (v11 - v01) * sx + v01
        return (b - a) * sy + a

    def warp(self, x, y, a, b, C=(None, None, None)):
        kb, cy, cx = C
        x = x + self.raw2(x * a, y * a) * (b * kb)
        y = y + self.raw2((y - cy) * a, (x - cx) * a) * (b * kb)
        return x, y

WARP_C = (0.001953125, -125.37, -205.55)

def t10(v, x, y, z, mode):
    """Bryce noise type 10: two warped, rotated value-noise layers."""
    u1 = 0.5 * x - (-0.866025) * y
    v1 = 0.5 * y - 0.866025 * x
    u1, v1 = v.warp(u1, v1, 1.2, 2.0, WARP_C)
    r1 = v(u1, v1, z, mode) * 0.33333333335
    u2 = 0.17675 * x - 0.17675 * y
    v2 = -0.17675 * x - 0.17675 * y
    u2, v2 = v.warp(u2, v2, 1.2, 3.0, WARP_C)
    r2 = v(v2, u2, z * 0.25, mode) * -0.66666666667
    return r1 - r2

def octaves(noise, x, y, z, mode, n, gain=2.0):
    """Bryce octave accumulators 0 (gain 2) and 1 (gain 1.8): lower-frequency octaves weigh more."""
    r = noise(x, y, z, mode)
    if n == 0: return r
    amp = 1.0; wsum = 1.0
    for _ in range(n):
        x *= 0.5; y *= 0.5; z *= 0.5
        amp = amp * gain
        r = r + noise(x, y, z, mode) * amp
        wsum = wsum + amp
    return r / wsum
