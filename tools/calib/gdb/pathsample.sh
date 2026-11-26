#!/bin/bash
# usage: pathsample.sh scene fx fy fz steps
# Opens the scene, goes to the start of the animation, then steps one frame at a time; after each
# step reads every in-memory frame whose forward vector is (fx, fy, fz) and prints its position.
P=/home/claude/wineprefix2; export DISPLAY=:8
S=$1; FX=$2; FY=$3; FZ=$4; N=${5:-12}
pkill -f "Bryce 3D.exe"; sleep 2
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe' 'C:\\scenes\\$S.br3'" >/dev/null 2>&1 &)
sleep 30; xdotool key Escape; sleep 1
PID=$(pgrep -x "Bryce 3D.exe" | head -1)
cat > /tmp/pathsample.py <<PY
import gdb, re, struct
pid = gdb.selected_inferior().pid; inf = gdb.selected_inferior()
lo_b = ($FX); out = set()
for line in open(f"/proc/{pid}/maps"):
    m = re.match(r"([0-9a-f]+)-([0-9a-f]+) (rw)", line)
    if not m: continue
    lo, hi = int(m.group(1), 16), int(m.group(2), 16)
    if hi > 0x7fff0000 or hi - lo > 64 << 20: continue
    try: mem = bytes(inf.read_memory(lo, hi - lo))
    except Exception: continue
    for o in range(0, len(mem) - 96, 8):
        v = struct.unpack("<12d", mem[o:o+96])
        if any(x != x or abs(x) > 1e4 for x in v): continue
        r, u, f, p = v[0:3], v[3:6], v[6:9], v[9:12]
        n = lambda a: a[0]*a[0]+a[1]*a[1]+a[2]*a[2]
        d = lambda a, c: a[0]*c[0]+a[1]*c[1]+a[2]*c[2]
        if abs(n(r)-1) < 1e-3 and abs(n(u)-1) < 1e-3 and abs(n(f)-1) < 1e-3 and abs(d(r,u)) < 1e-3 and abs(d(u,f)) < 1e-3:
            if lo_b[0] <= p[0] <= lo_b[1] and lo_b[2] <= p[1] <= lo_b[3] and lo_b[4] <= p[2] <= lo_b[5]:
                out.add((tuple(round(x, 4) for x in p), tuple(round(x, 3) for x in f)))
print("POS", sorted(out))
PY
hc(){ xdotool mousemove $1 $2; sleep 0.4; xdotool click 1; }
hc 640 762; sleep 3
for k in $(seq 0 $N); do
  echo "STEP $k"
  timeout 60 gdb -q -batch -p $PID -ex "source /tmp/pathsample.py" 2>&1 | grep "^POS"
  hc 739 762; sleep 3
done
pkill -f "Bryce 3D.exe"
