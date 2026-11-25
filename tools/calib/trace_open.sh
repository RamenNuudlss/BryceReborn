#!/bin/bash
P=/home/claude/wineprefix2; export DISPLAY=:8
for p in $(pgrep -f "Bryce 3D.exe"); do kill $p; done; sleep 2
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && strace -f -o /tmp/trace_$1.txt -e trace=openat,read,pread64,lseek,_llseek wine 'Bryce 3D.exe' 'C:\\scenes\\$1.br3'" >/dev/null 2>&1 &)
sleep 40
for p in $(pgrep -f "Bryce 3D.exe"); do kill $p; done
