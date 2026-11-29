# Mapping modes 4, 7 and 8 of the material mapping routine 0x55f440

Static decode of `Bryce 3D.exe` (image base 0x400000) from `workdata/disasm/bryce.dis`. Constants were
read from the image with `workdata/rdconst.py`; imported symbols were resolved from the import table
and their data read from `Axiom.dll`. Nothing was run. **[C]** = read from instructions or constants,
**[I]** = inferred.

Summary:

| mode | entry | point handed to the texture | name [I] |
|---|---|---|---|
| 4 | 0x55fe4b | q = P·R·diag(0.5·f) + O, then (q.x, q.z, 1) | World Top |
| 7 | 0x560593 | (u, v, 1)·R·diag(f) + O with (u, v) the spherical angles of the hit normal, z := 1 | Reflection Map (it is a normal-indexed sphere map: no ray direction is used) |
| 8 | 0x560847 | (r1, r2, 1)·R·diag(f) + O with r1, r2 two noise-type-9 values of 10 × object-local point, z := 1 | Random |

The jump table order equals the user guide's list order (0 Object Space .. 10 Object Front) [I]; what
4, 7 and 8 compute fits those names.

## 0. Common frame of 0x55f440 (needed by all three)

Call site: the material shader, 0x561aa9, `this` = material, pushes (hit, out, texture) [C 0x561a92..0x561aa9].
The shader sets `out[0] = 1` before the loop over textures (0x561a70), so tangents are always requested
there. After the call the texture's virtual evaluator (vtable +0x8c) is called with (out, hit+0x30)
[C 0x561aae..0x561abe].

Registers and frame slots inside 0x55f440 (after the four pushes; all [C]):

| what | where | set at |
|---|---|---|
| hit record pointer | [esp+0x1e8] | argument 1 |
| out structure | ebx | 0x55f449 |
| texture | ebp | 0x55f46d |
| U = out+0x20, V = out+0x38 | esi, edi | 0x55f46a, 0x55f475 |
| material (`this`) | [esp+0x6c] | 0x55f478 |
| flag bit 0 of tex+0x164 (0/1) | [esp+0x70], also written to out[1] | 0x55f4b2..0x55f4c7 |
| is-picture (class id from vtable+0xc == 'pctx' 0x70637478) | byte [esp+0x13] | 0x55f4ca..0x55f4e8 |
| frequency f.x, f.y, f.z | [esp+0x2c], [esp+0x34], [esp+0x3c] | 0x55f4d2..0x55f52a from tex+0x168/+0x170/+0x178 |
| pointer to object-local hit point (hit+0x18) | [esp+0x5c] | 0x55f515, 0x55f52e |
| object (hit+0x94, or hit+0x90 when that is null) | [esp+0x68] | 0x55f518..0x55f543 |
| object's local box (vtable+0x184) | [esp+0x64] | 0x55f54d..0x55f55d |
| object matrix from 0x604cb0(object+0x168) | [esp+0x60] | 0x55f553..0x55f566 |
| matrix M (3×3, row-major) + translation T | [esp+0x7c..0xc0], [esp+0xc4..0xd8] | 0x55f56f..0x55f669: identity, zero |

Field offsets, all [C]:

- Texture (in memory; file offset = memory − 0x54, as in `Mapping::parse`): +0x160 mode, +0x164 flags,
  +0x168 scale x/y/z, +0x180 offset x/y/z, +0x198 quaternion x, y, z, w (w at +0x1b0).
- Hit record: +0 world point, +0x18 object-local point, +0x30 normal (the same pointer the shader
  passes to the texture evaluator as its second argument, 0x561a86..0x561ab8), +0x90/+0x94 object.
- Out structure: +0 byte "tangents wanted" (input), +1 byte = flag bit 0, +8/+0x10/+0x18 point x/y/z,
  +0x20 U (3 f64), +0x38 V (3 f64). On entry the point, U and V are zeroed (0x55f450..0x55f4af).

Frequency (0x55f56a..0x55f6eb) [C]: only for pictures (`[esp+0x13] == 1`, `jne 0x55f6ef` skips
otherwise): flag bit 1 clear → f = 17·s − (−1) (0x629670 = 17.0, 0x629678 = −1.0); set → f = 1 − s
(0x629660 = 1.0). Procedural textures: f = s as stored. This is what `Mapping::freq` does.

Helpers [C]:

- 0x4128e0: 3×3 identity + zero translation into `this`.
- 0x5c9360: rotation matrix from the quaternion at the argument (tex+0x198).
- 0x5c8380: M := product of M and the argument (through 0x6200c5). M is the identity at that point in
  all three modes, so M = R whichever the order.
- 0x5c8e20(sx, sy, sz): multiplies column 0 of M (elements +0, +0x18, +0x30) by sx, column 1
  (+8, +0x20, +0x38) by sy, column 2 (+0x10, +0x28, +0x40) by sz: M := M·diag(s).
- 0x5c8e80(ox, oy, oz): T += o (elements +0x48, +0x50, +0x58).
- 0x5c8c00(in, out): out = in·M + T, row vector: out.x = in.x·M[0] + in.y·M[3] + in.z·M[6] + T.x and
  so on (0x5c8c11..0x5c8c69).

So every mode below builds `place(p) = p·R·diag(g) + O`, R applied only when the quaternion's w ≠ 0
(`fld [ebp+0x1b0]; fcomp 0.0; test ah,0x40; jne skip`), with g = 0.5·f in mode 4 and g = f in modes 7
and 8. `TexSpace::for_object` builds the same matrix as `diag(g) * rot` (column-vector form).

Common tail 0x55fe2c..0x55fe48 [C]: `if [esp+0x70] != 0 { 0x55f300(material, out) }`, then return.

0x55f300 (fold, flag bit 0) [C 0x55f300..0x55f436]; constants 0x629648 = 0.5, 0x629658 = −0.5,
0x629650 = 2.0, 0x629660 = 1.0, 0x629668 = 0.99; 0x61fba0 = `_ftol` (MSVCRT import 0x63cb88):

```
for c in (x: out+8 with U.x at out+0x20,  y: out+0x10 with V.y at out+0x40):
    t = c > 0 ? c − 2·trunc(0.5·c)                    ; 55f31b..55f330 / 55f36e..55f383
              : 2 − ((−c) − 2·trunc(−0.5·c))          ; 55f335..55f351 / 55f388..55f3a4
    if t > 1 { c = 2 − t ; negate U.x (for x) / V.y (for y) } else { c = t }   ; 55f3aa..55f3f9
    c = min(c, 0.99)                                  ; 55f3fc..55f42f
```

z is not touched. It is a triangle-wave fold of x and y into [0, 0.99].

What the procedural evaluator wrapper 0x5b10c0(texture, out, normal) does with the result (relevant to
all three modes, all [C]):

- 0x5b10c7..0x5b10f4: global 0x637358 = 1.0 − |normal.y| (0x62b6d8 = 1.0, 0x62b6a0 = 0.0).
- 0x5b10fa..0x5b1107: global 0x637500 = out point y (the "altitude" input of the texture). In modes 4,
  7 and 8 this is therefore the second texture-space coordinate (q.z·…, v, r2), not a world height.
- 0x5b110d..0x5b115b: global 0x637388 = clamp(2·normal.x, 0, 1).
- 0x5b1161..0x5b1235: if out[1] == 1 (flag bit 0) the three point coordinates are replaced by their
  absolute values before 0x5a8170 and the matching bump components (+0x388/+0x390/+0x398 of the
  evaluator block) are negated afterwards.
- 0x5b12cf..0x5b1369: when out[0] == 1: mode 0 or 1 → bump vector (out+0x68..) = the texture's
  gradient unchanged; every other mode → out+0x68.. = U·g.x + V·g.y (g.x at +0x388, g.y at +0x390).

## 1. Mode 4 (0x55fe4b..0x55ff88): World Top [I]

### Pseudo-code [C]

```
55fe4b..55fe8c   if tex.quat.w != 0 { M = R(tex+0x198) }            ; 4128e0, 5c9360, 5c8380
55fe91..55fee0   M = M·diag(0.5·f.x, 0.5·f.y, 0.5·f.z)             ; 0x629648 = 0.5, 5c8e20
55fee5..55ff16   T += (tex+0x180, +0x188, +0x190)                  ; 5c8e80
55ff1b..55ff2e   q = hit.world_point · M + T  → out+8              ; push ebx+8, push [esp+0x1e8]; 5c8c00
55ff33..55ff3c   out.y = out.z                                     ; dwords ebx+0x18/0x1c → ebx+0x10/0x14
55ff44..55ff50   out.z = 1.0                                       ; 0x3ff00000
55ff3f, 55ff53   if !picture → return (0x55fe3e)                    ; U, V stay zero; NO fold even with flag bit 0
55ff59..55ff7f   U = (1, 0, 0) ; V = (0, 0, 1)                      ; esi+4, edi+0x14 = 0x3ff00000
55ff7a..55ff88   if flag bit 0 → fold (0x55fe34 → 0x55f300) ; return
```

Point handed on: (q.x, q.z, 1.0) with q = P·R·diag(0.5·f) + O. The rotation and offset act in 3-D
before the projection; f.y only matters through a rotation.

### Constants and fields

| address | value | meaning | |
|---|---|---|---|
| 0x629640 | 0.0 | quaternion w test | [C] |
| 0x629648 | 0.5 | world factor on the frequency | [C] |
| 0x3ff00000 (immediate) | 1.0 | third coordinate, U.x, V.z | [C] |

Fields: hit+0 (world point); tex+0x168.. (scale), +0x180.. (offset), +0x198.. (quaternion); out+8..,
out+0x20.., out+0x38... The normal, the object, its box and its matrix are not used. No randomness.

### Differences from ported modes

Same as mode 1 (World Space, 0x55f893..0x55f9c3) up to the transform; then mode 1 keeps q (pictures:
q.y negated at 0x55f986..0x55f992) while mode 4 moves q.z into y and sets z = 1. For pictures mode 1
sets V = (0, 1, 0), mode 4 V = (0, 0, 1). Neither folds procedural textures (both leave through
0x55fe3e when not a picture).

The port already does this: `TexSpace::for_object`'s default arm builds `diag(0.5·f)·rot`, `flat` is set
for mode 4 and `apply` returns `[q.x, q.z, 1.0]`. Two details to check against the port:

1. Bump of a **procedural** mode-4 texture is zero: U and V are still the zeros written at entry
   (0x55f450..0x55f4af) when the routine returns at 0x55ff53, and 0x5b12e7..0x5b1329 forms
   U·g.x + V·g.y for every mode other than 0 and 1 [C].
2. The picture y flip of the port's world arm (`flip`) has no counterpart in mode 4 (no `fchs`); it is
   harmless because the flipped component is dropped, as long as it stays on the discarded y.

```
q = rot_rows(P) * (0.5 * S) + O          // P·R·diag(0.5·S) + O ; S = freq()
point = (q.x, q.z, 1.0)
bump_uv = picture ? (U = +x, V = +z) : (0, 0)
fold only if picture && flags & 1
```

## 2. Mode 7 (0x560593..0x560842): Reflection Map [I], a sphere map indexed by the hit normal

### Pseudo-code [C]

n = (hit+0x30, +0x38, +0x40).

```
560593..5605cb   k = sqrtinv(n.x² + n.y² + n.z²)                   ; import 0x63c4bc = Axiom ?sqrtinv_@CMath@@SANN@Z
5605d1..5605f2   nx = k·n.x → [esp+0x14] ; ny = k·n.y → [esp+0x1c] ; nz = k·n.z → [esp+0x24]

; azimuth θ → [esp+0x44]
5605ec..5605fb   if nz == 0:                                       ; fcom 0.0 ; test ah,0x40
5605ff..560634       θ = (−nx > 0) ? 0.0 : 1.570796326795          ; immediate 0x3ff921fb54442eea
560636..560655   else: θ = atan(−nx / nz)                          ; fdiv, fchs, fld1, fpatan
56064f               if nz < 0: θ = θ − (−π)                        ; 0x629688 = −3.14159265359

; polar angle φ (on the x87 stack)
56065b..56066a   if ny == 0:
56066c..5606a2       φ = (sqrt(1 − ny²) > 0) ? 0.0 : 1.570796326795 ; sqrt = import 0x63c5d8 ; 0x629640, 0x629680
                                                                   ; ny == 0 always gives φ = 0 (so v = 1)
5606a4..5606d4   else if ny > 0: φ = atan(sqrt(1 − ny²) / ny)
5606d6..5606ef   else:           φ = atan(sqrt(1 − ny²) / ny) − (−π)

5606f5..56072a   u = θ / 2π   → [esp+0x44]                         ; [0x63bfc8] → Axiom CMath::_2pi_ = 6.283185307179586
                 v = (π − φ) / π → [esp+0x4c]                      ; [0x63c618] → Axiom CMath::pi_ = 3.141592653589793
560704..56070c   w = 1.0      → [esp+0x54]
56072e..56076f   if tex.quat.w != 0 { M = R }
560774..560799   M = M·diag(f.x, f.y, f.z)                         ; no 0.5 factor
56079e..5607cf   T += offset
5607d4..5607e4   out.point = (u, v, 1)·M + T                       ; input lea [esp+0x44], output ebx+8
5607ec..5607f3   out.z = 1.0
5607e9, 5607fa   if out[0] != 1 → tail 0x55fe2c
560800..56083b   U = (−nz, 0, nx) ; V = (−nx, −1.0, −nz)           ; V.y from the immediate 0xbff00000
560842           → tail 0x55fe2c (fold when flag bit 0; pictures and procedural alike)
```

For ny ≠ 0, φ = acos(ny), so v = 1 − acos(ny)/π. For nz ≠ 0, θ = atan2(−nx, nz) taken in
(−π/2, 3π/2), so u lies in (−0.25, 0.75). The two zero cases are exact-equality quirks: nz == 0 gives
u = 0 for nx < 0 and u = 0.25 for nx ≥ 0; ny == 0 gives v = 1 (not 0.5). They are hit by axis-aligned
faces (cube sides, cylinder walls with an exactly zero ny) and by cone/cylinder caps (n = (0, ±1, 0):
u = 0.25, v = 1 or 0).

Point handed on: (u·f.x, v·f.y, ·)·R + O in x and y (full 3-D form above), z forced to 1.0.

### Constants and fields

| address | value | meaning | |
|---|---|---|---|
| 0x629640 | 0.0 | zero tests | [C] |
| 0x629660 | 1.0 | 1 − ny² | [C] |
| 0x629680 | 1.570796326795 | φ fallback (unreachable for ny == 0, where sqrt = 1 > 0) | [C] |
| 0x629688 | −3.14159265359 | subtracted to add π when nz < 0 / ny < 0 | [C] |
| immediate 0x3ff921fb54442eea | 1.570796326795 | θ when nz == 0 and nx ≥ 0 | [C] |
| [0x63c618] → Axiom.dll 0x1009b840 | 3.141592653589793 | CMath::pi_ | [C] |
| [0x63bfc8] → Axiom.dll 0x1009b850 | 6.283185307179586 | CMath::_2pi_ | [C] |
| import 0x63c4bc | CMath::sqrtinv_ | 1/sqrt by its name and use (the body was not read) | [I] |
| import 0x63c5d8 | CMath::sqrt_ | | [I] |
| immediate 0xbff00000 | −1.0 | V.y | [C] |

Fields: hit+0x30/+0x38/+0x40 only. The world point, the local point, the ray direction, the object
and its matrix are **not** read: it is not a mirror-direction lookup. That hit+0x30 is the surface
normal is [C] in the sense that the shader hands the same pointer to the texture evaluator, which
derives the slope 1 − |y| from it (0x5b10c7..0x5b10f4), and docs/br3-format.md records it as the hit
normal under gdb; its space (world) and orientation (not turned towards the viewer) for a cone are [I].
No randomness.

### Differences from ported modes

Nearest: mode 2 on a sphere (`ParamShape::Sphere`: u = atan2(z, x)/2π wrapped, v = 1 − acos(y)/π) with
the same placement `(u, v, 1)·R·diag(f) + O` and z = 1. Mode 7 takes the unit **normal** instead of the
local point, measures the azimuth as atan2(−x, z) without wrapping to [0, 1), and has its own tangents.
The angle code is instruction-for-instruction that of mode 5 (0x55ff8d..0x5600eb), which applies it to
the normalised object-local point.

```
n  = normalize(N)                                  // N = hit normal as Bryce stores it (see open points)
th = if n.z == 0 { if -n.x > 0 { 0 } else { FRAC_PI_2 } }
     else { atan(-n.x / n.z) + if n.z < 0 { PI } else { 0 } }
ph = if n.y == 0 { 0 }
     else { atan(sqrt(1 - n.y*n.y) / n.y) + if n.y < 0 { PI } else { 0 } }
u = th / (2 PI) ; v = (PI - ph) / PI
q = rot_rows((u, v, 1)) * S + O                    // no 0.5, S = freq()
point = (q.x, q.y, 1.0)
if flags & 1 { fold x and y (0x55f300) }
bump: U = (-n.z, 0, n.x), V = (-n.x, -1, -n.z), vector = U*g.x + V*g.y
```

In `TexSpace` terms: `a = diag(f)·rot`, `b = O`, a new variant that needs the normal in `apply`.

## 3. Mode 8 (0x560847..0x560a19): Random [I]

### Pseudo-code [C]

L = object-local hit point (pointer [esp+0x5c] = hit+0x18).

```
560847..560894   r1 = noise9(&a, &b, &c, 2), a = 10·L.x, b = 10·L.y, c = 10·L.z     ; 0x629690 = 10.0 ; call 0x5acfb0
560899..56089d   r1 → frame slot 0x74 (written as [esp+0x84] with 0x10 of arguments still pushed)
5608a4..5608f0   r2 = noise9(&a, &b, &c, 2), a = 10·L.y, b = 10·L.x, c = −10·L.z    ; 0x629698 = −10.0
5608f5..56091a   vector at [esp+0x44] = (r1, r2, 1.0)                              ; 56091e..560928 write the 1.0
560900..560963   if tex.quat.w != 0 { M = R }
560968..56098d   M = M·diag(f.x, f.y, f.z)                                         ; no 0.5 factor
560992..5609c3   T += offset
5609c8..5609d8   out.point = (r1, r2, 1)·M + T
5609e0..5609ec   out.z = 1.0
5609dd, 5609ef   if out[0] != 1 → tail 0x55fe2c
5609f5..560a16   U = (1, 0, 0) ; V = (0, 0, 1)
560a19           → tail 0x55fe2c (fold when flag bit 0)
```

The argument slots: `push 2` first, then `lea` of frame 0x13c / 0x144 / 0x14c pushed as (x, y, z)
pointers; the cdecl call is cleaned with `add esp, 0x10` (0x5608a7, 0x560917). In 0x5acfb0 the first
argument is esi, the second edi, the third ebx and the fourth (the dimension mode, 2 = 3-D) ebp
(0x5acfb4..0x5acfc5).

### The "randomness" [C]

There is no per-object random offset, no seed and no generator state. Both numbers are the
deterministic noise type 9 (0x5acfb0, entry 9 of the noise table 0x5af120, see
docs/re-notes/texture-missing.md) of the object-local point times 10. Noise 9 is four calls of the
lattice value noise 0x5ac460 on rotated copies of the point (constants 0x62ba10 = 0.06666666667,
0x62ba18 = −0.13333333333, 0x62ba38 = −0.26666666667, 0x62ba40 = −0.53333333333, 0x62b6c0 = 0.5,
0x62b958/0x62b960 = ±0.866025, 0x62ba20 = −0.25, 0x62ba28/0x62ba30 = ∓0.433, 0x62b9f8/0x62ba00 =
±0.17675, 0x62b6d0 = 0.25) and is already ported as `bnoise::noise(pm, 9, x, y, z, mode)`; its only
state is the static permutation table 0x637508 (`bnoise::Perm`). The texture therefore sticks to the
object (local coordinates) and two objects with the same local geometry get the same pattern.

### Constants and fields

| address | value | meaning | |
|---|---|---|---|
| 0x629690 | 10.0 | scale of the local point | [C] |
| 0x629698 | −10.0 | z factor of the second call | [C] |
| immediate 2 | | dimension mode of noise 9 (3-D in the port's numbering) | [C] value, [I] meaning |
| 0x629640 | 0.0 | quaternion w test | [C] |

Fields: hit+0x18/+0x20/+0x28 (local point) only; not the world point, normal, box or matrix.

### Differences from ported modes

Nearest: mode 2/3 (parametric): the same placement `(a, b, 1)·R·diag(f) + O` with z = 1, but the
surface (u, v) is replaced by two noise values of the local point; tangents are the fixed (1, 0, 0) and
(0, 0, 1), as mode 4 uses for pictures.

```
L  = bryce_local(P)                     // hit+0x18; see open point 2 for the port's factor
r1 = noise(pm, 9, 10*L.x, 10*L.y,  10*L.z, 2)
r2 = noise(pm, 9, 10*L.y, 10*L.x, -10*L.z, 2)
q  = rot_rows((r1, r2, 1)) * S + O      // no 0.5, S = freq()
point = (q.x, q.y, 1.0)
if flags & 1 { fold x and y (0x55f300) }
bump: U = +x, V = +z, vector = U*g.x + V*g.y
```

## 4. Not determined statically, and the read that settles each

Break addresses are inside 0x55f440 after its prologue: hit = `*(void**)($esp+0x1e8)`, texture = `$ebp`,
out = `$ebx`.

1. **Space and orientation of hit+0x30 for storm's cones** (mode 7). The code only shows that it is
   normalised and used as it is. Break at 0x560593, print `x/3gf hit+0x30`, `x/3gf hit` (world point)
   and `x/3gf hit+0x18` (local point); compare with the cone's world normal at that point, with and
   without the flip towards the viewer. Then at 0x5607e9 print `x/3gf $ebx+8` against the pseudo-code.
2. **Units of the local point hit+0x18 for a cone** (mode 8). docs/br3-format.md has the cube at ±0.5
   of the in-memory matrix and other primitives in a [−1, 1] cube, i.e. twice the port's local point
   [I]. Break at 0x560847, print `x/3gf *(void**)($esp+0x5c)` and the world point `x/3gf hit`.
3. **Noise 9 values on this path.** Break at 0x560899 and 0x5608f5 and print `$st0` (r1, r2); compare
   with `bnoise::noise(pm, 9, ..)` for the inputs read at 0x560894 / 0x5608f0 (`x/3gf $esp+0x14c` area:
   the three doubles pointed to by the arguments at `$esp`, `$esp+4`, `$esp+8`).
4. **Whether storm's three textures have flag bit 0** (tex+0x164 & 1, file offset 0x110). Not a
   debugger question: read the records. It decides the fold (modes 7, 8) and the abs in 0x5b10c0.
5. **Imported helpers.** `CMath::sqrtinv_` and `CMath::sqrt_` (Axiom.dll 0x1003a500, 0x1003a3e0) were
   identified by name and use only; their bodies (special cases at 0, the compare against
   Axiom 0x1009b9c0 at their start) were not read. A zero-length normal is the only case where that
   matters.
6. **x87 flag use at 0x560636..0x56064b and 0x5606a4..0x5606b6.** The status word is stored after
   `fld`/`fdiv`/`fchs`/`fmul`, which leave C0/C3 of the preceding `fcom` unchanged on real hardware [I];
   the branches were read on that basis (nz < 0, ny < 0). A single step through 0x560636..0x560655 with a
   normal of negative z confirms it.
7. **The procedural evaluator's side inputs in these modes.** 0x5b10c0 feeds the texture's altitude
   input from out.y (0x637500) and its slope input from the normal (0x637358). Decoded [C] above; what
   storm's textures do with them is inside 0x5a8170 and was not followed here. To compare end to end,
   break at 0x5b11ea / 0x5b1250 (the two calls of 0x5a8170) and print the three pushed doubles
   (`x/3gf $esp`) plus `x/gf 0x637500`, `x/gf 0x637358`.

Where the decode stops: the mode-specific blocks 0x55fe4b..0x55ff88, 0x560593..0x560842 and
0x560847..0x560a19, the helpers listed in section 0, the fold 0x55f300 and the wrapper 0x5b10c0 up to
0x5b1369 were read in full. 0x6200c5 (matrix product behind 0x5c8380), 0x604cb0 (object matrix, unused
by these modes), 0x5ac460 (lattice noise, already ported) and the picture evaluator 0x5c77f0 were not
re-read.
