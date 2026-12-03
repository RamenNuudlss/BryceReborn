# Nano preview renderer: 0x5eb900 (driver), 0x5ed4a0 (recursive cell), 0x5ed330, 0x5ed290, 0x5ed110

Static analysis of `workdata/disasm/bryce.dis`, constants and import names read from
`Bryce 3D.exe`. Same notation as `final-stage.md` / `adaptive-renderer.md`: **[C]** confirmed from
the quoted instructions, **[I]** inference. Nothing here was run in a debugger.
Runnable model: `workdata/notes/finalstage/nano_preview_reference.py` (`render(W, H, sample)`).

(x, y) = (col, row) are buffer pixel indices, pixel (x, y) covers [x, x+1) x [y, y+1).

## 0. Headline

* 0x5ed4a0 is a **near-copy of the adaptive renderer's 0x5d7980** (same corner order, same alpha
  "has a value" marker 0x80, same 0x5d9920 test with threshold 20, same recursion order and
  clipping, same integer bilinear fill; 0x5ed330 = 0x5d7790 and 0x5ed290 = 0x5d76f0 instruction
  for instruction, minus the 0x8000 side buffer). [C]
* The differences are: (a) the ray is built inline by 0x5ed110 + 0x5e3ce0 + 0x5e3f40 instead of
  0x5d5170; (b) the sub-pixel offset is **0.5 (pixel centre) or 0.0 (pixel corner)** depending on
  the object's antialias byte `this+1`; (c) byte conversion truncates the unrounded product;
  (d) the top-level cell size is the field `this+4` (4 from the constructor), not a literal;
  (e) the abort poll peeks the Windows message queue. [C]
* The driver 0x5eb900 has **two modes**: `this[4] == 1` is a block-progressive renderer (the
  0x5d55f0 pass loop, first block size `this[8]`), anything else is the recursive walk with cell
  size `this[4]`. After either, if `byte this[1] == 1`, an inline copy of the antialias sweep
  (7 rays, threshold 20) runs. [C]
* Rays differ from normal render rays by the render context, not by a ray-context flag: the nano
  view's `rc` has **max ray depth 3** (main view: 6) and its render flag word is a **copy of the
  main view's flag word with 0x400 / 0x800 / 0x1000 cleared**. The ray context itself is built
  with exactly the arguments of the antialias pass (id -1). [C]

## 1. Objects and constants

`N` = the "nano render context" (`this` of 0x5eb900 / 0x5ed4a0 / 0x5ed110). Constructor 0x5eb7a0,
attach 0x5eb800, per-render set-up 0x5eb830. [C]

| off | set by | meaning |
|---|---|---|
| +0x00 u8 | 0x5eb7cf | copy of `byte [N+0x120]` |
| +0x01 u8 | 0x5eb7dc := 0 | antialias switch: 1 = corner sampling + AA sweep (0x5ed116, 0x5ec354) |
| +0x02 u8 | 0x5eb7e0 := 0 | display only: invert the row around the AA blit (0x5ecb30) |
| +0x04 i32 | 0x5eb7e4 := 4 | mode / cell size: 1 = progressive, else recursive cell size (0x5ebb75, 0x5eba88) |
| +0x08 i32 | 0x5eb7eb := 1 | progressive: first block size (0x5ebbc0, reset value 0x5eccea) |
| +0x10 | 0x5eb7a7 (0x5d8160) | camera block `cam`; `rc[0xc] = N+0x10` (0x5eb81c) |
| +0x90 | 0x5eb7b7 (0x5d8130) | render settings block; dword 0 = flag word := 0x3bf; `rc[4] = N+0x90` (0x5eb810) |
| +0xb8 | 0x5eb804 | `rc` (a normal render context, built by 0x5d83d0) |
| +0xc0 / +0xc4 | | progressive resume: block size / mask |
| +0xc8 / +0xcc | | resume row y / column x (both modes) (0x5eba8b, 0x5ed02a) |
| +0xd0 / +0xd4 | | AA resume row / column (0x5ec52d, 0x5ec553) |
| +0xd8 / +0xdc | | last blitted row (display) |
| +0xe0 f64x3 | 0x5eb848 (0x5d8960 arg2) | ray origin (passed to 0x5e3ce0 and 0x5d8180) |
| +0xf8 f64x3 | 0x5eb848 (0x5d8960 arg1) | image-plane base point `F` used by 0x5ed110 |
| +0x110 f64 | 0x5eb86f | `sx = cam[0x68] / dims[0]` (`fild [dims]; fdivr dword [cam+0x68]`) |
| +0x118 f64 | 0x5eb87e | `sy = cam[0x6c] / dims[1]` |
| +0x120 | 0x5eb7c8 (0x601ca0), 0x5eb896 (0x601d70) | the object stored in ctx+0x130 (main render: rc+0x1e0) |
| +0x160 | 0x5ecd32 | elapsed ticks of the last render |

* `rc = N[0xb8]`: `rc[8]` -> object whose `[+8]` is the CImage (0x5eb917..0x5eb91a);
  `rc[0xc]` = cam; `rc+0x30` counters (ctx+0x94); `rc[0x34]` antialiased-pixel counter
  (0x5ec9ac). [C]
* `nav` = `CImNavigator` at `[esp+0xe8]` of the driver, `??0CImNavigator(image, NULL, 1, 0, 0)`
  (0x5eb91f..0x5eb937, import 0x63c404). Fields as in adaptive-renderer.md: +0x08 base,
  +0x10 UnitsPerRow, +0x14 BytesPerRow, +0x1c TotalY, +0x20 LimitX (= W-1), +0x24 LimitY (= H-1).
  The driver uses **W = nav.UnitsPerRow (`[esp+0xf8]`), H = nav.TotalY (`[esp+0x104]`)**. [C for
  the fields used; that they equal the image size for a NULL rect is as in adaptive-renderer.md]
* Constants: 0x62caf0 f64 0.0, 0x62cb08 f64 0.5 (sub-pixel offset; also the 0.5 of the AA
  sweep), 0x62cafc f32 0.0 / 0x62caf8 f32 1.0 (clamp), 0x62cb28 f64 255.0 (recursive byte
  conversion), 0x62cb00 f32 255.0 (progressive byte conversion), 0x62cb20 f32 31.875 (AA),
  0x62c5f8 f32 1/255 (AA seed). Literals: threshold 20 (`push 0x14` 0x5ed88d, 0x5ec5b1), marker
  `mov byte [ebp+3],0x80` (0x5ed86c, 0x5edbe0).
* Imports: 0x63c3c4 `CImVector(const&)`, 0x63c608 / 0x63c60c CImVector vector ctor / dtor,
  0x63c590 `CImVector::Set(u8,u8,u8,u8)`, 0x63c050 / 0x63c494 C2iVector ctor / dtor, 0x63c468
  `CTimer::DeltaTicks`, 0x63c3bc `CAppl::Appl`, 0x63cca4 / 0x63cca8 / 0x63ccac PeekMessageA /
  TranslateMessage / DispatchMessageA, 0x63cd80 timeGetTime, 0x63c4c4 `LREAL_INF`, 0x63c5d8 /
  0x63c4bc `CMath::sqrt_` / `sqrtinv_`, 0x63c780 `CImage::SetIVsA`, 0x63c47c `CImage::Blit`,
  0x61fba0 -> `_ftol`.

## 2. Driver: 0x5eb900 `N->Render(CiPoint* dstOrigin, u8 poll)` thiscall, `ret 8` [C]

Frame: `push ebp; mov ebp,esp; and esp,-8; sub esp,0x44c`; arg1 `[ebp+8]` (used only for the
Blit destination), arg2 `[ebp+0xc]` (byte: 1 = poll for user abort). Callers: 0x408720 (nano view,
poll = 1), 0x40887f (nano view, poll = 0), 0x500115 (a second owner, object at +8, poll = 1).

```
0x5eb911  rc = N[0xb8]; image = [rc[8] + 8]
0x5eb937  nav = CImNavigator(image, NULL, 1, 0, 0)              ; [esp+0xe8]
0x5eb97b  if !nav.IsValid() ...: return 9                        ; 0x5eb9f5 / 0x5eba60
0x5eba6e  if N[0xcc] == 0 and N[0xc8] == 0: image.SetIVsA(0)     ; fresh render: alpha := 0
0x5eba88  size = N[4]; x = N[0xcc]; y = N[0xc8]                  ; [esp+0x14], [esp+0xc], edi
0x5ebaea  (three CTimer locals started: [esp+0xc4] blit, [esp+0x98] poll, [esp+0x15c] total)
0x5ebb61  N[0x160] = 0; 0x56db00(rc[0x10])
0x5ebb75  if N[4] == 1: progressive mode (section 6), then goto AA
0x5ecdea  W = nav.UnitsPerRow ([esp+0xf8]); H = nav.TotalY ([esp+0x104])
0x5ecdf1  while y < H:                                           ; unsigned, 0x5ecdf3 / 0x5ed01b
0x5ecdfd      while x < W:                                       ; unsigned, 0x5ece04 / 0x5ecf46
0x5ece0a          timer = poll ? &pollTimer : NULL               ; neg cl; sbb; and
0x5ece38          if 0x5ed4a0(N; &nav, x, y, size, timer): abort -> 0x5ed026
0x5ece50          x += size
0x5ece52          (if poll and pollTimer >= 5 ticks: Appl()->vfunc[0x120] / PeekMessage loop,
                   abort -> 0x5ed09d)
0x5ecf53      y += size; x = 0                                   ; `mov [esp+0xc],ebx`, ebx = 0
0x5ecf61      if y >= H or blitTimer >= 10 ticks:                ; display only
0x5ecfe6          image.Blit(hdc, rows N[0xd8] .. min(y, H), ...); N[0xd8] = y
0x5ec354  AA: if byte N[1] == 1: antialias sweep (section 7)
0x5eccea  N[0xc0] = N[8]; N[0xbc] = N[0xc4] = N[0xd8] = N[0xdc] = N[0xcc] = N[0xc8] = N[0xd4]
          = N[0xd0] = 0; N[0x160] = totalTimer.DeltaTicks(); return 0
abort:    N[0xcc] = x; N[0xc8] = y (0x5ed026 / 0x5ed09d) or N[0xd4] / N[0xd0] in the AA sweep
          (0x5ecc2d); return 0x18
```

* **Rectangle**: the whole image of the navigator, x in [0, W), y in [0, H). There is no render
  rectangle argument (unlike 0x5d6f10's `R`); arg1 only offsets the Blit destination. [C]
* **Top-level cells**: origin (size*i, size*j), **raster order, rows outer**, all with the full
  `size = N[4]`; no special handling of a partial last column / row (clipping is inside
  0x5ed4a0 / 0x5ed330). The initial arguments of 0x5ed4a0 are (&nav, x, y, N[4], timer-or-NULL).
  Push order 0x5ece2a..0x5ece35: timer, size (`[esp+0x14]`), y (`edi`), x (`[esp+0xc]`), &nav;
  `ecx = esi = N`. [C]
* Nothing is remembered outside the pixel buffer; shared corners are found again through the
  alpha byte. [C]
* A resumed call (N[0xc8] / N[0xcc] non-zero) skips SetIVsA and continues at the stored cell. [C]
* Where W and H come from: the image `[rc[8]+8]`. The ray scale uses a separate pair `dims`
  passed to 0x5eb830 (nano view: `{[obj+0xac], [obj+0xb4]}` with obj = `[view+0xfc]`,
  0x408cbb..0x408ce0). That dims == (W, H) is [I].

## 3. One cell: 0x5ed4a0 `N->Cell(nav, x, y, s, timer)` thiscall, `ret 0x14` [C]

Frame: `sub esp,0x2dc` + 4 pushes; `this` saved at `[esp+0x14]` (0x5ed4b3). Arguments after the 4
pushes: nav `[esp+0x2f0]` (kept in `esi`), x `+0x2f4`, y `+0x2f8`, s `+0x2fc`, timer `+0x300`.
Returns 1 only on user abort, else 0.

```
0x5ed4a8  if timer != NULL and timer.DeltaTicks() >= 5:
0x5ed4ce      if Appl()->vfunc[0x120](): return 1
0x5ed4ec      while PeekMessageA(&msg, 0, 0, 0, PM_REMOVE):
0x5ed50e          m = msg.message
                  if !(0x200 <= m <= 0x209 or 0x100 <= m <= 0x108): Translate/DispatchMessage
0x5ed540          if m == 0x201 or m == 0x204 or m == 0x100: return 1   ; L/R button down, key down
0x5ed577      timer[8] = timeGetTime() * 3 / 50                         ; restart
0x5ed58d  range = {0.0, LREAL_INF}        ; f64 x2 at [esp+0x60] / [esp+0x68]
0x5ed5a9  w = (1.0f, 1.0f, 1.0f)          ; [esp+0x54]
0x5ed5c1  c[0..3] : CImVector at [esp+0x1c + 4i];  pt[0..3] : C2iVector at [esp+0x30 + 8i]
0x5ed5ef  pt[0] = (x,   y)        TL
          pt[1] = (x+s, y)        TR
          pt[2] = (x+s, y+s)      BR
          pt[3] = (x,   y+s)      BL
0x5ed631  for i in 0..3:                                     ; `cmp eax,4; jb` 0x5ed880
0x5ed641      (px, py) = pt[i]; dummy = 0                    ; [esp+0x50]
              if px > nav.LimitX or py > nav.LimitY:         ; signed jg, 0x5ed652 / 0x5ed65a
                  p = &dummy
              else:
                  p = nav.base + py*nav.BytesPerRow + px*4
0x5ed668      if p.A != 0:                                   ; already has a value
0x5ed66f          c[i] = *p
0x5ed674          if s == 1: return 0                        ; -> 0x5edb3e
                  continue
0x5ed699      0x5ed110(N; &pt[i], &dir, &range)              ; section 4: dir, range[0] = length
0x5ed6cf      0x5e3ce0(ctx; 0, N+0xe0, &dir, &w, &w, &range, 0, 0, -1)   ; ctx at [esp+0xa4]
0x5ed6d8      ctx[0x130] = N+0x120; ctx[0x38] = rc; ctx[0x94] = rc+0x30
0x5ed705      0x5eb4e0(rc, &ctx)
0x5ed714      0x5e3f40(&ctx)                                 ; THE TRACE
0x5ed719      col = ctx[0x21c..] * ctx[0xd8..]               ; f32 x f32 per channel
0x5ed751      col = col < 0 ? 0 : (col > 1 ? 1 : col)        ; f32, NaN gives 0
0x5ed817      if s == 1: goto ONE
0x5ed820      B = ftol(col.b * 255.0); G = ftol(col.g * 255.0); R = ftol(col.r * 255.0)
0x5ed85f      tmp.Set(0, R, G, B)                            ; CImVector at [esp+0x2c]
0x5ed865      c[i] = tmp; c[i].A = 0x80; *p = c[i]           ; *p is the dummy when outside
0x5ed88d  if 0x5d9920(c[0], c[1], c[2], c[3], 20) == 0:      ; -> 0x5edab7
0x5edafc      0x5ed330(N; nav, &pt[0], s, c[0], c[1], c[2], c[3])       ; fill, section 5
              return 0
0x5ed8f8  h = s >> 1
0x5ed8fe  if 0x5ed4a0(N; nav, x,   y,   h, timer): return 1  ; TL
0x5ed95e  right = (x + h <= nav.LimitX)                      ; `cmp LimitX, x+h; sbb; inc`, unsigned
0x5ed966  below = (y + h <= nav.LimitY)
0x5ed971  if right:
0x5ed98d      if 0x5ed4a0(N; nav, x+h, y,   h, timer): return 1     ; TR
0x5ed9de      if !below: return 0                            ; -> 0x5edb01
0x5ed9fa      if 0x5ed4a0(N; nav, x+h, y+h, h, timer): return 1     ; BR
0x5eda47  if below:
0x5eda6a      if 0x5ed4a0(N; nav, x,   y+h, h, timer): return 1     ; BL
0x5edb01  return 0
ONE (0x5edb7b):
          q = nav.base + y*nav.BytesPerRow + x*4             ; from the ARGUMENTS x, y, unchecked
          q.Set(0, R, G, B) via tmp; q.A = 0x80; return 0
```

Details:

* **Calling convention**: thiscall, `ecx` = N, 5 stack arguments (nav, x, y, s, timer), callee
  cleans (`ret 0x14`). At every recursive site `ecx` is reloaded from `[esp+0x14]` (+ pushes):
  0x5ed8f4, 0x5ed987, 0x5ed9f1, 0x5eda62. [C]
* **Sample order inside a cell**: TL, TR, BR, BL = (x,y), (x+s,y), (x+s,y+s), (x,y+s), skipping
  those whose alpha is already non-zero. [C]
* **Ray position**: `0x5ed110` is given the integer point; the continuous image coordinate is
  **(px + off, py + off)** with off = 0.5 when `byte N[1] != 1` (pixel centre, the constructor
  default) and off = 0.0 when `byte N[1] == 1` (pixel top-left corner). Section 4. [C]
* **Reuse vs retrace**: a point inside the image is traced only if its pixel's alpha byte is 0;
  otherwise the stored bytes are reused (`c[i] = *p`). "Has a value" = alpha != 0; traced pixels
  get 0x80, interpolated pixels also carry 0x80 (copied from c0 in the fill). Image alpha is
  cleared by SetIVsA(0) at the start of a fresh render. [C; SetIVsA zeroing every alpha byte is
  read from the name]
* **Points beyond the last row / column** (px > W-1 or py > H-1): `p = &dummy` with dummy = 0,
  i.e. alpha 0, so the point is **traced at its real out-of-image position (px + off, py + off)
  every time any cell or sub-cell needs it**; the result goes into the dummy and into c[i], takes
  part in the test and in the fill, and is never stored in the image. Identical to the adaptive
  renderer. [C]
* **Test**: 0x5d9920(p1 = TL, p2 = TR, p3 = BR, p4 = BL, 20). Push order 0x5ed88d..0x5ed8c1:
  20, then c[3] (`[esp+0x30]` with 8 bytes pushed = 0x28), c[2], c[1], c[0] last. So it fires
  when for some channel |TL-BR| > 20 or |TL-TR| > 20 or |TL-BL| > 20 or |TR-BL| > 20, on the
  stored bytes (final-stage.md 4.1). The alpha clause cannot fire (all four are 0x80). [C]
* **Subdivision**: h = s >> 1, children in the order TL (x,y), TR (x+h,y), BR (x+h,y+h),
  BL (x,y+h); TR and BR only if x+h <= W-1, BR and BL only if y+h <= H-1. A subdivided cell is
  not filled itself. [C]
* **Stopping size**: s == 1. Only pt[0] is looked at: pixel (x, y) is traced if its alpha is 0,
  otherwise untouched; no test, no fill (0x5ed674, 0x5ed817). With the top-level size 4 the
  recursion depth is 4 -> 2 -> 1. [C]
* **Byte conversion** (differs from the adaptive renderer): clamp in f32
  (`fstp dword [esp+0x2c0..0x2c8]`), then `fld dword; fmul qword [0x62cb28]; call _ftol` with the
  product left on the x87 stack: `byte = trunc(f32(clamp01(c)) * 255.0)`, **not rounded to f32
  before truncation** (0x5d5170 rounds the product to f32 first). Pixel = Set(0, R, G, B) then
  alpha := 0x80. [C; that `CImVector::Set`'s argument order (a, r, g, b) puts R in byte 2 is I,
  from the adaptive renderer's 0x80RRGGBB layout]
* No float side buffer: there is no 0x5d54e0 call anywhere in 0x5ed4a0 / 0x5ed330. [C]
* The abort poll swallows mouse (0x200..0x209) and keyboard (0x100..0x108) messages without
  dispatching them and aborts on WM_LBUTTONDOWN, WM_RBUTTONDOWN or WM_KEYDOWN. No image effect
  on an uninterrupted render. [C]

## 4. The ray: 0x5ed110 `N->PixelRay(C2iVector* pt, f64 dir[3], f64* len)` thiscall, `ret 0xc` [C]

```
0x5ed110  off = (byte N[1] == 1) ? 0.0 (0x62caf0) : 0.5 (0x62cb08)
0x5ed12d  u = pt.x * N[0x110] + off * N[0x110] - (f32)cam[0x70]      ; cam = [N[0xb8] + 0xc]
0x5ed153  v = pt.y * N[0x118] + off * N[0x118] - (f32)cam[0x74]
0x5ed169  P = N[0xf8..0x108] + u * cam[0x00..0x10] - v * cam[0x18..0x28]     ; f64 x3
0x5ed1e4  d = P - N[0xe0..0xf0]
0x5ed22a  *len = sqrt_(d.d)                    ; written to range[0] by the caller's pointer
0x5ed25d  dir = d * sqrtinv_(d.d)
```

* With `N[0x110] = cam[0x68] / dims[0]` and `N[0x118] = cam[0x6c] / dims[1]` (0x5eb85e..0x5eb87e)
  this is the perspective branch of 0x5d8180 (`u = cam[0x68]*X - cam[0x70]`,
  `v = cam[0x6c]*Y + cam[0x74]`, `P = cam[0x48..] + u*cam[0..] + v*cam[0x18..]`) evaluated at
  X = (px+off)/dims[0] - 0.5, Y = -((py+off)/dims[1] - 0.5), **provided**
  `N[0xf8..] = cam[0x48..] - 0.5*cam[0x68]*cam[0..] + 0.5*cam[0x6c]*cam[0x18..]`. 0x5d8960
  (which fills N+0xf8 and N+0xe0) does compute half-extent vectors `0.5 (0x62c770) * cam[0x68]
  * right` and `0.5 * cam[0x6c] * up` and subtracts / adds them (0x5d8b0f..0x5d8b7f), but its
  full expression was not decoded. So "the ray of (px, py) is the normal camera ray through
  continuous image coordinate (px + off, py + off)" is **[I]** for the exact base point, [C] for
  the per-pixel step and the offset.
* The product order is `px*sx + off*sx` (two multiplies, one add), not `(px + off) * sx` and not
  `(px + off) / W`: last-bit differences against 0x5d8180's `(x + off) / W - 0.5` are possible. [C]
* 0x5ed110 has **no projection switch**: 0x5d8180 tests `cam[0x78] & 0x9c000` (0x8000 and
  0x10000 select other projections); the recursive and progressive nano rays always use the
  planar formula. The nano AA sweep (section 7) does call 0x5d8180. [C]
* `range`: the caller's `{0.0, LREAL_INF}` pair; 0x5ed110 overwrites the first f64 with |d|
  (same layout and same treatment as 0x5d5170: `fstp qword [esp+0x58]` at 0x5d52ba onto its
  `{0, 0, INF}` block). It is re-initialised only at function entry (0x5ed58d), so for the 2nd..4th
  corner of the same call the first f64 still holds the previous corner's length when 0x5ed110
  is entered; 0x5ed110 overwrites it before the trace, so no effect. [C]

## 5. Fill: 0x5ed330 `N->Fill(nav, &pt0, s, c0, c1, c2, c3)` thiscall, `ret 0x1c`, and 0x5ed290 [C]

Arguments after `sub esp,0x14` + 4 pushes: nav `[esp+0x28]`, &pt0 `+0x2c`, s `+0x30`, c0 (TL)
`+0x34`, c1 (TR) `+0x38`, c2 (BR) `+0x3c`, c3 (BL) `+0x40` (pushed at 0x5edab7..0x5edafb: c3 first).

```
0x5ed357  nx = min(x0 + s, nav.UnitsPerRow) - x0          ; signed jle
0x5ed36c  ny = min(y0 + s, nav.TotalY)      - y0
0x5ed34d  top = 0; bot = 0                                ; [esp+0x14], [esp+0x10]
0x5ed37d  out = c0                                        ; [esp+0x1c]
0x5ed3a8  for i in 0 .. nx-1:
0x5ed3ac      tx = (i << 8) / nx                          ; cdq; idiv
0x5ed3d8      0x5ed290(c0, c1, &top, tx)                  ; top edge    TL -> TR
0x5ed401      0x5ed290(c3, c2, &bot, tx)                  ; bottom edge BL -> BR
0x5ed40c      for j in 0 .. ny-1:
0x5ed414          p = nav.base + (y0 + j)*nav.BytesPerRow + (x0 + i)*4
0x5ed420          if p.A != 0: continue                   ; keeps traced pixels
0x5ed42a          ty = (j << 8) / ny
0x5ed458          0x5ed290(top, bot, &out, ty)
0x5ed461          *p = out                                ; whole dword, alpha included (0x80)
```

`0x5ed290(a, b, out*, t)`: t == 0 -> `*out = a` (whole dword); t >= 0xff -> `*out = b`; else per
channel R (byte 2), G, B: `out.ch = low8(a.ch + ((b.ch - a.ch) * t >> 8))`, alpha of out untouched
(0x5ed2bd..0x5ed324). Identical to 0x5d76f0; the formula, weights (i/nx, j/ny with the clipped
nx, ny), and "which pixels" of adaptive-renderer.md section 4 apply unchanged. The only
difference from 0x5d7790 is the missing `*rc[4] & 0x8000` side-buffer call.

## 6. Progressive mode (`N[4] == 1`): 0x5ebb7f..0x5ec29d [C, decoded less deeply]

```
0x5ebb86  s = N[0xc0]; mask = N[0xc4]; first = (s == N[8])
0x5ebbe7  while s != 0:
0x5ebbfb    for y = N[0xc8] (then 0); y < H; y += s:
0x5ebc19      rowflag = (y & mask) == 0 and !first
0x5ebc31      for x = N[0xcc] (then 0); x < W; x += s:
0x5ebc49        if rowflag and (x & mask) == 0: continue        ; point of a coarser pass
0x5ebcb5        0x5ed110 / 0x5e3ce0 / 0x5eb4e0 / 0x5e3f40 exactly as in section 3
0x5ebd5a        col = ctx[0x21c..] * ctx[0xd8..] (0x5edc30); clamp01 in f32
0x5ebe21        col = (f32)(col * 255.0f)                        ; 0x62cb00, stored with fstp dword
0x5ebe48        pixel = 0x00RRGGBB (ftol per channel)            ; alpha 0
                if s == 1: buf[y][x] = pixel                     ; 0x5ebea5
                else:      0x5d7f50(&nav, &rect, pixel, 0)       ; block fill, 0x5ebf00
0x5ec27e    mask = s - 1; s >>= 1; first = 0
```

This is the 0x5d55f0 pass loop with `N[8]` as the first block size (1 from the constructor, i.e.
a single raster pass at s = 1) and the sample at (x + off, y + off). Byte conversion here is
`trunc(f32(f32(clamp01(c)) * 255.0f))`, as in the main progressive renderer.

## 7. Antialias sweep inside the driver (`byte N[1] == 1`): 0x5ec354..0x5ecc16 [C]

An inline copy of 0x5d62b0 (the driver does not call 0x5d62b0):

```
0x5ec35e  xEnd = W - 1; yEnd = H - 1; Wd = (f64)W; Hd = (f64)H   ; W = UnitsPerRow, H = TotalY
0x5ec39f  xoff = [.5, .25, .75, 0, .5, .25, .75] ([esp+0x1a0..]); yoff = [0, .25, .25, .5, .5, .75, .75] ([esp+0x1d8..])
0x5ec52d  for y = N[0xd0]; y < yEnd; y++:
0x5ec553    for x = N[0xd4] (then 0); x < xEnd; x++:
0x5ec590      p = &buf[y][x]; if p.A == 0xFF: continue
0x5ec5e1      if 0x5d9920(buf[y][x], buf[y][x+1], buf[y+1][x], buf[y+1][x+1], 20) != 1: continue
0x5ec5f1      acc = (f32)(p.R, p.G, p.B) * (1/255)
0x5ec67b      for i in 0..6:
                  Y = -((yoff[i] + y) / Hd - 0.5); X = (xoff[i] + x) / Wd - 0.5
0x5ec6d3          0x5d8180(cam; X, Y, N+0xe0, &dir); len = sqrt_; dir *= sqrtinv_
0x5ec7b1          0x5e3ce0(ctx; 0, N+0xe0, &dir, &w, &w, &range{len, INF}, 0, 0, -1); same ctx fields
0x5ec7f0          0x5e3f40(ctx); c = clamp01(ctx[0x21c..] * ctx[0xd8..]); acc += c    ; f32
0x5ec925      R = ftol(acc.r * 31.875f) (unrounded); G, B = ftol((f32)(acc * 31.875f))
0x5ec9a3      buf[y][x] = 0xFF000000 | R << 16 | G << 8 | B; rc[0x34]++
```

* One difference from 0x5d62b0: a pixel whose test does not fire is **left untouched, its alpha
  is not set to 0xFF** (`jne 0x5ec9af` at 0x5ec5eb goes straight to the abort poll). [C]
* With `byte N[1] == 1` the base sample of every pixel is at the corner (x, y) (off = 0), and
  the 7 sweep offsets are the other 7 points of the 8-point pattern; with the main renderer the
  base sample is at (x+.5, y+.5) and offset i = 4 repeats it. [C for the offsets]
* Interaction with the recursive mode: the sweep reads traced and interpolated bytes alike
  (alpha 0x80 everywhere, so the alpha clause of the test does not fire). [C]

## 8. What distinguishes these rays from normal render rays

Ray context: nothing. `0x5e3ce0(ctx; 0, origin, &dir, &w(1,1,1), &w, &range, 0, 0, -1)` followed
by `ctx[0x38] = rc`, `ctx[0x94] = rc+0x30`, `ctx[0x130] = N+0x120`, `0x5eb4e0(rc, ctx)`,
`0x5e3f40(ctx)` (0x5ed69e..0x5ed714) is argument for argument the sequence of 0x5d5170 /
0x5d62b0 (final-stage.md 3.2 / 4.2) with id = -1 and N+0x120 in the role of rc+0x1e0. No byte or
dword of ctx is written between the constructor and the trace other than those three fields. [C]

The differences are all in what the tracer reads through `ctx[0x38]` = rc:

1. **Ray depth limit.** The nano view builds its rc with `0x5d83d0(1, 1, 3, 'brpT')`
   (0x404bc3..0x404bd6: `push 0x62737054; push 3; push 1; push 1`), so `rc[0x8c] = 3`
   (0x5d8412). The main view passes 6 (final-stage.md section 2), and `[[ctx+0x38]+0x8c]` is the
   reflection / transmission depth limit (0x5e59f6, br3-format.md "Ray depth limit 6"). The
   second owner of a nano context (0x4fe413..0x4fe426) passes 6. [C]
2. **Render flag word** `*rc[4]` = dword at N+0x90 (0x5eb800: `rc[4] = N+0x90`).
   * Constructor value 0x3bf (0x5eb7ac `push 0x3bf`, 0x5d8130), the same base value as the main
     view's word (0x41f9e0 `mov [view+0xeb0], 0x3bf`).
   * 0x40a010 (nano view, when its kind `[view+0x94] != 'skyo'`): `*rc[4] = [G+0xeb0]` with
     G = `[0x635018]` (0x40a072..0x40a07e): a **copy of the main view's current flag word**,
     i.e. whatever texture / shadow / reflection switches and the 0x2000 / 0x4000 bits the
     document has at that moment. [C; that G+0xeb0 is the word the main rc points to: 0x41e3a9
     `lea ecx,[esi+0xeb0]`, 0x418568 `or [esi+0xeb0],0x2000`]
   * The polling render 0x408540 then clears three bits before calling the driver:
     `and [flags],0xfffffbff / 0xfffff7ff / 0xffffefff` (0x408642..0x40865a) = **~0x400, ~0x800,
     ~0x1000**. In the tracer these select the special outputs at 0x5e3fad (0x400: constant
     white / black by object), 0x5e3fe6 (0x1000: grey from distance `ctx[0x140]`), 0x5e404f
     (0x800). So the nano preview always renders the normal colour image. The non-polling
     render 0x408770 does not clear them. [C for the bits; their names (mask / distance /
     altitude render) are I]
   * The bits 0x2000 (antialias) and 0x4000 (adaptive) of the copied word are **not read** by
     0x5eb900; its own switches are `byte N[1]` and `N[4]`. [C]
3. **Settings block** N+0x90: 0x408540 / 0x408770 also write `[N+0x94]` = scene pointer
   `[view+0x1090]`, `[N+0x98..0xa0]` = 3 dwords from scene+0x544, `[N+0xa8]` f64 = scene+0x550,
   `[N+0xb0]` f64 = scene+0x208 (0x4085d4..0x408639). The nano view renders **its own scene
   object** `[view+0x1090]` (created by 0x40a220 on first use), not the document's. [C for the
   writes; what the scene contains is outside this note]
4. No "preview", "no bump" or "no texture" switch is set anywhere in 0x5eb900, 0x5ed4a0,
   0x5ed110 or 0x408540. If bump / texture evaluation is seen for some nano rays and not for
   others, the candidates visible from here are: the copied flag word (it follows the document's
   switches at the time 0x40a010 ran; texture evaluation is gated on bits of that word, e.g.
   `[[ctx+0x38]+4][0] & 0x200` in volume-texture-point.md), the depth limit 3 (secondary hits at
   depth >= 3 are never shaded), and the rays outside the image / at cell corners only (most
   pixels are interpolated, so a small textured object can be missed entirely). [I]

## 9. Complete order of camera rays [C]

```
off = (byte N[1] == 1) ? 0.0 : 0.5
for y0 in 0, size, 2*size, ... < H:                 # size = N[4] (4)
  for x0 in 0, size, ... < W:
     cell(x0, y0, size)
cell(x, y, s):
  for (px, py) in (x,y), (x+s,y), (x+s,y+s), (x,y+s):
     if px > W-1 or py > H-1 or alpha(px,py) == 0:  RAY (px+off, py+off)
     if s == 1: return                              # only the first point
  if test(TL, TR, BR, BL):
     cell(x, y, s/2)
     if x+s/2 <= W-1: cell(x+s/2, y, s/2)
     if x+s/2 <= W-1 and y+s/2 <= H-1: cell(x+s/2, y+s/2, s/2)
     if y+s/2 <= H-1: cell(x, y+s/2, s/2)
  else fill
then, if byte N[1] == 1: for y in 0..H-2: for x in 0..W-2: if alpha != 0xFF and test fires: 7 RAYS
     (x+.5,y) (x+.25,y+.25) (x+.75,y+.25) (x,y+.5) (x+.5,y+.5) (x+.25,y+.75) (x+.75,y+.75)
```

Typical interior cell, nothing split: first row 2 rays (TR, BR), later rows 1 ray (BR), first
column BR then BL, cell (0,0) 4 rays; edge cells retrace their outside corners. Same pattern as
adaptive-renderer.md section 7 (the model's self-test prints it).

## 10. Uncertainties

| id | unknown | probe |
|---|---|---|
| N1 | Who, if anyone, changes `byte N[1]`, `byte N[2]`, `N[4]`, `N[8]` after the constructor (0, 0, 4, 1). No writer was found in the nano view class (0x404000..0x40b000) or the second owner (0x4fe400..0x500400); a setter through another register / inlined elsewhere is not excluded. This decides off = 0.5 vs 0.0, the cell size, and whether the AA sweep runs | at 0x5ed110: `byte [ecx+1]`; at 0x5eba88: `[esi+4]`; at 0x5ec354: `byte [esi+1]` |
| N2 | Exact base point N[0xf8..] and origin N[0xe0..] from 0x5d8960, hence that (px+off, py+off) maps to the same ray as 0x5d8180 at X = (px+off)/W - 0.5, Y = -((py+off)/H - 0.5) | compare `dir` after 0x5ed699 with 0x5d8180's output for the same point; or decode 0x5d8960 / 0x6050b0 |
| N3 | `dims` given to 0x5eb830 (`[obj+0xac]`, `[obj+0xb4]`) equal the navigator's UnitsPerRow / TotalY | at 0x5eb85a: `[ecx]`, `[ecx+4]`; at 0x5ecdea: `[esp+0xf8]`, `[esp+0x104]` |
| N4 | Camera projection: 0x5ed110 ignores `cam[0x78] & 0x9c000`; whether the nano camera can have a non-planar projection (then recursive rays and AA-sweep rays would disagree) | `[cam+0x78]` at 0x5ed110 (`[[ecx+0xb8]+0xc]+0x78`) |
| N5 | `CImVector::Set(0, R, G, B)` byte layout (assumed 0x00RRGGBB) | dword at `[esp+0x2c]` after 0x5ed85f |
| N6 | `SetIVsA(0)` zeroes every alpha byte; initial N[0xc8] / N[0xcc] (resume position) are 0 on the first render (the constructor does not write them; 0x5eccea zeroes them at the end of each completed render) | `[esi+0xc8]`, `[esi+0xcc]` at 0x5eba6e; `al` at 0x5ed668 on the first call |
| N7 | Meaning of the flag bits kept from the document word, and which of them gate bump / texture evaluation; value of the word at render time | `[[esi+0x26c]]` at 0x408660 (after the three `and`s); `[[ctx+0x38]+4][0]` at 0x5e3fa9 |
| N8 | x87 precision for `trunc(f32(c) * 255.0)` (product not rounded to f32; only matters within rounding of an integer) | FPU control word at 0x5ed827 |
| N9 | 0x5eb4e0 (per-ray hook over the list at 0x637a18) and the vfunc `[[rc+0xb8]]+0x14` called at 0x5e3f93 were not decoded; identical call sequence to the main renderer, but their state depends on rc | outside this note |
| N10 | The second owner (0x4fe400, nano context at object+8, rc depth 6, driver call 0x500115) was not identified | caller chain of 0x500115 |
