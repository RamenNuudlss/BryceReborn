"""score.py outdir [ENV=val ...]: render every scene in tools/calib/scenes.txt into outdir/<scene>.png,
aa 1, 4 at a time. Cross-platform version of score.sh.
Render size: Bryce's own render size for that scene, i.e. the size of its reference render in REBORN_REFS
(sampling parity: the references are Bryce renders at 640 px wide, or the document size), so the
renderer samples the scene where Bryce did; 128x96 when no reference is available or REBORN_SCORE128 is set.
Paths come from the environment (defaults are this repo's layout on the Linux box):
  REBORN_SCENES  folder holding <scene>.br3        (default /home/claude/wineprefix/drive_c/scenes)
  REBORN_BRYCE   the Bryce 3D install (Bryce 3D.exe) (default /home/claude/wineprefix/drive_c/Bryce3D)
  REBORN_RENDER  the renderer binary                (default target/release/reborn-render[.exe])"""
import os, sys, subprocess, concurrent.futures as cf
root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
out = sys.argv[1]
extra = dict(a.split('=', 1) for a in sys.argv[2:])
scenes = os.environ.get('REBORN_SCENES', '/home/claude/wineprefix/drive_c/scenes')
exe = os.environ.get('REBORN_RENDER') or os.path.join(root, 'target', 'release', 'reborn-render' + ('.exe' if os.name == 'nt' else ''))
env = dict(os.environ, REBORN_BRYCE=os.environ.get('REBORN_BRYCE', '/home/claude/wineprefix/drive_c/Bryce3D'), **extra)
os.makedirs(out, exist_ok=True)
names = open(os.path.join(root, 'tools', 'calib', 'scenes.txt')).read().split()
refs = os.environ.get('REBORN_REFS', '/home/claude/refs2')
def size(n):
    if os.environ.get('REBORN_SCORE128'):
        return 128, 96
    try:
        from PIL import Image
        return Image.open(os.path.join(refs, n + '.png')).size
    except Exception:
        return 128, 96
def one(n):
    try:
        w, h = size(n)
        e = dict(env, REBORN_KEEPSIZE='1') if (w, h) != (128, 96) else env
        subprocess.run([exe, os.path.join(scenes, n + '.br3'), os.path.join(out, n + '.png'), str(w), str(h), '1'],
                       env=e, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=3600)
    except Exception as e:
        print('render failed', n, e)
with cf.ThreadPoolExecutor(4) as ex:
    list(ex.map(one, names))
print('rendered', sum(os.path.exists(os.path.join(out, n + '.png')) for n in names), 'of', len(names))
