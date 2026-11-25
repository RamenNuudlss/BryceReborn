#!/bin/bash
P=/home/claude/wineprefix2; export DISPLAY=:8
for p in $(pgrep -f "Bryce 3D.exe"); do kill $p; done; sleep 2
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe' 'C:\\scenes\\$1.br3'" >/dev/null 2>&1 &)
sleep 25
import -window root /tmp/open_$1.png
for p in $(pgrep -f "Bryce 3D.exe"); do kill $p; done
