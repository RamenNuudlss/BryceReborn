# Volume materials: flags 0x100 / 0x200 / 0x400 (static analysis of Bryce 3D.exe)

Sources: `workdata/disasm/bryce.dis`, float constants read from the exe's data sections
(image base 0x400000), imports resolved from the PE import table:
0x63c0a8 = `CMath::exp2_`, 0x63c7e4 = `CMath::log2_`, 0x63c5d8 = `CMath::sqrt_`,
0x63c4bc = `CMath::sqrtinv_` (1/sqrt), 0x63c4c4 = `LREAL_INF`, 0x61fc00 → `MSVCRT _CIpow`
(x87 st1^st0). Tags: **[C]** confirmed from the instructions quoted, **[I]** inference.

## 0. Names used below

* `ctx` = ray/tracer context (`ecx`/`esi` in the tracer 0x5e3f40, `ebx` inside the marches).
  [C] +0x00 origin (3 f64), +0x18 direction, +0x40 t at entry of the object we are inside,
  +0x48 t at its exit, +0x58 segment length, +0x88 object hit by this ray (0 = none / sky),
  +0x128/+0x12c the object(s) the ray starts inside, +0x138 hit point, +0x150 and +0x168 normals
  (both overwritten by the 0x200 march, [I] shading / geometric normal), +0xc1 byte = shadow ray,
  +0xf0 ray depth (0x5e3e48: `mov edi,[ecx+0xf0]; inc edi; mov [esi+0xf0],edi` — child = parent+1),
  +0x228 f64 shadow transmittance, +0x230..0x238 f32 shadow filter colour, +0x21c..0x224 result colour.
* `mat` = C3dBaseMaterial in memory. `S` = shading sample filled by 0x5678a0 (copies material fields).
* Memory ↔ file offsets used here (0x5678a0 + docs + track names in br3.rs:1105-1109):

| S field | memory | file | meaning |
|---|---|---|---|
| S+0x00 | 0x324 | 268 | flags |
| S+0x04 (3×f32) | 0x178 | 300 | diffuse colour (texture-driven when the diffuse channel has a texture) |
| S+0x60 | 0x2a8 | 700 | transparency (channel 3) |
| S+0x78 | 0x2c4 | 740 | reflection (channel 4) |
| S+0x80 | 0x2e0 | 780 | bump (channel 5) |
| S+0x88 | 0x334 | 884 | refraction index |
| S+0x90 | 0x318 | 860 | density channel (7): base value c; after texture eval = min(1, 1 − v + c) |
| S+0x98 | 0x338 | 888 | **HTEdge** (Mat_eHTEdge) |
| S+0xa0 | 0x33c | 892 | HTSharp (fuzz exponent) |
| S+0xa8 | 0x340 | 896 | HTQuality |
| — | 0x328 | 872 | volume colour (Mat_eVolC); NOT copied into S |

  The density value: 0x562640 `fld [esi+0x318]; fld 1.0; fsub [v]; faddp; … min 1.0; fstp [edi+0x90]`
  (v = channel 12 slot's mixed value via 0x5613d0) [C]. So d = 1 − S+0x90 = max(0, v − c).
  Without textures (global flag 0x200 off, or material lacks 0x40) S+0x90 = c, so d = 1 − c. [C]

## 1. Dispatch (tracer 0x5e3f40) [C]

* 0x5e4133..0x5e4149: volume accumulators cleared: colour `[esp+0x64..0x6c]` = 0, A `[esp+0xa8]` = 0,
  additive byte `[esp+0x13]` = 0; filter `[esp+0x8c..0x94]` = (1,1,1), absorption `[esp+0x70]` = 1.0.
* 0x5e40de `mov eax,[esi+0x128]; …je 0x5e6eab`: the material path runs only when the ray starts
  inside an object. `ebx` = [esi+0x12c] or else [esi+0x128]; `edi` = [ebx+0x88c] (its material).
* Shadow rays: 0x5e4172 `and ecx,0x2080; … jne 0x5e45d6`: if the material has 0x2000 (additive) or
  0x80, the whole interior handling (filter, absorption and all three marches) is skipped.
* Interior filter colour (copied to [esp+0x8c..0x94] at 0x5e44e1): white with material flag 8
  (0x5e41a6), else **mem 0x328 = file 872** (0x5e41db), optionally pulled to white by flag 0x4000
  (f = min(1, 0.03·L²), L = ctx+0x58: filter = c + (1 − c)(1 − f)) and flag 0x8000 (height in the
  object's bbox). Absorption (0x5e43ea..0x5e44df) uses ior = mem 0x334, but is forced to 1 when any of
  flags 2, 4, 0x100, 0x200, 0x400 is set (`fstp st0; fld 1.0`) → volumes get absorption 1.
* Calls, all `thiscall(ecx = ctx)` with args (object, material, &colour f32[3] = [esp+0x64],
  &A f64 = [esp+0xa8]); each is followed by `[esp+0x13] = (mat+0x324 & 0x2000) != 0`:
  ```
  005e4503  and ecx, 0x100  … 005e452e  call 0x5e7ce0
  005e454f  and ecx, 0x200  … 005e4573  call 0x5e8610
  005e4592  and eax, 0x400  … 005e45b5  call 0x5e9f20
  ```
  The tests are independent `if`s (not else-if); with two bits set both run and the second
  overwrites the outputs. No sample scene sets two of them.
* Hitting the *surface* of a volume object (0x5e480a..0x5e4850: flags 0x100/0x200/0x400 →
  `je 0x5e6abc`): no shading; a continuation ray is spawned from the hit point along the same
  direction (0x5e3ce0), the object is pushed on the "inside" list (0x5e23e0/0x5e24f0 on 0x637a18,
  `inc [obj+0x890]`), traced recursively (0x5e3f40), and that child ray runs the march.

### Composition by the caller [C]
Inputs: C = volume colour output (premultiplied), A = volume alpha, additive = flag 0x2000.
* Camera ray, no further hit (sky, 0x5e46e2): if A ≠ 0: additive → R = sky + A·C (0x5e4777),
  else R = sky + A·(C − sky) (0x5e470d..0x5e4757 via 0x5686f0 / 0x597860 scale / 0x597510 add).
  Before that, `ctx+0xd8..0xe0` ×= absorption and × filter (0x5e467d..0x5e46dc; meaning of +0xd8 open).
* Camera ray hitting a surface inside (0x5e69c9) and entering a volume surface (0x5e6daa):
  same lerp / additive on the shaded colour.
* Shadow ray (0x5e536c): if A ≠ 0: `ctx+0x228 ×= (1 − A)`; `ctx+0x230..0x238 ×= C`. On shadow rays
  every march returns C = (1,1,1), so only T·(1 − A) matters. (0x5e45ef also multiplies
  ctx+0x228 by the absorption and the filter colour into ctx+0x230: the volume's file-872 colour
  **tints light that passes through it**, unless flag 8.)

## 2. Common skeleton (identical in all three, offsets from 0x5e8610)

```
s     = mem 0x340 (file 896)
e     = (−1e-10 < s < 1e-10) ? −10 : log2(s)·0.3010299956639812     ; 0x62c868, 0x62ca58, 0x62ca60
step  = 0.001 − 0.999·(−1)·2^(e·11.541560327111707)                    ; 0x62ca68, 0x62ca70 = −0.999, 0x62ca10
      = 0.001 + 0.999·s^3.474417…
if ctx.depth(+0xf0) > 1: step *= depth                                  ; 0x5e868b `cmp eax,1; jbe`
fuzz  = mem 0x33c (file 892)
K     = step·k      (k = 20 for 0x100, 40 for 0x200, 10 for 0x400)
P0w   = ctx.o + ctx.d·ctx.t_entry(+0x40)
P1w   = ctx.hit(+0x138)            if ctx.hitobj(+0x88) != 0
      = ctx.o + ctx.d·ctx.t_exit(+0x48) if t_exit != +inf
      = ctx.o − ctx.d·(−1e6)       otherwise                            ; 0x62ca80
Minv  = object world→local (0x604cb0 → 0x5c8a60 inverse, cached at obj+0x168+0x280, flag bit 4 in +0xf8)
L0,L1 = P0w·Minv, P1w·Minv  (0x5c8c00: row vector p·M + t)
D = L1 − L0; dist = |D|; u = D/dist
t = 0; Csum = 0; A = 0
if dist >= 0:
 while t <= dist and t < 200:                                          ; 0x62ca88
   Lp = L0 + u·t;  Pw = Lp transformed back to world (0x604cb0 matrix, 0x5c8c00)
   S  = sample(mat) (0x5678a0); if global [ctx+0x38]+4 → [0] & 0x200 and mat flag 0x40:
        evaluate texture channels at Pw (0x561a30, normal = −ctx.d)
   d  = 1 − S+0x90
   if d > 0:
      w = object.vfunc[0x164](Pw)          ; sphere: 1 − |p| (0x59c2e0)
      α = d·(1 − 2^(−((2^(6·(1 − S+0x98)·log2e)) + 5)·w·log2e))
        = d·(1 − exp(−(e^{6·(1 − edge)} + 5)·w))     edge = S+0x98 = file 888
      if α <= 0: α = 0
      else:
        if t >= 100: α *= 1 − (t − 100)·0.01                          ; 0x62ca00, 0x62caa8
        if fuzz != 1: α = pow(α, fuzz); if α > 1: α = 1
   else α = 0
   (routine-specific: colour col and per-step opacity a)
   if a > 0:
      k = a·(1 − A); Csum += col·k; A += k
      if A > 0.999: A = 1; break                                       ; 0x62cab0
   if t + step > dist: step = dist − t; if step == 0: break; K = step·k
   t += step
clamp Csum and A to ≤ 1
shadow ray (ctx+0xc1 == 1): out colour = (1,1,1), out A = A
else:                        out colour = Csum (f32), out A = A
```
Constants: 6.0 (0x62ca90), log2e 1.4426950408889634 (0x62ca98), −5.0 (0x62caa0, subtracted → +5),
1.0 (0x62c998), 0.0 (0x62c9a8).

## 3. 0x5e7ce0 (flag 0x100) — for reference [C]
* a = 1 − (1 − α)^(20·step) (0x62ca78 = 20; `fld 1; fsub α; fld [K]; call _CIpow; fsubr 1`).
* col = S+0x04..0x0c = diffuse colour (mem 0x178, file 300, texture-driven) — `fld dword [esp+0x1dc]`
  with S at esp+0x1d8.
* **Port discrepancy 1 (exp term):** 0x5e8329 `fld 1.0; sub esp,8; fsub qword [esp+0x278]` reads
  S+0x98 (S at 0x1d8, +8 for the `sub esp`), not S+0x90. So the inner term is e^{6·(1 − HTEdge)},
  file 888, a constant. render.rs `trace_volume_exact` uses `(6.0 * d).exp()`. With HTEdge = 1
  (clouds, discogateway, dockworld4, asteroidcloud 0.932, fire balls) Bryce's opacity is
  d·(1 − e^{−6w}), much softer at the rim than the port's e^{6d}+5 — a strong candidate for
  "clouds' blobs come out finer than Bryce's".
* **Port discrepancy 2 (colour):** Bryce uses S+4 (file 300 / diffuse texture); br3.rs:667 uses
  file 872 when non-black. File 872 is the interior filter (§1), not the emitted colour.
* **Port discrepancy 3:** step ×= ray depth when depth > 1 (ported since). d is not clamped to 1 in
  Bryce (port clamps; only matters when v > 1 + c).

## 4. 0x5e8610 (flag 0x200): lit volume, normal from the density gradient [C]

Differences from §2/§3, in order:
* K = 40·step (0x5e86dc `fmul [0x62cab8]` = 40.0; re-armed at 0x5e9ddb).
* Shadow ray: col = S+4 (0x5e8dda..0x5e8df7) then the shared accumulation; output white + A.
* Camera ray (0x5e8dfc..0x5e9d0b), always (also when α = 0; harmless since a = 0 then):
  1. Three extra samples at Lp − 0.001·x̂, Lp − 0.001·ŷ, Lp − 0.001·ẑ (local units; 0x5e8e11,
     0x5e91c7, 0x5e956b `fsub [0x62ca10]`), each: world point, own S2 (0x5678a0 at esp+0x420),
     textures (0x561a30), d_i = 1 − S2+0x90, w_i = vfunc 0x164 at that world point,
     α_i as in §2 (edge read from the first S, `fsub [esp+0x3c8]` = S+0x98; same value), fade, fuzz,
     clamp; g_i = α_i − α (0x5e9198 `fsub [esp+0x18]`).
  2. G = (g_x, g_y, g_z) · sqrtinv(|G|²) (0x5e990a), then N = normalize(Minv ⋅ G) with 0x5c8ba0
     (column multiply by the cached inverse = row-vector G·Minvᵀ, the normal transform), normalised
     again (0x5e99dd). G ≈ −0.001∇α, so N points from dense to thin (outward). [C] for the
     arithmetic, [I] for the interpretation.
  3. Save ctx+0x138/+0x150/+0x168; set ctx+0x168 = ctx+0x150 = N, ctx+0x138 = Pw.
     Set S+0x60 = 0 (transparency), S+0x78 = 0 (reflection), S+0x80 = 0 (bump), S+0x88 = 1.0 (ior)
     (0x5e9baf..0x5e9bfc). Call `[[mat+0x164]]+4` = **0x5e2680, the light loop** (mat+0x164 =
     0x6379ac set at 0x55e8c8; vtable 0x62c8f8 = {0x5e2650, 0x5e2680, 0x5e32f0, 0x5e3480, 0x5e3630})
     with (ctx, &S, &out f32[3]). Restore ctx fields.
  4. col = light-loop output (full surface shading: per-light N·L diffuse, specular, ambient, sky
     fill, and **shadow rays via 0x5e7070** at 0x5e2b62 when shadows are on, light flag 0x800 clear,
     S flag 0x20 clear). With S+0x60 = 0 the light loop's back-lighting branch (0x5e2ac1, needs
     transparency > 0) is off, so sample points facing away from a light get none of it. ctx+0x88
     (hit object) is NOT cleared, unlike 0x5e9f20.
  5. a = 1 − (1 − α)^(40·step); accumulation, termination, outputs as §2.

## 5. 0x5e9f20 (flag 0x400): light-scattering volume (visible light beams) [C]

* Shadow ray: returns colour (1,1,1), A = 0 immediately (0x5e9f2f..0x5e9f60). These volumes never
  shadow (and all sample uses also carry 0x2000, which skips them on shadow rays anyway).
* K = 10·step (0x62cac0 = 10.0, at 0x5ea021 and 0x5eab35).
* Per sample, after α (§2): col = S+4 (diffuse, 3 doubles at esp+0xc0/0xe8/0x50), Lsum = 0.
  If α > 0, for each light in [[ctx+0x38]+0x14]+0x10 (count at +0xb4):
  1. skip unless light flags (mem 0x87c = record 0x110) & 0x100;
  2. `light.vfunc[0x1b4]([ctx+0x38]+0xc0, &Pw, &lc f32[3], &I f64)` — same call the light loop makes
     at 0x5e28b3; skip if |I| < 0.0001 (0x62c9e8);
  3. k = 0.02 if `vfunc[0xc]()` == 'sunl' (0x73756e6c) else 0.09
     (0x3f947ae147ae147b, 0x3fb70a3d70a3d70a);
  4. unless flag 0x400: r = |0x56e600(light) − Pw| + 1 (`fsub [0x62ca50]` = −1); with flag
     0x80000000 r = r²; I /= r;
  5. unless flag 0x800: save ctx+0x138 and ctx+0x88, set ctx+0x138 = Pw, ctx+0x88 = 0, call
     **0x5e7070(ctx; light, index, &filter f32[3], &T f64)** (the shadow-ray tracer), restore;
     lc ×= filter, I ×= T. No global-shadow / shadow-intensity checks here (the light loop has them
     at 0x5e2af6..0x5e2b44).
  6. col ×= lc (component-wise, **cumulative over lights**: a product, not a sum);
  7. Lsum = min(1, Lsum + k·I·α).
  No N·L (isotropic), no ambient.
* a = 1 − (1 − Lsum)^(10·step) (0x5eaa81..0x5eaa97): opacity comes from received light, so
  unlit parts of the volume are invisible. Accumulation and outputs as §2.

## 6. Shadow rays: volumes and the flag-8 path at 0x5e4ddc [C]

* Inside a volume: §1 (0x2080 skip; 0x100 / 0x200 march with 20 / 40, 0x400 → A = 0), then
  0x5e536c: T ×= (1 − A). Leaving to the sky: T ×= absorption (1 for volumes) and filter ×= file 872
  colour (white with flag 8).
* Shadow ray hitting a surface (0x5e4da3..0x5e514a), S at esp+0x118:
  - S flag 0x80 → ignore the hit (0x5e4db0 → 0x5e514a, continue through);
  - `[[mat+0x164]]+8` = 0x5e32f0 (ctx, &S, &c f32[3] at esp+0x78, &T f64 at esp+0xb8);
  - **0x5e4ddc**: if S flag 8: c = c + T·(1 − c) (0x5e4dea..0x5e4e74: 0x5686f0 builds 1 − c,
    0x597860 scales by T, 0x597510 adds c). Material flag 8 also forces S+0x88 = 1 (no refraction)
    and S+0xc0 = S+0xd0 = 0 (no Fresnel terms) at 0x5e4d61. Not volume-specific: it is the
    "transparent without tint" handling of surfaces;
  - S flag 0x2000 → special handling via object vfunc 0x168; S flag 2 → T from the alternative
    branch 0x5e4ec0..0x5e4fd7 (1 − (1 − T′)(1 − transparency));
  - T ×= interior absorption [esp+0x70], c ×= interior filter [esp+0x8c] (0x5e4fe2..0x5e5019);
  - T == 0 → opaque (result 0); else ctx+0x228 ×= T, ctx+0x230 ×= c; if depth ≥ 100 stop
    (0x5e5102 `cmp eax,0x64`) else continue the shadow ray (0x5e514a, 0x5e7890 / 0x5e3ce0).

## 7. Reuse map for the porter

| part | 0x100 (0x5e7ce0) | 0x200 (0x5e8610) | 0x400 (0x5e9f20) |
|---|---|---|---|
| step, entry/exit, 200/100 limits, α, fuzz | shared | shared | shared |
| per-step exponent | 20·step | 40·step | 10·step |
| per-step opacity from | α | α | Lsum = Σ k·I·α (k 0.02 sun / 0.09 other) |
| colour | S diffuse (unlit) | light loop 0x5e2680 at the sample, N = ∇α | S diffuse × Π light colour × shadow filter |
| extra samples | — | 3 (finite differences, h = 0.001 local) | — |
| shadow rays from samples | no | yes (inside 0x5e2680) | yes, per light (0x5e7070) |
| on a shadow ray | white, A | white, A (40·step) | white, A = 0 |
| caller composite | lerp / add (0x2000) | same | same |

## 8. Sample scenes (parsed C3dBaseMaterial records; material belongs to the object that follows
its tracks — the pattern in these files is material, then Obj_e* tracks, then the object)

| scene | object | flags | 860 dens | 888 edge | 892 sharp | 896 qual |
|---|---|---|---|---|---|---|
| discogateway | Torus 1 | 0x000102fb (**0x200**) | 0.678 | 1.000 | 1.475 | 0.559 |
| lightcompleted | Spotlight 0007 (C3dConeLight) | 0x00002448 (**0x400**) | 0.847 | 0 | 1 | 0.492 |
| movingsmoker | Cone Light 2 (C3dConeLight) | 0x00002444 (**0x400**) | 0.290 | 0 | 0.540 | 0.450 |
| pendulum | Radial Light 2 (C3dSphereLight) | 0x00012404 (**0x400**) | 0.847 | 0 | 1 | 0.492 |
| skeletondream | Radial Light 2 (C3dSphereLight) | 0x00012400 (**0x400**) | 0.847 | 0 | 1 | 0.492 |
| vlx | Sphere 3 | 0x00002448 (**0x400**) | 0 | 0 | 0 | 0.288 |
| clouds | Sphere 2 | 0x000001e0 (0x100) | 0.492 | 1 | 3 | 0.200 |
| asteroidcloud | Sphere 1 | 0x00010140 (0x100) | 0.186 | 0.932 | 1 | 0.356 |
| dockworld4 | Sphere 0002, Sphere 0003 | 0x000101a0 (0x100) | 0.683 | 1 | 3 | 0.559 |
| pendulum | Cylinder 1 | 0x00010148 (0x100) | 0 | 0 | 1 | 0.750 |
| animatemat, animatematcompleted, materialscompleted, rendertut | fire ball | 0x00000140 (0x100) | 0.75–0.90 | 0.38–1 | 0.68–1.01 | 0.75 |

Object association is by record order (heuristic, [I]); flags and values are read directly.
Every 0x400 material also has 0x2000 (additive) and most belong to light objects: these are the
visible-light glows/beams. 88 scenes scanned (`workdata/scenes/*.br3`).

## Ported since
* The step times the ray's depth (discrepancy 3), and the Full Shading march (0x5e8610), whose per-step
  exponent is 40 and whose samples are lit like surface points.
* Every shape marches the same way, each in its own coordinates (gdb at 0x5e8034, real/vfc): meshes as they
  are; torus, cylinder, cone and infinite slab at twice our unit shapes; a terrain in its box of +-128.01 by
  +-32767.51 by +-128.01. The depth weight is 1 except in spheres and slabs. REBORN_OTHERVOL_FITTED.
* A shape without an inside (vtable +0x17c gives 0: planes, disks, squares, terrains without sides or lids) is
  gone through unchanged, by light too (0x5e6b20 .. 0x5e6b3a), and the ray stays in the volume it was in
  (real/ve1, ve2: the open skull standing in the sea).
* An open mesh answers "closed": a ray that finds no far side marches to the limit of 200 units (real/vfc: its
  segment is 478927 long). REBORN_VOLOPENMESH0.
* A light's ray that has met a volume loses its limit (0x5e4823 .. 0x5e6ac0 passes [0x63c4c4]), so what stands
  behind the light shades too (real/vfd, va6). REBORN_VOLLIGHTLIMIT. Not the lights' own bodies: the shadow ray's
  list leaves out class 'lght' (0x5e74e7..0x5e7500), pendulum and skeletondream.

## Open
* ctx+0xd8..0xe0 (multiplied by absorption and filter in the sky case).
* The light vfunc 0x1b4 per class (cone shape, gels) — shared with the light loop, see
  "Light objects" in docs.
* Whether the sun's 0x87c has 0x400 (no falloff) in the 0x400 march.
