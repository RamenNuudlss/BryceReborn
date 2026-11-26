#!/bin/bash
# usage: brkdump.sh scene addr from to [render_seconds]
# Breaks at addr while Bryce renders the scene and logs the f32 triples at esi+from .. esi+to
# (first 3 hits) to /tmp/brkdump_<scene>.log.
P=/home/claude/wineprefix2; export DISPLAY=:8
S=$1; V=$2; FROM=$3; TO=$4; RS=${5:-60}; REG=${REG:-esi}; UNIQ=${UNIQ:-}
pkill -f "Bryce 3D.exe"; sleep 2
rm -f $P/drive_c/renders/bpk_$S.bmp
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe' 'C:\\scenes\\$S.br3'" >/dev/null 2>&1 &)
sleep 30; xdotool key Escape; sleep 1
PID=$(pgrep -x "Bryce 3D.exe" | head -1)
cat > /tmp/brkdump.py <<PY
import gdb, struct
inf = gdb.selected_inferior()
for a in "$V".split():
    gdb.execute(f"break *{a}")
seen = {}
def on_stop(ev):
    try:
        pc = int(gdb.parse_and_eval("\$pc"))
        esi = int(gdb.parse_and_eval("\$" + "$REG"))
        mem = bytes(inf.read_memory(esi + $FROM, $TO - $FROM))
        key = (pc, mem[:16]) if "$UNIQ" else pc
        seen[key] = seen.get(key, 0) + 1
        if seen[key] <= 1 and len(seen) <= 60:
            print(f"HIT pc={pc:#x} esi={esi:#x}")
            for o in range(0, len(mem) - 11, 12):
                print("  F +%#x" % ($FROM + o), [round(x, 4) for x in struct.unpack("<3f", mem[o:o+12])], mem[o:o+12].hex())
    except Exception as e:
        print("ERR", e)
gdb.events.stop.connect(on_stop)
PY
cat > /tmp/brkdump.gdb <<G
set pagination off
handle SIGUSR1 SIGUSR2 SIG34 SIG35 SIGSEGV nostop noprint pass
source /tmp/brkdump.py
python
for n in range(4000):
    try: gdb.execute("continue")
    except Exception as e: print("cont", e); break
end
G
(timeout $((RS+60)) gdb -q -batch -p $PID -x /tmp/brkdump.gdb > /tmp/brkdump_$S.log 2>&1 &)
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
