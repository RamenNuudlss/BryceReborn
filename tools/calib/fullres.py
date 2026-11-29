#!/usr/bin/env python3
"""Full-resolution fidelity: every pixel of our renders against Bryce's references.

usage: fullres.py <outdir> [min_within1_percent=99.0] [max_far_percent=0.05]

Per scene (names from scenes.txt, references from REBORN_REFS, our renders from <outdir>, same size
required), with d = the largest channel difference of a pixel (0..255):
  ident%   pixels with d == 0
  <=1%     pixels with d <= 1
  <=4%     pixels with d <= 4
  >16%     pixels with d > 16
  max      the largest d
A scene passes when <=1% >= min_within1_percent and >16% <= max_far_percent. Prints the worst scenes
first, then FULLRES-PASS or FULLRES-FAIL (exit 1). fidelity.py (thumbnail bar) is unchanged.
"""
import os
import sys

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
REFS = os.environ.get('REBORN_REFS', '/home/claude/refs2')


def main():
    out = sys.argv[1]
    need1 = float(sys.argv[2]) if len(sys.argv) > 2 else 99.0
    far_ok = float(sys.argv[3]) if len(sys.argv) > 3 else 0.05
    names = open(os.path.join(HERE, 'scenes.txt')).read().split()
    rows, missing = [], []
    for n in names:
        try:
            r = np.asarray(Image.open(os.path.join(REFS, n + '.png')).convert('RGB'), int)
            o = Image.open(os.path.join(out, n + '.png')).convert('RGB')
            if o.size != (r.shape[1], r.shape[0]):
                missing.append(n + ' (size %dx%d, reference %dx%d)' % (o.size + (r.shape[1], r.shape[0])))
                continue
            d = np.abs(np.asarray(o, int) - r).max(2)
            rows.append((n, (d == 0).mean() * 100, (d <= 1).mean() * 100, (d <= 4).mean() * 100, (d > 16).mean() * 100, int(d.max()), float(d.mean())))
        except Exception as e:  # a missing render or reference fails the run
            missing.append('%s (%s)' % (n, e))
    rows.sort(key=lambda x: (x[2] - 100.0) - x[4])
    fails = [x for x in rows if x[2] < need1 or x[4] > far_ok]
    print('%-26s %7s %7s %7s %7s %4s %6s' % ('scene', 'ident%', '<=1%', '<=4%', '>16%', 'max', 'mean'))
    for x in rows[:20]:
        print('%-26s %7.2f %7.2f %7.2f %7.3f %4d %6.2f%s' % (x + ('  FAIL' if x in fails else '',)))
    if rows:
        a = np.array([x[1:5] for x in rows])
        print('scenes %d missing %d  mean ident %.1f%%  within 1: %.1f%%  within 4: %.1f%%  off by >16: %.3f%%' % ((len(rows), len(missing)) + tuple(a.mean(0))))
    for m in missing:
        print('missing', m)
    print('thresholds within-1 >= %g%%, off-by->16 <= %g%%: %d/%d pass' % (need1, far_ok, len(rows) - len(fails), len(names)))
    ok = not fails and not missing
    print('FULLRES-PASS' if ok else 'FULLRES-FAIL')
    sys.exit(0 if ok else 1)


if __name__ == '__main__':
    main()
