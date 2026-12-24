# Terrain Editor 3D preview: Bryce's own software rasteriser (ported)

Our preview (`tedit::preview_iso`) is fitted to a capture, not read from the exe. These notes
collect what the exe shows so far, toward an exact port.

## Not the ray tracers

gdb on real oldcanyon (`$TEMP/ui/real/tedprobe.sh`: click terrain 5 at (745, 569), Ctrl+E,
counting breakpoints): opening the editor never enters the nano preview (0x5eb900, 0x5ed4a0),
the adaptive renderer (0x5d7980, 0x5d55f0), the ray builders (0x5d5170, 0x5e3ce0) or the
wireframe (0x5d39f0, 0x5d30a0).

## A scanline engine at 0x5f4900 .. 0x5f5900

* 0x61fba0 (float to int) is called 72 801 times while the editor opens, 8260 times each from
  four sites in 0x5f4a79 and 7527 times from 0x5f4ee3 / 0x5f4f04.
* 0x5f4a79 walks one span in 16.16 fixed point, perspective-correct (u/z, v/z divided per
  span end, scale 0x62cdf8), reading a 16-bit map (base 0x639b54, row stride 0x637b00, masks
  0x639b34 / 0x639b40). Where the map's value is below the threshold 0x634b88 it darkens the
  span's pixels by (256 âˆ’ a) / 256 with a = 0x634b90 (all three bytes; a >= 255 writes black).
  This reads as the cast-shadow pass of the preview.
* 0x5f4a00 sets that map up (pointer, width, height, threshold, â€¦); called from 0x50a356.
* 0x50a400 projects a quad of camera-space points (4 Ã— (x, y, z) doubles at its argument):
  screen = (p Â· f / z + centre) Ã— 0x626a20, f = argument Ã— 0x626a28, and fills it with
  0x5f58a0 (4 vertices; the polygon filler picks its span routine 0x5f4a70 / 0x5f4c30 /
  0x5f4e30 / 0x5f52d0 by mode). 0x5f58a0 has no other caller.
* 0x509ec0 (ending at 0x50a3f7) calls 0x5f4a00 (map, threshold) and then 0x50a400 three times
  with offsets (+0xf, then +0xa with x + 5, then 0): a soft drop shadow in three layered
  passes, the "shadow plate" under the terrain. The third pass (mode 1) draws the terrain.
* The setup around 0x509c00 .. 0x50a3f7 builds matrices with 0x5c8e80 / 0x5c8eb0 / 0x5c8f90 and
  transforms points with 0x5c82e0.

## Call counts while the editor opens (tedprobe.sh, oldcanyon)

* 0x50a400 (shadow quad) 123 = 41 redraws x 3 passes; 0x5f58a0 123; span routines 0x5f4a70
  8260, 0x5f4e30 7527, 0x5f52d0 1794.
* 0x5f44a0 962 calls from 0x5efdd7, calling 0x5f4520 11544 times. The code around 0x5ef000 ..
  0x5f0100 works through vtables and allocators and looks like an image codec or blitter
  (probably the editor art), not the terrain surface. Unconfirmed.
* 0x5f4970 768 calls from 0x509e93; 0x5c82e0 (point transform) 164 = 41 x 4.
* Nothing else in 0x5f4000 .. 0x5f6400 or the 0x5095e0 / 0x509820 / 0x5098c0 helpers ran.

## Correction: 41 draws are the opening animation, not slices

A gdb dump of each 0x509ec0 call (args, [obj+0x410..0x428]) shows 41 draws while the editor opens:
[obj+0x410] grows 0.0375 -> 1.5 and the turn [obj+0x420] runs pi -> 7.0162 with tilt pi/6, on a
128 x 128 map, then a last draw at rest on the 512 x 512 map. Each draw is one plate.

## The resting draw

* 0x5f4a00(map, stride, w, h, k, thr, min, palette): k = 65536 x [0x410] 1.5 x [0x418] 0.5 x the
  plate normal's screen-plane length (0x50a2c5) = 42566; thr 256 (always draws), min 1.
* 0x50a400 projects with 640 / z (argument 128 x 5.0 at 0x626a28) about the centre argument, three
  times: mode 2 at centre (128, 111) and (133, 106), then mode 1 at (128, 96).
* 0x5f58a0 picks the span routine: mode 0 -> 0x5f4e30, 1 -> 0x5f52d0, 2 -> 0x5f4a70. Mode 1
  steps 1/(512 x 1.75) of the plate height per span (0x5f5a63); mode 2 steps whole rows.
* 0x5f4a70 (shadow): each byte b -> b + (-(50 b) >> 8) where (0xffff - map) >> 8 <= thr.
* 0x5f52d0 (terrain): per column, bilinear h = (0xffff - map) >> 8 (min 1), H = 255 - h; column
  top = row - (k H >> 17) against a y-buffer (0x637b10, 30000 empty, first set to row + 1 up to
  191); light s = 255 - clamp((h - h_left) << 4, -64, 192) with h_left the left column's latest H
  (0x638b18); cast shadow: the first column from x - 5 down to max(x - h, span start) with
  d = H_col - H - (x - col) > 0 scales s by table 0x5f5878 (180, 165, 160, 155, 150, 145, 140,
  135 for d = 1..8, else 125) / 256; colour = palette[H] bytes x s >> 8, x 255 >> 8.
* The map (dumped) is the field x 65535, rows as the field; the palette (dumped) is a near-grey
  ramp, fitted 4 + 251 (i/255)^0.635 (mean 0.30).

Two corrections: the map is flipped (0xffff - map), the palette is the ramp beside the 2D view, colour for
colour (0x4ea3f0), and heights under the bracket are not drawn (thr), those over it cut (min).

## In other sizes and poses

* 0x509ec0 works for any target: plate half side = width x size [0x418]; 5 width / 2 over z after four widths;
  the shadows' 15, 5 and 10 pixels stay. While something is held (mode 0, 0x5f4e30): at most 192 rows
  (0x62ce40), no cast shadows.
* 0x4e0ff0: with Ctrl held, Realtime Linking on, or while moving, heights more than 128 across are first
  brought to 128 (0x5562f0).
* Rip To Screen 0x4eb120: see docs/ui.md.

Port: `tview.rs`; exact on every recording (real/te1 to ted, uf1).
