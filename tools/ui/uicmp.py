#!/usr/bin/env python3
"""Compare a Bryce Reborn window snapshot with a capture of the original Bryce 3D.

usage: uicmp.py <original.png> <ours.ppm|png> [diff.png] [x0,y0,x1,y1 ...ignored rectangles]

Prints the share of differing pixels (any channel off by more than 0) inside the original's
non-black bounding box, and by 32-pixel cell where they are. Writes a diff picture: the
original, ours, and the differing pixels in red.
"""
import sys
import numpy as np
from PIL import Image

a = np.asarray(Image.open(sys.argv[1]).convert('RGB'), int)
b = np.asarray(Image.open(sys.argv[2]).convert('RGB'), int)
if a.shape != b.shape:
    print('size differs', a.shape, b.shape)
    sys.exit(1)
d = np.abs(a - b).max(2)
for r in sys.argv[4:]:
    x0, y0, x1, y1 = map(int, r.split(','))
    d[y0:y1, x0:x1] = 0
m = (a.sum(2) > 0) | (b.sum(2) > 0)
ys, xs = np.where(m.any(1))[0], np.where(m.any(0))[0]
x0, x1, y0, y1 = xs.min(), xs.max() + 1, ys.min(), ys.max() + 1
box = d[y0:y1, x0:x1]
print('box %d,%d-%d,%d  differing %.2f%%  (>16: %.2f%%)' % (x0, y0, x1, y1, (box > 0).mean() * 100, (box > 16).mean() * 100))
cells = []
for cy in range(y0, y1, 32):
    for cx in range(x0, x1, 32):
        n = int((d[cy:cy + 32, cx:cx + 32] > 0).sum())
        if n:
            cells.append((n, cx - x0, cy - y0))
cells.sort(reverse=True)
print('worst cells (count, x, y in workspace):', ' '.join('%d@%d,%d' % c for c in cells[:16]))
if len(sys.argv) > 3 and sys.argv[3] != '-':
    out = np.concatenate([a[y0:y1, x0:x1], b[y0:y1, x0:x1], np.where((box > 0)[..., None], [255, 0, 0], a[y0:y1, x0:x1] // 3)], 1)
    Image.fromarray(out.astype('uint8')).save(sys.argv[3])
