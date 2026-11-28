# Sky dome cloud layers (dome 0x5913c0, 0x592bb3..0x59379e) and their set-up (0x58ef90, 0x58f6ec..0x590067)

Static analysis of `workdata/disasm/bryce.dis` plus constants read from `Bryce 3D.exe` (image base
0x400000). Tags: **[C]** confirmed from the quoted instructions, **[I]** inference.
Helper scripts: `workdata/notes/clouds/consts.py` (reads f64/f32 constants), `slots.py` (frame-slot
cross reference; its push-depth tracking drifts after 0x592100, results there were checked by hand).

Names. `sky` = `esi` (thiscall object), written `cXXX` for the field at sky+0xXXX. `ctx` = `[ebp+8]`
(origin O f64x3 at ctx+0, direction D f64x3 at ctx+0x18; `ebx = ctx+0x18`). Frame slots are esp
offsets with no pushes outstanding (`sNN`). `y` = sun height (set-up slot 0x70 = c350).
`lerp(a,b,t) = a + (b-a)*t`. Vec3 helpers: 0x5686f0 ctor(x,y,z) (thiscall, ret 0xc), 0x597800
out=a-b, 0x597510 out=a+b, 0x597860 out=v*s (all f32) [C]. `[0x63c0a8]` = Axiom
`CMath::exp2_`; with the constant -14.4269504 = -10/ln2 it is exp(-10x) [C].

## 0. Constants

| addr | value | use |
|---|---|---|
| 0x62a890 | 0.0 | tests, clamp low |
| 0x62a830 | 1.0 | clamp high, 1-x, 2v-1 |
| 0x62a948 | 0.5 | u, octave f*=0.5, half coords, 0.5*u in m, 0.5*wind |
| 0x62a9d8 | -0.5 | high X-(-0.5 Z); high cover; l term; set-up wind |
| 0x62a8a8 | -1.0 | u = (S.D - (-1))*0.5 |
| 0x62ab38 | 3.8 | star dimming by dome brightness (0x592bff) |
| 0x62aa20 | 40.0 | high octave x/z scale |
| 0x62aa28 | 0.008 | high octave y scale (times c518) |
| 0x62aa38 | 20.0 | low octave x/z scale |
| 0x62aa40 | 0.005 | low octave y scale |
| 0x62aa30 | 0.001 | octave loop stops when f <= 0.001 |
| 0x62a868 | 0.8 | octave sum gain |
| 0x62a978 | -14.426950408889635 | exp2 argument scale (= exp(-10x)) |
| 0x62ab40 | -360.3 | low layer coordinate offset (subtracted: +360.3) |
| 0x62ab48 | -0.4 | dk = 2v-1 - (-0.4) |
| 0x62a8e8 | -2.0 | bump: 1 - (-2)(L.b) |
| 0x62a9c0 | 0.125 | bump clamp low; set-up c520 threshold on -y |
| 0x62aa48 | 1.5 | bump clamp high |
| 0x62a940 | 4.0 | kl upper clamp; set-up 4*(-y) |
| 0x62ab50 | 0.15 | m = 1 - 0.15 kl - 0.5 u |
| 0x62a9b0 | -150.0 | set-up hue |
| 0x62a908 | 255.0 | set-up hue |
| 0x62a8d0 | 1/255 | set-up hue |
| imm 0x3f028283 | 0.50980395 (130/255) f32 | set-up HLS lightness (0x58fad5) |
| imm 0x3f800000 | 1.0 f32 | set-up HLS saturation (0x58fac8) |
| 0x62a9b8 | 0.75 | set-up e*0.75 for c52c |
| 0x62a918 | 3.0 | set-up 1 - 3(-y) |
| 0x62a9c8 | 0.625 (f32) | set-up c520 *= 0.625 |
| 0x62a8a0 | 0.25 | set-up c538 threshold on -y |
| 0x62a970 | 0.625 | c3dc.z = -0.625 y |
| 0x62a980 | 0.374 | c3d0.x/.y cap |
| 0x62a988 | 0.438 | c3d0.z cap |
| 0x62a9d0 | -24.4140625 | c4d0 = c168 + 24.414 |
| 0x62a9e0 | 0.00256 | c508 = c1a8 * 0.00256 |
| imm 0x40238800:0 | 9.765625 | c4d8 under flag 0x400000 |
| imm 0x40411700:0 | 34.1796875 | c4e0 under flag 0x400000 |

## 1. Sky fields read by the cloud stage and where they are written

| field | type | meaning | written |
|---|---|---|---|
| c160 | u32 | flags: 1 on, 0x800 off, 0x10 clouds, 0x20 high layer, 0x40 low layer, 0x400000 fixed texture heights, 0x80000 clouds follow an object | record |
| c168 | f64 | cloud level | record (port: 272) |
| c170 | f32x3 | cloud colour | record (port: 280) |
| c188,c190 | f64 | wind x,z | record/runtime (ctor 0x58eb05) |
| c198 | f64 | cover | record (port: 320) |
| c1a0 | f64 | amplitude | record (port: 328) |
| c1a8 | f64 | frequency | record (port: 336) |
| c1b0,c1b8 | f64 | octave mix, octave y | (port: 856, 352) |
| c210 | f32x3 | "ambient" colour, source of c52c | record (port uses 424) **[I]** |
| c330 | f32x3 | horizon colour | set-up 0x58f653..0x58f6e6 |
| c348 | f64x3 | sun direction S | set-up 0x58f1e2 |
| c360 | f32x3 | sun colour A | set-up 0x58f1f6 |
| c3b8 | f64x3 | moon direction = -S | 0x58f6f6..0x58f714 [C] |
| c3dc | f32x3 | (-0.5y, -0.5y, -0.625y) | 0x58f71a..0x58f734 [C] |
| c3d0 | f32x3 | min(c3dc, (0.374, 0.374, 0.438)) per channel | 0x58f795..0x58f804 [C] |
| c490 | f64x3 | cloud light direction L | 0x58fd73.. / 0x58fe02.. |
| c4a8 | f32x3 | cloud light colour | 0x58fdbb.. / 0x58fe4a.. |
| c4c8 | f64 | low layer plane height = c168 | 0x58ff18 |
| c4d0 | f64 | high layer plane height = c168 + 24.4140625 | 0x58ff2a |
| c4d8 | f64 | low texture 3rd coordinate | 0x58ff46 / 0x58ff6e |
| c4e0 | f64 | high texture 3rd coordinate | 0x58ff56 / 0x58ff7a |
| c4e8,c4f0 | f64 | low layer offset x,z | 0x58ffb3.. / 0x58fffc.. |
| c4f8,c500 | f64 | high layer offset x,z | 0x58ffdb, 0x59002c |
| c508 | f64 | c1a8 * 0.00256 | 0x590049 |
| c510,c518 | f64 | = c1b0, c1b8 | 0x590057, 0x590067 |
| c520 | f32x3 | low cloud dark colour | 0x58fa58.., final 0x58fc43..0x58fca7 |
| c52c | f32x3 | low cloud shade colour | 0x58fa74.., final 0x58fc1f |
| c538 | f32x3 | high cloud colour | 0x58fd4d..0x58fd65 (the copy of c17c at 0x58fa92 is dead) |
| c5a8,c5ac | ptr | high / low texture objects; evaluator object = ptr+0x1d0 | 0x595797 |

The whole block is also copied object-to-object by the routine around 0x590892..0x5912ae.

## 2. Set-up (0x58ef90; `y` = slot 0x70 = sun height, slot 0x10 = slot 0x44 = -y)

`0058f6ec fld [esp+0x70]; fchs; fst [esp+0x10]` and `0058fac4 mov edx,[esp+0x10] .. mov [esp+0x48],edx`
(one push outstanding, so slot 0x44) give slot 0x44 = -y [C].

```
0x58f6f6  c3b8 = -S                                        [C]
0x58f71a  c3dc = (-0.5y, -0.5y, -0.625y)   (f32)           [C]
0x58f795  c3d0 = (min(c3dc.x,0.374), min(c3dc.y,0.374), min(c3dc.z,0.438))   [C]
            ; "fcomp K; test ah,1; je -> load K": keeps c3dc when c3dc < K

0x58fa58  c520 = c170 ; c52c = c210 ; c538 = c17c (dead, overwritten at 0x58fd4d)   [C]
0x58faa2  i   = ftol(255 - (-150)*y)        ; call 0x61fba0, [I] truncating ftol
0x58fadf  hue = (float)((int16)i % 255) * (1/255)          ; movsx eax,ax; cdq; idiv 255 -> edx
0x58fb03  H   = hls(hue, 0.50980395, 1.0)   ; 0x5cbd60, pushes 1.0f, 0x3f028283, hue  [C], arg roles [I]
0x58fb08  e   = exp2(-14.42695 * (y < 0 ? -y : y)) = exp(-10|y|)   ; f64, also (f32)e in slot 0x1c
0x58fb46  c520 = c520 + (H - c520)*(f32)e                  [C]
0x58fba1  c52c = c52c + (H - c52c)*(f32)(e*0.75)           [C]
0x58fc2c  if !(-y < 0.125)  c520 *= 0.625f                 ; fcomp 0.125; test ah,1; jne 0x58fc75
          else              c520 *= 1 - (-y)*3             [C]

0x58fcad  if   !(-y < 0.25)   src = c3d0                   ; test ah,1; jne
0x58fcc9  elif  (-y <= 0)     src = c360                   ; test ah,0x41; je -> lerp
0x58fce2  else                src = c360 + (c3d0 - c360)*(f32)(4*(-y))
0x58fd4d  c538 = src          ; ebp is still sky+0x538 (0x58fa9a)             [C]

0x58fd4f  if y < 0 :  c490 = c3b8 ; c4a8 = c3d0 ; c4b4 = c3dc     ; fcomp 0; test ah,1; je 0x58fe02
          else     :  c490 = c348 ; c4a8 = c360 ; c4b4 = c36c     [C]

0x58fe88  for tex in (c5a8, c5ac) if non-null: tex+0x558..0x56c = 0; 0x5a5600(tex, 1)
            ; arg 1 keeps the components' bump words (arg 0 would zero obj+0x224/0x334/0x444)  [C]
0x58ff12  c4c8 = c168 ; c4d0 = c168 - (-24.4140625)
0x58ff30  if c160 & 0x400000 : c4d8 = 9.765625 ; c4e0 = 34.1796875
          else               : c4d8 = c4c8 ; c4e0 = c4d0                     [C]
0x58ff80  if c160 & 0x80000 :
             P = arg2 ([esp+0x11c]) ; if P != null:
               c4e8 = c188 - P[0x48] ; c4f0 = c190 - P[0x58]
               c4f8 = 0.5*c188 - P[0x48] ; c500 = 0.5*c190 - P[0x58]
             (P == null: the four fields keep their old values)
          else: c4e8 = c188 ; c4f0 = c190 ; c4f8 = 0.5*c188 ; c500 = 0.5*c190   [C]
0x590032  c508 = c1a8 * 0.00256 ; c510 = c1b0 ; c518 = c1b8                  [C]
```

So the high cloud colour c538 goes from the sun colour to the capped moon colour as the sun sinks
from 0 to -0.25, and the low layer's light colour and light direction switch hard to the moon's
(c3d0, -S) as soon as y < 0.

## 3. Dome inputs computed earlier (not changed before the cloud stage)

```
0x59146a  s  = D.S (c348..c358)              ; slot 0x90
0x5914a2  u  = (s - (-1))*0.5                ; slot 0x108
0x5914b5  u2 = u*u                           ; slot 0x110
0x5914c3  w2 = (1 - |D.y|)^2                 ; slot 0x58
0x591427  starflag = (c160 & 0x8000) && (c31c || c320)    ; byte slot 0x47
0x591476  fv = 1.0                           ; slot 0x70, star visibility
```
No other write to slots 0x58/0x108/0x110 before 0x592c43 (the writes at 0x59255c.. are slots
0x11c/0x124/0x12c with 8 bytes pushed; 0x5928dc is slot 0x100) [C]. s58 is reused as the octave
sum by the low layer (0x593127), after the high layer has read it.

## 4. The cloud stage

```
0x592bb3  col = (f32)(s48, s30, s18)         ; working colour at s0c..s14
0x592bd1  if starflag: fv *= 1 - clamp(3.8*max(col.x,col.y,col.z), 0, 1)
0x592c43  if !(D.y > 0)        goto END      ; fcomp 0; test ah,0x41; jne 0x593792
0x592c5a  if !(c160 & 0x10)    goto END
0x592c84  CL = (0,0,0)                       ; f32x3 s24..s2c
0x592c76  if !(c160 & 0x20)    goto LOW

; ---- high layer (texture T = c5a8+0x1d0)
0x592ca5  t  = (c4d0 - O.y)/D.y
0x592cc5  X  = (t*D.x + O.x + c4f8)*c508                  ; s_b0
0x592cde  Z  = (t*D.z + O.z + c500)*c508                  ; s38
0x592d07  0x5a8170(X - Z*(-0.5), Z, c4e0, T)              ; v = T[0x3a0]
0x592d25  kh = c198 - (2v - 1)*c1a0*(-0.5)                ; s30 (f64)
0x592d4c  if c510 != 0: kh *= OCT(X, Z, 40, 0.008)        ; see below
0x592e85  kh = clamp(kh, 0, 1)
0x592ec9  cc = c538 + (c330 - c538)*(f32)(w2*w2)          ; s58*s58, 0x592efe/0x592f03
0x592f42  col = col + (cc - col)*(f32)kh ; CL = cc
0x592fb2  if starflag: fv *= 1 - clamp(1 - exp(-10*kh), 0, 1)

LOW:
0x593052  if !(c160 & 0x40)    goto END
; ---- low layer (texture T = c5ac+0x1d0)
0x59306e  t  = (c4c8 - O.y)/D.y
0x59308d  X  = (t*D.x + O.x + c4e8)*c508                  ; s38
0x5930a3  Z  = (t*D.z + O.z + c4f0)*c508                  ; s18
0x5930cb  0x5a8170(X + 360.3, Z + 360.3, c4d8, T)         ; v1
0x5930eb  kl = (2*v1 - 1)*c1a0 + c198                     ; s30 (f64), NOT clamped here
0x59310c  if c510 != 0: kl *= OCT(X, Z, 20, 0.005)
0x593248  if !(kl > 0) goto END                           ; test ah,0x41; jne 0x593792
0x59325d  0x5a8170(0.5*X, 0.5*Z, c4d8, T)                 ; v2
0x593291  l  = clamp(u2 - (2*v2 - 1)*(-0.5), 0, 1)        ; = u2 + v2 - 0.5 ; s48
0x5932f3  CL = c52c + (c4a8 - c52c)*(f32)l
0x59335e  0x5a8170(X, Z, 0.5*c4d8, T)                     ; v3 ; also leaves T's bump vector
0x5933a1  dk = (f32)clamp(2*v3 - 1 - (-0.4), 0, 1)
0x5933e8  CL = c520 + (CL - c520)*dk
0x593481  if T[4] & 4:                                    ; mov al,[edi+4]; test al,4
0x59348b     n  = c498*T[0x390] + c4a0*T[0x398] + T[0x388]*c490      ; L . bump (f64)
0x5934b3     sb = 1 - n*(-2)                              ; = 1 + 2n
0x5934bf     sb = (sb < 0.125) ? 0.125 : (sb > 1.5 ? 1.5 : sb)
0x5934eb     CL *= sb                                     ; x,y stored f32; z kept on the FPU stack
0x593509  if !(kl < 4) kl = 4                             ; s30 is overwritten
0x59352a  m  = 1 - kl*0.15 - u*0.5                        ; s108 = u
0x593549  CL *= m
0x593565  w3 = (f32)clamp((1 - kl)*u2, 0, 1)
0x5935a6  CL = CL + (c4a8 - CL)*w3
0x593629  kk = (kl < 1) ? kl : 1                          ; s48 (f64) and f32
0x593666  col = col + (CL - col)*(f32)kk
0x5936f6  if starflag: fv *= 1 - clamp(1 - exp(-10*kk), 0, 1)
END:
0x593792  if starflag && c5b0: stars ...                  ; 0x59379e
```
All [C]. Precision: colours and the factors passed to 0x597860 are f32; kh, kl, l, sb, m are f64
and are rounded when multiplied into the f32 colour.

`OCT(X, Z, a, b)` (0x592d63..0x592e7b, 0x593123..0x59323e) [C]:
```
sum = 0 ; f = 1
do { sum += f * 0x5ac850(&(a*X/f), &(b*c518/f), &(a*Z/f), 2) ; f *= 0.5 } while (f > 0.001)
OCT = 1 - (1 - clamp(0.8*sum, 0, 1))*c510
```

Texture evaluator 0x5a8170(p0, p1, p2 f64, T): value at T+0x3a0, colour bytes at T+0x380, bump
vector f64x3 at T+0x388 (written through `edi = T+0x380` by 0x5a68a0 / blended by 0x5a7180).
T+0 = component count, T+4 = the texture's output word (bit 1 colour: `test bl,al` with bl = 2 at
0x5a82e4; bit 2 = bump, tested by the sky at 0x593487). The bump used is the one left by the
**third** evaluation (X, Z, 0.5*c4d8); it is dotted component-for-component with L = c490
(x with T+0x388, y with T+0x390, z with T+0x398), i.e. in the evaluator's argument order
(p0 = X, p1 = Z, p2 = height) without any axis swap [C]. Whether 0x5a8170 itself permutes its
arguments before the components see them is not followed here [I: no, the port's `eval` uses the
argument order and matches].

## 5. Differences from the Rust port (`ExactClouds::apply_k`, sky.rs ~296) - most consequential first

1. **Low layer light colour is c4a8, not always the sun colour A.** The port passes `self.a`
   (c360). Bryce: `c4a8 = if y < 0 { c3d0 } else { c360 }`, with
   `c3d0 = min((-0.5y, -0.5y, -0.625y), (0.374, 0.374, 0.438))`. Used twice in the low layer
   (0x5932f3, 0x5935a6). At night this replaces the sun's colour by a dim bluish one: the most
   likely cause of the night-scene ("thelight") error [I: not run].
2. **High layer colour is c538, not A.** `c538 = lerp(c360, c3d0, clamp(-4y, 0, 1))` (set-up
   0x58fcad..0x58fd65); the port uses `a.lerp(horizon, w*w)`.
3. **Bump shading of the low layer is missing** (0x593481..0x593503):
   after `cl = c520.lerp(cl, dk)` and before `cl *= m`:
   `if low.outputs & 4 != 0 { b = low.bump(p3); cl *= clamp(1 + 2*(L.x*b[0] + L.y*b[1] + L.z*b[2]), 0.125, 1.5) }`
   with p3 = [x, z, 0.5*c4d8] (the third evaluation point) and `L = if y < 0 { -sun } else { sun }`
   (c490; f64).
4. **HLS lightness** in the set-up hue colour is 130/255 = 0.50980395 (imm 0x3f028283), the port
   has 0.51.
5. **Flag 0x400000** (0x58ff30): texture third coordinates become constants, c4d8 = 9.765625 (low)
   and c4e0 = 34.1796875 (high), while the plane heights stay c168 / c168 + 24.414. The port always
   passes the plane height. (Low layer's third call then uses 0.5*9.765625.)
6. **Flag 0x80000** (0x58ff80): layer offsets are taken relative to an object position
   (P+0x48, P+0x58): low `wind - P`, high `0.5*wind - P`. Not in the port.
7. No effect on the result: `kl` is capped at 4 before `(1 - kl)*u2` in Bryce, the port uses the
   uncapped value there, which clamps to the same 0. The port skips a layer whose texture is
   missing; Bryce dereferences it unconditionally.

Everything else in `apply_k` (coordinates, 360.3 offsets, half wind, cover formulas, octave term,
l, dk, m, w3, kk, star dimming, order of operations) matches the instructions.

Rust, ready to paste (y = sun height clamped as today, `a` = c360, `sun` = c348):
```rust
let c3dc = Vec3::new(-0.5 * y, -0.5 * y, -0.625 * y);          // = ExactDome::c
let c3d0 = c3dc.min(Vec3::new(0.374, 0.374, 0.438));
let light = if y < 0.0 { c3d0 } else { a };                    // c4a8
let ldir = if y < 0.0 { -sun } else { sun }.as_dvec3();        // c490
let c538 = if -y >= 0.25 { c3d0 } else if -y <= 0.0 { a } else { a + (c3d0 - a) * (4.0 * -y) };
let hcol = hls(hue, 130.0 / 255.0, 1.0);
let (h3_low, h3_high) = if flags & 0x400000 != 0 { (9.765625, 34.1796875) } else { (level, level + 24.4140625) };
// high: cc = c538.lerp(horizon, w * w);            tex point [x + 0.5 * z, z, h3_high]
// low:  cl = c52c.lerp(light, l); cl = c520.lerp(cl, dk);
//       if tex.outputs & 4 != 0 {
//           let b = tex.bump(&self.perm, [x, z, 0.5 * h3_low], &g);
//           cl *= (1.0 + 2.0 * (ldir.x * b[0] + ldir.y * b[1] + ldir.z * b[2])).clamp(0.125, 1.5) as f32;
//       }
//       cl *= m; cl = cl.lerp(light, ((1.0 - k.min(4.0)) * u2).clamp(0.0, 1.0)); col = col.lerp(cl, k.min(1.0));
```

## 6. Open points (runtime values that would settle them)

* c210 -> record offset: the port feeds record 424 into c52c. Check f32x3 at `[esi+0x210]` at
  0x58fa74 against the record. [I]
* Whether the low texture has output bit 2: `byte [edi+4]` at 0x593481, and the bump vector
  f64x3 at `edi+0x388` at 0x59348b (compare with the port's `Texture::bump` at [X, Z, 0.5*c4d8]).
  The port's `Texture::outputs` (file word 4) is assumed to be the in-memory T+4 [I].
* Flags 0x400000 / 0x80000 for a scene: `[esi+0x160]` at 0x592c5a; offsets c4e8..c500 at 0x592ca5.
* For the "thelight" sample: f32x3 at `[esi+0x4a8]`, `[esi+0x520]`, `[esi+0x52c]`, `[esi+0x538]`
  and f64x3 `[esi+0x490]` at 0x592c43; kl = f64 `[esp+0x30]` at 0x593248; sb = st(0) at 0x5934eb.
* 0x61fba0 assumed to be the truncating ftol; 0x5cbd60 argument roles (h, l, s) as in the port.
