#!/bin/sh
# Real-Bryce load check for every kind of edit Bryce Reborn saves: each case edits
# arrangingobjectscompleted, saves, renders the saved file in Bryce 3D (Wine, worker.sh) and
# compares it with Bryce's render of the original. Slow (about a minute per case).
# usage: tools/bryce_load_qa.sh [case ...]   (default: all)
cd "$(dirname "$0")/.." || exit 1
S=/home/claude/wineprefix/drive_c/scenes; S2=/home/claude/wineprefix2/drive_c/scenes
export REBORN_BRYCE=/home/claude/wineprefix/drive_c/Bryce3D
pgrep -f "Xvfb :8" > /dev/null || (Xvfb :8 -screen 0 1280x1024x24 > /dev/null 2>&1 &); sleep 1
cases="terrain material sky delete disk group replicate copy"
[ $# -gt 0 ] && cases="$*"
fail=0
for c in $cases; do
  case $c in
    terrain)   script="pick:300,180;terrain;top:elev smoothing;tok;save" ;;
    material)  script="pick:520,400;matlab;labvalue:6,60;labok;save" ;;
    sky)       script="tab:2;sky:haze intensity,30/0;save" ;;
    delete)    script="select:4;delete;save" ;;
    disk)      script="create:disk;save" ;;
    group)     script="select:4,0;cmd:grup;save" ;;
    replicate) script="select:3;cmd:mrep;form:quanity,2;formok;save" ;;
    copy)      script="select:4;cmd:copy;cmd:pste;save" ;;
    *) echo "unknown case $c"; continue ;;
  esac
  cp $S/arrangingobjectscompleted.br3 /tmp/qa_$c.br3; rm -f "/tmp/qa_$c (Bryce Reborn).br3"
  REBORN_SNAPSHOT=/tmp/qa.ppm REBORN_SCRIPT="$script" timeout 600 target/release/bryce-reborn /tmp/qa_$c.br3 > /tmp/qa_$c.log 2>&1
  if [ ! -f "/tmp/qa_$c (Bryce Reborn).br3" ]; then echo "FAIL  $c: not saved"; fail=1; continue; fi
  cp "/tmp/qa_$c (Bryce Reborn).br3" $S2/qa_$c.br3
  rm -f /home/claude/refs2/qa_$c.png /home/claude/wineprefix2/drive_c/renders/qa_$c.bmp
  (cd /home/claude && timeout 590 ./worker.sh 2 8 640 qa_$c > /dev/null 2>&1)
  python3 - "$c" <<'PY' || fail=1
import sys, numpy as np
from PIL import Image
c = sys.argv[1]
try:
    a = np.asarray(Image.open(f'/home/claude/refs2/qa_{c}.png').convert('L'), float)
except Exception:
    print(f"FAIL  {c}: Bryce produced no render (crash or hang)"); sys.exit(1)
r = np.asarray(Image.open('/home/claude/refs2/arrangingobjectscompleted.png').convert('L').resize(a.shape[::-1]), float)
k = np.corrcoef(a.ravel(), r.ravel())[0, 1]
ok = k > 0.6
print(f"{'PASS' if ok else 'FAIL'}  {c}: Bryce renders it (correlation with the original {k:.3f})")
sys.exit(0 if ok else 1)
PY
done
[ $fail = 0 ] && echo "BRYCE-LOAD-QA-PASS" || echo "BRYCE-LOAD-QA: some cases failed"
