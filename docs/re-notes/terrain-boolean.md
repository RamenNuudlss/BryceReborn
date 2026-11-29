# Terrains (C3dHeightField) as boolean members: hit lists, crossing parity, clip slab

Static analysis of `workdata/disasm/bryce.dis` plus constants read from `Bryce 3D.exe` with
`workdata/rdconst.py` (image base 0x400000). Nothing was run in Bryce. Record words were read from the
scene files with the already built `target/release/examples/recdump.exe` / `rayhit.exe` (port tools).
Tags: **[C]** read from the quoted instructions / constants, **[I]** inferred.

Short version:

* Bryce's booleans are **not** point-containment tests. Each member returns the list of *all* its surface
  crossings along the ray's line; the group pairs them by index parity (0th = enter, 1st = exit, ...),
  merges the three role lists and walks them once (0x54eb80, 0x5ee150, 0x5ee390).
* A terrain returns only its height-field crossings (plus optional caps/walls selected by a flag word that is
  0 in eteggs and brycetitleart). It returns **nothing when the ray crosses it fewer than two times**
  (0x5545f3), and the group ignores any member with fewer than two hits (0x54ed6c).
* That one rule predicts both eteggs probes: ray (a) crosses Terrain 2 once (plateau only) -> the terrain
  does not take part -> plane visible; ray (b) crosses it three times -> the plane crossing lies inside the
  first pair -> removed -> first visible hit is the second crossing (the crack wall), reported with the
  plane as material owner (member flag 0x80).

## 1. The class and its vtable

* Class-name table at 0x62cb30.. (pointers to strings in .data): 0x62cb7c -> "C3dHeightField",
  0x62cb80 -> "C3dTerrain" [C]. The only name getter that touches either is 0x551640
  `mov eax,[0x62cb7c]; ret` (slot +0x18 of vtable 0x6290c0). 0x62cb80 ("C3dTerrain") has no code reference
  at all (grep of the listing) [C]. The scene files store terrains with class "C3dHeightField".
  So the terrain object is vtable **0x6290c0** (115 slots; constructors write it at 0x5515c4 / 0x5516eb) [C].
* Type code, slot +0xc = 0x551650: `[this+0xb38] ? 'symh' : 'hfld'` (0x68666c64 + 0x0b130104) [C]:
  +0xb38 is the "symmetrical lattice" switch (mirrored about the low level).

| slot | target | what it does |
|---|---|---|
| +0x14c | 0x5539b0 | nearest hit (single-hit mode), see §2.3 [C] |
| +0x150 | 0x5543d0 | **all hits** along the line, appended to the object's hit list (+0x8f8, count +0x920), see §2.4 [C] |
| +0x160 / +0x164 | 0x5548a0 / 0x5548b0 | constants 0.0 / 1.0 (0x628f80, 0x628f98) [C] |
| +0x168 | 0x532f40 | parity of the per-object counter +0x890 (same as closed primitives, flag2.md) [C] |
| +0x16c | 0x5548c0 | point containment: `if !(b60 & 0x3f) return 0`; else world -> local, 0x5deed0(G, p, 1), §2.5 [C] |
| +0x170, +0x17c | 0x551600 | "is a closed volume" = `([this+0xb60] & 0x3f) != 0` [C] |
| +0x174 / +0x178 | 0x5b8fa0 / 0x5794f0 | 1 / 0 (+0x178 = 1 only on the plane vtable 0x62a170: "no bounding box") [C] |
| +0x184 | 0x551670 | `lea eax,[this+0xbc0]`: local bounding box, read from the record (N = 256: min (−128.01, −32767.51, −128.01), max (128.01, 32767.51, 128.01)) [C] |

So a terrain is "closed" only when its face word b60 is non-zero. In eteggs (all six terrains) and
brycetitleart b60 = 0: **not closed**, containment vfunc returns false for every point [C from the record
words, see the field table].

The containment vfunc +0x16c is **not** used by the boolean evaluation. Its callers are 0x54f12c (the group's
own +0x16c, 0x54f080), 0x5eb215 / 0x5eb346 (0x5eb150: which objects contain the camera, to seed the medium
stack 0x637a00) and 0x5f6482 [C].

## 2. Terrain geometry code

### 2.1 Fields and constants

Object fields (memory offsets; "sub" = offset inside the terrain's own 0x104-byte sub-record, which starts
at record offset 0x280 = 640 in the files examined; read by 0x559130, copies at 0x55933b..0x5593a4) [C]:

| mem | sub (record) | meaning |
|---|---|---|
| +0xb34 | – | locked pointer to the u16 height grid (copied to G+0x38) |
| +0xb38 | +0x64 (740) | symmetric-lattice switch (-> G+0x3c) |
| +0xb40 | – | grid resource; 0x5171a0 returns N (grid size, sub +0x60 = 736) |
| +0xb50 | +0x50 (720) | lower clip altitude, f64, 0..1 (-> G+0x40 = value·65535) |
| +0xb58 | +0x58 (728) | upper clip altitude (-> G+0x48 = value·65535) |
| +0xb60 | +0x84 (772) | **b60**: face bits, *visible* faces + "closed" + containment enable |
| +0xb64 | +0x88 (776) | **b64**: face bits, faces *generated for booleans* (all-hits mode) |
| +0xb68 | +0x8c (780) | byte = (word == 0): smooth normals on |
| +0xbc0 | +0x08 (648) | local bounding box, 6 f64 |
| +0xc08 | – | G: traversal block (G+4 = N, G+0x38 grid, G+0x3c mirror, G+0x40 lo, G+0x48 hi, G+0x50 level [not decoded]) |
| +0x87c | 0x110 (base record) | flag word: 0x08 positive, 0x10 negative, 0x20 intersect, 0x40 takes part, 0x80 cut faces take the positive's material (§3.3), 0x20000 boolean group, 0x4000000 group uses the hit-list search (0x54dfff) |
| +0x8f8 | – | hit list (data +0x908, count +0x920), records of 0xf0 bytes |
| +0x890 | – | parity counter (flag2.md) |

Face bits of b60 / b64 (0x5525e0 for b64, 0x551960 for b60): 0x02 = top cap at the upper clip level
(normal (0,+1,0), 0x552694), 0x01 = bottom cap at the lower clip level (normal (0,−1,0), 0x552961),
0x08 = wall x = −N/2 (normal (−1,0,0), 0x552c7b), remaining bits 0x04/0x10/0x20 = the other three walls
(0x552f11, 0x5531a2, 0x553496; same pattern, not read line by line) [C for 1, 2, 8; I for the rest].

Record offset 476 (0x1dc) lies in the base object record, far before the terrain sub-record (0x280); no
instruction of the terrain code reads it. The value 6 on Terrain 2 has nothing to do with clipping or with
1536/65536 [C: every terrain field used by 0x5539b0 / 0x5543d0 / 0x5525e0 / 0x551960 / 0x5da5b0 /
0x5dc8c0 / 0x5deed0 is in the table above].

Values in the files (recdump at 0x300..0x30c):

| scene / terrain | 0x110 | clip lo / hi | b60 | b64 |
|---|---|---|---|---|
| eteggs Terrain 2 | 0x100000d0 | −0.0001 / 1.0001 | 0 | 0 |
| eteggs Terrain 1 | 0x10000048 | −0.0001 / 1.0001 | 0 | 0 |
| brycetitleart Terrain 1 | 0 | **0.0** / 1.00001 | 0 | 0 |
| camerascene Blanket | 0 | 0.01167 / 1.00001 | 0 | 0 |
| kairock (unnamed) | 0x90 | −0.0001 / 1.0001 | 0 | 0x3f |

New-object defaults (slot +0x1c, 0x551790): lo = −1e-5, hi = 1.00001, b60 = 0, b64 = 0x3f, smooth = 1 [C].

Constants: 0x628fd8 = 65535.0, 0x628fa8 = 0.5, 0x629008 = −0.01, 0x629010 = 1.01, 0x629000 = 10.0,
0x628ff8 = −10.0, 0x628fe0 = 1e-6, 0x62c868 = 1e-10, 0x62c7b0 = 1.0, 0x62c7b8 = 0.0, 0x62c7d8 = −1.0,
0x62c7e0 = −1e-6, 0x62c7e8 = 1e-6, 0x62c7c8 = 1e6, 0x62c7d0 = 0.9999999, 0x62c5a8 / 0x62c5b0 = ±1e-7,
0x62a168 = −1e6 (plane far side), 0x62a150 = 1e-4 [C].

### 2.2 Local frame

Object-local coordinates: x, z in [−N/2, N/2], y = h − 32767.5 with h the raw u16 height (symmetric
lattices: y offset 0, range ±65535) (0x55261b..0x55268c, 0x5da5bf..0x5da5e6) [C]. The traversal works in
grid coordinates: x' = x + N/2, y' = y + 32767.5 = raw height units, z' = z + N/2 (0x5da5ee..0x5da61d);
hit points are converted back at 0x5dad44.. / 0x5dadf7.. [C].

### 2.3 Traversal and the cell test (shared by both modes)

```
0x5da5b0(G; o, d, &t0, &t1, out, flag)                         thiscall, ret 0x18
  out.tnear(+8) = t0, out.tfar(+0x10) = t1 (from the bbox clip of the caller)
  if d.y != 0:                                                  0x5da62f
      tHi = (G.hi − o'.y)/d.y ; tLo = ((mirror ? 2·G.lo − G.hi : G.lo) − o'.y)/d.y
      clip [tnear, tfar] to the slab between the two (miss when empty)   0x5da67d..0x5da727
  out.best(+0x40) = out.tfar                                    0x5da7e5
  2D DDA over the cells from tnear to tfar (0x5dae50 plain; 0x5db050 / 0x5db250 when flag and G+0x50;
      0x5dbb90 / 0x5dbd90 / 0x5dbf90 for symmetric lattices); per cell 0x5dc8c0 (symmetric: 0x5dd440)
  the walk stops at the first cell with a hit unless out.collect(+0xb0)   0x5dafdf
```
The bbox clip 0x5caa60 (called with the box shrunk to x, z in [−N/2, N/2 − 1], 0x554426..0x554477) does
**not** clamp tnear to 0: with the origin inside the box an axis gives (min − o)/d < 0 (0x5cab26..0x5cab6a),
so the walk starts at the box entry *behind* the origin [C].

Cell test 0x5dc8c0 (cell index out+0x30; h00 = grid[i], h10 = grid[i+1], h01 = grid[i+N], h11 = grid[i+N+1]):
```
0x5dc8f5..0x5dc924   if min(h00,h10,h01,h11) > out.yMaxInCell(+0x1d0): return 0
0x5dc931..0x5dc960   if max(...)             < out.yMinInCell(+0x1c8): return 0
triangle 1 = (h00, h10, h01), n = normalize(−(h10−h00), 1, −(h01−h00))      0x5dc9f9..0x5dcabe
  num = n·o' − n·P00 ; den = n·d ; t = −num/den                              0x5dcac2..0x5dcb5d
  (the ±1e-6 tests at 0x5dcb1b..0x5dcb51 never reject: every branch reaches 0x5dcb57 [I: dead test])
  accept t if  tnear < t <= out.best   OR   out.collect == 1                 0x5dcb63..0x5dcb86
  point must satisfy x >= ix, z >= iz, x + z <= ix + iz + 1                  0x5dcba6..0x5dcbe3
triangle 2 = (h10, h11, h01): same with x <= ix+1, z <= iz+1, x + z >= ix + iz + 1   0x5dcd95..0x5dcf74
```
* The cell is split along the diagonal **h10–h01** (x + z = const); the containment routine uses the same
  split (0x5df1f3..0x5df24e) [C].
* There is no back-face test: `den` of either sign is accepted, so **both sides of the surface are hit** [C].
* There is no test against zero, no "hole" test and no per-vertex clip test anywhere in the cell routine [C].
  The only rejections are the cell's min/max against the ray's y range in the cell and, in single-hit mode,
  the t range.
* **Clip altitudes are a ray slab**, not a triangle rule: in single-hit mode a hit survives iff
  tnear < t <= tfar, i.e. iff the hit point's own height lies inside [lo·65535, hi·65535]. The surface is
  cut along the horizontal level lines; no whole triangles are dropped [C].
* Edge case that matters for brycetitleart (lo = 0.0 exactly): for a flat triangle at height 0 the plane
  intersection t and the slab bound (0 − o'.y)/d.y are the same floating expression, so t == tfar for a
  ray travelling down (accepted, `t <= best`) and t == tnear for a ray travelling up (rejected,
  `t <= tnear`) [C for the compares 0x5dcb63 / 0x5dcb71, I for the equality of the two values]. Zero-height
  flat cells would then be one-sided: solid from local +y, open from local −y.
* In collect mode the t test is bypassed (0x5dcb7f `cmp byte [edi+0xb0],1`), so every crossing in the
  visited cells is kept, including crossings behind the ray origin [C].
* Surface hits get the "visible" byte (hit+0xe0 = out+0x198) = 1 in 0x5de8c0 (0x5dec30, 0x5dee6b) [C].

### 2.4 The two entry points

Single hit, +0x14c = 0x5539b0: ray to local, bbox clip, 0x5da5b0(…, flag = (ctx+0xc2 == 0)) (0x553cd1),
then caps/walls 0x551960 gated by **b60** (0x55196d), nearest wins; ctx+0x58 = t, ctx+0x88 = terrain,
ctx+0x8c = 0 (0x553d7f..0x553d99) [C].

All hits, +0x150 = 0x5543d0 (args ctx, flag; ret 8):
```
0x5543e1..0x5543fe  ray -> local (0x5e79b0)
0x554403..0x55447e  bbox clip 0x5caa60; miss -> return (no hits)
0x55454e..0x5545cc  out.collect = 1, out.list = temp list; G.lo/hi/mirror/grid set; 0x5da5b0(..., 1)
0x5545e1            0x5525e0: caps and walls selected by **b64** (returns at once when b64 & 0x3f == 0,
                    0x5525f1); each cap/wall hit is kept only where 0x5deed0 says the terrain solid
                    touches it; its visible byte = (b60 & bit) != 0 (0x55293b, 0x552c55, ...)
0x5545e6..0x5545f3  **if temp.count < 2: return with no hits appended**
0x55461b..0x554826  for each temp hit: skip it if its t equals the previous temp hit's t (0x554640);
                    point and both normals to world (normals through the inverse matrix 0x532d40 /
                    0x5c8ba0, so a negative y scale mirrors them), normalised; hit+8 = hit+0xe4 =
                    hit+0xe8 = this terrain; append to this+0x8f8 (0x5361a0)
0x55482e..0x554846  qsort the list by t (compare 0x55b6f0)
```
So a boolean terrain returns every surface crossing of the infinite line inside its box (duplicates on
shared edges removed), sorted by t, **or nothing at all when there are fewer than two** [C].

### 2.5 Containment 0x5deed0(G, p (grid coords), flag) [C]

Only reached when b60 & 0x3f != 0 (caps filter, +0x16c). Returns true iff p is inside the footprint
(0 <= x', z' <= N), `p.y − G.hi <= 1e-10`, `p.y − G.lo >= −1e-10` (flag = 1), and p.y <= the height of
the triangle under it (same h10–h01 split; shortcuts: above the cell's max -> false, below its min ->
true). Symmetric lattices mirror the test about G.lo. It is a pure *local* "under the surface, above the
low level" test; a negative y scale is not looked at. For eteggs it is never used (b60 = b64 = 0).

## 3. Boolean evaluation

### 3.1 Who calls what

* The group's nearest-hit slot +0x14c = 0x54dfd0. With ctx+0xc2 == 0 and group flag 0x4000000 it calls
  0x54dc40(ctx, group) (0x54dff4..0x54e012); without the flag it returns 0 [C]. eteggs' Group 1 / Group 2
  carry 0x44020008 / 0x04020008.
* 0x54dc40: per-ray cache (group+0xb1c/+0xb20 = ray id, +0xba4 = cached hit); otherwise group.count = 0,
  `group->vfunc150(ctx, 1)` (0x54df0a), then the first list entry with visible byte hit+0xe0 != 0 and
  ctx.tmin(+0x40) < t < ctx+0x50 (0x54df24..0x54df57) is the group's hit. Commit (0x54dc9c..):
  ctx+0x58 = t, **ctx+0x88 = the group**, **ctx+0x8c = hit+8** (the member whose surface it is),
  **ctx+0x90 = hit+0xe4** (the material owner), ctx+0x138 = point, ctx+0x150 = geometric normal
  (hit+0x28), ctx+0x168 = shading normal (hit+0x40) [C].
* The tracer takes the material from ctx+0x90 whenever ctx+0x8c != 0 (0x5e47da..0x5e47f0:
  `eax = ctx+0x88; if ctx+0x8c: eax = ctx+0x90; material = [eax+0x88c]`) [C].

### 3.2 The group's all-hits 0x54eb80 (slot +0x150) [C]

```
phase 1 (0x54ebd2..0x54ec7d): for each member M: M.count = 0
    if M.flags & 0x40 and (M->vfunc178() or bbox test vfunc18c / 0x5ca790 passes)
       and !(M.flags & 0x400001):  M->vfunc150(ctx, 1)
    anyPos |= (M.count != 0 and M.flags & 8)
if !anyPos: return                                   ; no positive member was hit -> group has no hits
phase 2 (0x54ec8f..0x54ee64): W = *0x63705c, three lists W[role] (0 pos, 1 neg, 2 int; 0x30 bytes each,
    data +0x10, count +0x28), "role present" bytes W+0x90+role
    for each member with flag 0x40:  role = flags & 0x38 -> 8:0, 0x10:1, 0x20:2;  W.present[role] = 1
        **if M.count <= 1: contributes no entries**                       0x54ed6c `cmp ecx,1; jbe`
        for k-th hit of M (list order): insert {t, k, removed = 0, hit*, flag80 = (M.flags & 0x80) != 0,
            role} into W[role] sorted by t (0x5edf90; an equal t goes in front)
        union pass over W[role] (0x54ee1a..0x54ee4d), depth = 0 (unsigned):
            entry with k odd  (exit):  if depth > 1: removed = 1;  depth −= 1
            entry with k even (enter): if depth > 0: removed = 1;  depth += 1
        0x5ee5a0: drop the removed entries
phase 3: 0x5edf20(W): if W[0].count > 0:
            if W[2].count > 0 or present[2]: 0x5ee390 (intersect)
            if W[1].count > 0 or present[1]: 0x5ee150 (subtract)
    for each remaining entry of W[0]: hit.e8 = hit.e4 (0x54eea8); copy the 0xf0-byte hit to the group's
    own list group+0x8f8 (0x54eeb4..0x54f020)
```
**The enter/exit sense of a crossing is its index parity in the member's own list**: 0th hit = enter,
1st = exit, 2nd = enter ... The state at the head of the list is "outside everything"; since each member
lists the crossings of the whole line through its box (also t < 0, §2.3; the plane always lists y = 0
first and y = −1e6 second, 0x585379 / 0x5853a7..), the state refers to the line's far start, not to the
ray origin. No vfunc +0x16c, no counter +0x890 and no geometric side test is involved [C].

Side effect of the unsigned depth: a member whose first entry (smallest t) is an *exit* wraps the depth to
0xffffffff, and the following enter is then removed (0x54ee3b `test ecx,ecx; jbe`). The plane seen by a
ray that starts under it and travels up (exit at t < 0, "enter" at y = 0 with t > 0) therefore yields no
visible crossing at y = 0 [C for the arithmetic, I for the consequence].

### 3.3 Subtract 0x5ee150 (negative members) [C]

Every negative entry is inserted into the positive list by t (before a positive with equal t,
0x5ee189..0x5ee1a9). Walk (0x5ee22b..0x5ee2f3), `inPos = inNeg = 0`, `posObj` undefined:
```
negative entry:
    exit  (k odd):  if inPos:  k = 0 (it becomes an ENTER of the result), role = 0,
                                hit.e8 = posObj; if entry.flag80: hit.e4 = posObj
                    else       removed
                    inNeg = 0
    enter (k even): if inPos:  k = 1 (it becomes an EXIT), role = 0, hit.e8 = posObj;
                                if entry.flag80: hit.e4 = posObj
                    else       removed
                    inNeg = 1
positive entry:
    exit:  if inNeg: removed;                     inPos = 0
    enter: if inNeg: removed;  posObj = hit.e8;   inPos = 1
then the removed entries are dropped (0x5ee2f9..0x5ee37c)
```
Rule for a NEGATIVE member: the positive solid is cut on every interval between the negative's k-even and
k-odd crossings; the negative's crossings that fall inside the positive become the new boundary. The hit
record stays the negative member's own (point, both normals, hit+8 = the negative member); **normals are
not flipped by the boolean code**. The material owner hit+0xe4 becomes the positive member when the
negative carries flag 0x80, otherwise it stays the negative member.

### 3.4 Intersect 0x5ee390 [C]

All intersect members share one list (already unioned by the pass in 3.2). Walk (0x5ee471..0x5ee508),
`inInt = inPos = 0`:
```
intersect entry:
    exit:  if inPos: role = 0 (stays an exit), hit.e8 = posObj   else removed;   inInt = 0
    enter: if inPos: role = 0 (stays an enter), hit.e8 = posObj  else removed;   inInt = 1
positive entry:
    exit:  if !inInt: removed;                    inPos = 0
    enter: if !inInt: removed; posObj = hit.e8;   inPos = 1
```
Rule for an INTERSECT member: result = positive intervals ∩ (union of the intersect members' intervals).
hit.e4 is left alone, so a boundary that lies on an intersect member reports that member as material
owner [C]. Intersect runs before subtract.

## 4. Predictions

Geometry was checked with the port's own height field (`rayhit eteggs.br3` from the port's camera
(−3.533, 2.447, −8.094) through the points the debugger reported, extended far below the ground);
t values are world distances from the camera.

**(b)** ray through (−0.511, 0, −3.614): Terrain 2 crossings at t = 5.826 (surface at y ≈ +0.064, n (0,−1,0)),
7.971 (crack wall), 9.552 (ridge top at h = 1.0); plane y = 0 at 5.978 (and its far side).
Lists: neg = [5.826 k0, 7.971 k1, 9.552 k2], pos = [5.978 k0, far k1]. Walk 3.3: 5.826 neg enter,
!inPos -> removed, inNeg = 1; 5.978 pos enter while inNeg -> **removed** (the ray "does not meet the
plane"); 7.971 neg exit while inPos -> becomes the first ENTER, hit+0xe4 = plane (flag 0x80 of
0x100000d0); 9.552 -> EXIT. Group hit = 7.971 = the wall at (0.51, −0.81, −2.05); ctx+0x8c = Terrain 2,
ctx+0x90 = plane. Matches (b) [C for the rule, I for the crossings: port geometry].

**(a)** rays through (−1.455, 0.001, −4.745) and through (−1.29, 0.001, −3.71): one Terrain 2 crossing
each (4.522, resp. 5.361, plateau surface) and none afterwards. temp.count = 1 < 2 -> 0x5543d0 appends
nothing (0x5545f3) -> the negative list is empty -> the plane's entries survive -> plane hit. Matches (a).

What separates plateau cell from band cell is therefore not the cell's height at all: it is whether the
ray, continued under the ground, meets the terrain's surface again (the ridge that hangs below the plane).
The cut-away region for a camera ray is the stretch between its 1st and 2nd (3rd and 4th, ...) crossing.

**Group 2** (Terrain 1 positive, T 0.6, seven spheres intersect; b60 = b64 = 0 so the mountain has no
floor): a camera ray toward sphere 1 crosses Terrain 1 at 8.495, 8.515, 8.522, 10.39 with sphere 7's span
7.71..8.64 -> first group hit 8.495 on the terrain inside sphere 7, as observed. The refracted child heads
down into the mountain and leaves through the open base; if its line has fewer than two terrain crossings
the terrain contributes nothing, the positive list is empty and 0x5edf20 does nothing (`W[0].count == 0`,
0x5edf2e): no further hit of that group, no exit surface. Predicted [I: the child's crossing count was not
computed; the mechanism is C].

## 5. Why no shadow ray at the carved wall

* The light loop 0x5e2680 gets the negative member's own normals: G = ctx+0x150, N = ctx+0x168. Its only
  flip is 0x5e2725..0x5e27d2: if G·V < 0 (V = −ray direction) then N = −N, written back to ctx+0x168 [C].
  For the wall seen from the camera the flipped terrain's normal points away, so N is turned to the viewer.
* Per light (0x5e2a7f..0x5e2acf): NL = N·L; **if NL < 0 and S.T (S+0x60) <= 0 the light is skipped
  (`jne 0x5e319e`) before any shadow ray** [C]. The shadow ray 0x5e7070 (0x5e2b62; direction = light −
  hit point, tmin 1e-4) is only reached with NL >= 0, render flag 8 set, light flag 0x800 clear, S flag
  0x20 clear and `[[ctx+0x38]+4]+0x20 != 1.0` (0x5e2af3..0x5e2b44) [C].
* So "dark and no shadow ray" = the viewer-facing wall normal has N·L < 0 on an opaque surface (S is built
  from the plane's material, ctx+0x90) [I: sun direction not evaluated]. The other skip conditions would
  leave the wall lit, not dark.
* A shadow ray from inside the crack would not be stopped by the plane "lid": travelling up it meets the
  plane's exit (t < 0) before its enter (y = 0), which the unsigned union pass deletes (§3.2) [I].

## 6. What the port should change (`crates/reborn-core/src/scene.rs`)

1. `intersect_csg` / `csg_inside`: replace the point-containment walk by Bryce's interval evaluation.
   Per member collect all crossings of the ray's line (t < 0 included), sorted; tag the k-th crossing
   enter (k even) / exit (k odd); **skip a member with fewer than two crossings**; union per role with the
   depth rule of §3.2; intersect (§3.4) then subtract (§3.3); the hit is the first remaining crossing with
   t > tmin. `csg_inside` is then unused for rendering (Bryce has no such query in this path).
2. `TerrainShape::intersect`: add an "all crossings" variant: both triangles of every cell on the ray's
   box span, both facings, no t window, equal consecutive t dropped, nothing returned for fewer than two.
   Add the caps/walls only when the terrain's b64 (record 776) has the bit, filtered by the local
   under-the-surface test, visible only with the b60 bit (record 772). kairock's terrain has b64 = 0x3f.
3. `contains_dir` and the `flipped` rule (REBORN_TERRLOCALIN): drop them from the boolean path. Bryce's
   only terrain containment is local "y <= surface, lo <= y <= hi, inside the footprint" and it is used for
   the cap filter and the camera-inside test, both only with b60 != 0.
4. Cut faces: keep the negative member's geometry and normals unflipped (the light loop's G·V test turns
   the shading normal); take the **material from the positive member when the negative has flag 0x80**
   (word 0x110), from the negative otherwise. Today the port always uses the negative's material.
5. `holes_mode` (REBORN_HOLES any/all): Bryce has no zero-vertex rule; remove it as a model. The per-hit
   altitude test already in `TerrainShape::intersect` (`out(o.y + d.y * t)`) is the right shape; make the
   bounds match the slab: a hit exactly on the low level counts for a ray moving down in local y and not for
   one moving up (and the reverse on the high level).
6. Split the cell along h10–h01 (check `old_diag`), report both sides, and take front/back from the
   triangle normal as now.

## 7. Open points and the debugger read that settles each

1. Crossing counts of the two eteggs rays in Bryce: break at 0x5545f3 with `edi == Terrain 2`
   (0x1ea52e0 in the earlier session), print `ecx` (temp count). Expect 1 for pixel (400, 600) and
   (346, 529), 3 for (420, 500).
2. Which pointer the earlier probes printed: at 0x54dc9c print `ebx` (group), `[edi+8]` (member),
   `[edi+0xe4]` (material owner). Expect member = Terrain 2 and owner = plane (0x1ea4710) for the wall.
3. Group 2 child ray: at 0x54df12 with `ebx == Group 2` print `[ebx+0x920]` for the refracted child
   (ctx+0xf0 depth 1). Expect 0.
4. N·L at the wall: break at 0x5e2ab0 for that ray, print the f64 at `[esp+0x28]` and S.T `[ebx+0x60]`;
   at 0x5e2725 print ctx+0x150 (3 f64) and ctx+0x168. Expect NL < 0.
5. Plane "lid" for rays from inside the crack: at 0x54ee4f print the positive list count `[eax+0x28]`
   for a ray starting below y = 0 with d.y > 0. Expect 1 (only the far-side exit).
6. brycetitleart, lo = 0.0: at 0x5dcb63 on a flat zero cell print `[esp+0x20]` (t), `[edi+8]`, `[edi+0x40]`
   for a ray moving down and one moving up in local y. Expect t == [edi+0x40] (hit) resp. t == [edi+8]
   (no hit). Also confirms whether shadow rays toward lights behind the base stop on the zero cells.
7. Not decoded: G+0x50 and the walkers 0x5db250 / 0x5dbf90 (indirect calls; taken when G+0x50 != 0 and the
   flag argument is set), the symmetric cell test 0x5dd440, walls for bits 0x04 / 0x10 / 0x20, 0x5ee5a0
   and 0x5361a0 (read as "drop marked entries" / "append hit" from their call sites only), and the
   all-hits routines of sphere and other primitives (assumed to list both roots, t < 0 included).
8. Nested groups: the group's own hits carry e8 := e4 (0x54eea8); how a group that is itself a member
   passes its list upward was not followed.
