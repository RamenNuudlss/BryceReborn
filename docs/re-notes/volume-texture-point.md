# Volume march: the point handed to the texture evaluator (static analysis of Bryce 3D.exe)

Sources: `workdata/disasm/bryce.dis` (image base 0x400000), constants read with `workdata/rdconst.py`,
scene records parsed from `workdata/scenes/asteroidcloud.br3`, and one debugger read supplied with
the task (texture wrapper 0x5b10c0 entry, cloud march of one ray). Tags: **[C]** confirmed by the
instructions quoted (or by the numeric check in section 4), **[I]** inference.

Result in one line: for mapping mode 1 the volume march gives the texture the **world** sample point,
mapped exactly as a surface hit is: `tp = (Pw · R(q)) ∘ (0.5·s) + offset` (row vector times matrix).
No object matrix, no local point, no extra factor. The debugger values are reproduced to 3e-5 by the
placement with scale 0.51 (isotropic) and quaternion (0.703233, 0.073913, 0.703233, 0.073913), and only
with the row-vector reading of the rotation, i.e. `R(q)ᵀ·Pw` in column-vector terms. The port applies
`R(q)·Pw` (the inverse rotation); that is the mismatch found.

## 1. Call chain

```
0x5e3f40 tracer ── 0x5e452e ──> 0x5e7ce0 (flag 0x100)   [0x5e8610 / 0x5e9f20 use the same sequence]
  per march sample (loop head 0x5e8049):
  0x5e805a..0x5e80a5   Lp = L0 + u·t                      (object-local, 3 f64 at esp+0x90)
  0x5e80ac  call 0x604cb0   ecx = obj+0x168 -> local->world matrix (cached at obj+0x168+0x220)
  0x5e80b3  call 0x5c8c00   Pw = Lp·M + T                 (world, 3 f64 at esp+0x58)
  0x5e80c2  call 0x5678a0   S = material sample (esp+0x1d8)
  0x5e80c7..0x5e80f8        only if global [[ctx+0x38]+4][0] & 0x200 and mat+0x324 & 0x40
  0x5e80fe..0x5e82e0        build hit record R at esp+0xd0 (section 2)
  0x5e82eb  call 0x561a30   thiscall(mat; R, &S, [ctx+0x38]+0xc0)
      0x561a52..0x561a5f    mat+0x380 = R.y / [arg3+0x20]            (world height fraction)
      0x561a92..0x561b4e    for each entry i of the unique-texture list [mat+0x378]:
        0x561aa9  call 0x55f440   thiscall(mat; R, &buf, tex_i)      mapping, dispatch 0x55f6fe on tex+0x160
        0x561abe  call [vtbl+0x8c] = 0x5b10c0   thiscall(tex_i; &buf, R+0x30), `ret 8` (0x5b1333)
        0x561ac4..0x561b35  cache colour (buf+0x50, 3 dwords), value (buf+0x60 f64), 3 f64 (buf+0x68)
                            into list entry i (+0x144, +0x150, +0x158; entry stride 0x30)
      0x561b54..            channels read the cached entries (0x561110 colours, 0x5613d0 values);
      0x562631..0x562669    density: 0x5613d0(mat+0x308, channel 0xc) -> S+0x90 = min(1, 1 − v + mat+0x318)
```
All [C]. The sample is not routed through 0x561540 or 0x5626d0: the march calls 0x561a30 directly, and
0x55f440 has a single call site (0x561aa9).

The other marches use the same sequence with the same record layout: 0x5e8a57 / 0x5e8a5e / 0x5e8a6d /
0x5e8ca9 in 0x5e8610 (record at esp+0x230: +0 from esp+0x80 = world, +0x18 from esp+0x98 = local,
−dir at +0x30) [C], and 0x5ea5a5 in 0x5e9f20 [C for the call, I for the field-by-field identity]. The three
finite-difference samples of 0x5e8610 call 0x561a30 at 0x5e9088, 0x5e942c, 0x5e97d0.

## 2. What the march fills in

### Hit record R (arg 1 of 0x561a30 and of 0x55f440), 0x5e7ce0, base esp+0xd0
(offsets below are relative to R; the stores between 0x5e820f and 0x5e82e0 are shifted by the pushes)

| R+ | source | meaning |
|---|---|---|
| 0x00 (3 f64) | esp+0x58..0x6c, the output of 0x5c8c00 at 0x5e80b3 (0x5e8105..0x5e8144) | **world** sample point Pw [C] |
| 0x18 (3 f64) | esp+0x90..0xa4 (0x5e8156..0x5e81aa) | object-**local** sample point Lp = L0 + u·t [C] |
| 0x30 (3 f64) | `fld [ebx+0x18]; fchs` ... (0x5e8102..0x5e8148) | −ray direction (stands in for the normal) [C] |
| 0x48 (f64) | esp+0x30 (0x5e81b1..0x5e81d8) | t, the march distance in local units [C] |
| 0x50..0x8f | zero (0x5e8230..0x5e82b4) | (u, v) and the parametric tangents: all 0 [C] |
| 0x90 | `[ebp+8]` (0x5e81c7, 0x5e81e6) | the volume object [C] |
| 0x94 | 0 (0x5e82e0) | override object (0x55f518 uses it when non-zero) [C] |
| 0x98 (3 f64) | 0x5e815d, 0x5e81fa..0x5e8226 | −ray direction again [C] |

0x55f440 reads R+0 for mode 1 (0x55f963 `mov ecx,[esp+0x1e8]`, the R pointer itself) and R+0x18 for
mode 0 (0x55f515 `lea ecx,[eax+0x18]` -> esp+0x5c, used at 0x55f835). So inside a volume mode 0 sees the
local point and mode 1 the world point, exactly as on a surface. [C]

Pw is rebuilt from Lp with the object's world matrix (0x604cb0, 0x5c8c00), so it equals the ray point
o + d·t_world up to rounding; the local detour only fixes the sample spacing (equal steps in local units).

### First argument of the evaluator (the buffer 0x55f440 fills; esp+0x30 in 0x561a30)

| buf+ | written at | meaning |
|---|---|---|
| 0x00 (byte) | 0x561a70 `mov byte [esp+0x30],1` | flag, always 1 here [C] |
| 0x01 (byte) | 0x55f4c7 | texture flag bit 0 (tex+0x164 & 1) [C] |
| 0x08 (3 f64) | 0x55f96a..0x55f976 (mode 1), 0x55f831..0x55f841 (mode 0) | **texture-space point** [C] |
| 0x20 (3 f64), 0x38 (3 f64) | zeroed 0x55f450..0x55f4af; set only by the parametric / picture paths | tangent vectors, 0 for mode 1 procedural [C] |
| 0x50 (3 dwords) | by the evaluator; read at 0x561ac4..0x561ae5 | result colour [C] |
| 0x60 (f64) | read at 0x561ae8 | result value [C] |
| 0x68 (3 f64) | read at 0x561af6..0x561b35 | result vector ([I] bump / gradient) |

Second argument = R+0x30 (0x561a89 `add edx,0x30`): −direction, then R+0x48 = t, R+0x50/0x58 = 0. This
is what docs/br3-format.md "Texture per-hit globals" calls the normal, so inside a volume
g358 = 1 − |d.y|, g388 = clamp(−2·d.x, 0, 1), g500 = tp.y. [C from the offsets, I for reuse of that decode]

0x5b10c0 takes two arguments (`ret 8` at 0x5b1333 and 0x5b1373). The "argument 5" of the debugger read
is not an argument: at entry [esp+0x14] is the word at esp+8 of 0x561a30's frame, which that routine
never writes, i.e. stack residue. [C for the count, I for what the residue is] If the six doubles seen
there were (−4.19906, 3.99459, 4.50552, −0.70495, 0.20426, 0.67926) rather than origin and −direction, the
pointer is R itself (world point, then the local point; the local point of this ray's first sample is
close to −direction in x and z).

## 3. The formula

Mode 1 (0x55f893..0x55f976), all [C]:

```
M = I (3 rows + translation row, 12 f64 at esp+0x7c)                  0x55f56f..0x55f669
if tex+0x1b0 (quaternion w) != 0:                                      0x55f893..0x55f8a4, 0.0 at 0x629640
    Q = matrix of the quaternion at tex+0x198 (0x5c9360);  M = M·Q (0x5c8380 -> 0x6200c5)
k = (tex+0x168, +0x170, +0x178) · 0.5                                  0x55f8d9..0x55f903, 0.5 at 0x629648
column j of M *= k_j              (0x5c8e20: [0],[0x18],[0x30] *= kx; [8],[0x20],[0x38] *= ky; ...)
translation row += (tex+0x180, +0x188, +0x190)                        0x5c8e80
buf+8 = R+0 · M + translation     (0x5c8c00: out_j = Σ_i p_i·M[i][j] + T_j)
```
The stored scale is used as it is for procedural textures: the 17·s − (−1) / 1 − s conversion at
0x55f68b..0x55f6eb (17.0 at 0x629670, −1.0 at 0x629678, 1.0 at 0x629660) runs only when the class id
(vtbl+0xc) is 'pctx' (0x55f4de, 0x55f674). Picture textures also get y negated and the tangents set
(0x55f986..0x55f9bd).

Quaternion matrix (0x5c9360, q = (x, y, z, w) at +0, +8, +0x10, +0x18; 1.0 at 0x62c568), rows as stored:
```
Q[0] = (1 − 2yy − 2zz,  2xy − 2wz,      2xz + 2wy)        [ecx+0], [ecx+8], [ecx+0x10]
Q[1] = (2xy + 2wz,      1 − 2xx − 2zz,  2yz − 2wx)        [ecx+0x18], [ecx+0x20], [ecx+0x28]
Q[2] = (2xz − 2wy,      2yz + 2wx,      1 − 2xx − 2yy)    [ecx+0x30], [ecx+0x38], [ecx+0x40]
```
This is the ordinary rotation matrix R(q) of the column-vector convention, and 0x5c8c00 multiplies a
**row** vector by it. So

```
tp_j = 0.5·s_j · Σ_i Pw_i · R(q)[i][j] + off_j        i.e.   tp = diag(0.5·s) · R(q)ᵀ · Pw + off
```
The rotation comes first, then the per-axis scale (in the rotated frame), then the offset. Nothing of the
object enters (no matrix, no bounding box, no 1/20.48).

Mode 0 (0x55f705..0x55f841) builds the same matrix with k = s / (local bounding-box extent) (box from
object vfunc 0x184, zero extents count as 1) and applies it to R+0x18, the local point: the same
row-vector rule, so the same transposed rotation. [C]

March geometry needed to place the samples (docs/re-notes/volume-marches.md section 2, re-checked here):
sample n is at Lp = L0 + u·(n·step), L0 = local entry point, u = local unit direction, with
step = 0.001 + 0.999·2^(log2(q)·0.3010299956639812·11.541560327111707), q = mat+0x340, times the ray depth
when ctx+0xf0 > 1 (0x5e7d59..0x5e7d83). The first sample is at t = 0, the entry point itself. [C]

## 4. Numeric check

Ray o = (−4.19906, 3.99459, 4.50552), d = (0.72046, 0.12353, −0.68240); ellipsoid centre (0.234, 3.109,
0.234), half-axes (6.2885, 4.3355, 6.2885). o is on the ellipsoid (local (−0.70495, 0.20426, 0.67926),
length 1.00003): this is the continuation ray spawned at the entry hit, and (4.131, 5.423, −3.385) is the
exit (t = 11.5622). Debugger: T0 = (1.33557, −0.75750, −1.07074), T1 = (1.30638, −0.76944, −1.03798).

Texture records in the scene (file 0x114 scale, 0x12c offset, 0x144 quaternion):
A: s = (0.51, 0.51, 0.51), off 0, q = (0.7032332, 0.0739128, 0.7032332, 0.0739128) (records 99..119, 127..147);
B: s = (0.51, 0.55, 0.30), off 0, q = (−0.6908530, 0.0751915, −0.7153992, 0.0726116) (record 125);
C: s = 0.51, off (−0.44, 0, −0.74), q = (−0.3645576, 0.1938275, −0.2632160, 0.8719209) (record 151).

For each candidate, tp(o) at t = 0, then the best t and step h along the ray (least squares):

| placement | rotation | tp at o | residual of T0 | step h (world) | residual of T1 − T0 |
|---|---|---|---|---|---|
| **A** | **R(q)ᵀ·p (Bryce, row vector)** | (1.33558, −0.75749, −1.07076) | **2.7e-5** (t = 0.0001) | **0.178328** | **8.2e-6** |
| A | R(q)·p (what the port does) | (1.14891, −1.21898, −0.83558) | 0.471 | 0.1706 | 0.0132 |
| B | R(q)ᵀ·p | (0.94883, −1.33211, −0.61075) | 0.625 | 0.1956 | 0.0192 |
| B | R(q)·p | (1.18558, −0.84356, −0.71723) | 0.239 | 0.1969 | 0.0150 |
| C | R(q)ᵀ·p | (−2.06129, −0.58107, −0.00659) | 3.03 | — | 0.0366 |
| C | R(q)·p | (−0.34951, 1.86270, −0.57788) | 1.75 | — | 0.0410 |

Only A with the transposed rotation fits; both the point and the step direction agree to the five
printed decimals. With it, A = 0.255·[[0, 0.20791, 0.97815], [0, −0.97815, 0.20791], [1, 0, 0]].

Step: h = 0.178328 world units, i.e. 0.178328·|d / half-axes| = 0.178328·0.160354 = **0.0285955 local
units**. The formula with q = file 896 = 0.35593218 gives 0.0285966 (0.178335 world). So the step is the
plain one, not multiplied by the ray depth (ctx+0xf0 <= 1 on this ray [I]), and it is twice the port's
0.01424 (0.089 world).

A sweep of 192 combinations (quaternion A / B / C / identity, scale 0.51 or (0.51, 0.55, 0.30), offset 0
or C's, R or Rᵀ, input = world point / unit-sphere local / half-size local, factor 0.5 or 1) has this one
as its only fit (summed residual 1e-5); the next best is 0.216 (quaternion B, scale 0.51, R(q)·p, world),
and every local-point input is worse than 0.4.

## 5. What the port should change

For a volume object with world matrix M (world = M·local + t) and a mode-1 texture, the `TexSpace`
applied to the **world** sample point is

```
A = diag(0.5·s) · R(q)ᵀ        b = offset            (M and t do not appear)
```
with R(q) the standard matrix of section 3 and s the stored scale (procedural textures).

1. `TexSpace::for_object` builds `rot = DMat3::from_cols(r[0], r[1], r[2])` from `Mapping::rotation()`,
   whose `r[j]` is column j of Bryce's Q. That matrix is R(q) and `a·p` is R(q)·p. Bryce computes
   p·Q = R(q)ᵀ·p, so `rot` has to be transposed (`from_cols(..).transpose()`, i.e. rows = r[j]). This is
   not volume-specific: mode 0 uses the same row-vector product (0x55f841), and the other modes share
   the matrix build. Identity quaternions (most scenes) are unaffected, which is why it went unnoticed;
   asteroidcloud's 171.5° turn is not symmetric enough to hide it.
2. Keep the world point for mode 1 in volumes (what `march_exact` passes now). The `REBORN_VOLLOCAL`
   block in `place_textures` ("world-space modes see local points") contradicts 0x55f963 and should go;
   only mode 0 (and 2, 9) see the local point, through R+0x18.
3. The normal passed with a volume sample is −ray direction, not +Y (`value_at(&v.density_tex, p, Vec3::Y)`):
   it feeds g358 / g388 (section 2).
4. Sample spacing: Bryce's step on this ray is 0.0285955 in the [-1, 1] local frame (0.1783 world). If the
   port really steps 0.01424 in the unit-sphere frame it takes twice as many samples as Bryce, which
   changes the accumulated opacity (a = 1 − (1 − α)^(20·step) per step is step-consistent only for
   constant α). Check `ex.quality` (should be 0.35593) and that the depth passed for this continuation
   ray is not what halves it.
5. Which texture drives the density: by the file it is record 125 (placement B), by the debugger read
   every texture evaluated got placement-A coordinates. See open point 1 before changing anything here.

## 6. Open points

1. **The density texture's placement at run time.** The material's 13 channel blocks point at records
   99..119 (placement A) and 125 (Metal and HTDens, placement B). The list at mat+0x378 is built by
   0x567ad0 (0x566266..0x566282) and merges textures that the comparison vtbl+0x94 = 0x5b24e0 calls equal:
   same class, mode, flags, scale, offset (0x5c4690: tex+0x160..0x190) and 0x440 bytes from tex+0x1d0. From
   the file that gives 5 entries (99, 101, 105, 111, 125), and 125 would be mapped with B: first sample
   (0.94883, −1.33211, −0.61075), step (−0.03265, 0.00103, 0.01861). The debugger read reports 7 objects, all
   with the A point. Either the read printed one point for all, or the run-time list differs from the
   file (the scene is animated: scalar tracks have keys at 0, 2.12 and 4.84 s, the channel tracks carry
   four blocks, block 0 = record 125, blocks 1..3 = record 151). Read that settles it: break at 0x561abe
   during one march sample and print for every hit `ecx`, `*(int*)(ecx+0x160)`, 3 f64 at ecx+0x168,
   3 f64 at ecx+0x180, 4 f64 at ecx+0x198 and 3 f64 at `*(int*)$esp + 8`; then at 0x56263b print
   `*(int*)(*(int*)(esi+0x378) + 4 + 12*12)` (the list entry the density reads) and `[esp+0x20]` after
   the call (v).
2. **Cross-fade set mat+0x374.** 0x561b54..: when mat+0x374 is non-null each channel k is blended with a
   second block ([mat+0x374] + 0x2c·k, list index 10 + k) by the factor f64 at [mat+0x374]+0x1c0+8k
   (0x561b66, 0x561bd3 `push 0xa`, 0x568730). The second set is registered at 0x5662a6..0x566339 with index
   k + 10, which overlaps the first set's indices 10..12 (bump, metallic, density). If it is live at time
   0, the density channel may read another texture's cached value. Read: at 0x561b54 print
   `*(int*)(esi+0x374)` and, when non-zero, 13 f64 at that pointer + 0x1c0.
3. **Rotation ignored by the merge** [C, effect I]: 0x5c4690 does not compare the quaternion (tex+0x198).
   Two textures of one material that differ only in rotation share one list entry and are both
   evaluated with the first one's rotation. Not triggered by the file state of this scene; worth a scan
   of the sample scenes before porting.
4. **Ray depth of the march ray.** The step fits depth <= 1. Read `*(int*)(ebx+0xf0)` at 0x5e7d59 for this
   ray; a continuation ray was expected to be depth 2 by the vlx read in render.rs.
5. **The transposed rotation in modes other than 1** is static only (same matrix, same 0x5c8c00). A read
   of buf+8 at 0x5b10c0 on a surface with a rotated mode-0 or mode-2 texture would confirm it.
6. **"Argument 5"**: print 6 f64 at `*(int*)($esp+0x14)` and compare with R (`*(int*)($esp+8) − 0x30`) to
   see whether it is the hit record or residue; it has no effect on the evaluator.
