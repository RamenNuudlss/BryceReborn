#!/bin/bash
# usage: basisprobe.sh scene -> every in-memory 3x3 orthonormal basis followed by a position
# (camera / object frames Bryce built after loading the scene).
P=/home/claude/wineprefix2; export DISPLAY=:8
S=$1
pkill -f "Bryce 3D.exe"; sleep 2; rm -f $P/drive_c/renders/bp.bmp
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe' 'C:\\scenes\\$S.br3'" >/dev/null 2>&1 &)
sleep 30; xdotool key Escape; sleep 1
if [ -n "$RENDER_FIRST" ]; then
  hc(){ xdotool mousemove $1 $2; sleep 0.4; xdotool click 1; }
  xdotool mousemove 400 5; sleep 1; import -window root -crop 640x120+0+0 /tmp/mb_bp.png
  MY=$(python3 /home/claude/menubar.py /tmp/mb_bp.png); [ "$MY" -lt 0 ] && MY=36
  hc 14 $MY; sleep 1.2; xdotool key Up; sleep 0.4; xdotool key Up; sleep 0.6; xdotool key Return; sleep 3
  xdotool type --delay 50 "64"; xdotool key Tab; sleep 0.5; hc 758 629; sleep 2.5
  hc 636 589; xdotool key End shift+Home BackSpace; xdotool type --delay 60 "C:\\renders\\bp.bmp"; xdotool key Return
  sleep ${RENDER_FIRST}
fi
PID=$(pgrep -x "Bryce 3D.exe" | head -1)
cat > /tmp/basisprobe.py <<PY
import gdb, re, struct, math
pid = gdb.selected_inferior().pid; inf = gdb.selected_inferior()
seen = set()
for line in open(f"/proc/{pid}/maps"):
    m = re.match(r"([0-9a-f]+)-([0-9a-f]+) (rw)", line)
    if not m: continue
    lo, hi = int(m.group(1), 16), int(m.group(2), 16)
    if hi > 0x7fff0000 or hi - lo > 64 << 20: continue
    try: mem = bytes(inf.read_memory(lo, hi - lo))
    except Exception: continue
    for o in range(0, len(mem) - 96, 8):
        b = mem[o:o+96]
        v = struct.unpack("<12d", b)
        if any(x != x or abs(x) > 1e4 for x in v): continue
        r, u, f, p = v[0:3], v[3:6], v[6:9], v[9:12]
        n = lambda a: a[0]*a[0]+a[1]*a[1]+a[2]*a[2]
        d = lambda a, c: a[0]*c[0]+a[1]*c[1]+a[2]*c[2]
        if abs(n(r)-1) < 1e-3 and abs(n(u)-1) < 1e-3 and abs(n(f)-1) < 1e-3 and abs(d(r,u)) < 1e-3 and abs(d(r,f)) < 1e-3 and abs(d(u,f)) < 1e-3 and n(p) > 1e-4:
            key = tuple(round(x, 3) for x in v)
            if key in seen: continue
            seen.add(key)
            print("BASIS", hex(lo+o), "r", [round(x,4) for x in r], "u", [round(x,4) for x in u], "f", [round(x,4) for x in f], "p", [round(x,3) for x in p])
PY
timeout 120 gdb -q -batch -p $PID -ex "source /tmp/basisprobe.py" 2>&1 | grep "^BASIS"
pkill -f "Bryce 3D.exe"
