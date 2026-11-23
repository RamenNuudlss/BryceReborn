#!/bin/bash
for f in /home/claude/wineprefix/drive_c/scenes/*.br3; do
  n=$(basename "$f" .br3)
  [ -f /home/claude/refs/$n.png ] && continue
  [ "$n" = calypso ] && continue
  /home/claude/bryce_render.sh "$n" 640
  if [ -f /home/claude/wineprefix/drive_c/renders/$n.bmp ]; then convert /home/claude/wineprefix/drive_c/renders/$n.bmp /home/claude/refs/$n.png 2>/dev/null; fi
  DISPLAY=:7 xdotool key Escape
done
echo BATCH DONE
