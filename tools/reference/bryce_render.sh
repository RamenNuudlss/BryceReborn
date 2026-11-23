#!/bin/bash
# Render a scene in the original Bryce 3D (Wine, display :7) to a BMP in C:\scenes.
# Usage: bryce_render.sh <scene-name-without-ext> <width> [skip-open]
set -u
export DISPLAY=:7
NAME="$1"; WIDTH="$2"; SKIP="${3:-}"
DIR=/home/claude/wineprefix/drive_c/renders
UOUT="$DIR/$NAME.bmp"
rm -f "$UOUT"
field() { xdotool mousemove 636 589 click 1; xdotool key End shift+Home BackSpace; xdotool type --delay 70 "$1"; }
if [ -z "$SKIP" ]; then
  xdotool key ctrl+o; sleep 2.5
  field "$NAME.br3"; xdotool key Return
  sleep 10
fi
# File > Render to Disk
xdotool mousemove 400 5; sleep 0.8
xdotool mousemove 14 36 click 1; sleep 1
xdotool mousemove 60 356 click 1; sleep 2.5
xdotool type --delay 50 "$WIDTH"; xdotool key Tab; sleep 0.5
xdotool mousemove 758 629 click 1; sleep 2.5
field "$NAME.bmp"; xdotool key Return
last=""; same=0
for i in $(seq 1 400); do
  sleep 5
  if [ -f "$UOUT" ]; then
    s=$(md5sum "$UOUT" | cut -c1-12)
    if [ "$s" = "$last" ]; then same=$((same+1)); else same=0; fi
    last=$s
    # contents unchanged for 40 s -> render finished
    if [ $same -ge 8 ]; then echo "ok $NAME"; exit 0; fi
  fi
done
echo "timeout $NAME"; exit 1
