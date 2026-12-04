# Shadow rays that start inside a transparent solid: medium pointer, counters, stretch cost

Static analysis of `workdata/disasm/bryce.dis` plus constants read with `workdata/rdconst.py`
(image base 0x400000). Nothing was run. Tags: **[C]** confirmed by the quoted instructions,
**[I]** inferred.

Names: `ctx` = ray context (`esi` in the tracer 0x5e3f40). `M` = the ray's **medium** object
ctx+0x128, `Msub` = ctx+0x12c. `O` = hit object ctx+0x88. `mat(X)` = `[X+0x88c]` (material).
`mflags` = `mat+0x324` (copied to the shade sample S+0 by 0x5678a0: `mov edx,[ecx+0x324]; mov [eax],edx`).
`cnt(X)` = per-object counter X+0x890; `par(X)` = vfunc +0x168 = `cnt & 1` (0x532f40).

Short version:

* "Inside" is **one pointer per ray**, ctx+0x128 (+ sub pointer +0x12c). There is no list in the ray.
  A shadow ray simply **copies its parent's** +0x128/+0x12c at construction (0x5e737e..0x5e7392).
  The light loop sets nothing else. The per-object counters +0x890 are global object state that
  reflect the ancestors currently on the recursion stack; they are not copied.
* The stretch cost pair (dim, filter) set up at 0x5e4154..0x5e44e1 is always built from the
  **ray's own medium** (`Msub ?: M`), never from the hit object, before the hit test. It is charged
  once per shadow segment: at 0x5e4fe2..0x5e5012 when the segment ends on a transparent hit, at
  0x5e45f7..0x5e464b when it ends with no hit. Reaching the light is a no-hit (tmax = light distance)
  and goes through the miss path with dim = 1 − u, independent of length.
* Each shadow hit spawns a continuation whose medium is recomputed by 0x5e7890 (enter → the hit
  object; leave → walk the ancestor chain using counter parity), with `cnt(O)` incremented around it.
* **C3dTriMeshType2 (vtable 0x62c0f8) answers "closed" = true** (+0x17c = 0x5b8fa0 `mov al,1`),
  so an open mesh is treated as a solid: crossing it switches the medium to the mesh and back.

## 1. Representation and initialisation of "inside"

### 1.1 The ray constructor 0x5e3ce0 (thiscall, ret 0x24) [C]

`RayCtx(parent, origin*, dir*, w1*, w2*, range*, medObj, medSub, arg9)`:
0x5e3d20 +0xc8 = parent; 0x5e3d5e..0x5e3d82 +0x40 = range (tmin,tmax), +0x50 = tmax;
0x5e3d89 **+0x128 = medObj**, 0x5e3d93 **+0x12c = medSub**, 0x5e3d99 +0x134 = arg9.
With a parent, the flags +0xc0..+0xc4 are copied (0x5e3e0c..0x5e3e42) and depth +0xf0 = parent+1
(0x5e3e48..0x5e3e4f). +0x58, +0x60, +0x88, +0x8c, +0x21c.. are zeroed (0x5e3e69..0x5e3efb); +0x228 = 1.0
(0x5e3f0e), +0x230.. = 1.0f (0x5e3f18..). Nothing related to object counters is touched.

### 1.2 Light loop 0x5e2680 → shadow builder 0x5e7070 [C]

The light loop only passes arguments (0x5e2b4a..0x5e2b62):
`ctx->0x5e7070(light, lightIndex, &filter[esp+0x5c], &T[esp+0xc8])`, ecx = the shaded ray.
It is reached only when render flags `[[ctx+0x38]+4] & 8` (0x5e2b12), `[ctx.render+4]+0x20 != 1.0`
(0x5e2af6..0x5e2b0c), the light has no `+0x87c & 0x800` (0x5e2b25) and the sample has no `S & 0x20`
(0x5e2b41); otherwise lighting is done with no shadow factor (0x5e2e4a). [C]

0x5e7070 (thiscall esi = shaded ray, ret 0x10):

```
0x5e7087  if light.type == 'lnus' (sun):  dir = light dir (+0xb98..), tmin = 1e-4, tmax = *LREAL_INF
0x5e70f5  else: v = lightPos(0x56e600) − ctx.hitpoint(+0x138)
                tmax = |v| (0x4a6700, sqrt 0x63c5d8 → [esp+0x30]),  dir = v/|v|,  tmin = 1e-4
0x5e71d3  origin = ctx.hitpoint
0x5e722b  if ctx.obj(+0x88):                      ; shaded point lies on a surface
              n = ctx.geomNormal(+0x150); if dot(n, dir) < 0: n = −n      ; 0x5e7259..0x5e728b
              origin = hitpoint + 1e-4·n (0x62c9e8)                      ; 0x5e729c..0x5e7367
              tmin = 0                                                   ; 0x5e736e
0x5e73fc  S = RayCtx(parent = ctx, origin, dir, (1,1,1), (1,1,1), {tmin,tmax},
                     medObj = ctx+0x128, medSub = ctx+0x12c, ctx+0x134)  ; pushes at 0x5e737e..0x5e73b2
0x5e741f  S+0xc0 = 0, S+0xc1 = 1 (shadow ray), S+0xc2 = 0
0x5e747f  (render flag 0x100) per-light occluder cache test; a cached hit returns T = 0, filter = 0
          without tracing (0x5e7612..0x5e7655)
0x5e765f  S.trace()  (0x5e3f40)
0x5e7664  *T = S+0x228 ; *filter = S+0x230..0x238
```

So [C]: the shadow ray's "inside" state is **exactly the medium pointer of the ray being shaded**,
copied verbatim; the origin is pushed 1e-4 to the light side of the surface, but the medium is not
re-evaluated for that side. Nothing in the light loop or 0x5e7070 touches +0x890 counters.

### 1.3 How the medium of a transmitted ray is chosen: 0x5e7890 [C]

(Already in flag2.md §4; re-read here, addresses 0x5e7890..0x5e79a6.)

```
med(ctx):                                    ; ctx = the ray that hit O
  if !par(O):                                ; 0x5e78c2 / 0x5e78ca: entering O
      return (O, ctx+0x8c)                   ; 0x5e798e..
  cur = O                                    ; leaving O
  for r = ctx; r; r = r.parent(+0xc8):       ; 0x5e78df..0x5e7916
      if r.obj != cur: continue
      m = r+0x128
      if m == cur: continue
      if m == 0: return (0, r+0x12c)         ; 0x5e78fb → 0x5e791a
      if par(m): return (m, r+0x12c)         ; 0x5e7902..0x5e790a
      cur = m
  e = medium stack 0x637a18, entry one below the top   ; 0x5e7934 (0x5e25a0) then 0x5e795a (0x5e25c0)
  return e ? (e.obj, e.sub) : (0, 0)
```

The chain walked is the **whole** parent chain: for a shadow continuation it goes through the
earlier shadow segments, then the shaded ray, then its camera-side ancestors. Every caller then
applies `if !O->vfunc17c(): medium = (ctx+0x128, ctx+0x12c)` (non-closed object: stay in the current
medium): 0x5e519b..0x5e51bd (shadow), 0x5e5469..0x5e548b (flag 0x2000), 0x5e567a (flag 2),
0x5e649e..0x5e64c0 (refraction), 0x5e67db..0x5e67fd (flag 8).

"Which object when several": there is never more than one candidate. Entering always makes the hit
object the medium (most recently entered = innermost by construction); leaving returns the medium
the ancestor ray had when it met O, provided that medium is still "entered" by counter parity,
else continues outward, else the global stack (seeded from camera containment, 0x5eb150 → 0x637a00,
per terrain-boolean.md). [C for the code, I for calling this "innermost"]

## 2. When the stretch cost is applied

### 2.1 Set-up 0x5e40db..0x5e44e1 (every trace, before the hit test) [C]

```
0x5e40ea  dim = 1.0 ([esp+0x70]); filt = (1,1,1) ([esp+0x8c..0x94]); vol = 0 ([esp+0xa8]); volcol = 0
0x5e414e  if ctx.M == 0: → 0x5e6eab (sky/atmosphere volume 0x5eac30, then jmp 0x5e45d6)  ; no medium cost
0x5e4154  ebx = Msub ? Msub : M ;  edi = mat(ebx)                     ; the RAY's medium, not O
0x5e4162  if shadow ray (+0xc1) and (mflags & 0x2080): → 0x5e45d6     ; medium free for shadows
0x5e418e  if mflags & 8:  filt = (1,1,1)                               ; 0x5e41a6..0x5e41d6
          else:          filt = mat+0x328 (3 f32)                      ; 0x5e41db..
              if mflags & 0x4000: x = min(0.03·t², 1)  (t = ctx+0x58, 0x62c9b0 = 0.03)
                                  filt = filt + (1−x)·(1 − filt)       ; 0x5e420b..0x5e42ba [I for 0x597860/0x597510 = scale/add]
              if mflags & 0x8000: same blend with a height fraction of the hit point in M's bbox (0x5e42da..0x5e43e6) [I]
0x5e43f0  ior = mat+0x334 (f32); if mflags & (2|4|0x100|0x200|0x400): ior = 1.0
0x5e445c  if ior > 1:
              u = 1 − 2^((ior − 1)·(−2.88539)) = 1 − e^(−2(ior−1))    ; 0x62c9b8 = −2/ln2, exp2 import 0x63c0a8
              dim = O ? max(0, 1 − u·0.02·t) : 0                       ; 0x5e4481..0x5e44be (0x62c9c0 = 0.02)
              dim = max(dim, 1 − u)                                    ; 0x5e44c6..0x5e44dd
0x5e44e1  ; then volume materials (0x100 / 0x200 / 0x400 → 0x5e7ce0 / 0x5e8610 / 0x5e9f20) fill vol, volcol
```

t is ctx+0x58 [I: the hit parameter of this segment; it is the value the hit writers store next to
+0x88, e.g. 0x59f66d/0x59f67c]. So dim = max(1 − 0.02·u·t, 1 − u) on a hit, 1 − u on a miss; the two
agree for t ≥ 50.

### 2.2 Shadow segment ending in a hit (0x5e47d7 → 0x5e4da3 → 0x5e4fe2) [C]

```
0x5e4856  S = shade sample of mat(O)                ; S.flags = mat(O)+0x324
0x5e4da3  if shadow ray:
0x5e4db0      if S & 0x80: → continuation 0x5e514a            ; surface ignored AND segment not charged
0x5e4dd9      mat(O).shader->shadow(ctx, &S, &f3[esp+0x78], &Ts[esp+0xb8])
0x5e4ddc      if S & 8: f3 blended with Ts (0x5e4dea..0x5e4e74)
0x5e4e7b      if S & 0x2000:
                  if par(O) != 1: → 0x5e514a (no charge)
                  if parent is a shadow ray: → 0x5e514a (no charge)
0x5e4eb2      if S & 2: flag-2 path (flag2.md §8) gives Ts
0x5e4fe2      Ts *= dim ; f3 *= filt                 ; THE CHARGE (medium of this segment)
0x5e5020      if Ts == 0: opaque → T = 0, filter = 0, ctx+0x23c = O, return
0x5e50da      if !(render flags & 2): opaque (0x5e53d5)
0x5e50f5      ctx.T(+0x228) *= Ts ; ctx.filter(+0x230..) *= f3
0x5e5102      if depth(+0xf0) >= 100: → 0x5e536c (stop, no continuation)
0x5e514a  continuation:
              range = {1e-4, ctx+0x60 − ctx+0x58}                      ; 0x5e514a / 0x5e5186
              (m, s) = med(ctx) ; if !O->vfunc17c(): (m, s) = (ctx.M, ctx.Msub)   ; 0x5e5196..0x5e51bd
              C = RayCtx(ctx, origin = hitpoint, dir = ctx.dir, (1,1,1), (1,1,1), range, m, s, ctx+0x134)  ; 0x5e51f4
              cnt(O)++ ; par(O) ? push(O) : remove(O) on 0x637a18      ; 0x5e526b..0x5e52b1
              C.trace()                                                 ; 0x5e52bd
              cnt(O)-- ; same stack fix-up                              ; 0x5e52c8..0x5e530e
              ctx.T *= C.T ; ctx.filter *= C.filter ; ctx+0x23c = C+0x23c  ; 0x5e5313..0x5e5366
0x5e536c  if vol != 0: T *= 1 − vol ; filter *= volcol ; return
```

So at a transparent hit the segment pays **the ray's medium** (M of this segment), and the hit
surface pays its own shadow transmission Ts / colour f3. The hit object's interior is paid by the
*next* segment, if the continuation's medium becomes O. [C]

ctx+0x60 is only read here (grep of 0x5c..0x5e: only 0x5e514a reads `[esi+0x60]` as a ray field) and is
zeroed by the constructor; I did not find its writer. [I] It is the ray's remaining length / tmax as
recorded by the scene intersector (the observed multi-segment shadows require it to be > t).

### 2.3 Shadow segment with no hit (0x5e45d6) [C]

```
0x5e45de  if O == 0 and shadow ray:
0x5e45f2      0x594130(ctx)                       ; fog/haze shadow term on the render settings
0x5e45f7      if dim != 1: ctx.T *= dim           ; dim = 1 − u here
0x5e4618      ctx.filter *= filt
0x5e4651      → 0x5e536c (volume term), return
```

Reaching the light: the shadow ray's tmax is |lightPos − hitpoint| (point lights) or ∞ (sun)
(0x5e70f5..0x5e719b, 0x5e70c5). A ray that gets to the light without a surface is simply a ray with
no hit (O == 0); there is no separate "reached the light" path. The last stretch to the light is
therefore always charged 1 − u (not 1 − 0.02·u·d) and the full filt. [C for the path; I that the scene
intersector honours tmax, which it must for lights in front of occluders to work]

## 3. Counter +0x890 along a ray chain [C]

All writers in the binary (grep `0x890]` excluding plain loads; the other loads at 0x4de48d,
0x4e93a7.. are dialog code on another class):

| site | child | inc/dec | medium of child |
|---|---|---|---|
| 0x5e526b / 0x5e52c8 | shadow continuation after any shadow hit that is not opaque | yes, on O | med(ctx), or ctx.M if O not closed |
| 0x5e5523 / 0x5e558d | non-shadow hit with S & 0x2000 | yes | same rule |
| 0x5e5734 / 0x5e579e | flag-2 continuation | yes | same rule |
| 0x5e656b / 0x5e65d8 | refraction child (only when 0x601fb0 allows it) | yes | same rule (0x5e61ae, 0x5e649e) |
| 0x5e6895 / 0x5e68ff | flag-8 straight transmission | yes | same rule |
| 0x5e5f42 (reflection) | reflected child | **no** | parent's M/Msub unchanged (0x5e5ee9..0x5e5f08) |
| 0x5e73fc (0x5e7070) | shadow ray from a shaded point | **no** | parent's M/Msub |

The increment is unconditional on closedness. Because every inc is undone right after the child
trace, `cnt(X)` at any moment = number of ancestors **on the current recursion stack** that hit X and
spawned a transmitted/continuation child (camera-side and shadow-side ancestors alike). Reflection
hits and the shadow-spawning shaded hit do not count. "Inside X" for a hit is `cnt(X) & 1`; there is
no per-ray copy, so a shadow ray sees the counts left by the camera-side chain that is still on the stack.

## 4. Open triangle mesh: C3dTriMeshType2 [C]

* Class-name table 0x62cb58 → "C3dTriMeshType2" (0x634aac). Only getter: 0x5b8fc0
  `mov eax,[0x62cb58]`. It sits in slot +0x18 of the vtable at **0x62c0f8** (written by constructors at
  0x5b8f76 and 0x5b9054). Type code +0xc = 0x5b8fd0 → 'tmsh' (0x746d7368).
* Slots: +0x168 = 0x532f40 (counter parity), **+0x17c = 0x5b8fa0 `mov al,1`** (closed),
  +0x170 = 0x5794f0 `xor al,al`, +0x16c = 0x57b380 `xor al,al; ret 4` (point containment always false),
  +0x14c = 0x5b9510, +0x150 = 0x5bb4c0, +0x184 = 0x5b8fe0.
* No caller of +0x170 exists in the tracer (only `call [esp+0x170]` at 0x574717, unrelated).
  The tracer and 0x5e4f0d use **+0x17c**, so every trimesh, open or not, is a closed volume for the
  medium logic and for the flag-2 shadow path.

Consequences: crossing an open mesh does change the inside state. The first crossing (par = 0)
switches the continuation's medium to the mesh (its interior material = the mesh's material, ior
+0x334, colour +0x328); the next crossing (par = 1) walks back out. An odd number of crossings leaves
the ray "inside the mesh" for the rest of its chain, including the shadow rays shot from where it
lands. The camera seed (0x5eb150 via +0x16c) never puts a mesh on the stack because containment is
always false.

## 5. Pseudo-code (port-ready)

```
shadow(shaded ray R, light L):                              ; 0x5e7070
    S = Ray(parent R, origin = R.p + 1e-4·n_towardL, tmin 0, tmax = |L − R.p|,
            medium = R.medium, sub = R.mediumSub, shadow = true)
    trace_shadow(S); return (S.T, S.filter)

trace_shadow(S):                                            ; 0x5e3f40
    hit = intersect(S within [tmin, tmax])
    (dim, filt) = (1, (1,1,1))
    if S.medium != 0:
        m = mat(S.mediumSub or S.medium)
        if !(m.flags & 0x2080):
            filt = (m.flags & 8) ? (1,1,1) : m.interiorColour (+ 0x4000/0x8000 blends)
            ior = (m.flags & 0x706) ? 1 : m.ior
            if ior > 1:
                u = 1 − exp(−2(ior − 1))
                dim = max(hit ? max(0, 1 − 0.02·u·hit.t) : 0, 1 − u)
    if !hit:
        S.T *= dim; S.filter *= filt; apply volume; return
    O = hit.obj; Sm = sample(mat(O))
    if !(Sm & 0x80) and !(0x2000 rule):
        (Ts, f3) = O.shadowShader(); (flag-2 rule may replace Ts)
        Ts *= dim; f3 *= filt
        if Ts == 0 or no transparent shadows: S.T = 0; S.filter = 0; return
        S.T *= Ts; S.filter *= f3
        if S.depth >= 100: apply volume; return
    (m, s) = enclosing_medium(S, O)                         ; 0x5e7890
    if !O.closed(): (m, s) = (S.medium, S.mediumSub)        ; trimesh: closed = true
    C = Ray(parent S, origin = hit.p, dir = S.dir, tmin 1e-4, tmax = S.f60 − hit.t, medium m, sub s)
    O.cnt++; trace_shadow(C); O.cnt--
    S.T *= C.T; S.filter *= C.filter; apply volume
```

## 6. Applying the decode to the thelight / torusballet observations

Setup assumed: ball (closed, ior 1.01 → u = 1 − e^−0.02 ≈ 0.0198) contains the lamp and the open
lightning mesh (closed for the tracer, §4). Camera chain: R0 (air, M = 0 or stack) hits the ball's
outer face, spawns a transmitted child R1 with M = ball and cnt(ball) = 1 for as long as R1's subtree runs.

### (a) Inner face, lamp ray meets nothing, T = 1 and filter (1,1,1)

Prediction: the lamp ray's single segment pays `mat(R.medium)` where R is the ray being shaded at the
inner face. If R.medium = ball: T = 1 − u ≈ 0.980 (ior 1.01 > 1 so the dim is not skipped) and filter =
ball colour (or (1,1,1) if the ball's mflags has 8). T = 1 exactly requires one of:
1. R.medium == 0 (0x5e414e), or
2. the medium material has flags & 0x2080 (0x5e4162), or ior ≤ 1, or flags & 0x706 (ior forced to 1); and
   for filter (1,1,1) also flags & 8 or a white +0x328.

The decode-consistent route in thelight: R reached the inner face after crossing the open mesh an odd
number of times, so R.medium = **mesh** (§4), and the lamp ray pays the mesh's material instead of
the ball's. If the lightning material has ior 1 (or a 0x706 flag) and flag 8/white interior, the
result is exactly T 1, filter (1,1,1). **Explains (a) if** at 0x5e7070 entry `[ecx+0x128]` is the
mesh (or 0) for that sample. Not verified: I did not read the lightning material's ior/flags.
Other ways to get "T 1" that do not go through the medium code: the light has `+0x87c & 0x800`,
or the sample has S & 0x20 (no shadow ray at all, 0x5e2b25 / 0x5e2b41).

### (b) Inner face, lamp ray crosses the mesh twice: ball filter once vs twice

Case R.medium = ball (R crossed the mesh an even number of times; cnt(mesh) even, cnt(ball) = 1):

| seg | medium | ends at | pays |
|---|---|---|---|
| S1 | ball (copied) | mesh hit, par(mesh)=0 → enter | ball dim(d1), **ball filter**, × mesh surface Ts/f3 |
| S2 | mesh (0x5e798e) | mesh hit, par(mesh)=1 → leave | mesh interior, × mesh surface Ts/f3 |
| S3 | walk: S2(mesh=cur) → S1 (obj mesh, M ball, par(ball)=1) → **ball** | no hit (lamp) | 1 − u, **ball filter** |

→ ball filter **twice**.

Case R.medium = mesh (R crossed the mesh once on its way to the inner face; cnt(mesh) = 1):

| seg | medium | ends at | pays |
|---|---|---|---|
| S1 | mesh (copied) | mesh hit, par(mesh)=1 → leave | mesh interior |
| S2 | walk: S1 (M mesh = cur) → R (obj ball ≠ cur) → R's ancestor that hit the mesh (M ball, par(ball)=1) → **ball** | mesh hit, cnt=2 → par 0 → enter | ball dim(d2), **ball filter** |
| S3 | mesh | no hit | mesh interior (1 − u_mesh) |

→ ball filter **once**. So the decode predicts exactly the once/twice split, keyed on the parity of
the mesh crossings already made by the camera-side chain that reached the inner-face point (not on
geometry). It also predicts that the "once" sample is the same kind of sample as (a).

### (c) torusballet: torus exit face, ray starts just outside, meets nothing, pays 1 − u

R is the transmitted ray inside the torus (R.medium = torus) hitting the far face. The shadow origin
is moved 1e-4 to the lamp side (outside), but the medium is copied (0x5e7392), not re-evaluated, so
the only segment has medium = torus, no hit → miss path → T *= 1 − u_torus, filter *= torus filt.
**Explained** exactly, including the length independence (miss = 1 − u, §2.3).

### Predicted rule

A lamp shadow ray pays an interior cost on a stretch iff that stretch's medium pointer is non-null
and its material is not 0x2080 and has ior > 1 (for dim) / a filter. The first stretch's medium is the
medium of the ray being shaded (the medium it *arrived* through), regardless of which side of the
surface the shadow origin lies; later stretches change medium at every hit of a closed object
(trimeshes included) using counter parity. A stretch ending on a hit pays max(1 − 0.02·u·t, 1 − u);
the stretch that reaches the lamp (no hit) pays 1 − u.

## 7. Open points / not determined

* ctx+0x60 (continuation tmax = +0x60 − +0x58): writer not found [I].
* Whether the scene intersector (vfunc +0x14 of `[[ctx+0x38]+0xb8]`, 0x5e3f93) clips at +0x48/+0x50:
  assumed, not traced.
* Flags 0x10048 (if that is the ball's mat+0x324): bit 8 is set, and the decode then gives the ball's
  medium filter = (1,1,1) (0x5e41a6), not +0x328. If the debugger shows the ball's interior colour being
  multiplied, either 0x10048 is not the +0x324 word at run time or the colour comes from another site.
  Needs a read of `[edi+0x324]` at 0x5e418e for the ball.
* The lightning mesh's material (ior, flags) and the per-sample medium pointer were not read; §6 (a)/(b)
  are conditional on them.
* 0x594130 (miss path, fog shadow), 0x5e7ce0/0x5e8610/0x5e9f20 (volume media) and the 0x8000 blend
  were not decoded in detail.

## Debugger check (added after the static decode)

workdata/disklight.sh now prints SHADOWBUILD lines: the shaded ray's ctx+0x128 / +0x12c at the shadow
builder 0x5e7070. thelight pixel (250, 329), first sample (camera ray, then the lightning group 0x2495988
(member 0x2496dd8, the mesh), the glass ball 0x1701208):

| shaded hit | ray | +0x128 | lamp shadow T, filter |
|---|---|---|---|
| lightning (-31.104402, 39.613123, 58.357752) | camera ray d0 | 0 | 0.644068, (.., 0.97208, 1) |
| ball entry (-31.093601, 39.612102, 58.339062) | lightning's transmitted child | ball | 0.644056, (.., 0.83485, 0.86667) |
| ball exit (-30.354781, 39.542249, 57.060730) | ball's transmitted child | lightning group | 0 (blocked) |
| ball inner face (-31.297985, 40.662735, 56.738091) | reflection of the above | lightning group | 0.414823, (.., 0.81154, 0.86667) |
| ball inner face (-31.738976, 40.366971, 58.140684) | reflection of the above | lightning group | 1, (1, 1, 1) |

The lightning's material has ior 1 and flag 8 (white filter), so a stretch in its medium costs nothing; the
ball's medium is charged at the transparent hits where a stretch in the ball ends. Two models were tried
in the renderer and dropped: the shadow ray starting in the incoming ray's media list (thelight within 1
level 96.96 -> 95.68 %) and in the list with the hit object switched (-> 79.4 %). The ball-entry row (medium
already the ball while the outer face's own evidence elsewhere, lightpx thelight 150 107, has T 1 and a
white filter) is not explained yet.
