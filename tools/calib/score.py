"""score.py outdir [ENV=val ...]: render every scene in tools/calib/scenes.txt into outdir/<scene>.png
at 128x96, aa 1 (the scoring size), 4 at a time. Cross-platform version of score.sh.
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
def one(n):
    try:
        subprocess.run([exe, os.path.join(scenes, n + '.br3'), os.path.join(out, n + '.png'), '128', '96', '1'],
                       env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=300)
    except Exception as e:
        print('render failed', n, e)
with cf.ThreadPoolExecutor(4) as ex:
    list(ex.map(one, names))
print('rendered', sum(os.path.exists(os.path.join(out, n + '.png')) for n in names), 'of', len(names))
