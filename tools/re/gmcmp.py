# gmcmp.py <gmdir> <exe> <system.dat> <font> <size> [n] [dx dy]: per real glyph mask, our mask of the same char (glyph index + 0x1d)
# at the real pen's fraction (+ dx, dy), best integer alignment; prints error stats and pixel diffs.
import sys, struct, subprocess, numpy as np
d, exe, sysdat, font, size = sys.argv[1:6]; N = int(sys.argv[6]) if len(sys.argv) > 6 else 8
DX = [float(sys.argv[7])] if len(sys.argv) > 7 else [0.0, 0.5, -0.5]; DY = [float(sys.argv[8])] if len(sys.argv) > 8 else [0.0, 0.5, -0.5]
gl = []; raw = open(d + '/masks.bin', 'rb').read(); o = 0; masks = []
for l in open(d + '/np.txt'):
    if l.startswith('glyph'):
        f = l.split('|'); gid = int(f[0].split()[1], 16); p = f[1].split(); gl.append((gid, float(p[0]), float(p[1])))
while o < len(raw):
    i, w, h, argb, dst = struct.unpack_from('<5I', raw, o); o += 20
    masks.append(np.frombuffer(raw[o:o + w * h], np.uint8).reshape(h, w).astype(int)); o += w * h
def ours(x, y, c):
    out = subprocess.run([exe, sysdat, font, size, str(x), str(y), c], capture_output=True, text=True).stdout.split('\n')
    return np.array([[int(v) for v in out[1 + r].split()] for r in range(40)])
tot = [0, 0, 0]
for gi in range(min(N, len(masks))):
    R = masks[gi]; gid, px, py = gl[gi]; c = chr(gid + 0x1d); best = None
    for dx in DX:
        for dy in DY:
            M = ours(20 + px % 1 + dx, 20 + py % 1 + dy, c); h, w = R.shape
            for oy in range(0, 40 - h + 1):
                for ox in range(0, 48 - w + 1):
                    P = M[oy:oy + h, ox:ox + w]
                    outside = (255 - M).sum() - (255 - P).sum()
                    e = np.abs(P - R); sc = e.sum() + outside
                    if best is None or sc < best[0]: best = (sc, dx, dy, ox, oy, (e > 0).sum(), (e > 8).sum(), e.max(), P)
    sc, dx, dy, ox, oy, n0, n8, mx, P = best
    tot[0] += n0; tot[1] += n8; tot[2] += R.size
    print('%2d %r pen %.4f %.4f d %+.1f %+.1f err %d px>0 %d px>8 %d max %d' % (gi, c, px, py, dx, dy, sc, n0, n8, mx))
    if len(sys.argv) > 9:
        for y in range(R.shape[0]): print('   ', ' '.join('%3d/%3d' % (P[y, x], R[y, x]) if P[y, x] != R[y, x] else '   .   ' for x in range(R.shape[1])))
print('total px differing', tot[0], 'over 8', tot[1], 'of', tot[2])
