#!/bin/bash
# usage: memdump.sh scene hexpattern back from to -> for every in-memory copy of the pattern, the f32
# values at (copy - back + from .. to), i.e. object offsets when back is the pattern's offset.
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
PAT=$2; BACK=$3; FROM=$4; TO=$5
cat > /tmp/memdump.py <<PY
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
        base = i - $BACK
        if base >= 0 and base + $TO <= len(mem):
            print("COPY", hex(lo + base))
            for o in range($FROM, $TO, 12):
                f = struct.unpack("<3f", mem[base+o:base+o+12])
                print("  F +%d (%#x)" % (o, o), [round(x, 4) for x in f])
        i = mem.find(pat, i + 1)
PY
timeout 120 gdb -q -batch -p $PID -ex "source /tmp/memdump.py" 2>&1 | grep -E "^COPY|^  F"
pkill -f "Bryce 3D.exe"
