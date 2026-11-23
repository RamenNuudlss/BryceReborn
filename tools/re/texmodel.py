"""Independent model of Bryce's texture evaluator, built up stage by stage against texemu.py."""
import struct, math
from nmodel import *
import nmodel

BASE = 0x1f8
COMPS = (0x50, 0x160, 0x270)

class Tex:
    def __init__(self, rec):
        o = rec[BASE:]
        self.o = o
        i = lambda off: struct.unpack_from('<i', o, off)[0]
        f = lambda off: struct.unpack_from('<f', o, off)[0]
        self.ncomp = i(0)
        self.outputs = i(4)
        self.blend = (i(8), i(0xc))
        self.gfilter_on = i(0x418) & 1
        self.gfilter = (i(0x2c), i(0x30), f(0x34), f(0x38))
        self.comps = []
        for c in COMPS:
            w = i(c + 8)
            M = struct.unpack_from('<9d', o, c + 0x60)
            self.comps.append(dict(
                word=w, ntype=(w >> 2) & 63, mode=w & 3, oct=(w >> 8) % 10, acc=(w >> 8) // 10,
                bump=i(c + 4), turb=f(c + 0x24) * 0.1,
                tword=i(c + 0x20), T=struct.unpack_from('<9d', o, c + 0xb8),
                filt=(i(c + 0x3c), i(c + 0x40), f(c + 0x44), f(c + 0x48)), M=M))

def noise_fn(vs, vl, t):
    if t in (6, 26): return vs
    if t == 5: return vl
    if t == 1: return t1
    if t == 2: return t2
    if t == 25: return t25
    if t == 10: return lambda x, y, z, m: t10(vs, x, y, z, m)
    if t == 11: return lambda x, y, z, m: t11(vs.P, x, y, z, m)
    if t == 16: return lambda x, y, z, m: t16(vs.P, x, y, z, m)
    if t == 4: return lambda x, y, z, m: t4(vs.P, x, y, z, m, 0.31830988618, -0.31830988618)
    if t == 7: return lambda x, y, z, m: t7(vs.P, x, y, z, m)
    if t == 9: return lambda x, y, z, m: t9(vs, x, y, z, m)
    if t == 12: return lambda x, y, z, m: t12(vs.P, x, y, z, m, 0.31830988618, -0.31830988618)
    if t == 15: return lambda x, y, z, m: t15(vs, x, y, z, m)
    if t == 17: return lambda x, y, z, m: t17(CENTRES, x, y, z, m)
    if t == 19: return t19
    if t == 24: return lambda x, y, z, m: t24(vs.P, x, y, z, m)
    return None

CENTRES = None

ACC_OK = (0, 1, 2, 3, 4, 5, 6, 9, 10)

def accumulate(nf, buf, mode, n, acc):
    if acc == 0: return octaves_buf(nf, buf, mode, n, 2.0)
    if acc == 1: return octaves_buf(nf, buf, mode, n, 1.8)
    if acc == 2: return octaves_buf(nf, buf, mode, n, 1.5)
    if acc == 4: return acc4(nf, buf, mode, n)
    if acc == 9: return acc_swz(nf, buf, mode, n, True)
    if acc == 10: return acc_swz(nf, buf, mode, n, False)
    if acc == 3: return acc3(nf, buf, mode, n)
    if acc == 5: return acc5(nf, buf, mode, n)
    if acc == 6: return acc6(nf, buf, mode, n)
    raise ValueError(acc)

def comp_value(c, p, vs, vl, G=(0, 0, 0), out_q=None):
    M = c['M']
    q = [M[0] * p[0] + M[1] * p[1] + M[2] * p[2], M[3] * p[0] + M[4] * p[1] + M[5] * p[2], M[6] * p[0] + M[7] * p[1] + M[8] * p[2]]
    nf = noise_fn(vs, vl, c['ntype'])
    if nf is None or c['acc'] not in ACC_OK: return None
    if c['turb'] != 0:
        tw = c['tword']; tt = (tw >> 2) & 63; tacc = (tw >> 8) // 10
        tn = noise_fn(vs, vl, tt) if tt else None
        if tt and (tn is None or tacc not in ACC_OK): return None
        if tt: turbulence_acc(q, c['T'], tn, tacc, (tw >> 8) % 10, tw & 3, c['turb'])
    buf = list(q)
    raw = accumulate(nf, buf, c['mode'], c['oct'], c['acc'])
    if out_q is not None: out_q[:] = buf   # the shared point buffer, as left by the accumulator
    return filt(raw, *c['filt'], *G)

def _c01(t): return 0.0 if t < 0 else (1.0 if t > 1 else t)
def _sm(t): return -((2 * t - 3.0) * t * t)

def blend_weight(mode, vA, vB, G):
    G358, G500, G388 = G
    k = mode - 8
    if k == 0: return vA
    if k == 1: return vB
    if k == 2: return G358
    if k == 3: return _c01(G500)
    if k == 4: return G388
    if k == 5: return _sm(_c01(G358 * 4.0 - 0.125))
    if k == 7: return _c01((vA - vB) * 3.0)
    if k == 8: return _c01((vB - vA) * 3.0)
    return None   # k == 6 needs noise type 9

def blend_value(mode, vA, vB, G):
    if mode in (0, 1): return vA
    if mode == 2: return (vB + vA) * 0.5
    if mode == 3: return vB * vA
    if mode == 4: return vB if vA < vB else vA
    if mode == 5: return vA if vA < vB else vB
    if mode == 6: return _c01(vB - 0.5 + vA)
    if mode == 7: return _c01(vA - vB)
    if 8 <= mode <= 16:
        w = blend_weight(mode, vA, vB, G)
        return None if w is None else (vB - vA) * w + vA
    if mode == 17:
        return (vB * vA) * 2 if vA < 0.5 else 1.0 - (1.0 - vB) * (1.0 - vA) * 2
    if mode == 18: return abs(vB - vA)
    return vA

def value(t, p, vs, vl, G=(0, 0, 0)):
    if t.ncomp < 1 or t.ncomp > 3: return None
    v = comp_value(t.comps[0], p, vs, vl, G)
    if v is None: return None
    for k in range(1, t.ncomp):
        o = t.o
        pass   # operator (0x400) affects colour only
        if struct.unpack_from('<i', o, 0x410 + 4 * (k - 1))[0] not in (0,): return None
        vb = comp_value(t.comps[k], p, vs, vl, G)
        if vb is None: return None
        v = blend_value(t.blend[k - 1], v, vb, G)
        if v is None: return None
    if t.gfilter_on: v = filt(v, *t.gfilter, *G)
    return v

def _ftol(x): return int(x)

def _grad(c0, c1, c2, t, smooth):
    """Three-colour gradient on byte triples (byte order as stored: B, G, R)."""
    if t > 1.0: return c2
    if t < 0.0: return c0
    s = t + t
    if s <= 1.0: a, b = c0, c1
    else: s = s - 1.0; a, b = c1, c2
    if smooth: s = -((s + s - 3.0) * s * s)
    return tuple((a[k] + _ftol((b[k] - a[k]) * s)) & 0xff for k in range(3))

def _bytes(o, off): return tuple(o[off:off + 3])

JITTER_VS = None

def jitter(col, q):
    """Colour mode 7 post-step: per-channel value-noise offsets at component A's point."""
    v = JITTER_VS
    n = lambda a, b, c: octaves_buf(v, [a, b, c], 2, 1, 1.8) - 0.5
    x, y, z = q
    dr, dg, db = n(x, y, z), n(z, x, y), n(y, z, x)
    cl = lambda k: max(0, min(255, int(k)))
    return (cl(col[0] - db * -127.0), cl(col[1] - dg * -127.0), cl(col[2] - dr * -127.0))

def colour_lookup(o, sbase, t, q=None):
    """Colour struct at runtime offset sbase: mode (int) then colours at +8, +0xc, +0x10."""
    mode = struct.unpack_from('<i', o, sbase)[0]
    c0, c1, c2 = _bytes(o, sbase + 8), _bytes(o, sbase + 0xc), _bytes(o, sbase + 0x10)
    if mode == 4: return _grad(c0, c1, c2, t, True)
    if mode == 6: return _grad(c0, c1, c2, t, False)
    if mode == 7: return jitter(_grad(c0, c1, c2, t, False), q)
    if mode == 5: return tuple(_ftol(c0[k] + (c1[k] - c0[k]) * t) & 0xff for k in (0, 1, 2))
    return None

def mix(a, b, w):
    if not (w > 0.0): return a
    if not (w < 1.0): return b
    return tuple(a[k] if a[k] == b[k] else (a[k] + _ftol((b[k] - a[k]) * w)) & 0xff for k in range(3))

class ColourState:
    """Bryce keeps the result colour between evaluations; seed it from the stored record."""
    def __init__(self, t): self.c = tuple(t.o[0x380:0x383])

def colour(t, st, p, vs, vl, G=(0, 0, 0)):
    qa = [0, 0, 0]
    vA = comp_value(t.comps[0], p, vs, vl, G, qa)
    if vA is None: return None
    o = t.o
    if o[COMPS[0]] & 2:
        c = colour_lookup(o, COMPS[0] + 0x4c, vA, qa)
        if c is not None: st.c = c
    v = value(t, p, vs, vl, G)
    if v is None: return None
    if (t.outputs & 2) and struct.unpack_from('<i', o, 0x3c)[0] != 0:
        ct = colour_lookup(o, 0x3c, v, qa)
        if ct is None: return None
        st.c = mix(st.c, ct, 0.25)
    return st.c


def turbulence_acc(p, T, noise, acc, n, mode, amount):
    buf = [T[0] * p[0] + T[1] * p[1] + T[2] * p[2], T[3] * p[0] + T[4] * p[1] + T[5] * p[2], T[6] * p[0] + T[7] * p[1] + T[8] * p[2]]
    for axis in range(3):
        if axis > 0:
            if mode < axis: break
            buf[:] = [buf[1], buf[2], buf[0]]
        p[axis] += accumulate(noise, buf, mode, n, acc) * amount
