#!/bin/bash
# usage: vecprobe.sh scene hexpattern -> every in-memory copy of the pattern, and the unit 3-double
# vectors within 2 KB after it (read after rendering with RENDER_FIRST=secs).
P=/home/claude/wineprefix2; export DISPLAY=:8
S=$1
pkill -f "Bryce 3D.exe"; sleep 2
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
PAT=$2
cat > /tmp/vecprobe.py <<PY
import gdb, re, struct
pat = bytes.fromhex("$PAT")
pid = gdb.selected_inferior().pid; inf = gdb.selected_inferior()
for line in open(f"/proc/{pid}/maps"):
    m = re.match(r"([0-9a-f]+)-([0-9a-f]+) (rw)", line)
    if not m: continue
    lo, hi = int(m.group(1), 16), int(m.group(2), 16)
    if hi > 0x7fff0000 or hi - lo > 64 << 20: continue
    try: mem = bytes(inf.read_memory(lo, hi - lo))
    except Exception: continue
    i = mem.find(pat)
    while i >= 0:
        print("COPY", hex(lo + i))
        a = max(0, i - 1200)
        for o in range(a, min(len(mem) - 24, i + 2048), 4):
            v = struct.unpack("<3d", mem[o:o+24])
            n = sum(x*x for x in v)
            if abs(n - 1) < 1e-6 and all(abs(x) < 0.9999 for x in v):
                print("  VEC +%d" % (o - i), [round(x, 4) for x in v])
        i = mem.find(pat, i + 1)
PY
timeout 120 gdb -q -batch -p $PID -ex "source /tmp/vecprobe.py" 2>&1 | grep -E "^COPY|^  VEC"
pkill -f "Bryce 3D.exe"
