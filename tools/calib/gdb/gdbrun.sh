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
break *0x1001b250
commands
silent
printf "ID %d A %x %x %x %x %x %x %x %x %x %x\n", *(int*)(\$esp+4), *(int*)(\$esp), *(int*)(\$esp+12), *(int*)(\$esp+16), *(int*)(\$esp+20), *(int*)(\$esp+24), *(int*)(\$esp+28), *(int*)(\$esp+32), *(int*)(\$esp+36), *(int*)(\$esp+40), *(int*)(\$esp+44)
cont
end
break *0x1001b2b0
commands
silent
printf "ID %d B %x %x %x %x %x %x %x %x %x %x\n", *(int*)(\$esp+4), *(int*)(\$esp), *(int*)(\$esp+12), *(int*)(\$esp+16), *(int*)(\$esp+20), *(int*)(\$esp+24), *(int*)(\$esp+28), *(int*)(\$esp+32), *(int*)(\$esp+36), *(int*)(\$esp+40), *(int*)(\$esp+44)
cont
end
cont
G
(timeout 90 gdb -q -batch -p $PID -x /tmp/gdbcmds > /tmp/gdb_$1.log 2>&1 &)
sleep 5
xdotool key ctrl+o; sleep 3
xdotool type --delay 50 "$1.br3"; sleep 1; xdotool key Return
sleep 60
pkill -f "Bryce 3D.exe"
