"""Ground-truth texture vectors from the original evaluator (record reloaded per point)."""
import sys, struct, glob, random
sys.path.insert(0, '/home/claude/re')
from texemu import Bryce, load_record, evaluate, TEX, be_to_le
import texmodel
from br3py import Comp
from texmodel import Tex, value
from nmodel import VNoise
b = Bryce(); vs = VNoise(b.table()); vl = VNoise(b.table(), linear=True)
texmodel.JITTER_VS = vs
rd = lambda a: list(struct.unpack('<6d', b.uc.mem_read(a, 48))); texmodel.CENTRES = (rd(0x6372c8), rd(0x6372f8), rd(0x637328))
out = []; seen = set()
for f in sorted(glob.glob('/home/claude/wineprefix/drive_c/scenes/*.br3')):
    for cl, n, m, d in Comp(f).objects():
        if cl != 'C3dTexture' or d in seen or len(seen) > 400: continue
        seen.add(d)
        if d[0] != 1: d = be_to_le(d)
        t = Tex(d)
        if value(t, (0.1, 0.2, 0.3), vs, vl) is None: continue
        out.append('rec ' + d.hex())
        random.seed(len(seen))
        for k in range(4):
            p = tuple(random.uniform(-4, 4) for _ in range(3)); G = tuple(random.uniform(0, 1) for _ in range(3))
            load_record(b, d)
            for addr, gv in zip((0x637358, 0x637500, 0x637388), G): b.uc.mem_write(addr, struct.pack('<d', gv))
            evaluate(b, *p)
            v = struct.unpack('<d', b.uc.mem_read(TEX + 0x3a0, 8))[0]
            c = tuple(b.uc.mem_read(TEX + 0x380, 3))
            out.append('p ' + ' '.join(repr(x) for x in p + G + (v,)) + ' ' + ' '.join(map(str, c)))
open(sys.argv[1] if len(sys.argv) > 1 else '/tmp/tex_vectors.txt', 'w').write('\n'.join(out) + '\n')
print(len(out))
