# The original's new stone (Create palette)

Ported as `mesh::bryce_stone` / `bryce_stone_of` and checked with
`cargo run -p reborn-core --example stoneproto -- <saved.br3>` against five first stones of
sessions of the original (real/ns_sto, st_1 .. st_4): faces equal, vertices equal to 2.2e-16,
t2 equal, and the normals (count, values to single precision, index in every face).

## Command 0x41a140

1. `0x5b8d10` constructs the mesh object (0xed0 bytes), added to the scene with `0x528190`.
2. `0x5c0230` builds the shape (below). Nonzero return = failure.
3. `0x5c2fa0` packs the mesh.
4. `0x41d1f0(2, &mat)` picks the material from Rocks&Stones (lab-preview.md), `0x5bcb70` sets it.

## Shape builder 0x5c0230 (body from 0x5c02e0)

Two random sources: `G()` = the Axiom-table generator `0x44ba60` on the state returned by
`[0x63c4e8]` (the one the material pick uses), and `rand()` = `[0x63cba4]`, the C library's.
In order:

| draw | use |
|---|---|
| `G()` | base type = `(!G) & 1`: 0 = sphere `0x5c06f0`, 1 = cube `0x5c0bb0` |
| `rand()` | seed = ftol(r / 32767 x 32768) |
| `rand()` | a = 0.66 + 0.34 r / 32767 (blend) |
| `rand()` | n = ftol(250 + 150 r / 32767 + 0.5) |
| `rand()` | b = 0.6 + 1.4 r / 32767 |
| `G()` > 0 (signed) | segments 12 -> 32 |
| `G()` > 0 | segments -> 24 (overrides) |
| `G()` > 0 | segments -> 16 (overrides) |

So the material pick is the generator's fifth draw of a stone, as lab-preview.md found.

Base type 0, `0x5c06f0(seg)`: n = min(seg, 32) meridians at angles i x 2 pi / n
(`CMath::_2pi_`), h = n / 2. Vertex 0 the lower pole at latitude -1.5707963268 (0x62c0b8),
then rings l = 1 .. h - 1 at latitude l pi / h - 1.5707963268 (`CMath::pi_`), n vertices each
(cos lon cos lat, sin lat, sin lon cos lat), then the upper pole at +1.5707963268. Faces:
the lower fan, for c in 0 .. h: (2c + 1, 0, 2c + 2), (2c + 2, 0, (2c + 3) mod n); between
rings l and l + 1 (l = 1 .. h - 2) each cell (v, v + 1, v + n + 1, v + n), the ring's last
wrapping to its first, through `0x5c1500`; the upper fan with L the last ring's first vertex
and T the pole: (L + 2c, L + 2c + 1, T), (L + 2c + 1, L + (2c + 2) mod n, T).

Base type 1, `0x5c0bb0(seg)`: k = clamp(seg / 4, 4, 16); a cube of k points a side, -1..1:
for each row j (y = 2 j / (k - 1) - 1) a ring of 4 (k - 1) points starting at (-1, y, -1)
along +x at z = -1, then +z at x = 1, then -x at z = 1 (1 - 2 i / (k - 1)), then -z at
x = -1; then the inner points of the bottom and of the top, z outer, x inner. Cells through
`0x5c1500`: the sides row by row round the ring (ring[j][i], ring[j][i + 1], ring[j + 1][i + 1],
ring[j + 1][i]); the bottom, z outer, (G[z][x], G[z + 1][x], G[z + 1][x + 1], G[z][x + 1]); the
top (T[z][x], T[z][x + 1], T[z + 1][x + 1], T[z + 1][x]).

Cell `0x5c1500(a, b, c, d)`: v = ftol(rand() / 32767 x 32768 + 0.5); v > 20000: faces
(d, a, b), (b, c, d); v > 10000: (a, b, c), (c, d, a); else a new vertex m = (a + b + c + d) / 4
(appended) and (a, b, m), (m, b, c), (c, d, m), (m, d, a).

Displacement `0x5c1840(seed, b, n, a)`:

* yscale = 0.7 rand() / 32767 + 0.3 (one more `rand()`), applied to y at the end.
* for each vertex p: u = p / |p| (`[0x63c4bc]`); `0x5c1720(&u, seed, b, n, &out)` gives an
  integer `out`; d = (1024 - out) / 1024; q = d u; if a < 1: q = p + a (q - p); the vertex
  becomes (q.x, q.y x yscale, q.z).
* `0x5c1720(&u, seed, b, n, &out)`: s = seed / 1024; P = (u.x b + s, u.y b - s, u.z b);
  acc = N(P) + 2 N(P / 2) + 2 N(P / 4) with N = `0x5ac460` in mode 2 (the smoothed lattice
  value noise, `bnoise::noise(pm, 6, ..)`); out = ftol(n acc), and 1800 - out when above 900.

Finishing, from 0x5c0514: the vertices' box (`0x4128b0`, `0x5ca740` per vertex), widened by
1 % of its size each way (`0x5c3820(0.01)`: the record's box at 0x294), then `0x5be0c0`,
`0x5bec00`, `0x5be340(85.0)` (0x5c0651 pushes the double 85), `0x5bf110`. These were not read;
the vertices and faces are not changed by them, and the normals they leave follow from the
saved records: each face corner's normal is the mean, not made unit, of the unit normals
(b - a) x (c - a) of the faces round its vertex that lie within 85 degrees of the corner's
own face (all 2,454 corners of real/ns_sto and st_1; the widest taken in at 84.91 degrees,
the nearest left out at 85.09); corners of one vertex with the same set share a normal, and
normals are numbered as the faces' corners first need them. The command then places the stone at (0, -2 box.lo.y, 0) less the vertices' box
centre, under a first matrix of 2.

## The saved record (real/ns_sto, "Stone 1")

C3dTriMeshType2, 15756 bytes: 73 vertices, 98 normals, 142 faces of 76 bytes; M1 = 2 I,
M2 = I, t2 = (0.01355021438596049, 0.6360870194882333, 0.055286382301805825).
Word 0x110 = 0x02040000 (0 on the duck's skull), family 0x14 and colour 0x7e0039 at 0x1dc and
0x1e0, 2 at 0x280, the counts at 0x284, 0x288, 0x28c, the box at 0x294. Faces: three vertex
indices, three normal indices, three texture-coordinate indices (whatever was in memory:
there are no texture coordinates), the face's unit normal as three doubles, then 2, 2, 2, 1.
Written by ours as `br3::stone_record`.
