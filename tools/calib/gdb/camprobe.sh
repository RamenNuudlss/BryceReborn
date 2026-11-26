#!/bin/bash
# usage: camprobe.sh scene posx_le_hex -> prints the doubles around every in-memory copy of the
# camera position after Bryce has loaded the scene (to see which view vectors it built).
P=/home/claude/wineprefix2; export DISPLAY=:8
S=$1; PX=$2
pkill -f "Bryce 3D.exe"; sleep 2
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe' 'C:\\scenes\\$S.br3'" >/dev/null 2>&1 &)
sleep 30; xdotool key Escape; sleep 1
PID=$(pgrep -x "Bryce 3D.exe" | head -1)
cat > /tmp/camprobe.py <<PY
import gdb, re, struct
pid = gdb.selected_inferior().pid; inf = gdb.selected_inferior()
px = bytes.fromhex("$PX")
for line in open(f"/proc/{pid}/maps"):
    m = re.match(r"([0-9a-f]+)-([0-9a-f]+) (rw)", line)
    if not m: continue
    lo, hi = int(m.group(1), 16), int(m.group(2), 16)
    if hi > 0x7fff0000 or hi - lo > 64 << 20: continue
    try: mem = bytes(inf.read_memory(lo, hi - lo))
    except Exception: continue
    i = mem.find(px)
    while i != -1:
        a = lo + i
        blob = mem[max(0, i - 0x60):i + 0x30]
        vals = [round(struct.unpack("<d", blob[o:o+8])[0], 4) for o in range(0, len(blob) - 7, 8)]
        print("AT", hex(a), vals)
        i = mem.find(px, i + 1)
PY
timeout 60 gdb -q -batch -p $PID -ex "source /tmp/camprobe.py" 2>&1 | grep "^AT"
pkill -f "Bryce 3D.exe"
