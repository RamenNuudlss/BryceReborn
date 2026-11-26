#!/bin/bash
# usage: nameprobe.sh scene name... -> m1/t1/m2/t2 of each in-memory object record whose name
# (record+8) matches, read after loading (and rendering, with RENDER_FIRST=secs).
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
NAMES="${@:2}"
cat > /tmp/nameprobe.py <<PY
import gdb, re, struct
names = "$NAMES".split(",")
pid = gdb.selected_inferior().pid; inf = gdb.selected_inferior()
for line in open(f"/proc/{pid}/maps"):
    m = re.match(r"([0-9a-f]+)-([0-9a-f]+) (rw)", line)
    if not m: continue
    lo, hi = int(m.group(1), 16), int(m.group(2), 16)
    if hi > 0x7fff0000 or hi - lo > 64 << 20: continue
    try: mem = bytes(inf.read_memory(lo, hi - lo))
    except Exception: continue
    for nm in names:
        pat = nm.encode() + b"\\0"
        i = mem.find(pat)
        while i >= 8:
            b = i - 8
            if b + 0x1dc <= len(mem):
                f = lambda o, n: [round(x, 4) for x in struct.unpack("<%dd" % n, mem[b+o:b+o+8*n])]
                t2 = f(0x1c4, 3)
                if all(abs(x) < 1e4 for x in t2):
                    print("OBJ", nm, hex(lo+b), "m2", f(0x17c, 9), "t2", t2, "t1", f(0x164, 3))
            i = mem.find(pat, i + 1)
PY
timeout 120 gdb -q -batch -p $PID -ex "source /tmp/nameprobe.py" 2>&1 | grep "^OBJ"
pkill -f "Bryce 3D.exe"
