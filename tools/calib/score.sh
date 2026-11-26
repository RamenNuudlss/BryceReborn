#!/bin/sh
# usage: score.sh outdir [ENV=val ...]  -> renders all refs into outdir with env
out=$1; shift
rm -rf $out; mkdir -p $out
S=/home/claude/wineprefix/drive_c/scenes
cat /home/claude/bryce-reborn/tools/calib/scenes.txt | xargs -P 4 -I{} env REBORN_BRYCE=/home/claude/wineprefix/drive_c/Bryce3D "$@" timeout 300 /home/claude/bryce-reborn/target/release/reborn-render $S/{}.br3 $out/{}.png 128 96 1 >/dev/null 2>&1
