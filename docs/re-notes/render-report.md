# Render Report counters (static reading, not yet probed live)

Form: "reportrender.dat" (string 0x6301cc, name table 0x6221e4, loaded into the forms
holder at +0x100 by 0x437f42).

Filling: 0x4d4660(this = report form, arg1, arg2 = stats block) stores the block at
form+0xd4 and calls 0x4d4690. The two callers (0x427fb2, 0x42e387) pass `doc + 0x3ec`,
so the counters live in the document, block of 64-bit integers:

| block offset | doc offset | use in 0x4d4690                                    |
|--------------|------------|----------------------------------------------------|
| +0x00        | 0x3ec      | first row, as a 32-bit value (0x4d4c70)             |
| +0x04        | 0x3f0      | second row, 32-bit                                  |
| +0x08        | 0x3f4      | 64-bit, also divided by pixels for its share        |
| +0x10        | 0x3fc      | 64-bit, with share                                  |
| +0x18        | 0x404      | 64-bit                                              |
| +0x20        | 0x40c      | 64-bit, with share: counted on an object test hit   |
| +0x28        | 0x414      | 64-bit, with share: counted on an object test miss  |
| +0x30        | 0x41c      | 64-bit                                              |

Shares are worked at 0x4d46ad..0x4d46ff (fild/fdiv by the pixel count) and printed with
0x4d4d90 ("%.2f mil" at 0x6336fc above a threshold, else the integer, 0x633738).

The hit and miss counters are bumped inside each object type's own intersection routine,
through the ray's pointer to the block (`[ray + 0x94]`), e.g. 0x548226 (miss, returns
al = 0) and 0x54869b (hit, returns al = 1). Other sites: 0x537b93, 0x53a89b, 0x54b323,
0x54b798, 0x599412, 0x59d4cb, 0x59d516, 0x5b7028, 0x5b9860, 0x5bb40f, 0x5bb472.
So the original counts one hit or miss per object a ray is tested against, not per ray,
which is why two planes give attempts = 2 x rays. (Some types add through a register that
holds 0, e.g. the plane at 0x584f1d and the sphere at 0x59b4e7 / 0x59b5f8 / 0x59b67b /
0x59b6c3 / 0x59b6fa.)

## Which objects a ray is tested against

Live (real/repprobe.sh, real/rp_sph2): the start-up document (ground plane) with one sphere,
Ctrl+R. Block: pixels 172800, AA 1401, primary 182607, shadow 93751, rays 276358, hits
102781, misses 193377, attempts 296158. Per site: ground hits 95248 (0x584f1d), sphere hits
7533, sphere misses 8416 + 3851. So the ground is tested by every ray and the sphere by
19800 of them.

The objects sit in a k-d tree (traversal 0x5f3540: node +0x38 split axis, +0x40 / +0x44
children, leaf +0x5c object list with +0x74 entries; the call through vtable +0x14c at
0x5f391f is skipped when the object's +0xb14/+0xb18 already holds the ray's id +0x30/+0x34,
so an object is tested once per ray). real/kdprobe.sh dumps it: with one sphere and with two
made in a row it is a single leaf, box (-1.02, -0.02, -1.02) .. (1.02, 2.02, 1.02) = the
sphere's box padded by 1% of its size on each side. Planes are not in the tree.

Rule (Scene::test_counts): planes first, each a hit if met nearer than the nearest hit so
far; then the tree's objects whose padded box the ray enters before that nearest hit, in
order of entry. Ours with this rule: sphere 19800 tests, hits 102781, misses 193377; two
spheres hits 102781, misses 213177, attempts 315958 (real/rep_2sph); water and a radial
light 472539 / 1.57 mil / 2.04 mil against 472514 (the 2 AA pixels that differ). How the
tree splits when objects lie apart is not read yet; where a leaf holds objects beyond the
hit, ours, testing in box order, may count fewer.
