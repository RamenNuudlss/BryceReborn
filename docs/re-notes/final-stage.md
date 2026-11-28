# Progressive render + final (antialias) stage: 0x5d55f0, 0x5d5170, 0x5d62b0, 0x5d9920

Static analysis of `workdata/disasm/bryce.dis` plus constants read from `Bryce 3D.exe` (image base
0x400000). Tags: **[C]** confirmed from the quoted instructions, **[I]** inference.
Helper scripts: `workdata/notes/finalstage/consts.py` (constants, jump tables),
`workdata/notes/finalstage/aa_reference.py` (runnable model of sections 3 to 5).

## 0. Headline result, and one correction to the brief

* 0x5d62b0 is **not** a per-sample "sampler". It is the whole **antialias pass**: it loops over
  every buffer pixel, decides per pixel whether to supersample, and if so traces 7 rays and
  rewrites that one pixel. [C]
* The progressive passes do **not** go through 0x5d62b0 / 0x5d695f. Their rays are traced by
  0x5d5170 (`call 0x5e3f40` at 0x5d536d), called from the pass loop in 0x5d55f0 at 0x5d5ac0. [C]
  (A breakpoint at 0x5d695f only sees the 7-ray antialias samples.)
* **Units.** Everything in the code is in *buffer pixels*: block sizes are 16, 8, 4, 2, 1
  (`cmp esi,0x10` 0x5d596c; reset value 0x10 at 0x5d98e2), the progressive sample is at
  (col + 0.5, row + 0.5), and the 7 antialias offsets are quarter-pixel offsets inside ONE pixel.
  The brief's numbers (blocks 32..2, samples at b*k+1, "2x2 blocks", 7 rays at half-integers) are
  exactly these with every coordinate multiplied by 2. So in the debugged render the render buffer
  was W x H = 320 x 240 (300 = 20 x 15 points at step 16; 76800 = 320 x 240), or the coordinates
  were derived with a divisor twice the real one. **There is no 2x2 block and no "4 output pixels":
  one antialiased block of the brief = one buffer pixel.** [C for the code; the 320 x 240 reading
  is I, see open question U1.] Nothing in these functions upsamples; if the reference image really
  is 640 x 480 the 2x enlargement happens elsewhere (not found here).

In the rest of this note (x, y) = (col, row) are buffer pixel indices; pixel (x, y) covers
[x, x+1) x [y, y+1) and its centre is (x+0.5, y+0.5). To convert to the brief's units multiply by 2.

## 1. Constants

| addr | type | value | use |
|---|---|---|---|
| 0x62c5f8 | f32 | 0.003921569 (1/255) | byte to float when seeding the AA accumulator (0x5d67b9) |
| 0x62c718 | f32 | 1.0 | upper clamp of every traced sample |
| 0x62c71c | f32 | 0.0 | lower clamp |
| 0x62c720 | f64 | 0.5 | screen coordinate centring (x/W - 0.5) |
| 0x62c728 | f64 | 255.0 | progressive: sum * 255/n (0x5d54a1 / 0x5d54b5) |
| 0x62c730 | f64 | 1.0 | 0x5d54e0 float side buffer scale 1/[rc+0x18] |
| 0x62c748 | f32 | 31.875 (255/8) | AA: (old pixel + 7 samples) * 255/8 (0x5d6a98) |
| 0x62c750 | f64 | 100.0 | progress percentage text only |
| 0x62c760 | f64 | 1.0 | 1/n in grid sample modes |
| 0x62c778 | f64 | 1/32767 | rand() scale in random sample modes |
| 0x62c780 | f64 | -0.5 | (i - (-0.5))/n grid offsets |
| literal | i32 | 0x14 = 20 | AA threshold (`push 0x14` 0x5d6743) |
| literal | i32 | 0x10 = 16 | first progressive block size (0x5d98e2, 0x5d596c) |

AA sub-sample offset tables, built on the stack at 0x5d64ce..0x5d660b (f64):

| i | xoff `[esp+0x128+8i]` | yoff `[esp+0x160+8i]` |
|---|---|---|
| 0 | 0.5 | 0 |
| 1 | 0.25 | 0.25 |
| 2 | 0.75 | 0.25 |
| 3 | 0 | 0.5 |
| 4 | 0.5 | 0.5 |
| 5 | 0.25 | 0.75 |
| 6 | 0.75 | 0.75 |

(Which table is x: at 0x5d6820 `fld [esp+esi+0x160]` is added to `[esp+0x1a8]` = row `ebx` and
divided by H, negated: that is Y. At 0x5d6856 `fld [esp+esi+0x140]` is read with 0x18 bytes pushed,
i.e. the table at 0x128, added to `[esp+0x198]` = column, divided by W: that is X. [C])

## 2. Objects

* `rc` = render context = `view+0xed8` (caller 0x42e1b7). Constructed by 0x5d83d0 at 0x41e3c1 with
  (1, 1, 6, 0): `rc+0x84 = 1` (sample mode), `rc+0x88 = 1`, `rc+0x8c = 6`. [C]
  * `*[rc+4]` = render flag word: 0x2000 = run the antialias pass (0x5d5f79), 0x4000 = use the
    alternative renderer 0x5d6f10 instead of 0x5d55f0 (0x42e174), 0x8000 = also write a float side
    buffer through 0x5d54e0 (0x5d5b82). [C]
  * `rc+0x90` block size s, `rc+0x94` mask, `rc+0x98` resume column, `rc+0x9c` resume row,
    `rc+0xa0`/`rc+0xa4` AA resume column/row. 0x5d98e0 resets them to (16, 0, 0, 0, 0, 0). [C]
  * `rc+0x30` ray counter of the progressive passes (`inc` 0x5d5bb2), `rc+0x34` antialiased pixel
    counter (0x5d6b22).
* `buf` = locked pixel buffer (local at `[esp+0xc4]` of 0x5d55f0, built by Axiom import
  0x63c404): `buf+8` base pointer, `buf+0x14` row bytes, `buf+0x18` width, `buf+0x1c` height
  (0x5d7f62..0x5d7f73 clip against them), `buf+0x10` used as W by the AA pass (0x5d64a1). Pixels are
  32-bit `0xAARRGGBB` little endian: byte0 = B, byte1 = G, byte2 = R, byte3 = A. [C]
* `R` = render rectangle `{top, left, bottom, right}` i32 x4 (CiRect; row first: 0x5d59ac `[ebp]`
  is the outer/row start, `[ebp+4]` the column start). For a full render R = {0, 0, H, W}.
* Tracer colour = `ctx+0x21c` f32x3, index 0 = R (it lands in byte2).

## 3. Progressive passes: 0x5d55f0 (pass loop 0x5d5958..0x5d5f47) and 0x5d5170 (one pixel)

### 3.1 Pass loop [C]

```
0x5d5958  s    = rc[0x90]        ; 16 on a fresh render
0x5d595e  mask = rc[0x94]        ; 0
0x5d5964  row0 = rc[0x9c]; col0 = rc[0x98]      ; resume position, 0
0x5d596c  first = (s == 16)
0x5d5976  if arg1 == 0: s = 1; first = 1        ; non-progressive: one raster pass over all pixels
0x5d58c4  n = 0x5d8bf0(rc)                      ; samples per pixel, 1 in sample mode 1 (section 3.3)
0x5d59a1  while s != 0:
0x5d59ea    for row = R.top + row0; row < R.bottom; row += s:           ; 0x5d5a02 / 0x5d5f1a
0x5d5a16      rowflag = ((row - R.top) & mask) == 0 && !first
0x5d5a39      for col = R.left + col0; col < R.right; col += s:         ; 0x5d5a41 / 0x5d5bf6
0x5d5a4d        if rowflag && ((col - R.left) & mask) == 0: continue    ; point of a coarser pass
0x5d5ac0        c = 0x5d5170(rc, cam, &{W,H}, col, row, n)              ; f32x3, already *255
0x5d5acd        bytes = (ftol(c.r), ftol(c.g), ftol(c.b)); pixel = 0x00RRGGBB   ; alpha byte = 0
0x5d5ac8        if s == 1:  buf[row][col] = pixel                       ; 0x5d5b0d
                else:       0x5d7f50(buf, {row, col, row+s, min(col+s, R.right)}, pixel, 0)
                            ; fills the whole s x s block, clipped to the buffer (0x5d7f62..)
0x5d5b82        if *rc[4] & 0x8000: 0x5d54e0(rc, col, row, &c)          ; float side buffer only
0x5d5bb2        rc[0x30]++ ; (timer / user-abort polling, no image effect)
0x5d5c27      col0 = 0     ; (optional on-screen refresh: invert a line, Blit, invert back)
0x5d5f2a    mask = s - 1; s >>= 1; first = 0; row0 = col0 = 0
0x5d5f5d  rc[0x90] = rc[0x94] = 0
0x5d5f79  if *rc[4] & 0x2000: 0x5d62b0(arg1, rc, buf, cam, R, ...)      ; section 4
0x5d608c  0x5d98e0(rc)                                                  ; reset to s = 16
```

Consequences:

* Pass s traces the points (col, row) with both coordinates multiples of s, skipping those where
  both are multiples of 2s (they were traced by an earlier pass), in raster order (rows outer). For
  320 x 240: 300, 900, 3600, 14400, 57600 rays. [C]
* A coarse sample is *assigned* to the lattice pixel (col, row) = top-left pixel of its block and
  painted over the whole block [col, col+s) x [row, row+s); finer passes overwrite all but the
  top-left pixel. After the s = 1 pass **every pixel holds exactly one sample traced at its own
  position**, quantised to bytes; nothing is interpolated. [C]
* The stored value is bytes only (the f32 colour survives only in the optional 0x8000 side buffer,
  which the antialias pass never reads). [C]
* The on-screen refresh code (0x5d5c3d..0x5d5d89) XOR-inverts one row with 0x5d8090, blits, and
  inverts it back; it is timer driven and leaves the buffer unchanged. [C]

### 3.2 One progressive sample: 0x5d5170 [C]

```
0x5d517f  W = (f64)(i32)dims[0]; H = (f64)(i32)dims[1]       ; dims = &{buf[0x18], buf[0x1c]} (0x5d5645..)
0x5d51df  w = (1.0, 1.0, 1.0) f32                            ; [esp+0x44]
0x5d51a7  out = (0, 0, 0)
          for i in 0..n:
0x5d5246    0x5d8c50(rc, &dx, &dy, &id, i)                   ; sub-pixel offset, section 3.3
0x5d524b    Y = -((dy + row) / H - 0.5)                      ; fadd/fdiv/fsub 0x62c720/fchs
0x5d5275    X =   (dx + col) / W - 0.5
0x5d528d    0x5d8180(cam, X, Y, origin?, &dir)               ; screen point to ray direction
0x5d52b4    tmax = sqrt_(|dir|^2); dir *= sqrtinv_(|dir|^2)  ; Axiom CMath imports 0x63c5d8 / 0x63c4bc
0x5d5332    0x5e3ce0(ctx, 0, org, &dir, &w, &w, &range{0, tmax}, 0, 0, id)
0x5d5337    ctx[0x94] = rc+0x30; ctx[0x38] = rc; ctx[0x130] = rc+0x1e0
0x5d535e    0x5eb4e0(rc, ctx)
0x5d536d    0x5e3f40(ctx)                                    ; THE TRACE
0x5d5372    c = ctx[0x21c..] * ctx[0xd8..]   (f32 x f32, per channel; G and B stored to f32)
0x5d53aa    c = c < 0 ? 0 : (c > 1 ? 1 : c)  per channel, f32  ; 0x62c71c / 0x62c718; NaN gives 0
0x5d546c    out += c                          ; f32 accumulate
0x5d549c  k = (n == 1) ? 255.0 : 255.0 / n   ; f64
0x5d54bb  out = (f32)(k * out)               ; `fmul dword [edi]; fstp dword [edi]` per channel
```

The caller then does `fld dword; call _ftol` per channel (0x5d5acd..0x5d5aec), so for n = 1:

    byte = trunc( f32( f32(clamp01(c)) * 255.0 ) )

i.e. clamp in f32, multiply by 255.0 in x87, **round the product to f32**, then truncate. No gamma,
no dither. [C]

`ctx+0xd8..0xe0` is [I] the ray weight copied from the `w = (1,1,1)` argument of the constructor,
so the multiply is by 1.0 unless the tracer changes that field (open question U5).

### 3.3 Sub-pixel offset and sample count: 0x5d8c50 / 0x5d8bf0, mode = `rc+0x84` [C]

Jump tables 0x5d8c28 and 0x5d9044 (decoded by `consts.py`):

| mode | n (0x5d8bf0) | (dx, dy) (0x5d8c50) |
|---|---|---|
| 0 | 1 | (0, 0) |
| **1** | **1** | **(0.5, 0.5)** (0x5d8fb9) |
| 2 | rc[0x88] | (rand()/32767, rand()/32767) |
| 3 | rc[0x88]^2 | ((i % m) + 0.5)/m, ((i / m) + 0.5)/m with m = rc[0x88] |
| 4 | 6 | (1/3,.25) (2/3,.25) (.25,.5) (.75,.5) (1/3,.75) (2/3,.75) |
| 5, 6 | rc[0x88]^2 | grid as mode 3 plus a rand() jitter (mode 6 also returns an id from rc[0xa20+4i]) |
| 7 | 4 | not written (0x5d9037) |
| 8 | 1 | (0.5, 0.5) if rc[0x20] == 1, else a grid position from rc[0x1c] |

The view's `rc` is constructed with mode 1 (0x41e3b9 `push 1` -> `rc+0x84`), so the progressive
sample is at **(col + 0.5, row + 0.5)** = the pixel centre, which is the brief's "(b*k + 1)" in
doubled units. [C for the constructor; that nothing changes rc+0x84 later is I, see U2.]

## 4. The final stage = antialias pass: 0x5d62b0

Signature (cdecl): `0x5d62b0(u8 display, rc, buf, cam, R, rectA, rectB, progress)`; call sites
0x5d5fc2 (after the progressive loop) and 0x5d7416 (after the alternative renderer). It runs only
when `*rc[4] & 0x2000`. There is no other mode switch or per-document quality parameter inside it:
the threshold 20 and the 7 offsets are hard coded. [C]

### 4.1 Loop and the skip rule [C]

```
0x5d6470  yEnd = R.bottom - 1 ; xEnd = R.right - 1          ; [esp+0x5c], [esp+0x68]
0x5d64a1  W = (f64)(u32)buf[0x10] ; H = (f64)(u32)buf[0x1c] ; [esp+0x1b0], [esp+0x1a0]
0x5d66a1  for y = R.top + rc[0xa4]; y < yEnd; y++:          ; ebx
0x5d66e0    for x = R.left + (first row ? rc[0xa0] : 0); x < xEnd; x++:   ; [esp+0x1c]
0x5d6716      p = &buf[y][x]
0x5d6719      if p.A == 0xFF: continue                      ; already handled (resume after abort)
0x5d6743      if 0x5d9920(buf[y][x], buf[y][x+1], buf[y+1][x], buf[y+1][x+1], 20) != 1:
0x5d6b7a          p.A = 0xFF ; continue                     ; RGB untouched, no ray traced
              ... supersample this pixel (4.2) ...
```

* The last row and the last column of R are never visited (they have no x+1 / y+1 neighbour);
  their pixels keep the progressive value with A = 0. [C]
* All four pixels read by the test are still **raw progressive bytes** when they are read: the
  pass modifies only buf[y][x] itself, after the test, and pixels to the right / below have not
  been visited yet. So the skip decision depends only on the progressive image. [C]

0x5d9920(p1, p2, p3, p4, t) with p1 = (x, y), p2 = (x+1, y), p3 = (x, y+1), p4 = (x+1, y+1)
(argument order from the pushes 0x5d6743..0x5d6775: last pushed = `esi` = p1):

```
return 1 if for any channel ch in {R, G, B}:
      |p1.ch - p3.ch| > t  or  |p1.ch - p2.ch| > t  or  |p1.ch - p4.ch| > t  or  |p2.ch - p4.ch| > t
   (R: 0x5d9920..0x5d99b4 and 0x5d9aaa; B: 0x5d99c0..0x5d9a28 and 0x5d9ae8; G: 0x5d9a34..0x5d9a9e and 0x5d9acc)
return 1 if p1.A != p3.A or p1.A != p2.A or p1.A != p4.A     ; 0x5d9b04..0x5d9b4c
return 0
```

Integer byte differences, strict `>` (`cmp; jle` continues), t = 20. Pairs (p2,p3) and (p3,p4) are
not compared. In a normal run all four alpha bytes are 0 at test time (progressive pixels are
written as 0x00RRGGBB, 0x5d5adc; the 0xFF marks only exist on already visited pixels), so the
alpha clause never fires. [C for the code, I for "alpha is always 0", see U6.]

Skipped pixel = progressive value, unchanged (not copied from a neighbour, not interpolated). In
the brief's doubled units: a skipped "2x2 block" is one flat buffer pixel.

### 4.2 Supersampling one pixel [C]

```
0x5d678b  acc.r = (f32)(p.R * 0.003921569f)        ; byte2, fild; fmul dword [0x62c5f8]; fstp dword
0x5d67d7  acc.g = (f32)(p.G * 0.003921569f)        ; byte1
0x5d67f2  acc.b = (f32)(p.B * 0.003921569f)        ; byte0
0x5d6820  for i in 0..7:                            ; esi = 0, 8, .. 0x30 (`cmp esi,0x38` 0x5d6a5e)
0x5d6820    Y = -((yoff[i] + y) / H - 0.5)
0x5d6856    X =   (xoff[i] + x) / W - 0.5
0x5d6874    0x5d8180(cam, X, Y, org, &dir)
0x5d689b    tmax = sqrt_(|dir|^2); dir *= sqrtinv_(|dir|^2)
0x5d6922    0x5e3ce0(ctx, 0, org, &dir, &w(1,1,1), &w, &range{0, tmax}, 0, 0, -1)
0x5d6927    ctx[0x38] = rc; ctx[0x94] = rc+0x30; ctx[0x130] = rc+0x1e0
0x5d6950    0x5eb4e0(rc, ctx)
0x5d695f    0x5e3f40(ctx)
0x5d6964    c = ctx[0x21c..] * ctx[0xd8..]          ; [esp+0x3d4..0x3dc] * [esp+0x290..0x298]
0x5d699c    c = c < 0 ? 0 : (c > 1 ? 1 : c)         ; per channel f32, NaN gives 0
0x5d6a61    acc += c                                ; f32, each add stored with fstp dword
0x5d6a94  R = ftol(acc.r * 31.875f)                 ; product left on the x87 stack, NOT rounded to f32
0x5d6a9e  G = ftol((f32)(acc.g * 31.875f))          ; fstp dword [esp+0x3c] then fld; ftol
0x5d6aac  B = ftol((f32)(acc.b * 31.875f))
0x5d6ac3  buf[y][x] = 0xFF000000 | R << 16 | G << 8 | B      ; 0x5d6b1c
0x5d6b1f  rc[0x34]++
```

So the result is an equal-weight average of 8 values:

    pixel = trunc( 255/8 * ( old_byte/255 + sum over 7 samples of clamp01(sample) ) )

* The 8th value is the pixel's own progressive byte, i.e. the sample at the pixel centre
  (x+0.5, y+0.5) **after** its 8-bit quantisation. Sub-sample i = 4 is the same position traced
  again in float. The centre therefore has weight 2/8 (once quantised, once fresh), the six other
  positions 1/8 each. [C]
* In the brief's doubled units (bx, by) = (2x, 2y): the 7 rays are (bx+1, by), (bx+.5, by+.5),
  (bx+1.5, by+.5), (bx, by+1), (bx+1, by+1), (bx+.5, by+1.5), (bx+1.5, by+1.5), exactly the observed
  list and order. The "value at lattice point (bx, by) that is not traced" does not exist; what is
  reused is the 1-px-pass sample at (bx+1, by+1) from the byte buffer. [C]
* No neighbouring pixels' samples enter the average; samples are not shared between pixels (the
  edge positions (x+.5, y) and (x, y+.5) are traced again for each pixel that needs them). [C]
* Clamp happens per sample before averaging; samples are never stored, only accumulated. [C]
* The R channel is truncated from the unrounded x87 product, G and B from the product rounded to
  f32 first. This only matters when the product is within one f32 ulp below an integer. [C]
  (Depends on the x87 precision-control word, see U7.)

### 4.3 Per row / abort [C]

After each row (only when more than 10 timer ticks elapsed, 0x5d6ba0): if `display` the row is
inverted (0x5d8090), blitted and inverted back (0x5d6c0e..0x5d6c99); the progress text is updated;
0x5d5040 polls the message queue. On abort (0x5d6de9, 0x5d6e1e, 0x5d6e71) it stores
`rc[0xa0] = x - R.left`, `rc[0xa4] = y - R.top` and returns 0x18; the A = 0xFF marks let a resumed
pass skip finished pixels. None of this changes pixel values. On normal completion it returns 0 and
the caller resets rc via 0x5d98e0.

## 5. Order of camera rays over a whole render [C]

With flags 0x4000 clear and `arg1` (progressive display) set:

1. 0x5d8960 / 0x5eb150 set up the camera and per-render state (0x5d57eb, 0x5d57f9), then
   0x601d70 on rc+0x1e0 (0x5d58e1).
2. for s in 16, 8, 4, 2, 1: for row in range(0, H, s): for col in range(0, W, s): unless
   (s < 16 and row % 2s == 0 and col % 2s == 0): one ray at (col + 0.5, row + 0.5).
3. if `*rc[4] & 0x2000`: for y in 0..H-2: for x in 0..W-2: if the 20-level test on the progressive
   bytes fires: 7 rays at (x + xoff[i], y + yoff[i]), i = 0..6, table of section 1.

No ray is traced between the last progressive ray and the first antialias ray; the antialias pass
is a single raster sweep, each pixel's 7 rays consecutive. If `arg1 == 0` step 2 collapses to one
raster pass with s = 1 (0x5d5993) and the order of the first 76800 rays is plain raster order.
`arg1` is `1 - (app->vfunc[0xe4]() != 0)` computed at 0x42e14c..0x42e163.

The second camera argument differs between the two stages only in the ray id: the progressive
pass passes the id returned by 0x5d8c50 (-1 except in sample mode 6), the AA pass passes -1.

## 6. Other paths (not decoded in detail)

* 0x5d6f10 (flag 0x4000): walks the image in 4 x 4 cells through the recursive 0x5d7980, which
  traces cell corners with 0x5d5170 (n forced to 1, 0x5d7ad1), stores them as 0x80RRGGBB-style
  marked pixels, calls the same 0x5d9920 with threshold 20 on the four corners and either
  subdivides (`shr esi,1`, 0x5d7c1a) or fills by interpolation; it then runs the same antialias
  pass (0x5d7416). Not the path of the debugged render (that one shows 16..1 passes). [C/I]
* 0x5ebd..0x5ed8 and 0x4286../0x428d.. contain near-copies of the same logic (`push 0x14; call
  0x5d9920` at 0x5ec5e1, 0x5ed8c7, 0x4285ca, 0x428d9d; byte conversion at 0x5ebe21 / 0x5ed827).
  They are other render entry points; the facts in the brief (0x5d695f hit) select 0x5d62b0.
* 0x5d54e0 (flag 0x8000): writes or accumulates `c * (1.0 / rc[0x18])` as f32x3 at 12 bytes per
  pixel into the image `rc[0x28]` (set when `rc[0x1c] == 0`, add otherwise). Never read back by the
  code above.

## 7. Implementable summary

```
INV255 = f32(1/255); K8 = 31.875; T = 20
XO = [.5, .25, .75, 0, .5, .25, .75];  YO = [0, .25, .25, .5, .5, .75, .75]

sample(x, y):                       # continuous buffer coords
    X = x / W - 0.5;  Y = -(y / H - 0.5)          # f64
    c = trace(camera_ray(X, Y))                   # f32 x3 (times ctx weight, normally 1)
    return [0 if !(v >= 0) else min(v, 1) for v in c]      # f32

# progressive (bytes, alpha 0)
s = 16; mask = 0; first = true
while s:
    for row in 0, s, 2s .. < H:
        for col in 0, s, 2s .. < W:
            if !first and (row & mask) == 0 and (col & mask) == 0: continue
            c = sample(col + 0.5, row + 0.5)
            px = [trunc(f32(v * 255.0)) for v in c]
            fill buf[row .. min(row+s,H))[col .. min(col+s,W)) = px, A = 0
    mask = s - 1; s >>= 1; first = false

# antialias (only if flag 0x2000)
for y in 0 .. H-2:
    for x in 0 .. W-2:
        p1 = buf[y][x]; p2 = buf[y][x+1]; p3 = buf[y+1][x]; p4 = buf[y+1][x+1]
        if !any(|a.ch - b.ch| > T for ch in RGB for (a,b) in [(p1,p3),(p1,p2),(p1,p4),(p2,p4)]):
            buf[y][x].A = 0xFF; continue
        acc = [f32(p1.ch * INV255) for ch in RGB]
        for i in 0..6:
            acc = f32(acc + sample(x + XO[i], y + YO[i]))
        buf[y][x] = (trunc(acc.r * K8), trunc(f32(acc.g * K8)), trunc(f32(acc.b * K8)), 0xFF)
```

Note `(x + xoff) / W` is computed as written (offset + integer first, then divide), in f64.

## 8. Open questions and the runtime values that settle them

| id | unknown | probe |
|---|---|---|
| U1 | Real buffer size, hence whether the brief's coordinates are doubled, and whether a 2x enlarge exists elsewhere | At 0x5d64a1 `ecx = [eax+0x10]` (AA W) and 0x5d64b7 `edx = [eax+0x1c]` (AA H); at 0x5d517f / 0x5d518b the two ints at `[eax]`, `[eax+4]` (progressive W, H). Expect 320 / 240 for the debugged scene. Also check `[eax+0x10] == [eax+0x18]` at 0x5d64a1 (AA uses +0x10, progressive +0x18). |
| U2 | Sample mode at render time | `[edi+0x84]` at 0x5d8c59 (expect 1), `[ecx+0x88]` at 0x5d8bf0; return of 0x5d8bf0 at 0x5d58c9 (expect 1). |
| U3 | Render flags | `eax = *[rc+4]` at 0x5d5f79 (bit 0x2000 = AA on), at 0x5d5b80 (0x8000), `ecx` at 0x42e172 (0x4000). Which document / render-palette setting drives 0x2000 was not traced. |
| U4 | Progressive vs single raster pass | byte `[esp+0x1d8]` at 0x5d5976 (non-zero = 16..1 passes). |
| U5 | The per-channel factor ctx+0xd8..0xe0 | f32 x3 at `[esp+0x290]` at 0x5d6964 (AA) and `[esp+0x160]` at 0x5d5372 (progressive); expect 1.0. |
| U6 | Alpha bytes seen by the test | byte `[esi+eax+3]` at 0x5d6719 and the four dwords passed at 0x5d677b; expect A = 0 everywhere on a fresh render. |
| U7 | x87 precision control during 0x5d6a94 | FPU control word at 0x5d6aba (53-bit or 64-bit; only affects R when acc.r * 31.875 is within rounding of an integer). |
| U8 | `org` / second argument of 0x5d8180 and 0x5e3ce0 (camera origin block `[ebp+0x10]` / `[ebp+0x14]`), contents of 0x5eb4e0 | Outside this note; identical in both stages, so it does not affect the reconstruction rule. |
