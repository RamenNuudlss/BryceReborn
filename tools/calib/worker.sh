#!/bin/bash
# Deterministic reference renderer: one fresh Bryce launch per scene.
# Usage: worker.sh <prefix-number> <display> <width> scene1 scene2 ...
P=/home/claude/wineprefix$1; export DISPLAY=:$2; W=$3; shift 3
R=$P/drive_c/renders
hc(){ xdotool mousemove $1 $2; sleep 0.4; xdotool click 1; }
f8(){ hc 636 589; xdotool key End shift+Home BackSpace; xdotool type --delay 60 "$1"; }
kill_mine(){ for p in $(pgrep -f "Bryce 3D.exe"); do tr '\0' ' ' < /proc/$p/environ 2>/dev/null | grep -q "WINEPREFIX=$P " && kill $p; done; sleep 3; }
for n in "$@"; do
  rm -f "$R/$n.bmp"
  kill_mine
  (env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=$DISPLAY WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe' 'C:\\scenes\\$n.br3'" >/dev/null 2>&1 &)
  sleep 30; xdotool key Escape; sleep 1
  xdotool mousemove 400 5; sleep 1; import -window root -crop 640x120+0+0 /tmp/mb$$.png
  MY=$(python3 /home/claude/menubar.py /tmp/mb$$.png); [ "$MY" -lt 0 ] && MY=36
  hc 14 $MY; sleep 1.2; xdotool key Up; sleep 0.4; xdotool key Up; sleep 0.6; xdotool key Return; sleep 3
  xdotool type --delay 50 "$W"; xdotool key Tab; sleep 0.5; hc 758 629; sleep 2.5
  f8 "C:\\renders\\$n.bmp"; xdotool key Return
  last=""; same=0
  for i in $(seq 1 400); do sleep 3; [ -f "$R/$n.bmp" ] || continue; s=$(md5sum "$R/$n.bmp"|cut -c1-12); [ "$s" = "$last" ] && same=$((same+1)) || same=0; last=$s; [ $same -ge 8 ] && break; done
  convert "$R/$n.bmp" /home/claude/refs2/$n.png 2>/dev/null && echo "ok $n" || echo "FAIL $n"
done
kill_mine
