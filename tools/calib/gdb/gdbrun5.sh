#!/bin/bash
# usage: gdbrun.sh scene  -> /tmp/gdb_<scene>.log : every block read with the stack words above it
P=/home/claude/wineprefix2; export DISPLAY=:8
pkill -f "Bryce 3D.exe"; sleep 2
(env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=$P WINEARCH=win32 DISPLAY=:8 WINEDEBUG=-all LANG=C bash -c "ulimit -s 8192; cd $P/drive_c/Bryce3D && wine 'Bryce 3D.exe'" >/dev/null 2>&1 &)
sleep 20
PID=$(pgrep -f "Bryce 3D.exe$" | head -1)
cat > /tmp/gdbcmds <<G
set pagination off
handle SIGUSR1 SIGUSR2 SIG34 SIG35 SIGSEGV nostop noprint pass
break *0x1001b630
commands
silent
printf "EIU %d count=%d\n", *(int*)(\$esp+4), *(int*)(\$ecx+0x13c)
x/24wx (*(int*)(*(int*)(\$ecx+0x16c)+0x10)) + 12*(*(int*)(\$esp+4)) - 36
cont
end
cont
G
(timeout 90 gdb -q -batch -p $PID -x /tmp/gdbcmds > /tmp/gdb5_$1.log 2>&1 &)
sleep 5
xdotool key ctrl+o; sleep 3
xdotool type --delay 50 "$1.br3"; sleep 1; xdotool key Return
sleep 60
pkill -f "Bryce 3D.exe"
