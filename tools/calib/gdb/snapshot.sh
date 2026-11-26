#!/bin/bash
# usage: snapshot.sh scene out.core -> a core file of Bryce after loading the scene (and rendering
# with RENDER_FIRST=secs), for running its routines in an emulator (tools/re/coreemu.py).
P=/home/claude/wineprefix2; export DISPLAY=:8
S=$1; OUT=$2
pkill -f "Bryce 3D.exe"; sleep 2; rm -f $P/drive_c/renders/bp.bmp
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
timeout 300 gcore -o $OUT $PID > /dev/null 2>&1
ls -la $OUT*
pkill -f "Bryce 3D.exe"
