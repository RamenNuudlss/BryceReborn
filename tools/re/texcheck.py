"""texcheck.py scene core: compare every C3dTexture's value from Bryce's evaluator (run on a memory
snapshot of Bryce with the scene loaded) with Reborn's (examples/texval) at random points."""
import sys, struct, random, subprocess, os
sys.path.insert(0, os.path.dirname(__file__)); sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..'))
from coreemu import CoreEmu
from skymodel import tex_eval
from br3py import Comp
scene, core = sys.argv[1], sys.argv[2]
c = Comp('/home/claude/wineprefix/drive_c/scenes/%s.br3' % scene)
e = CoreEmu(core)
# Per-point globals (slope, altitude...) that filters and blends read: zero, as Reborn's defaults.
for g in (0x637358, 0x637388, 0x637500):
    e.wr(g, b'\0' * 8)
segs = [(lo, hi) for lo, hi in e.segs if hi - lo <= 64 << 20 and 0x1000000 <= lo < 0x7f000000]
mem = {lo: e.rd(lo, hi - lo) for lo, hi in segs}
random.seed(5)
pts = [tuple(map(float, os.environ["PTS"].split(",")))] if os.environ.get("PTS") else [(random.uniform(-30, 30), random.uniform(-30, 30), random.uniform(-30, 30)) for _ in range(10)]
seen = set()
for cl, n, m, d in c.objects():
    if cl != 'C3dTexture' or len(d) < 0x620 or n in seen: continue
    seen.add(n)
    le = d[:4] == b'\x01\0\0\0'
    ncomp = struct.unpack('<i' if le else '>i', d[0x1f8:0x1fc])[0]
    open('/tmp/tc_rec.bin', 'wb').write(d)
    raw = subprocess.run(['/home/claude/bryce-reborn/target/release/examples/texval', '/tmp/tc_rec.bin'] + [str(v) for p in pts for v in p],
            capture_output=True, text=True, env=dict(os.environ, REBORN_BRYCE='/home/claude/wineprefix/drive_c/Bryce3D')).stdout
    lines = [l for l in raw.split('\n') if l.strip()]
    ours = [float(l.split()[0]) for l in lines]
    ourc = [tuple(int(v) for v in l.split(' ', 1)[1].strip('[]').split(',')) for l in lines]
    best = None
    for lo, b in mem.items():
        i = b.find(n.encode('latin1') + b'\0')
        while i >= 0:
            T = lo + i - 0xc + 0x1d0
            try:
                if struct.unpack('<i', e.rd(T, 4))[0] == ncomp:
                    br = []; bc = []
                    for p in pts:
                        br.append(tex_eval(e, T, *p)[0]); bc.append(tuple(e.rd(T + 0x380, 3)))
                    dmax = max(abs(a - b2) for a, b2 in zip(ours, br))
                    cmax = max(max(abs(a - b2) for a, b2 in zip(c1, c2)) for c1, c2 in zip(ourc, bc))
                    if best is None or dmax < best[0]: best = (dmax, br, cmax, bc)
            except Exception:
                pass
            i = b.find(n.encode('latin1') + b'\0', i + 1)
    if best is None: print(f'{n:30} not found'); continue
    flag = 'OK ' if best[0] < 1e-3 and best[2] <= 1 else 'BAD'
    if os.environ.get('PTS'): print(n, 'ours', ours, ourc, 'bryce', best[1], best[3])
    print(f'{flag} {n:30} ncomp {ncomp} maxdiff {best[0]:.5f} colour {best[2]}', '' if best[0] < 1e-3 else f'ours {[round(x,3) for x in ours[:4]]} bryce {[round(x,3) for x in best[1][:4]]}',
          '' if best[2] <= 1 else f'ourc {ourc[:3]} brycec {best[3][:3]}')
