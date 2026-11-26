"""bumpcheck.py scene core: compare every C3dTexture's bump vector from Bryce's evaluator (texture
+0x388, run on a memory snapshot) with Reborn's (examples/bumpval) at random points."""
import sys, struct, random, subprocess, os
sys.path.insert(0, os.path.dirname(__file__)); sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..'))
from coreemu import CoreEmu
from skymodel import tex_eval
from br3py import Comp
scene, core = sys.argv[1], sys.argv[2]
c = Comp('/home/claude/wineprefix/drive_c/scenes/%s.br3' % scene)
e = CoreEmu(core)
for g in (0x637358, 0x637388, 0x637500):
    e.wr(g, b'\0' * 8)
segs = [(lo, hi) for lo, hi in e.segs if hi - lo <= 64 << 20 and 0x1000000 <= lo < 0x7f000000]
mem = {lo: e.rd(lo, hi - lo) for lo, hi in segs}
random.seed(7)
pts = [(random.uniform(-3, 3), random.uniform(-3, 3), random.uniform(-3, 3)) for _ in range(6)]
seen = set()
for cl, n, m, d in c.objects():
    if cl != 'C3dTexture' or len(d) < 0x620 or n in seen: continue
    seen.add(n)
    le = d[:4] == b'\x01\0\0\0'
    ncomp = struct.unpack('<i' if le else '>i', d[0x1f8:0x1fc])[0]
    open('/tmp/bc_rec.bin', 'wb').write(d)
    raw = subprocess.run(['/home/claude/bryce-reborn/target/release/examples/bumpval', '/tmp/bc_rec.bin'] + [str(v) for p in pts for v in p],
            capture_output=True, text=True, env=dict(os.environ, REBORN_BRYCE='/home/claude/wineprefix/drive_c/Bryce3D')).stdout
    ours = [tuple(float(x) for x in l.split()) for l in raw.split('\n') if l.strip()]
    best = None
    for lo, b in mem.items():
        i = b.find(n.encode('latin1') + b'\0')
        while i >= 0:
            T = lo + i - 0xc + 0x1d0
            try:
                if struct.unpack('<i', e.rd(T, 4))[0] == ncomp:
                    br = [tex_eval(e, T, *p)[1] for p in pts]
                    dm = max(max(abs(a - b2) for a, b2 in zip(o, q)) for o, q in zip(ours, br))
                    if best is None or dm < best[0]: best = (dm, br)
            except Exception:
                pass
            i = b.find(n.encode('latin1') + b'\0', i + 1)
    if best is None: print(f'{n:28} not found'); continue
    flag = 'OK ' if best[0] < 1e-3 else 'BAD'
    print(f'{flag} {n:28} ncomp {ncomp} maxdiff {best[0]:.5f}', '' if best[0] < 1e-3 else f'ours {[tuple(round(x,4) for x in o) for o in ours[:2]]} bryce {[tuple(round(x,4) for x in q) for q in best[1][:2]]}')
