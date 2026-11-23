#!/bin/bash
# Run a command inside the clean Wine environment
exec env -i HOME=/home/claude PATH=/usr/bin:/bin WINEPREFIX=/home/claude/wineprefix WINEARCH=win32 DISPLAY=:7 WINEDEBUG=${WD:--all} LANG=C bash -c "ulimit -s 8192; $*"
