#!/bin/bash
# usage: [DX=.. DY=.. DZ=.. TOL=..] raycatch.sh scene addr from to [render_seconds]
# Breaks at addr (a thiscall whose ecx/esi holds a ray record: origin f64×3 at +0, direction at
# +0x18) while Bryce renders the scene at 64 px wide, and dumps esi+from..to (dwords and doubles)
# for the first ray whose direction is within TOL of (DX, DY, DZ). Log: /tmp/raycatch_<scene>.log.
P=/home/claude/wineprefix2; export DISPLAY=:8
S=$1; V=$2; FROM=$3; TO=$4; RS=${5:-120}; REG=${REG:-esi}
pkill -f "Bryce 3D.exe"; sleep 2
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe' 'C:\\scenes\\$S.br3'" >/dev/null 2>&1 &)
sleep 30; xdotool key Escape; sleep 1
PID=$(pgrep -x "Bryce 3D.exe" | head -1)
cat > /tmp/raycatch.py <<PY
import gdb, struct
inf = gdb.selected_inferior()
gdb.execute("break *$V")
want = ($DX, $DY, $DZ); tol = ${TOL:-0.002}
state = {"n": 0, "done": 0}
def on_stop(ev):
    state["n"] += 1
    try:
        r = int(gdb.parse_and_eval("\$" + "$REG"))
        o = struct.unpack("<6d", bytes(inf.read_memory(r, 48)))
        if state["done"] < ${NCATCH:-3} and all(abs(o[3 + i] - want[i]) < tol for i in range(3)):
            state["done"] += 1
            mem = bytes(inf.read_memory(r + $FROM, $TO - $FROM))
            print(f"CATCH n={state['n']} reg={r:#x} ray {[round(x, 5) for x in o]}")
            for k in range(0, len(mem) - 7, 8):
                d = struct.unpack_from("<d", mem, k)[0]; w = struct.unpack_from("<2I", mem, k)
                print("  +%#05x %-14s %08x %08x" % ($FROM + k, ("%.6g" % d) if abs(d) < 1e9 else "-", w[0], w[1]))
    except Exception as e:
        print("ERR", e)
gdb.events.stop.connect(on_stop)
PY
cat > /tmp/raycatch.gdb <<G
set pagination off
handle SIGUSR1 SIGUSR2 SIG34 SIG35 SIGSEGV nostop noprint pass
source /tmp/raycatch.py
python
for n in range(200000):
    try: gdb.execute("continue")
    except Exception as e: print("cont", e); break
    if state["done"] >= ${NCATCH:-3}: break
gdb.execute("delete")
gdb.execute("detach")
end
G
(timeout $((RS+60)) gdb -q -batch -p $PID -x /tmp/raycatch.gdb > /tmp/raycatch_$S.log 2>&1 &)
sleep 10
hc(){ xdotool mousemove $1 $2; sleep 0.4; xdotool click 1; }
xdotool mousemove 400 5; sleep 1; import -window root -crop 640x120+0+0 /tmp/mb_rc.png
MY=$(python3 /home/claude/menubar.py /tmp/mb_rc.png); [ "$MY" -lt 0 ] && MY=36
hc 14 $MY; sleep 1.2; xdotool key Up; sleep 0.4; xdotool key Up; sleep 0.6; xdotool key Return; sleep 3
xdotool type --delay 50 "64"; xdotool key Tab; sleep 0.5; hc 758 629; sleep 2.5
hc 636 589; xdotool key End shift+Home BackSpace; xdotool type --delay 60 "C:\\renders\\rc_$S.bmp"; xdotool key Return
sleep $RS
pkill -f "Bryce 3D.exe"
