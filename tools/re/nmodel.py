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

def _sm(t): return -((2 * t - 3.0) * t * t)
def _c01(t): return 0.0 if t < 0 else (1.0 if t > 1 else t)

def filt(v, ftype, n, g, b, G358=0.0, G500=0.0, G388=0.0):
    """Bryce component filter. g, b are float32 in the original (pass rounded values)."""
    if ftype == 0: return v
    if ftype == 7: return _c01(g * v + b)
    if ftype == 9: return _c01((g * G358 + b) * v)
    if ftype == 10: return _c01((g * G500 + b) * v)
    if ftype == 11: return _c01((g * G388 + b) * v)
    if ftype == 1:
        t = g * v + b
        if n <= 0: return 1.0
        for i in range(n):
            if not (i / n < t): return i / n
        return 1.0
    if ftype == 2:
        t = g * v + b
        if t > 0: t = t - int(t)
        else:
            t = -t; i = int(t) - (1 if t < 0 else 0); t = 1.0 - (t - i)
        return _sm(t)
    if ftype == 3: return _c01(b - (math.sin(g * v) - (-1.0)) * (-0.5))
    if ftype == 4:
        t = g * v + b
        if t < 0: t = -t
        t = _c01(t)
        return t * (t - (-0.5)) if t < 0.5 else t
    if ftype == 5:
        if g == 2.0: t = v * v + b
        elif g == 0.5: t = math.sqrt(v) + b
        else: t = math.exp(math.log(v) * g) + b
        return _c01(t)
    if ftype == 6:
        t = (b + v) * g
        return math.exp(-(t * t))
    if ftype == 8:
        s = (G500 * 1.2 - n * G358 * 0.5) * g + b * v
        h = (G500 - 0.33) * 4.0
        if h <= 0: return 0.0
        if h < 1: s = s * h
        return _c01(s)
    if ftype == 12: return _sm(_sm(_c01(g * v + b)))
    if ftype == 13:
        t = g * v + b + G500
        k = 0.9 - n * G358
        if k < 0: k = 0.0
        return _sm(_sm(_c01(t * k)))
    return 0.0

def octaves_buf(noise, buf, mode, n, gain=2.0):
    """Like octaves() but scales buf (a 3-item list) in place, as the original does."""
    r = noise(buf[0], buf[1], buf[2], mode)
    if n == 0: return r
    amp = 1.0; wsum = 1.0
    for _ in range(n):
        buf[0] *= 0.5; buf[1] *= 0.5; buf[2] *= 0.5
        amp = amp * gain
        r = r + noise(buf[0], buf[1], buf[2], mode) * amp
        wsum = wsum + amp
    return r / wsum

def turbulence(p, T, noise, acc_gain, n, mode, amount):
    """Displace point p (list) in place. T: 9 doubles row-major."""
    if noise is None: return
    buf = [T[0] * p[0] + T[1] * p[1] + T[2] * p[2], T[3] * p[0] + T[4] * p[1] + T[5] * p[2], T[6] * p[0] + T[7] * p[1] + T[8] * p[2]]
    p[0] += octaves_buf(noise, buf, mode, n, acc_gain) * amount
    if mode == 0: return
    buf[:] = [buf[1], buf[2], buf[0]]
    p[1] += octaves_buf(noise, buf, mode, n, acc_gain) * amount
    if mode == 1: return
    buf[:] = [buf[1], buf[2], buf[0]]
    p[2] += octaves_buf(noise, buf, mode, n, acc_gain) * amount

def _rot_a(b, s):
    x, y, z = b
    b[0] = ((425.0 - x * -0.984) - y * 0.173) * s
    b[1] = ((x * 0.173 - y * -0.984) - -733.0) * s
    b[2] = (z - -523.0) * s

def acc6(noise, buf, mode, n):
    """Minimum over rotated, offset octaves."""
    r = noise(buf[0], buf[1], buf[2], mode)
    for _ in range(max(n, 0)):
        _rot_a(buf, 0.75)
        v = noise(buf[0], buf[1], buf[2], mode)
        if not (v > r): r = v
    return r

def acc5(noise, buf, mode, n):
    """Weighted average (gain 1.8) over rotated, offset octaves (scale 0.65)."""
    r = noise(buf[0], buf[1], buf[2], mode)
    if n == 0: return r
    amp = 1.0; wsum = 1.0
    for _ in range(max(n, 0)):
        _rot_a(buf, 0.65)
        amp = amp * 1.8
        r = r + noise(buf[0], buf[1], buf[2], mode) * amp
        wsum = wsum + amp
    return r / wsum

def acc3(noise, buf, mode, n):
    """Weighted maximum (gain 1.5), normalised by the last weight."""
    r = noise(buf[0], buf[1], buf[2], mode)
    if n == 0: return r
    amp = 1.0
    for _ in range(max(n, 0)):
        x, y, z = buf
        nx = (425.0 - x * -0.656) - y * 0.11533333333
        ny = (y * 0.656 - x * -0.11533333333) - -733.0
        buf[0], buf[1] = nx, ny
        buf[2] = 523.0 - z * -0.6666
        amp = amp * 1.5
        v = noise(buf[0], buf[1], buf[2], mode) * amp
        if r < v: r = v
    return r / amp

def _floor_div_i(v):
    t = int(v)
    return t - 1 if v < 0 else t

def _local(p, N):
    """Position inside a cell of size N (note: p <= 0 maps into (0, N], p = 0 gives N)."""
    if p > 0:
        return p - _floor_div_i(p / N) * N
    t = -p
    return N - (t - _floor_div_i(t / N) * N)

def cellular(P, x, y, z, mode, N):
    """Bryce cellular spot helper: exp(-distance * 9.5 / (N/2)) to the hashed feature point of the cell."""
    hN = int(N / 2); qN = int(N / 4)
    A = lambda i: P[i & 255] + (i >> 8)
    off = lambda h: h % hN + qN
    if mode == 2:
        lx, ly, lz = _local(x, N), _local(y, N), _local(z, N)
        ix, iy, iz = _floor_div_i(x / N), _floor_div_i(y / N), _floor_div_i(z / N)
        a = A(ix) + iy
        bb = P[a & 255] + (iy >> 8) + iz
        h = P[bb & 255]
        h2 = P[(iz + h + 1) & 255]
        h3 = P[(h2 + 1) & 255]
        dx, dy, dz = lx - off(h), ly - off(h2), lz - off(h3)
        d = math.sqrt(dx * dx + dy * dy + dz * dz)
    elif mode == 1:
        lx, ly = _local(x, N), _local(y, N)
        ix, iy = _floor_div_i(x / N), _floor_div_i(y / N)
        h = P[(A(ix) + iy) & 255]
        h2 = P[(h + 1) & 255]
        dx, dy = lx - off(h), ly - off(h2)
        d = math.sqrt(dx * dx + dy * dy)
    elif mode == 0:
        lx = _local(x, N)
        ix = _floor_div_i(x / N)
        h = P[A(ix) & 255]
        d = abs(lx - off(h))
    else:
        return 0.0
    return math.exp(-(d * (9.5 / hN)))

def t11(P, x, y, z, mode):
    x, y, z = x * 2.5, y * 2.5, z * 2.5
    r = cellular(P, x, y, z, mode, 20) + cellular(P, x - -210.31, y - 210.35, z - -210.37, mode, 20)
    return 1.0 if r > 1.0 else r

def n1raw(P, x):
    """Bryce 1D lattice noise (0..255), truncation-based lattice as in the original."""
    i = int(x); f = x - i
    A = lambda k: P[(P[k & 255] + (k >> 8)) & 255]
    a, b = A(i), A(i + 1)
    return a + (b - a) * (-((2 * f - 3.0) * f * f))

def t16(P, x, y, z, mode, K=0.01176470586):
    """Minimum of 1D noises along rotated directions, shaped by 1 - exp(-v^2)."""
    a = x * 0.5
    if mode == 0: m = n1raw(P, x)
    else:
        b = y * 0.866025
        c = y * -0.866025
        m = min(n1raw(P, x), n1raw(P, a - c), n1raw(P, a - b))
        if mode == 2:
            zc = z * 0.5
            m = min(m, n1raw(P, z), n1raw(P, zc - c), n1raw(P, zc + c))
        elif mode != 1:
            return 0.0
    v = m * K
    return 1.0 - math.exp(-(v * v))
