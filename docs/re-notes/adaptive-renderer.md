# Adaptive renderer (render flag 0x4000): 0x5d6f10, 0x5d7980, 0x5d7790, 0x5d76f0

Static analysis of `workdata/disasm/bryce.dis`, import names from `Bryce 3D.exe`, field layout of
the pixel navigator from `Axiom.dll` (accessor bodies read as bytes). Same notation as
`final-stage.md`: **[C]** confirmed from the quoted instructions, **[I]** inference.
Runnable model: `workdata/notes/finalstage/adaptive_reference.py` (`render(W, H, sample)`); its
self-test reproduces the 40 debugger rays listed in the brief (9 + 12 pairs + 7), in order.

(x, y) = (col, row) are buffer pixel indices, pixel centre at (x+0.5, y+0.5).

## 0. Headline

* 4 x 4 cells in raster order (rows outer). Each cell goes through the recursive 0x5d7980, which
  makes sure the four corners (x,y) (x+s,y) (x+s,y+s) (x,y+s) have a value, runs 0x5d9920 with
  threshold 20 on them, and either recurses with s/2 (order TL, TR, BR, BL) or fills the cell by
  an integer two-stage bilinear interpolation (0x5d7790). At s = 1 it only makes sure pixel (x,y)
  is traced. [C]
* "Has a value" = **alpha byte != 0**. The image alpha is cleared at the start; traced pixels are
  stored as `0x80RRGGBB`; interpolated pixels also get alpha 0x80 (copied from corner c0). [C]
* Corners that lie outside the image (x > W-1 or y > H-1) are **traced anyway**, at their real
  out-of-image position, into a stack dummy, and again every time any cell or sub-cell needs
  them. They take part in the test and in the fill. [C]
* The antialias stage is a plain call of the same function 0x5d62b0 (not a copy), on the buffer
  as left by the adaptive stage: bytes traced or interpolated, alpha 0x80 everywhere. [C]

## 1. Objects and constants

`0x5d6f10(rc, R, rectA, rectB, progress)` cdecl, called at 0x42e19b with
(view+0xed8, edi, view+0x9c8, &local, 0). Frame: after the 4 pushes arg0 = `[esp+0xf0]`. [C]

* `rc` as in final-stage.md section 2. `rc[8]` -> object whose `[+8]` is the CImage (0x5d6f1f).
* `buf` = `CImNavigator` at `[esp+0x54]`, built by `??0CImNavigator(image, rect = NULL, 1, 0, 0)`
  (0x5d6f27..0x5d6f37, import 0x63c404). Field names from Axiom.dll's one-line accessors
  (`8b 41 NN c3`) and `CNavigator::Construct_` (0x10020f70): [C]

  | off | name | value for a NULL rect |
  |---|---|---|
  | +0x08 | B_ (base pointer) | |
  | +0x10 | UnitsPerRow | W |
  | +0x14 | BytesPerRow | |
  | +0x18 | TotalX | W (`right - left`) |
  | +0x1c | TotalY | H |
  | +0x20 | LimitX | W - 1 (`dec eax` after storing TotalX) |
  | +0x24 | LimitY | H - 1 |

* `R` = `{top, left, bottom, right}` (arg1, `ebp` from 0x5d71f1); full render: {0, 0, H, W}.
* `cam` = block at `[esp+0xac]` filled by 0x5d8960 (0x5d70e1), then 0x5eb150(rc, &cam) (0x5d70ef);
  0x601d70 on rc+0x1e0 (0x5d7168); 0x611520(rc+0x30) zeroes the counters (0x5d71d2). Same set-up
  as 0x5d55f0. 0x5d8bf0 is called (0x5d7152) but its result is discarded: n = 1 is hard coded.
* Literals: cell size 4 (`push 4` 0x5d7236), threshold 20 (`push 0x14` 0x5d7baf), marker
  `or ebx,0xffff8000` (0x5d7b28 / 0x5d7eab).
* Imports used: 0x63c3c4 `CImVector(const&)` (pixel copy, used to pass pixels by value),
  0x63c608 / 0x63c60c pixel ctor / dtor, 0x63c050 / 0x63c494 `C2iVector` ctor / dtor,
  0x63c468 `CTimer::DeltaTicks`, 0x63c780 `CImage::SetIVsA(u8)`, 0x63c47c `CImage::Blit`,
  0x63cb88 `_ftol` (via thunk 0x61fba0).

## 2. Outer walk: 0x5d71d7..0x5d73cf [C]

```
0x5d71d7  if rc[0x98] == 0 and rc[0x9c] == 0:            ; fresh render (not a resume)
0x5d71eb      image.SetIVsA(0)                           ; alpha of every pixel := 0   [I: by name]
0x5d71f8  lastBlit = rc[0xa8]
0x5d71fe  y = R.top  + rc[0x9c]                          ; esi
0x5d7207  x = R.left + rc[0x98]                          ; edi
0x5d721b  while y < R.bottom:                            ; unsigned, 0x5d721d / 0x5d73b0
0x5d7223      while x < R.right:                         ; 0x5d7226 / 0x5d7293
0x5d723f          if 0x5d7980(&buf, x, y, 4, rc, &cam, &timer1): abort -> 0x5d757c
0x5d7253          x += 4
0x5d7256          (if timer1 >= 2 ticks: poll Appl()->vfunc[0x120] for abort -> 0x5d75f9)
0x5d7295      x = R.left
0x5d72b0      rc[0x30] += 4 * (R.right - R.left)         ; progress counter only
0x5d72b3      y += 4
0x5d72f0      if y >= R.bottom or timer2 >= 10 ticks:    ; display only
0x5d7308          image.Blit(hdc, {lastBlit, 0, y, R.right} or shifted copy, ...); lastBlit = y
0x5d73b6  rc[0x98] = x - R.left; rc[0x9c] = y - R.top; rc[0xa8] = lastBlit
0x5d73d5  if *rc[4] & 0x2000:
0x5d7416      r = 0x5d62b0(1, rc, &buf, &cam, R, rectA, rectB, progress); if r: return r
0x5d74d1  0x5d98e0(rc); return 0
```

* Cells start at x = R.left + 4i < R.right, y = R.top + 4j < R.bottom. There is **no special
  handling of a partial last column / row of cells**: the cell is processed with size 4 and the
  clipping happens inside 0x5d7980 / 0x5d7790 (sections 3 and 4).
* Nothing is remembered outside the pixel buffer: shared corners are found again through the
  alpha byte of the pixel.
* On abort the resume position is stored in rc[0x98] / rc[0x9c] / rc[0xa8] and 0x18 is returned;
  a resumed call skips SetIVsA and continues at that cell (already valued pixels are skipped by
  their alpha). No image effect on an uninterrupted render.

## 3. One cell: 0x5d7980(buf, x, y, s, rc, cam, timer) [C]

Arguments (after the 4 pushes): buf `[esp+0x6c]`, x `+0x70`, y `+0x74`, s `+0x78`, rc `+0x7c`,
cam `+0x80`, timer `+0x84`. Returns 1 only on user abort (timer >= 5 ticks and the app's abort
poll, 0x5d7990..0x5d79b4), else 0.

```
0x5d79d2  side  = (*rc[4] & 0x8000) != 0                 ; [esp+0x13]
0x5d79f4  dims  = {buf.TotalX, buf.TotalY}               ; [esp+0x24], passed to 0x5d5170
0x5d7a2d  pt[0] = (x,   y)        ; [esp+0x48]   TL
          pt[1] = (x+s, y)        ; [esp+0x50]   TR
          pt[2] = (x+s, y+s)      ; [esp+0x58]   BR
          pt[3] = (x,   y+s)      ; [esp+0x60]   BL
0x5d7a76  for i in 0..3:                                  ; `cmp ecx,4` 0x5d7b9a
0x5d7a7b      (px, py) = pt[i]
              if px > buf.LimitX or py > buf.LimitY:      ; signed jg, 0x5d7a8f / 0x5d7a94
                  p = &dummy; dummy = 0; outside = 1      ; [esp+0x20], [esp+0x12]
              else:
                  p = &buf[py][px]; outside = 0           ; B_ + py*BytesPerRow + px*4
0x5d7aa7      if p.A != 0:                                ; already has a value
0x5d7ab3          c[i] = *p                               ; [esp+0x38 + 4i]
0x5d7abb          if s == 1: return 0                     ; -> 0x5d7e60
                  continue
0x5d7af9      col = 0x5d5170(rc, cam, &dims, px, py, 1)   ; f32 x3, already * 255 (n forced to 1)
0x5d7b0f      if s == 1:                                  ; -> 0x5d7e98
0x5d7e98          buf[py][px] = 0x80000000 | ftol(col.r) << 16 | ftol(col.g) << 8 | ftol(col.b)
0x5d7ee3          if side and !outside: 0x5d54e0(rc, px, py, &col)
                  return 0
0x5d7b15      v = 0x80000000 | ftol(col.r) << 16 | ftol(col.g) << 8 | ftol(col.b)
0x5d7b5b      c[i] = v; *p = v                            ; *p is the dummy when outside
0x5d7b5f      if side and !outside: 0x5d54e0(rc, px, py, &col)
0x5d7be9  if 0x5d9920(c[0], c[1], c[2], c[3], 20) == 0:   ; -> 0x5d7dd7
0x5d7e20      0x5d7790(rc, buf, &pt[0], s, c[0], c[1], c[2], c[3])     ; fill, section 4
              return 0
0x5d7c1a  h = s >> 1
0x5d7c20  if 0x5d7980(buf, x,   y,   h, ...): return 1    ; TL
0x5d7c67  right = (x + h <= buf.LimitX)                   ; `cmp LimitX, x+h; sbb; inc`, unsigned
0x5d7c6a  below = (y + h <= buf.LimitY)
0x5d7c85  if right:
0x5d7ca8      if 0x5d7980(buf, x+h, y,   h, ...): return 1    ; TR
0x5d7cfb      if !below: return 0
0x5d7d1c      if 0x5d7980(buf, x+h, y+h, h, ...): return 1    ; BR
0x5d7d67  if below:
0x5d7d8c      if 0x5d7980(buf, x,   y+h, h, ...): return 1    ; BL
0x5d7e28  return 0
```

Details that matter:

* **Trace order inside a cell**: TL, TR, BR, BL, skipping the ones whose alpha is already set.
  The ray is at (px + 0.5, py + 0.5) (0x5d5170 with sample mode 1, final-stage.md 3.2 / 3.3).
* **s == 1**: only pt[0] is looked at. The cell is the single pixel (x, y): traced if its alpha
  is 0, otherwise untouched. No test, no fill. This is the termination.
* **Test** = 0x5d9920 exactly as in final-stage.md 4.1, threshold 20, with
  p1 = TL, p2 = TR, p3 = BR, p4 = BL (push order 0x5d7bb2..0x5d7be3: c[3] first, c[0] last).
  It therefore fires when, for some channel, |TL-BR| > 20 or |TL-TR| > 20 or |TL-BL| > 20 or
  |TR-BL| > 20 (both diagonals, top edge, left edge; the right and bottom edges are not
  compared), on the **stored bytes**. The alpha clause (TL.A != any other A) cannot fire: all four
  are 0x80, including the dummy for an outside corner (c[i] = v).
* A subdivided cell is never filled itself: its pixels come only from its children.
* For s = 2 a positive test leads to four s = 1 calls: (x,y) is already valued; (x+1,y),
  (x+1,y+1), (x,y+1) are traced in that order (each only if inside the image).
* **Outside corners.** `p = &dummy` with dummy = 0 means alpha 0, so the corner is traced on
  every visit: by each of the two neighbouring edge cells and again by each sub-cell that has it
  as a corner. E.g. 480 x 360: cell (476, 0) traces (480.5, 0.5) and (480.5, 4.5); cell (476, 4)
  traces (480.5, 4.5) again and (480.5, 8.5); if cell (476, 0) splits, its TR child (478,0,2)
  traces (480.5, 0.5) a third time and (480.5, 2.5). The tracer is called with X = 480.5/480 - 0.5
  outside the frustum; nothing is written to the buffer or to the 0x8000 side buffer.
* Children whose origin is outside the image are not visited (`right` / `below`), so pt[0] is
  always inside and the unchecked store at 0x5d7ee9 is safe.
* Interpolated pixels are never used as corners: a fill covers only [x, x+s) x [y, y+s) of its
  own cell, corners of 2-cells have even offsets inside the 4-cell, and BL is visited after BR
  but only needs (x+h, y+h) and (x+h, y+2h) from that side, which are traced corners of BR. So
  every value entering a test or a fill is a traced sample. [C by enumeration; the model's
  self-test agrees]

## 4. Fill: 0x5d7790(rc, buf, &pt0, s, c0, c1, c2, c3) and 0x5d76f0 [C]

Arguments after the 4 pushes: rc `[esp+0x40]`, buf `+0x44`, &pt0 `+0x48`, s `+0x4c`,
c0 (TL) `+0x50`, c1 (TR) `+0x54`, c2 (BR) `+0x58`, c3 (BL) `+0x5c`.

```
0x5d77b5  nx = min(x0 + s, buf.UnitsPerRow) - x0          ; signed jle
0x5d77cc  ny = min(y0 + s, buf.TotalY)      - y0
0x5d77a7  top = 0; bot = 0                                ; pixel locals [esp+0x18], [esp+0x14]
0x5d77e4  out = c0                                        ; pixel local [esp+0x28]
0x5d7800  for i in 0 .. nx-1:
0x5d7808      tx = (i << 8) / nx                          ; cdq; idiv  (0, 64, 128, 192 for nx = 4)
0x5d782e      0x5d76f0(c0, c1, &top, tx)                  ; top edge    TL -> TR
0x5d7858      0x5d76f0(c3, c2, &bot, tx)                  ; bottom edge BL -> BR
0x5d7862      for j in 0 .. ny-1:
0x5d788c          p = &buf[y0 + j][x0 + i]
0x5d7892          if p.A != 0: continue                   ; keeps traced pixels (and anything valued)
0x5d78a0          ty = (j << 8) / ny
0x5d78c4          0x5d76f0(top, bot, &out, ty)
0x5d78d1          *p = out                                ; whole dword, alpha included
0x5d78eb          if *rc[4] & 0x8000: 0x5d54e0(rc, x0+i, y0+j, &(f32)(out.R, out.G, out.B))
```

`0x5d76f0(a, b, out*, t)` (pixels by value, t = `[esp+0x14]`):

```
0x5d76f5  if t == 0:     *out = a      ; whole dword including alpha   (`ja` not taken)
0x5d7705  if t >= 0xff:  *out = b      ; never reached here (t <= 192)
          else for ch in R (byte 2), G (byte 1), B (byte 0):          ; alpha byte of out untouched
0x5d772c      d = b.ch - a.ch                                         ; signed 32-bit
0x5d7730      out.ch = low8( a.ch + ((d * t) >> 8) )                  ; skip the multiply if d == 0
```

`imul eax,esi; shr eax,8; add ecx,eax; mov [edx+2],cl`: the shift is logical but only the low
byte of the sum is kept, so bits 8..15 of the product are what count = **floor((b-a)*t / 256)**
(rounds toward minus infinity for a descending ramp).

Resulting formula for a pixel (i, j) of an un-split cell, per channel, integers:

    tx = (i * 256) div nx ;  ty = (j * 256) div ny
    T  = TL + floor((TR - TL) * tx / 256)        # byte
    B  = BL + floor((BR - BL) * tx / 256)        # byte
    v  = T  + floor((B  - T ) * ty / 256)        # byte, alpha 0x80

* Two stages, horizontal first; the intermediate T and B are already truncated bytes.
* Weights are i/nx and j/ny with nx = ny = s inside the image: the cell's right and bottom
  corners get weight 0 on the last pixel (pixel i = s-1 is at 3/4 for s = 4, 1/2 for s = 2); the
  corner samples are treated as sitting on the cell's lattice, consistent with where they were
  traced.
* i = 0 gives T = TL, B = BL exactly (copy); j = 0 gives v = T exactly.
* **Which pixels**: all of [x0, x0+nx) x [y0, y0+ny) whose alpha is 0. In an un-split cell that
  is everything except (x0, y0) itself (the only traced pixel inside the half-open cell). The
  corner pixels TR / BR / BL belong to the neighbouring cells and are not written.
* Alpha of the written pixel: `out` starts as c0 and is replaced whole at j = 0 by `top`, which
  was replaced whole by c0 at i = 0; the in-between calls write only R, G, B. So A = c0.A = 0x80.
* **Edge clipping changes the weights**: at the right edge nx = W - x0 < s, and tx = i*256/nx
  still runs from TL to the (outside, traced) TR. E.g. W = 482, cell x0 = 480, s = 4: pixel 481
  gets the 50 % mix of the samples at x = 480 and x = 484. Same for ny at the bottom. Note the X
  clip uses `UnitsPerRow` (+0x10) and the Y clip `TotalY` (+0x1c).

## 5. Sample to byte conversion and the marker [C]

* 0x5d5170 returns f32 x3 = `f32(clamp01_f32(c) * 255.0)` (final-stage.md 3.2, n = 1). Then
  `fld dword; call _ftol` per channel (0x5d7afe/0x5d7b15, 0x5d7b1a/0x5d7b31, 0x5d7b36/0x5d7b44;
  s = 1 path 0x5d7e98..0x5d7ec7). **Identical to the progressive store**:
  `byte = trunc(f32(f32(clamp01(c)) * 255.0))`, all three channels through f32.
* Difference: the pixel is `0x80RRGGBB` (alpha 0x80) instead of `0x00RRGGBB`.
  `ebx = 0xffff8000 | R; shl 8; |= G; shl 8; |= B`.
* Marker life cycle: alpha := 0 for the whole image at 0x5d71eb (fresh render only); := 0x80 when
  a pixel is traced (0x5d7b5d, 0x5d7ee9) or interpolated (0x5d78d1); never cleared by this stage.
  After the walk every pixel of R has alpha 0x80. The antialias sweep then turns it into 0xFF for
  every pixel it visits (x < R.right-1, y < R.bottom-1); the last row and column keep 0x80.
  Without flag 0x2000 the image is left with alpha 0x80 everywhere.

## 6. Antialias stage after the adaptive walk [C]

`call 0x5d62b0` at 0x5d7416 with (1, rc, &buf, &cam, R, rectA, rectB, progress): the very same
function as final-stage.md section 4, not a copy. Consequences:

* Loop bounds: y from R.top to R.bottom-2, x from R.left to R.right-2 (rc[0xa0] = rc[0xa4] = 0).
* Skip rule `p.A == 0xFF`: never true on a fresh render (all 0x80).
* Test: 0x5d9920(buf[y][x], buf[y][x+1], buf[y+1][x], buf[y+1][x+1], 20) on the bytes left by
  the adaptive stage, **traced or interpolated alike**; the three neighbours are not yet visited,
  so they are still adaptive-stage bytes with A = 0x80 = p.A: the alpha clause does not fire.
  It does not look at whether a pixel was traced; there is no separate "traced" bit (traced and
  interpolated pixels both carry 0x80).
* Reconstruction: unchanged, `trunc(31.875 * (old_byte/255 + sum of 7 clamped samples))`, same 7
  offsets, R from the unrounded x87 product, G/B through f32; pixel := 0xFF RR GG BB. The "8th
  sample" (old byte) is the adaptive-stage byte, which for an interpolated pixel is the
  interpolated value, not a sample at the pixel centre.
* W for the ray X coordinate is `buf.UnitsPerRow` (+0x10) in the sweep and `buf.TotalX` (+0x18) in
  the adaptive stage; both are W for the NULL-rect navigator.

## 7. Complete order of camera rays [C]

```
for y0 in R.top, R.top+4, ... < R.bottom:
  for x0 in R.left, R.left+4, ... < R.right:
     cell(x0, y0, 4)
cell(x, y, s):
  for (px, py) in (x,y), (x+s,y), (x+s,y+s), (x,y+s):
     if outside image or alpha(px,py) == 0:  RAY (px+0.5, py+0.5)
     if s == 1: return                       # only the first point
  if test(TL, TR, BR, BL):
     cell(x, y, s/2)
     if x+s/2 <= W-1: cell(x+s/2, y, s/2)
     if x+s/2 <= W-1 and y+s/2 <= H-1: cell(x+s/2, y+s/2, s/2)
     if y+s/2 <= H-1: cell(x, y+s/2, s/2)
  else fill
then, if flag 0x2000: for y in 0..H-2: for x in 0..W-2: if test fires: 7 RAYS
     (x+.5,y) (x+.25,y+.25) (x+.75,y+.25) (x,y+.5) (x+.5,y+.5) (x+.25,y+.75) (x+.75,y+.75)
```

Typical cell (interior, nothing split): TL and BL exist already (left neighbour / row above),
TR exists from the row above except on the first row; so first row: 2 rays (TR, BR) per cell,
later rows: 1 ray (BR) per cell, first column: BR then BL. Cell (0,0): 4 rays. A split of a 4-cell
adds up to (x+2,y) (x+2,y+2) (x,y+2) | (x+4,y+2) | (x+2,y+4), minus those a neighbour already
traced, each 2-cell's three inner pixels following immediately when that 2-cell splits. This
reproduces the debugger list exactly (model self-test, 40 of 40 rays).

Rays outside the image: with W and H multiples of 4 the points (W, y) and (x, H), y and x
multiples of 4 (plus 2 and 1 sub-steps where edge cells split) are traced, each at least twice.

## 8. Open points and the runtime values that settle them

| id | unknown | probe |
|---|---|---|
| A1 | `CImage::SetIVsA(0)` really zeroes every alpha byte (read from the name, body not decoded) | after 0x5d71f1: alpha bytes of the buffer (`[[esp+0x5c]]`-based dump), or `p.A` = `al` at 0x5d7aa7 on the first call (expect 0) |
| A2 | Outside corners are really traced (LimitX = W-1 for the NULL-rect navigator) | at 0x5d7a7b: `[ebx+0x20]`, `[ebx+0x24]` (expect W-1, H-1); breakpoint 0x5d7af9 with `edi == W`: expect hits at every edge cell |
| A3 | R is the full buffer and rc[0x98]/rc[0x9c] are 0 at entry | at 0x5d71fe: `[ebp]`, `[ebp+4]`, `[ebp+8]`, `[ebp+0xc]`; `[ebx+0x98]`, `[ebx+0x9c]` |
| A4 | Sample offset (0.5, 0.5): sample mode 1 | settled by the debugger ray list; else `[edi+0x84]` at 0x5d8c59 |
| A5 | Double rounding in the model's f32 adds (x87 add then `fstp dword`) | only for sums not exact in double; FPU control word at 0x5d6a61 (same as final-stage U7) |
| A6 | Any state the tracer keeps from the out-of-image rays (textures with global state) | not visible here; if a mismatch appears, log the rays at 0x5d536d with `edi`/`ebp` of 0x5d7af9 |
