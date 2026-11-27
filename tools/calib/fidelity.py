"""fidelity.py outdir [min_struct] [max_colour]: per-scene structure (blurred 64x48 luminance
correlation) and colour error (mean |RGB| difference, 0..255) of outdir/<scene>.png against Bryce's
references in REBORN_REFS (default /home/claude/refs2), for every scene in tools/calib/scenes.txt. Prints the worst scenes,
the averages, and FIDELITY-PASS only when every scene meets both thresholds (exit 0); else exit 1."""
import os, sys, numpy as np
from PIL import Image, ImageFilter
out = sys.argv[1]
ms = float(sys.argv[2]) if len(sys.argv) > 2 else 0.95
mc = float(sys.argv[3]) if len(sys.argv) > 3 else 10.0
def load(p, mode): return np.asarray(Image.open(p).convert(mode).resize((64, 48)).filter(ImageFilter.GaussianBlur(1)), float)
def corr(a, b):
    a = a - a.mean(); b = b - b.mean(); return (a * b).sum() / np.sqrt((a * a).sum() * (b * b).sum() + 1e-9)
refs = os.environ.get('REBORN_REFS', '/home/claude/refs2')
root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
rows, missing = [], []
for n in open(os.path.join(root, 'tools', 'calib', 'scenes.txt')).read().split():
    try:
        r, o = os.path.join(refs, n + '.png'), os.path.join(out, n + '.png')
        rows.append((n, corr(load(r, 'L'), load(o, 'L')), np.abs(load(r, 'RGB') - load(o, 'RGB')).mean()))
    except Exception:
        missing.append(n)
fails = [x for x in rows if x[1] < ms or x[2] > mc]
for n, s, c in sorted(rows, key=lambda x: x[1] - x[2] / 100)[:15]:
    print(f"{n:28}{s:7.3f}{c:6.1f}{'  FAIL' if (s < ms or c > mc) else ''}")
print(f"scenes {len(rows)} missing {len(missing)} mean structure {np.mean([x[1] for x in rows]):.4f} mean colour {np.mean([x[2] for x in rows]):.2f}")
print(f"thresholds structure>={ms} colour<={mc}: {len(rows) - len(fails)}/{len(rows)} pass")
ok = not fails and not missing
print("FIDELITY-PASS" if ok else "FIDELITY-FAIL")
sys.exit(0 if ok else 1)
