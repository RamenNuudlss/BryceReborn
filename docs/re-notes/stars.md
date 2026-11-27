# Stars and comets (sky flag 0x8000)

Static analysis of bryce.dis only. "Confirmed" means read from code. "Inferred" means a conclusion from
code plus data, not checked by running Bryce. All addresses are in Bryce 3D.exe (ImageBase 0x400000).

## 0. Summary

* The star field is a separate object (vtable 0x62abc8, 0x70 bytes) hung on the sky object at **sky+0x5b0**.
  It is built once, lazily, by the sky set-up routine (call at 0x5905b3) and freed when the Sky&Fog
  dialog changes the star settings (0x44a24e..0x44a295) or the sky is destroyed (0x58eef5).
* Inputs (sky record, confirmed against scene files): **record 0x360 (864) u32 seed**, **0x364 (868) u32
  star count** (2000 or 0), **0x368 (872) u32 comet count** (5 or 0). Memory +0x318 / +0x31c / +0x320
  (record = memory + 0x48 in this region).
* Gate: sky flags (+0x160 = record 268) bit **0x8000**, bit 0x1 set, bit 0x800 clear, and
  star count or comet count non-zero.
* Generator 0x58e250: srand(seed), 8 rand() calls per star; type 4 = star, type 2 = comet (the first
  `comets` generated). Bins every star into a 90 x 45 longitude/latitude grid (0x58e510, 4-degree cells).
* Renderer: inside the sky dome 0x5913c0 (0x59379e..0x59402a), after sun, moon and clouds, using the
  dome's working colour `col`. The star tests the ray direction's single grid cell, then lerps `col`
  toward the star colour. A visibility factor `f` (sun glare, haze near the horizon, sun and moon discs,
  sky brightness, cloud cover) scales everything.

## 1. Where the parameters come from

### Sky object fields (memory)

| memory | record | meaning | evidence |
|---|---|---|---|
| +0x160 | 268 (0x10c) | flags; 0x8000 = stars/comets on | 0x591429, 0x590420..0x59046b, 0x44a16d |
| +0x318 | 0x360 (864) | seed (u32, a `time()` value) | 0x5905a4 -> push as arg1; set by `time(0)` at 0x58ee9b (constructor) and 0x597890 |
| +0x31c | 0x364 (868) | star count (dialog writes 0 or 2000) | 0x44a2c9..0x44a2d3 (`and edx,0x7d0`) |
| +0x320 | 0x368 (872) | comet count (dialog writes 0 or 5) | 0x44a2d9..0x44a2e6 (`and ecx,5`) |
| +0x5b0 | - | pointer to the star field object (runtime only) | 0x590514, 0x59379e |

File check (record read with the record's endianness, offsets 0x360/0x364/0x368):
lunarspacetracking (flags 0x3e018009) = (3089306000, 2000, 0); beautdesert2 (0x3621b1f9) = (3088491328, 2000, 0);
calib1..14 and earth (0x3c028009) = (880356873, 2000, 5); asteroidcloud (0x3c008209) = (0, 0, 0), so no stars
even though 0x8000 is set. Scenes without 0x8000 have counts 0. The values near 3.09e9 are Mac `time()`
(seconds since 1904, = 1997); 880356873 is a PC `time()` (1997). The PC build passes the stored value to
MSVCRT `srand` unchanged.

### Dialog (Sky&Fog, confirmed)

* Control 'star' (0x73746172) toggles dialog byte 0x635222 (0x445a0b..0x445a17).
* Dialog byte 0x635223 (comets) is loaded from +0x320 != 0 (0x449619..0x449627) and from presets
  (0x447451, 0x49f5be). I found no control that toggles it (no other writer). Inferred: comets only
  come from presets/scene files.
* On OK (0x44a15a..0x44a16d): flags |= 0x8000 if either byte is set. Then, if the new flags have 0x8000
  (0x44a231): free sky+0x5b0 when the on/off state of the star count or comet count changed; if the
  old flags lacked 0x8000, re-seed with `time(0)` (0x44a2a5..0x44a2be -> 0x597890); then
  +0x31c = byte635222 ? 2000 : 0, +0x320 = byte635223 ? 5 : 0.

### Build trigger (in the sky set-up routine; 0x59041a..0x5905ce)

```
if (sky.flags & 0x8000) && sky[0x5b0] == NULL && (sky[0x31c] != 0 || sky[0x320] != 0):
    sf = new StarField (0x70 bytes, 0x59049d..0x590508; two CMemBlocks: +0x00 star records, +0x38 cell pointers)
    sky[0x5b0] = sf
    if allocation checks fail: delete, sky[0x5b0] = NULL           (0x590526..0x590591)
    err = sf->Generate(seed=sky[0x318], count=sky[0x31c], comets=sky[0x320])   (0x590598..0x5905b3)
    if err: delete sf, sky[0x5b0] = NULL                            (0x5905b8..0x5905ce)
```

## 2. Generator 0x58e250 (thiscall, ret 0xc: seed, count, comets)

Imports: rand = [0x63cba4], srand = [0x63cbf4], `CMath::sqrtinv_` (1/sqrt, cdecl double) = [0x63c4bc]
(Axiom.dll), `CMemBlock::Resize` = [0x63c4dc], 0x61fc58 = `jmp [0x63cbd4]` = MSVCRT **_CIacos** (st0 in,
st0 out).

Constants (doubles): 0x62a820 = 3.051850947599719e-05 (1/32767), 0x62a830 = 1.0, 0x62a838 = 0.1,
0x62a840 = 0.7, 0x62a848 = 1.2, 0x62a850 = 1e-06, 0x62a858 = 0.9999995, 0x62a860 = -0.02617993877991
(-1.5 deg), 0x62a868 = 0.8, 0x62a870 = 0.9, 0x62a878 = 0.32, 0x62a880 = 0.12217304763958 (7 deg),
0x62a888 = 0.01745329251994 (1 deg), 0x62a890 = 0.0, 0x62a898 = 1e-07, 0x62a8a0 = 0.25, 0x62a8a8 = -1.0.

Star record, 0x48 bytes, array at sf+0x10 (count at sf+0x28):

| off | type | meaning |
|---|---|---|
| +0x00 | u32 | type: 4 = star, 2 = comet |
| +0x08/+0x10/+0x18 | f64 x3 | unit direction D |
| +0x20/+0x24/+0x28 | f32 x3 | colour (r, g, b) |
| +0x30 | f64 | intensity I |
| +0x38 | f64 | cosOuter (bounding / halo / tail cone) |
| +0x40 | f64 | cosInner (core disc) |

```
u() = rand() / 32767.0                      # rand() in 0..32767 (fild, fmul 1/32767)
count = max(count, comets)                  # 0x58e262..0x58e26f
sf.count = count; grow array               # 0x58e273..0x58e2c1 (returns 9 on allocation failure)
srand(seed)                                 # 0x58e2c8
comets_left = comets
i = 0
while i < count:                            # loop 0x58e2e9..0x58e4d4
    s = &stars[i]
    s.type = 4                                              # 0x58e2f4
    s.D.x = 1 - 2u(); s.D.y = 1 - 2u(); s.D.z = 1 - 2u()    # 0x58e2fa..0x58e34b (computed as 1 - (u+u))
    k = sqrtinv(x*x + y*y + z*z); s.D *= k                  # 0x58e34e..0x58e38c
    s.r = (f32)(1 - 0.1u()); s.g = (f32)(1 - 0.1u()); s.b = (f32)(1 - 0.1u())   # 0x58e38f..0x58e3e9
    s.I = 1.2 - 0.7u()                                      # 0x58e3ec..0x58e408
    v = 0.9999995 - 1e-6*u()                                # 0x58e40b..0x58e427
    s.cosInner = v                                          # 0x58e43e/0x58e449
    s.cosOuter = cos(acos(v) - 0.02617993877991)            # 0x58e42b..0x58e44c
    if comets_left != 0:                                    # 0x58e443..0x58e44f
        comets_left -= 1
        s.type = 2
        s.r = (f32)(s.r * 0.8); s.g = (f32)(s.g * 0.9)      # b unchanged
        s.I = s.I * 0.32
        s.cosOuter = cos(7 deg) = cos(0.12217304763958)
        s.cosInner = cos(1 deg) = cos(0.01745329251994)
    if |s.D.y| >= s.cosOuter:  continue WITHOUT i += 1      # 0x58e496..0x58e4c0: reject, regenerate slot i
    i += 1
sf[+0x68] = 1.0 (f64)                                       # 0x58e4e0/0x58e4eb
BuildGrid(4, 4)                                             # 0x58e4f2 -> 0x58e510
```

Notes (confirmed):
* Every attempt uses exactly 8 rand() calls, rejected ones too.
* A rejected comet still decremented `comets_left` (the decrement is before the test), so a rejected comet
  slot is regenerated as an ordinary star.
* Star core radius acos(v) is 0.001 .. 0.001732 rad (0.057 .. 0.099 deg); cosOuter = cos(1.5 deg - acos v),
  0.999683 .. 0.999701 (outer radius about 1.40 .. 1.44 deg). Stars within that angle of the poles
  (|D.y| >= cosOuter) and comets within 7 deg of the poles are rejected.
* MSVCRT rand (not from the listing, standard CRT): state = state*214013 + 2531011; rand = (state >> 16) & 0x7fff;
  srand sets state = seed. Reproducing Bryce's exact field requires this generator.

## 3. Grid 0x58e510(lonStep = 4, latStep = 4), thiscall, ret 8

```
cols = 360 / lonStep = 90  -> sf+0x30          # 0x58e515..0x58e544 (unsigned div)
rows = 180 / latStep = 45  -> sf+0x34          # 0x58e53b..0x58e547
sf.cells (CMemBlock at sf+0x38, data sf+0x48, count sf+0x60) = cols*rows pointers, each a new
    u32 list (0x30-byte CMemBlock, vtable 0x62abd4, grow-by 4)                  # 0x58e54a..0x58e628
for i in 0 .. sf.count-1:                                                       # 0x58e643..0x58e759
    rect = CellRect(stars[i].D, stars[i].cosOuter)                              # 0x58e7c0
    for col in rect.col0 .. rect.col1:            (inclusive, signed)
        for row in rect.row0 .. rect.row1:        (inclusive)
            c = col;  if c < 0: c += cols;  if col >= cols: c -= cols           # 0x58e692..0x58e6b1
            r = row;  if row < 0: r += rows; if row >= rows: r -= rows          # 0x58e69d..0x58e6b8
            cells[r*cols + c].append(i)                                         # 0x58e6ba..0x58e71e
```

CellRect 0x58e7c0(D, cosR, out rect[6 x i32]) (ret 0x10; pi = Axiom `CMath::pi_` [0x63c618],
2pi = `CMath::_2pi_` [0x63bfc8], 0x61fc52 = `jmp [0x63cbd0]` = MSVCRT **_CIasin**, ftol 0x61fba0 truncates):

```
theta = acos(-D.y);  v = theta / pi                       # v = 0 at nadir, 1 at zenith
if v == 0 or v == 1: u = 0
else:
    u = acos(D.x / sin(theta)) / 2pi                      # 0..0.5
    if D.z <= 0: u = 1 - u
if cosR == 0.0:                                           # point lookup (used by the renderer)
    col = ftol(cols*u); row = ftol(rows*v)                # 0x58e84c..0x58e884
    rect = (col, row, col, row, col, row); return
r = acos(cosR)                                            # 0x58e92a..0x58e933 (angle, radians)
row1 = ftol(rows * min(v + r/pi, 1))                      # 0x58e937..0x58e976 -> rect[5]
row0 = ftol(rows * max(v - r/pi, 0))                      # 0x58e96e..0x58e9a6 -> rect[3]
den = cos(asin(D.y)) - r                                  # 0x58e9a9..0x58e9b3 (literally an angle subtracted from a cosine)
du = 0.25 if den <= 1e-7 else min(atan(tan(r) / den) / 2pi, 0.25)   # 0x58e9b7..0x58e9e9 (DE F1 = st1 := st0/st1)
hi = u + du; if hi > 1: hi -= 1;  col1 = ftol(cols*hi)    # -> rect[4]
lo = u - du; if lo < 0: lo += 1;  col0 = ftol(cols*lo)    # -> rect[2]
if col0 > col1: col0 -= cols                              # 0x58ea52..0x58ea5d
```
rect layout: [0] col, [1] row (point case only), [2] col0, [3] row0, [4] col1, [5] row1.
Edge case (confirmed): row1 can equal `rows` (v + r/pi >= 1); the build loop wraps it to row 0. In the
point lookup a ray with D.y = +1 exactly gives v = acos(-1)/pi = 1, row = rows = 45 and index 4050, one
past the 4050-cell grid (Bryce reads out of bounds; a port should clamp).
acos(D.x / sin(theta)) can see |arg| slightly above 1 from rounding; a port should clamp.

## 4. Rendering: inside the sky dome 0x5913c0

Frame: S = esp after the prologue pushes. ebx = ray direction d (ray+0x18, doubles), `col` = f32[3] at
S+0xc/0x10/0x14 (the dome's working colour; at 0x594046 it is added into the ray's colour +0x21c..0x224).

### Gate (confirmed)

```
dome runs only if flags & 1 and not flags & 0x800   (0x5913d0..0x591400; otherwise col = sky+0x1fc, no stars)
starsOn = (flags & 0x8000) && (sky[0x31c] != 0 || sky[0x320] != 0)      # byte S+0x47, 0x591427..0x591465
star loop runs if starsOn && sky[0x5b0] != NULL                          # 0x593792..0x5937a6
```
(The mode nibble's bit 0 is set for Soft 3, Darker 5, Custom 9; Atmosphere Off (0) skips the dome, so it
shows no stars. Inferred from the flag values, not tested.)

### Visibility factor f (double at S+0x70), all confirmed

```
f = 1.0                                                                   # 0x591476
if starsOn:                                                               # 0x59161b..0x5916fa
    a = max((acos(|d.y|) - pi/4) * 4/pi, 0)                               # 0 above 45 deg elevation, 1 at the horizon
    f = 1 - clamp(1.2 * a * (1 - exp(-20 * sky[0x238])), 0, 1)            # sky+0x238 = haze; exp2(haze*0.2*-144.2695)
if s = d.sun >= min(sunDiscCos (S+0xe8), 0.999402948355): f = 0          # sun disc branch, 0x591c5b..0x591d2f
if inside the moon disc (d.night >= cos of the moon radius, 0x592448..0x592499): f = 0     # 0x5924b8
if starsOn:                                                               # 0x592bb3..0x592c3d
    f *= 1 - clamp(3.8 * max(col.r, col.g, col.b), 0, 1)                  # sky brightness at this point of the dome
if clouds (d.y > 0, flag 0x10):
    high layer (flag 0x20) and starsOn: f *= 1 - clamp(1 - exp(-10*kHigh), 0, 1)   # 0x592fc5..0x59304c, kHigh = S+0x30
    low layer  (flag 0x40) and starsOn: f *= 1 - clamp(1 - exp(-10*min(kLow,1)), 0, 1)   # 0x593657..0x59378c, S+0x48
before the star loop: f = clamp(f, 0, 1)                                  # 0x5937ac..0x5937fe
```
(kHigh / kLow: the cloud coverage values the layers use as their lerp weights; the identification is
inferred from the cloud notes in br3-format.md, the arithmetic is confirmed.)

### Star loop (0x593802..0x594024)

Constants: 0x62a9b8 = 0.75, 0x62a948 = 0.5, 0x62a9b0 = -150, 0x62a9a8 = -5.77078016355585 (= -4/ln 2),
0x62ab58 = 0.51986038541996 (= 0.75 ln 2), 0x62aa08 = 1.44269504088896 (log2 e), 0x62ab60 = 0.05,
0x62ab68 = 0.54185399219517 (x log2 e = 0.78173006742585), 0x62a8c0 = 0.2, 0x62c868 = 1e-10.
exp2_ = [0x63c0a8], log2_ = [0x63c7e4] (Axiom CMath), 0x61fc00 = `jmp [0x63cb84]` = MSVCRT _CIpow (st1^st0).
fdivp encodings at 0x593ba1/0x593d3a/0x593ea7 are DE F9 (st1 := st1/st0).

```
lerp(a, b, t) = a + t*(b - a)    (per channel, f32 results)
L = sun direction (sky+0x348/0x350/0x358)
(col_i, row_i) = CellRect(d, 0.0)                                    # 0x593802..0x59380f
for idx in cells[row_i*cols + col_i] (in insertion order = ascending star index):   # 0x593814..0x594024
    s = stars[idx]
    cO = s.cosOuter * sf[0x68];  cI = s.cosInner * sf[0x68]          # sf[0x68] = 1.0   (0x593863..0x593877)
    dd = d . s.D                                                     # 0x59387b..0x593890
    if dd < cO: continue                                             # 0x593897..0x5938a0
    C = (s.r, s.g, s.b) * s.I

    if s.type & 2:   # comet tail, 0x5938af..0x593cfc
        P = d                         if |dd| < 1e-7 else normalize(d/dd - s.D)      # 0x5938d5..0x5939ea
        ls = L . s.D
        T = -L                        if |ls| < 1e-7 else sign(ls) * normalize(s.D - L/ls)   # 0x5939f1..0x593b12 (negated when ls < 0)
        c = T . P                                                    # 0x593b14..0x593b33
        if c > -1:                                                   # 0x593b3a..0x593b45
            Ct = 0.75 * C                                            # 0x593b4b..0x593b80
            r = (1 - dd) / (1 - cO)                                  # 0x593b87..0x593ba3
            A = min(1, (1 + 150 * (0.2 r)^0.75) * (1 - c) * 0.5)     # 0x593ba3..0x593c11 ((0.2r)^0.75 = exp2(0.75*log2(0.2r)))
            B = min(1, A + (1 - A) * sqrt(r))                        # 0x593c19..0x593c4a (pow(r, 0.5))
            col = lerp(col, Ct, f * (1 - B))                         # 0x593c50..0x593cfc

    if dd > cI:      # core, 0x593d00..
        if s.type & 2:   # comet head, 0x593d20..0x593dee
            q = (1 - dd) / (1 - cI)
            col = lerp(col, C, f * exp(-4 q))                        # exp2(-5.7708 q)
        else:            # star core, 0x593df3..0x593e87: hard disc
            col = lerp(col, C, f)
    elif s.type & 4: # star halo, cO <= dd <= cI, 0x593e8c..0x59400e
        t = (cI - dd) / (cI - cO)                                    # 1 at the outer edge, 0 at the core edge
        H = C * sky[0x574..0x57c] * sky[0x568..0x570] * f            # per channel (f32 sky values)
        h = 0.2 * sky[0x238]                                         # haze
        g = 0 if |h| < 1e-10 else h^0.78173006742585                 # exp2(log2(h)*0.5418539922*log2 e)
        col = lerp(col, H, (1 - t^0.05) * g * f)
```
Then (0x594046) ray.colour (+0x21c..0x224) += col, and haze/fog over the sky follow (0x594620).

Meaning of the sky fields in the halo (from br3-format.md, not re-read here): sky+0x568 = haze colour (copied
from sky+0x228 at 0x59030b..0x590326), sky+0x574..0x57c = per-channel haze extinction set at 0x590396..0x59041a,
sky+0x238 = haze amount. So the ~1.4 deg star halo only appears with haze > 0, and is tinted by the haze
colour and extinction. Without haze, a star is only its core: a disc of radius 0.057..0.099 deg set to
(colour * I) blended by f. At typical render resolutions the core is sub-pixel, so a star shows only on the
pixels whose sample ray falls inside it (anti-aliasing samples average it).

## 5. Open points / uncertain

* No UI control found for comets (byte 0x635223); only presets and files set +0x320 = 5.
* The moon-disc radius used for f = 0 (S+0x78 at 0x592448, scaled by 1.8 and pi/180 there) was not traced
  back to its source field.
* kHigh / kLow identification (see above).
* Whether the dome is also called for reflection rays (stars would then show in reflections) was not checked.
