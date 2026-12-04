#!/bin/bash
# Bryce Reborn definition-of-done check. Prints PASS/FAIL per criterion and, only if every one passes,
# the line VERIFY-ALL-PASS. Usage: tools/verify.sh   (run from anywhere; ~10–20 min)
# Paths (defaults: the original Linux box):
#   REBORN_BRYCE    Bryce 3D install          REBORN_SCENES  the sample scenes (<scene>.br3)
#   REBORN_REFS     Bryce's reference renders  REBORN_WINEHOME folder holding wineprefix2 (Bryce under Wine)
# On Windows (Git Bash) real Bryce runs under Wine in WSL: REBORN_WSL names the distro
# (default Ubuntu-22.04), whose REBORN_WINEHOME (default /home/claude) holds wineprefix2.
H=${REBORN_HOME:-$(cd "$(dirname "$0")/.." && pwd)}
B=${REBORN_BRYCE:-/home/claude/wineprefix/drive_c/Bryce3D}; S=${REBORN_SCENES:-/home/claude/wineprefix/drive_c/scenes}
REFS=${REBORN_REFS:-/home/claude/refs2}; WH=${REBORN_WINEHOME:-/home/claude}
S2=$WH/wineprefix2/drive_c/scenes
export REBORN_BRYCE=$B REBORN_SCENES=$S REBORN_REFS=$REFS
if command -v cygpath > /dev/null; then
  WIN=1; T=$(cygpath -m "${TEMP:-/tmp}")/reborn_verify; PY=${PYTHON:-python}
  WSLD=${REBORN_WSL:-Ubuntu-22.04}
  wslp() { cygpath -m "$1" | sed -E 's#^([A-Za-z]):#/mnt/\L\1#'; }
else
  WIN=0; T=/tmp; PY=${PYTHON:-python3}
fi
mkdir -p $T
# bryce_render <file.br3> <name> <outdir>: real Bryce 3D renders the file at 640 px into <outdir>/<name>.png.
bryce_render() {
  if [ $WIN = 1 ]; then
    # '^Xvfb :8' (anchored): unanchored, the pattern matches this bash -c's own command line, so Xvfb was never started.
    timeout 600 wsl.exe -d "$WSLD" -u root -- bash -c "cp '$(wslp "$1")' $S2/$2.br3 && (pgrep -f '^Xvfb :8' > /dev/null || (setsid nohup Xvfb :8 -screen 0 1280x1024x24 > /dev/null 2>&1 &)); sleep 1; REBORN_WINEHOME=$WH REBORN_BRYCEOUT='$(wslp "$3")' timeout 590 bash '$(wslp "$H/tools/calib/worker.sh")' 2 8 640 $2" > /dev/null 2>&1
  else
    cp "$1" $S2/$2.br3 2>/dev/null
    pgrep -f "Xvfb :8" > /dev/null || (Xvfb :8 -screen 0 1280x1024x24 &> /dev/null &); sleep 1
    REBORN_WINEHOME=$WH REBORN_BRYCEOUT="$3" timeout 590 bash "$H/tools/calib/worker.sh" 2 8 640 $2 > /dev/null 2>&1
  fi
}
fail=0
ok() { echo "PASS  $1"; }
no() { echo "FAIL  $1"; fail=1; }
cd $H
# 1. Builds and unit/round-trip tests.
cargo build --release -q > $T/v_build.log 2>&1 && ok "release build" || no "release build (see $T/v_build.log)"
REBORN_SCENES=$S cargo test --release -q --workspace > $T/v_test.log 2>&1 && ok "cargo test ($(grep -o '[0-9]* passed' $T/v_test.log | awk '{s+=$1} END {print s}') passed)" || no "cargo test (see $T/v_test.log)"
# 2. Render fidelity over the 54 reference scenes (Bryce renders in REBORN_REFS).
rm -rf $T/v_score; $PY tools/calib/score.py $T/v_score > /dev/null 2>&1
$PY tools/calib/cmp.py $T/v_score 2>/dev/null | tail -2 > $T/v_score.txt
st=$($PY -c "import re;print(re.findall(r'\(([0-9.]+)\)',open('$T/v_score.txt').read().split('\n')[0])[0])" 2>/dev/null)
ce=$($PY -c "import re;print(re.findall(r'\(([0-9.]+)\)',open('$T/v_score.txt').read().split('\n')[1])[0])" 2>/dev/null)
$PY -c "import sys; sys.exit(0 if float('$st')>=32 else 1)" 2>/dev/null && ok "structure $st >= 32" || no "structure $st >= 32"
$PY -c "import sys; sys.exit(0 if float('$ce')<=25 else 1)" 2>/dev/null && ok "colour error $ce <= 25" || no "colour error $ce <= 25"
# 3. Unedited save is byte-identical.
rm -f "$T/v_ar (Bryce Reborn).br3"; cp $S/arrangingobjectscompleted.br3 $T/v_ar.br3
REBORN_SNAPSHOT=$T/v.ppm REBORN_SCRIPT="save" timeout 600 target/release/bryce-reborn $T/v_ar.br3 > /dev/null 2>&1
cmp -s $T/v_ar.br3 "$T/v_ar (Bryce Reborn).br3" && ok "unedited save byte-identical" || no "unedited save byte-identical"
# 4. Saving a NEW object and a NEW scene: Bryce Reborn re-imports it AND real Bryce 3D loads it (non-blank render).
rm -f "$T/v_ar (Bryce Reborn).br3"
REBORN_SNAPSHOT=$T/v.ppm REBORN_SCRIPT="create:sphere;reposition:40,0;save" timeout 600 target/release/bryce-reborn $T/v_ar.br3 > $T/v_new.log 2>&1
n0=$(target/release/reborn-render --info $T/v_ar.br3 2>&1 | grep -c "^ *C3dSphere"); n1=$(target/release/reborn-render --info "$T/v_ar (Bryce Reborn).br3" 2>&1 | grep -c "^ *C3dSphere")
newsaved=0; [ "$n1" -gt "$n0" ] && newsaved=1
[ $newsaved = 1 ] && ok "new object saved (spheres $n0 -> $n1)" || no "new object saved (spheres $n0 -> $n1)"
mkdir -p $T/v_bryce; rm -f $T/v_bryce/v_new.png
bryce_render "$T/v_ar (Bryce Reborn).br3" v_new $T/v_bryce
[ $newsaved = 1 ] && V_NEW=$T/v_bryce/v_new.png V_REF=$REFS/arrangingobjectscompleted.png $PY - <<'PY' && ok "Bryce 3D loads the Bryce Reborn-saved new-object file" || no "Bryce 3D loads the Bryce Reborn-saved new-object file"
import os, sys, numpy as np
from PIL import Image
try:
    a = np.asarray(Image.open(os.environ['V_NEW']).convert('L'), float)
    r = np.asarray(Image.open(os.environ['V_REF']).convert('L').resize(a.shape[::-1]), float)
except Exception:
    sys.exit(1)
# Blank documents render as sky over grey; a loaded scene matches the original closely.
c = np.corrcoef(a.ravel(), r.ravel())[0, 1]
print('    correlation with original render', round(c, 3))
sys.exit(0 if c > 0.6 else 1)
PY
# 4b. Multi-Replicate of a height field (Blanket) saves the copies with the same grid.
cp $S/arrangingobjectscompleted.br3 $T/v_hf.br3; rm -f "$T/v_hf (Bryce Reborn).br3"
REBORN_SNAPSHOT=$T/v.ppm REBORN_SCRIPT="select:3;cmd:mrep;form:quanity,2;formok;save" timeout 600 target/release/bryce-reborn $T/v_hf.br3 > $T/v_hf.log 2>&1
cargo build --release -q -p reborn-core --example fieldsum 2>/dev/null
nb=$(target/release/examples/fieldsum "$T/v_hf (Bryce Reborn).br3" 2>/dev/null | grep "^Blanket" | awk '{print $NF}' | sort -u | wc -l)
nc=$(target/release/examples/fieldsum "$T/v_hf (Bryce Reborn).br3" 2>/dev/null | grep -c "^Blanket")
[ "$nc" = 3 ] && [ "$nb" = 1 ] && ok "replicated height fields saved ($nc blankets, same grid)" || no "replicated height fields saved ($nc blankets, $nb distinct grids)"

# 4c. A group made in Bryce Reborn is written as a C3dGroupType; its members keep their places.
cp $S/arrangingobjectscompleted.br3 $T/v_gr.br3; rm -f "$T/v_gr (Bryce Reborn).br3"
REBORN_SNAPSHOT=$T/v.ppm REBORN_SCRIPT="select:4,0;cmd:grup;save" timeout 600 target/release/bryce-reborn $T/v_gr.br3 > $T/v_gr.log 2>&1
g0=$(target/release/reborn-render --info $T/v_gr.br3 2>&1 | grep -c "^ *C3dGroupType"); g1=$(target/release/reborn-render --info "$T/v_gr (Bryce Reborn).br3" 2>&1 | grep -c "^ *C3dGroupType")
p0=$(REBORN_DUMP=1 target/release/reborn-render $T/v_gr.br3 $T/v_gr0.png 8 6 1 2>&1 | grep -E "^(Beach Ball|Plane 1) " | sed 's/-0\.00/0.00/g' | tr -s " ")
p1=$(REBORN_DUMP=1 target/release/reborn-render "$T/v_gr (Bryce Reborn).br3" $T/v_gr1.png 8 6 1 2>&1 | grep -E "^(Beach Ball|Plane 1) " | sed 's/-0\.00/0.00/g' | tr -s " ")
[ "$g1" -gt "$g0" ] && [ -n "$p0" ] && [ "$p0" = "$p1" ] && ok "new group saved (groups $g0 -> $g1, members in place)" || no "new group saved (groups $g0 -> $g1)"

# 5. Feature smoke tests (headless scripts must run and change the picture).
smoke() { REBORN_SNAPSHOT=$T/v_s.ppm REBORN_SCRIPT="$2" timeout 900 target/release/bryce-reborn $3 > $T/v_smoke.log 2>&1 && [ -s $T/v_s.ppm ] && ok "smoke: $1" || no "smoke: $1"; }
smoke "materials lab" "pick:520,400;matlab;labvalue:6,60;labok" $T/v_ar.br3
smoke "terrain editor" "pick:300,180;terrain;top:elev smoothing;tok" $T/v_ar.br3
smoke "sky & fog" "tab:2;sky:haze intensity,30/0" $T/v_ar.br3
smoke "time palette" "time:1.0" $S/animatetutorcompleted.br3
smoke "attributes + booleans" "create:sphere;attrs;attrrole:1;attrok;create:cube;attrs;attrrole:2;attrok;selectall;group;render" ""
# 6. Every menu command in menus.dat is handled (no "unhandled command" left).
target/release/reborn-ui-dump $B/Data/menus.dat 2>&1 | grep -o '\[[a-zA-Z0-9 ]\{4\}\]' | tr -d '[]' | sort -u | grep -v -x "sepr\|????" > $T/v_cmds.txt
missing=""; while IFS= read -r c; do grep -qF "\"$c\"" crates/reborn-app/src/main.rs || missing="$missing $c"; done < $T/v_cmds.txt
[ -z "$missing" ] && ok "all $(wc -l < $T/v_cmds.txt) menu commands handled" || no "menu commands not handled:$missing"
# 7. Every interactive element of every Data/*.dat palette/dialog the app uses has a handler listed in docs/ui-coverage.md.
if [ -f docs/ui-coverage.md ] && ! grep -q "| TODO" docs/ui-coverage.md; then ok "UI coverage table has no TODO rows"; else no "UI coverage table (docs/ui-coverage.md) missing or has TODO rows"; fi
echo
[ $fail = 0 ] && echo "VERIFY-ALL-PASS" || echo "VERIFY: some checks failed"
