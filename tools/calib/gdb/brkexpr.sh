#!/bin/bash
# usage: N=hits brkexpr.sh scene addr 'expr1;expr2;...' [render_seconds]
# Breaks at addr while Bryce renders the scene (64 px wide) and prints the gdb expressions for the
# first N hits (SKIP=k ignores k hits between samples) (e.g. '$st0;*(double*)(*(int*)($ebp+8)+8)'). Log: /tmp/brkexpr_<scene>.log.
P=/home/claude/wineprefix2; export DISPLAY=:8
S=$1; V=$2; EX=$3; RS=${4:-90}
pkill -f "Bryce 3D.exe"; sleep 2; rm -f "$P/drive_c/renders/be_$S.bmp"
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe' 'C:\\scenes\\$S.br3'" >/dev/null 2>&1 &)
sleep 30; xdotool key Escape; sleep 1
PID=$(pgrep -x "Bryce 3D.exe" | head -1)
cat > /tmp/brkexpr.py <<PY
import gdb
gdb.execute("break *$V")
exprs = [e for e in """$EX""".split(";") if e.strip()]
state = {"n": 0}
def on_stop(ev):
    state["n"] += 1
    out = []
    for e in exprs:
        try: out.append(str(gdb.parse_and_eval(e)))
        except Exception as x: out.append("ERR " + str(x))
    print("HIT", state["n"], " | ".join(out))
    if ${SKIP:-0} > 0:
        gdb.execute("ignore 1 ${SKIP:-0}", to_string=True)
gdb.events.stop.connect(on_stop)
PY
cat > /tmp/brkexpr.gdb <<G
set pagination off
handle SIGUSR1 SIGUSR2 SIG34 SIG35 SIGSEGV nostop noprint pass
source /tmp/brkexpr.py
python
for n in range(${N:-40}):
    try: gdb.execute("continue")
    except Exception as e: print("cont", e); break
gdb.execute("delete")
gdb.execute("detach")
end
G
(timeout $((RS+60)) gdb -q -batch -p $PID -x /tmp/brkexpr.gdb > /tmp/brkexpr_$S.log 2>&1 &)
sleep 10
hc(){ xdotool mousemove $1 $2; sleep 0.4; xdotool click 1; }
xdotool mousemove 400 5; sleep 1; import -window root -crop 640x120+0+0 /tmp/mb_be.png
MY=$(python3 /home/claude/menubar.py /tmp/mb_be.png); [ "$MY" -lt 0 ] && MY=36
hc 14 $MY; sleep 1.2; xdotool key Up; sleep 0.4; xdotool key Up; sleep 0.6; xdotool key Return; sleep 3
xdotool type --delay 50 "64"; xdotool key Tab; sleep 0.5; hc 758 629; sleep 2.5
hc 636 589; xdotool key End shift+Home BackSpace; xdotool type --delay 60 "C:\\renders\\be_$S.bmp"; xdotool key Return
sleep $RS
pkill -f "Bryce 3D.exe"
