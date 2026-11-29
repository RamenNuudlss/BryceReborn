# Terrain (C3dHeightField) shading normal: per-vertex central differences, normalised in the raw frame, bilinear

Static analysis of `workdata/disasm/bryce.dis` and constants / import names read from `Bryce 3D.exe`
(image base 0x400000). Nothing was run. Tags: **[C]** read from the quoted instructions, **[I]** inferred.
Companion of `terrain-boolean.md` (class, traversal, cell test); names from there are reused:
G = traversal block at object+0xc08 (G+4 = N, G+0x38 = u16 grid), `out` = the traversal's result block
(a local of 0x5539b0 at esp+0x6c), ctx = the ray/hit context passed to the intersection vfunc.

Short version:

* The smoothed normal is computed by **0x5de8c0** (`thiscall G; (out, tri)`), called by the cell test for
  the accepted hit. It always runs; the "smooth" byte only decides afterwards (0x553d9f) whether its result
  or the geometric normal is used as the shading normal.
* Per grid vertex: `g = (-2*(hE - hW), 4, -2*(hN - hS))` with **raw u16 heights** and neighbour indices
  clamped to [0, N-1], i.e. the central-difference normal `(-(hE-hW)/2, 1, -(hN-hS)/2)` of the local frame
  (x, z in cells, y in raw height units), **normalised to unit length in that frame**.
* The four corner normals of the hit cell are blended **bilinearly** with the hit's fractional cell position
  (not barycentric over the triangle), normalised, then taken to world with the object's inverse matrix
  used as inverse-transpose (0x5c8ba0) and normalised again.
* Because each vertex normal is normalised while y is still in raw units (slopes of thousands), a steep
  vertex has a nearly horizontal unit normal `(-1, ~1/|slope|, 0)` and a flat one `(0, 1, 0)`. After the
  inverse-transpose (y multiplied by ~65535/sy against N/sx for x) the flat vertex dominates by a factor of
  the raw slope: the blended normal stays practically vertical across a plateau cell and turns over only
  in the last ~0.1 % of the cell next to the cliff vertex. The port interpolates **unnormalised** gradients,
  which turn linearly across the whole cell. That is the "wider lit edge".

## 1. Where it happens

### 1.1 Call chain (single-hit mode)

```
0x5539b0  vfunc +0x14c (terrain-boolean.md 2.3)
  0x553cf8..0x553cfe   0x5da5b0(G; o_local, d_local, &t0, &t1, out, flag)       traversal
     per cell 0x5dc8c0 (symmetric lattices 0x5dd440)
        accepted hit:  out+0x40 = t, out+0x48..0x5c = geometric normal (unit, grid frame),
                       out+0x78/0x80/0x88 = hit point in grid coordinates      0x5dcc07..0x5dcc60 (tri 1)
                                                                               0x5dcf98..0x5dcff1 (tri 2)
        end of the routine, single-hit mode (out+0xb0 == 0) and a hit was found:
                       0x5de8c0(G; out, tri)   tri = 0 / 1                     0x5dd412..0x5dd42e
        all-hits mode (out+0xb0 != 0): called per accepted hit                 0x5dccb5 (push 0), 0x5dd04a (push 1)
  0x553d9f  cmp byte [this+0xb68], 0 ; jne 0x553dfb
            smooth byte == 0:  copy out+0x60 (geometric) over out+0x48 (shading)   0x553da7..0x553df4
  0x553dfb..0x553ea6   ctx+0x1e0..0x20c = local geometric normal (out+0x60), ctx+0x1f8.. = local shading normal
  0x553eac  0x532d40(this+0x168) -> inverse matrix; 0x5c8ba0(tmp, &out+0x48); copy back; normalise (sqrtinv)
  0x553f37  same for out+0x60 (geometric)                                       0x553f37..0x553fb4
  0x554059..0x5540fd   ctx+0x150 = world geometric normal, ctx+0x168 = world shading normal
```
All [C]. The offsets: `out` is at esp+0x6c in 0x5539b0, so out+0x40 = esp+0xac (t), out+0x48 = esp+0xb4,
out+0x60 = esp+0xcc, out+0x78 = esp+0xe4.

Call sites of 0x5de8c0 (grep of the listing, complete) [C]: 0x5dccb5 (tri 0), 0x5dd04a (tri 1), 0x5dd42e
(tri from [esp+0x1c] = 0 / 1) in the plain cell test 0x5dc8c0; 0x5dd888 (0), 0x5ddbb4 (1), 0x5ddfdd (2),
0x5de3e3 (3), 0x5de8a3 (variable) in the symmetric-lattice cell test 0x5dd440.

The all-hits vfunc (+0x150, 0x5543d0) has the same switch at 0x554679: `mov al,[this+0xb68]; test al,al;
jne` else copy record+0xb0..0xc4 over record+0xc8..0xdc (geometric over shading) [C for the instructions; the
record field identities are I by analogy].

### 1.2 Smooth on / off

* Smooth on (byte +0xb68 != 0, i.e. record word 780 == 0): shading normal = result of 0x5de8c0 [C 0x553d9f].
* Smooth off: shading normal = geometric normal of the hit triangle (out+0x60, saved by 0x5de8c0 at
  0x5dec95..0x5decc8 before it overwrites out+0x48) [C]. 0x5de8c0 still runs and its result is discarded.

## 2. The formula (0x5de8c0)

Frame on entry: ecx = G, arg1 = out, arg2 = tri. Stack base S = esp after the four pushes; arg2 = [S+0xb0].
ix = out+0x28, iz = out+0x2c (cell indices; the cell test uses the same two as the cell's lower x / z
bounds, 0x5dc96d `fild [out+0x28]`, 0x5dc98a `fild [out+0x2c]`) [C].

### 2.1 Height access and clamping

* 0x555700(G; i, j) [C]: `i < 0 -> 0; i >= N -> N-1` (0x555704..0x555717), same for j (0x55571d..0x55572c),
  returns `(double) grid[j*N + i]` (u16 zero-extended, 0x55573c `mov cx, word [eax+edx*2]`; `fild`).
* 0x5dee80(G; i, j) [C]: identical clamping, returns the u16 in ax.
* The centre of the first vertex is read inline with the same clamping (0x5de8d0..0x5de90c).

So every sample index is clamped separately to [0, N-1] (replicate border). There is no wrap, no mirror, no
test of the height against 0 or against the clip levels G+0x40 / G+0x48, and G+0x3c (symmetric) is not read
here [C: the routine reads only G+4 and G+0x38].

### 2.2 Per-vertex normal

For each of the four cell corners (i, j) = (ix, iz), (ix+1, iz), (ix, iz+1), (ix+1, iz+1), with
c = H(i, j) and H = raw u16 height as a double:

```
dXp = H(i+1, j) - c      dXm = c - H(i-1, j)      dZp = H(i, j+1) - c      dZm = c - H(i, j-1)
g.x = -dXm - dXm - dXp - dXp  = -2 * (H(i+1, j) - H(i-1, j))
g.y = 4.0                                  (literal high dword 0x40100000)
g.z = -dZp - dZm - dZm - dZp  = -2 * (H(i, j+1) - H(i, j-1))
n   = g * CMath::sqrtinv(g . g)
```

| corner | centre read | four differences | vector assembled | normalised | stored at |
|---|---|---|---|---|---|
| (ix, iz) n00 | 0x5de8d0..0x5de91f | 0x5de923..0x5de962 | 0x5de966..0x5de9a0 | 0x5de9a4 `call 0x5182a0` | S+0x60 / +0x68 / +0x70 |
| (ix+1, iz) n10 | 0x5de9b4 | 0x5de9d1..0x5dea10 | 0x5dea17..0x5dea3e | 0x5dea45..0x5dea93 (inline, see below) | S+0x78 / +0x80 / +0x88 |
| (ix, iz+1) n01 | 0x5dea9a | 0x5deab7..0x5deaf6 | 0x5deafa..0x5deb34 | 0x5deb38 `call 0x4a6700` (g.g), 0x5deb43 sqrtinv, 0x5deb4c..0x5deb70 | S+0x30 / +0x38 / +0x40 |
| (ix+1, iz+1) n11 | 0x5deb74 | 0x5deb91..0x5debd0 | 0x5debd4..0x5dec0a | 0x5dec12, 0x5dec1d, 0x5dec23..0x5dec4c | S+0x48 / +0x50 / +0x58 |

All [C]. Details:
* The import at 0x63c4bc is `?sqrtinv@CMath@@SANN@Z` (name read from the import table), `double
  CMath::sqrtinv(double)`; 0x5182a0 = normalise a 3-vector in place with it; 0x4a6700 = `v . v` [C].
  That it returns exactly 1/sqrt(x) (and not a table approximation) is [I] from the name.
* n10 is normalised inline: `x*x + z*z - (-16.0)` (0x5dea45..0x5dea4f, constant 0x62c7f8 = -16.0), sqrtinv,
  then `r*x`, `r*4.0` (constant 0x62c7f0 = 4.0), `r*z` [C]. Same result as the other three.
* The factor: (-2*dH, 4, -2*dH) = 4 * (-(HE - HW)/2, 1, -(HN - HS)/2): the exact central-difference
  normal of the surface y = H(x, z) with unit cell spacing and **raw** height units. Heights are not
  divided by 65535 and no object scale is applied before the normalisation [C].
* At the grid border the clamped neighbour equals the centre, so the difference becomes one-sided but is
  **still divided by 2** (the slope is halved, not a true one-sided difference) [C from the clamping].
* It is a plain 4-neighbour difference, not a Sobel filter and not an average of triangle normals [C].

### 2.3 Sign for the mirrored half

0x5dec25 `mov eax,[arg2]`, 0x5dec38 `cmp eax, 1`, 0x5dec5f `jle 0x5dec8a` (flags survive the x87
instructions between) [C]: when **tri > 1** the y components of all four vertex normals are negated
(0x5dec61..0x5dec84: S+0x68, S+0x80 (kept on the FPU stack), S+0x38, S+0x50). tri = 2 / 3 is passed only by
the symmetric-lattice cell test (0x5ddfcc `push 2`, 0x5de3cd `push 3`) [C]; that these are the two
triangles of the mirrored lower sheet is [I] (0x5dd440 was not read line by line).
For plain terrains tri is 0 or 1 and has **no effect at all** on the result: the diagonal of the cell does
not enter the shading normal [C].

### 2.4 Interpolation inside the cell

```
fx = out.P.x - ix        0x5dec50 fild [out+0x28] ; 0x5dec53 fsubr [out+0x78]
fz = out.P.z - iz        0x5dec56 fild [out+0x2c] ; 0x5dec59 fsubr [out+0x88]
a  = n00 + (n10 - n00) * fx          0x5dec91..0x5dece7   (a.y -> S+0x98, a.z -> S+0xa0)
b  = n01 + (n11 - n01) * fx          0x5decee..0x5decf8, 0x5ded07..0x5ded11, 0x5ded28..0x5ded32
n  = a + (b - a) * fz                0x5decfc..0x5ded02 (x), ..0x5ded25 (y), ..0x5ded46 (z)  -> out+0x48/0x50/0x58
n  = n * sqrtinv(n . n)              0x5ded4d..0x5ded8e
```
[C]. out.P (out+0x78 / +0x88) is the hit point in grid coordinates x' = x_local + N/2, z' = z_local + N/2
(the traversal only adds offsets to the local origin, 0x5da5bf..0x5da61d; the cell test stores
o' + t d' at 0x5dcb8c..0x5dcba2, 0x5dcc07..0x5dcc32) [C], so fx, fz are the fractional position in the cell,
both in [0, 1].

Order: normalise each vertex normal -> (negate y for tri > 1) -> bilinear over the **four** corners ->
normalise.

### 2.5 What else 0x5de8c0 writes [C]

| out offset | value | instructions |
|---|---|---|
| +0x60..0x74 | copy of the old +0x48..0x5c = geometric normal of the hit triangle | 0x5dec95..0x5decc8 |
| +0x48..0x5c | smoothed normal (grid = local frame, unit) | 0x5ded02..0x5ded8e |
| +0x168..0x17c | copy of +0x60 (geometric) | 0x5ded91..0x5dedc7 |
| +0x180..0x194 | copy of +0x48 (smoothed) | 0x5dedbb..0x5dedf7 |
| +0x110, +0x118 | P.x / N, P.z / N (parametric u, v) | 0x5dedfd..0x5dee1b |
| +0x120..0x134 | (1, 0, 0) | 0x5dee21..0x5dee41 |
| +0x138..0x14c | (0, 0, 1) | 0x5dee47..0x5dee65 |
| +0x198 | byte 1 (the "visible" byte of terrain-boolean.md) | 0x5dee6b |

### 2.6 Grid frame -> local -> world

* Grid frame and object-local frame differ by a translation only (terrain-boolean.md 2.2; 0x5da5bf..0x5da61d),
  so the normal is already a local-frame vector [C].
* World: 0x553eac `call 0x532d40` on this+0x168 returns the cached **inverse** object matrix (0x532d40:
  if bit 2 of [+0xf8] is clear, 0x604cb0 -> 0x5c8a60 (determinant 0x5c83c0, 1/det, adjugate) is copied to
  +0x280 and the bit set) [C]. The same matrix transforms the ray into the local frame: 0x553b44..0x553b5c
  `0x5e79b0(ctx, inverse, forward)` -> 0x5c8c00 (point, `out.x = x*m[0] + y*m[3] + z*m[6] + ...`, row-vector
  convention) [C].
* 0x5c8ba0(M; out, n) [C]: `out.x = m[0]*n.x + m[1]*n.y + m[2]*n.z; out.y = m[3..5] . n; out.z = m[6..8] . n`
  (doubles at M+0, +8, ... +0x40). With points going through as row vectors (p_local = p_world * A), this
  column product `A * n` is the transpose of A applied to n: the **inverse-transpose of the forward matrix**,
  the correct normal transform for any scale, including a negative y scale (the sign of the y row carries
  through; nothing is special-cased) [C for the index pattern, I for "A is world->local" beyond its use on the ray].
* Then normalised: 0x553eb8..0x553f30 (shading), 0x553f43..0x553fb4 (geometric) [C].
* For an axis-aligned box whose local extents (N cells, 65535 raw units, N cells) map to (sx, sy, sz):
  `n_world ~ (n.x * N / sx, n.y * 65535 / sy, n.z * N / sz)`; sy is signed [I: the N and 65535 are the
  local extents of terrain-boolean.md 2.2 and of the port's `grid_scale`; open point 1].

## 3. Special handling

| question | answer |
|---|---|
| clip levels (G+0x40 / +0x48) | not read by 0x5de8c0; heights at or outside the clip levels enter the differences like any other [C] |
| zero heights | no test; a zero neighbour is an ordinary sample [C] |
| grid border | each index clamped to [0, N-1]; difference still over 2 cells (slope halved) [C] |
| cell diagonal | irrelevant for the shading normal of plain terrains (bilinear over 4 corners; tri only selects the y sign for tri > 1) [C] |
| symmetric lattice | tri = 2 / 3: y of the four vertex normals negated before the blend [C]; mapping of 2 / 3 to the lower sheet [I] |
| sign convention | geometric normal: +y of the local frame for tri 0 / 1 (terrain-boolean.md 2.3); shading normal: y component of every vertex vector is +4 -> also local +y [C]. Neither depends on the ray direction: a ray arriving from below gets a normal pointing away from it |
| flip toward the viewer | not in 0x5de8c0, not in 0x5539b0 (after 0x553fb4 the routine only copies, 0x554059..0x5541ba) [C]. Only later, 0x5e2725..0x5e27d2: if (world geometric normal ctx+0x150) . V < 0 the **shading** normal is negated and written back to ctx+0x168; the geometric one is left as is [C, see terrain-boolean.md] |
| world y negative scale | handled by the inverse-transpose only; local +y then points to world -y and the 0x5e2725 flip decides the final side [C / I] |
| hit cache | 0x5539c8..0x553b26: when ctx+0x30/+0x34 match this+0xb1c/+0xb20 and the cached t (this+0xb70) lies in (ctx+0x40, ctx+0x48), the cached `out` fields this+0xb70..0xbbc (t, shading, geometric, point) are reused; they then go through the same smooth switch and transform (0x553d7f) [C]. Filled at 0x5541bd.. when the found t is >= ctx+0x48 [C] |

## 4. Difference from the port, and pseudo-code

Port (crates/reborn-core/src/terrain.rs `HeightField::local_normal`, crates/reborn-core/src/scene.rs
`TerrainShape::new` / `TerrainShape::intersect`):

1. Vertex vector `(-N*(hE-hW)/dx, 1, -N*(hN-hS)/dz)` in the unit-box frame (h in 0..1), **not normalised**;
   dx, dz = number of cells actually spanned (2 inside, 1 at the border).
2. Interpolated **barycentrically over the three vertices of the hit triangle** (`nl = n_a*(1-u-v) + n_b*u + n_c*v`).
3. `nw = normalize(nl.x/sx, nl.y/sy, nl.z/sz)`.

Bryce:

1. Vertex vector `(-(HE-HW)/2, 1, -(HN-HS)/2)` with H = 65535*h, **normalised to unit length in the raw
   local frame** before any interpolation. This is the decisive difference: the port's blend is linear in
   the gradient (weights w_k); Bryce's is a blend of the world-space vertex directions with weights
   `w_k / L_k`, `L_k = sqrt(1 + (65535*gx_k)^2 + (65535*gz_k)^2)`, gx = (hE-hW)/2 in 0..1 units. A flat vertex
   (L = 1) outweighs a cliff vertex (L of the order 10^4) by that factor.
2. **Bilinear over the four cell corners**, whichever triangle was hit. (On a hit in triangle 2 the port
   uses p10, p11, p01; Bryce still includes p00.)
3. Border: neighbour index clamped, divisor stays 2 (port: divisor 1, i.e. twice Bryce's slope there).
4. Same inverse-transpose to world and final normalisation (the intermediate normalisation at 0x5ded4d has
   no effect on the direction).

Pseudo-code (h(i, j) in 0..1, grid size N, hit cell (ix, iz), fractional position (u, v) = (fx, fz) in
[0, 1], box (sx, sy, sz), sy carrying the sign of the object's y scale):

```
K = 65535.0
cl(i) = min(max(i, 0), N - 1)
H(i, j) = K * h(cl(i), cl(j))                      // exactly the stored u16 value

vertex_normal(i, j):                               // 0x5de8d0..0x5dec4c
    gx = -2.0 * (H(i + 1, j) - H(i - 1, j))
    gz = -2.0 * (H(i, j + 1) - H(i, j - 1))
    r  = 1.0 / sqrt(gx*gx + 16.0 + gz*gz)
    return (gx * r, 4.0 * r, gz * r)

shading_normal(ix, iz, u, v):
    n00 = vertex_normal(ix,     iz)
    n10 = vertex_normal(ix + 1, iz)
    n01 = vertex_normal(ix,     iz + 1)
    n11 = vertex_normal(ix + 1, iz + 1)
    // symmetric lattice, lower sheet only (tri > 1): negate the y of all four      0x5dec5f
    a  = n00 + (n10 - n00) * u
    b  = n01 + (n11 - n01) * u
    nl = normalize(a + (b - a) * v)                 // local frame: x, z in cells, y in raw units
    // inverse-transpose of local -> world; axis-aligned box:
    return normalize(nl.x * N / sx, nl.y * K / sy, nl.z * N / sz)
    // no facing flip here; later: if dot(world geometric normal, -ray.dir) < 0 { shading = -shading }  (0x5e2725)
```

Equivalent form in the port's units (h in 0..1, no raw-unit vectors), convenient for `TerrainShape::new`:
```
per vertex:  gx = (h(i+1,j) - h(i-1,j)) / 2 ;  gz = (h(i,j+1) - h(i,j-1)) / 2        (clamped indices)
             L  = sqrt(1 + K*K*(gx*gx + gz*gz))
             m  = (-K*gx / L, 1 / L, -K*gz / L)                    // store this instead of the unnormalised vector
at the hit:  nl = bilinear(m00, m10, m01, m11; u, v)
             nw = normalize(nl.x * N / sx, nl.y * K / sy, nl.z * N / sz)
```
(The port's existing final step divides by the size with the port's vertex vector scaled so that the box is
the unit cube; with m as above the factors are N/sx, K/sy, N/sz. Dividing all three by K gives
`(-gx/L * N/sx, (1/L) / sy, -gz/L * N/sz)`, i.e. the port's own vertex vector `(-N*gx, 1, -N*gz)` divided
by L and then by the size as now: **the minimal port change is "divide each stored vertex normal by L, use
the clamped /2 difference at the border, and blend the four corners bilinearly"**.)

u, v must be the cell-fractional coordinates (x' - ix, z' - iz), not triangle barycentrics: in the port's
triangle 1 (p00, p10, p01) they coincide with (u, v) of `tri_hit`; in triangle 2 (p10, p11, p01) they
do not. The simplest is to recompute `fx = o.x + d.x*t - cx`,
`fz = o.z + d.z*t - cz` from the hit point, as Bryce does (0x5dec50..0x5dec59).

## 5. Worked example: a cliff

Heights constant in z: h = 0.1 for x <= 10, h = 0.9 for x >= 11. Hit on the upper plateau in cell
[11, 12] x [5, 6] at (u, v) = (0.25, 0.5). Raw heights 6553.5 / 58981.5 (taken unrounded for the example;
the real grid holds integers). Illustrative box: N = 256, sx = sz = 40, sy = 10 (not read from a scene).

Bryce:
```
vertices x = 11 (n00, n01):  HE - HW = H(12) - H(10) = 0.8 * 65535 = 52428
    g = (-104856, 4, 0)  ->  n = (-0.99999999927, 3.8147555e-5, 0)
vertices x = 12 (n10, n11):  HE - HW = H(13) - H(11) = 0  ->  n = (0, 1, 0)
bilinear, u = 0.25 (v drops out):  0.75 * n(x=11) + 0.25 * n(x=12) = (-0.75, 0.2500286, 0)
normalised (local, raw frame):     (-0.948672, 0.316260, 0)
world: (-0.948672 * 256/40, 0.316260 * 65535/10, 0) = (-6.0715, 2072.6, 0)
       -> normalised (-0.0029294, 0.9999957, 0)        tilt from vertical 0.168 degrees
```
Port:
```
vertices x = 11:  local_normal x = -(0.8) / (2/255) = -102.0, times k = 256/255 -> (-102.4, 1, 0)
vertices x = 12:  (0, 1, 0)
triangle 1 (u + v = 0.75 <= 1): weights p00 = 0.25, p10 = 0.25, p01 = 0.5  ->  x = 11 vertices 0.75
    nl = (-76.8, 1, 0)
world: (-76.8/40, 1/10, 0) = (-1.92, 0.1, 0) -> normalised (-0.998646, 0.052013, 0)   tilt 87.02 degrees
```
Tilt from vertical across that cell (same box), u = distance from the cliff-top vertex in cells:

| u | Bryce | port |
|---|---|---|
| 0 | 87.763 | 87.763 |
| 0.0001 | 81.948 | 87.763 |
| 0.001 | 43.222 | 87.761 |
| 0.01 | 5.502 | 87.740 |
| 0.1 | 0.503 | 87.515 |
| 0.25 | 0.168 | 87.019 |
| 0.5 | 0.056 | 85.533 |

General closed form for this configuration: `tan(tilt) = (1-u) / (u + (1-u)/L) * (N*|sy|) / (65535*sx)` in
Bryce, against `(1-u) * 0.4*N * |sy| / sx` in the port; the 45-degree point in Bryce is at
u ~ N*|sy| / (65535*sx) (here 0.00098 of a cell). The cliff cell itself ([10, 11]) has both vertex columns on
the jump (x = 10: H(11) - H(9) = 52428 too) and is shaded with the horizontal normal over its whole width in
both programs. Net effect: in Bryce the cliff-shaded band is exactly the cliff cell; in the port it spreads
over the two neighbouring cells as well (about three cells instead of one).

## 6. Constants and fields

| address / offset | value | use |
|---|---|---|
| 0x62c7f8 (f64) | -16.0 | subtracted from x^2 + z^2 for n10's squared length (0x5dea4f) |
| 0x62c7f0 (f64) | 4.0 | y of the unnormalised vertex vector (n10, 0x5dea7f); the other three use the literal 0x40100000 (0x5de974, 0x5deb0c, 0x5debdc) |
| 0x63c4bc (import) | `?sqrtinv@CMath@@SANN@Z` | 1/sqrt |
| 0x628fd8 (f64) | 65535.0 | clip level scale only (0x553c9b); **not** used by the normal code |
| 0x555700 | fn | clamped height as double |
| 0x5dee80 | fn | clamped height as u16 |
| 0x5182a0 / 0x4a6700 | fn | normalise in place / squared length |
| 0x5c8ba0 | fn | `out = M3x3 * n` (normal transform with the inverse matrix) |
| 0x532d40 | fn | cached inverse object matrix (transform object at this+0x168, cache +0x280, valid flag 0x4 of +0xf8) |
| G+4 | N | grid size |
| G+0x38 | u16* | height grid, row j at j*N |
| out+0x28 / +0x2c | ix / iz | hit cell |
| out+0x40 | t | |
| out+0x48 | f64 x3 | geometric normal on return from the triangle test; **shading normal after 0x5de8c0** |
| out+0x60 | f64 x3 | geometric normal after 0x5de8c0 |
| out+0x78 / +0x80 / +0x88 | f64 | hit point, grid coordinates |
| out+0xb0 | byte | collect (all-hits) mode |
| out+0x168 / +0x180 | f64 x3 | copies of geometric / shading normal |
| out+0x198 | byte | set to 1 |
| this+0xb68 | byte | smooth (1 = use the 0x5de8c0 result) |
| this+0xb70..0xbbc | | cached out+0x40..0x8c of the last far hit |
| ctx+0x150 / +0x168 | f64 x3 | world geometric / shading normal (hit record +0x28 / +0x40 with the record at ctx+0x128) |
| ctx+0x1e0 / +0x1f8 | f64 x3 | local geometric / shading normal |

## 7. Open points

1. **Local -> world factors** (N/sx, 65535/sy; N versus N-1; sign of sy). The formula above does not depend
   on them, the worked numbers do. Read: break at 0x553eb3 (ecx = eax = inverse matrix), dump 12 f64 at eax
   for a terrain of known size; m[0] should be N/sx, m[4] 65535/sy.
2. **Runtime confirmation of the blend.** Break at 0x5ded91 (single-hit path: reached from 0x5dd42e): print
   out (esi) +0x28, +0x2c (i32), +0x78, +0x88 (f64), +0x48 x3, +0x60 x3, and the four vertex normals at
   esp+0x60, esp+0x78, esp+0x30, esp+0x48 (3 f64 each). On a brycetitleart letter edge expect two of them
   ~(+-1, 1e-4, 0) and the result y close to the flat vertices' weight.
3. **sqrtinv exactness.** `CMath::sqrtinv` lives in another module (import); if it is a table or a
   single-precision approximation the vertex y of steep vertices (the ~4e-5 terms) could differ in the low
   digits. Read: step over 0x5de9a4 with a known vector and compare with 1/sqrt.
4. **Symmetric lattices.** 0x5dd440 was not read line by line; that tri 2 / 3 are the mirrored sheet and
   that out+0x28 / +0x2c / +0x78 / +0x88 mean the same there is inferred. Read: disassemble 0x5ddc00..0x5de3e3
   or break at 0x5dec5f on a 'symh' terrain and look at arg2 against the hit's y.
5. **Caps and walls** (b60 != 0): 0x551960 (called at 0x553d14 with the same `out`) can replace the hit and
   its normals; not decoded here (b60 = 0 in the scenes at hand).
6. **How out+0x28 / +0x2c are filled** by the DDA 0x5dae50 was not read; only their use as the cell's lower
   bounds in 0x5dc8c0 (0x5dc96d, 0x5dc98a) and as ix / iz in 0x5de8c0. For a hit exactly on a cell border the
   cell chosen by the DDA decides which four corners are blended (the result is continuous across the
   border anyway, since the shared corners get weight 1 in total).
