# Haze / ground fog / rainbow: `0x594620`

The routine is thiscall: `ecx` = sky object (`esi`). It takes two stack args, `[esp+0xe8]` = ray context (`edi`) and `[esp+0xec]` = double `t` (path length), and returns with `ret 0xc`. Frame: `sub esp,0xd8` + push ebx/esi/edi. The routine modifies only the ray colour `ctx+0x21c` (f32x3). The local `t` slot is overwritten by the clamp at 0x594b02/0x594b0b, and that change stays local.

**Verified:** `workdata/notes/hazedump/model.py` reproduces the recorded call (dump taken at 0x5940ff) **bit-exactly**:

| | R | G | B |
|---|---|---|---|
| before | 0.3700867 | 0.39859837 | 0.39397877 |
| predicted | 0.6783123 | 0.6722551 | 0.49108258 |
| ctx_after | 0.6783123 | 0.6722551 | 0.49108258 |

That call takes these paths: flags `0x3621b1f9` → 0x80 set, 0x400/0x800 clear, ground fog active, 0x200000 set (fog sun tint), haze active, 0x2000 set (haze sun tint), 0x4000 clear (no rainbow).
The rainbow tail (§4) is transcribed from the listing only. The dump does not exercise it, checked since by whole renders (real/vb1, vb3: 0 pixels apart).

## Helpers

All are cdecl except 5686f0. The last pushed arg is `[esp+4]`, which is the output. They return `eax` = output.

| addr | semantics |
|---|---|
| 0x597800 | `out = a - b` (f32x3; out=[esp+4], a=[esp+8], b=[esp+0xc]) |
| 0x597510 | `out = a + b` |
| 0x597830 | `out = a * b` (component-wise) |
| 0x597860 | `out = v * s` (s f32 at [esp+0xc]) |
| 0x5686f0 | thiscall `vec3(x,y,z)` ctor, ecx = out, ret 0xc |
| 0x5cbd60 | thiscall HLS→RGB: `out(ecx) = hls(h, l, s)`, all three args f32 (see §4.3) |
| [0x63c0a8] | Axiom `exp2_` (double); [0x63c5d8] Axiom `sqrt_`; 0x61fc00 `_CIpow` (st1^st0); 0x61fba0 `_ftol` (truncate) |

All vector ops run in x87 and round each component to f32 on store. Scalars passed as f32 are rounded to f32 first.

## Constants (.rdata)

| addr | type | value |
|---|---|---|
| 0x62a890 | f64 | 0.0 |
| 0x62a898 | f64 | 1e-7 |
| 0x62a830 | f64 | 1.0 |
| 0x62a828 | f64 | 2.0 |
| 0x62a838 | f64 | 0.1 |
| 0x62a840 | f64 | 0.7 |
| 0x62a948 | f64 | 0.5 |
| 0x62ab70 | f64 | 10.0 |
| 0x62ab78 | f32 | -0.374 |
| 0x62ab7c | f32 | -0.438 |
| 0x62ab80 | f64 | 0.85 |
| 0x62ab88 | f64 | 1e9 |
| 0x62aa08 | f64 | 1.4426950408889634 (log2 e) |
| 0x62ab90 | f64 | 0.900404044297 (= tan 42°) |
| 0x62ab98 | f64 | 1.234897156535 (= tan 51°) |
| 0x62aba0 | f64 | 0.35 |
| 0x62aba8 | f64 | 2.857142857142857 (1/0.35) |
| 0x62abb0 | f64 | -11.541560327111707 |
| 0x62abb8 | f64 | 0.3333333333333333 |
| HLS (0x5cbd60) | | 0x62c600 = 0.5, 0x62c608 = 0.0, 0x62c628 = -1.0, 0x62c658 = 6.0 |

The rainbow pushes two immediates: 0x3f333333 = 0.7f (l) and 0x3f4ccccd = 0.8f (s).

## Fields

**Sky object fields** (values in the dump in brackets):

* `+0x160` u32 flags [0x3621b1f9]
* `+0x238` f64 haze amount, gate only (>0) [1.6]
* `+0x250` f64 fog height H [4.6074]
* `+0x258` f64 fog density [0.02]
* `+0x348/350/358` f64x3 sun direction S, toward the sun [(-0.7596, 0.5005, -0.4152)]
* `+0x360` f32x3 sun colour [(0.780, 0.996, 0.973)]
* `+0x3a0` f32x3 colour, used for rainbow tint [= +0x360 here]
* `+0x3b0` f64 rainbow tint gain [1.1255]
* `+0x3b8/3c0/3c8` f64x3 second direction S2 [= −S here, so backscatter]
* `+0x3d0` f32x3 "sky-side" colour [(-0.2503, -0.2503, -0.3128)]
* `+0x428` f64 tint mix k1 [0.61]
* `+0x430` f64 tint gain k2 [0.42]
* `+0x450` f64 rainbow distance [100]
* `+0x458` f64 rainbow intensity [0.3]
* `+0x460` f64 primary rel. width [0.1405]
* `+0x468` f64 secondary rel. width [0.1051]
* `+0x470` f64 rainbow low-edge fade [2]
* `+0x478` f64 rainbow low y [0]
* `+0x488` f64 rainbow high y [0]
* `+0x4c8` f64 scale [118.945]. Used for the haze t-clamp, and as an alternate rainbow high y.
* `+0x4d0` f64 alternate rainbow high y [143.36]
* `+0x558` f64 haze start distance [4.8828]
* `+0x560` f64 haze distance scale [268.75]
* `+0x568` f32x3 haze colour [(1, 0.8078, 0.4667)]
* `+0x574` f32x3 haze extinction [(0.6076, 0.9785, 1.7220)]
* `+0x580` f64 fog start distance c580 [0.3906]
* `+0x588` f64 fog e-bias c588 [19.53]
* `+0x590` f32x3 fog colour [(0.851, 0.765, 0.463)]

**Ray context fields:**

* `+0x00` f64x3 origin O
* `+0x18` f64x3 direction d. `dy` = `+0x20`.
* `+0x40` f64 tmin
* `+0x48` f64 tmax. Rainbow only, 1.7e308 for a sky ray.
* `+0x78` f64 **eye height**. It is used instead of origin.y; it is the y of a copy of the origin at +0x70, and equals 3.0 here.
* `+0x21c` f32x3 colour C

## 1. Entry gates (0x594620–0x594678)

```
if !(flags & 0x80) || (flags & 0x400) || (flags & 0x800): goto RAINBOW (0x594f1b)
```

## 2. Ground fog (0x59467e–0x594a98; every skip goes to HAZE at 0x594a9e)

```
if !(H > 0) or !(density > 0): goto HAZE                         ; 594684/59469b (test 0x41: <=0 skips)
x = t - c580                                                      ; 5946c2 fsubr
if !(x > 0): goto HAZE                                            ; 5946d1
h0 = 1 - (c580*dy + eye_y)/H                                      ; 5946e2-5946f8 (fsubr 1.0)
h1 = 1 - (t*dy + eye_y)/H                                         ; 5946fc-59470f
h0 = h0 > 0 ? h0 : 0 ; h1 = h1 > 0 ? h1 : 0                       ; 594715-594745
hi = max(h0,h1); lo = min(h0,h1)                                  ; 59474b-59476a (swap if h1<h0)
dd = x * (hi - (hi-lo)*0.5)            ; == x*(h0+h1)/2           ; 59476e-59477e (fsubr st1 = hi - ...)
e  = (1 - c588)*density + c588                                    ; 594780-594790
if density < 0.1: dd = dd*density*10                              ; 594794-5947b5
if !(dd > 0): goto HAZE                                           ; 5947b7
f = dd / e ; if !(f < 1): f = 1                                   ; 5947ca-5947ed
fogc = fog colour (+0x590)                                        ; 5947f5-594820
if flags & 0x200000: fogc = SUN_TINT(fogc)                        ; 59482a-594a46
C = C + (fogc - C)*f        (sub, scale by f32(f), add)           ; 594a4a-594a95
```

### SUN_TINT(base) (fog copy 0x59482a–0x594a46, haze copy 0x594b8d–0x594e1a)

The two copies compute the same thing. The haze copy uses `5686f0`-constructed products instead of 0x597860, which gives an identical f32 result.

```
sd = max(0, S.y*dy + S.z*dz + dx*S.x)             (S = +0x348)     ; 59482a-594861 / 594b8d-594bc0
A  = base + (sun_col(+0x360) - base) * f32(k1)                     ; 594869-5948a5 / 594bc4-594c1f
base = base + (A - base) * f32(sd*k2)                              ; 5948aa-594932 / 594c24-594c98
s2 = max(0, S2.y*dy + S2.z*dz + dx*S2.x)          (S2 = +0x3b8)    ; 594904-594953 / 594c9d-594cec
Cs = c3d0 - (-0.374f, -0.374f, -0.438f)   i.e. c3d0 + (0.374,0.374,0.438), each f32 ; 59495b-594994 / 594cf4-594d2f
Dv = base + (Cs - base) * f32(k1)                                  ; 594998-5949c5 / 594d33-594d7d
base = base + (Dv - base) * f32(s2*k2*0.85)                        ; 5949ca-594a46 / 594d82-594e1a
```

Here k1 = `+0x428` and k2 = `+0x430`. The sun-dot clamp uses `test cl/dl,ah` with cl = dl = 1, so it tests C0 and clamps only when sd < 0.

## 3. Haze (0x594a9e–0x594f17)

```
HAZE:
if !(c238 > 0): goto RAINBOW                                      ; 594a9e
if dy > 0:                                                        ; 594ab5
    L = c4c8 / (dy+dy)                                            ; 594ac5-594aca (fdivr)
    if !(t < |L|): t = |L|                                        ; 594ad0-594b14
x = t - c558                                                      ; 594b16
if !(x > 0): goto RAINBOW                                         ; 594b23 (594f19 pops)
if x > 1e9: x = 1e9                                               ; 594b34-594b43
x = x / c560                                                      ; 594b49
hz = haze colour (+0x568)                                         ; 594b4f-594b78
if flags & 0x2000: hz = SUN_TINT(hz)                              ; 594b65-594e1a
F_k = f32(1 - exp2(-(c574_k * x) * log2e))  (k=0..2)              ; 594e1e-594eb2
C = C + (hz - C) * F         (5686f0 diff, 597830 mul, 597510 add); 594eb6-594f14
```

In the dump `t` equals `L` exactly (190.6367). The caller had already clamped `t`, so this clamp has no effect here.

## 4. Rainbow tail (0x594f1b–0x59576e), ported and checked (sky.rs `rainbow`)

### 4.1 Setup

```
RAINBOW:
if !(flags & 0x4000) or S.y < 0: return                           ; 594f1b-594f49
dist=c450, w_rel=c460, w2_rel=c468, I0=c458, fadeLo=c470, lo=c478, up=c488   ; 594f4f-594fbb
loOn = flags & 0x10000000                                         ; 594fd3-594fe1
up_on = false
if flags & 0x20000000:                                            ; 594ff1-59505c
    if flags & 0x20: up = c4d0; up_on = true
    if flags & 0x40: up = c4c8; up_on = true   (overrides)
tintOn = flags & 0x4000000 ; secOn = flags & 0x8000000            ; 594fc1-594ff9
halfSpan = |up - lo| * 0.5                                        ; 595060-595094
N = -S ; P = O + N*dist  (anti-solar point)                       ; 59509b-595160
R1 = dist*tan42 ; R2 = dist*tan51 ; w1 = dist*w_rel ; w2 = w2_rel*dist  ; 595167-595193
```

### 4.2 Intersection and bow test

```
s = dot(P-O, N) / dot(d, N) ; if !(|dot(d,N)| > 1e-7) return      ; 595195-595236
if !(s > ctx.tmin(+0x40)) or !(s < ctx.tmax(+0x48)): return       ; 595238-59524e
Q = O + d*s                                                       ; 595254-595293
if loOn and Q.y < lo: return ; if up_on and Q.y > up: return       ; 59529a-5952c6
r = sqrt(|Q-P|^2)                                                 ; 5952cc-595312
if |r - R1| < w1/2:                         # primary             ; 595318-595351
    h = (1 - (r - (R1 - w1/2))/w1) * 0.7    (fsubp DE E9: st1-st0) ; 595357-59536b
    if h < 0.5: h = (2h)^2.0 * 0.5          (_CIpow)               ; 595371-59539b
    rgb = hls(h, l=0.7, s=0.8)                                    ; 59539f-5953b1
    if tintOn: rgb_k = f32(c3a0_k*rgb_k*c3b0)                     ; 5953b6-5953f5
    I = h<0.35 ? 1 - exp2(h*2.857143*-11.54156) : 1 - (h-0.35)*2.857143   ; 5953f9-595437
    I *= I0                                                       ; 59543d
else:                                       # secondary            ; 595560
    if !secOn or !(|r - R2| < w2/2): return                       ; 595560-5955a1
    h = (r - (R2 - w2/2))/w2 * 0.7          (reversed colour order); 5955a7-5955ce
    rgb = hls(h,0.7,0.8) ; tint as above                          ; 5955d1-595615
    I = I0/3 * (1 - |h-0.35|*2.857143)                            ; 595619-595652
if fadeLo > 1e-7:   I *= min(1, |Q.y - lo| / fadeLo)              ; 595441-59548f / 595654-5956a2
if halfSpan > 1e-7: I *= min(1, |Q.y - up| / halfSpan)            ; 595491-5954df / 5956a4-5956f2
C = C + I*(rgb - C)     (diff to f32, I*diff to f32, + C)         ; 5954e1-59555d / 5956f4-595767
```

### 4.3 hls (0x5cbd60)

```
m2 = l<=0.5 ? l*(1+s) : l+s-l*s
if m2<=0: out = 0
m1 = 2l - m2
i = trunc(6h)
q = (6h-i)*(m2-m1)
rise = m1+q ; fall = m2-q
out by i (jump table 0x5cbe8c):
    0: (m2,rise,m1)   1: (fall,m2,m1)   2: (m1,m2,rise)
    3: (m1,fall,m2)   4: (rise,m1,m2)   5: (m2,m1,fall)
i>5: output left unwritten
```

**Uncertain or not verified:**

* The rainbow tail and hls: checked by whole renders (real/vb1 .. vb3).
* The field names (meanings) are inferred. The offsets and arithmetic come from the listing.

## Differences vs. the earlier partial model

1. **Fog sun tint is missing (flag 0x200000).** The fog colour gets two lerps:
   * toward the sun colour `+0x360` (mix 0.61), weighted by `max(0, S·d)*0.42`;
   * then toward `c3d0 + (0.374, 0.374, 0.438)` (mix 0.61), weighted by `max(0, S2·d)*0.42*0.85`.
2. **Haze sun tint is missing (flag 0x2000).** It is the same tint applied to the haze colour `+0x568`. This change has the largest effect on this pixel.
3. **Height reference.** Fog uses `ctx+0x78` (eye y), not ray `origin.y`. They are equal in this dump.
4. **Haze gate `+0x238 > 0`.**
5. **Haze `t` clamp.** When `dy > 0`, `t` is clamped to `c4c8/(2dy)`.
6. **Rainbow tail (flag 0x4000) is new.**

Everything else in the partial model is the same as the listing (fog `dd`/`e`/density<0.1, the haze exp, x clamp 1e9).

Ablation on the dump:

| flags cleared | result |
|---|---|
| none | (0.67831, 0.67226, 0.49108) = exact |
| 0x200000 | (0.67978, 0.66852, 0.48616) |
| 0x2000 | (0.68578, 0.66308, 0.45618) |
| both | (0.68725, 0.65935, 0.45125) ≈ partial model |
