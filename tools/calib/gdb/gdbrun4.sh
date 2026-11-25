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
break *0x52ce7d
commands
silent
printf "LOAD %s arg1=%x arg2=%x arg3=%x\n", (char*)\$eax, *(int*)(\$esp+0xc0-0xc0+0xbc), *(int*)(\$esp+0xc0), *(int*)(\$esp+0xc4)
if *(int*)(\$esp+0xc0) == 0xa6ff88
enable 6-470
end
cont
end
break *0x52cf15
commands
silent
printf "  find=%d\n", \$al
cont
end
break *0x52cf64
commands
silent
printf "  check=%d\n", \$al
cont
end
break *0x52cfd5
commands
silent
printf "  made=%x\n", \$eax
cont
end
break *0x1001b250
commands
silent
printf "ID %d\n", *(int*)(\$esp+4)
cont
end
source /tmp/axbps.gdb
disable 6-470
cont
G
(timeout 150 gdb -q -batch -p $PID -x /tmp/gdbcmds > /tmp/gdb4_$1.log 2>&1 &)
sleep 5
xdotool key ctrl+o; sleep 3
xdotool type --delay 50 "$1.br3"; sleep 1; xdotool key Return
sleep 120
pkill -f "Bryce 3D.exe"
