#!/bin/bash
# usage: pcsample.sh scene [samples] [size]
# Opens the scene in Bryce, starts a render to disk at the given width, then samples the
# program counter of every thread by attaching gdb repeatedly (a poor man's profiler).
P=/home/claude/wineprefix2; export DISPLAY=:8
S=$1; N=${2:-80}; W=${3:-640}
pkill -f "Bryce 3D.exe"; sleep 2
rm -f $P/drive_c/renders/pcs_$S.bmp
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe' 'C:\\scenes\\$S.br3'" >/dev/null 2>&1 &)
sleep 30; xdotool key Escape; sleep 1
PID=$(pgrep -x "Bryce 3D.exe" | head -1)
hc(){ xdotool mousemove $1 $2; sleep 0.4; xdotool click 1; }
xdotool mousemove 400 5; sleep 1; import -window root -crop 640x120+0+0 /tmp/mb_pcs.png
MY=$(python3 /home/claude/menubar.py /tmp/mb_pcs.png); [ "$MY" -lt 0 ] && MY=36
hc 14 $MY; sleep 1.2; xdotool key Up; sleep 0.4; xdotool key Up; sleep 0.6; xdotool key Return; sleep 3
xdotool type --delay 50 "$W"; xdotool key Tab; sleep 0.5; hc 758 629; sleep 2.5
hc 636 589; xdotool key End shift+Home BackSpace; xdotool type --delay 60 "C:\\renders\\pcs_$S.bmp"; xdotool key Return
sleep 2
cat > /tmp/pcs.py <<PY
import gdb, struct
STK = ${STK:-256}; NR = ${NR:-8}
inf = gdb.selected_inferior()
for th in inf.threads():
    th.switch()
    f = gdb.newest_frame()
    pcs = []
    try:
        esp = int(gdb.parse_and_eval("\$esp"))
        stack = bytes(inf.read_memory(esp, STK))
        rets = [struct.unpack_from("<I", stack, o)[0] for o in range(0, STK, 4)]
        rets = [r for r in rets if 0x401000 <= r < 0x620000]
    except Exception:
        rets = []
    print("PC %08x" % (int(gdb.parse_and_eval("\$pc")) & 0xffffffff), " ".join("%08x" % r for r in rets[:NR]))
PY
for i in $(seq $N); do
  timeout 20 gdb -q -batch -p $PID -ex "source /tmp/pcs.py" 2>/dev/null | grep "^PC"
  sleep 0.2
done
pkill -f "Bryce 3D.exe"
