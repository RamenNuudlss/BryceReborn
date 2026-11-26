#!/bin/bash
# usage: brkprobe.sh scene "addr addr ..." [render_seconds]
# Opens the scene in Bryce, breaks at each code address while it renders and logs the first hits
# with registers and the top of the FPU/stack to /tmp/brkprobe_<scene>.log.
P=/home/claude/wineprefix2; export DISPLAY=:8
S=$1; V=$2; RS=${3:-60}
pkill -f "Bryce 3D.exe"; sleep 2
rm -f $P/drive_c/renders/bpk_$S.bmp
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe' 'C:\\scenes\\$S.br3'" >/dev/null 2>&1 &)
sleep 30; xdotool key Escape; sleep 1
PID=$(pgrep -x "Bryce 3D.exe" | head -1)
cat > /tmp/brkprobe.py <<PY
import gdb, struct
inf = gdb.selected_inferior()
for a in "$V".split():
    gdb.execute(f"break *{a}")
seen = {}
def on_stop(ev):
    try:
        esp = int(gdb.parse_and_eval("\$esp")); esi = int(gdb.parse_and_eval("\$esi"))
        pc = int(gdb.parse_and_eval("\$pc"))
        st = bytes(inf.read_memory(esp, 20))
        ret = struct.unpack('<I', st[:4])[0]
        key = (pc, ret); seen[key] = seen.get(key, 0) + 1
        if seen[key] <= 4:
            print(f"HIT pc={pc:#x} ret={ret:#x} n={seen[key]} esi={esi:#x} args={struct.unpack('<2d', bytes(inf.read_memory(esp, 16)))} st0={gdb.parse_and_eval('\$st0')}")
    except Exception as e:
        print("ERR", e)
gdb.events.stop.connect(on_stop)
PY
cat > /tmp/brkprobe.gdb <<G
set pagination off
handle SIGUSR1 SIGUSR2 SIG34 SIG35 SIGSEGV nostop noprint pass
source /tmp/brkprobe.py
python
for n in range(400):
    try: gdb.execute("continue")
    except Exception as e: print("cont", e); break
end
G
(timeout $((RS+60)) gdb -q -batch -p $PID -x /tmp/brkprobe.gdb > /tmp/brkprobe_$S.log 2>&1 &)
sleep 10
hc(){ xdotool mousemove $1 $2; sleep 0.4; xdotool click 1; }
if [ -n "$CLICKS" ]; then
  for xy in $CLICKS; do hc ${xy%,*} ${xy#*,}; sleep 4; done
else
xdotool mousemove 400 5; sleep 1; import -window root -crop 640x120+0+0 /tmp/mb_bp2.png
MY=$(python3 /home/claude/menubar.py /tmp/mb_bp2.png); [ "$MY" -lt 0 ] && MY=36
hc 14 $MY; sleep 1.2; xdotool key Up; sleep 0.4; xdotool key Up; sleep 0.6; xdotool key Return; sleep 3
xdotool type --delay 50 "64"; xdotool key Tab; sleep 0.5; hc 758 629; sleep 2.5
hc 636 589; xdotool key End shift+Home BackSpace; xdotool type --delay 60 "C:\\renders\\bpk_$S.bmp"; xdotool key Return
fi
sleep $RS
pkill -f "Bryce 3D.exe"
