# Flag 0x800000: what it is and what Bryce does with it

Static analysis of bryce.dis only. "Confirmed" means read from code. "Inferred" means a conclusion
drawn from code plus data and not checked by running Bryce.

## 1. Where the flag lives

The flag is a **sky flag**, not a document or render flag.

* **In the file**: the C3dBaseSky record, u32 at record offset **268 (0x10c)**. This is the same word
  br3.rs reads as `SKY_FLAGS` (mode nibble, 0x10 clouds, 0x200 link sun, and so on).
  brycetitleart: block 167 at file offset 0x3fb0 (1344 bytes, big-endian) holds
  **0x3c800200**. That is 0x800000 set, 0x1000000 clear, link sun 0x200, and mode nibble 0
  (Atmosphere Off).
* **In memory**: sky object +0x160. The sky dome 0x5913c0 and haze 0x594620 read their flags from
  the same word (`005913d0 mov ecx, [esi+0x160]`, `0059462a mov ecx, [esi+0x160]`). The constructor
  default is `0058ea85 mov dword ptr [esi+0x160], 0x3e000283`.
* **Tracer access** (confirmed): `005e3fa3 mov edi,[esi+0x38]` (ray context), `005e3fa6 mov eax,[edi+4]`
  (render settings), `005e40db mov ebp,[eax+4]` (sky object). Proof that ebp is the sky:
  `005e465d mov ecx, ebp / 005e4667 call 0x5913c0` (the sky dome).
* **Every place that tests the bit** (all four `0x800000` hits in the exe):
  * `005e6eb1 and ecx, 0x800000` in the tracer (the effect itself, section 2).
  * `004494d1 and edx, 0x800000` reads it into the Sky&Fog dialog global byte 0x635230.
  * `0044a109 or ebx, 0x800000` writes the dialog state back into the flags.
  * `00604f7d and edx, 0x800000` tests an *object* flag at +0x878. It is unrelated.
* No byte-wise test exists (`[x+0x162], 0x80` or a similar mask): grep finds nothing.
* **UI** (confirmed): control 'airr' (0x61697272) toggles 0x635230 (0x800000) and clears 0x635231.
  Control 'airf' (0x61697266) toggles 0x635231 (0x1000000) and clears 0x635230 (`004456e7..0044573c`).
  So the two bits are mutually exclusive.
  * Inferred: this is Bryce's "volumetric world" option with two quality levels. 'airr' is
    probably "rough" and 'airf' "fine", matching the 500 and 1000 steps below.
* **Density parameter**: sky memory **+0x2f8** (double). The dialog shows round(v·100)
  (`00449be0 fld [esi+0x2f8]; fmul [0x622558]=100`) and stores int·0.01 back
  (`0044acbb`, property id 0x27). The constructor default is 0.5 (`0058ee4c [esi+0x2fc]=0x3fe00000`).
  * File offset: **record 0x340 (832)** (inferred, high confidence). The constructor defaults at
    memory 0x260..0x310 (220, -30, ..., 5, 2.5, 100, 0.3, 0.14054, 0.10510, 2, 0, 2, 0, 0.5, 0, 0.5,
    0.8) line up one for one with record 0x2a8..0x358 of brycetitleart (219, -29, ..., 5, 2.5, 100,
    0.3, 0.14054, 0.10510, 2, 0, 2, 0, 0.5, 0, 0.5, 0.8). So in this region record = memory + 0x48.
    brycetitleart has record 0x340 = 0.5, i.e. 50 in the UI.
  * I did not read the serializer itself.

## 2. What Bryce does: an in-tracer volumetric scatter pass (not a post-process)

There is no image post-process. The flag switches on a ray-marched single-scattering pass inside
the tracer 0x5e3f40, in the branch taken when the ray is **not inside a volume object**:
`005e40de mov eax,[esi+0x128] ... 005e414e je 0x5e6eab`. When the ray is inside a volume object,
[esi+0x128] is that object, and the material volume marchers at 0x5e7ce0, 0x5e8610 and 0x5e9f20
run instead (flags at material +0x324: 0x100, 0x200 and 0x400).

### Tracer branch 0x5e6eab (confirmed)

```
if sky.flags(+0x160) & 0x800000: march(N=500,  D=sky[+0x2f8], &C(esp+0x64), &a(esp+0xa8)); additive=1
if sky.flags & 0x1000000:        march(N=1000, D=sky[+0x2f8], &C, &a);               additive=1
goto 0x5e45d6   // normal path: [esi+0x88] hit -> surface shading 0x5e47d7, else sky dome 0x5913c0
```

* The call sites are `005e6ede push 0x1f4` and `005e6f27 push 0x3e8`, then `call 0x5eac30`.
* `005e6eea mov byte [esp+0x13], 1` sets the additive flag.
* Before the branch, C = (0,0,0), a = 0, the additive flag is 0, the transmission [esp+0x70] = 1.0
  and the filter [esp+0x8c..94] = (1,1,1) (`005e40ea..005e4149`).

### Compositing (confirmed)

The sky-miss path is `005e46e2..005e47xx` and the end of the hit path is `005e6daa..005e6ea0`:

```
if a == 0 (0x62c9a8 = 0.0): keep col
elif additive: col = col + a*C      // 0x5e4777 / 0x5e6e48
else:          col = col + a*(C - col)  // lerp (0x5686f0 vec(), 0x597860 scale, 0x597510 add)
```

The volumetric pass always returns a = 1, so **pixel = surface or sky colour + C**. Nothing is
attenuated, because the transmission stays 1.0.

* Shadow rays ([esi+0xc1]==1) get C = (1,1,1) and a = 0, so the pass has no effect on them
  (`005eac40..005eac70`).

### The march, 0x5eac30 (confirmed)

The routine is thiscall with ecx = ray and `ret 0x14`. Its arguments are N, the double D, &C (3
floats) and &a (a double).

Constants read from the exe:

| Address | Value |
|---|---|
| 0x62cad0 | 64.0 |
| 0x62cad8 | 2.4 |
| 0x62cae0 | 0.015625 |
| 0x62cae8 | 1.2 |
| 0x62c998 | 1.0 |
| 0x62c9e8 | 1e-4 |
| 0x62ca50 | -1.0 |

```
if ray.shadow (+0xc1): C=(1,1,1); a=0; return
D2   = 2*D                                  // 005eac79 fadd st0,st0
step = 64/N; if ray.depth(+0xf0) > 1: step *= depth
t    = ray.t0(+0x68) - step
acc  = (0,0,0)
loop:
  t += step
  if ray.hit(+0x88) && t > ray.hitdist(+0x58) + ray.t0: break
  if t > 64: break
  P = ray.org(+0x70..0x80) + t*ray.dir(+0x18..0x28)
  for each light L in scene list (ctx+0x14 -> +0x10[], count +0xb4) with L.flags(+0x87c) & 0x100:
     L->vtbl[0x1b4](ctx+0xc0, &P, &col, &I)      // light colour and intensity at P
     if |I| < 1e-4: continue
     if !(L.flags & 0x400):                       // falloff
        dist = sqrt(|Lpos(0x56e600) - P|^2) - (-1.0)   // d+1
        if L.flags & 0x80000000: dist = dist*dist
        I *= 1/dist
     if L.type(vtbl+0xc) != 'sunl': I *= 2.4
     if !(L.flags & 0x800):                       // shadowing
        shadow ray from P (origin swapped in at +0x138..0x14c, hit cleared), 0x5e7070(L, idx, &tc, &tI)
        col *= tc;  I *= tI
     w = (1 - t/64) * (D2*1.2)
     acc += col * I * w
C = acc / (2N), each channel clamped to <= 1.0;  a = 1.0
```

The code behind each step:

* `005eacb4..005eacef`: step = 64/N, scaled by depth.
* `005ead12..005ead38`: the two exit tests.
* `005ead3e..005ead6c`: the sample point P.
* `005eadca call [edx+0x1b4]`: light colour and intensity.
* `005eade9 fcomp [0x62c9e8]`: the 1e-4 skip.
* `005eae20..005eae96`: falloff.
* `005eaea3..005eaeb4`: the 2.4 scale for non-sun lights.
* `005eaeb8..005eb003`: the shadow ray.
* `005eb007..005eb054`: the weight w and the accumulation.
* `005eb06c..005eb103`: divide by 2N, clamp, and a = 1.

Python-style reference:

```python
def volumetric(ray, N, D, lights):
    if ray.shadow: return (1,1,1), 0.0
    step = 64.0/N * (ray.depth if ray.depth > 1 else 1)
    acc = [0,0,0]; t = ray.t0
    while True:
        t += step
        if (ray.hit and t > ray.hitdist + ray.t0) or t > 64.0: break
        P = ray.org + t*ray.dir
        for L in lights:
            if not L.on: continue
            col, I = L.sample(P)
            if abs(I) < 1e-4: continue
            if not L.nofalloff:
                d = dist(L.pos, P) + 1.0
                I /= d*d if L.sqfalloff else d
            if L.kind != 'sunl': I *= 2.4
            if L.shadows: tc, tI = shadow(P, L); col = col*tc; I *= tI
            acc += col * I * (1 - t/64.0) * (2.4*D)
    return min(acc/(2*N), 1.0), 1.0
```

The surface or sky colour then gets C added.

### brycetitleart (inferred)

The values are N = 500, D = 0.5, so the per-step weight is (1 - t/64)·1.2 and the result is divided
by 1000. Mode Atmosphere Off means the sky is black. Every pixel is therefore surface colour plus a
light-driven glow. With no lights the glow is 0; with a sun of intensity ~1 over a full 64-unit
march it is ~0.3.

The reference is almost black with thin bright lines along the letter edges. That points to little
or no lit volume and dark surfaces, and maybe to a capture taken during Bryce's edge/anti-alias
pass. I have not checked this. The cause of the port's bright speckles and blue bar is not
explained by this flag: the flag only adds light and never darkens.

## 3. Other flags tested next to it

**Sky flags (+0x160 / record 268)**, handled together in the Sky&Fog dialog
(`004494b3..0044a1xx`):

| Bit | Dialog byte | Meaning |
|---|---|---|
| 0x200 | 0x635221 | link sun to view |
| 0x800000 | 0x635230 | volumetric, 500 steps |
| 0x1000000 | 0x635231 | volumetric, 1000 steps; same routine, otherwise identical |
| 0x1000 | 0x6351e2 | not decoded |
| 0x400000 | 0x6351e4 | not decoded |
| 0x4000 | 0x635224 | not decoded |

The 0x1000000 bit is a check for other scenes. More bits follow at `0044a14b..`.

**Render-settings flags** (`[[ctx+4]+0]`), tested at the top of the tracer. These are the document
render modes, and each one returns early:

* 0x400 (`005e3fad`): white (1,1,1) when the hit object has +0x878 & 0x400, else black.
  Inferred: a mask render.
* 0x1000 (`005e3fe6`): grey = (ray +0x140 - ctx+0xc8)/(ctx+0xe0 - ctx+0xc8). Inferred: a distance
  or depth render.
* 0x800 (`005e404f`): the hit point (+0x138) is transformed by ctx+0x180 (0x5c8c00), and the output
  is grey = (z' - ctx+0x100)/(ctx+0x118 - ctx+0x100).
* In all three modes, no hit gives black.

**Material flags (+0x324)** in the volume-object branch:

| Bit | Code | Meaning |
|---|---|---|
| 0x2080 | `005e4178` | skipped for shadow rays |
| 0x8 | `005e4196` | constant (1,1,1) path |
| 0x100 | `005e4503` | volume marcher 0x5e7ce0 |
| 0x200 | `005e454f` | volume marcher 0x5e8610 |
| 0x400 | `005e4592` | volume marcher 0x5e9f20 |
| 0x2000 | `005e453b` and others | additive composite instead of lerp |

## 4. Ported, and checked in the original

`Scene::lit_air` (render.rs; REBORN_NOAIR leaves it out). gdb on real brycetitleart (real/viewray.sh, a
watch on the ray's colour): the dome gives the plain (0.2, 0.2, 1), then 0x5e47c2 adds the march with no
object round the ray. Its previews (real/op_brycetitleart): right view + (30, 22, 4) on every pixel, from
four lights of intensity 20 some 500 units off; top view (33, 33, 38) more, from the night light, the
linked sun being under the horizon there. Ours are the same to the pixel, 4800 of 4800 in both.

* A light's colour counts as the record's times its material's, as on surfaces.
* The night light needs no sky mode: with the atmosphere off it lights as well (REBORN_OFFNONIGHT),
  while the plain sky colour stays as it is.
* The primary ray's depth is 0 (0x5e3e2e), so reflected rays march with the same step and only deeper
  ones with longer steps. A straight continuation goes on from the first ray's origin and distance.
