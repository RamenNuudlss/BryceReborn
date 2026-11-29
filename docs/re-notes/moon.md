# The moon in the sky dome (0x5913c0)

Static analysis only: `workdata/disasm/bryce.dis` (Bryce 3D.exe, image base 0x400000), constants read with
`workdata/rdconst.py`, and `Axiom.dll` (image base 0x10000000) read as raw bytes and decoded by hand
(no disassembler for it on this machine). **[C]** = read from instructions / constants / file bytes.
**[I]** = inferred, not checked by running Bryce. Stack offsets `[esp+N]` are the routine's base frame
(no pushes pending).

## 0. Summary

* The moon is **not** the flag-0x8000 branch (0x8000 is the star field, see stars.md). The moon disc is an
  **unconditional** block of the dome, 0x592448..0x592baf, entered whenever `d·N >= cos(1.8 deg * size)`,
  N = sky+0x3b8 = minus the sun direction. Two flag bits of sky+0x160 (record 268) refine it:
  **0x20000 = moon image** (texture) and **0x40000 = moon phase**. Flag **0x100000** (horizon illusion)
  enlarges sun and moon near the horizon. Flag **0x10000** draws the 22 deg halo ring around the sun *and*
  around the moon; **0x2000000** adds the 46 deg ring (only tested inside the 0x10000 block).
* torusballet: flags 0x3c1312b9 = image on, phase off, 22 deg ring on, horizon illusion on, stars off;
  record 0x2c8 = 1 (size), 0x2d0 = 4 (horizon size), 0x2e8 = 1, 0x2f0 = 5, 0x2f8 = 2.5. The "faint halo
  ring" of the reference is the moon's 22 deg ring (section 3.2), not part of the disc code.
* The texture is a 256 x 256 Axiom image, resource type `kCImageResType`, id 0x44c ("moon image") or 0x44d
  ("moon image2"), in **`Data/moonimage.dat`** (string at 0x6306a8, loader 0x44bab0). It is sampled
  bilinearly (Axiom `CFrImNavigator::LinearH_`) and used as a per-channel **multiplier**
  `((byte - 28) * 0.55 + 148.3) / 255` (0.521 .. 1.071) on `sky + 0.30518 * tint`.
* Blend: `col = S + F * (M - S)`, S = sky colour behind, M = moon colour, F = phase factor (1 without 0x40000).
* Inside the disc the star visibility factor is set to 0 (0x5924b8); this is the "moon-disc cut-out", its
  radius is the disc radius `1.8 deg * size`.

## 1. Where, when, order

Entry gates of the whole dome (0x5913d0..0x591400) [C]: flags bit 0x1 set and bit 0x800 clear, else jump to
0x59402c. No other test guards the moon disc: 0x5923da falls straight into 0x592448 and the only test is the
cone test at 0x592490..0x592499. No test of `d.y` either.

Order of operations in 0x5913c0 [C]:

| step | addresses | what |
|---|---|---|
| 1 | 0x5915ad..0x591624 | base gradient: lerp(c324, c330, min(c4c0 * (1-abs(d.y))^2, 1)) |
| 2 | 0x59162e..0x5916fa | star factor `[esp+0x70]` haze fade (only with stars) |
| 3 | 0x591700..0x5917a4 | sun-side glow: lerp to B (+0x36c) by c380 * u^c378 |
| 4 | 0x5917b4..0x591c06 | sun rings (0x10000; 46 deg ring needs 0x2000000 too) |
| 5 | 0x591c0a..0x591dba | sun glow / sun disc (star factor = 0 at 0x591d2f) |
| 6 | 0x591dbe..0x591de9 | col *= 0.7 + 0.5u |
| 7 | 0x591ded..0x591ee4 | moon-side glow: v = (d·N + 1)/2, q = v^c3e8, col = lerp(col, C, q^2 * c3f0) |
| 8 | 0x591ee8..0x5923d6 | **moon rings** (0x10000, 0x2000000) |
| 9 | 0x5923da..0x592446 | near glow: col += (C + (0.0547, 0.0664, 0.1250)) * v^120 * c3f0 |
| 10 | 0x592448..0x592baf | **moon disc** (image 0x20000, phase 0x40000) |
| 11 | 0x592bb3..0x592c41 | star factor *= 1 - clamp(3.8 * max(col), 0, 1) |
| 12 | 0x592c43..0x593792 | cloud layers |
| 13 | 0x59379e..0x594024 | stars |
| 14 | 0x594046.. | final stage, haze call 0x5940ff |

Steps 1 to 7 and 9 are already in `ExactDome::color_full`; steps 8 and 10 are missing. Nothing after
0x592bb3 reads the moon direction, size or flags again (searched the range for +0x3b8/+0x3c0/+0x3c8,
+0x418/+0x420, 0x20000, 0x40000): clouds, stars and haze simply work on the colour that now contains the
moon [C]. So clouds cover the moon exactly as they cover the sky colour, and haze is applied on top.

## 2. Direction and size

### Direction (set-up routine 0x58ef90) [C]

* 0x58f0f7..0x58f13a: the sun direction (f64 x3) is copied from the sun light object +0xb80/+0xb88/+0xb90
  to `[esp+0x50..0x60]` (rotated by a frame at 0x58f18d..0x58f1da when flag 0x200 is set and the second
  argument is non-null).
* 0x58f6f6..0x58f714: **N = sky+0x3b8/+0x3c0/+0x3c8 = -sun direction** (`fchs` of each component). This runs
  on every path of the routine (all branches 0x58f2fc..0x58f6e6 join at 0x58f6ec).
* 0x58f6ec..0x58f734: C = sky+0x3dc = (-0.5 sun.y, -0.5 sun.y, -0.625 sun.y) (0x62a948, 0x62a970).
* 0x58f73a..0x58f78f: c3f0 = 2^(-14.42695 * max(c324.r, g, b)) = exp(-10 max) (0x62a978).
* 0x58f795..0x58f804: sky+0x3d0 = min(C.r, 0.374), min(C.g, 0.374), min(C.b, 0.438) (0x62a980, 0x62a988).
* 0x58f80a..0x58f864: **c3f8 = mem+0x260, c400 = mem+0x268, c408 = mem+0x270, c410 = mem+0x278** (plain copies).
* 0x58f86a..0x58f8ea, only with flag 0x40000: `x = c3f8; if x > 180: x = 360 - x;`
  `c3f0 = max(c3f0 * 2^(x/180 * -5.77078), c3f0 * c400)` i.e. the moon glow is scaled by
  max(exp(-4x/180), earthshine) (0x62a990, 0x62a998, 0x62a9a0, 0x62a9a8). This changes steps 7, 8 and 9.
* 0x58f8f0..0x58f99e: **c418 = mem+0x280, c420 = mem+0x288**, c428 = +0x290, c430 = +0x298, c438 = +0x2a0,
  c440 = +0x2a8, c448 = +0x2b0, c450 = +0x2b8.

### Record offsets

The loader was **not traced**. The port already reads c418/c420/c438/c440/c448 from record
0x2c8/0x2d0/0x2e8/0x2f0/0x2f8 (br3.rs, `sizes`), i.e. record = memory + 0x48 in this block. With the same
delta [I]:

| memory | derived | record | meaning | values seen in files (big-endian f64) |
|---|---|---|---|---|
| +0x260 | c3f8 | 0x2a8 (680) | phase angle, degrees | 216 torusballet, 349 thelight |
| +0x268 | c400 | 0x2b0 (688) | earthshine 0..1 | 0, 0.99 thelight |
| +0x270 | c408 | 0x2b8 (696) | phase tilt angle, degrees | -26, -71 thelight |
| +0x278 | c410 | 0x2c0 (704) | hardness (exponent) | 1 |
| +0x280 | c418 | 0x2c8 (712) | disc size (sun and moon) | 1 |
| +0x288 | c420 | 0x2d0 (720) | horizon disc size | 4, 10 thelight |
| +0x2a0 | c438 | 0x2e8 (744) | ring intensity | 1 |
| +0x2a8 | c440 | 0x2f0 (752) | 22 deg ring width, degrees | 5 |
| +0x2b0 | c448 | 0x2f8 (760) | 46 deg ring width, degrees | 2.5 |

The order matches the track names Sky_eMoonPhAng, Sky_eMoonPhES, Sky_eMoonPhTA, Sky_eMoonPhHard [I].
Sky&Fog dialog OK handler [C]: byte 0x635200 -> flag 0x10000 (0x44a1a0), byte 0x6351f8 -> 0x100000
(0x44a1af), byte 0x63520c -> 0x20000 (0x44a1be), byte 0x63520d -> 0x40000 (0x44a1cd), byte 0x635201 ->
0x2000000 (0x44a222).

### Size in the dome [C]

```
size_sun = size_moon = c418                                   # 0x591406..0x59143a ([esp+0xe8], [esp+0x78])
if flags & 0x100000:                                          # 0x5914e5..0x5915a5
    size_sun  = c418 + (c420 - c418) * ((1 - abs(sun.y))^2)^1.5     # sun.y = +0x350
    size_moon = c418 + (c420 - c418) * ((1 - abs(N.y))^2)^1.5       # N.y = +0x3c0 (same value, abs(N.y) = abs(sun.y))
a    = size_moon * 1.8 * 0.01745329251994                     # 0x592448..0x592452 (0x62aaf0, 0x62a888)
cosM = cos(a)   -> [esp+0x78]                                 # 0x59245a
tanM = tan(a)   -> [esp+0xb0]                                 # 0x592460 fptan
```

Moon radius = 1.8 deg * size (the sun uses 1.22 deg * size, 0x591c1c..0x591c31). torusballet: up to
7.2 deg at the horizon.

## 3. Per-ray computation

d = ray direction (ctx+0x18, ebx). `col` = working colour. Vector helpers: 0x597800 out = a - b,
0x597860 out = a * s, 0x597510 out = a + b, 0x5686f0 set3 (all f32 x3) [C]. 0x61fc00 = MSVCRT `_CIpow`
(st1 ^ st0), [0x63c0a8] = Axiom `CMath::exp2_`, [0x63c7e4] = `log2_`, [0x63c5d8] = `sqrt_`,
[0x63c4bc] = `sqrtinv_` [C, import table].

### 3.1 Glow (already ported, for reference)

```
v = (d·N + 1) * 0.5              -> [esp+0x90], [esp+0xb0]     # 0x591ded..0x591e2c
q = v^c3e8;  col = lerp(col, C, q*q*c3f0)                      # 0x591e33..0x591ecb
```

### 3.2 Moon rings (flag 0x10000; second ring also needs 0x2000000) [C]

```
if flags & 0x10000:                                            # 0x591edb..0x591ef8 (else -> 0x5923da)
    s = d·N                                                    # 0x591efe..0x591f1c
    for (R, W, k, test) in [(22, c440, 0.9, always), (46, c448, 0.06, flags & 0x2000000)]:
        cIn  = cos((R - 0.2*W) deg)      # 0x591f20..0x591f3a   | 0x59218b..0x5921a5  (0x62aa70 / 0x62aa88, 0x62a8c0)
        cMid = cos(R deg)                # 0x591f41 (0x62aa78 = 0.38397 rad) | 0x5921ac (0x62aa90 = 0.80285 rad)
        cOut = cos((0.8*W + R) deg)      # 0x591f4d..0x591f67   | 0x5921b8..0x5921d2  (0x62a868, 0x62aa80 / 0x62aa98)
        if s < cIn and s > cOut:         # 0x591f6b..0x591f8d   | 0x5921d6..0x5921f9
            hc = HLS(h = (s - cOut)/(cIn - cOut), 0.5, 0.5)    # 0x5cbd60, 0x591f93..0x591fba | 0x5921ff..0x592226
            hcol = hc + 0.95 * (C - hc)                        # f32 0x62aac8; 0x591fbf..0x592016 | 0x59222b..0x592282
            if s < cMid: fr = 1 - (cMid - s)/(cMid - cOut)     # 0x592045.. | 0x5922b1..
            else:        fr = 1 - (s - cMid)/(cIn - cMid)      # 0x5920cd.. | 0x592338..
            w = fr * c438 * k * c3f0                           # 0x59206f..0x59207b (0x62a870) | 0x5922db..0x5922e7 (0x62aaa0)
            col = col + w * (hcol - col)                       # 0x592085..0x59216b | 0x5922f1..0x5923d6
```

Identical to the sun rings (0x5917b4..0x591c06) with N for the sun direction, C (+0x3dc) for B (+0x36c) and
c3f0 for c380. Note for the existing sun-ring port: Bryce tests 0x2000000 only inside the 0x10000 block
(0x5917ae jumps over both, 0x591ef8 likewise).

### 3.3 Near glow (already ported) [C]

```
g = v^120 * c3f0                                               # 0x5923da..0x5923ec (0x62aad0)
R = (C.r + 0.05468833447776) * g + col.r   -> [esp+0x48] f64   # 0x5923f2..0x592416
G = (C.g + 0.06640726329442) * g + col.g   -> [esp+0x30] f64   # 0x59241a..0x59242c
B = (C.b + 0.12500190737777) * g + col.b   -> [esp+0x18] f64   # 0x592430..0x592442
F = 1.0                                    -> [esp+0xe8] f64   # 0x5923f4, 0x592405
```

### 3.4 Disc [C]

```
ca = d·N  -> [esp+0x90]                                        # 0x59246b..0x592489
if ca < cosM: goto 0x592bb3 (no moon)                          # 0x592490..0x592499
starFactor [esp+0x70] = 0.0                                    # 0x5924b8, 0x5924c0  (unconditional inside the disc)

if flags & (0x20000 | 0x40000):                                # 0x59249f..0x5924d7
    # gnomonic projection on the plane tangent at N
    P = d / ca                                                 # 0x592512..0x59257b  ([esp+0x11c], +0x124, +0x12c)
    h = sqrt(N.y^2 + N.z^2)                                    # 0x59257d..0x59259e
    if h > 1e-7:                                               # 0x5925a4..0x5925b2 (0x62a898)
        a = N.z / h;  b = N.y / h                              # 0x5925b4..0x5925ca
        w  = b*P.y + a*P.z                                     # 0x5925d1..0x5925e3
        Vy = a*P.y - b*P.z                                     # 0x5925e5..0x592600
    else:
        w = P.z;  Vy = P.y                                     # 0x592609
    U = (h*P.x - N.x*w) / tanM       -> [esp+0x11c]            # 0x592610..0x592645
    V = Vy / tanM                    -> [esp+0x124]            # 0x59264c..0x59265a
```

Equivalent basis: e_u = (h, -N.x N.y/h, -N.x N.z/h) (the unit vector toward +x, perpendicular to N),
e_v = (0, N.z, -N.y)/h = (N cross x)/h; U = P·e_u / tanM, V = P·e_v / tanM. U^2 + V^2 = 1 on the rim.
The sign of e_v's y component is the sign of N.z, so the image is upside down for moons on the -z side [C
from the arithmetic; visual consequence I].

Phase (flag 0x40000, 0x592661..0x5927d3) [C]:

```
rho = sqrt(U*U + V*V)                                          # 0x592667..0x59269e
z   = -cos(rho * 1.570796326795)                               # 0x5926a4..0x5926b4 (0x62aaf8)
k   = sqrtinv(z*z + V*V + U*U);  n = (U*k, V*k, z*k)           # 0x5926bb..0x5926fc
al = c3f8 * 0.01745329251994;  be = c408 * 0.01745329251994    # 0x592703, 0x59271c
L  = (-cos(be)*sin(al), -sin(be)*sin(al), -cos(al))            # 0x59270f..0x59275c
lum = max(n·L, 0)                                              # 0x59275e..0x5927a1
F  = c400 + (1 - c400) * lum^c410          -> [esp+0xe8]       # 0x5927a9..0x5927cc
```

n is not a sphere normal: z = -cos(rho pi/2) (0 on the rim, -1 at the centre), then normalised. Full moon
at phase angle 0 (L = (0,0,-1)), new moon at 180; c408 rotates the terminator in the U,V plane; c410 is
the hardness exponent; c400 (earthshine) is the floor of F.

Colour (0x5927d5..0x592baf) [C]:

```
S = (f32)(R, G, B)   -> [esp+0xa0..0xa8]      # sky behind the moon
M = S                -> [esp+0x24..0x2c]
K = 0.3051804379339                           # 0x62aac0 holds -K; code subtracts it

if not (flags & 0x20000):                     # 0x5927e6..0x592827 -> 0x592829
    if ca >= cosM + 8.66138315e-05: M.r += K  # 0x592833..0x592855 (0x62ab08)
    if ca >= cosM + 4.1909048e-05:  M.g += K  # 0x592829, 0x592859..0x592875 (0x62ab00)
    M.b += K                                  # 0x592879..0x592883
else:                                         # 0x59288c
    (exp2(c238 * 0.2 * -40.39546) computed and discarded, 0x59288c..0x5928aa: dead code)
    f    = ((1 - abs(d.y))^2)^1.5             # [esp+0x58] from 0x5914c3..0x5914fa; pow 0x592909..0x592913
    tint = (1,1,1) + (c330 - (1,1,1)) * f     # c330 = f32 x3 at +0x330; 0x5928af..0x592942
    M   += K * tint                           # 0x592947..0x5929b4
    Ut = U * 0.49 + 0.5;  Vt = V * 0.49 + 0.5 # 0x5929b8..0x5929e5 (0x62ab18, 0x62a9d8)
    img = *(*(0x635338) + 0x19d4)             # 0x592975..0x59297d
    if img->Hold() == 1:                      # CSpoolMem::Hold [0x63c45c], 0x5929ec..0x5929f6
        nav = CFrImNavigator(img, NULL, 0, 0, NULL)                 # [0x63c088], object at [esp+0x188]
        px  = 0 (u32 at [esp+0x18])
        nav.LinearH_(&px, x = Ut, y = 1 - Vt, nav[+8], nav[+0x14], 1.0f)   # [0x63c08c], 0x592a12..0x592a57
        M.r *= ((px.byte2 - 28) * 0.55 + 148.3) / 255               # 0x592a5d..0x592aa6
        M.g *= ((px.byte1 - 28) * 0.55 + 148.3) / 255               # 0x592a61, 0x592aaa..0x592ad0
        M.b *= ((px.byte0 - 28) * 0.55 + 148.3) / 255               # 0x592a73, 0x592ad4..0x592af4
        img->Release(0, 0); ~CHolder; ~CNavigator                   # 0x592af8..0x592b12

col = S + (f32)F * (M - S)                    # 0x592b18..0x592baf, written back to R, G, B (f64) and then
                                              # to the f32 working colour [esp+0xc..0x14] at 0x592bb3..0x592bcd
```

So the blend is a lerp from the sky colour to the moon colour by the phase factor; without the phase flag
the moon colour replaces the sky. The moon itself is "sky + 0.305 (tinted toward c330 near the horizon)",
multiplied by the texture. The untextured disc gets a 2-step coloured rim (blue, then cyan, then white).
Nothing else scales the brightness (c3f0 does not enter the disc, only the glow and rings).

### 3.5 The image

Loading (0x44bab0, called from the application start-up at 0x438bb1 with the Data folder path) [C]:

* 0x44bb00: appends the string at [0x6224a8] -> 0x6306a8 = **"moonimage.dat"** to the path, opens it as a
  `CResourceEnv` (0x44bb8f, [0x63c548]).
* 0x44bc08..0x44bc2d: resource id = 0x44c, or 0x44d when `CAppl::Appl()->vt[0xe8]()` and `->vt[0xf8]()`
  both return true. 0x44bc32..0x44bc41: `CResRef(kCImageResType, id, 1)`.
* 0x44bc47..0x44bca8: `CSuParms(1, resref, ..., CImage::StorageP, CSpoolSys::SSCFProc, 0x3fffffff)`,
  `CImCreation(...)`, then 0x44bd50 builds a `CImage` (0xd0 bytes, 0x44be08..0x44be2c) and stores it in
  `app+0x19d4` (app = [0x635338]; freed at 0x4440eb).
* File `workdata/Bryce3D/Data/moonimage.dat` (CCmF composite, 222360 bytes) holds two `ImageIV32ARGB`
  records, both with header `imge iv32`: 4 channels, **256 x 256**, row bytes 1024. "moon image" (id 0x44c):
  rle2 stream at file offset 0x900, 0x264a1 bytes. "moon image2" (id 0x44d): rle2 stream at 0x26dfd, 0xecb3
  bytes. `crate::picture::decode_rle2` decodes this format (`reborn-ui-dump` reports "2 images").
  With the rle2 layout documented in tools/re/rle2.py (plane k fills byte 3-k of each little-endian
  dword), byte2 = R, byte1 = G, byte0 = B, which is how the dome uses them.

Sampling, Axiom.dll decoded from bytes [C]:

* `CFrImNavigator` ctor 0x10073740: calls the `CImNavigator` ctor 0x100725d0, then
  nav+0x4c = (float)W, +0x50 = (float)H, **+0x5c = (float)(W-1), +0x60 = (float)(H-1)** (W, H = nav+0x18,
  +0x1c; W-1, H-1 = nav+0x20, +0x24). nav+8 = pixel pointer, nav+0x14 = row stride (`CNavigator::Construct_`
  0x10020f70).
* `LinearH_(out, x, y, ptr, stride, period)` 0x10073900 (`_ftol` = thunk 0x10098614 -> MSVCRT, truncates):

```
u = x - trunc(x) + period;  if u >= period: u -= period      # 0x10073901..0x1007392e   (period = 1.0)
v = y - trunc(y) + period;  if v >= period: v -= period      # 0x10073931..0x10073959
px = u * (W-1);  py = v * (H-1)                              # nav+0x5c, nav+0x60
ix = trunc(px);  iy = trunc(py)                              # 0x1007395e..0x1007396f
wx = trunc((px - ix) * 256);  wy = trunc((py - iy) * 256)    # 0x1009cdfc = 256.0f
Bilinear(out, ix, iy, wx, wy, ptr, stride)                   # 0x10072b20
```

* Bilinear 0x10072b20: p00 = u32 at ptr + iy*stride + ix*4, p10 = next pixel, p01/p11 = same on row iy+1
  (0x10072b5c, 0x10072b7a, 0x10072bd6..0x10072c00). Per byte 0, 1, 2:
  `a = p00 + (((p10 - p00) * wx) >> 8)`, `b = p01 + (((p11 - p01) * wx) >> 8)`,
  `out = a + (((b - a) * wy) >> 8)` (8-bit arithmetic, low byte of each result). Byte 3 is not produced.
  No clamping of ix+1 / iy+1: with Ut, Vt in 0.01..0.99, px and py stay in 2.55..252.45.

With W = H = 256: `px = frac(0.49 U + 0.5) * 255`, `py = frac(0.5 - 0.49 V) * 255`.

## 4. Interactions

* **Stars**: `[esp+0x70] = 0` at 0x5924b8/0x5924c0 for every ray inside the disc (`d·N >= cos(1.8 deg *
  size_moon)`), independent of the image/phase flags and of the phase factor: stars never show through the
  dark part of a crescent. Outside the disc the usual `1 - clamp(3.8 max(col))` (0x592bd3..0x592c3d) also
  dims stars in the moon glow and rings.
* **Clouds / haze**: applied afterwards to the working colour (steps 12 and 14), no moon-specific code.
* **Night light** (set-up, 0x58fd4f..0x58fdfd, 0x5901d0..0x59023e) [C]: when sun.y < 0 (`[esp+0x70]`,
  only ever read after 0x58f2e9) the selected light direction sky+0x490 = N and the selected colours are
  sky+0x4a8 = **+0x3d0 = min(C, (0.374, 0.374, 0.438))** and sky+0x4b4 = C (+0x3dc). 0x590222 copies
  `[ebp]` with ebp = sky+0x4a8 (set at 0x58fdc1 / 0x58fe50, no register write to ebp in between) into the
  sun object +0xbb0, intensity sun+0xbc0 = sun[+0xb40] * 1.1255 (0x62a9f0). So the night light colour is
  the *clamped* +0x3d0, not +0x3dc; the two are equal while -sun.y <= 0.748 (wetdune2's gdb values cannot
  tell them apart). Phase and earthshine do not enter the light colour: c3f0 is not referenced in
  0x58f9a0..0x590660, and c3f8/c400 are only used at 0x58f883..0x58f8ea (glow scaling) [C for that range].
* **Reflection in the ground**: no separate code found; a reflected ray that reaches the sky runs the same
  routine [I].
* Side finding on the sun disc, same pattern as the moon's K: at 0x591cd9..0x591d2b, when
  `d·sun >= cos(1.22 deg * size_sun)` (the unclamped value at `[esp+0xe8]`), 0.30518 is added to all three
  channels after `col = lerp(col, A, c380)`. `color_full` has the lerp but no `+ 0.30518`; worth checking.

## 5. Tables

### Constants [C]

| address | value | use |
|---|---|---|
| 0x62aaf0 | 1.8 | moon radius in degrees per unit size |
| 0x62a888 | 0.01745329251994 | degrees to radians |
| 0x62aa48 | 1.5 | exponent on (1-abs(y))^2 (horizon size, horizon tint) |
| 0x62a830 | 1.0 | |
| 0x62a890 | 0.0 | |
| 0x62a898 | 1e-07 | degenerate-basis test on h |
| 0x62aaf8 | 1.570796326795 | pi/2 in the phase pseudo-normal |
| 0x62aac0 | -0.3051804379339 | -K, moon (and sun) disc brightness |
| 0x62ab00 | -4.1909048e-05 | rim threshold, green |
| 0x62ab08 | -8.66138315e-05 | rim threshold, red |
| 0x62a8b4 (f32) | 1.0 | tint base |
| 0x62ab18 | 0.49 | U, V to texture scale |
| 0x62a9d8 | -0.5 | texture offset (subtracted) |
| 0x62ab20 | 28.0 | texel offset |
| 0x62ab28 | 0.55 | texel gain |
| 0x62ab30 | -148.3 | texel bias (subtracted) |
| 0x62a8d0 | 1/255 | |
| 0x62ab10, 0x62a8c0 | -40.39546114489097, 0.2 | dead exp2 at 0x59288c |
| 0x62aad0 | 120.0 | near-glow exponent |
| 0x62aad8 / 0x62aae0 / 0x62aae8 | -0.05468833447776 / -0.06640726329442 / -0.12500190737777 | near-glow colour offsets |
| 0x62aa70, 0x62aa80 | 22.0, -22.0 | ring 1 radius |
| 0x62aa78 | 0.38397243543868 | 22 deg in radians |
| 0x62aa88, 0x62aa98 | 46.0, -46.0 | ring 2 radius |
| 0x62aa90 | 0.8028514559172399 | 46 deg in radians |
| 0x62a8c0, 0x62a868 | 0.2, 0.8 | inner / outer share of the ring width |
| 0x62aac8 (f32) | 0.95 | ring colour: 95% C, 5% rainbow |
| 0x62a870 | 0.9 | 22 deg moon ring strength |
| 0x62aaa0 | 0.06 | 46 deg ring strength |
| 0x62c600, 0x62c628, 0x62c608 | 0.5, -1.0, 0.0 | HLS helper 0x5cbd60 |
| 0x62ab38 | 3.8 | star dimming by brightness |
| 0x62a990, 0x62a998 | 180.0, 360.0 | phase fold (set-up) |
| 0x62a9a0, 0x62a9a8 | 1/180, -5.7707801635558535 | glow phase falloff 2^(-5.77 x/180) |
| 0x62a980, 0x62a988 | 0.374, 0.438 | clamp of the moon light colour +0x3d0 |
| 0x62a948, 0x62a970 | 0.5, 0.625 | C from -sun.y |
| 0x62a978 | -14.426950408889635 | c3f0 = 2^(k max(c324)) |
| 0x62a9f0 | 1.1255 | light intensity factor |
| Axiom 0x1009cdfc (f32) | 256.0 | bilinear weight scale |

### Sky fields

| memory | type | meaning | status |
|---|---|---|---|
| +0x160 | u32 | flags: 0x1, 0x800 gates; 0x10000 rings; 0x20000 moon image; 0x40000 moon phase; 0x100000 horizon size; 0x2000000 46 deg ring | [C] |
| +0x260 / +0x268 / +0x270 / +0x278 | f64 | record copies of phase angle / earthshine / tilt / hardness | [C] copies, record offsets [I] |
| +0x280 / +0x288 | f64 | record copies of size / horizon size | [C], record 0x2c8/0x2d0 as ported |
| +0x330 | f32 x3 | horizon colour c330, moon tint target | [C] |
| +0x3b8 / +0x3c0 / +0x3c8 | f64 x3 | N = -sun direction = moon direction | [C] |
| +0x3d0 | f32 x3 | min(C, (0.374, 0.374, 0.438)): night light colour | [C] |
| +0x3dc | f32 x3 | C, moon glow colour | [C] |
| +0x3e8 | f64 | glow exponent | [C] |
| +0x3f0 | f64 | glow amount (scaled by phase with 0x40000) | [C] |
| +0x3f8 | f64 | phase angle, degrees | [C] |
| +0x400 | f64 | earthshine | [C] use, name [I] |
| +0x408 | f64 | terminator tilt, degrees | [C] use, name [I] |
| +0x410 | f64 | phase hardness exponent | [C] use, name [I] |
| +0x418 / +0x420 | f64 | disc size / size at the horizon | [C] |
| +0x438 | f64 | ring intensity | [C] |
| +0x440 / +0x448 | f64 | ring widths (22 / 46 deg), degrees | [C] |
| +0x490, +0x4a8, +0x4b4 | f64 x3, f32 x3, f32 x3 | selected light direction and colours | [C] |
| app [0x635338] +0x19d4 | CImage* | moon image | [C] |

## 6. Implementable pseudo-code

```
# set-up (once)
N = -sun                                  # true sun direction, before any night flip
if flags & 0x40000:
    x = phase_deg if phase_deg <= 180 else 360 - phase_deg
    c3f0 = max(c3f0 * exp(-4 * x / 180), c3f0 * earthshine)       # affects glow and rings
size_m = c418
if flags & 0x100000: size_m = c418 + (c420 - c418) * (1 - abs(N.y))^3
cosM = cos(radians(1.8 * size_m));  tanM = tan(radians(1.8 * size_m))
moon = decode_rle2(Data/moonimage.dat, "moon image" 256x256)      # bytes r, g, b per pixel

# per ray, after  col = lerp(col, C, q*q*c3f0)  and before  col += (C + off) * v^120 * c3f0 :
moon_rings(col)                                                   # section 3.2
# ... near glow add ...
ca = dot(d, N)
if ca >= cosM:
    star_f = 0
    F = 1
    if flags & 0x60000:
        P = d / ca;  h = hypot(N.y, N.z)
        if h > 1e-7: a = N.z/h; b = N.y/h; w = b*P.y + a*P.z; vy = a*P.y - b*P.z
        else:        w = P.z; vy = P.y
        U = (h*P.x - N.x*w) / tanM;  V = vy / tanM
        if flags & 0x40000:
            z = -cos(hypot(U, V) * pi/2);  n = normalize(U, V, z)
            al = radians(phase_deg); be = radians(tilt_deg)
            L = (-cos(be)*sin(al), -sin(be)*sin(al), -cos(al))
            F = earthshine + (1 - earthshine) * max(dot(n, L), 0) ^ hardness
    S = col;  M = col;  K = 0.3051804379339
    if flags & 0x20000:
        M += K * (1 + (c330 - 1) * (1 - abs(d.y))^3)
        t = bilinear_8bit(moon, frac(0.49*U + 0.5) * 255, frac(0.5 - 0.49*V) * 255)   # 0..255 per channel
        M *= ((t - 28) * 0.55 + 148.3) / 255
    else:
        if ca >= cosM + 8.66138315e-05: M.r += K
        if ca >= cosM + 4.1909048e-05:  M.g += K
        M.b += K
    col = S + F * (M - S)
# then star_f *= 1 - clamp(3.8 * max(col), 0, 1), clouds, stars, haze as now
```

`frac` is `x - trunc(x) + 1`, minus 1 when >= 1. bilinear_8bit uses integer weights
`trunc(frac * 256)` and `a + (((b - a) * w) >> 8)` per channel, horizontal first.

## 7. Not determined statically

| # | open point | debugger read |
|---|---|---|
| 1 | Which image id is loaded (0x44c or 0x44d): depends on two `CAppl` virtuals (vt+0xe8, vt+0xf8) not decoded. | break 0x44bc32, print `$esi` (0x44c or 0x44d). |
| 2 | In-memory layout of the CImage (row 0 = top or bottom, byte order, any depth conversion by `CImCreation`). Byte order is [I] from tools/re/rle2.py, row order unknown. | break 0x592a57 (the LinearH_ call): `x/6wx $esp` gives the pushed args (out, x, y, ptr, stride, 1.0f); then `x/16bx ptr` and `x/16bx ptr+255*stride`, compare with the decoded file rows. Also `x/2f $ecx+0x5c` (expect 255, 255). |
| 3 | Vertical orientation of the texture on screen (sign of e_v, section 3.4) and the U direction. | break 0x5929ec for a ray just above the moon centre: `p *(double*)($esp+0x11c)`, `p *(double*)($esp+0x124)` (Ut, Vt), with `x/3gf $ebx` (d) and `x/3gf $esi+0x3b8` (N). |
| 4 | Record offsets of +0x260..+0x278 (loader not traced; delta 0x48 assumed from the c418 port) and the track-name mapping. | break 0x58f80a: `x/4gf $esi+0x260`, compare with record 0x2a8..0x2c0 of the scene (thelight: 349, 0.99, -71, 1). |
| 5 | The second argument / frame used at 0x58f18d (flag 0x200) that can rotate the sun direction before N is derived. | break 0x58f6ec: `x/3gf $esp+0x50`. |
| 6 | Whether callers invoke the dome for rays with d.y < 0 (moon below the horizon, mirror image in the ground plane). The routine itself has no such test in the moon section. | break 0x592499 with condition `*(double*)($ebx+8) < 0`. |
| 7 | The vertical pass of Bilinear 0x10072b20 (0x10072c57..0x10072cd6) was read as bytes and only spot-decoded (row-1 pixel loads at 0x10072bd6..0x10072c00, wy loaded into esi at 0x10072c5b); the rounding form is assumed equal to the horizontal pass. | break 0x592a5d: `x/4bx $esp+0x18` against a hand computation from the four texels. |
| 8 | Exact f32/f64 rounding of S, M, F (S and M are f32, F is rounded to f32 at 0x592b4e..0x592b5a). | none needed; break 0x592bb3 and `x/3gf` at `$esp+0x48`, `$esp+0x30`, `$esp+0x18` (R, G, B) to compare a pixel. |
