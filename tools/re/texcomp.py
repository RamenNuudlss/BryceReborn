"""texcomp.py scene core texname: per-component and whole-texture values, Bryce vs Reborn."""
import sys, struct, random, subprocess, os
sys.path.insert(0, os.path.dirname(__file__)); sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..'))
from coreemu import CoreEmu
from skymodel import tex_eval
from br3py import Comp
scene, core, name = sys.argv[1:4]
d = [d for cl, n, m, d in Comp('/home/claude/wineprefix/drive_c/scenes/%s.br3' % scene).objects() if cl == 'C3dTexture' and n == name][0]
le = d[:4] == b'\x01\0\0\0'; E = '<' if le else '>'; B = 0x1f8
e = CoreEmu(core)
# Per-point globals (slope, altitude...) that filters and blends read: zero, as Reborn's defaults.
for g in (0x637358, 0x637388, 0x637500):
    e.wr(g, b'\0' * 8)
T = None
nc = struct.unpack(E + 'i', d[B:B + 4])[0]
for lo, hi in e.segs:
    if hi - lo > 64 << 20 or not (0x1000000 <= lo < 0x7f000000): continue
    b = e.rd(lo, hi - lo); i = b.find(name.encode() + b'\0')
    while i >= 0 and T is None:
        t = lo + i - 0xc + 0x1d0
        if struct.unpack('<i', e.rd(t, 4))[0] == nc: T = t
        i = b.find(name.encode() + b'\0', i + 1)
random.seed(9); pts = [(random.uniform(-9, 9), random.uniform(-9, 9), random.uniform(-9, 9)) for _ in range(5)]
def ours(rec):
    open('/tmp/tcmp.bin', 'wb').write(rec)
    o = subprocess.run(['/home/claude/bryce-reborn/target/release/examples/texval', '/tmp/tcmp.bin'] + [str(v) for p in pts for v in p], capture_output=True, text=True,
                       env=dict(os.environ, REBORN_BRYCE='/home/claude/wineprefix/drive_c/Bryce3D')).stdout.split()
    return [round(float(x), 4) for x in o[0::4]]
COMPS = (0x50, 0x160, 0x270)
if os.environ.get('NOGT'): e.wr(T + 0x3f0, b'\0' * 4)
memhdr = e.rd(T, 0x430)
print('whole  bryce', [round(tex_eval(e, T, *p)[0], 4) for p in pts]); print('       ours ', ours(d))
for k in range(nc):
    e.wr(T, memhdr); e.wr(T, struct.pack('<i', 1)); e.wr(T + 0x50, memhdr[COMPS[k]:COMPS[k] + 0x110]); e.wr(T + 0x418, struct.pack('<i', 0))
    r = bytearray(d); struct.pack_into(E + 'i', r, B, 1); r[B + 0x50:B + 0x160] = d[B + COMPS[k]:B + COMPS[k] + 0x110]; struct.pack_into(E + 'i', r, B + 0x414, 0)
    print('comp%d  bryce' % k, [round(tex_eval(e, T, *p)[0], 4) for p in pts]); print('       ours ', ours(bytes(r)))
e.wr(T, memhdr)
print('header', struct.unpack(E + '4i', d[B:B + 16]), 'tail', struct.unpack(E + '12i', d[B + 0x3f0:B + 0x420]))
