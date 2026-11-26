#!/bin/bash
# usage: camtrace.sh scene posx_le_hex pitch_le_hex
# Opens the scene in Bryce, finds the camera object in memory by its position x (little-endian f64 bytes),
# watches reads of its orientation (0x284), placement matrix (0x17c) and position (0x1c4) words while
# Bryce renders, and logs each reading instruction to /tmp/camtrace_<scene>.log.
P=/home/claude/wineprefix2; export DISPLAY=:8
S=$1; PX=$2; PITCH=$3
pkill -f "Bryce 3D.exe"; sleep 2
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe' 'C:\\scenes\\$S.br3'" >/dev/null 2>&1 &)
sleep 30; xdotool key Escape; sleep 1
PID=$(pgrep -x "Bryce 3D.exe" | head -1); echo "pid $PID"
cat > /tmp/camtrace.py <<PY
import gdb, re
pid = gdb.selected_inferior().pid
px = bytes.fromhex("$PX"); pitch = bytes.fromhex("$PITCH")
inf = gdb.selected_inferior()
bases = []
for line in open(f"/proc/{pid}/maps"):
    m = re.match(r"([0-9a-f]+)-([0-9a-f]+) (rw)", line)
    if not m: continue
    lo, hi = int(m.group(1), 16), int(m.group(2), 16)
    if hi > 0x7fff0000 or hi - lo > 64 << 20: continue
    try: mem = bytes(inf.read_memory(lo, hi - lo))
    except Exception: continue
    i = mem.find(px)
    while i != -1:
        b = lo + i - 0x1c4
        try:
            if bytes(inf.read_memory(b + 0x284, 8)) == pitch: bases.append(b)
        except Exception: pass
        i = mem.find(px, i + 1)
print("CAMERA BASES", [hex(b) for b in bases])
hits = {"px": [], "pitch": []}
for line in open(f"/proc/{pid}/maps"):
    m = re.match(r"([0-9a-f]+)-([0-9a-f]+) (rw)", line)
    if not m: continue
    lo, hi = int(m.group(1), 16), int(m.group(2), 16)
    if hi > 0x7fff0000 or hi - lo > 64 << 20: continue
    try: mem = bytes(inf.read_memory(lo, hi - lo))
    except Exception: continue
    for k, pat in (("px", px), ("pitch", pitch)):
        i = mem.find(pat)
        while i != -1 and len(hits[k]) < 40:
            hits[k].append(lo + i); i = mem.find(pat, i + 1)
print("PX HITS", [hex(h) for h in hits["px"]])
print("PITCH HITS", [hex(h) for h in hits["pitch"]])
import struct
for h in hits["px"]:
    try: blob = bytes(inf.read_memory(h - 0x200, 0x400))
    except Exception: continue
    vals = []
    for o in range(0, 0x400 - 8, 4):
        v = struct.unpack("<d", blob[o:o+8])[0]
        if v == v and 0.30 < abs(v) < 0.45 or (v == v and 2.4 < abs(v) < 2.6):
            vals.append(f"{o - 0x200:+#x}={v:.5f}")
        f = struct.unpack("<f", blob[o:o+4])[0]
        if f == f and 0.372 < abs(f) < 0.374:
            vals.append(f"f32{o - 0x200:+#x}={f:.5f}")
    print("AROUND", hex(h), vals[:30])
if bases:
    b = bases[0]
    for off in (0x288, 0x180, 0x1c8):
        gdb.execute(f"rwatch *(int*){b + off:#x}")
PY
cat > /tmp/camtrace.gdb <<G
set pagination off
handle SIGUSR1 SIGUSR2 SIG34 SIG35 SIGSEGV nostop noprint pass
source /tmp/camtrace.py
python
import gdb
seen = {}
def stop_handler(ev):
    if isinstance(ev, gdb.BreakpointEvent) or isinstance(ev, gdb.SignalEvent) is False:
        try:
            pc = int(gdb.parse_and_eval("\$pc"))
            ret = int(gdb.parse_and_eval("*(unsigned int*)\$esp"))
            k = pc
            seen[k] = seen.get(k, 0) + 1
            if seen[k] <= 3:
                print(f"HIT pc={pc:#x} [esp]={ret:#x} count={seen[k]}")
        except Exception as e:
            print("ERR", e)
gdb.events.stop.connect(stop_handler)
end
python
import gdb, time
for n in range(400):
    try:
        gdb.execute("continue")
    except Exception as e:
        print("cont err", e); break
end
G
(timeout 240 gdb -q -batch -p $PID -x /tmp/camtrace.gdb > /tmp/camtrace_$S.log 2>&1 &)
sleep 12
# Render (same menu path as worker.sh): File menu -> render to disk.
hc(){ xdotool mousemove $1 $2; sleep 0.4; xdotool click 1; }
xdotool mousemove 400 5; sleep 1; import -window root -crop 640x120+0+0 /tmp/mb_ct.png
MY=$(python3 /home/claude/menubar.py /tmp/mb_ct.png); [ "$MY" -lt 0 ] && MY=36
hc 14 $MY; sleep 1.2; xdotool key Up; sleep 0.4; xdotool key Up; sleep 0.6; xdotool key Return; sleep 3
xdotool type --delay 50 "160"; xdotool key Tab; sleep 0.5; hc 758 629; sleep 2.5
hc 636 589; xdotool key End shift+Home BackSpace; xdotool type --delay 60 "C:\\renders\\ct.bmp"; xdotool key Return
sleep 40
pkill -f "Bryce 3D.exe"
