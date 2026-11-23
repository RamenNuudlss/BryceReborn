"""Side-by-side: original Bryce 3D render (left) vs Hoodoo (right) for every reference."""
import glob, os, subprocess, sys
from PIL import Image, ImageDraw
SC = '/home/claude/wineprefix/drive_c/scenes'
OUT = '/home/claude/cmp'; os.makedirs(OUT, exist_ok=True)
names = sys.argv[1:] or sorted(os.path.basename(p)[:-4] for p in glob.glob('/home/claude/refs/*.png'))
rows = []
for n in names:
    ref = f'/home/claude/refs/{n}.png'
    if not os.path.exists(ref) or not os.path.exists(f'{SC}/{n}.br3'):
        continue
    r = Image.open(ref).convert('RGB'); w, h = r.size
    hp = f'{OUT}/{n}_hoodoo.png'
    p = subprocess.run(['/home/claude/hoodoo/target/release/hoodoo-render', f'{SC}/{n}.br3', hp, str(w), str(h), '1'], capture_output=True, text=True)
    if not os.path.exists(hp):
        print(n, 'FAILED', p.stderr[-300:]); continue
    o = Image.open(hp).convert('RGB')
    sbs = Image.new('RGB', (w * 2 + 8, h + 18), 'black'); sbs.paste(r, (0, 18)); sbs.paste(o, (w + 8, 18))
    d = ImageDraw.Draw(sbs); d.text((4, 3), f'{n}: Bryce 3D (1997)', fill='white'); d.text((w + 12, 3), 'Hoodoo', fill='white')
    sbs.save(f'{OUT}/{n}_cmp.png'); rows.append(f'{OUT}/{n}_cmp.png')
    # mean abs error per channel
    import numpy as np
    e = np.abs(np.asarray(r, float) - np.asarray(o, float)).mean()
    print(f'{n:28} err {e:6.1f}')
