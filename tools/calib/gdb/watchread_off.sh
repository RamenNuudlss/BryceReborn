#!/bin/bash
# usage: [OFF=bytes] watchread_off.sh scene value_le_hex [render_seconds]: watchread.sh with the watched offset into the pattern settable (default 4).
# Opens the scene in Bryce, finds every in-memory copy of an 8-byte value, sets read watchpoints on
# up to 4 of them, renders, and logs the instructions that read them to /tmp/watchread_<scene>.log.
P=/home/claude/wineprefix2; export DISPLAY=:8
S=$1; V=$2; RS=${3:-60}
pkill -f "Bryce 3D.exe"; sleep 2
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe' 'C:\\scenes\\$S.br3'" >/dev/null 2>&1 &)
sleep 30; xdotool key Escape; sleep 1
PID=$(pgrep -x "Bryce 3D.exe" | head -1)
if [ -n "$PRE" ]; then
  # Render once first so values computed at render time exist before the watchpoints go in.
  hc0(){ xdotool mousemove $1 $2; sleep 0.4; xdotool click 1; }
  rm -f $P/drive_c/renders/wrpre.bmp
  xdotool mousemove 400 5; sleep 1; import -window root -crop 640x120+0+0 /tmp/mb_wr0.png
  MY0=$(python3 /home/claude/menubar.py /tmp/mb_wr0.png); [ "$MY0" -lt 0 ] && MY0=36
  hc0 14 $MY0; sleep 1.2; xdotool key Up; sleep 0.4; xdotool key Up; sleep 0.6; xdotool key Return; sleep 3
  xdotool type --delay 50 "64"; xdotool key Tab; sleep 0.5; hc0 758 629; sleep 2.5
  hc0 636 589; xdotool key End shift+Home BackSpace; xdotool type --delay 60 "C:\\renders\\wrpre.bmp"; xdotool key Return
  sleep $PRE
fi
cat > /tmp/watchread.py <<PY
import gdb, re
pid = gdb.selected_inferior().pid; inf = gdb.selected_inferior()
pat = bytes.fromhex("$V"); hits = []
for line in open(f"/proc/{pid}/maps"):
    m = re.match(r"([0-9a-f]+)-([0-9a-f]+) (rw)", line)
    if not m: continue
    lo, hi = int(m.group(1), 16), int(m.group(2), 16)
    if hi > 0x7fff0000 or hi - lo > 64 << 20: continue
    try: mem = bytes(inf.read_memory(lo, hi - lo))
    except Exception: continue
    i = mem.find(pat)
    while i != -1:
        hits.append(lo + i); i = mem.find(pat, i + 1)
print("COPIES", [hex(h) for h in hits])
for h in ([int(a, 16) for a in "${ADDRS:-}".split()] or [x for x in hits if x > 0x1000000])[:4]:
    gdb.execute(f"rwatch *(int*){h + (0 if "${ADDRS:-}" else ${OFF:-4}):#x}")
seen = {}
def on_stop(ev):
    try:
        pc = int(gdb.parse_and_eval("\$pc")); seen[pc] = seen.get(pc, 0) + 1
        if seen[pc] <= 2:
            ret = int(gdb.parse_and_eval("*(unsigned int*)\$esp"))
            print(f"READ pc={pc:#x} [esp]={ret:#x} n={seen[pc]}")
    except Exception as e:
        print("ERR", e)
gdb.events.stop.connect(on_stop)
PY
cat > /tmp/watchread.gdb <<G
set pagination off
handle SIGUSR1 SIGUSR2 SIG34 SIG35 SIGSEGV nostop noprint pass
source /tmp/watchread.py
python
for n in range(300):
    try: gdb.execute("continue")
    except Exception as e: print("cont", e); break
end
G
(timeout $((RS+60)) gdb -q -batch -p $PID -x /tmp/watchread.gdb > /tmp/watchread_$S.log 2>&1 &)
sleep 10
hc(){ xdotool mousemove $1 $2; sleep 0.4; xdotool click 1; }
if [ -n "$CLICKS" ]; then
  for xy in $CLICKS; do hc ${xy%,*} ${xy#*,}; sleep 4; done
else
xdotool mousemove 400 5; sleep 1; import -window root -crop 640x120+0+0 /tmp/mb_wr.png
MY=$(python3 /home/claude/menubar.py /tmp/mb_wr.png); [ "$MY" -lt 0 ] && MY=36
hc 14 $MY; sleep 1.2; xdotool key Up; sleep 0.4; xdotool key Up; sleep 0.6; xdotool key Return; sleep 3
xdotool type --delay 50 "64"; xdotool key Tab; sleep 0.5; hc 758 629; sleep 2.5
hc 636 589; xdotool key End shift+Home BackSpace; xdotool type --delay 60 "C:\\renders\\wr2.bmp"; xdotool key Return
fi
sleep $RS
pkill -f "Bryce 3D.exe"
