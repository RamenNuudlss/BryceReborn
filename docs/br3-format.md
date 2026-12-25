# Bryce 3D scene format (.br3): working notes

Worked out from the 54 sample and tutorial scenes on the Bryce 3D CD. Status markers:
**confirmed** = holds across all samples, **likely** = fits the data seen so far, **unknown** = not decoded yet.

## Container: MetaTools "CCmF" composite file (confirmed)

The whole container is **big-endian**, including files saved on PCs.

| Offset | Contents |
|---|---|
| 0x000 | ASCII banner `CCmF - Universal - Axiom - AGP - Composite File Management System ...` |
| 0x200 | `Resource Composite File` |
| 0x290 | First block table |

The file is a small block filesystem. Every block starts with a 12-byte header:
`u32 alloc` (size + 12), `u32 size`, `u32 extra`.

**Block tables** form a linked list starting at 0x290. For a table block, the header's `extra`
word holds the file offset of the next table (0 = end). The payload is `size / 12` entries of
`(u32 flag, u32 size, u32 offset)`, each pointing at a block header. **Table n, entry j describes block id `128·n + j + 1`.**
Large scenes chain 4 or more tables.

**Block 17** is the class registry: 32-byte records of `char name[16]`, `u32 metaId`, `u32 listId`, then 8 bytes of padding.

**Instance list** (`listId`) is an array of 60-byte slots:
`u32 ptr (stale Mac/PC memory address)`, `u32 metaId`, `u32 dataId`, `char name[32]`, 16 bytes more.
Unused slots hold leftover memory from the original program, so a valid slot needs in-range ids and a printable name.

## Object records (confirmed for placed objects)

Records are raw C++ structs in the **saving machine's byte order**: Mac scenes are big-endian and PC scenes little-endian.
Pointers inside records and in object-list entries follow the record's order too; a new object copied into a Mac scene (`br3write::add_object_from`) writes its material, track and root-list pointers big-endian. Before, duck.br3 dropped new objects on save ("can't save Sphere 2 yet"); now real Bryce opens our saved duck with the new sphere in place and selected (real/lk_ours).
Placed objects carry the 4CC `base` at 0x114: `base` means big-endian, `esab` little-endian. Cameras, skies and suns have no tag,
so use the byte order of the scene's other objects.

| Offset | Type | Meaning |
|---|---|---|
| 0x008 | char[] | object name |
| 0x114 | 4CC | `base` family tag |
| 0x11c | f64[3][3] | M1, local matrix (row vectors) |
| 0x164 | f64[3] | t1 |
| 0x17c | f64[3][3] | M2, world matrix (row vectors) |
| 0x1c4 | f64[3] | t2 |

`world = (local·M1 + t1)·M2 + t2`. Primitives live in the unit cube [-0.5, 0.5]³ (sphere radius 0.5, and so on).

### Record sizes per class (confirmed)
C3dBaseSky 1344 · C3dSunLight 896 · C3dBaseCamera 808 · C3dBaseMaterial 976 · C3dTexture 1588 ·
C3dSphere / C3dCube / C3dSlab / C3dCylinder / C3dCone / C3dPlane 640 · C3dTorusType 668 · C3dGroupType 644 ·
CPictTexture 636 · C3dHeightField 900 + 2·N² · C3dCImage and C3dTriMeshType2 variable.

### C3dHeightField (confirmed)
900-byte header, then an N×N grid of u16 heights (N = 128, 256 or 512). The local bounds at 0x288
are (-128, -32768, -128) to (128, 32768, 128), and M1 = diag(1/256, 1/65536, 1/256) maps the grid into the unit cube.
Rows go along z, columns along x.

| At | Word | |
|---|---|---|
| 0x2d0, 0x2d8 | f64 | the clip altitudes, 0 to 1 of the height (−0.00001 and 1.00001: all of it) |
| 0x2e0 | u32 | the grid's side |
| 0x2e4 | u32 | 1 for a symmetrical lattice |
| 0x2e8, 0x2ec | tag, u32 | "rle_" / "_elr" and the packed size |
| 0x304 | u32 | closed sides that show: 1 floor, 2 lid at the upper clip altitude, 4 / 8 walls at high / low x, 0x20 / 0x10 at high / low z. The Terrain Editor's "Solid" sets or clears all six (0x4ea9d9) |
| 0x308 | u32 | the same six, made for booleans; they show only where 0x304 has them (0x5525e0). New terrains have 0x3f |
| 0x30c | u32 | not 0: "Smooth" is off, each triangle is shaded with its own normal |

A side counts only where the terrain is behind it: under the surface's triangle and between the clip
altitudes (0x551960, 0x5deed0). All sample terrains have 0 at 0x304 and 0x30c; only kairock has 0x3f at 0x308.

### C3dBaseCamera (likely)
Placement as above. M2 rows are right/up/forward, and t2 is the position. 0x2d4 = field of view in radians
(1.0472 = 60°), **likely** horizontal. The render camera is the one named `perspective`. `director` holds the camera keyframes.

### C3dSunLight (likely)
0x35c = f64[3] direction toward the sun.

### Unknown so far
* C3dBaseSky: colours, cloud cover, haze, fog, moon (the user guide's Sky & Fog chapter names every control)
* C3dBaseMaterial / C3dTexture: Materials Lab channels and procedural texture graphs
* Animation tracks: the `Obj_e*`, `Cam_e*`, `Sky_e*` and `Mat_e*` classes (keyframed properties)
* C3dGroupType, C3dTorusType, C3dTriMeshType2, C3dCImage (picture objects), CPictTexture
* `brycedocset` (document / render settings)

---

## Session 2 findings (verified against the original Bryce 3D running under Wine)

### Getting the original running (tools/)
* `is3.py` + `blast.py` extract the InstallShield 3 `data.1` archive (PKWARE DCL implode). All 93 program files decompress with matching sizes.
* Bryce 3D 1997 runs under Wine 9 (32-bit prefix). Launch it with a clean environment (`tools/reference/w.sh`); a large environment overflows the 32-bit startup stack.
* The registration screen checks for the CD: Bryce looks for `D:\Onyx\Cocos.dxf` on a CD-type drive. Mapping the user's CD files as drive D: (type cdrom) passes it.
* `tools/reference/bryce_render.sh` drives File → Render to Disk with xdotool. `compare.py` and `geocmp.py` build side-by-side and edge-correlation comparisons against those references.

### Container (corrections)
* Block tables are a **linked list**: the table at 0x290 has header (alloc, size, next-table offset). Table n, entry j describes block id `128·n + j + 1`. Big scenes chain 4 or more tables.
* Slot names in instance lists can be stale. Use the name inside the record (offset 8). Accept a slot when its pointer is non-zero and its ids are in range.
* Slot word 0 is the object's runtime pointer. `C3dObjList` / `C3dRootObjList` records list children as (8-char tag such as `3dobsphr` or `lghtcone`, pointer). Resolving those pointers through the slots gives the scene hierarchy and group membership.
* Block ids follow creation order. An object's **tracks come immediately before** its record, and its **material immediately after**.

### Byte order is per record
Mac scenes re-saved on a PC mix byte orders: objects can be little-endian while the sky stays big-endian. Detect it per record by scoring field plausibility.

### Animation tracks (`Obj_e*`, `Cam_e*`, `Sky_e*`, `Mat_e*`)
Layout: 156-byte header (key count at +8), then keys of `[f64 time (absent on key 0)][u32 kind][32 bytes interpolation][value]`.
Values: Position = 3 doubles, Orient = quaternion (x, y, z, w), Scale = 3 doubles, Cam_eCraOrient = (pitch, yaw, bank).
On load Bryce evaluates keyframes at time 0. The record holds the pose at whatever time was current when saved.
**Verified:** world-matrix rows = diag(Scale) · R(quaternion); t2 = Position (error 0.0 against records).

### Camera
* The render camera is the first `perspective` record. 0x284 / 0x28c / 0x294 = pitch / yaw / bank. 0x2d4 = FOV (rad).
  0x2fc / 0x304 = 2D zoom (multiplies the image plane). 0x2ec / 0x2f4 = 2D pan (half-image units, X mirrored), fitted to references.
* Remaining discrepancy: an FOV scale of about 0.7 fits *old canyon* best. Calypso (800×460) is still unresolved.

### Sky (C3dBaseSky), values confirmed by matching tracks
272 level · **280 sky colour** (used in custom mode; "Soft Sky" seems to use 404) · 292 cirrus/cloud colour · 320 cover · 328 amplitude ·
336 frequency · 368 base colour · 380 horizon colour · 392 dome colour · 404 default sky colour · 416 shadow intensity ·
424 ambient colour · 436 ambient intensity · 444 haze colour · 456 haze amount · 464 fog colour · 476 fog height · 484 fog amount ·
680+ moon, rings, rainbow, wind. Colours are 3 floats; scalars are doubles.
Haze model fitted to references: zenith haze fraction is about 1 − e^(−0.58·amount).
**Unknown:** the sky-mode field (Soft / Darker / Custom / Atmosphere Off), which decides whether 280 or 404 is the sky colour.

### Sun (C3dSunLight)
860 = f64[3] direction · 644 = 3f sun (light) colour · 848 = 3f halo colour.

### Material (C3dBaseMaterial, 976 bytes; same layout on PC and Mac)
Colour slots 56 bytes apart: 300 diffuse · 356 ambient · 412 specular · 468 specular halo · 524 transparent · 872 volume.
Values at 580 + 40·k (float): diffusion, ambience, specularity, transparency, reflection, bump, metallicity, (halo/density). 884 = refraction index.
Semantics of the two floats after each value (+4, +8) are unknown; most likely texture-channel weights (A/B/C).
**Not yet decoded:** C3dTexture procedural textures, which drive most terrain and sand looks.

## Session 3 findings

### Tracks override records
Every animatable property has a track (one key if not animated), written just before its
owner record. The time-0 key value overrides the record field; patching a record without its
track has no effect.

### Triangle meshes (C3dTriMeshType2)
- Header at 0x280: u32 [2, nv, nn, nf]; bbox 6×f64 at 0x294.
- From 0x35c: nv vertices (3×f64), then nn normals (3×f64), then UVs (2×f32 each,
  count = gap / 8), then nf faces of 76 bytes ending exactly at the end of the record.
- Face: v0 v1 v2 (u32), n0 n1 n2 (u32), uv0 uv1 uv2 (i32, -1 = none), face normal (3×f64), pad.
- Vertices are in object space; world = M2·(M1·v + t1) + t2 (no unit-cube scaling).

### Compressed terrains
A heightfield with the tag "rle_" at 0x2e8 stores the compressed byte count at 0x2ec, the
grid side at 0x2e0, and big-endian (count u16, height u16) runs from offset 900 (Mac byte
order even in PC files). The run counts sum to side².

### Groups
A group entry in an object list points to a C3dObjList whose slot pointer equals the
C3dGroupType's pointer. Members are stored group-local; world = group placement ∘ member
placement, applied up the chain. The C3dGroupType placement uses the same offsets as
primitives (no "base" tag; byte order by plausibility).

### Camera
- FOV spans the image diagonal (60° → horizontal half-width 0.8·tan 30° at 4:3).
- Pan is in half-image units: (sx + pan.x·−2)·hx·zoom, (sy + pan.y·2)·hy·zoom.
- Live camera: the C3dBaseCamera that owns the Cam_e tracks. If it is still at the factory
  pose (−10, 3, 10), the document was saved in Director's view, and the first "director"
  record renders.

## Procedural textures (C3dTexture), session 4

Runtime texture object = record bytes from 0x1f8. Verified against the original evaluator.

- +0 component count (1..3); +4 outputs (bit 1 value, bit 2 colour, bit 4 bump);
  +8 / +0xc blend mode A→B / →C; +0x2c texture filter (type, n, gain f32, bias f32),
  enabled by +0x418 bit 0; +0x3c texture colour map; +0x380 last result (colour, bump, value);
  +0x400.. operator/channel parameters.
- Components at +0x50, +0x160, +0x270 (0x110 each): +0 flags (bit 1 = has colour),
  +4 bump, +8 noise word, +0xc..+0x1c angles/scales (ints in the file), +0x20 turbulence noise
  word, +0x24 turbulence amount (×0.1), +0x28..+0x38 turbulence angles/scales, +0x3c filter,
  +0x4c colour map (mode, three 0x00RRGGBB colours at +8/+0xc/+0x10), +0x60 3×3 matrix,
  +0xb8 turbulence matrix.
- Noise word: bits 0–1 dimension mode, bits 2–7 noise type (27 types), (w>>8)%10 octaves,
  (w>>8)/10 octave accumulator (13 kinds).
- Implemented: all 27 noise types, 13 accumulators, 14 filters, 19 blend modes and 17 colour
  modes; turbulence; texture-level
  colour (mixed 25% into the previous colour).
- The 256-entry lattice permutation is read at runtime from the user's Bryce 3D.exe.

Material channel blocks (56/40 bytes): three (tag "brtx"/"pctx", pointer) slots at +0/+8/+16,
slot selector at +24 (bit 0 or 28 = first, bit 1 = second, bit 2 = third), value/colour at +28.

## Session 5: texture placement (renderer routine 0x55f440)

The material shader (0x561a30) maps each hit into texture space with 0x55f440 before
calling the texture's virtual evaluator (vtable 0x62bc78, slot 0x8c → 0x5b10c0 → 0x5a8170).
The placement lives in the C3dTexture record ahead of the evaluator block:

| file offset | field |
|---|---|
| 0x10c | mapping mode (i32) |
| 0x110 | flags (bit 0 mirror/abs, bit 1 inverted scale) |
| 0x114 | scale x, y, z (f64, packed) |
| 0x12c | offset x, y, z |
| 0x144 | rotation quaternion x, y, z, w (w = 0 disables) |

Frequency per axis: `17·s + 1` (or `1 − s` with flag bit 1); picture textures use `s` directly.
Point = p·R·diag(f·k) + offset, row-vector form. Modes:

* 0 Object space: object-local point, k = 1 / local bounding-box extent.
* 1 World space: world hit point, k = 0.5.
* 4 World Top: as world space, then (x, z, 1).
* 8 Random: 2-D point from noise (0x5acfb0, type 2) of 10·hit+0x18. Not ported.
* 2, 6, 7: not decoded yet (rendered as world space).

Usage counts across the sample scenes: 8 (882), 1 (843), 4 (443), 7 (441), 0 (303), 2 (29), 6 (8).

World-space scale: the world hit point is effectively scaled by 1/20.48 before the 0.5 factor.
Evidence: duck.br3 rendered by Bryce with every world-mapped texture's x offset shifted by +1.0
(tools/re/patchoff.py). Our renders correlate with both Bryce renders, original and shifted,
only at k = 1/20.48 (0.104 / 0.102, against at most 0.09 at 1/40.96, 1/10.24, 1 and the
mismatched pairs). The constant itself is not yet located in the code; REBORN_TEXK overrides it.

Mode usage, corrected: modes 4, 7 and 8 occur exactly 441 times each. They are the per-scene
default slots (Nothing, TurbuCloud, Nacra, fuzzy), so the modes that matter are 0, 1 and 2
(parametric), plus 6 (WavesBump only).
* 2 Parametric: (u, v, 1) from the hit's surface parameters (hit+0x50, hit+0x58), times R·diag(f), plus offset.
  This needs Bryce's per-primitive (u, v) conventions; not ported yet.
* 5: normalised object-local point mapped spherically. 6: cylindrical, using the local bounding box.
* 7: spherical angles of the unit vector at hit+0x30, u = atan(−x/z)/2π (+π when z < 0),
  v = (π − atan(√(1−y²)/y) (+π when y < 0)) / π.
* 9, 10: check for the 'sphr' object type and use the bounding box; probably the "top" variants.
* 10 Object Front (0x560ce0): Object Top's code with z for y. Where the local z is at most the
  threshold (the box's far z; a sphere's middle) the local (x, y, 1) is placed and normalised to
  the box's x and y, clamped to [0, 1]; elsewhere the point is the offset. Checked on real/mpict
  (Simple&Fast "Terrain Editor #1" on duck's Mesh 2: nano preview 0.05 from real).

Hit record: +0 is the world point, +0x18 the object-local point, +0x30 a direction,
+0x50 the surface (u, v), +0x90/+0x94 the object.
The approximate bump uses a texture-space gradient; REBORN_BUMPK defaults to 0.3.

## Session 5: animation time on load

The document has an unnamed 416-byte block that starts 0x1e0 0x168 0xf0 0xb4. It holds f32s at
0x3c: duration, frames per second, current time, range start, range end. Bryce opens a scene
at its saved current time. torusballet (current time 10.04 = end) has its camera record equal
to the last key, and duck (no block, time 0) matches key 0. Track key layout: key 0's value is
at 192. Key k's value is at 192 + k·(vlen + 44), and its time is the f64 just before it, at
+vlen of key k-1, followed by an interpolation word (2 in every sample). Position values are
48 bytes (value plus tangent). Bryce Reborn currently holds the latest key at or before the current
time; Bryce's spline interpolation is not ported yet. REBORN_TIME0 forces time 0.

Torus (C3dTorusType): tube radius at 0x284 and ring radius at 0x28c, in raw local units
(the sum is 4 in every sample).

## Session 6: primitive scale, channels, parametric

* Primitives use Bryce's [-1, 1] cube (k = 2 against our [-0.5, 0.5] shapes). Example:
  discorock's sphere, scale 3.08 at y = 3.08, rests on the floor. The reference-similarity
  total rose from 6.4 to 8.35.
* The channel block offsets come from the Mat_e* track table: colour blocks DiffC 272,
  AmbC 328, SpecC 384, SpecExp 440, TransC 496; value blocks Diff 552, Amb 592, Spec 632,
  Trans 672, Refl 712, Bump 752, Metal 792, HTDensity 832.
* Selector words seen: 0x10000000, 0x20000000 and 0x80000000 with a single brtx slot filled,
  and 4 with three slots. Bits 28 and up are flags rather than slot indices; still undecoded.
* A transparency-value texture (block 672) gives a small improvement (+0.17). Ambient-colour
  textures lower the score, so they are opt-in (REBORN_AMBTEX).
* Mode 2 parametric mapping is implemented with provisional (u, v) conventions: sphere
  azimuth/polar, cylinder azimuth/height, cube per-face, plane x/z. citydesertdusklanding's
  dome grids are picture textures (pctx), which are not decoded yet.

## Session 6: picture textures

* C3dCImage records hold "rle2" images (decoder at Axiom.dll 0x100744e0). The first 64 bytes
  are a header, then four channel planes of w·h bytes each. Plane k fills byte 3-k of each
  little-endian 0xAARRGGBB dword. Codes: n < 0x80 means n copies of the next byte; 0x80|n means
  n literal bytes. Afterwards blue and green are stored as offsets from red (byte 0 += byte 2,
  byte 1 += byte 2). Dimensions come from an "imge" "iv32" header elsewhere in the file:
  channels, width, row bytes = 4·w, height. Bryce Reborn matches header to image by pixel count.
* CPictTexture: the placement uses the same offsets as C3dTexture (0x10c mode, 0x114 scale, ...),
  and the image's runtime pointer is at 0x1f8. Picture frequency is 1 - s, not 17 s + 1.
* Material slots tagged "pctx" point at CPictTexture records.
* Mapping mode 9, Object Top (0x560a1e): above a threshold (bounding-box bottom, or a sphere's
  middle) the local (x, z) goes through R·diag(f) + offset. It is then normalised to the local
  box and clamped to [0, 1]. Below the threshold the point is the bare offset.
* Value channels (Diff 552, Amb 592, Spec 632, Refl 712) driven by a brtx texture
  (selector 0x10000000) use the texture's value output. citydesertdusklanding's glass domes
  get their glowing grid this way: ambience and specularity driven by TechnoA20, parametric.

## Session 7: lighting, sky, night, volumes (calibrated against 54 reference renders)

The score is the sum of structure correlations, plus the mean absolute colour error on a 64×48
downscale (tools: /tmp/score.sh, /tmp/cmp.py).
* Sky dome colour is the "base colour" at 368, except that atmosphere-off (mode nibble 0) uses
  404. This includes the clouds scene's navy and black in heirspinner and movingsmoker.
  Structure went from 8.6 to 9.6 and colour error from 58.7 to 48.2.
* Sky ambient is the ambient colour times the intensity, with no 0.35 factor (error 48.2 to 44.3).
* Sun below the horizon means night: the dome fades to about (0.13, 0.135, 0.19), haze darkens
  by up to 75%, and the moon (opposite the sun, at 0.5 of the sun colour) lights the scene.
  Structure went from 14.9 to 18.0 and colour error from 44.3 to 40.8.
* A live camera below y = 0 means Director's view (camerascenecompleted). This is a heuristic.
* Material flag word at 268: bit 0x100 means a volume material. Its HTDensity block (832) holds
  the density texture, 860 the base density, and 872 the volume colour. Rendering marches 48 steps,
  density = base · value⁴ (empirical), lit by ambient + 0.6·sun. Volume colour comes from the
  diffuse texture when it has one.

## Session 7b: lighting calibrated against Bryce renders

Method: tools/calib/patchmat.py rewrites a scene's material, both the record and its Mat_e*
track key 0, since tracks override records. Here earth.br3's sphere got plain colours with
no textures. The patched scene is rendered by the real Bryce (worker.sh) and by Bryce Reborn with the
same framing, and the two are compared pixel by pixel.
* Diffuse (colour 0.8, diffusion 1, ambience 0): Bryce = 0.8·(0.932·N·L + 0.096), rms 3.9/255.
  This reads as (1 - w)·N·L + w with w = 0.1, the sky record value at 416. Bryce Reborn applies the
  w term inside the shadow factor, which scores best on the 54 scenes.
* Ambient (ambience 0.25, ambient colour white): a flat +0.249 on every channel, independent of
  the diffuse colour. Ambient = ambient colour · ambience, untinted. Ambience 1 saturates to white.
* Specular (specularity 1): highlight area and energy match a Phong exponent of 130 at 0.6
  strength (rms 0.9/255 on the highlight difference image).
* Camera tracks with a single key are stale; the camera record is authoritative (earth's sphere
  framing matches only with the record).
* More calibration renders (c5..c9): the sun colour scales the whole diffuse term, floor
  included. Diffusion scales it linearly. Ambient = ambient colour · ambience · sky ambient
  colour. Transparency 0.5 leaves the surface shading at 0.97× and adds transmitted light on
  top, so transparency no longer dims the local term or replaces the surface colour.
* Sky test grid (watertest; Soft and Custom; sun elevation 5°, 20°, 45°, 80°): Bryce's sky
  gradient does not change with daytime sun elevation. In this scene its colour comes mostly
  from the cloud layers ("high/low cloud texture" procedural textures, sky call site 0x592d20).
  The next step for the sky is to evaluate those cloud textures exactly.

## Session 8: cloud layer (sky shader 0x592c5a, setup 0x58ff00)

Runtime sky field = file offset + 88 (cover 320 ↔ +0x198, amplitude 328 ↔ +0x1a0,
frequency 336 ↔ +0x1a8, level 272 ↔ +0x168, wind 304/312 ↔ +0x188/+0x190).
* The setup derives these: height = level + 24.4140625; scale = frequency · 0.00256;
  wind offset = 0.5 · wind (unless flag 0x80000); 0x510/0x518 = file 344/352 (a second octave layer).
* Per ray (dy > 0, flag 0x10 = stratus layer): t = (height - oy)/dy;
  X = (t·dx + ox + wx)·s; Z = (t·dz + oz + wz)·s. The texture (the first sky texture,
  "high cloud texture") is evaluated at (X + Z/2, Z, height).
  coverage = clamp(cover + (v - 0.5)·amp, 0, 1).
* Bryce Reborn blends the cumulus colour (280) over the dome by coverage. Bryce's real colour path
  starts from runtime 0x520 = cumulus colour (file 280), 0x52c and 0x538 = file 292 colour,
  then applies a colour adjustment (0x61fba0) that tints the clouds (the pink of watertest).
  That adjustment is still to be decoded. Clouds are off with the atmosphere off (heirspinner).
  Reference structure went from 20.0 to 22.2 and colour error from 37.0 to 35.2.
* Picture textures in world mode: world point times the frequency (1 - s), without the 0.5 and
  1/20.48 factors (fitted on the beach towel stripes). Picture textures now also stay on terrains.
* Refracting transparent surfaces (ior > 1) reflect by Fresnel, with the reflection value as the
  floor. Transmitted light is filtered by the transparent colour (524), not the diffuse colour.
* The Bryce dome draws a sun disc (about 2.2°) with a halo.
* Open: watertest's sky. Bryce shows an almost structureless lavender dome under coverage near
  0.5, while our cloud texture values vary widely at every scale tried (REBORN_CLOUDK sweep).
  The cloud colour path (0x58fa58: lerps between the time-of-day colour tables at runtime
  0x360 and 0x3d0, then a 0x61fba0 colour transform) needs emulating rather than fitting.
  "Link sun to view" vectors also place the sun too high (watertest).

## Session 9: light objects

C3dSphereLight (radial), C3dConeLight (spot) and C3dCubeLight (square spot) use the object
placement (M2·t1 + t2). Colour is 3 floats at 644 and intensity a double at 656, matching the
Light_C / Light_Int tracks. Rendering: colour · intensity · 1.5 · N·L / d², with shadow rays
(the 1.5 comes from a sweep over the references: structure 21.5 -> 23.6). Spot cones and
falloff still have to be decoded and calibrated.

## Session 10: saving placements

* Bryce Reborn writes edited placements back into a copy of the source file ("<stem> (Bryce Reborn).br3").
  For each object it keeps the record's M1/t1 (0x11c/0x164) and solves for the new
  M2 = M·(M1·k)⁻¹ and t2 = t − M2·t1, written as columns at 0x17c and at 0x1c4. Heightfields use
  M1 = I and k = 1.
* Static Obj_ePosition / Obj_eScale / Obj_eOrient tracks (every key equal) override the record when
  Bryce loads, so every key gets the new translation, column lengths and a quaternion of the
  normalised columns. Animated tracks are left alone.
* Objects whose placement didn't change are skipped, so an unedited save is byte-identical.
* Checked in Bryce 3D: arrangingobjectscompleted with the Blanket dragged sideways renders with
  the blanket in the same place as Bryce Reborn's render. Scaling the blanket ×1.2 about its centre sinks
  it below the sand in both programs.

## Session 11: saving materials, reflection blend

* Material edits are written into the C3dBaseMaterial record that precedes the object. Only the
  channels the user changed are written:
  * colours as f32 triples at 300, 356, 412 and 524
  * values at 580 + 40k, in the order diffusion, ambience, specularity, transparency, reflection, bump, metallicity
  * refraction at 884
  * volume colour at 872
* Static Mat_e tracks (every key equal) are mirrored too. A key's value equals the record bytes at
  the track's offset (the 56-byte colour blocks / 40-byte value blocks).
* Checked in Bryce 3D: the blanket edited to specularity 80 / reflection 60 reflects the ball.
* Bryce adds reflected light on top of the surface shading rather than mixing it in (the blanket
  keeps its stripes). Bryce Reborn now does the same for non-Fresnel surfaces. Over the 54 references,
  structure goes 23.6 → 23.9 and colour error 34.6 → 34.5. REBORN_OLDREFL restores the old mix.

## Session 12: writing the container (br3write.rs)

* **Layout.** Bryce writes the file as one contiguous run: the 0x290-byte header, then the tables and blocks with no gaps.
  * Each block is (size + 12, size, 0) followed by its payload.
  * A table entry is (flag byte 01 + 3 zero bytes, size, offset). Flag 01 with size 0 marks an allocated but empty id.
  * `Writer` keeps the original order and re-serialises it. All 76 sample scenes come back byte-identical (`cargo test identity` with REBORN_SCENES).
* **Header.**
  * 0x24c: table bytes (12 × capacity)
  * 0x260: id capacity (128 × tables)
  * 0x264: last id (always the 416-byte document block in Bryce's files; Bryce does not find
    the document block through it: a file from ours with records added and that block moved up
    to the new last id opens in a small 640 x 480 layout, with the block left at its old id
    it opens as usual: real/fo_sph, fo_sph2. The writer no longer moves it; REBORN_DOCMOVE)
  * 0x268: 128 (entries per table)
* **Class-list entries** (60 bytes):
  * bytes 0–12: ptr, header id, record id
  * bytes 12–40: name; byte 40 holds a type code that must be kept
  * list classes (C3dRootObjList, C3dObjList) keep their **entry count at byte 24**
* **Object records.**
  * 0x118: material pointer
  * 0x1ec–0x1fc: Position, Orient, Scale, Shear and Origin track pointers
  * 0x10c: flags (0x40 base, bit 0 selected)
* **Root list.** A 12-byte header with the count at +8, then 16-byte entries (class tag, family tag, pointer, child-list pointer for groups).
* **Verified loading in Bryce:**
  * removing an object from the root list or a group list
  * moving an object from a group to the root list
  * orphan instances (class-list entry plus blocks, not referenced)
* **Not working yet.** Bryce opens an empty document when a referenced record lives at a **new block id**. Even an existing sphere moved, unchanged, to a fresh id fails, whether at its old file position or at the end. All ids up to the header's last id are always in use in Bryce's files.
* **Tried without success:**
  * even-aligned instance pairs
  * moving the document block to the new last id
  * laying new blocks out before the object lists
* **Next idea:** Bryce renumbers everything compactly on save, with each class's instances in creation order. Try renumbering the whole file the same way (remap every id in the registry and class lists) instead of appending ids.
* Saving new objects is behind REBORN_EXPERIMENTAL_ADD until this works. Deleting objects is saved normally.
* **Load-order trace** (strace of Bryce opening a file). Bryce reads:
  1. the header (584 bytes, then 72 at 0x248)
  2. every table
  3. the registry (blocks 18, 17)
  4. the root list, following pointers depth-first

  For each first-seen instance it reads the header block, then the class list, then the record.
  * A sphere record moved, unchanged, to a fresh id (418/419) is never read. After the preceding
    block (321), Bryce stops with no further file I/O and shows an empty document.
  * Table entries, block headers and class entries for the new ids match the originals
    byte for byte in form.
  * Bryce rejects the id in memory. Candidate causes still to test: the 72-byte header block's
    other fields, an id bound taken from elsewhere, or ids having to stay at or below the
    original last id.
* More results:
  * Swapping the record ids of two existing objects loads fine.
  * Moving a class list to a fresh id above the old last id fails, even with the registry updated.
  * Setting the header's last id to 512 doesn't help.
  * Conclusion: Bryce rejects any needed block with an id above the file's original maximum. The bound is not 0x264, so it must be derived some other way, still unknown.
  * Next attempt: renumber the whole file compactly. Parked for now.

## Session 13: spotlights, shadow intensity

* **Spotlights** (C3dConeLight, C3dCubeLight) now light only inside their beam.
  * The light sits at the apex of the cone object (local +Y end, in the [−1, 1] cube) and shines down local −Y.
  * A point is lit when its radial distance over its axial distance is below 0.5, i.e. the cone's base radius 1 at 2 units. Square spots use max(|x|, |z|).
  * The outer 20% fades out. REBORN_SPOTK / SPOTSOFT / SPOTAPEX / SPOTDIR tune this.
  * movingsmoker's floor pool now has the bounded shape of Bryce's render, though dimmer. lightcompleted's colour error drops from 25.2 to 15.6.
  * The falloff setting (ConL_eFallOff track) isn't read yet.
* **Shadow intensity** is sky record 416 (track Sky_eShadowInt), stored as 1 − intensity. This is the "diffuse floor" calibrated earlier (0.1 = Bryce's default 90%). The Sky & Fog shadow control now edits and saves it.
* statue.br3's camera rides a path (Obj_ePathT, C3dObjTrackList); paths aren't supported yet, so its view is wrong.

## Session 14: animation time and interpolation

* **Document block.** Its signature is only the first two words (0x1e0, 0x168). The next two vary (0xf0/0xb4 or 0x1e0/0x168), so scenes like animatetutorcompleted were being read at time 0. Reading the real current time fixed several scenes: over the references, earth's colour error went 38.5 → 16.3 and watertest's 69.3 → 48.4.
* **Interpolation between keys** is a Catmull-Rom spline through the neighbouring keys.
  * Checked by setting animatetutorcompleted's time to 1.1 s and rendering in Bryce: the beach ball sits where the spline puts it. Holding the previous key leaves it too high; linear interpolation leaves it too low.
  * Quaternion keys are sign-aligned before interpolating and normalised after.
  * REBORN_TRACKLERP=step|linear switches the interpolation for comparison.
* **Open.** spacestation's two-key camera move and torusballet's camera at 4 s still differ from Bryce. Bryce may ease two-key moves or use track options not read yet.
* Reference totals: structure 23.74 → 24.43, colour error 34.2 → 33.9.
* **Instance counts** (found while comparing with arb.br3, the file Bryce itself grew).
  * Each class's first instance header block (0x3c, 0x20, 0x20, count, …) holds the class's instance count. It went 11→12 for materials and position tracks, and 2→3 for spheres.
  * br3write now updates it when adding or removing instances.
  * On save, Bryce renumbers every block (the registry ids all shift), so a Bryce-saved file is a full re-serialisation.
* **Still unsolved.** Moving Sphere 1's record into an id that's allocated but empty (412, within the original range) also fails. Swapping the record ids of two existing objects loads fine. Bryce therefore isn't limited by an id bound: it finds records some other way that a moved record breaks. Next step: debug the Axiom.dll reader under winedbg.

## Session 15: booleans

* **Storage.** Object word 0x110 holds the boolean role:
  * 0x08 positive, 0x10 negative, 0x20 intersect (assumed by analogy)
  * 0x10000000 appears on grouped boolean members
* **When booleans apply.** Only inside groups: kairock's ungrouped terrain carries 0x90 and Bryce draws it normally. A group becomes a boolean solid only when one of its members is negative or intersect. Terrains and meshes stay ordinary objects, since they have no inside test.
* **Rendering** (`Scene::intersect_csg`). The ray steps across the group members' surfaces until it crosses the boundary of (∪ positives) − (∪ negatives) ∩ (all intersect objects). Cut faces of negative objects use the negative object's material with its normal flipped.
* **Results.** The beach umbrella (Cone 1 positive, Cone 2 negative) is now hollow underneath like Bryce's. Reference totals: structure 24.43 → 24.98, colour error 33.9 → 33.7. REBORN_NOCSG turns it off.

## Session 16: new objects load in Bryce (SOLVED)

Found by attaching gdb to Bryce under Wine and breaking on Axiom.dll's exported `CCmFile` functions (scripts /tmp/gdbrun*.sh, recorded in tools/calib/).

* **Directory reader.**
  * `CCmFile::ReadDirectoryData` (0x100170e0) reads the 72-byte header at 0x248 into the file object at +0x124, so +0x13c is file 0x260 (entry capacity) and +0x140 is 0x264.
  * The directory itself is one chained entry (offset 0x250 = 0x290, size 0x24c = capacity × 12).
  * Every block is (alloc, size, next) chained: the table "link" word is simply the chunk's next pointer.
* **Indexing.** Axiom's in-memory directory index k is this project's block id k + 1, confirmed by dumping the directory in gdb. The class-list pair (ia, ib) therefore names Axiom entries ia and ib, which are this project's blocks ia + 1 and ib + 1.
* **The cause.** When resolving an object pointer, Bryce (CResourceEnv::SubResource → CSpoolMem::Link) calls `CCmFile::EntryIsUsed` (0x1001b630) on both ia and ib. That checks id < capacity and the entry's flag byte. An instance whose record was the last allocated block failed the second check, because the block after it had flag 0. The pointer lookup then failed silently and the document came up empty.
* **Fix.** br3write reserves one spare allocated id after every new record. Verified in Bryce:
  * a sphere copied with its material and tracks loads
  * a Bryce Reborn-created, recoloured, moved sphere renders in the same place as in Bryce Reborn
* **What the earlier experiments showed.** Moving records into ids already owned by other instances "worked" or crashed depending on which neighbouring entry they landed next to.
* **Tables, registry and new classes.**
  * Every class list is a table whose header block is list id + 1. The header words are entry size, capacity in entries, growth step and live count: (0x3c, 0x20, 0x20, n) for class lists; (0x20, 0x30, 0x10, classes) for the registry at block 17, whose header is block 18.
  * The "count in the first instance's header" found earlier was just this header, because Bryce lays the first instance out right after its list.
  * A new class needs a registry slot (name, meta id, list id), an empty meta block, a list block, a header block at list + 1, and the registry count bumped.
  * Adding or removing an instance updates count and capacity.
* **New documents.** These start from one of the user's own scene files (REBORN_TEMPLATES, or the scenes folder next to the Bryce install) with every shape, light and group stripped (`br3write::strip_scene`). Objects whose class the template lacks are copied from other library files (`add_object_from`), with texture slots cleared.
* **Verified in Bryce:** a document started in Bryce Reborn with a sphere, cube, torus (a class the template didn't have) and a recoloured cone, saved as "untitled (Bryce Reborn).br3", opens and renders.

## Haze colour (measured)

Rendered in Bryce 3D: discorock with its lights off, "link sun to view" cleared, the floor made black
and non-reflective (Materials Lab save), and the sun vector (record 860 and its SunL_eSunVctr track)
set to elevations 5, 15, 25, 35, 50, 70 and 88 degrees, at azimuths 0/90/180 for 5-35 degrees. Over
the black floor only haze shows. Its fall-off with distance matches ours exactly; its colour for
white haze (relative to our haze fraction) is:

| elevation | 5 | 15 | 25 | 35 | 50 | 70 | 88 |
|---|---|---|---|---|---|---|---|
| R | 1.246 | 0.802 | 0.444 | 0.444 | 0.444 | 0.444 | 0.444 |
| G | 0.826 | 0.826 | 0.826 | 0.826 | 0.826 | 0.826 | 0.826 |
| B | 0.444 | 0.851 | 1.270 | 1.578 | 1.911 | 2.146 | 2.220 |

Azimuth makes no difference. Sky::haze_tint interpolates this table (Soft and Darker skies; Custom
skies keep the earlier fit, which scores better on the references).

Light objects: discorock rendered with its lights on and off shows Bryce's default light falloff is
close to linear with distance (pools under lights 6.8 units up); lights are imported with linear
falloff, strength 0.6.

## Sky with flag 0x200 clear (measured)

Sky flag bit 0x200 was taken to be "link sun to view". Bryce renders with that bit set agree with
our camera-space reading of the sun vector (sun along each camera axis, checked by sphere shading).
Clearing it also changes the Soft sky completely: a bright lavender dome with a wide glow around the
sun (camerascene and camerascenecompleted are the references with it clear). Measured through a
137-degree lens (Bryce's wide-angle projection differs from ours: the horizon lines up at 0.899 x
our field of view) with the sun at 3, 10, 20, 35, 60 and 85 degrees: per channel,
colour = a + b exp(-angle_to_sun / 50) + c exp(-view_elevation / 4), fitted per sun elevation
(Sky::soft_open_dome; mean error under 0.02). camerascene 27.9 -> 14.8, camerascenecompleted
24.4 -> 12.1.

Camera orientation: Bryce ignored edits to the perspective camera's orientation track key, its
record field 0x284 and its placement matrix 0x17c (the view did not change), but followed its
field of view (record 0x2d4 and the Cam_eFOV keys). Where it keeps the view direction is still open.

## Tracking, linking and paths (read from Bryce under a debugger)

Method: load a scene in Bryce 3D (Wine), attach gdb, and read the objects Bryce built in memory
(tools/calib/gdb/camprobe.sh finds copies of a known position; basisprobe.sh lists every
orthonormal frame plus position). In memory a camera is right, up and forward unit vectors
followed by its position.

* C3dObjTrackList: count at +8, then 24-byte entries (tracker tag 8, tracker pointer, target tag
  8, target pointer). discorock's camera tracks Sphere 1: moving the camera's record position made
  Bryce turn its in-memory view to keep the sphere centred, and edits to its orientation track,
  record field 0x284 and matrix 0x17c changed nothing. A tracking camera therefore looks at its
  target's centre with world up (matches Bryce's vectors to 4 decimals). Targets are often hidden
  spheres (word 0x110 = 1). Tracking spotlights aim their beam at the target (statue 22.0 -> 18.5).
  Tracking ordinary objects keep their saved orientation (a moved cone in storm kept its matrix).
* Linking: an object list whose pointer is a camera, a path or a placed object holds that
  object's children; they are stored relative to the parent like group members (heirspinner's
  chained spheres otherwise collapse onto one point; 9.0 -> 6.5).
* Paths (C3dPath, record 1000 bytes): 1 at 0x280, 2 at 0x284 whatever the count (real/re3, gm2), node count at 0x288, bounding box 0x28c-0x2bb, node
  positions every 100 bytes from 0x2bc, in path space (path placement applies). statue's camera is a
  child of Path 1; Bryce renders it at the last node (camera position = node 3 + path offset,
  exact), with the path-position track (Obj_ePathT, 0..1) at 1.0. A camera on a path is not re-aimed
  by tracking. Evaluating the curve between nodes and the current time of old files is still to do.
* Render time: Bryce evaluates animation when rendering (dockworld4's camera in memory after load
  is the record's, but its render differs), so memory read after load shows the saved state only.

## Specular highlights (calibration spheres calib10..14, rendered by Bryce)

* The colour slot at 468 (Mat_eSpecExp) sets the highlight spread. With e its mean, the
  highlight is spec · exp(-0.13·(1-e)·θ²), θ the half-vector angle in degrees, which is a Blinn
  exponent of 853·(1-e) at strength 1.0 (e = 0.2, 0.5, 0.8, 0.988 give rms 2.3-6.8/255).
  The earlier fixed exponent 130 at 0.6 strength came from a sphere with specularity 0.068.
* Metallicity tints the highlight by the diffuse colour (metallicity 1: the highlight is exactly
  the diffuse colour times the white highlight).
* Light objects (spotlights, radials) give highlights of the same shape.

## Children of a camera (statue, Bryce's memory after rendering at t=10)

A light or object linked to a camera is placed by its own record translation in the camera's
evaluated frame: world = camera position + right·x + up·y + forward·z. The spotlights keep
tracking their target after that move.

## Document time

Bryce opens a document at its saved current time (doc block float at 0x44) and renders there,
whatever the document size: its time display after opening reads 00:00:05.03 for dockworld4
(5 s + 3 frames at 12 fps = 5.25) and 4.00 for eteggs. The older "time 0 unless 480x360" rule
was a fit and is gone (REBORN_ANIMSIZE restores it).

## Cameras linked to objects (eteggs, Bryce's memory after rendering)

A camera linked to an object is placed by that object's frame: world = parent position +
parent basis · camera record, for position and axes alike.

## Night sky (lighttut patched: night1..night6, rendered by Bryce)

* Soft: the dome is (0.8, 0.8, 1.0)·(0.072 + 0.22·y) for elevations y up to about 0.5; haze adds
  toward haze colour · (0.29, 0.37, 0.80).
* Darker: black apart from haze, which goes toward haze colour · (0.18, 0.26, 0.72).
* Haze amount and colour change the night dome only near the horizon.

## Track interpolation (Bryce's segment builder 0x5171e0, run in an emulator)

Each segment between two keys is a cubic Bézier in the segment's time fraction u = (t − t0)/(t1 − t0);
times never scale the tangents. Each key carries tension T, continuity C and bias B (three f32s right
after the key's doubles; zero in every sample so far). Handles, with the constant 0.19:

* Inner key p (neighbours prev, next):
  out = p + 0.19·(1−T)·[(1+C)(1+B)·(p − prev) + (1−C)(1−B)·(next − p)],
  in  = p − 0.19·(1−T)·[(1−C)(1+B)·(p − prev) + (1+C)(1−B)·(next − p)].
* End key p (neighbour q, whose handle on this segment is h): p + a·(q − p) + a·(1+C)·(h − q) with
  a = 0.19 + T (bias unused).
* Two keys only: both handles at the midpoint (channelmarker: 0.297 / 0.5 / 0.703 / 0.819 at
  u = 0.25 / 0.5 / 0.75 / 0.86).

Checked against watertest's camera: Bryce's in-memory segment controls and camera position
(−8.808, 1.413, 4.156) at t = 3.263 are reproduced to 1e−5. The sun direction track (SunL_eSunVctr)
is the exception: linear between keys, then normalised (watertest's sun matches Bryce's to 1e−6).
REBORN_TRACKLERP=hermite|catmull|linear|step keeps the older curves.

Key spacing: value + 44 bytes; key k ≥ 1 has its time (f64) and an interpolation word (2) in the
44 bytes before its value. Several keys can share time 0 (watertest's sun has two), so the spacing is
the first one at which every key has the word after non-decreasing times. Tracks whose keys are all
at time 0 carry no word (asteroidcloud's material channels); there the key count and record length
give the spacing, and the last key is in effect.

## Seen from inside

A ray that starts inside an opaque solid does not see that solid's inner faces, and neither do
shadow rays (sulfurplanet: the camera sits inside a large sphere and Bryce shows the planet and
clouds beyond it). Volumes and mostly transparent objects are unaffected. REBORN_SEEINNER
restores the inner faces.

## Open: the sun's second light term (eteggs, in progress)

eteggs' ground is about 1.6x brighter in Bryce than here. Experiments with every material set
to plain white (tools/calib/e*.json, Bryce renders etw*):
* Sun light colour (sun record 836) to black: the ground keeps (0.48, 0.47, 0.46), so a second
  term lights it independently of the sun colour. It scales with the diffuse colour (black diffuse
  gives ~0), does not depend on the material ambient colour, the sky ambient colour (424), the sky
  colour (280), haze, the shadow value (416) or the ambient intensity (436); with fog off it is a
  neutral 0.50, and with the atmosphere off it is (0.36, 0.34, 0.39).
* With the sun overhead the sun term is light colour times (0.93 + 0.096), as calibrated before.
* Code: 0x58ef90 (sky object method, esi = sky) finds the 'sunl' object and copies two colour
  triples from it (sun object +0xb68 and +0xb74, both (1, 1, 1) here) into sky +0x360 / +0x36c
  for day and +0x3d0 / +0x3dc for night; 0x58fd73.. then picks the day or night set into +0x490..
  At render the day set holds (1, 1, 1) and (0.868, 0.784, 1.0). These are the next thing to read.
Probes: tools/calib/gdb/brkdump.sh (registers' memory at a breakpoint), memdump.sh, vecprobe.sh.
* Surface shading (found by watching the sun's light colour during a render): 0x5e2780.. loops
  over the lights (scene list +0x10, count +0xb4; a light is used when its flags +0x87c have
  0x100) and gets each one's colour and intensity through vtable slot 0x1b4 (the sun: 0x5a0270,
  colour at +0xbb0, a double at +0xbc0). After the loop (0x5e31bd) it adds
  ambient = light(+8..+0x10) · its double (+0x18) · material ambient colour (+0x18..) · material
  ambience (+0x28), where the first struct comes from the render context (+4) and held (1, 1, 1)
  and 1.0 in eteggs. A second "sky fill" term (sky +0x33c, set up at 0x590073: either a sky colour
  directly when flag 8 is set, or (2·c324 + B + c520 + A)·0.2 + c1f0, halved) is only added when
  sky flag 0x100 is set; in eteggs it is not taken (no breakpoint hits at 0x5e3245).
* Next: dump the shading context for a ground hit (watch for the patched white material) to see
  which value gives the extra 0.47.

## Sky fill light (found: eteggs)

The colour at sky record 392 is a fill light. Zeroing it in Bryce removes eteggs' extra 0.48 on
its white ground, and changes beautdesert2, b3dboxanim, skeletondream and watertest too. Every
sample scene where 392 is non-zero has sky flag 0x100. Shading (0x5e3232): when the normal's
y > 0, add (diffusion + ambience)·0.5·n.y · fill · surface colour, with no shadow test. Fill
(0x590073): with flag 8 it is the 392 colour itself (eteggs, beautdesert2, b3dboxanim,
booleanwaist); otherwise ((2·c324 + B + c520 + A)·0.2 + colour)·0.5 using runtime colours not
decoded yet. Bryce Reborn applies the flag-8 case. The other case only runs with REBORN_FILLNON8,
and adds only the half of that formula that comes from the colour.
Found by zeroing ranges of the sky record (tools/calib/rawzero.py): bytes 356..416 removed the
term; 392..404 is the colour.

## Sun-driven sky colours (0x58ef90, partly decoded)

The routine runs once per render on Bryce's global sky object (0x1901ba8 in this install; its
flags word, +0x160, reads 0x3e000283 for every scene tried, so it is not the document's flags
record at 268). It finds the 'sunl' object and reads its direction (sun +0xb80, 3 doubles) and
two colours A (+0xb68) and B (+0xb74). With y = the sun direction's y clamped to [-1, 1], and
HLS(h, l, s) = 0x5cbd60 (standard HLS to RGB, h in 0..1):
* c324 (flag 8 clear): day (y >= 0) HLS((145 + 55(1-y))/255, 64(y+1)/255, 0.941); night: 0 when
  1 + 2y <= 0, else HLS((200 + 55y)/255, 64(1+2y)/255, 0.941). With flag 8: sky +0x1d8 / +0x1e4.
* B, flag 2: day HLS((160 + 60(1-y))/255, 0.784, 1); night HLS(0.863, (200 + 128y)/255, y+1).
  Flag 4: day HLS((140 + 115(1-y))/255, (200 - 60(1-y))/255, 1); night HLS(1, (140 + 128y)/255, y+1).
  Then B = (A + B)/2 (0x597800 subtract, 0x597860 scale, 0x597510 add).
* +0x378 = 3 - k (flag 2) or 4 - 6(1-y) - 2k (flag 4), with k = 0.2·haze when flag 0x80 is set
  and 0x400 clear.
* c330 depends on y: (1, 1, (128 - 127(2y-1))/255) above some threshold, (1, 512y/255, 256y/255)
  for y > 0, (255(y+1)/255, 0, 0) below.
The night set (+0x3b8..) is the negated direction with colours 0.5 and 0.625 scales.
Still to read: how the sky dome and haze use these (0x594d00..).

## Sky dome, exact (0x5913c0, verified in an emulator)

tools/re/coreemu.py runs Bryce routines in Unicorn on a gdb core of the live program
(tools/calib/gdb/snapshot.sh). In terrain1's snapshot the document's sky object (vtable 0x62abd8)
is at 0x1913e18. Called with a ray whose direction is at +0x18, 0x5913c0 gives the sky colour at
+0x21c. It matches the reference render's sky pixels to about 0.01. tools/re/skymodel.py
reproduces it to 2e-5 over random directions for the usual flags (0x3e000283: no clouds, halo
(0x10000) or 0x100000):
* s = d·sun (sky +0x348), u = (s+1)/2; w = (1-|d.y|)^2;
  col = lerp(c324, c330, min(c4c0·w, 1));
  col = lerp(col, B (+0x36c), c380·u^c378);
  sun: if s < min(cos(1.22°·c418), 0.99940) then col = lerp(col, A (+0x360), c380·u^170) else
  lerp to A by c380 (disc);
  col *= 0.7 + 0.5u;
  v = (d·night + 1)/2 (night = -sun, +0x3b8); q = v^c3e8; col = lerp(col, C (+0x3dc), q²·c3f0);
  col += (C + (0.0547, 0.0664, 0.1250))·v^120·c3f0.
* Haze along the ray (0x594620, flag 0x80 without 0x400/0x800, c250 <= 0, c238 > 0):
  t = |c4c8 / (2·d.y)|, x = (t - c558)/c560 when positive, then per channel
  col = lerp(col, c568, 1 - exp(-c574_i · x)).
terrain1's values: c324 (0.023, 0.034, 0.759), c330 (1, 1, 0.559), B (0.868, 0.784, 1), A (1, 1, 1),
C (-0.279, -0.279, -0.348), c378 = c3e8 = 2.92, c380 = 1, c3f0 = 0.000507, c4c0 = 0.04,
c418 = 1, c4c8 = 9.765625, c238 (haze) 0.4, c558 4.8828, c560 360.16, c568 (1, 1, 1),
c574 (0.309, 0.617, 1.375).
The in-memory object is not a byte copy of the record: fields move by different amounts
(record 0x10c -> +0x54, 0x110..0x154 -> +0x58, 0x16c..0x1a4 -> +0x68, 0x1c8 -> +0x70). Next: the
setup formulas (0x58ef90, 0x58ff..0x590460) from record fields, then replace the fitted sky.
* Set-up formulas confirmed against memory (terrain1 Soft day, discogateway Darker day, lighttut
  Soft night): Darker c378 = 4 + 6(1-y) - 2k; the haze extinction (c574) uses the selected light's
  height |y| (the moon at night); at night c324 = 0 when 1 + 2y <= 0, c330 = (y+1, 0, 0),
  c3f0 = exp(-10·max(c324)). Bryce Reborn now draws Soft and Darker skies, day and night, with this
  routine (sky.rs ExactDome); Custom skies (flag 8: colours at 368/380, c378 = 6) still use the
  fitted model until checked.
* Custom skies (oldcanyon, flags 0x3e1700f9): c324 = sky record 368, c330 = 380, c378 = 6,
  A (+0x360) = sun record 836 (the light colour), B (+0x36c) = sun record 848 used as is (no
  averaging; that only happens on the Soft/Darker path). These skies also take branches not
  ported yet: 0x10000 (sun halo, 0x5917b4..), 0x100000 (0x591506..) and the cloud flags, so the
  dome alone is still off by up to 0.8 there.
* Ground fog over sky rays (0x594695.., when c250 > 0 and c258 > 0): x = t - c580;
  h0 = 1 - (c580·d.y + o.y)/c250, h1 = max(0, 1 - (t·d.y + o.y)/c250); D = x·(h0 + h1)/2;
  E = (1 - c588)·c258 + c588; when c258 < 0.1, D *= 10·c258; f = min(D/E, 1);
  col = lerp(col, c590, f). tools/re/skymodel.py haze_all().
* Ported (sky.rs ExactDome): sun halos at 22° (flag 0x10000) and 46° (0x2000000): with W the width
  (record 0x2f0 / 0x2f8), between cos((R + 0.8W)°) and cos((R - 0.2W)°) the colour
  lerp(HLS(position, 0.5, 0.5), B, 0.95) is blended in by a tent peaking at R, times
  record 0x2e8 · (0.9 or 0.06). Flag 0x100000 grows the sun from record 0x2c8 to 0x2d0 by
  (1 - |y|)^3. A = sun record 836, B = sun record 848 for Custom. Ground fog over the sky uses fog
  height 476, density 484 and colour 464, with constants 0.390625 and 19.53125. Python model
  dome2() matches oldcanyon's routine to 2e-5 with clouds off.
  Custom skies by day now use this routine too. Clouds (0x592c76..) are not ported yet.

## Clouds (0x592c43..0x593792, checked in the emulator on oldcanyon)

With d.y > 0 and sky flag 0x10:
* High layer (flag 0x20, "high cloud texture"): height h = level (272) + 24.414; t = (h - o.y)/d.y;
  X = (t·d.x + o.x + 0.5·wind.x (304))·s, Z = (t·d.z + o.z + 0.5·wind.z (312))·s with
  s = frequency (336)·0.00256; v = texture(X + 0.5Z, Z, h); coverage
  k = clamp(cover (320) + 0.5·(2v - 1)·amplitude (328)); colour lerp(A, c330, w²) with
  w = (1 - |d.y|)²; col = lerp(col, that, k).
* Low layer (flag 0x40, "low cloud texture"): h = level, wind unscaled;
  k = cover + (2·tex(X + 360.3, Z + 360.3, h) - 1)·amplitude; when k > 0:
  L = clamp(u² + tex(X/2, Z/2, h) - 0.5); CL = lerp(c52c, A, L);
  D = clamp(2·tex(X, Z, h/2) - 0.6); CL = lerp(c520, CL, D); CL *= the texture's bump shading
  1 + 2·light·normal clamped to 0.125..1.5 (not ported; 0.02 at most in oldcanyon);
  CL *= 1 - 0.15·min(k, 4) - 0.5u; CL = lerp(CL, A, clamp((1-k)·u²)); col = lerp(col, CL, min(k, 1)).
* Set-up (0x58fa58..): H = HLS(trunc(255 + 150y) mod 255 / 255, 0.51, 1); e = exp(-10|y|);
  c520 = lerp(cloud colour 280, H, e) · (1 + 3y while -y < 0.125, else 0.625);
  c52c = lerp(ambient 424, H, 0.75e). The low height texture coordinates switch to fixed
  9.765625 / 34.18 with flag 0x400000, and winds follow the camera with flag 0x80000 (Link Clouds to View, ported: real/vb5).
Ported in sky.rs (ExactClouds). Structure 39.21 -> 40.06, colour 20.6 -> 19.2.

## Texture evaluator fixes (Bryce's evaluator 0x5a8170 run on memory snapshots: tools/re/texcheck.py)

* **Turbulence amount** (component +0x24) is an integer in the file; Bryce converts it to float on
  load and scales it by 0.1. Reading the bits as a float had switched turbulence off everywhere.
  The turbulence displacement itself (0x5a5830) matches Bryce's to float precision.
* **Texture-level filter** (0x2c..) is enabled by bit 0 of the word at file 0x414 (memory 0x418;
  the file layout of this tail sits 4 bytes below memory). clouds' Rocky gray (kind 7, gain 2)
  now matches Bryce's values exactly. REBORN_GFILTER418 reads the old offset.
* **Blend value selector**: the blend routine 0x5a7180 takes a selector (file 0x40c for the first
  blend, 0x410 for the second): 6 takes the later component's value, 7 keeps the earlier one,
  anything else applies the blend mode. randomspheres' LowSmogg20 and oldcanyon's low cloud
  texture now match. REBORN_NOVSEL ignores it.
* Still open: noise type 1 (1 − sin) differs from Bryce's routine 0x5aa880 (wetdune2's CheckBlue65,
  oldcanyon's WAVE60); the emulator call of the accumulator alone did not run cleanly yet.

## Volumes (Bryce's volume march 0x5e7ce0)

Material flag 0x100 (memory 0x324 = file 268) selects this march; 0x200 and 0x400 select two other
routines (0x5e8610, Full Shading; 0x5e9f20, light; docs/re-notes/volume-marches.md). For a sphere:
* step = 0.001 + 0.999·s^(log10 2 · 11.5416), s = file 896 (memory 0x340); march in the object's unit
  space from entry to exit, at most 200 units, fading after 100.
* density d = max(T − threshold, 0), T the density channel's texture value, threshold = file 860.
* opacity d·(1 − exp(−(e^{6d} + 5)·w)), w = 1 − |p| (the sphere's own routine 0x59c2e0), raised to the
  power file 892 (memory 0x33c) when that is not 1; per step 1 − (1 − α)^(20·step).
* colours: the material's unlit diffuse colour, accumulated front to back with the opacities; the
  caller covers what lies behind as behind·(1 − A) + C·A (C premultiplied), or adds C·A with
  material flag 0x2000.
Implemented as REBORN_EXACTVOL (sphere volumes). Not the default yet: clouds' blobs come out finer
than Bryce's, which points at texture detail (octaves) during the march, not yet found.

## Texture evaluator, round 2 (all verified with tools/re/texcheck.py / noisecheck.py)

Textures in wetdune2, oldcanyon, technocity, randomspheres, kairock, booleanwaist, skeletondream and
lavalake now match Bryce's evaluator in value (to float precision) and colour (exactly).
* **Texture-wide turbulence** (header 0x10..0x28): word at 0x10 as a component's noise word, integer
  amount at 0x14 scaled by 1/3600, angles at 0x18 (offset by 90°) / 0x1c, scales at 0x20..0x28
  (matrix as Bryce's 0x5b0920). Applied to the point before every component. With header word 0x41c
  set, each axis starts from the untouched turned point (0x5a5970) instead of the buffer the
  previous axis' octaves halved (0x5a5830). REBORN_NOGTURB / REBORN_GTURBHALVED.
* **Noise types** 14, 18, 21 and 22 ported (0x5ab5d0, 0x5ad120, 0x5ab0d0, 0x5ae810); every other type
  but 3, 8 and 13 was re-checked against Bryce's routines (types 3 / 8 / 13 still open).
* **Output selector** (file 0x414): 1 and 5 replace the colour with the texture's colour map; 2 turns
  the colour into the value when output bit 1 is set; others mix the map in by a quarter.
* **Colour maps**: modes 1–3 (the first colour with one channel set to the value), 9 (two sine
  mixes), 10 (value jittered by noise type 9), 12 (sine ripples per channel). Every mode starts
  from the colour it is handed, normally the map's first colour.
* **Blend colour operation** (file 0x3fc / 0x400): 6 takes the later component's colour map at its
  value; 1 with blend mode 1 does the same starting from the earlier colour; 1 with any other mode
  blends the two colours by Bryce's colour blend 0x5a6ae0 (average, product, the colour of the
  higher / lower value, saturating add, byte subtract, weighted mix for 8..16, overlay, difference).
  2 and 3 are for a pair in which only one part has a colour: the other joins in with its value as a
  grey, the earlier part's in 2, the later part's in 3, which takes over as the value too (0x5a7478,
  0x5a759e; "CmpStone"). 4 and 5, which blend a bump vector as a colour, are not ported: no preset
  uses them.
* **Colour space** (the word after a colour map's mode: component +0x50, texture +0x40): 0 for red,
  green, blue; 0x40 for hue, lightness, saturation in their places. The Deep Texture Editor's colour
  menu sets it (0x479b9f). Two parts in different spaces: the colour so far is turned into the later
  part's before the blend. At the end the whole is turned into red, green, blue where a part's space
  is not the texture's (memory word 0x41c, file 0x418, set at 0x5a5686..0x5a57c2 and used at 0x5a82ec;
  0x5cbd60 one way, 0x5cbb40 the other). "Geographic", "CmpStone" and one "Bizarre" went from 9216,
  1955 and 9216 wrong pixels of 9216 to 0. REBORN_TEX_NOSPACE.
* **Octave accumulators 4, 5, 6 and 11** work on a copy, so blend mode 14 and colour mode 7, which read
  the first part's point after it was evaluated, get it unmoved ("jupiter21": 5408 wrong pixels to 0).
  REBORN_ACC_MOVES.
* **Library previews** are made with the bumps off (0x4c27e3 prepares the texture with 0, which clears
  the bump words at 0x5a566e and with them word 0x420), so the whole turbulence runs the plain way:
  "Forest", "Autumn", "Storm", "Lava" and others, up to 5600 wrong pixels to 0. REBORN_LIBBUMP.
  Of the 194 library textures 162 give their stored thumbnail to the pixel. The other 32 have one
  that is not what the original shows for them now: its own preview (real/tx9, txb, txc, txd) was
  compared for those on a category's first page.
* Harness note: Unicorn caches translated code, so a call stub must not be rewritten in place;
  noisecheck.py writes one stub and passes the function and arguments through memory.

## Light objects (decoded from 0x5e2680, 0x59cf60, 0x539bc0, 0x56e600)

- Only lights with object flag 0x100 (record 0x110) contribute. Falloff by the same word:
  0x400 none, 0x80000000 1/(d+1)², otherwise 1/(d+1); d measured from the object's centre
  (0x56e600), not a cone's apex.
- Light colour is the record colour (644) times the light material's colour when that material has
  flag 0x40; intensity is record 656.
- Cone light (0x539bc0): in the light's local frame, v = normalize(p - (0,1,0)), cos = -v.y; no light
  below cos 0.8944272 (26.57°). Softness S is the f64 at record 836 (memory 0xb60): full intensity
  when S = 0, else t = (cos - 0.8944272)·9.472136 and the intensity is scaled by t^S. Checked against
  the emulated routine on a 9×9 floor grid in statue (exact). REBORN_OLDBEAM keeps the fitted model.

## Orientation tracks (decoded from 0x514c90)

Obj_eOrient keys are 4 f64 (x, y, z, w) plus an f32 spin count. Between keys k and k+1 Bryce
slerps over the linear time fraction t, the short way plus `spin` half-turns, spin taken from key
k+1: θ = acos|q0·q1|, φ = θ + spin·π, q = sin(θ − φt)/sinθ · q0 ± sin(φt)/sinθ · q1 (minus when
q0·q1 < 0). Checked exactly against pendulum's cylinder in Bryce's memory (spin 3, t 0.915).
REBORN_QUATKB keeps the older per-component spline.

## Material channel texture slots

Each channel block holds three (tag, texture pointer) slots A/B/C and a selector word at +24
(memory: the three pointers then the selector, stride 0x2c). Selector 0x10000000/0 → A, 0x2 → B
(24 channels, verified by score), 0x4 (always with all three slots) → rendered as A: eteggs' sand
is DesertBump3D's colour exactly at a probed ground point (Bryce's evaluator on a snapshot), and
A beats C on the 27 scenes using it. Whether 0x4 is a true A/B/C mix is open (REBORN_MIXRULE=xyz
tries "colour of x and y mixed by the value of z"; abc scores the same as A).

A texture whose first component carries no colour still outputs one when a later component does
(texcheck matches Bryce's colours for those); earlier code fell back to the material colour.

## Sun diffuse: no floor (0x5e2680 tail)

Bryce's light loop adds N·L·diffusion·colour per light (the sun included) with no constant floor.
After the loop it adds ambient (render ambient colour × scale × material ambient colour ×
ambience) and, only with sky flag 0x100, the fill 0.5·(diffusion + ambience)·N.y·F·colour, where
F (sky object +0x33c, set at 0x590073) is 0 without flag 0x100, the record colour at 392 with
flag 8, and otherwise 0.5·(0.2·(2·c324 + c36c + c520 + E) + c1f0) from runtime dome colours (not
transcribed; the old fitted 0.1 floor stands in there). Checked in memory: pendulum F = 0,
eteggs F = (1,1,1), technocity/watertest/skeletondream match the formula with E ≈ an orange.
Dropping the floor: pendulum 25.7 → 10.1, booleanwaist 19.3 → 10.0 colour error.

Fill for flag 0x100 without 8 (0x5900a3): F = 0.5·(0.2·(2·c324 + B + c520 + A) + c392), with
c324, A (memory 0x360), B (0x36c) the dome set-up colours already in ExactDome and c520 the cloud
colour pulled to the sun's hue (ExactClouds' set-up). Matches memory to 1e-3 in watertest,
skeletondream and technocity. The fitted diffuse floor is no longer used anywhere it applies.

## Texture mapping scale (0x55f440, emulated on the clouds snapshot)

The mapping routine converts the stored scale only for picture textures (1 − s with flag 2,
otherwise 17·s + 1). Procedural textures use s as stored, and world-space modes map
texture point = R·(world point · s · 0.5) + offset in scene units: no 1/20.48 factor (the old
17s+1 and 1/20.48 nearly cancelled, which is why the fit worked). Clouds' Rocky gray gives
0.01492 per unit for s = 0.02985 in Bryce. With this, Bryce's own volume march (0x5e7ce0) is
the default (REBORN_OLDVOL reverts; REBORN_OLDFREQ restores the old scale).

Picture textures (same routine): without flag 2 the stored scale becomes 17·s + 1, with flag 2
1 − s (previously every picture used 1 − s). REBORN_PICT1MS restores the old rule.

## Camera projection (0x52e150; primary rays captured in technocity)

Image-plane half-width = zoom_x · tan(0.4 · fov), half-height = half-width / (width/height)
(square pixels), whatever the document's proportions. Checked against 128 primary rays from
Bryce's tracer entry 0x5e3f40 in technocity (64×38 render): 0.3546 · tan 24° = 0.1579, matching
to 4 decimals. Replaces the fitted diagonal model (REBORN_FOVDIAG keeps it).

Note: brkdump.sh, brkwatch.sh and brkprobe.sh opened "C:\scenes$S.br3" (a quoting slip), so
Bryce started without the scene and they probed the default document; fixed. Earlier findings
from those three probes should be re-checked.

## Cube size (technocity's centre ray, caught at the tracer 0x5e3f96 under gdb)

Bryce's cube spans ±0.5 of its in-memory object matrix (bbox routine 0x53ee00 returns
[-0.5, 0.5]³), and that matrix is half the record's rows: in record terms a cube is ±0.25.
The centre ray hits cube 68 at t = 12.749, at local x = +0.5 of the memory matrix. Spheres and
other primitives keep their sizes. Texture bounding boxes follow the cube's extents.
Technocity 0.228 → 0.883, spacestation 0.848 → 0.999 (structure).

## Channel mixer (0x561110)

Each channel holds slots A/B/C and a selector. The colour starts as A (or the channel's own
colour at +0x10 when A is empty). Selector bits 2|4 mix in B (or the colour at +0x1c):
- 4: A + clamp(value of C, 0, 1)·(B − A); a picture's value is its fourth byte (0x5c7a69).
- 2: A + clamp(q², 0, 1)·(B − A), q a per-hit quantity (hit +8 / arg +0x20, not decoded yet).
The diffuse channel now uses the selector-4 mix; selector 2 still takes B.

Selector 2's quantity (gdb at 0x561a5f, animatetutor): q = hit world y / the object's world
bounding-box top (7.054 / 7.25 = 0.97297 = st0). So selector 2 is an altitude blend
A + clamp(q², 0, 1)·(B − A). Both mixes now drive the diffuse and ambient colour channels
(the ambient channel is where selector 2 appears in the tutorial scenes).

## Bump (0x5a68a0, 0x5a6ea0, 0x5b10c0, 0x561540)

- Per texture component with word c+4 set: d_i = value(p + 0.001·e_i) − value(p) in texture
  space (the shifted point goes through the texture-wide turbulence on its own), vector
  d / sqrt(d·d + 0.5/(octaves+1)). Only such components take part: the first sets the vector,
  later ones blend in by their blend mode (2 average, 3 product, 4/5 the max/min component's,
  6 clamped sum, 7/18 difference, 17 screen-like, 8..16 mix by the value blend's weight).
  Verified against Bryce's evaluator on every texture of kairock and eteggs
  (tools/re/bumpcheck.py, examples/bumpval).
- The texture hands the vector on unchanged for object and world mappings; other mappings use
  n.x·U + n.y·V (surface tangents).
- The mixer 0x561540 reads the channel descriptor (slot pointers at +0/+4/+8, mode bits at +0xc,
  amount at +0x10) and the per-texture records (+0x144 + 48·i: value at +0x150, vector at +0x158).
  Mode &6: vector = A + (B − A)·w; &4: w = clamp(C's value, 0, 1) (constants 0 and 1 at 0x629640,
  0x629660), &2: w = (0x380)² clamped. gdb, ui/real/bmix.sh, b3dboxanim (614, 290): slots
  (3, 1, 2), A's vector (-0.0096554, 0.0218721, 0.0711311), B's (0, 0, 0) (its leopard component,
  type 23, value 0.719213, is flat there), C's value 1, result 0.
- The material (0x561540) mixes its bump slots' vectors with the colour mixer's weights, then
  normal' = normalize(normal − 20·bump·vector); material flag 0x10 also fades it with distance
  (not modelled). Texture point for object mapping: hit local point (±0.5 of the memory matrix)
  times the scale, offset (emulated 0x55f440 on kairock's cube).

### Parametric picture mapping on the cube, and picture lookup (gdb, kairock)

- Mapping mode 2 (0x55f9c8) reads the hit record's surface parameters: (u, v) at hit+0x50/+0x58,
  dP/du at +0x60, dP/dv at +0x78, and maps (u, v, 1) through scale, rotation and offset.
- On the cube's −z face Bryce sets u = local x + 0.5, v = local y + 0.5 on the ±0.5 memory cube
  (dP/du = (1,0,0), dP/dv = (0,1,0)). Only that face was visible in kairock; the other faces still
  use our provisional choice.
- The picture lookup (0x5c789a) uses x = w·u and y = h − h·v, so v runs up the image. It truncates
  to the pixel, wraps, and blends bilinearly with pixels x+1 and y+1 (no half-pixel offset).
  `Image::sample_bryce` implements this and is used by every material picture path (REBORN_OLDPICTSAMPLE
  restores the old lookup).

### Cube normals and the bump sign; picture bump vectors

- Bryce's cube hit normal (hit+0x30) is the +axis on both faces of an axis: (1,0,0) on ±x, (0,0,1) on
  ±z (gdb, technocity and kairock). The bump (0x5617e2) computes N − amount·G from that normal
  and turns the result towards the viewer later. On a negative face that is −(n_out − amount·G):
  the bump vector's sign flips relative to the outward normal. `Bump::cube_local` reproduces this
  (REBORN_CUBESIGNEDN turns it off).
- Picture slots (vtable+0x8c = 0x5c77f0) give a bump pair from the fourth byte, with a at the
  looked-up pixel: du = (a − a(x+1,y))/255 and dv = (a(x,y+1) − a)/255. Mapping modes 0/1 use
  (du, dv, 0). Other modes use du·U + dv·V, where U and V are the surface tangents normalised in
  world space. In selector 4, the weight slot C's vector is not used (0x5616c0), so kairock's
  picture affects only the weight.

### Sphere parametric (u, v) (gdb, earth)

- Unit local sphere: u = atan2(z, x)/2π wrapped to [0, 1), v = 1 − acos(y)/π.
  dP/du = normalize(−z, 0, x), dP/dv = (0, 1, 0). With the exact picture lookup, earth matches
  (0.891/10.7 → 1.000/0.7).
- Object Top (mode 9, 0x560a1e) maps (local x, local z, 1) through the placement, then
  u = (q.x − box.min.x)/(box.max.x − box.min.x) and v = (q.y − box.min.z)/(box.max.z − box.min.z), both
  clamped to [0, 1]. Points below the threshold height take the offset. This is the same as ours;
  only the picture lookup changed.

### Open: linked children with keyframes (torusballet), and thelight

- Object matrices at render time can be read at the tracer (0x5e4865): esi+0x88 is the hit object.
  Its world 3×4 matrix is the 12 doubles at object+0x388 (0x604cb0 result, transform at +0x168).
  The in-memory matrix is half the record's rows.
- Object transform in memory (object+0x168): +0x100 is the origin translation A (record 0x11c/0x164),
  +0x160 is the keyframed L (rotation·scale and position; record 0x17c/0x1c4), and +0x220 is the
  world matrix. In row-vector form, a root object's world is A·L; a linked child's is
  A_c·L_c·L_parent. The parent passes on only its L, not its origin (torusballet, fitted to 3e-4).
  Origin tracks (Obj_eOrigin) animate A: Torus 2's last key is (5.2036, 0.4494, 6.9031). The
  linked-parent transform now uses (0x17c, 0x1c4) (REBORN_OLDLINKPARENT restores the full
  placement). torusballet's tori now interlock as in Bryce; the remaining difference is the glass
  material.
- thelight: Bryce's primary rays match ours (projection and pan; the forward direction falls at
  pixel (47.98, 28.30) of 64×48). The remaining difference is in the objects or materials, not the camera.

### Shadow rays through transparent objects (0x5e2b62 → 0x5e7070 → tracer → 0x5e32f0)

- A shadow ray is traced through the scene. At each transparent hit, the shading sample S supplies
  a filter colour (S+0x54, the transparent colour) and a transparency T (S+0x60). If S+0xc0 > 0,
  then T ×= 1 + c·((0.98·|cos|)^S+0xc8 − 1); if S+0xd0 > 0, then T ×= 1 + c·|cos|^S+0xd8. Here
  cos = shadow ray · hit normal, S+0xc8 = 0.8 and S+0xd8 = 4.
- c (S+0xc0 = S+0xd0) = 1 − e^(−10·(ior − 1)): 0.99448 for ior 1.52 (torusballet) and 0.09516 for
  1.01 (thelight's glass). T can exceed 1, so glass brightens what is behind it.
- The light loop multiplies the light colour by the filter colour, separately from the amount T,
  which goes into the shadow lerp A·(T + (1 − T)·S_light).
- Implemented for light objects (`Scene::transmit`; REBORN_OLDSHADOW restores the binary test).
  torusballet 0.600/21.0 → 0.693/17.6. The sun still uses the scalar test: switching it
  (REBORN_SUNTRANSMIT) is mixed, probably because of volumes on the shadow ray (flag 8 path,
  0x5e4ddc), which is not decoded yet.

### Transparency channel; thelight findings

- Transparency channel (index 8, 0x5624e0): v = the channel's mixed value (slot A's texture value,
  or the channel constant at +0x10). S+0x60 = min(1, (1 − v) + material float 0x2a8). Not yet
  compared against our `trans_at`; needs the constant and 0x2a8 for a few materials.
- thelight: Bryce's in-memory matrices for all 15+15 cones, the glass spheres and the mesh equal our
  record placements (×½), and the cone shape matches ours: memory-local apex at y = +1, radius
  (1 − y)/2 (fitted on tracer hits). Camera and geometry are therefore right. The difference is
  shading: the cones' material (flags 0x1000b, transparency driven by world-mapped jupiter4) and the
  glass do not go through 0x5e4bc0's material call in 20,000 sampled hits. Another shading path
  (0x5e82eb / 0x5e8ca9 / 0x5e9088) handles them; next to read.
- Sun shadows through volumes: switching the sun to the transmit rule while keeping volumes'
  scalar transparency still moves opaque-only scenes (booleanwaist, discorock). So the difference
  is not volumes; left on the old test until it is understood.

### Material flag 0x40: textures on

- The tracer evaluates a material's texture channels (0x561a30) only when the global setting
  ([ecx] & 0x200) is set and the material's flag word (memory 0x324 = file 268) has 0x40
  (0x5e4958); otherwise it goes straight to 0x5e4c13. In thelight, 159 of 200 sampled hits are the
  beam cones' material (flags 0x1000b), which holds a jupiter4 transparency slot that Bryce never
  evaluates. Materials without 0x40 (and not volumes, 0x100) now drop their texture slots
  (REBORN_TEXFLAGOFF keeps them). thelight 0.397/54.0 → 0.431/53.1; no other scene changes.

### Transparency composition (tracer 0x5e674c..0x5e69c6), work in progress

- The shading sample S (0x5678a0) copies material fields: S+0 = flags (0x324), +0x04 diffuse colour
  (0x178), +0x18 (0x1a4), +0x30 (0x1d0), +0x48 (0x1fc), +0x54 transparent colour (0x228), +0x60
  transparency (0x2a8), and so on.
- Textured transparency: S+0x60 = min(1, 1 − v + transparency) (gdb at 0x562510 in randomspheres:
  1 − v = 0.6209 → 0.9071 with transparency 0.2863).
- When S flag 8 is set and S+0x60 > 0, a transmitted ray is traced and the colour becomes
  colour + T·(behind − colour), a lerp rather than an addition. The material's flag 8 alone does
  not gate it: torusballet's glass has flags 0. S+0 is probably updated during evaluation.
- Volume layers are composited afterwards (0x5e69c9: lerp, or additive with flag 0x2000).
- Experimental: REBORN_TRANSLERP uses the lerp and the formula above. REBORN_REFLAFTER adds
  reflection after the lerp; Bryce's reflection block (0x5e5196..) runs before the transmission, so
  that variant contradicts the code even though it scores better.
  - Results: b3dboxanim 0.832 → 0.940, randomspheres 0.936/10.1 → 0.989/4.0, thelight → 0.490.
  - Losses: citydesertdusklanding, skeletondream and camerascene; with reflection inside the lerp,
    watertest and duck as well.
  - Next: how reflection enters `edi` before the lerp (it is probably weighted already), and the
    Fresnel handling.

### Reflection and transmission weights (shader object 0x6379ac, vtable 0x62c8f8)

- vtable +8 = 0x5e32f0 (shadow transmittance), +0xc = 0x5e3480 (reflection weight),
  +0x10 = 0x5e3630 (transmission weight).
- The shading sample S mirrors the material's 28-byte channel structs: values at memory 0x254 + 28k
  ↔ file 580 + 40k. S+0x78 is reflection (k = 4), S+0x88 is memory 0x334 = file 884 (refraction
  index), S+0xb0 is metallic (0x2fc).
- With T = S+0x60, c = 1 − e^(−10·(ior − 1)) and p = (0.98·|cos|)^0.8:
  - transmission weight Tm = T·(1 + c·(p − 1));
  - reflection weight = R + T − Tm, so reflection gains what transmission loses.
- Transmission colour = transparent colour × lerp(white, diffuse colour, u), with
  u = 1 − e^(−4.32808·max(ior − 1, 0)).
- Reflection colour = 1 − (1 − diffuse)·metallic·|cos|^S+0xb8 (not ported yet).
- Ported for refracting surfaces (REBORN_SCHLICK restores the fitted Schlick Fresnel):
  camerascene 0.929/13.1 → 0.982/8.3, thelight 0.431/53.1 → 0.610/43.0,
  torusballet 0.693/17.6 → 0.740/16.7. Totals 46.39/14.9 → 46.69/14.6.

- Now the default for non-refracting materials (REBORN_NOTRANSLERP restores the old rule).
  Transparency with ior ≤ 1 is a lerp, colour + T·(behind − colour), and textured transparency is
  min(1, 1 − v + transparency). Refracting materials keep the weighted additive transmission
  above. b3dboxanim 0.832/24.2 → 0.940/18.6, randomspheres 0.936/10.1 → 0.989/4.0,
  discogateway 0.644/26.6 → 0.713/27.7. No scene got worse. Totals 46.69/14.6 → 46.89/14.4.
- storm: Bryce's matrices for 60 sampled cones equal ours, and a 640-px render matches the
  reference closely. Its low score comes from aliasing at the 128-px scoring size.

### Octave accumulator 11 (0x5b0280); planes seen from below

- Accumulator dispatch 0x5b05c0: index (w>>8)/10. 0 is 0x5af190; k ≥ 1 is the table at 0x5b0670
  (k − 1).
- Accumulator 11: a = 2π·noise10(point/4, 3-D). The point becomes
  ((x + 12·cos a)/2, (y + 12·sin a)/2, z/2), then the octaves run as accumulator 1 (scale 0.5,
  gain 1.8, normalised by the weight sum).
- TurbuCloud8 (sulfurplanet, discogateway) now matches Bryce's evaluator (texcheck: max difference
  0.0006). discogateway 0.713/27.7 → 0.823/16.7, sulfurplanet 0.618/21.4 → 0.730/20.3. Totals
  47.11/14.1.
- Open: sulfurplanet's sky plane (y = 20, transparency 0 with a TurbuCloud8 transparency texture)
  sits above the camera. Bryce renders it with a mean T of 0.81 (gdb at 0x562510). We cull it as
  the inside face of a solid; REBORN_PLANEBOTH shows it, but it comes out too opaque (mean T about
  0.5). That points at object-mode texture placement on planes, not yet decoded. Shadow rays now
  read textured transparency (`trans_at`).
- Resolved. Object mapping on a plane: texture point = memory-local point·s/20 (local = world / memory
  row), i.e. a box of ±10 memory units (±5 of ours). Planes are now seen from both sides
  (REBORN_PLANECULL restores the culling; REBORN_PLANEBOX1 the old box). sulfurplanet 0.730/20.3 →
  0.839/11.8; totals 47.23/14.0.

### Surface haze and ground fog (0x594620 from the tracer, 0x5e6696)

- The tracer passes the ray's travelled distance (ray +0x68, accumulated at 0x5e47d7) and the ray
  itself to the same routine that hazes sky rays. Surfaces therefore get exactly the ground fog
  and haze steps above, with t = hit distance in place of scale/(2·|d.y|). They are gated by sky
  flags 0x80 on and 0x400/0x800 off.
- Ported as `ExactDome::along`, used for every Bryce sky except AtmosphereOff, which keeps the
  fitted model; the exact one made calypsospacebase worse, so AtmosphereOff probably uses other
  parameters. REBORN_FITHAZE restores the fitted model everywhere.
- Results: thelight 0.594/45.4 → 0.803/27.6, channelmarker 0.807/6.4 → 0.930/2.0,
  wetdune2 0.711 → 0.822, torusballet 0.740 → 0.779. Totals 47.23/14.0 → 47.64/13.4.

## Session (Windows PC): debugger route, terrain grid, volume march corrections

* **Debugger route on Windows.** WSL2 Ubuntu 22.04 + wine 6.0.3 + gdb 12.1 + Xvfb, prefixes
  /home/claude/wineprefix{,2} with the user's CD folder mapped as a cdrom D:. A fresh 640-px Bryce render
  of earth there equals the reference exactly. tools/verify.sh runs under Git Bash and drives Bryce
  through `wsl.exe` (REBORN_WSL).
* **Sampling is not the problem.** Rendering every scene at its reference width (aa 1) instead of
  128 px leaves the fidelity scores essentially unchanged (storm 0.354 -> 0.361).
* **Heightfield grid spacing is 1/N.** gdb at the bump call 0x5617e2 (hit record esi: +0 world point,
  +0x30 normal, +0x48 = ray distance, checked against |p − camera|) gave Bryce's terrain hits in
  arrangingobjectscompleted. Mapped into the grid (examples/hfconv), they lie on the bilinear surface to
  2e-4 of the box height when vertex i sits at local −128 + i (spacing 1/N of the box), against up to
  1e-2 with spacing 1/(N−1); transposed or mirrored grids are far off. Our hit distances along the
  same rays now match Bryce's to 4e-3 (were off by up to 0.19). REBORN_OLDGRID restores 1/(N−1).
* **Bump vector checked.** At those hit points, with Bryce's normals, our bumped normal equals
  Bryce's to 5 decimals (examples/bumpat). Material flag 0x10 fades the bump with distance
  (0x561740..0x5617a4): amount = 20·bump·e^(−x), x = max(0, texture+0x168 · ray distance · k), k =
  0.00016 for 'brtx' textures and 0.0004 for pictures (constants 0x6296a0 / 0x6296a8; e^ via
  2^(−x·log2 e)). Ported (Bump::fade): x = the hit distance times the first slot's x scale times 0.00016 for a
  procedural texture, 0.0004 for a picture (gdb at 0x561742, real/vfb: Alien38 factor 0.51, its scale).
* **Volume march 0x5e7ce0 corrected** (static reading, workdata notes): the opacity's inner term is
  e^{6(1 − HTEdge)} with HTEdge = shading sample S+0x98 = file 888 (0x5e8329 `fsub [esp+0x278]`), not
  e^{6d}; d is not clamped to 1; the colour is S+4, the diffuse colour (file 300 or the diffuse
  texture), while file 872 only filters light leaving the volume. clouds 0.909/36.6 -> 1.000/0.5,
  dockworld4 0.924/1.6 -> 0.968/0.9. Still open: step × ray depth when depth > 1 (0x5e868b), the
  interior filter on shadow rays, and the two other marches:
  * 0x5e8610 (flag 0x200, discogateway's torus): exponent 40·step, normal from the density gradient,
    full light loop 0x5e2680 per sample.
  * 0x5e9f20 (flag 0x400, light beams in lightcompleted, movingsmoker, pendulum, skeletondream, vlx):
    no shadows cast, exponent 10·step, opacity from scattered light Lsum = min(1, Lsum + k·I·α) with
    k = 0.02 for the sun and 0.09 for other lights, colour = diffuse × light colours.
* **Sky flag 0x800000** (record 268; brycetitleart has 0x3c800200) is a volumetric light-scatter pass
  (march 0x5eac30, 500 steps; 0x1000000 gives 1000): along the ray up to 64 units, for each light,
  acc += colour·I·(1 − t/64)·2·D·1.2 (I with falloff, ×2.4 for non-sun lights, shadowed unless light
  flag 0x800), C = min(acc/(2N), 1) added to the pixel. D = sky memory +0x2f8 (record 832 inferred).
  It only brightens, so brycetitleart's near-black reference needs another explanation.
* **Objects on paths** (bouncingbal): Bryce's render-time ball is at (1.8949, 1.0807, 1.8949) at
  t = 5 = duration, near but not on the last node (1.9106, 1.0181, 1.9106). The Obj_ePathT track (big
  endian) holds key 0 = 5.04 and a 13-pair (x, y) table ending at (1, 1); not decoded yet.

## Paths, decoded (0x57ddd0 segment builder, 0x5182f0 track evaluation)

* Path nodes in memory (path+0xb34, 0x68 bytes): xyz, then tension/continuity/bias f32 at +0x18/+0x1c/+0x20
  (file node +24/+28/+32; bouncingbal's bounce nodes have T = 0.96). The path parameter s (memory
  +0xbf0) is in node units: segment floor(s), uniform fraction, no arc length.
* Segments are cubic Béziers (0x57cb20) with Kochanek–Bartels handles at 0.25 (0x629ffc):
  out = 0.25(1−T)[(1+C)(1+B)(p−prev) + (1−C)(1−B)(next−p)], in likewise with (1−C)/(1+C) swapped;
  end node p (neighbour q, its handle h on this segment): p + a(q−p) + a(1+C)(h−q), a = T + 0.25.
* Obj_ePathT: keys every 48 bytes (value f32 at 192 + 48k, time f64 at 148 + 48k), then a time map
  (count +8, 28-byte (x, y, word) points from +44; 2-D Bézier segments with 0.4 handles, 0x51c660).
  t' = map((t − t0)/len)·len + t0, then linear between keys.
* A child of a path sits at the path point (its own translation does not enter). bouncingbal's ball:
  (1.894902, 1.080665, 1.894902), Bryce (1.8949, 1.0807, 1.8949). REBORN_OLDPATH restores u = t/duration.

## Texture per-hit globals (0x5b10c0, gdb at 0x5b1161)

Bryce's texture call sets three globals that filters and blends read, from its two arguments: the
mapped texture-space point (arg 1, point at +8) and the hit normal (arg 2 = hit+0x30, then +0x18 the
ray distance, +0x20/+0x28 the surface (u, v)):
* g358 (0x637358) = 1 − |n.y| (slope);
* g388 (0x637388) = clamp(2·n.x, 0, 1) (was taken as |n.y|);
* g500 (0x637500) = the texture-space point's y (was 0).
Checked on 8 sand hits in arrangingobjectscompleted: every value matches. With them, the "Fire" texture
(filter kind 10, gain −3, bias 1.318) is 0 there, as Bryce's evaluator returns (gdb at 0x5a8170: value 0,
colour (216, 193, 140)). Mean colour error over the 54 references 12.7 -> 12.2 (kairock 8.2 -> 4.1,
animatemat 16.2 -> 13.1); structure dips slightly in some sand scenes (rendertut 0.962 -> 0.947).
REBORN_OLDGLOBALS restores the old values.

## Cone parametric (u, v) (gdb at the picture evaluator 0x5c77f0)

At 0x5c77f0 (ecx = the CPictTexture, arg 1 the mapped point at +8, arg 2 = hit+0x30) the umbrella cone of
arrangingobjectscompleted gave (u, v)·2.36 for three hits. v = (y + 1)/2 was already right; u is
atan2(z, x)/2π wrapped to [0, 1), the sphere's convention (it was atan2(x, z)/2π + 0.5). All three hits
now match exactly. Cylinders are not probed yet and keep the old rule. REBORN_OLDCONEUV restores it.

## World-mapped pictures (gdb at 0x5c77f0)

The blanket's picture (mode 1, scale (0.08, 0.08, 0.01), so f = (2.36, 2.36, 1.17)) reaches the picture
evaluator as (0.5·f·x, −0.5·f·y, 0.5·f·z): hit (0.47901, 1.28328, 1.45639) -> (0.56523, −1.51427, 0.85199).
So pictures take the same half as procedural world textures, with y mirrored; the old k = 2 fit is gone
(REBORN_PICTK=2 restores it). The flip's order against a texture rotation is unchecked.
arrangingobjectscompleted 0.920/14.4 -> 0.956/12.6, camerascenecompleted 0.973 -> 0.982.

## Untextured terrains use their plain material

terrain1's terrain material has flags 0 and no texture slots: Bryce's tracer never calls the material
channels (gdb at 0x5e4bc0: no hits during a full render) and the reference terrain is the flat grey of
the diffuse colour 0.499. The invented altitude ("mountain") colouring for untextured terrains is gone
(REBORN_MOUNTAIN restores it). terrain1 0.873/18.3 -> 1.000/1.1, creatingobjectscompleted 0.929 -> 0.986,
materials1 0.907 -> 0.979; lavalake's structure rises (0.912 -> 0.967) while its colour error grows (11.8 -> 14.9).

## Transparency lerp needs material flag 8 (0x5e674c)

The shading sample's flags are the material flag word (0x5678a0: S+0 = memory 0x324 = file 268). The
tracer's transmission lerp starts with `test byte ptr [esp+0x118], 8; je 0x5e69c9`: without flag 8 there
is no lerp. Those materials take the weighted transmission 0x5e3630 instead (added on top of the surface,
filtered by the transparent colour; for ior ≤ 1 the weight is T itself). The beach ball (gdb: S flags
0x10040, T 0.3729, transparent colour red) therefore stays yellow; the tutorial scenes' "moon" sphere uses
that material (animatetutor 0.987 -> 0.996). REBORN_TRANSLERPALL restores the lerp for every non-refracting
material. Over the 54 references: structure 48.10 -> 48.15, colour unchanged.

## Non-sphere volumes: depth w = 1

The volume march's depth call (0x5e831c, `call [edx+0x164]`) on pendulum's cylinder volume goes to
0x5496d0 = `fld 1.0; ret 4` (constant at 0x628900) and returns 1.0 at every sample: only spheres override
it (1 − |p|, 0x59c2e0). Cylinders and cones now use the exact march with w = 1 in their memory-local
frame (twice ours). pendulum 0.922 -> 0.953 (colour 8.2 -> 8.5). Open: Bryce's disc looks like a
reflective surface (material reflection 0.8, flags 0x10148), not the flat blue the march gives.
REBORN_SPHEREVOLONLY restores the old fitted march for them.

## Custom skies at night: the exact dome

wetdune2 (Custom, flags 0x340000d9, sun 33.5° below the horizon): gdb at the dome routine 0x5913c0 read
c324 0, c330 (0, 0.0235, 0.2431), A (1, 0.686, 0.416), B (0.2, 0.278, 0.239), C (0.276, 0.276, 0.345),
c378 = c3e8 = 6, c380 = c3f0 = 1, c4c0 0.09, haze scale 6.445, c558 4.883, c560 322.07, c568 0.792,
c574 (0.534, 0.885, 1.732): all equal to ExactDome's set-up. Custom nights now use it (the fitted night
colour only with REBORN_NOCUSTOMNIGHT). thelight 0.803 -> 0.889, torusballet 0.780 -> 0.850, wetdune2
0.822 -> 0.844.

## Object shear and the terrain triangle split

* **Shear** (Obj_eShear, 3 doubles): beautdesert2's Terrain 1 has (0, −0.02114, 0). Bryce's render-time
  matrix (object+0x388) and the record both have z row = S_z·(ẑ + shear₁·x̂), where our track rebuild
  (diag(S)·R) had dropped it; the terrain then sat 1.75 grid cells off. Components 0 and 2 are not seen
  non-zero in the samples and are not applied. REBORN_NOSHEAR drops it.
* **Triangle split**: Bryce splits each terrain cell along the (x+1, z)–(x, z+1) diagonal (hits in
  arrangingobjectscompleted lie on it exactly). REBORN_OLDDIAG restores the other diagonal.
* With both, our hits on beautdesert2's terrain equal Bryce's (t 150.73026, normal (0.2169, 0.7853,
  −0.5800) against (0.2166, 0.7854, −0.5799)). Scores dip slightly (beautdesert2 0.869 -> 0.849): the
  remaining shading differences were partly masked by the geometry error.

## Sun intensity 287/255; beautdesert2's shadowed terrain (open)

* The sun object's intensity (+0xbc0) is set in the sky set-up at 0x5901e0 as x·287/255 (0x62a9f0); gdb
  gives 1.12550 in beautdesert2, arrangingobjectscompleted, earth and wetdune2 (night: the flipped moon
  direction, same intensity). It replaces the fitted 1.1 (REBORN_SUN11). Scores neutral overall.
* beautdesert2 (gdb in the light loop 0x5e28b3 / shadow call 0x5e2b62): at the probed foreground terrain
  hits the sun's colour is (0.780, 0.996, 0.973)·1.1255 but the shadow routine 0x5e7070 returns T = 0, so
  the colour before haze is only ≈0.113·diffuse (fill/ambient); haze then brings it to Bryce's 0.47. Our
  geometry and colours equal Bryce's at those hits and our sun ray from them is clear; Bryce traces the shadow
  ray (0x5e765f, ray = hit point along the sun) without reaching its surface or shadow-hit handlers (0x5e4865,
  0x5e4da3). Why it returns T = 0 is the next thing to read (candidates: the ray starting "inside" the
  terrain, or the tracer's inside-object path with interior absorption). arrangingobjectscompleted's sand
  gets T = 1 under the same probe.

## Cloud shadows (0x594130) — beautdesert2's dark foreground, solved

A shadow ray that hits nothing calls the sky's 0x594130 (tracer 0x5e45e6: `cmp byte [esi+0xc1], 1` then
`call 0x594130`), which multiplies T (ray +0x228) when sky flags have 1, 0x10 and 0x1000 and lack 0x800,
for d.y > 0. Per cloud layer, where the ray crosses it (same coordinates as the sky's layers; memory
+0x4d0/+0x4c8 heights, +0x4f8/+0x500 and +0x4e8/+0x4f0 winds, +0x508 scale):
* coverage k = cover + 0.5·(2v − 1)·amp (high) or cover + (2v − 1)·amp (low);
* when +0x510 (record 344) ≠ 0: k ×= 1 − c510·(1 − clamp(0.8·Σ f·noise₅(a·X/f, b·c518/f, a·Z/f))),
  f = 1, ½, … while > 0.001 (noise type 5 = 0x5ac850 via the dispatch table at 0x5af120; a, b = 40, 0.008
  high, 20, 0.005 low; c518 = record 352);
* T ×= (1 − clamp(k, 0, 1))·d.y.
Found by following beautdesert2's foreground hits: gdb showed the shadow routine returning T = 0 for
rays that reach the sky (no surface hit, 0x5e2b62 / 0x5e765f), sun intensity 1.1255, colour before haze
≈0.113·diffuse. Ported as ExactClouds::shadow on the sun's visibility. beautdesert2 0.837/35.5 ->
0.999/6.8, torusballet 0.847/10.7 -> 0.935/7.0; none worse. REBORN_NOCLOUDSHADOW turns it off.

## Cloud wind and octave sources (gdb at 0x5913c0, sky memory +0x150..+0x1c0)

The cloud layers add memory +0x188/+0x190 (wind) and scale by +0x510/+0x518, copied at 0x58ffaa..0x590067
from +0x188/+0x190 and +0x1b0/+0x1b8. In syncrovelo, beautdesert2 and oldcanyon the memory wind is 0 although
record 304 holds 1294 / 0.5 / 0, and +0x1b0 equals record **856** (0.8, 0.8, 0), not 344 (0 everywhere).
Where Bryce's loader takes these from is not found yet; using wind 0 and record 856 makes syncrovelo's low
cloud texture arguments and values equal Bryce's (args 359.9097, 360.4958, 104.8828, v 0.44079 vs 0.44080)
and its sky colours match to 1e-4. Over the references: storm 0.333 -> 0.954, syncrovelo 0.704/26.3 ->
0.995/2.4, bouncingbal 0.953 -> 0.999, wetdune2 0.842 -> 0.929, watertest 0.903 -> 0.948; pendulum 0.954 ->
0.941. Totals 48.57/10.6 -> 49.65/9.5. REBORN_RECORDWIND / REBORN_OCT344 restore the old readings.

## The sun lights by its own flag, not by the sky mode

Bryce's light loop uses a light only when its flags (+0x87c = record 0x110) have 0x100, and that holds for the
sun too. heirspinner (Atmosphere Off, sun flags 0x400501) gets the sun at I = 1.1255 alongside its light
object (gdb at 0x5e28b9, shadow T = 1), and statue's sun (flags 0x400) is off. The old "no sun with the
atmosphere off" fit is gone (REBORN_OFFSUNMODE restores it); the halved surface ambient for Atmosphere Off
stays (still fitted). heirspinner 0.825/6.0 -> 0.998/1.4, calypsospacebase 0.766/22.7 -> 0.836/12.4.

## Tried and reverted (for the next run)

* **Inner faces of entered objects**: letting a ray transmitted into an object see that object's inner faces
  (Bryce's inside list, 0x5e23e0) fixes the tutorial "moon" (0.9964 -> 0.9997) but costs discogateway 0.034
  and others; the rule for ordinary transparent surfaces is not observed in Bryce yet.
* **Light-scattering volumes (0x5e9f20) on light objects**: building the light object as a beam volume helps
  pendulum and skeletondream but shows movingsmoker's cone light as a green cone that Bryce does not draw,
  and makes vlx's beams far too strong. Open: whether the tracer sees light objects at all (probably only
  with a visibility flag), and the per-light intensity used in Lsum.
* **Stars** (lunarspacetracking: ~1,900 star pixels, structure 0.998): not in the dome routine 0x5913c0's
  flag-0x8000 branch (that is the moon) nor the 0x4000 branch (rainbow); still to find.

## C3dSlab is infinite in x/z

renderanimate's "Water Slab 3" has memory matrix diag(0.4, 0.0879, 0.4) at the origin, yet Bryce's camera
rays hit its top face (y = 0.0879, i.e. local +1) at x = −1.95, z = −6.23 (gdb at 0x5e4865, direction-filtered
probe workdata/dirhit.sh). The slab is Bryce's infinite slab: ±1 in local y, unbounded across x/z. Ported as
a ±1e4 box (REBORN_FINITESLAB restores the finite box). b3dboxanim 0.933/18.3 -> 0.990/8.3, animatecamera
0.899 -> 0.952, lighttut 0.956 -> 0.990, lightcompleted 0.956 -> 0.984; totals 49.97/9.1 -> 50.19/8.6.

## Open: water slabs seen from above (renderanimate, animatecamera)

Bryce's water sample (renderanimate, gdb at the material call): diffuse (0, 0.0196, 0.0353), T 0.7797, R 0.3729,
S+0x88 (memory 0x334, "ior") 0.5932, flags 0x10040. With 0x334 ≤ 1 the interior absorption (0x5e43ea..) is 1
and the transmission weight stays T; the interior filter would be record 872 = (0.508, 0, 0). Yet Bryce's pixel
(35, 73, 101) has almost no red from the sand below, while ours shows the sand through the water. The inside
path (filter / what the transmitted ray sees) needs reading next.

## Textured reflection is value × the channel constant (0x562544)

The material channel routine stores diffusion, ambience and specularity (channels 5–7) straight from the mixer,
but reflection (channel 9) as the mixed value times the reflection constant (memory 0x2c4), or 0 when that
constant is ≤ 0. gdb on wetdune2's ground (flags 0x48): S+0x78 is 0.106 / 0.337 / 0.146 where our texture value
is 0.300 / 0.955 / 0.414, i.e. × 0.353 = its reflection constant; its colours match ours exactly.
wetdune2 colour 17.2 -> 9.6 (structure 0.929 -> 0.916), technocity 0.899/8.9 -> 0.909/7.5. REBORN_RAWREFL
keeps the raw value.

## Night light colour = the dome's night colour C

At night the sky set-up copies the night colour C (+0x3dc) into the sun object's light colour (sun +0xbb0,
0x590222..), used at intensity 287/255. wetdune2's light loop (gdb at 0x5e28b9) has colour (0.2762, 0.2762,
0.3452) = ExactDome's C. The fitted "half the sun colour" is gone (REBORN_MOONK keeps it). Colour error
over the references 8.4 -> 7.4 (materials1 10.1 -> 1.7, rendertut 15.6 -> 4.3, materialscompleted 15.2 -> 5.1,
lighttut 6.3 -> 2.3); structure dips in a few (animatemat 0.910 -> 0.893).

## Output clips at 1

Bryce's 8-bit output clips each channel at 1: bouncingbal's sky reaches blue 255 where our soft shoulder above
0.8 gave 238. The shoulder is gone (REBORN_SOFT keeps it). bouncingbal 0.999/4.1 -> 1.000/0.8 (passes);
colour mean 7.4 -> 7.1.

## Transmitted rays see the entered object's inner faces

The tracer pushes an object on the ray's inside list when it transmits into it (0x5e68c1 → 0x5e23e0, counter
at object +0x890; popped on the way out). gdb on animatetutor (workdata/orighit.sh): rays that start on the
beach-ball sphere and head inward hit Sphere 3 again on its far side, i.e. its inner face. Rays that merely
start inside a solid (sulfurplanet's camera) still skip inner faces. Ported with a per-thread "entered object"
(REBORN_NOENTERED restores the old culling). animatetutor, animatetutorcompleted and editingmapcompleted
0.9963/1.9 -> 0.9997/1.0 (pass); discogateway 0.812 -> 0.778, sulfurplanet 0.849 -> 0.842.

## Interior filter on light seen through an object (record 872)

gdb on renderanimate's water slab: the material's memory 0x328 = (0, 0.5216, 0.6431) = record 872 (found in the
file by examples/findbytes), and Bryce's transmitted rays pass straight through to the sand. The tracer's
interior filter (white with flag 8, else memory 0x328; 0x5e41a6 / 0x5e41db / 0x5e44e1) colours light that
travelled inside the object, so the sand reads blue-green. Ported as Material::interior on transmitted rays
(REBORN_NOINTERIOR skips it); the flag 0x4000/0x8000 variants are not ported. renderanimate 0.798 -> 0.993,
lighttut 0.990/2.0 -> 0.999/0.9 (passes), materials1 0.993/1.5 -> 0.999/1.1; thelight 0.892 -> 0.874.

## All-positive groups are unions

syncrovelo's glass sphere and the ten cones inside it are grouped, all with role positive (0x10000048). Rays
entering the sphere (gdb at 0x5e4865, workdata/orighit.sh) report the group itself as the hit object and land
on the sphere's far inner surface, never on a cone: the group is a union even without negative or intersect
members. Ported (REBORN_NOPOSUNION restores the old rule). syncrovelo 0.9952/1.9 -> 0.9968/1.6;
channelmarker 0.929 -> 0.897 (its nested-group lattice is already broken in our render; open).

## The volume march ends at objects inside the volume

Bryce's march takes its end point P1 from the ray's hit (ctx+0x88 object, ctx+0x138 point) when there is one, so
an object inside a volume (asteroidcloud's rocks, the logs inside the fire volumes) ends the march and is shaded
behind it. Our march ran to the volume's exit and hid them. Fixed (REBORN_VOLTHROUGH keeps the old march).
animatemat 0.894 -> 0.986, animatematcompleted 0.884 -> 0.972, asteroidcloud 0.806 -> 0.903, materialscompleted
0.957 -> 0.997, rendertut 0.943 -> 0.995; none worse.

## Open: animated cloud wind (watertest)

watertest has Sky_eWindDir (0), Sky_eWindSpeed (0.5) and Sky_eWindTurb (0.8 = the octave mix +0x510) tracks;
at t = 3.26 Bryce's memory has wind x +0x188 = 327, +0x190 = 0 and +0x1b8 = 327 (the octave noise's y input).
That is roughly speed × time × 200 (326.3) but not exact; syncrovelo (no wind tracks, record 304 = 1294, t = 13)
and beautdesert2 (t = 0) have 0. The writer of +0x188 at render time is not found yet (only UI code writes it
statically). Our clouds use wind 0, so watertest's cloud pattern differs.

## Intersect members combine as a union

eteggs' Group 2 is Terrain 1 (positive, transparency 0.6) with seven disjoint spheres in the intersect role
(0x60). Bryce's camera rays hit the group on the terrain inside each sphere (gdb at 0x5e4865: group hit at
t 8.85, Terrain 1's surface inside sphere 7's span), so the solid is (∪ positives) ∩ (∪ intersects) −
(∪ negatives), not "inside every intersect member". The green patches and eggs now appear (REBORN_CSGALLINTERSECT
keeps the old rule); eteggs' score dips (0.713 -> 0.681) while their shading is still off.

## A terrain's solid lies below its surface in world terms

eteggs' Group 1 is the ground plane minus Terrain 2, which has a negative y scale (its cracks). Bryce's camera ray
crosses y = 0 into the crack and hits the group on Terrain 2's surface (gdb at 0x5e4865; the hit lies on our grid
exactly), where our local "below the surface" test called the ray's path outside the terrain. Bryce's solid is
below the surface in world terms, i.e. locally above it for a y-flipped terrain. eteggs 0.681 -> 0.755
(REBORN_TERRLOCALIN keeps the local test).
* Open: with this rule our cut is much wider than Bryce's thin black cracks. Terrain 2's flat areas (heights
  0.02–0.06, only 1.6 % exact zeros) put its surface just above the ground, so "world below the surface" removes a
  wide area. Bryce's exact inside rule for flipped negative terrains (or a clip range) is still to read.
* Second probe (eteggs, pixel 346,529): Bryce's ray hits the ground at (−1.29, 0.001, −3.71), uncarved, where
  Terrain 2's height is the same 0.023 as at the crack ray's ground crossing, which Bryce does carve. No
  point-inside rule separates the two. Hypothesis that fits both: Bryce treats a heightfield along a ray as one
  interval from its box entry to its last surface crossing (the crack ray's last crossing is the deep hole
  bottom; the flat ray's only crossing is just above the ground). Needs interval CSG to test; the world-below
  rule stays meanwhile (it scores better and fails only the flat case).

## Sampling parity: score at Bryce's render size

The references are Bryce renders at its render size (640 px wide at the document's proportions, 320×240 for
lighttut). score.py now renders each scene at its reference's size (aa 1) instead of 128×96, so the renderer
samples where Bryce did; fidelity.py and its thresholds are unchanged (it still compares on a blurred 64×48).
2×2 supersampling on top changes almost nothing (channelmarker only), so Bryce's antialiasing pass is not ported.
At reference size: 11/54 pass (movingsmoker joins), mean structure 0.9394, colour 6.22 (128 px: 10/54,
0.9374 / 6.48). REBORN_SCORE128 restores the old size.

## Transparent colour follows its channel's texture or picture (S+0x54)

The channel routine fills the shading sample's transparent colour S+0x54 through the mixer like the
diffuse colour: 0x562416 `lea edx,[edi+0x54]; push 4; push eax (memory 0x218); call 0x561110`, run when
the channel struct at memory 0x218 holds a texture. gdb at the tracer's material call (0x5e4bc0, after
return) on materials1's beach ball: S+0x54 = S+4 = (1, 1, 0.502) and (1, 0.498, 0.4) at two hits, while
record 524 is white. The ball's record block 496 (the transparent colour's slots, 524 − 28) holds the
same "pctx" picture slot as the diffuse block 272. Ported as Material::trans_col_tex / trans_col_pict
(`trans_color_at`), used by the transmission tint, the lerp and the shadow filter; REBORN_NOTRANSCOLTEX
keeps the constant. materials1 0.9986/1.01 -> 0.9994/0.71 (passes), materialscompleted 0.9975/1.71 ->
0.9980/1.36, arrangingobjectscompleted 0.9577/10.25 -> 0.9584/9.85; camerascenecompleted's structure
0.9869 -> 0.9854 (colour 3.67 -> 3.63), not yet explained.

## Ray depth limit 6

The tracer skips reflection and transmission once the ray's depth (ctx +0xf0) reaches
[[ctx+0x38]+0x8c]: 0x5e59f6 `mov eax,[esi+0xf0]; cmp eax,[ebp+0x8c]; jae 0x5e6689` (0x5e6689 goes on
to the haze call). gdb at 0x5e59fc reads 6 in syncrovelo and materials1; syncrovelo's rays reach depths
0..6 (counts over 4,000 checks: 852 at depth 0, 384 at 4, 151 at 5, 57 at 6). Our renders used 5; now
`render::bryce_max_depth()` = 6 (REBORN_MAXDEPTH overrides).

## Shadow filter colour: textured, flag-8 lerp, and the sun

- Per transparent hit, the tracer's shadow mode calls the shader's vtable +8 (0x5e32f0: filter =
  S+0x54, T = S+0x60 weighted by c) at 0x5e4dd9 and multiplies both into the shadow context at
  0x5e50f5 (T into +0x228, filter into +0x230).
- Flag 8 (0x5e4ddc `test [S],8`): filter = f + T·(1 − f) (0x5686f0 builds 1 − f, 0x597860 scales it by
  T, 0x597510 adds f). gdb on channelmarker's flag-0x10048 shell: S54 (0.7961, 0.8196, 0.8941),
  S60 0.8305, filter (0.9654, 0.9694, 0.9821). Flag 8 also zeroes S+0xc0 / S+0xd0 (c) at
  0x5e4d61..0x5e4d98; entry T 0.8305 = S60 exactly (exit hit 0.8277).
- The sun uses the same filter: camerascenecompleted's beach-ball shadow, gdb at 0x5e50f5: T 0.3729
  per surface (0.139 for both, which our scalar test already gives) and filter = the textured S+0x54
  (0.8627, 0.3647, 0.2902) etc. Our sun now keeps its scalar test but multiplies the sun colour by
  the accumulated filter (`sun_visibility_col`); an opaque hit keeps the filter gathered so far.
  REBORN_NOSUNFILTER / REBORN_NOFLAG8FILTER restore white / the plain filter.
- Scores: camerascenecompleted 0.9854/3.63 -> 0.9860/3.53; arrangingobjectscompleted 0.9584/9.85 ->
  0.9571/9.91; channelmarker 0.9004/1.89 -> 0.8553/2.11. channelmarker's old score relied on c > 0 on a
  flag-8 surface (T > 1 brightened its lights); Bryce's T there is 0.83, so the remaining difference
  is elsewhere (open).

## Total internal reflection: the transmitted ray goes straight on

gdb ray tree (workdata/raytree.sh: break at the tracer 0x5e3f40, ecx = ray context, depth +0xf0, and at each
return site; colour +0x21c) for syncrovelo's glass sphere at pixel (330, 10): the ray inside the sphere,
dir (-0.7411, 0.3360, 0.5812), meets the far face at cos 0.645 with ior 1.3303 (sin·ior > 1), yet the tracer
still calls itself for the transmitted ray, with the same direction, and that child returns the sky
(0.754, 0.762, 0.835). Reflection is traced too. The camera ray's colour is (0.2355, 0.5146, 0.6455). We used to
drop the transmitted ray on TIR and ended with (0.047, 0.095, 0.163); now (0.239, 0.523, 0.657).
REBORN_TIRSKIP restores the old rule. syncrovelo 0.9980/0.66 -> 0.9999/0.25 (passes), torusballet 0.9429/6.03
-> 0.9472/5.89; no scene worse.

## Light-object specular (0x5e2ed3..0x5e3198)

Per light, with V = −ray direction (esp+0xe0, 0x5e269b..), L the light direction and N·L > 0: R = 2(N·L)N − L,
x = R·V; if x > 0, per channel spec_k = x^(255·(1 − e_k)) with e the specular-exponent colour S+0x48 (record 468)
(0x5e2f52..0x5e2fa8; constant 255 at 0x62c940, `_CIpow` 0x61fc00). The highlight weight is S+0x30 (specular
colour) × m × spec_k × light colour, with m = (1 − (1 − dif)·metal·|V·N|^S+0xb8)·S+0x40 when metal (S+0xb0) ≠ 0,
else S+0x40 (specularity); specular runs only when S+0x40 > 0 (0x5e27f5). Backlit transparent surfaces
(N·L < 0, S+0x60 > 0) use |N·L| and −L instead of R (0x5e2ac1..0x5e2ae0; not ported). gdb on statue's gold
(flags 0x10000): S+0x48 = 0.9882, S+0x40 = 1, metal 1, S+0xb8 = 0, so m = the diffuse colour. Light objects now
use this Phong form (REBORN_BLINNLIGHT keeps the sun-fitted Blinn 853·(1 − e)); the sun still uses the fit.
Statue's camera ray at pixel (307, 233): Bryce (gdb ray tree) 0.771/0.527/0.241, ours 0.24/0.16/0.08 before,
0.70/0.48/0.22 after. statue 0.9976/0.41 -> 0.9998/0.19 (passes), discorock 0.909/10.4 -> 0.968/6.4, vlx
0.7945 -> 0.8150; technocity's colour error 5.39 -> 6.55 (structure 0.9319 -> 0.9347), torusballet 0.9472/5.89 ->
0.9456/6.43, channelmarker 0.8553 -> 0.8452, thelight 0.8809 -> 0.8799.

## Stars (docs/re-notes/stars.md)

Ported from the decode in docs/re-notes/stars.md: StarField::generate (0x58e250 with MSVCRT rand, grid 0x58e510 /
CellRect 0x58e7c0) from record 0x360 / 0x364 / 0x368 (seed, stars, comets), drawn in ExactDome::color_full after
the clouds with the visibility factor of 0x591476..0x5937fe (haze fade, sun disc, 1 − 3.8·max(col), cloud
coverage) and the star loop 0x593802..0x594024 (core disc, halo with haze, comet head and tail). The moon-disc
cut-out (f = 0) is not ported (its radius source is untraced). REBORN_NOSTARS turns them off.
lunarspacetracking 0.9983/0.10 -> 0.9995/0.03 (passes), earth 0.25 -> 0.20 colour.

## Sun specular, textured specular colour, shared-texture colours, 2D squares

- The sun goes through the same light loop as light objects (0x5e2e4f..0x5e2e56 compares the light's
  tag with 'sunl' only to record its intensity), so its highlight is the same Phong x^(255·(1 − e)) per
  channel, weighted by the shadow-lerped intensity like its diffuse term. REBORN_BLINNSUN keeps the fit.
- The specular colour S+0x30 follows its channel's texture like the diffuse colour: gdb on discogateway's
  textured floor (flags 0x10048) at 0x5e4bc0: S+0x30 = S+4 = (0.2275, 0.2902, 0.0549) / (0.0706, 0.1255,
  0.0471), S+0x40 = 1, S+0x48 = record 468. Block 384 (412 − 28) holds the same texture as the diffuse block.
  When a colour channel's slot holds the diffuse channel's own texture or picture, we use the evaluated
  diffuse colour (also when that texture is only approximated); otherwise the channel's own texture.
  Same for the transparent colour. REBORN_NOSPECCOLTEX / REBORN_NOTRANSCOLTEX keep the constants.
- C3dSquare / C3dDisk are imported as two-sided faces in the local y = 0 plane (Shape::Square ±0.5,
  Shape::Disk r 0.5, with the primitives' factor 2). brycetitleart's four squares frame the view at
  z = −55.8; gdb: Bryce's ray from the eye toward the sun meets square object 0x1ec4630 at
  (−2.042, 23.766, −55.800), on our top square. The exact edge size is not yet checked. REBORN_NOSQUARE
  skips them.
- Scores: discogateway 0.772/17.1 -> 0.916/12.7, kairock 0.969/4.35 -> 0.987/2.44, camerascene 0.990/2.62
  -> 0.994/1.38, watertest 0.943/13.6 -> 0.980/14.9, brycetitleart -0.05/12.0 -> 0.478/2.93; torusballet
  0.9456/6.43 -> 0.9392/7.16, sulfurplanet 0.8445 -> 0.8387, storm 0.9719 -> 0.9704 (open).

## Volume colour textures use the texture globals

The march's per-sample channel call (0x5e82eb -> 0x561a30) evaluates the colour texture like a surface
hit, so the texture vfunc (0x5b10c0) sets the globals (altitude = texture-space y, slope, ...) that colour
maps read. gdb (workdata/volcol.sh: point at [esp] at 0x5e82eb, S+4 at esp+0x1dc at 0x5e8416) on
materialscompleted's fire at (2.588, 0.699, 0.401): (1, 0.9725, 0.6941); ours with the globals (1, 0.9725,
0.698), with default globals (1, 0.839, 0.012). REBORN_VOLNOGLOBALS keeps the defaults. materialscompleted
0.9980/1.33 -> 0.9993/1.05 (passes), rendertut 0.9953/2.01 -> 0.9986/1.49, animatemat 0.9858 -> 0.9883,
animatematcompleted 0.9718 -> 0.9736; no scene worse.

## Shadow lerp: intensity and colour toward X (record 416)

Per light (the sun included), after the shadow ray (0x5e2b62 -> 0x5e7070) with transmittance T and filter f:
I' = I·(T + (1 − T)·X) (0x5e2b82..0x5e2ba4) and lc' = lc·(f + (1 − f)·X) (0x5e2bd8..0x5e2cd7; X stays on the FPU
stack), X = [[ctx+0x38]+4]+0x20, a render-wide value = sky record 416 (stored as 1 − shadow intensity). An
opaque hit leaves f = 0, so a fully shadowed light keeps lc·I·X². gdb on booleanwaist's shadowed floor
(workdata/lightprobe.sh): T = 0 for both its light object (I 5) and the sun (I 1.1255), X = 0.54 for both;
pixel (195, 385) Bryce 103/93/90, ours 44/48/65 before (fixed 0.85 intensity, blocked lights dropped),
104/94/90 now. REBORN_FIXEDSHADOW / REBORN_NOSHADOWLERP restore the old rules. booleanwaist 0.9955/2.93 ->
0.9999/0.28 and rendertut 0.9986/1.49 -> 0.9991/0.99 (pass), beautdesert2 0.9985/6.11 -> 0.9998/2.18,
discorock 6.20 -> 3.45; small losses in 14 scenes (channelmarker colour 2.11 -> 3.02, vlx 0.815 -> 0.809, ...).

## Haze routine 0x594620 (decode: docs/re-notes/haze.md)

The decode reproduces a recorded call bit-for-bit (beautdesert2's sky ray at pixel (320, 2): (0.3701, 0.3986,
0.3940) -> (0.6783, 0.6723, 0.4911); workdata/hazedump.sh, model.py). Ported in ExactDome::along: the fog colour
(+0x590) is sun-tinted with flag 0x200000 and the haze colour (+0x568) with flag 0x2000 (toward A +0x360 by
k1 = record 0x2d8 weighted by max(0, S·d)·k2 (record 0x2e0), then toward C + (0.374, 0.374, 0.438) weighted by
max(0, −S·d)·k2·0.85); h0 is clamped at 0 instead of gating the fog; upward haze paths are clamped to the sky
distance scale/(2·d.y). The sky dome now calls the same routine. The rainbow tail (flag 0x4000) is decoded
but not ported. REBORN_NOHAZETINT / REBORN_NOHAZECLAMP restore the old parts. beautdesert2 0.9998/2.18 ->
1.0000/0.10 (passes), oldcanyon 8.55 -> 3.07, citydesertdusklanding 0.907/10.95 -> 0.941/4.72, b3dboxanim 7.48
-> 5.22, sulfurplanet 0.839 -> 0.872, thelight 0.881 -> 0.888; no scene worse.

Backlit transparent surfaces (0x5e2ac1..0x5e2ae0: |N·L| and −L when N·L < 0 and S+0x60 > 0) and "no surface term
where a ray leaves a transparent object" (gdb ray tree, renderanimate's T = 1 cone at (507, 184): exit hit =
its transmitted child 0.2010) are implemented but opt-in (REBORN_BACKLIT, REBORN_INSIDENOLOCAL): together they
cost materials1 and the animatetutor scenes their passes. Open.

## Camera orientation: M2 alone, bank negated

oldcanyon's live camera has a Cam_eBank track (−0.02 rad) and a record M1 (0x11c) = Rz(+0.02); our M2·M1 cancelled
the roll. gdb (workdata/rayproof.sh): Bryce's first 20 camera rays (a 15-per-row progressive pass) fit a pinhole
d ∝ G + k·A + j·B with residual 7e-7; A and B are 640/15 of our pixels long and land on an axis-aligned grid of
ours ((0.83, 0.83), (43.5, 0.83), (0.83, 43.5)) only when the camera is M2 alone with Rz(−bank) in camera_rows;
M2·M1 left a 1.146° roll, M2 with +bank doubled it. Our sky-through-terrain speckles there were that roll.
REBORN_CAMM1 / REBORN_BANKSIGN=1 restore the old rules. oldcanyon 0.9972/3.07 -> 0.9998/1.36 (passes); no other
scene changes (calypsospacebase moved only with an unrelated terrain experiment, reverted).

## Material flag 2 (pseudo-volume surfaces; decode: docs/re-notes/flag2.md)

At a flag-2 hit the tracer first traces a straight continuation from the hit (0x5e55fb..0x5e5793; the child
copies the parent's path length and eye, ctx+0x68..0x84). Leaving the object (its counter is odd, 0x5e57f8) the
hit returns the continuation's colour unshaded. Entering it, the surface is shaded with S.T = 0, hazed, and then
blended toward the continuation B: C = B + a·(C − B) (0x5e669b..0x5e6743), with a from the chord through the
object (0x5e79e0: d = |chord| in the object's [−1, 1] box, k = clamp(2 − (0.5 − t)·1.8, 1, 3), x = min((d/k)², 1),
r = 1 − x (+ (T − t)(t + 1) with a texture), a = 1 − clamp(r)), or a = 1 − T for open shapes. Shadow rays: no
cost entering, × (1 − a·(1 − t)) leaving. gdb ray trees on b3dboxanim's cloud sphere (flags 0x1004a): exit hit =
its child; entry (313, 145) Bryce 0.4448/0.6917/0.9788, ours 0.446/0.694/0.979; (288, 213) Bryce 78/117/204,
ours 80/120/207 once the continuation's haze runs from the eye. REBORN_NOFLAG2 / REBORN_FLAG2LOCALHAZE restore
the old rules. randomspheres 0.9913/3.03 -> 1.0000/0.03 (passes), thelight 0.888/24.3 -> 0.988/12.0,
b3dboxanim 5.22 -> 4.47, sulfurplanet 0.872 -> 0.890; discogateway 0.917 -> 0.867 (open).
- Flag-2 continuations are not bounded by the ray depth limit: the limit (0x5e59f6) is tested after the flag-2
  section. gdb ray tree on discogateway at pixel (30, 40): the camera ray passes through cloud spheres down
  to depth 8 and ends in the sky (0.3934, 0.3969, 0.3942); we stopped at 6 and shaded the surface instead.
  Now capped at 64 for safety. discogateway 0.867/12.9 -> 0.957/11.9; no scene worse.

## Light-scattering volumes (flag 0x400, march 0x5e9f20) and rays starting inside volumes

- Ported the 0x400 march (docs/re-notes/volume-marches.md §5): per sample Lsum = min(1, Σ k·I·α) over the lights
  (k = 0.09, 0.02 for the sun; I with beam shape, falloff and a shadow ray), colour = diffuse × Π light colour ×
  shadow filter, a = 1 − (1 − Lsum)^(10·step). gdb at 0x5eaa81 on vlx (workdata/beamstats.sh): Bryce's first
  sample at (−6.737, 3.0, 7.426) has α 1, Lsum 0.0945892, colour (0.585, 0.721, 0.988); ours there 0.0946 and
  (0.585, 0.72, 0.988).
- A ray starting inside a volume object marches it from its origin to its hit (tracer 0x5e40de, ctx+0x128) and
  composites onto the shaded colour (0x5e69c9); a volume's own continuation ray is not marched again.
- Record 0x110 bit 0x80000000 is the squared-falloff flag, not "visible light": the fitted light glow keyed to it
  is now opt-in (REBORN_GLOW). vlx's beams are its 0x400 sphere ("Sphere 3"), not a glow: vlx 0.809/20.5 ->
  0.995/0.5; no scene worse.
- Light objects whose own material has 0x400 (movingsmoker, pendulum, skeletondream, lightcompleted): Bryce does
  march them (>2000 calls) but movingsmoker's samples come out with colour (0, 0, 0) for a reason not found yet
  (not the sun: vlx with its sun off keeps coloured samples). Opt-in (REBORN_LIGHTBEAMS); pendulum gains with them
  (0.938 -> 0.961) but movingsmoker would show a beam Bryce does not draw. Open.
- Resolved: the sun takes part in the beam march's light loop when its flag 0x100 is set, whatever its colour.
  gdb (workdata/beamlight.sh, 0x5ea77d / 0x5ea958) on movingsmoker (sun flags 0x400501): the loop's second light
  is the sun with lc (0, 0, 0), I 1.1255, which zeroes the colour product, so no beam shows; vlx's sun
  (0x400401) is skipped. Light-object beam volumes are now on (REBORN_NOLIGHTBEAMS skips them).
- A light's textured material (flag 0x40) colours the light per lit point: lightcompleted's spotlight reads
  lc (0.357, 0.439, 0.714), (0.671, 0.808, 0.937), (0.776, 0.867, 0.957) at three beam samples. Ported as
  Light::mat / mat_tint (object-space placement like a primitive; the exact values at those points are not yet
  compared). REBORN_NOLIGHTTEX keeps the constant colour.
- Scores: pendulum 0.938/9.33 -> 0.961/8.39, skeletondream 0.976/17.6 -> 0.981/16.6, lightcompleted 0.9896/6.06
  -> 0.9946/5.48, citydesertdusklanding 0.941/4.72 -> 0.953/4.06; no scene worse.

## Grouped meshes are clipped by the group's boolean members

thelight's lightning ("Mesh 1", role positive) shares a group with "Sphere 2" (role intersect, same placement as
the glass sphere). Bryce's reference shows the lightning ending at the sphere; ours ran on outside it because
meshes dropped their role. A grouped mesh's hit now counts only inside some intersect member (when the group has
any) and outside every negative one; the mesh itself adds no solid to the group. gdb (workdata/dirhit.sh, 0x5e4865): the camera ray d (0.5777, −0.1393, −0.8043), which met the
mesh at (−30.93, 39.32, 58.71) outside the sphere in our old render, passes it in Bryce and hits Plane 0001.
REBORN_NOMESHCSG restores the old behaviour. thelight 0.9879/12.0 -> 0.9894/11.0; no other scene changes.

## Terrain zero-height clipping

Terrain cells at altitude 0 are not rendered. camerascene's "Blanket" terrain (same placement as the sand,
0.01 higher) is 99.4% zero; at pixel (40, 470) Bryce's ray refracted through the water passes the blanket's
floor (y 0.93) and lands on the sand (gdb at 0x5e4bc0: p (3.261, 0.9258, −2.224), dif (0.847, 0.757, 0.549)),
where we hit the blanket's blue stripes. Triangles with any zero vertex are dropped; that edge rule was chosen on
the reference set (7 scenes better than "all three zero", none worse) and is not yet read in the debugger.
REBORN_HOLES=off / =all. camerascene 0.9938 -> 0.9955, animatecamera 0.9685/3.92 -> 0.9770/3.40,
animatecameracompleted 0.9796 -> 0.9890, calypsospacebase 0.873 -> 0.883, lavalake, camerascenecompleted,
arrangingobjectscompleted slightly better; none worse.

## Refraction uses the raw index, below 1 included (0x5e5ffc..0x5e6f40)

The transmitted direction: ratio = n1 / n2, n1 the material index (memory 0x334 = record 884; 1 with material
flag 4) of the object the ray is in (ctx+0x128, 1.0 when none, constant 0x6295c8) and n2 that of the medium it
enters (0x5e7890). With the global refraction flag ([[ctx+0x38]+4] & 4), ratio != 1 and no S flag 8, 0x5e6f40
computes k = 1 − ratio²(1 − cos²); k < 0 keeps the incoming direction, else the usual refracted direction.
gdb ray tree, camerascene's inner tube (index 0) at pixel (385, 255): the entering child keeps (−0.6905, −0.0561,
0.7211) (ratio ∞), the leaving one comes out along the outward normal (0.4094, −0.0763, 0.9091) (ratio 0) and
sees the sand. We used to treat every index below 1 as 1. REBORN_OLDIOR restores that. The Fresnel-style
weights keep max(index − 1, 0). animatetutor / animatetutorcompleted / editingmapcompleted 0.9995/0.39 ->
0.9999/0.18, materials1 0.62 -> 0.56, materialscompleted 1.14 -> 1.01, sulfurplanet 0.890 -> 0.899; none worse.

## Reflection / transmission fall back to the geometric normal

Reflected ray: R = d − 2(d·N)N with the shading normal ctx+0x168 (0x5e5c9a..0x5e5d12). If R·G < 0 (G the
geometric normal, [esp+0xdc]) the tracer either skips the reflection (render flag 0x10 clear) or sets
ctx+0x168 = G and recomputes R (0x5e5d47..0x5e5e39). The transmitted ray likewise takes G when (−d)·N < 0
(0x5e6016..0x5e60ef, render flag 0x20). A reflection or transmission whose weight (weight × tint × the ray's
accumulated weight, mean of the three channels) is ≤ 0.001 is not traced (0x5e5ed2; not ported: we cut at
0.005 per ray). gdb ray tree, creatingobjectscompleted's water at a grazing angle: Bryce's reflected ray goes
up to the sky (0.87, 0.83, 0.87); ours went under the surface. REBORN_BUMPREFL keeps the bumped normal.
creatingobjectscompleted 0.9914/3.31 -> 0.9994/0.98 (passes), renderanimate colour 1.16 -> 0.84, lighttut 0.47
-> 0.33; channelmarker 0.868/3.03 -> 0.832/4.01, discogateway colour 11.9 -> 12.4 (structure up), duck and
wetdune2 slightly worse in colour (open: these depend on parts still missing there).

## Pixel sample position (negative result)

6,000 camera rays captured at the tracer in terrain1 (workdata/camrays.sh, probe window rendering 960 px wide)
sit at block·k + 1 pixel in each progressive pass (32, 16, 8 px blocks), which suggested Bryce samples pixel i at
i + 1 rather than the centre i + 0.5. Applying a +0.5 px shift made 44 of 54 reference scenes worse (terrain1
1.0000/0.04 -> 0.9995/0.56, clouds 0.00 -> 0.37), so the 640-px references are consistent with centre sampling
and the shift was not kept. The progressive passes' sample offset within a block is not the final pixel's.

## Picture-driven value channels

Value channels (diffusion 552, ambience 592, specularity 632, reflection 712 = 580 + 40k − 28) can hold a "pctx"
slot like the colour channels; the value is the picture's value byte (0x5c7a69). renderanimate's blanket holds
its picture in the diffusion and ambience blocks: gdb ray tree at a white stripe gives (1.328, 1.314, 1.236)
= ambience 1 + the sun's diffuse, and at a blue stripe (0.013, 0.251, 0.378) = 0.38 × (ambient + diffuse); with
the constants we had 0.53 on white. Ported as Material::val_picts / pict_value; ours now (1.330, 1.316, 1.238)
and (0.014, 0.259, 0.387). REBORN_NOVALPICT keeps the constants. renderanimate 0.9962/0.84 -> 0.9991/0.55
(passes), arrangingobjectscompleted 0.956/9.34 -> 0.997/1.93, technocity 0.934/5.06 -> 0.995/2.30,
animatecamera 0.977 -> 0.996, camerascenecompleted 0.9886/3.25 -> 0.9921/2.18; no scene worse.

## Materials with file flag word 0 take Bryce's transparency rule

Bryce's in-memory flag word has 0x10000 on loaded materials (gdb: S flags 0x10000 for camerascene's inner tube,
file word 0). Our "flags == 0 means a built-in preset, keep the lerp" guard therefore lerped that tube's
transparency (T 0.237) instead of adding the weighted transmission. Imported materials now carry 0x10000.
gdb ray tree at pixel (385, 255): Bryce 0.274/0.163/0.182 = local + 0.0847·sky + 0.2373·behind; ours 0.208 ->
0.256/0.165/0.185. REBORN_RAWFLAGS keeps the file word. camerascenecompleted 2.18 -> 1.94; no scene worse.

## Terrain hits: front/back from the geometric normal

At a clipped terrain's rim the smoothed vertex normals tilt toward the zero-height neighbours and can face away
from the viewing ray. We took such hits for inner faces (dropped, or shaded with a flipped normal). Bryce keeps
them: gdb (0x5e4865 / 0x5e4bc0) on arrangingobjectscompleted's blanket rim: the camera ray d (−0.8119, −0.2214,
0.5402) hits Blanket at (0.4574, 1.1698, 0.6388), and nearby hits are shaded with n (−0.61, 0.79, −0.10) and
(−0.21, 0.97, −0.12), unflipped. The light loop flips the shading normal only when the geometric one (ctx+0x150)
faces away (0x5e2725..). Terrain hits now carry the triangle's facing (Hit::front) for the inner-face cull and
the inside test, and keep the smoothed normal on front hits. REBORN_SMOOTHFACING restores the old test.
arrangingobjectscompleted 0.9968/1.93 -> 0.9992/0.93 (passes), brycetitleart 0.519/3.09 -> 0.694/0.28,
oldcanyon 1.36 -> 1.22; lavalake colour 7.44 -> 7.84, calypsospacebase 10.14 -> 10.38, animatecameracompleted
0.9936 -> 0.9927 (open).

## Transmission tint exponent is base 2

0x5e3630 computes the tint mix u with Axiom's exp2 (0x5e367b `call [0x63c0a8]`): u = 1 − 2^(−4.32808·(ior − 1))
= 1 − e^(−3·(ior − 1)); we had e^(−4.328·(ior − 1)). gdb ray tree on camerascene's water (ior 1.31, T 0.9961,
diffuse (0.0275, 1, 0.9216)) at pixel (320, 450): total (0.6272, 0.8604, 1.1899) = 0.5623·sky (0.7888, 0.8121,
1.1331) + 0.4377·tint·sand (1.0216, 0.9130, 0.6624) + highlight, giving tint red 0.411, u 0.6057 (2^: 0.6055,
e^: 0.739). REBORN_TINTEXP keeps e^. camerascene 0.9960/1.19 -> 0.9985/0.45, duck 5.77 -> 5.43; animatecamera
0.9958/2.85 -> 0.9934/2.36, animatecameracompleted 0.9927/3.14 -> 0.9905/2.65 (colour better, structure lower).

## Cone lights: the lit volume is the cone continued past its base

gdb ray tree in lightcompleted: the camera ray d (−0.8839, 0.4074, 0.2299) enters the spotlight's 0x400 volume at
(0.065, 2.441, −0.137), i.e. light-local (2.08, −3.53, 0.90): radius 2.27 = (1 − y)/2 at y = −3.53, far below the
object's base (y = −1). The beam march's samples reach 5–6 units from the lamp (workdata/beamstats.sh). The
light's beam object is now the same cone scaled 64× about its apex, with VolExact::unit keeping the march in
Bryce's local units. REBORN_SHORTBEAM keeps the object's own cone. lightcompleted 0.9948/5.27 -> 0.9979/1.28;
no other scene changes. Still open there: the spotlight's texture (noise type 8) is only approximated, so the
lit sand patch comes out blue-speckled where Bryce's is near white.

## Remaining texture features: noise type 8, accumulators 7 and 12, colour mode 14

Decoded statically (docs/re-notes/texture-missing.md, with a Python model in workdata/notes/texmissing) and
ported: noise type 8 (0x5aed40: vortex cells 0x5aea80 displace the point, read through type 9), accumulator 7
(0x5af450: product along accumulator 5's spiral, scale 0.6), accumulator 12 (0x5b04f0: maximum over p, 0.95p +
331.33, ...), colour mode 14 (0x5a53be: white where g500 + 0.4·noise9 − 2·g358 > 0.85, else the mode-4 gradient).
Not yet compared value-for-value with the running program. With these every texture in the 54 scenes is
evaluated without the approximation fallback. b3dboxanim 0.9948/4.43 -> 0.9980/2.46, discogateway 0.967/12.6 ->
0.974/5.4; calypsospacebase 0.8928/10.38 -> 0.8893/9.77.

## The last texture parts: noise types 3 and 13, accumulator 8, colour modes 0, 8, 11, 13, 15, 16

The scenes use none of these, the texture library does (Basic, Bump, Clouds, Psychedelic).

* **Noise types** 3 (0x5aabd0) and 13 (0x5aaed0): sines along three directions 120 degrees apart. "Basic
  Sin" is now its stored picture to the pixel. REBORN_NOISE_NOTRI: stood in for by another type, as before.
* **Accumulator 8** (0x5afa60): the change of the noise over a step of 0.15 along the diagonal, times the
  octave count plus 8, at most 1; octaves halve both points and weigh 1.8 times more each.
* **Colour mode 0** hands back the colour the routine was given (0x5a55a9), and all nine callers of 0x5a4d60
  give the map's first colour: "Waves9" is (0, 85, 222) live (real/tx9 s32, ta2 s22), not the word stored in
  the texture, which its library picture still shows. REBORN_CMODE0_STORED: that word.
* **Colour modes** (v = value, s = slope 0x637358, h = height 0x637500, n = noise type 9 of the point):
  8 (0x5a4e6d) a sea under 0.2 getting lighter, above it white where 1.25(v - 0.2) + 0.4n + 0.85 - s > 0.96,
  else the mode-6 gradient; 11 (0x5a5119) each channel c of the first colour gives 127(sin(v c/2) + 1);
  13 (0x5a52d5) white where h + 0.4n - s > 0.95, sand (224, 224, 64) where h + 0.1n <= 0, (255, 224, 127)
  under 0.08 where s < 0.12, else the mode-4 gradient; 15 and 16 (0x5a5497, 0x5a549f) that gradient at
  v(2s - 0.25), or with the levelness 0x637388 for s. "Hills29", "Earth" and "SheepClouds5" are now their
  stored pictures to the pixel. REBORN_TEX_APPROX: these modes, types and the accumulator stood in for.
* A stored picture can be older than its texture ("Waves2" clicked in the original is not its picture), so
  the library's differences left are judged by live captures.

## A light's textured material is evaluated on its unit sphere

0x59cf60: the lit point goes to light-local space (0x532d40, 0x5c8c00), is normalised (0x4a6700, 1/sqrt), and
mapped back with the object matrix (0x604cb0) to give the texture point; the normal is the transformed direction
(0x5c8ba0), with spherical uv from it. So the tint depends only on the direction from the lamp. Ported in
Light::mat_tint (REBORN_LIGHTTEXWORLD keeps the lit world point). At Bryce's three beam samples in lightcompleted
ours is now (0.09, 0.11, 0.51), (0.11, 0.13, 0.52), (0.47, 0.58, 0.80) against (0.357, 0.439, 0.714), (0.671,
0.808, 0.937), (0.776, 0.867, 0.957): same trend, not yet exact (type-8 noise unverified). lightcompleted
0.9979/1.28 -> 0.9992/0.81 (passes).

## Cone lights: the material is evaluated on the cone's base disc

0x539d6f..0x53a0bc (the cone light's routine 0x539bc0, material flag 0x40): v = normalize(local point − (0, 1, 0)),
s = −2 / v.y (0x6282d0), local texture point (s·v.x, −1, s·v.z) mapped back with the object matrix (0x604cb0); the
normal is the transformed (0, −1, 0) (0x5c8ba0), u = angle about the axis, v = radius. gdb (workdata/beamlight.sh)
on lightcompleted's spotlight, six beam samples: Bryce lc (0.4235, 0.5216, 0.7647), (0.6078, 0.7451, 0.9059),
(0.5412, 0.6627, 0.8549), (0.1451, 0.1804, 0.5490), (0.2235, 0.2745, 0.6078), (0.1451, 0.1765, 0.5490); ours
(0.4275, 0.5255, 0.7686), (0.6118, 0.7490, 0.9059), (0.5608, 0.6863, 0.8667), (0.1490, 0.1843, 0.5529), (0.2235,
0.2706, 0.6078), (0.1451, 0.1765, 0.5490). The unit-sphere mapping (0x59cf60) stays for the other light classes
(REBORN_CONETEXSPHERE forces it). Noise type 8 was checked against the running program at ten points
(workdata/n8probe.sh: exact to the printed digits). lightcompleted 0.9992/0.81 -> 0.9999/0.35.

## Shared shifted-point state of the texture evaluator (stale bump points)

The evaluator 0x5a8170 takes the prologue 0x5a6570 when the texture-wide distortion has a noise type (tex+0x3f0,
the type's function), else 0x5a60b0. 0x5a60b0 builds each component's three shifted buffers (0x6373e0, 0x637428,
0x637470 + 24k) from its own base buffer (base − column·(−0.001), constant 0x62b7c8 = −0.001). 0x5a6570 instead
fills them from the globals 0x6374b8 / 0x6374d0 / 0x6374e8 (0x5a66d6..0x5a6862), and those are written only by
0x5a5970, which it calls when the distortion amount (tex+0x14) is not 0 and a component builds a bump vector
(tex+0x420, the OR of the components' bump words, set per evaluation at 0x5b0bcb / 0x5b17ee). With amount 0 the
globals keep what the last such evaluation of any texture left.

gdb on b3dboxanim (workdata/bumpcomp.sh, stalewho.sh, stalelog.sh, lastwriter.sh): the far mountain's bump
texture "BlackWhite7" (type 6, amount 0) evaluates its components at points left by the islands' "Ilands7"
(type 6, amount 24): the same three values at different hit points ((0.12142, 0.16822, 0.04644) in an early pass,
(0.01026, 0.01426, 0.02679) in the last), so its vector is (N − v0)/len. The state seen by the mountain is constant
within a progressive pass and equals what the previous pass's last sample left: the 2-px pass ends at sample
(639, 479) of a 640x480 lattice, base (2.661046, −0.038088, −1.097538), state (2.664596, −0.033748, −1.093987) ...
Ported: btexture::STALE (thread-local) written and read in Texture::bump; Scene::render notes per pixel what it
wrote and whether it read an unset state, hands readers the state the pixels before them left in raster order
(seed: the coarser grid's last writing sample, Scene::stale_seed) and redoes them. Our seed is (2.664653,
−0.033777, −1.094257): the refracted ray under the water lands 1e-3 off, which still flips some texels of this
black/white texture (open). REBORN_NOSTALEBUMP restores independent shifted points.

Also: textures are evaluated with the hit's own normal, not the bumped one (the bump comes out of the same
evaluation, 0x561540; gdb order of component builds: colour texture first, then the bump texture, then 0x5617e2);
REBORN_TEXBUMPN restores the bumped normal. And the bump is evaluated before a flag-2 continuation is traced.
Scenes with reader textures: b3dboxanim (BlackWhite7 / BlackWhite24); discogateway and randomspheres have
LowSmogg volumes of that kind (no bump). b3dboxanim 0.9980/2.46 -> 0.9982/2.26, sulfurplanet 0.8993/9.13 ->
0.9697/3.68, oldcanyon 1.22 -> 0.61, arrangingobjectscompleted 0.93 -> 0.86; nothing worse.

## Render order and antialiasing (0x5d55f0, 0x5d5170, 0x5d62b0, 0x5d9920)

Static decode in docs/re-notes/final-stage.md; debugger facts from workdata/lastwriter.sh (camera rays through the
tracer in order, mapped to image coordinates with workdata/raypix.py).

- Progressive passes of 16, 8, 4, 2, 1 px: each traces, in raster order, the pixels on its grid that no coarser
  pass took, at the pixel centre (col + 0.5, row + 0.5), stores trunc(clamp01(c)·255) and fills the block.
  (The earlier "sample at block·k + 1" reading came from a probe window rendered at half the size assumed.)
- Then, with render flag 0x2000 (the document's normal antialiasing), one sweep in raster order over x < W − 1,
  y < H − 1: a pixel is supersampled when its bytes differ by more than 20 in a channel from the right, lower or
  lower-right neighbour, or the right neighbour from the lower-right one (0x5d9920, `push 0x14`). Seven more rays at
  (.5, 0) (.25, .25) (.75, .25) (0, .5) (.5, .5) (.25, .75) (.75, .75) of the pixel; the pixel becomes
  trunc(31.875·(byte/255 + Σ clamp01(sample))), summed in f32. gdb on b3dboxanim (probe window 320x240): rays
  76 801.. come in groups of seven at exactly those offsets, and flat pixels are skipped.
- Ported in Scene::render (`aa` 1; REBORN_NOBRYCEAA turns the sweep off, REBORN_AATHRESH changes 20) with the same
  order for the shared shifted-point state: pass order for the base pixels, then the sweep.
- Against the 54 references at full resolution the mean absolute error falls from 4.87 to 4.42 and 50 scenes
  improve (b3dboxanim 4.73 -> 2.97, camerascene 1.45 -> 0.58). On the 64x48 score: syncrovelo 0.25 -> 0.08,
  booleanwaist 0.28 -> 0.18, technocity 2.30 -> 1.95, channelmarker 0.8305 -> 0.8474, brycetitleart 0.694 -> 0.715;
  slightly lower on citydesertdusklanding (0.9528 -> 0.9521), duck (0.9794 -> 0.9786), wetdune2 (0.9123 ->
  0.9106), skeletondream and creatingobjectscompleted (colour +0.2 / +0.06): scenes with other open differences.
  Kept because the code and the ray positions show Bryce does it.
- camerascene's dune bump was compared on the way (workdata/bumpcomp.sh): component values and vectors and the
  mixer weight equal Bryce's at three points; its speckle was the missing antialiasing.

## Light colour times the light's material colour; backlit transparent surfaces

- A light object's colour is multiplied by its material's diffuse colour (mem +0x178) whenever the material does not
  carry flag 0x40 (0x59d32a for sphere lights, the same three multiplies in the cone light routine at 0x53a0f3..);
  with flag 0x40 the textured evaluation takes its place. gdb (workdata/lightprobe.sh) on technocity's street lamps
  (record flags 0x108; light colour and material colour both (1, 0.706, 0.329)): lc (1.0000, 0.4983, 0.1085).
  technocity 0.9951/1.95 -> 0.9986/0.55, brycetitleart 0.715 -> 0.736; nothing worse. REBORN_LIGHTMAT40 restores the
  old rule.
- Backlit transparent surfaces are now on by default: with N·L < 0 and S+0x60 > 0 the light loop uses |N·L| and
  scales the light by the transparency (0x5e2ac1..0x5e2ae0: `fchs`, then I·[S+0x60]); the missing scale is what made
  the first port lose passes. gdb ray tree (workdata/raytree.sh) on camerascene's beach ball (T 0.3729, refraction
  0.04): the front hit, whose normal faces away from the sun, casts the sun's shadow ray (T 0.3729 through the far
  side). camerascene 0.9987/0.37 -> 0.9991/0.34 (passes), camerascenecompleted 0.9929/1.60 -> 0.9954/1.23,
  animatetutor / animatetutorcompleted / editingmapcompleted 0.15 -> 0.09, thelight 0.9894 -> 0.9910, sulfurplanet
  0.9697 -> 0.9716; channelmarker 0.8474/3.86 -> 0.8302/4.36 and torusballet 0.9367/7.38 -> 0.9343/7.70 go down
  (both have larger open differences; kept because the code and the ray tree show the rule). REBORN_NOBACKLIT
  turns it off; the "inside, no local shading" rule stays opt-in (REBORN_INSIDENOLOCAL).

## Highlights: light colour twice; specularity overwritten by a textured reflection channel

- Light loop 0x5e3098..0x5e30d2: the specular term per channel is S+0x30 (specular colour) · factor · x^(255·(1 − e))
  · light colour (esp+0x10..0x18); 0x5e313d..0x5e3198 then adds light colour · intensity / falloff · (specular +
  diffuse) to the sums. So the highlight carries the light colour squared (the sun too: it runs through the same
  loop; its colour is sun colour / (287/255)). The factor is S+0x40 when S+0xb0 (metallicity) is 0.
- Material routine, reflection channel (index 9, file block 712, constant mem 0x2c4), 0x562531..0x5625a9: with a
  texture, v = its value; S+0x78 = constant · v (constant > 0); then min(1, v + S+0x40) is stored to S+0x40 and
  immediately overwritten with max(0, S+0x10 − v). So such a material's specularity sample is diffusion − v, whatever
  its specularity. gdb (workdata/chanprobe.sh) on technocity (buildings: diffusion 0.7843, specularity 0.22): S+0x40
  = 0.7843 / 0.5968 / 0.5195 with S+0x28 (the same texture's value on the ambience channel) 0 / 0.1875 / 0.2648;
  materials without that texture keep 0.4.
- Check: technocity, camera ray through (2.44406, 0.70646, −0.20565) (workdata/raytree.sh): Bryce (0.7493, 0.2179,
  0.0241); ours was (0.2876, 0.1480, 0.0361), now (0.7493, 0.2179, 0.0241) (examples/tracepx). technocity
  0.9986/0.55 -> 0.99985/0.17. REBORN_SPECLC1 / REBORN_NOREFLSPEC restore the old terms.
  Full run: 28 scenes pass; discorock 0.9758/3.43 -> 0.9999/0.12, channelmarker 0.8302/4.36 -> 0.9468/2.19,
  watertest 0.9797/15.08 -> 0.9854/11.88, torusballet 0.9343/7.70 -> 0.9450/6.57, thelight colour 10.71 -> 10.27;
  calypsospacebase 0.8894 -> 0.8864, sulfurplanet 0.9716 -> 0.9708 and skeletondream colour 16.24 -> 16.31 go
  down slightly (larger open differences there).

## Render to Disk (the reference path): order, starting state, document render record

- The reference renders are made with File > Render to Disk (tools/calib/worker.sh). gdb on that path
  (workdata/diskrays.sh, prefix 2): the tracer is called from the per-sample routine 0x5d5170 under 0x428311;
  camera rays go through the pixel centres of row 0, then for every further row its pixel centres followed by the
  antialiasing of the row above, with the seven offsets of 0x5d62b0 (b3dboxanim, rays 96 001..: row 137 from x =
  396.5, then (60.5, 136), (60.25, 136.25), (60.75, 136.25), (60, 136.5), (60.5, 136.5), (60.25, 136.75), (60.75,
  136.75), (61.5, 136) ...). Same pixels as the on-screen sweep, different order. Ported in Scene::render.
- The document settings block (found by its word 14) is: document width, height; render width, height; 0, 0;
  height, width; ...; word 14 = render flag word. gdb (workdata/renderflags.sh, 0x42e172) reads the same word in
  memory: 0x23bf b3dboxanim, 0x63bf animatecamera / camerascene. 0x2000 = antialiasing sweep, 0x4000 = the 4x4
  adaptive on-screen renderer 0x5d6f10 (decoded in docs/re-notes/adaptive-renderer.md, with a Python model whose
  ray order equals the debugger's for animatecamera; not ported: Render to Disk does not use it).
  Composite::screen_render returns (render width, height, flags).
- After loading a file Bryce renders by itself: 1104 preview rays (caller 0x5ed719, no shifted-point writes), then
  the on-screen render at the saved render size without any click (workdata/nanolog.sh, b3dboxanim: 320x240, the
  progressive passes, then the sweep). A Render to Disk started afterwards finds the shifted-point state that left:
  (2.600557, -0.034305, -1.188485) at its first ray. Scene::stale_seed simulates that render's order to get the
  last write (sweep, else passes). Ours gives (2.6571, -0.0345, -1.0923): the last writing sweep pixel differs
  because the water in the bottom right corner is not yet pixel-exact (open).
- Secondary rays start on the ray's own line (hit point + direction·1e-3) instead of 1e-3 along the normal: the
  refracted ray under b3dboxanim's water now lands at texture point (2.6610436, -0.0380876, -1.0975356) against
  Bryce's (2.6610464, -0.0380876, -1.0975383) (was -1.0978561). REBORN_NORMALOFFSET restores the old start.
- All three together: no scene moves on the 64x48 score (28 pass).

## Interior filter variants (material flags 0x4000, 0x8000)

0x5e41db..0x5e43e6, after the filter f is set to memory 0x328: flag 0x4000: k = min(1, 0.03·d²) with d = ctx+0x58
(the distance the ray travelled, constant 0x62c9b0), f = f + (1 − f)·(1 − k) (0x5686f0, 0x597860, 0x597510). Flag
0x8000: the ray's end point in the medium object's frame (ctx+0x128, 0x532d40 / 0x5c8c00), its y clamped to the
object's box (vfunc 0x184), a = (y + max.y)/(max.y − min.y), f = f + (1 − f)·a. (A further factor at
0x5e445c..0x5e44df, max(1 − x·0.02·d, 1 − x) with x = 1 − 2^(−2.885·(ior − 1)), is not ported.) gdb ray tree with
the parent's running colour (workdata/raytree.sh), b3dboxanim's corner pixel: after the reflection (0.2594, 0.3224,
0.4045) = 0.4213 x sky, final (0.3113, 0.3877, 0.4780); ours was (0.2820, 0.3617, 0.4706), now (0.3075, 0.3849,
0.4774) (the rest is the sky and ground colours themselves). REBORN_PLAININTERIOR keeps the plain filter.
Full run with the interior variants: b3dboxanim 0.9982/2.32 -> 0.9996/0.92 (passes; 29 pass), nothing worse.

## Terrain clip altitudes, document antialiasing flag, sun through transparent surfaces

- Height field record, doubles at 720 and 728: the lower and upper clip altitude (0..1 of the box height; the
  Terrain Editor's clipping bracket). Seen: -0.0001 / 1.0001 and -0.00001 / 1.00001 (nothing clipped), 0.011673 on
  every "Blanket" (its zero cells are cut away, which is the earlier "zero-height clipping"), 0.027237 on the
  lighthouse base, 0.0 on brycetitleart's terrain. gdb (workdata/chanprobe.sh, now printing the material pointer)
  on animatecamera: the terrain's material is hit at y 0.00098 (its zero-height floor, sand (0.8627, 0.7922,
  0.6078)) inside its footprint, the plane's green material at the same height outside it; our global rule had
  cut that floor away and shown the green plane through the sea. Triangles with a vertex outside the range are
  dropped (examples/hfflags lists the values; REBORN_HOLES=any|all|off restore the global rules).
- Render to Disk antialiases only with render flag 0x2000 in the document settings: creatingobjectscompleted and
  terrain1 (flag word 0x3bf) match their references without the sweep (full-resolution error 2.65 -> 1.18 and
  0.17 -> 0.09). REBORN_AAALWAYS ignores the flag.
- The sun's shadow rays use the light transmittance 0x5e32f0 like every light: transparency·(1 + c·((0.98·|cos|)^0.8
  − 1))·(1 + c·|cos|⁴), c = 1 − e^(−10·(ior − 1)), 0 with flag 8. gdb ray trees (workdata/raytree.sh):
  animatecamera's sea (T 0.8644, ior 1.31) lets 0.4371 of the sun reach the sand, b3dboxanim's (0.6102, 1.1525)
  0.7436. With it the sand under animatecamera's sea is (0.508, 0.459, 0.322) like Bryce's (0.5084, 0.4586, 0.3215)
  and the whole ray (0.3557, 0.4394, 0.5294) against (0.3569, 0.4420, 0.5308). Applied inside the sun's own shadow
  routine (which keeps its handling of volumes and flag-2 objects: the generic routine made sulfurplanet 0.971 ->
  0.866). REBORN_SUNPLAIN restores the plain transparency.
- The cut is made at the hit's own height (a rim triangle running down to a clipped vertex stays visible above the
  level): camerascenecompleted's blanket reaches one cell further at its front edge in Bryce's render;
  arrangingobjectscompleted 0.74 -> 0.61, camerascenecompleted 0.9954/1.23 -> 0.9956/1.15 against whole-triangle
  dropping (REBORN_CLIPTRIS).
- Full run of this section: 30 pass. animatecamera 0.9935/2.29 -> 0.9998/0.23 (passes), animatecameracompleted
  0.9905/2.59 -> 0.9964/0.53, discogateway 0.9742/5.32 -> 0.9781/4.67, b3dboxanim 0.92 -> 0.81,
  creatingobjectscompleted 1.03 -> 0.97. Down: brycetitleart 0.7363/0.15 -> 0.7004/0.21 (its file has no
  antialiasing flag), calypsospacebase 0.8863 -> 0.8762 and lavalake 0.9870/7.82 -> 0.9847/8.20 (their terrains'
  zero-height floors render now; gdb ray tree on lavalake, camera ray (0.766396, −0.342109, 0.543690): Bryce hits
  the terrain at (3.846, 0.438, 20.587), the point we hit, with colour (0.5141, 0.1298, 0.0038) against our
  (0.1793, 0.0379, 0.0072): the lights there are still open).

## Haze routine on atmosphere-off skies; volumes and the sun

- The exact haze routine (0x594620) also serves skies with the atmosphere off. gdb (workdata/lightray.sh: the
  ray's colour at 0x5e6696 / 0x5e669b) on lavalake, camera ray (0.766396, −0.342109, 0.543690), distance 60.158:
  (0.0988, 0.0146, 0.0079) -> (0.5141, 0.1298, 0.0038); the routine gives (0.5177, 0.1300, 0.0038) from our (0.106,
  0.015, 0.008); the fitted model kept for these skies gave (0.179, 0.038, 0.007). The per-light sums on that ray
  (0x5e313d) equal ours (third lamp: colour (0.9766, 0.0591, 0.0008), I 6.1961, 1/falloff 0.07088). lavalake
  0.9847/8.20 -> 0.9999/0.15 (passes), calypsospacebase 0.8762/10.22 -> 0.8955/6.27; nothing worse (31 pass).
  REBORN_FITHAZEOFF keeps the fitted model.
- Volumes on the sun's shadow ray: the ray is dimmed by what the volume's march lets through, not by the
  material's transparency. gdb: through animatemat's fire ball (flags 0x10140, T 0) the shadow ray returns T 1.0000
  (workdata/raytree.sh: in at (2.384, 0.447, 0.664), out at (2.321, 0.733, 0.389); Bryce's pixel (0.6482, 0.5887,
  0.4844), ours now (0.6488, 0.5893, 0.4886), was (0.3865, 0.3510, 0.2644)); in asteroidcloud (same flags) the
  sun's T at hits behind the cloud sphere takes values such as 0.2415, 0.1886, 0.0794 (workdata/lightprobe.sh).
  Ported with the viewing march's opacity for the exactly marched non-beam volumes (Scene::shadow_volume_alpha;
  REBORN_SUNVOLT keeps the transparency). animatemat 0.9839/3.46 -> 0.9962/1.44, animatematcompleted 0.9698 ->
  0.9792, materialscompleted 0.97 -> 0.68; asteroidcloud 0.9037/27.36 -> 0.8993/26.70 (its cloud is not marched
  exactly yet).

## Colour mode 10 argument order; cloud layers at night

- Colour mode 10 (0x5a5026) jitters the value with noise type 9 at (x, z, y) of component A's point, as its
  instructions say (the same as mode 14's). gdb (workdata/chanprobe.sh) on kairock's "alienred38" at three points:
  Bryce (0.3882, 0.2863, 0.1725), (0.4078, 0.3020, 0.2000), (0.3961, 0.2902, 0.1843); ours now the same to four
  decimals (with (x, y, z): (0.5098, 0.3333, 0.2000), ...). REBORN_MODE10XYZ restores the old order.
- Cloud layers (static decode: docs/re-notes/cloud-layers.md): with the sun below the horizon the low layer is
  lit by sky+0x3d0 = min((−0.5y, −0.5y, −0.625y), (0.374, 0.374, 0.438)) instead of the sun colour (0x58fd4f..);
  the high layer's colour runs from the sun colour to that over −y = 0..0.25 (0x58fcad..); the low layer is shaded
  by its texture's bump vector, clamp(1 + 2·(L·bump), 0.125, 1.5) (0x593481..0x593503); the hue's lightness is
  130/255; flag 0x400000 fixes the textures' third coordinate. (Flag 0x80000, offsets relative to an object, is
  not ported.) gdb (workdata/domestages.sh) on thelight, ray (0.398474, 0.355514, −0.845475): after sun/moon
  (0.3999, 0.3999, 1.0819) on both sides; after the clouds Bryce (0.2102, 0.2103, 0.2180), ours was (0.2793, 0.2794,
  0.2798), now (0.2108, 0.2109, 0.2187). REBORN_OLDCLOUDS keeps the earlier port.
- Full run for this section and the volume shadows: 33 pass. kairock 0.9873/2.44 -> 0.9996/0.31, wetdune2
  0.9106/7.43 -> 1.0000/0.02, oldcanyon 0.58 -> 0.09, thelight 0.9919/10.23 -> 0.9983/2.01, channelmarker
  0.9469/2.19 -> 0.9761/0.84, torusballet colour 6.57 -> 5.81; nothing worse.
- Metallicity channel (index 11, memory 0x2ec, file block 792): with a texture its value is written to S+0xb0 as
  it is (0x5625fa..0x56260a). gdb on kairock: S+0xb0 = 0.4265, 0.4218, 0.4290 at three points where our texture A
  gives 0.42646, 0.42183, 0.42900. Ported as Material::metal_val.
- Blend mode 14 (value blend 0x5a7180, case at 0x5a72d9): the weight is noise type 9 at component A's point
  buffer scaled by (0.125, 0.25, 0.125) (0x62b6c8 / 0x62b6d0), passed twice through −(2t − 3)t² and clamped to
  0..1; the blend is the usual lerp by that weight. With it "Moltensand" (watertest's water bump, also in
  calypsospacebase) is evaluated instead of approximated: watertest 0.9854/11.88 -> 0.9909/10.05. Not yet compared
  value-for-value with the running program. REBORN_NOBLEND14 restores the approximation.

## Document settings block recognised with flag 0x4000; the camera at the saved time

- The settings block was only recognised with word 14 = 0x23bf or 0x3bf. Files with 0x63bf lost everything read
  from it, in particular the saved current time (words 0x3c..: end time, frames per second, current time, ...):
  animatematcompleted is saved at 2.04 s and was rendered at 0. Now matched as (word & ~0x6000) == 0x3bf.
  animatematcompleted 0.9792/3.79 -> 0.9965/1.29; nothing else moves.
- At the saved time the live camera's record holds its pose; our evaluation of the camera's orientation tracks
  between keys (Bezier per angle, like Bryce's value tracks) does not give Bryce's orientation. gdb
  (workdata/camrays.sh, mapped with workdata/raypix.py) on dockworld4 (saved at 5.25 s): Bryce's first row of camera
  rays starts 8 px right of ours and runs 0.33 degrees rolled. With the record's pose the full-resolution error
  falls 1.99 -> 0.84 (channelmarker 3.52 -> 1.26, watertest 11.79 -> 11.54; no change on storm, pendulum,
  torusballet, eteggs, animatecameracompleted, animatematcompleted). Camera tracks are now evaluated only for an
  explicitly requested time (REBORN_CAMTRACK=1 forces them). How Bryce interpolates the camera orientation is
  open (matters for other times only). Object tracks stay: torusballet needs them (7.17 with, 12.53 without),
  though storm is closer without (9.89 -> 9.01): open.
- Refined after the full run: the record's matrix carries pitch and yaw only; the bank (track or record field) is
  still applied on top, Rz(−bank)·M (oldcanyon needs it: 1.0000/0.09, against 0.9973/2.45 without). Full run:
  channelmarker 0.9761/0.84 -> 0.9967/0.47, dockworld4 0.9757/0.84 -> 0.9950/0.49, nothing worse (33 pass).
- Open, storm's cones: gdb (workdata/chanprobe.sh) at (2.187, 0.398, −9.909) gives diffusion = ambience value 0.0795,
  ambient colour (0.1686, 0.2706, 0.2980), specularity 0.4383; ours 0.177 and (0.133, 0.208, 0.247). Their textures
  use mapping modes 4, 7 and 8, which are not checked against Bryce yet.

## Hidden objects, plane interiors, shadow rays through transparent solids, precision (round after c1c606e)

- Hidden objects: word 0x110 = 1 with 0x20 in word 0x10c, whatever bit 0x08000000 of 0x10c says.
  animatecameracompleted's blanket (0x10c = 0x60, 0x110 = 1) is absent from Bryce's render (bare sand where
  animatecamera's blanket, 0x40 / 0, lies); the earlier note that it "is drawn" came from the old camera pose.
  animatecameracompleted 0.9963/0.53 -> 0.9998/0.22.
- An infinite plane has no interior filter. gdb at 0x5e44e1 (workdata/filt44e1.sh) over animatemat's first
  pass: the only "inside" material that reaches the filter is the fire ball's, never the water plane's
  (record 872 = (0, 0.573, 0.973)), although the plane's vfunc +0x168 (0x532f30: `xor al, al`) reports
  "entering" (workdata/inside168.sh). Ray tree of a water pixel: (0.0448, 0.1053, 0.1547) + 0.4407·(0.5105,
  0.4688, 0.3795) = (0.2711, 0.3133, 0.3245), the ground under the water unfiltered. animatemat 0.9962/1.44 ->
  0.9991/0.71, animatematcompleted 0.9965/1.29 -> 0.9994/0.56.
- The interior filter block (0x5e4154..0x5e44e1) belongs to the ray's inside object (ctx+0x128 / +0x12c),
  not to the ray that spawned it: it sets a colour f (esp+0x30; white with flag 8, else memory 0x328 with
  the 0x4000 / 0x8000 variants) and a scalar dim (esp+0x70) = max(1 − u·0.02·d, 1 − u), u = 1 −
  2^(−2.88539·(ior − 1)) = 1 − e^(−2·(ior − 1)) (0x62c9b8, 0x62c9c0; ior forced to 1 by flags 2, 4, 0x100,
  0x200, 0x400; d = ctx+0x58, and dim = 1 − u when the ray hits nothing). Consumers: the ray weight ctx+0xd8
  at a hit (0x5e596e: × dim, × f) and at a miss (0x5e467d..0x5e46dc), and a shadow ray's T and filter
  (0x5e45f7..0x5e464b on a miss, 0x5e4fe2..0x5e5012 at a transparent hit). Seen in thelight's ray tree: shadow
  rays that start inside the glass (ior 1.01) and meet nothing return T 0.9802 = e^(−0.02).
  So a ray reflected off an inner face also brings its colour back through f: thelight's glass (R weight
  0.3362, interior (0.859, 0.867, 0.843)) adds its inner reflections with weights (0.2886, 0.2912, 0.2833) at
  two successive inner hits, while the outer hit's reflection has 0.3364. Ported for the plain filter
  (REBORN_NOINSIDEREFL); the dim factor and the filter on shadow rays inside an object are not ported.
- Reflection is added to the full local colour on refracting materials too. Ray tree, skeletondream's ground
  (ior 1.4237, R weight 0.2778) at (0.078, 0.001, −4.239): local (0.1847, 0.7369, 0.2547), after the
  reflected child (0.6167, 0.2949, 0.3987): (0.3560, 0.8188, 0.3654). Ours scaled the local term by 1 − R.
  skeletondream 0.9817/16.31 -> 0.9985/1.46 (REBORN_FRESNELKL keeps the scale). thelight's glass has no
  local colour to speak of on its outer face ((0.0014, 0, 0.0177)); with the inner-reflection filter above it
  stays at 0.9982 and its colour error falls 2.00 -> 1.54.
- Shadow rays cross both faces of a transparent solid: the continuation is a nested shadow ray from the
  hit. Ray tree, camerascenecompleted, sand at (2.108, 1.188, 0.676): the sun's ray enters the tube at
  (2.050, 1.265, 0.710) with T 0.2373, leaves at (1.978, 1.362, 0.753) with T 0.2373 and returns 0.0563;
  the sand is (0.4173, 0.3723, 0.2694) where ours, counting one face, had (0.529, 0.472, 0.342).
  (REBORN_NOSHADOWEXIT.)
- A backlit transparent surface's shadow ray starts on the light's side of the surface. Ray tree,
  camerascenecompleted's beach ball (T 0.3729): the far inner face at (1.706, 1.265, 0.713) sends a sun ray
  that meets nothing (T 1.0000), local colour (0.4199, 0.4199, 0.2141) = ambient + diffuse × 0.373 (the
  backlit scale 0x5e2adc only); the front face at (1.793, 1.292, 0.484) sends one that crosses the ball
  once (out at (1.745, 1.355, 0.512), T 0.3729), local (0.2778, 0.2778, 0.1265). Ours now gives (0.420, 0.420,
  0.216) and (0.278, 0.278, 0.127). (REBORN_SHADOWSTARTN.) camerascenecompleted 0.9956/1.15 -> 0.9998/0.26,
  camerascene 0.9991 -> 0.9995; sulfurplanet 0.9709/3.73 -> 0.9702/3.76 (kept: the tree shows where Bryce's
  ray starts).
- Spheres, cylinders and cones are intersected in doubles, like Bryce's tracer (f64 ray context). In f32
  a ray from 46 units away met channelmarker's struts (radius 0.03) at t 45.98634 where the containment
  test puts the surface at 45.985, so the boolean walk (which samples 1e-3 either side of a member hit)
  took the entry for an interior crossing and returned the far, unlit side. Bryce's hit for pixel (192,
  160): (−1.761, 7.318, 7.044), t 45.985, colour (0.6354, 0.2895, 0.1621); ours now t 45.98515, (0.616, 0.356,
  0.157). (REBORN_F32SHAPES.) The lattice now matches the reference strut for strut; the score moves little
  (0.9967 -> 0.9971) because the picture is mostly dark water.
- Lights: flag word 0x110 bit 0x100 = on (0x5e287a), 0x800 = no shadow ray (0x5e2b2b), 0x400 = no falloff,
  0x80000000 = 1/(d+1)², else 1/(d+1) with d+1 = distance − (−1.0) (0x62c920). Bit 0x200 marks a light whose
  sphere is a surface in the scene: vlx's Radial Light 1 (0x80001300, at (0, 2.85, 0), scale 0.46) is hit
  by camera rays at (−0.284, 2.678, 0.313) and (0.276, 2.650, −0.304), both 0.457 from its centre, each with
  local colour (0.0665, 0.0982, 0.1482) and a straight-on child ray (workdata/raytree2.sh vlx 120 95). Not
  ported; lights with the bit: vlx, pendulum, skeletondream (sphere), calypsospacebase, lightcompleted,
  movingsmoker (cone).
- pendulum: the bob is Cylinder 1 (m1 y scale 0.25) with material flags 0x10148 (volume bit 0x100) and a
  3dTxt_TxtData texture we do not read; Bryce draws it striped and it casts two shadows, ours is flat blue
  with none. Open.
- New probes: workdata/inside168.sh, filt44e1.sh, raytree2.sh (ray tree of one pixel's sample, armed at
  0x5d5170 so volume scenes stay fast; pick a pixel the load-time render has not reached yet),
  sampleargs.sh, rtstruct.sh, dis.sh (listing from an address), diffmap.py / crop.py / shift.py (where a
  render differs from its reference), one.sh (render and score one scene); examples recdiff2, grouplens;
  REBORN_CSGDEBUG prints the boolean walk.

## Moonlight under a black sun, light bodies, flag 0x2000 surfaces, light on / no-shadow bits

- The night light does not depend on the sun's own colour. dockworld4's sun record colour is black; Bryce's
  light loop still has the sun object at colour (0.3349, 0.3349, 0.4186), I 1.1255 (workdata/lightprobe.sh at
  (12.857, 4.526, 4.060)). On the ray o (−3.89288, 7.93159, 0.58214) d (0.961599, −0.191990, 0.196131)
  (workdata/lightray.sh) Bryce's colour (0.1559, 0.0956, 0.0743) is our far lamp's term (0.1095, 0.0671,
  0.0486, N·L 0.6987 against Bryce's 0.6985) plus base · N·L 0.253 · 1.1255 · that colour. The bump vectors
  at four plank points equal Bryce's to 4 decimals (workdata/bumpnear.sh against examples/bumpat).
  dockworld4 0.9950/0.49 -> 1.0000/0.02; no other scene changes (39 pass). REBORN_NIGHTSUNCOL.
- A square light that belongs to a boolean group and is switched off (flag word 0x110 = 0x10000048: group
  member bit 0x10000000, no "on" bit 0x100) is a solid. citydesertdusklanding's Square Light 4 / 5 (rows
  12.74 × 0.27 × 12.74) are the pads under the domes: ray tree at pixel (20, 200), the ray enters the
  group's object at (33.614, 2.946, 31.584) (the pad's z face, centre z 25.22 + 6.37) and leaves at (33.775,
  2.893, 31.521) (its underside, centre y 3.02 − 0.135): a box of the record's rows like C3dCube. Imported
  as a cube (REBORN_NOLIGHTBODY). Cone and sphere lights with the member bit (calypsospacebase's cone
  lights are 0x10000348) are not treated: no evidence yet for their bodies.
- Surface materials with flag 0x2000 (0x5e5407..0x5e55f8): the tracer sends a straight continuation ray from
  the hit (white weight, same direction, inside list updated through the object's vfunc +0x168), stores its
  colour at ctx+0xcc, and the light loop's sum starts from that slot (0x5e280f..0x5e283b), so the surface's
  own lighting and ambient are added on top of what lies behind; no separate transmitted ray shows in the
  trees (vlx's light sphere has T 0.5 and one child per hit). Each level then hazes its result from the eye.
  The pad (material flags 0x12048, black): ground (0.2619, 0.0950, 0.1934) -> exit hit (0.3528, 0.1045,
  0.1695) -> entry hit (0.4295, 0.1121, 0.1494); ours (0.262, 0.100, 0.199) -> (0.353, 0.109, 0.174) -> (0.430,
  0.116, 0.153). REBORN_NOPASS2000. citydesertdusklanding 0.9603/3.48 -> 0.9638/2.58.
  (vlx's light sphere: local (0.0665, 0.0982, 0.1482) = 0.151 × the sky ambient (0.44, 0.65, 0.99) and its
  child weighted 0.85 at both hits; the sphere is not in our scene and the 0.85 is not explained.)
- Light flag word 0x110 (memory +0x87c) in the light loop 0x5e2680: bit 0x100 = the light is on
  (0x5e2874..0x5e288a skips it otherwise), bit 0x800 = no shadow ray (0x5e2b25..0x5e2b3b jumps past the
  shadow call, as does shading-sample flag 0x20). citydesertdusklanding's dome lights are 0x908: Bryce's
  pixel (416, 352) on a building under the dome is (51, 112, 34), ours with shadows (36, 14, 7). Cube lights
  with 0x8 or 0x10000048 have no 0x100 and are off. REBORN_LIGHTOFFLIT, REBORN_LIGHT800SHADOW.

## Nested boolean groups, flag-4 glow materials, light bodies (bit 0x200)

- A group that has the boolean-member bit (word 0x110: 0x10000000) and a role is a member of the group that
  holds it; its solid takes part in that group's boolean like a primitive. citydesertdusklanding: seven
  building groups (0x10020048, each a positive cube with an intersect cube) sit inside each dome group
  with the dome spheres (0x10000048). Bryce's ray through the dome at pixel (416, 352) (workdata/raytree2.sh,
  probe pixel (130, 110)) meets the dome at (7.589, 3.487, 30.140) and then the ground at (10.624, 0.031,
  25.389); ours met a building at (9.257, 1.669, 27.606): inside the union there are no faces. Scene.csg_sub
  holds (sub-group, parent, role); REBORN_NONESTEDCSG keeps the groups apart.
  citydesertdusklanding 0.9638/2.58 -> 0.9993/0.56 (with the light bits above); 40 pass, none worse.
- Material flag 4 turns the shading sample into a glow (0x5e4c1a..0x5e4d41, straight after the material
  routine 0x5626d0): sample flags = 0xa0, diffusion (S+0x10) = 0, ambient colour (S+0x18) = diffuse colour
  (S+4), ambience (S+0x28) = 0.3 − 0.3·T (0x62c9d0), specularity (S+0x40) = 0, T (S+0x60) = 0.7 + 0.3·T
  (0x62c9d8 = −0.3, 0x62c9e0 = 0.7), and S+0x78, +0x80, +0x88 (ior), +0xb0, +0xc0, +0xd0 = 0. Sample flag 0x20
  keeps shadows off the surface (0x5e2b41), 0x80 sends shadow rays straight through it (0x5e4db0 ->
  0x5e514a). It is the default material of light objects. gdb ray trees: calypsospacebase's cone light
  (material T 0.502, colour (0.949, 0.992, 0.122)): each hit = (0.1418, 0.1482, 0.0182) + 0.851 × its
  straight child, i.e. 0.1494 × colour × sky ambient (1, 1, 1) and 0.7 + 0.3·0.502; vlx's light sphere (T 0.5,
  white, sky ambient (0.44, 0.65, 0.99)): (0.0665, 0.0982, 0.1482) + 0.85 × child. REBORN_NOGLOW4.
- A light whose flag word has 0x200 has its body in the scene as a surface with that material: the
  primitive of the light's class with the light's rows (cone light -> C3dCone, apex at local y = +1;
  sphere light -> C3dSphere: vlx's is hit 0.457 from its centre with rows 0.46). calypsospacebase's six
  cone lights (0x10000348) are the translucent yellow cones of its reference; our colours on the ray of
  probe pixel (194, 44) follow Bryce's (local 0.145 / 0.151 / 0.025 against 0.1418 / 0.1482 / 0.0182; the
  rest of that pixel's difference is the night sky near the horizon behind the cone: Bryce (0.1415, 0.2230,
  0.2930), ours (0.016, 0.125, 0.231)). calypsospacebase 0.9269/4.15 -> 0.9935/2.03; lightcompleted and
  movingsmoker (cone lights 0x3300) keep their scores. REBORN_LIGHTBODIES=cone|cone,sphere|none.

## Mapping mode 3 (Parametric Scaled) and the atmosphere-off background

- The mapping routine 0x55f440 dispatches on the mode through the table at 0x5610d8: 0 0x55f705, 1 0x55f893,
  2 0x55f9c8, 3 0x55fba3, 4 0x55fe4b, 5 0x55ff8d, 6 0x5602f4, 7 0x560593, 8 0x560847, 9 0x560a1e, 10 0x560ce0.
- Mode 3 (0x55fba3..0x55fc5c): the three frequencies are multiplied by the signed sum of the matching row
  of the object's world matrix times 0.5 (0x629648), and the mapping then runs as the parametric one.
  gdb at the picture lookup 0x5c789a (workdata/pictprobe.sh: esi = [esp+0xa4], u at +8, v at +0x10) on
  calypsospacebase, pictures of frequency 3 (scale 0.1176): tower cone (rows (−1.8794, 0, 0.6840), (0, 4,
  0)) at (−10.0325, 1.5683, 28.9473): (−0.47741, 1.17619), ours (−0.47741, 1.17623); dome sphere (rows of
  length 4.7065, height row 1.56885, in a slightly turned group) at (−7.7076, 8.7689, 27.2576): (−1.71826,
  0.64015), ours (−1.71827, 0.64013). Before, mode 3 fell through to world space and the window lights
  were about 2.5 times too dense. REBORN_MODE3WORLD. (examples/pictuv prints our picture (u, v).)
- With the atmosphere off the background goes through the surface haze / fog routine as a point
  infinitely far away. calypsospacebase's reference, column x = 560 from y = 100 to the horizon at 148:
  (10, 36, 62), (16, 41, 64), (24, 47, 68), (35, 56, 74), (66, 82, 92); ours now (11, 37, 62), (16, 41, 65), (25,
  48, 69), (36, 56, 74), (66, 82, 92) (it was the flat (4, 32, 59)). The same shows in the ray tree of a cone
  pixel there: the sky behind the cone is (0.1415, 0.2230, 0.2930). REBORN_OFFDOMEFLAT.
  calypsospacebase 0.9935/2.03 -> 0.9982/1.41 with both.

- Shadow rays inside a transparent solid (decoded, NOT ported): the stretch a shadow ray travels inside
  an object costs T × dim and filter × f (the pair set at 0x5e4154..0x5e44e1; applied at a transparent hit,
  0x5e4fe2..0x5e5012, and when the ray meets nothing, 0x5e45f7..0x5e464b). thelight's glass (ior 1.01,
  interior (0.859, 0.867, 0.843)): shadow rays that start inside it and reach their light without a hit
  come back with T 0.9802 = e^(−0.02), and the highlight on its inner face at (−31.702, 39.440, 57.027) is
  (1.5485, 1.3228, 1.2116) where ours has (2.066, 1.736, 1.663). A first port (kept outside the repository)
  took thelight 0.9982/1.54 -> 0.99898/1.00, renderanimate 0.9994 -> 0.9999, lighttut and lightcompleted
  colour down, but animatecamera / animatecameracompleted 0.9998/0.22 -> 0.9946/1.56 (the sea floor seen
  through the OCEAN slab shifts by ~12 levels: which crossing pays there is not understood), so it was
  withdrawn. thelight's other difference: its lightning mesh is bluer / brighter in Bryce ((255, 173, 254)
  against (254, 160, 208) at (272, 350)) with the same diffuse texture colour and material values
  (workdata/chanprobe.sh at (−30.867, 39.439, 57.731): dif (0.4863, 0.3529, 0.1529), amb (0.8667, 0, 0.9686),
  T 0.6441, S40 0.3898, exponent colour (0, 0, 0)).

- Shadow rays inside a transparent solid, second port (kept): whether a shadow-ray hit enters the object is
  decided by containment just past the hit, because our cube hits always carry a normal that faces the ray
  (the first port charged the "inside" cost on the air above animatecamera's OCEAN slab). thelight
  0.9982/1.54 -> 0.9990/1.00, torusballet 0.9459 -> 0.9468, eteggs 0.7662 -> 0.7655, nothing else moves.
- Flag-8 materials transmit twice (0x5e6016.. then 0x5e674c..0x5e694a): the weighted transmission every
  transparent material gets (T × transparent colour, × the interior colour of the object the child travels
  in) is added, then the colour is lerped toward a second, identical child by T. Ray tree, thelight's
  lightning mesh (flags 0x10048, T 0.6441, transparent colour (0.9216, 1, 0.9686)), probe pixel (136, 175): at
  (−30.873, 39.456, 57.713) local (1.2632, 0.2962, 1.0990), child (1.0853, 0.7977, 1.1635): (1.9074, 0.8099,
  1.8249) = local + (0.5936, 0.6440, 0.6238) × child; at (−30.865, 39.455, 57.696) local (1.3049, 0.3300,
  1.1096), child (0.7522, 0.8072, 0.9246): (1.6882, 0.7805, 1.5959) (weights × (0.859, 0.867, 0.843)), then
  (1.0853, 0.7977, 1.1635) = that lerped by 0.6441 toward the child. REBORN_LERPONLY.

- A bump height with an empty bump channel bumps nothing. Bryce never reaches its bump step (0x5617e2;
  workdata/bumpnear.sh with a radius covering the whole picture) in skeletondream, whose ground has bump
  height 0.0014 and no texture in the bump slots; its reflected and refracted rays at (0.078, 0.001, −4.239)
  are those of the flat normal. Ours used a fallback wobble (normal (0.012, 0.999, 0.040)), which bent the
  skeleton's reflection. skeletondream 0.9985/1.46 -> 0.9997/0.64. REBORN_BUMPNOSLOT.

- Cloud offset and time. The low layer's texture point is ((t·D.x + O.x + c4e8)·c508 + 360.3, ..) (0x5930e6);
  gdb there (workdata/domestages3.sh) on watertest, ray (0.8523, 0.3130, −0.4190): arguments (360.40566,
  360.28917, 36.13281), c508 0.000256, c4e8 = 327.0000, c4f0 = 0, c518 = 327.0000, v1 0.53215, coverage 0.4698,
  layer colour (0.7581, 0.5917, 0.3432); the dome goes (1.1242, 0.7313, 0.7843) -> (0.9522, 0.6657, 0.5771).
  With the offset at 0 ours had x 0.0219, v1 0.3832, coverage 0.1475. The offset is wind speed × (1 + the
  time in 1/200 s steps): Sky_eWindSpeed 0.5 (single key, f64 at 0xc0 of the track record), time 3.2633 s =
  step 653 -> 327; the record's 304 holds the value at save time (307.5 = 0.5 × 615; pendulum 140.5 = 0.5 ×
  281 at 1.4 s). The octave phase c518 gets the same value. With it ours gives x 0.1057, v1 0.5322, 0.4698,
  (0.7581, 0.5917, 0.3432). watertest 0.9914/10.10 -> 0.9993/0.51, pendulum 0.9607/8.36 -> 0.9796/5.78.
  Only a track with a key (252-byte record) advances: wetdune2 (speed 0.13, 10.02 s) and torusballet have
  key-less 200-byte tracks and wetdune2's clouds match its reference only with the offset at 0.
  REBORN_NOWINDTIME. (REBORN_CLOUDDEBUG prints the low layer's terms; examples trackhex / trackf64 dump tracks.)
- pendulum's bob (Cylinder 1, flags 0x10148, no texture in any slot) is marched as a volume in Bryce too: ray
  tree at probe pixel (270, 252): in at (−0.694, 1.139, −0.402), straight on, out at (−0.600, 1.120, −0.508),
  ground behind (0.4310, 0.3870, 0.3834), result (0.2483, 0.2541, 0.2537), no surface shading or reflection.
  Ours marches it to a flat blue (0.07, 0.11, 0.78) and it casts no shadow; treated as an opaque surface its
  two shadows match the reference exactly ((205, 194, 194), (195, 184, 184)) but the disc itself does not.
  Open: the colour and opacity of a texture-less 0x100 march (docs/re-notes/volume-marches.md).

- Ambient colour slot holding the diffuse slot's texture: the ambient colour is the surface colour (S+0x18 =
  S+4; chanprobe on calypsospacebase's ground at (2.692, 0, 39.859): both (0.7294, 0.6118, 0.5294)). Where the
  texture could not be bound as an ambient texture ours used the record's ambient colour. REBORN_AMBRECORD.
- Colour map modes above 16 (unsigned compare at 0x5a4d6a, exit 0x5a55a9) return the colour they were handed,
  the map's first. calypsospacebase's planete17 (three components, blends 8 and 11, colour ops 1 and 1,
  texture-wide mode −128, outputs 2) is therefore its components' blend moved a quarter toward that first
  colour by the output tail: ours (0.9686, 0.7686, 0.5216) -> (0.7294, 0.6118, 0.5294) and (0.9333, 0.7137,
  0.4549) -> (0.7020, 0.5725, 0.4824), Bryce's values at (2.692, 0, 39.859) and (2.395, 0, 39.859). The
  texture now counts as supported, so its bump is the exact one: amount 4.627 (it was a 0.035 fallback),
  normals (0.11900, 0.94936, −0.29079) and (−0.07014, 0.99613, 0.05296) against Bryce's (0.11901, 0.94935,
  −0.2908) and (−0.07014, 0.99613, 0.05296) (bumpnear.sh: vectors (−0.016796, 0.082119, 0.041041) and
  (0.022020, −0.096648, −0.016626)). calypsospacebase 0.9982/1.41 -> 0.9997/0.29. REBORN_RAWCMODE.

- Colour mode 7's jitter in a blend with colour op 1 reads component A's point buffer, not the later
  component's. Bryce's evaluator run on a memory dump (workdata/texat.sh: gcore of the running Bryce with
  coredump_filter 0x7f, then tools/re/coreemu.py; texhook.py logs the colour map 0x5a4d60 and colour blend
  0x5a6ae0 calls) on channelmarker's BasicSin14 (maps 6 and 7, blend 8 / 4, ops 1 / 0, texture-wide map 4,
  outputs 6): at (0.04643, 0.135, 0.07553) the calls are map 6 at 0.68368 -> (104, 82, 134), map 7 at
  0.67813 -> (63, 104, 146) (ours with B's buffer (8, 71, 160)), blend 8, map 4 at 0.67988; result b, g, r
  (57, 90, 149), and (28, 49, 153), (27, 29, 169), (34, 50, 126) at three more points: ours now equal at all
  four (values already agreed to 6 decimals). This is the texture of the buoy and all its struts; gdb had
  shown the buoy top's diffuse colour as (0.5843, 0.3529, 0.2235) against our (0.608, 0.286, 0.118).
  REBORN_MODE7QB. (REBORN_TEXCOLDEBUG prints the blend's colours; examples texdump / texval.)

- Noise type 0 is the constant 0.5. eteggs' Bizarr26 (two components: type 9, and type 0 with filter 9, gain
  1.5529, bias 0.2179; blend 2, colour op 1, value selector 7): Bryce's evaluator hands the second
  component's colour map the value 0.10895 = bias × 0.5 at every point (texhook.py), giving b, g, r (89, 98,
  106), (94, 103, 111), (96, 105, 112) at three points; ours with 0 had (108, 119, 128), (113, 124, 133), (114,
  126, 135) and now equals Bryce's. eteggs 0.7655/21.32 -> 0.8185/16.42. REBORN_NOISE0ZERO.
- workdata/texall.py <scene> compares every texture of a scene between Bryce's evaluator (memory dump +
  tools/re/coreemu.py through WSL) and examples/texval at eight random points (slope / altitude globals
  zeroed on both sides). At 2026-11-28 it reports no difference for sulfurplanet, discogateway, storm and
  torusballet; eteggs' PerturbedStratas differs by 2 levels in colour.

- eteggs' ground (open). Group 1 is an infinite plane (positive, world y 0) minus Terrain 2 (negative, y scale
  −1.56, surface at world y 0.0998 − 1.56·h: a plateau h 0.02295..0.02344 just above the plane, the cracks'
  ridge h up to 1 reaching −1.46). Bryce ray trees: the ray through pixel (420, 500) crosses y = 0 at (−0.511,
  0, −3.614) (plateau, h 0.02295) without meeting the plane and lands on the crack wall at (0.500, −0.818,
  −2.116) (obj 0x1ea52e0; our terrain height there 0.588, on the surface); the ray through pixel (400, 600)
  meets the plane at (−1.455, 0.001, −4.745) (obj 0x1ea4710; plateau, h 0.02344). Ours ("a flipped terrain
  holds the points locally above its surface") carves both, leaving a large empty wedge; the local-below
  rule (REBORN_TERRLOCALIN) carves neither. What separates the two plateau points is not found.
  examples/hfrow prints a height row.

- Track blocks that all sit at time 0 are not a time sequence: the first block is the value. channelmarker's
  water has a Mat_eBump track of four 40-byte blocks (0.2712, 0.3729, 0.1356, 0.3729, every time word 0);
  gdb at the bump step (workdata/bumpnear.sh at (4.876, 0.805, 3.454)) gives amount 5.423728 = 20 × 0.27119.
  Ours took the last block (7.4576), so the waves were 1.37 times too steep and the lamp's reflections in
  the water (ray tree of pixel (185, 479): water at (−0.559, 0.805, −7.409), reflected ray (−0.0894, 0.4975,
  0.8628) into the lamp glass, colour (7.96, 2.81, 1.74) × 0.1334) fell elsewhere. channelmarker 0.9986 ->
  0.9989, asteroidcloud 0.8993/26.70 -> 0.9516/14.18 (its material channels are such tracks).
  REBORN_LASTEQKEY.

- Fuzzy (flag 2) objects that overlap, discogateway pixel (16, 128) (workdata/raytree2.sh, workdata/fzprobe.sh:
  local colour ctx+0x21c, opacity [esp+0xb0], continuation [esp+0x10c], haze distance ctx+0x68 before the
  haze call 0x5e6696, the colour after it at 0x5e669b, and S at 0x5e4c1a):
  * The far end of the chord is the object's own exit, also when another object is entered first. The exit
    hit walks up its parents while they keep its direction and marks the continuation that started at the
    entry (0x5e5800..0x5e5846, flag +0x98, point +0xa0); the entry hit prefers that mark over its child's hit
    point (0x5e58ea). The object's counter (+0x890) stays raised for the whole continuation, so its far face
    is met. The tree: Sphere 14 in at t 85.9, out 123.5, Sphere 4 (a) in 167.2, Sphere 4 (b) in 177.1, (b) out
    255.8, (a) out 263.5, a third in 271.8 / out 307.9, a fourth in 400.6 / out 577, sky. Ours lost (a)'s
    exit (the inner-face skip knew one entered object) and measured (a)'s chord to (b)'s entry.
    REBORN_FUZZYFIRSTHIT.
  * 0x5e79e0 caps x = (d / k)^2 at 2, not 1 (0x5e7c38 `fld [0x62ca08]; fcomp st(1)`, 0x62ca08 = 2.0): with a
    textured T above the material's t the opacity a = x - (T - t)(t + 1) still grows on long chords.
    Measured a = 0.82057 (T 0.7438, t 0.251, x 1.437), 0.46880 (T 1, t 0.29, x 1.385), 0.02216 (T 1, t
    0.251, x 0.959), 0.07409, 0; ours gives 0.82057, 0.46880, 0.02216, 0.0709, 0 after the change (0.3835
    and 0.082 with the cap of 1). REBORN_FUZZYCAP1.
  * The entry hit is shaded with S.T = 0 (0x5e58d4), so the backlit rule (|N.L| when N.L < 0 and S+0x60 > 0)
    does not apply: Sphere 4 (a)'s entry, N.L = -0.529, has local colour (0.3140, 0.1938, 0.0000) = its
    ambient term only; ours added 0.271 of sun. REBORN_FUZZYBACKLIT.
  * The haze call's distance (ctx+0x68) is measured from the eye at every level (85.9, 167.2, 177.1, 271.8,
    400.6) and its results equal ours to 4 digits, e.g. (0.0565, 0.0699, 0.1209) -> (0.1025, 0.1199, 0.1601).
  * Pixel result (0.3084, 0.2329, 0.0846); ours (0.3123, 0.3176, 0.2863) before, (0.3105, 0.2349, 0.0864)
    after. Left over there: the sky behind the last sphere is (0.3021, 0.2976, 0.2598) in Bryce's tree and
    (0.3268, 0.3214, 0.2809) in ours (x 1.08, all channels), not explained yet.
  * discogateway 0.9829/4.13 -> 0.9938/3.30, sulfurplanet 0.9702/3.97 -> 0.9924/3.18, nothing worse.
  * A fuzzy plane met from below is shaded and laid over its continuation as one met from above. The
    eye below the plane is inside its half-space, so the hit is an exit; ours returned the continuation
    alone there and a new Clouds&Fogs cloud plane over the duck did not show. gdb ray tree on the
    original's Render to Disk of that file (real/dtree_cld.sh cldtree 514 58, LowSmogg2 at y = 4): the
    camera ray meets the plane at (-9.042, 4, 5.412), its straight continuation returns the sky (0.1491,
    0.1598, 0.7544) and the hit (0.1649, 0.1720, 0.5641), opacity 0.3405 over a grey 0.1955; ours now
    (0.165, 0.172, 0.560). The original's render and ours of that file: 1,978 pixels over 16 apart before,
    0 after, and the small preview 24 -> 0 (real/cldreal). REBORN_PLANEFUZZYEXIT.

- Obj_eShear, all three components: rows = diag(S) . [[1, 0, 0], [sh0, 1, 0], [sh1, sh2, 1]] . R (R from
  Obj_eOrient, S from Obj_eScale). discogateway's Sphere 14 and Sphere 15 both carry shear (-0.018987,
  -0.071339, 0.071025); Sphere 14's record rows equal Bryce's render-time matrix (workdata/objmatpx.sh at
  pixel (16, 128): 22.34185 -0.65396 -6.24824 / -1.03283 22.76305 -4.43861 / 3.81296 5.13228 18.17693,
  translation -37.55390 25.34312 79.86602), and M . R^T / S gives that triangle to 6 digits for both
  spheres. Only sh1 was applied before, which left Sphere 14 turned about 4 degrees and its surface 0.3 off
  along the probe ray. REBORN_SHEAR1.

- Cloud octave mix and wind in files without sky tracks (workdata/skymem.sh: sky object = ecx at the dome's
  entry 0x5913c0; +0x188 / +0x190 wind, +0x1b0 octave mix, copied to +0x4e8.. / +0x510 at 0x58ffaa..0x590067):
  | scene | Sky_e tracks | record 304, 312 | record 856 | memory +0x188, +0x190 | memory +0x1b0 |
  |---|---|---|---|---|---|
  | discogateway | none | 0, 0 | 0.2 | (c4e8 0) | 0 (c510 0, domestages3.sh) |
  | duck | none | 0, 0 | 0.2 | 0, 0 | 0 |
  | sulfurplanet | none | 0, 0 | 0.8 | 0, 0 | 0 |
  | citydesertdusklanding | none | 0.1953, 0.0488 | 0.8 | 0.1953, 0.0488 | 0 |
  | syncrovelo, beautdesert2 (earlier probe) | some, no Sky_eWindTurb | 1294 / 0.5, 0 | 0.8 | 0, 0 | 0.8 |
  So a file with no Sky_e track at all has octave mix 0 and the record's wind; a file with sky tracks has
  the record's mix (equal to the Sky_eWindTurb key wherever that track exists) and the wind from the
  Sky_eWindSpeed track rule above. With the mix at 0 the low layer's density is cover + (2 v - 1) amp
  unscaled: discogateway's sky ray (-0.3760, 0.1415, 0.9157) has s30 = 2.4819 in Bryce (ours 2.2751 with
  the mix 0.2) and the dome returns (0.2702, 0.2589, 0.2261). discogateway 0.9942/3.23 -> 0.9949/2.79,
  channelmarker 0.9989 -> 0.9990 (passes), b3dboxanim colour 0.80 -> 0.55, citydesertdusklanding 0.9993 ->
  0.9996; "no Sky_eWindTurb track" as the test was wrong (beautdesert2 1.0000 -> 0.9996, bouncingbal ->
  0.9974). REBORN_OCT856, REBORN_NORECORDWIND.

- Flag-8 materials: the lerp toward the continuation comes after the haze call (0x5e6696 haze, 0x5e674c lerp
  with its own straight child ray). sulfurplanet pixel (260, 60) (raytree2.sh, fzprobe.sh): cloud plane at
  (0.068, 20, 36.986), 50.9 from the eye, S.T = 1: local colour (0.4173, 0.0470, 0) -> hazed (0.4604, 0.0423,
  0); the child returns the sky (0.0924, -0.0002, -0.0003) and so does the hit. Ours lerped first and then
  hazed the result over 50.9 (0.1741). sulfurplanet 0.9924/3.18 -> 0.9968/0.94, nothing else moved.
  REBORN_FLAG8EARLY.

- Shadow rays start 1e-4 off the hit point (workdata/raytree2p.sh prints 8 decimals). sulfurplanet pixel
  (60, 380): terrain hit (-1.96435876, 0.13375385, -9.43506286), shadow ray origin (-1.96433065, 0.13366445,
  -9.43502796): 1.00e-4 away along (0.281, -0.894, 0.349), i.e. slightly into the surface (our smoothed
  normal there is (-0.179, 0.933, -0.312), N.L = +0.0285 with the sun (0.8786, 0.0400, -0.4759)). The ray is
  stopped at (-1.94827759, 0.13439618, -9.44372337), 0.018 on, T = 0, and the hit returns (0.2300, 0.0242, 0)
  with X = 0.15 (workdata/shadowx.sh: st0 at 0x5e2b71 = record 416). Ours started 1e-3 along the normal,
  cleared the ridge and returned (0.4579, 0.1571, 0). Now 1e-4 along the shading normal (examples/sunray
  lists what each start meets); which side Bryce picks in general is not decoded: starting along the ray
  instead loses the self-shadow of a cloud plane seen from below (pixel (242, 243): Bryce casts no shadow
  ray that returns anything and the hit is ambient only, (0.7315, 0.0493, 0)). sulfurplanet 0.9968/0.94 ->
  0.9978/0.85. REBORN_SHADOWSTART=normal|ray.
  A terrain's faces stop rays from both sides (the inner-face skip no longer applies to terrains;
  REBORN_TERRCULL), which changed no reference.

- Flag-8 materials trace two children (sulfurplanet pixel (370, 290), raytree2p.sh with ALL=1 and fzprobe.sh;
  cloud plane hit (31.6425, 20, 166.3414), 180.48 from the eye, T 0.625):
  * the weighted transmission child starts afresh at the hit (ctx+0x70 = the hit point, haze distance from
    there: 51.27) and returns (0.1098, 0.0016, 0); colour before it (0.8985, 0.2128, 0), after it (0.9671,
    0.2138, 0) = + 0.625 x child;
  * the haze call takes that to (0.8953, 0.1435, 0);
  * the lerp child is the ray's straight continuation (ctx+0x70 = the eye, haze distance 231.75) and returns
    (0.3051, 0.0012, 0) for the same hit; result (0.5264, 0.0546, 0) = lerp by T.
  Ours reused the first child for the lerp (0.4174); now a second trace with the haze origin carried on
  gives (0.5395, 0.0601, 0) (reference pixel (0.541, 0.059, 0)). REBORN_FLAG8ONECHILD.
  The shadow ray of that backlit hit starts at y = 20.0001, i.e. 1e-4 on the light's side of the plane.
- The fuzzy chord's exit mark passes other surfaces' straight continuations: pixel (375, 15) enters a fuzzy
  sphere at (5.9030, 19.4477, 28.9632), crosses the cloud plane (flag 8) at (6.1253, 20, 30.0740) and leaves
  the sphere at (6.3547, 20.5696, 31.2200) in the plane's child; a = 0.51985 (ours 0 before, measuring to
  the plane), result (0.8160, 0.1234, 0), ours now (0.8189, 0.1239, 0). REBORN_FUZZYEXACTDIR.
- Bump on a surface seen from behind: the light loop negates the shading normal ctx+0x168 when the geometric
  normal ctx+0x150 faces away from the viewer (0x5e2725..0x5e27d2: G.V < 0 -> N = -N, written back). The
  bump was applied to the surface's own normal before that, so the tilt is mirrored compared with bumping
  the already turned normal. The cloud plane seen from below, sun term = local - ambient: pixel (370, 290)
  Bryce (0.0045, 0.0018), ours (0.061, 0.024) -> (0.004, 0.002) (|N.L| 0.097 -> 0.007); pixel (375, 15)
  Bryce (0.099, 0.019), ours (0.206, 0.039) -> (0.094, 0.018). REBORN_BUMPFLIPFIRST.

- vlx's light sphere body (Radial Light 1, material flags 0x12004, T 0.5) and the beam volume around it
  (Sphere 3, radius about 11.3, the camera inside it). Ray tree of grid pixel (120, 95) (the file's render
  grid is 240 x 180; raytree2.sh needs W=1500 on this slow scene):
  * d0 from the camera hits the light sphere at (-0.284, 2.678, 0.313) and returns (0.5137, 0.6626, 0.9322);
    d1 runs straight on to the sphere's far side (0.276, 2.650, -0.304): (0.1414, 0.1900, 0.2725); d2 from
    there reaches the volume's wall at (7.560, 2.287, -8.333): (0.0881, 0.1080, 0.1462); behind it the
    ground, (0.0015, 0.0013, 0).
  * Both sphere hits are local (0.0665, 0.0982, 0.1482) + 0.85 x child: the flag-4 glow, with one child.
    So with flags 4 and 0x2000 together the glow is the whole surface (ours took the 0x2000 pass-through
    and lit the sphere by its own light: 4.0 and more). REBORN_PASS2000GLOW.
  * The beam samples (their shadow rays toward the second light show in the tree) lie in front of the
    sphere, the last one on the hit point, and behind it from the exit point on; none between entry and
    exit: inside the closed sphere the ray's medium is the sphere (0x5e7890). REBORN_MARCHINSOLID.
  * d0 - (local + 0.85 d1) = (0.327, 0.403, 0.552): the volume layer of a ray that started inside the
    volume is composited on a glow hit as on any other (ours returned before that step).
  * Sample spacing 0.162 on the depth-0 ray and 0.323 on the depth-2 ray: step x= depth when depth > 1
    (0x5e868b, noted before as "port discrepancy 3"). Ours behind the sphere: 0.1256 -> 0.0914 (Bryce
    0.0866). REBORN_NODEPTHSTEP.
  * Ours at that pixel: (0.5216, 0.6723, 0.9453). Sphere light bodies are now on by default
    (REBORN_LIGHTBODIES=cone restores cones only). vlx 0.9950/0.52 -> 0.9998/0.30.
- Metallic reflection colour on refracting materials. discogateway's water (pixel (15, 430), hit (-9.161,
  1.001, -6.572), ior 1.31): the reflected child (0.6450, 0.6343, 0.5866) is added with weights (0.325,
  0.647, 0.621) = 0.647 x (0.502, 1, 0.96), i.e. the reflection colour 1 - (1 - diffuse) . metal .
  |V.N|^S+0xb8 of 0x5e3480 with diffuse (0.027, 1, 0.922). plainprobe.sh there: S+0xb0 = 0.5411 / 0.5871 at
  two points (the metallicity block, value 0, carries the bump texture's pointer), S+0xb8 = 0, S+0x78 =
  0.0039. Ours left Fresnel materials' reflections white; now tinted (the cosine power is left out: S+0xb8
  is 0 in every sample read). Pixel (0.2187, 0.4277, 0.3775), ours (0.2183, 0.4269, 0.3769) (0.4258, 0.4269,
  0.3921 before). discogateway 0.9949/2.79 -> 0.9970/1.48. REBORN_FRESNELNOTINT. examples/matvals prints a
  material's value blocks.
- Bump amounts below 0.01 count. discogateway's mirror ball (Sphere 1, bump value 0.0078 with a texture):
  ray tree of pixel (374, 154): hit (-4.965, 3.772, -15.196), reflected child along (0.1015, 0.6992, -0.7077)
  reaching the sky (0.5953, 0.5133, 0.7024), result (0.3357, 0.2825, 0.3991) = local (0.0392, 0.0269, 0.0493)
  + 0.498 x child. That direction is the mirror of the ray about (0.009, 0.324, -0.946), not about the
  sphere's own normal (0.012, 0.304, -0.953), which is what ours used (our importer dropped bumps <= 0.01)
  and whose reflection met another object (0.1837, 0.1712, 0.1944). Now exact: (0.3357, 0.2825, 0.3991).
  discogateway 0.9970/1.48 -> 0.9999/0.11 (passes). REBORN_BUMPMIN=0.01.
- Shadow ray side on terrains (open). The measured origin above is exactly P - 1e-4.G with G the hit
  triangle's own normal (examples/sunray prints it: (-0.28105, 0.89402, -0.34891), G.L = -0.045), i.e. the
  light's side of the facet, as at the cloud plane (y = 20.0001). Hit::geo now carries G for terrain hits
  and REBORN_TERRSHADOWSIDE=g starts terrain shadow rays that way; it is not the default: brycetitleart
  (letters as a terrain stood on edge, four lights behind its open base, a nearly black picture of thin
  lit edges) then lights all 222 pixels the reference lights (139 with the shading-normal side) but 564
  others (335 before), 0.8292 -> 0.7964, and b3dboxanim's colour goes 0.60 -> 0.66. A base face under the
  terrain was tried and leaves no pixel lit, so the rays that light the reference's edges do leave through
  the bottom. What stops the others in Bryce is not read yet: the pixel probes miss this scene because its
  load-time render (320 x 240, about two minutes with the antialiasing pass) is still running when the
  Render click arrives, which stops it instead of restarting (LW=<seconds> on raytree2.sh / raytree2p.sh /
  fzprobe.sh now sets the wait before attaching; 420 was still not enough to get a sample).

- pendulum's bob (Cylinder 1, material flags 0x10148: a 0x100 volume). Ray tree of grid pixel (274, 248) (the
  file's grid is 480 x 360): entry (-0.7109, 1.2312, -0.5397), straight child to the exit (-0.6162, 1.2132,
  -0.6471), then the ground (0.3965, 0.3521, 0.3482); both bob hits return (0.2447, 0.2756, 0.3075): a march,
  no reflected ray (the material's reflection 0.797 plays no part).
  * Its texture comes from a track key, not from the material record (no `brtx` in any of the four material
    records): Mat_eDiffuseC (348 bytes, two 40-byte blocks) has key 0 plain (0.596, 0, 0.596) and key 1 at
    1.53 s with `brtx` + the pointer of C3dTexture "Starflowers" (examples/ptrfind lists where a record's
    pointer occurs). The scene sits at 1.4 s and the reference shows the bob banded, so the texture slot of
    the later key is in force on the way there. REBORN_KEYTEXHOLD.
  * The 3dTxt_TxtData record (1280 bytes) before that texture is a C3dTexture body without its 308-byte
    head (same word layout from +308 on); the texture's last word (offset 1584) is its pointer. Not read.
  * The reference has a shadow of the bob from each radial light: a marched volume dims a local light's
    shadow ray by its march's opacity, as it already did the sun's. REBORN_LIGHTVOLT.
  pendulum 0.9796/5.78 -> 0.9977/2.19.
- Scalar and colour tracks are linear between keys. pendulum, 1.4 s between keys at 0 and 1.53 s (fraction
  0.915): Bryce's sky memory at the low cloud call (domestages3.sh) has cover 0.3399 = 0.5 + 0.915 (0.325 -
  0.5), amplitude 1.3660 (keys 1, 1.4) and level 64.7276, also what the sky record holds; the eased curve
  of the vector tracks (0x5171e0) gave 0.3455, 1.3531, 63.7192. Every track kind except the 3-vector ones
  now runs linearly (quaternions keep their slerp). pendulum 0.9977/2.19 -> 0.9997/0.66 (passes).
  REBORN_SCALAREASE.

- The moon (ported from the static decode in docs/re-notes/moon.md; torusballet is the reference with one):
  N = -sun; rings as the sun's with N, C and c3f0 (flag 0x10000, the 46 degree one only with 0x2000000 as
  well); the disc inside cos(1.8 deg x size), size as the sun's (c418, c420 with flag 0x100000); with flag
  0x20000 the picture "moon image" of Data/moonimage.dat (read from the user's install; examples/moonimg
  decodes it) multiplies sky + 0.30518 x tint by ((texel - 28) x 0.55 + 148.3)/255, sampled bilinearly at
  (frac(0.49 U + 0.5), frac(0.5 - 0.49 V)) x 255 of the gnomonic (U, V); the star factor is 0 inside. Checked
  against torusballet's reference: position, size and brightness agree and the picture's orientation is the
  decoded one (correlation over the disc 0.976; mirrored in U 0.955, in both 0.934). The phase shading
  (flag 0x40000) was ported later (docs/re-notes/moon.md; real/vb4), such a moon was drawn full here. torusballet 0.9469/5.79 -> 0.9693/5.12, nothing
  else moved. REBORN_NOMOON, REBORN_MOONFLIPU / REBORN_MOONFLIPV.
  Left in torusballet: the ground under the lamp is about 20 % brighter in ours (probe pixel, grid (210,
  169): Bryce's colour before haze (0.3428, 0.2555, 0.0286), ours (0.416, 0.309, 0.029); the lamp has
  single-key tracks, I 20, fall d + 1 = 11.2), and the cloud band at the top is darker.
- Mapping modes 7 and 8 (ported from docs/re-notes/mapping-modes-478.md; storm's cones use 4, 7 and 8): the
  point is (u, v, 1) . R . diag(f) + O without the half of the world modes. Mode 7: u = theta/2 pi, v = (pi -
  phi)/pi of the hit normal (theta = atan(-nx/nz), +pi when nz < 0; phi = atan(sqrt(1 - ny^2)/ny), +pi when
  ny < 0). Mode 8: u, v = noise type 9 at (10 Lx, 10 Ly, 10 Lz) and (10 Ly, 10 Lx, -10 Lz), L the
  object-local point in Bryce's units. Which normal mode 7 sees was the decode's open point; against
  storm's reference the world normal as the tracer returns it gives 0.9969/1.00, the object-local one
  0.988, the reversed one 0.989 (world space as before: 0.9693/3.40). REBORN_NOMODE78, REBORN_MODE7N.

- Selector-2 channel mix: the divisor is the top of the scene's bounding box, not the object's. gdb
  (workdata/altmixprobe.sh at 0x561a5f: st0, the hit point, six doubles of argument 3), storm grid pixel
  (334, 228): q = 0.179962 for the hit (2.9868, 0.4161, -10.9931) on a cone whose own top is 0.483; argument
  3 is (-4, -1, -29.6431) .. (17.1486, 2.3121, 4), i.e. the 441 cones (tight bounds (0.4516, -0.39, -29.6446)
  .. (17.1517, 2.319, -2.0512) with our poses) joined with the water plane's box. (animatetutor's 7.25,
  taken for the object's top before, is presumably that scene's top as well.) At that hit Bryce's diffuse
  colour is (0.0080, 0.0082, 0.0085) = A + q^2 (B - A) with A 0.0039, B (0.1451, 0.1490, 0.1647); ours had
  q = 0.86 and (0.108, 0.111, 0.123). Mode 8's noise pair was checked on the way (workdata/mode8probe.sh, st0
  at 0x560899 / 0x5608f5): local point (-0.356349, -0.993706, -0.930984) -> 0.667042, 0.598215; ours
  (examples/noise9) 0.667041, 0.598214, so the local point is in Bryce's units as ported. storm 0.9969/1.00
  -> 0.9992/0.33 (passes). REBORN_OBJMIXTOP.

- A local light's shadow ray that meets nothing gets the cloud layers' shadow factor, like the sun's.
  torusballet grid pixel (210, 169) (raytree2.sh with ALL=1, workdata/lightpx.sh): ground point (5.2246,
  0.0010, -0.3965), lamp 10.2 away along (-0.5033, 0.8628, 0.0477), no hit, T = 0.79016; the sun's ray
  (-0.8125, 0.1587, 0.5610), no hit, T = 0.1478. examples/cloudshadow gives 0.79016 and 0.14771 for those
  rays once the wind below is right. REBORN_NOLAMPCLOUD.
- Cloud wind, the rule for files with sky tracks: sky flag 0x200 and a Sky_eWindSpeed track turn it on; the
  offset is speed x (1 + round(200 t)) along the wind direction (record 840, degrees), and the octave phase
  +0x1b8 is that magnitude. workdata/skymem.sh:
  | scene | flags | speed, direction | time | +0x188, +0x190 | +0x1b8 |
  |---|---|---|---|---|---|
  | torusballet | 0x3c1312b9 | 0.5, 317 | 10.04 | 734.6448, -685.0674 | 1004.5 |
  | watertest | 0x3e1103d3 | 0.5, 0 | 3.26 | 327, 0 | 327 |
  | pendulum | 0x2f5 | 0.5, 0 | 1.4 | 140.5 (c4e8) | 140.5 |
  | wetdune2 | 0x340000d9 | 0.13, 0 | 10.02 | 0, 0 | 0 |
  syncrovelo (0x3c001059), beautdesert2 (0x3621b1f9) and oldcanyon (0x3e1700f9), read earlier, have 0 and
  lack the bit. bouncingbal has the bit (0x3c0002d3) but no Sky_eWindSpeed track and matches its reference
  only without an offset. (The earlier test, a keyed track of 252 bytes or more, happened to pick the same
  scenes except torusballet, and had no direction.) torusballet 0.9693/5.12 -> 0.9998/0.22 (passes).
  REBORN_WINDKEYED.

- Texture rotation is the row-vector product p . R(q), i.e. R(q)^T . p (0x5c9360 builds R(q) by rows, 0x5c8c00
  multiplies; docs/re-notes/volume-texture-point.md has the call chain of a volume sample: 0x5e7ce0 ->
  0x561a30 -> 0x55f440 -> 0x5b10c0, and the evaluator's buffer: point at +8). Measured at 0x5b10c0
  (workdata/texcalls.sh) on asteroidcloud's cloud: at the first march sample, the world point (-4.19906,
  3.99459, 4.50552) (the camera sits on the ellipsoid), seven of the material's textures (scale 0.51,
  quaternion (0.703233, 0.073913, 0.703233, 0.073913)) get (1.33557, -0.75750, -1.07074), the eighth (the
  density's, scale (0.51, 0.55, 0.30), quaternion (-0.690853, 0.075192, -0.715399, 0.072612)) (0.94881,
  -1.33211, -0.61074); 0.5 . s . R(q)^T . P gives (1.33558, -0.75749, -1.07076) and (0.94883, -1.33211,
  -0.61075), R(q) . P as the port had it (1.149, -1.219, -0.836). So in a volume a mode-1 texture takes the
  world point as on a surface, and every rotated texture was turned the wrong way. asteroidcloud
  0.9516/14.18 -> 0.9999/0.18 (passes). REBORN_TEXROTOLD. (The decode also solves that ray's march step as
  0.0286 in the unit frame against the port's 0.01424; not looked into, the picture matches.)

- eteggs, more reads (grid 240 x 240; still open, static decode requested in docs/re-notes/terrain-boolean.md):
  * Terrain 2's heights: 48.7 % at exactly 1536/65536 (the plateau), 10.5 % at 1504/65536 (a band around the
    ridges), 8.1 % at 1.0, 1.6 % zeros (examples/hfstats now lists the most frequent values). The ray of grid
    pixel (157, 187) crosses y = 0 over a band cell (all neighbours 1504: examples/hfcell) and reaches the
    wall (0.510, -0.814, -2.048); Bryce reports the plane's object there, colour (0.0609, 0.0409, 0.0356), and
    casts no shadow ray (ours hits the same point and lights it: (0.1022, 0.0820, 0.0593)). The plateau
    (1536) is not carved. Word 476 of the terrain record is 6 on Terrain 2 (6/256 = 1536/65536), 2 on
    Terrain 1 / 3 / 4, 5 on Terrain 5 / 6, 0x10 on the tutorials' Blanket, 0 / 1 / 2 elsewhere
    (examples/hfflags); its clip doubles are -0.0001 / 1.0001.
  * Group 2 (Terrain 1, transparent, intersect spheres), grid pixel (109, 131): Bryce hits the terrain at
    (-0.440, 0.866, -0.759); the refracted child (0.2956, -0.4256, 0.8553) goes straight to the ground plane
    at (0.161, 0.001, 0.980), no exit surface of the group; ours sends the ray on unbent into a sphere face
    at (-0.049, 0.666, 0.169), which is the big green dome of our picture.
  * Tried and dropped: "base side of the sheet is inside, columns under 0.0232 too" (0.7653 / 19.5) and the
    plain local-below rule (0.7325); the default stays (0.8185).

- Booleans are evaluated along the ray, not by point containment (static decode in
  docs/re-notes/terrain-boolean.md: group all-hits 0x54eb80, intersect 0x5ee390, subtract 0x5ee150). Each
  member lists its crossings of the whole line (a plane: its surface, then a far side 1e6 below); the k-th
  is an entry (k even) or an exit (k odd); a member with fewer than two crossings is left out; each role's
  list is unioned with a depth count; positive spans are cut to the intersect members' and then by the
  negative members', whose crossings inside become the faces, with the member's own normals and the positive
  member's material when the negative has object flag 0x80. A terrain is a sheet with an open base
  (face words at record 772 / 776 are 0 in eteggs and brycetitleart), so as a negative member it carves only
  between its first and second crossing. This predicts both eteggs reads above (plateau ray: one crossing,
  plane kept; grid pixel (157, 187): three crossings, first hit the crack wall with the plane as owner).
  Ported as Scene::intersect_csg_interval for groups with a terrain member (REBORN_CSGINTERVAL=all|off).
  eteggs 0.8184/16.42 -> 0.9993/0.67 (passes).
  - A **mesh** without bit 0x2000000 in word 0x110 ("Solid When Boolean Rendering", Edit Mesh) is a sheet: every crossing is
    followed by an unseen one 1e-5 on with no normal (0x5bb4c0, 0x5bc80f), so an open mesh is cut without filling its inside. The
    skull of duck, grouped, matches the original this way (real/rgi3, rgpos; REBORN_CSGNOSHEET). The lightning of thelight
    is solid (0x12000048).
  - A **plane's** far side, 1e6 below, is unseen (0x585762; REBORN_CSGPLANEFAR), and a plane in such a group has an inside:
    what is seen through it is dimmed by its thickness as in a solid (real/rgt3; REBORN_CSGPLANEFREE).
  - A mesh's crossing keeps the side of the face it was made on (REBORN_CSGNOMESHGEO: always the front).
- A mesh's **faces** end in four words; bit 0 of the last says that the corner normals are used, without it the face is flat
  (0x5bc0aa; Edit Mesh's Smooth and Unsmooth set and clear it, with bit 0 of the other three the other way round). In the scenes'
  meshes they are 0, 0, 0 with 1 or 3, or 3, 3, 3, 0. REBORN_MESHFLAT333: flat by three words of 3.

- Terrain shading normals (ported from the static decode in docs/re-notes/terrain-normals.md, 0x5de8c0):
  per vertex g = (-2 (H(i+1, j) - H(i-1, j)), 4, -2 (H(i, j+1) - H(i, j-1))) with H the raw 16-bit height
  and the indices clamped to the grid, made unit length in that raw frame; the four corners of the hit
  cell are blended bilinearly at the hit's position and normalised; then to the local frame (x, z cells ->
  box, y height units -> box) and to world by the inverse transpose. A cliff vertex is thus an almost
  horizontal unit vector that hardly counts beside a flat one, and the tilt stays in the cliff's own cell;
  the port blended unnormalised gradients over the triangle and tilted the neighbouring plateau by up to
  87 degrees. brycetitleart 0.8292/0.08 -> 0.9260/0.03, oldcanyon colour 0.08 -> 0.01, beautdesert2 0.03 ->
  0.00, sulfurplanet 0.58 -> 0.51, eteggs 0.67 -> 0.64. REBORN_TERRNORMOLD.
- Shadow ray side on terrains, settled: the origin is P -/+ 1e-4 G on the light's side of the hit triangle
  (second sample: brycetitleart grid pixel (188, 38), raytree2p.sh with LW=600: hit (2.91509, 11.98018,
  -54.00916), shadow origin (2.91514, 11.98017, -54.00907), three of the four lamps reach it through the
  open base, colour (0.7417, 0.5471, 0.1029)). With the normals above this is now the default: brycetitleart
  lights 222 of the reference's 222 pixels and one more, 0.9260 -> 0.9993/0.00 (passes).
  REBORN_TERRSHADOWSIDE=n.

## Component bump word is flags & 4 (full-resolution round, after 288fa4b)

- Bryce's component setup 0x5b06e0 ends with `mov ecx,[esi]; and ecx,4; mov [esi+4],ecx` (0x5b07c6..0x5b07cf):
  the bump word the evaluator tests (0x5a693e) is rebuilt from the component's flag word each time a texture
  is prepared (0x5a5601 runs it for the three components at +0x220 / +0x330 / +0x440), so the word stored in
  the file at c+4 does not decide. In all earlier checked textures the two agreed (examples/texwords over
  the 54 scenes: the file word is set only where flag 4 is; 784 components have flag 4 with a zero word).
- gdb on bouncingbal (workdata/bumpcomp.sh bouncingbal "0 0 0 100000"): the ground's "SlopeBump25" has flags
  6 / 4, file words 0 / 0 and memory words 4 / 4; the material bump (0x5617e2, amount 1.882353) at
  (-116.131178, 0.019605, 38.641585) is (0.035494, 0, 0.015509), its second component's vector (the first
  has value 0 and a zero vector; blend 6). Ours after the change: (0.035495, 0, 0.015514).
- Ported in btexture::Texture::parse. bouncingbal full resolution: within 1 level 63.80 % -> 99.75 %,
  identical 55.03 % -> 98.56 %; no other scene moves. REBORN_BUMPWORD reads the file word again.

## Sun disc brightness term

- Inside the sun's disc Bryce adds 0.30518 (0x62aac0, the constant of the moon's disc) to the three
  channels right after `col = lerp(col, A, c380)` when d·sun >= cos(1.22 deg · size) (0x591cd9..0x591d2b;
  the compare uses the unclamped value at [esp+0xe8], the branch itself the clamped one). The later
  `col *= 0.7 + 0.5u` applies to it.
- gdb on watertest (workdata/domestages3.sh watertest "0.735262 0.150305 -0.660907 0.004"): colour after
  the sun stage (1.5661, 1.2791, 0.7850) and after the clouds (1.2171, 0.9806, 0.5892; k 0.4447); ours
  were (1.1999, 0.9129, 0.4188) and are now (1.5661, 1.2791, 0.7850) and (1.2172, 0.9807, 0.5892).
- Ported in Sky::color_full. watertest full resolution: more than 16 off 2.790 % -> 1.764 %; no other
  scene moves. REBORN_NOSUNDISCK leaves the term out.

## Document sample setting: the pixel's corner instead of its centre

- Word 20 of the document settings block selects the render context's sample mode (rc+0x84, read by the
  offset routine 0x5d8c50; table in docs/re-notes/final-stage.md 3.3). gdb on Render to Disk
  (workdata/diskmode.sh, breakpoint 0x5d8c59): word 0 -> mode 1, one sample at the pixel centre
  (bouncingbal, storm); word 1 -> mode 0, one sample at the pixel's corner (x, y) (watertest, skeletondream,
  earth); word 2 -> mode 5 with rc+0x88 = 4, a 4x4 jittered grid (statue; not ported, it uses rand()).
  Of the 54 scenes word 20 is 1 in earth, pendulum, skeletondream, vlx and watertest and 2 in statue
  (examples/docwords).
- Ray check (workdata/disktree.sh watertest 86 219): the first ray of that pixel is (0.9803, -0.0582,
  -0.1885), the corner's; the centre's is (0.980103, -0.059395, -0.189394). The seven antialiasing offsets
  are unchanged (workdata/diskrays.sh: (86.5, 219), (86.25, 219.25) ... (86.75, 219.75)), so with the
  corner the eight samples form a regular pattern. In the references this showed as our picture sitting
  half a pixel up and left of Bryce's in exactly those five scenes.
- Ported: Composite::sample_word, Scene::sample_corner, Scene::render_pixel. Full resolution, within 1
  level: skeletondream 23.67 % -> 97.85 %, pendulum 56.80 -> 96.88, watertest 63.59 -> 96.75, earth
  73.29 -> 97.46, vlx 74.49 -> 98.25. REBORN_SAMPLECENTRE keeps the centre.

## Tracking objects keep the record's pose; scale tracks are linear

- storm's 441 cones track Sphere 1 and are animated; the file is saved at 6.708333 s, 0.0078 s before the
  last key (6.716167 s). gdb on Render to Disk (workdata/diskmat.sh storm 405 380: the hit object's world
  matrix, 12 doubles at object+0x388): Cone 147 has rows (-0.0373054, 0, -0.0919365), (0.36576, 0.0411912,
  -0.1484157), (0.0190843, -0.1973624, -0.0077439) and origin (2.5679479, 0.2716788, -10.0655468), the
  record's own matrix and position to every printed digit. Ours, from the tracks, sat 0.001 away with axes
  0.2 degrees off, which moved the cone surface by up to 0.006 of its local radius (Bryce's hit points
  (2.40335857, 0.37605756, -9.95864067) and two more lay off our cone by 0.0012, -0.0019, 0.0060).
- What the parts are: the position track's Bezier value at that time equals the record's position to
  1e-12 (so that curve is right); the scale is the straight blend of its two keys, 0.0992170 and 0.396868
  at fraction 0.992335 between (0.205, 0.82) and (0.0984, 0.3936), where the Bezier segment gave 0.0987;
  the orientation is the tracking aim (first axis level, y = 0), not the orientation keys.
- Ported in br3::materialize: Obj_eScale is evaluated linearly (REBORN_SCALEEASE: the Bezier segment), and
  an object that is a tracker in C3dObjTrackList keeps its record's pose at the saved time
  (REBORN_TRACKERKEYS: evaluate its tracks; REBORN_OBJREC=1 keeps every object's record, which is wrong for
  torusballet, statue and others whose records are not the live pose). Renders at an explicit time still
  use the orientation keys of trackers; the aim itself is not ported.
- storm full resolution: within 1 level 57.91 % -> 94.41 %, more than 16 off 7.957 % -> 0.144 %. No other
  scene moves. Probes added: workdata/disktree.sh, disktreep.sh, diskmat.sh, diskmode.sh (Render to Disk
  path, prefix 2); examples localat, originat, trackclasses, docwords, texwords; REBORN_TRACKOBJ=<name>
  prints an object's track keys.

## Shadow rays from surfaces inside a transparent solid

- A surface reached by a ray that entered a transparent solid starts its shadow rays inside that solid, and
  they pay the inside filter (interior colour; see shadow_inside_cost) like rays that start inside the hit
  object itself. gdb ray trees on creatingobjectscompleted's Render to Disk (workdata/disktreep.sh, pixels
  (75, 305), (300, 280), (200, 460)): the seabed under the OCEAN slab (transparency 0.44068, ior 1,
  interior (0, 0.573, 0.973)); the shadow ray leaves the slab with T 0.44067797 and the seabed returns
  (0.21265252, 0.26505846, 0.30167085) at all three = ambient 0.1963 + sun 0.108 x (0.15 + 0.85 x
  interior), the usual lerp of the filter by X = 1 - shadow intensity. Ours gave the grey 0.3042 and is
  now (0.213, 0.265, 0.302); the pixel (0.2619, 0.3872, 0.5361) against Bryce's (0.26223, 0.38742, 0.53667).
- Ported in Scene::shade through the entered-object marker (scene::ENTERED); planes and volumes are not
  media. REBORN_NOMEDIUMSHADOW turns it off.
- Full resolution, within 1 level: creatingobjectscompleted 75.31 % -> 98.58 %, renderanimate 94.09 ->
  99.64, lighttut 87.13 -> 91.10, lightcompleted 80.46 -> 84.35, and small gains in six more; none worse.

## Exactly level sky rays take the full haze

- The dome's tail hazes a sky ray over t = |scale / (2 d.y)|. With a level camera the antialiasing sample
  at the top edge of the horizon row has d.y = 0 exactly; our code skipped the haze for it and returned the
  raw dome colour (bouncingbal: (0.065, 0.070, 0.605) among seven samples near (0.99, 1.0, 1.0)), which
  darkened every pixel of that row: reference (252, 254, 254), ours (222, 225, 242). The centre sample of
  that row equals Bryce's (workdata/disktreep.sh bouncingbal 100 240: (0.99255002, 0.99989748, 1.0)), and
  the reference value is what eight near-white samples give. Sky::color_full now hazes the level ray over
  an unbounded distance. REBORN_LEVELRAYRAW restores the old sample.
- bouncingbal: more than 16 off 0.208 % -> 0.000 % (passes, 99.96 % within 1); pendulum 0.237 -> 0.029;
  duck 0.376 -> 0.305; wetdune2 0.016 -> 0.004. No scene worse; 14/54 pass.

## Reflection / transmission weights when the bumped normal faces away

- Where the bumped normal faces away from the viewer ((-d)·N < 0), the weights of 0x5e3480 / 0x5e3630
  (T(1 + c((0.98 |cos|)^0.8 - 1)) and R + T - that) take the geometric normal's cosine, the shading normal
  having been replaced by G. gdb ray tree on watertest's far water (workdata/disktreep.sh watertest 115
  200): N·d = +0.097, reflected ray (0.96856446, 0.01548132, -0.24828052) = the camera ray mirrored in
  (0, 1, 0), parent colour after the reflection (0.91320, 0.73431, 0.48483) from a child (1.00009, 0.78900,
  0.51964): weight 0.9129, the formula's value at |cos| 0.01548; ours used 0.097 and got 0.805.
- Individual antialiasing samples of the disk path (workdata/diskaa.sh, breakpoint at the tracer's return
  0x42879c in the disk renderer, which multiplies the sample by ctx+0xd8 = (1, 1, 1) and clamps it): of
  seven samples of one pixel five equalled ours to 4 decimals and two (bumped normal facing away) did not:
  (0.912713, 0.709576, 0.529893) against (0.8500, 0.6631, 0.5092); now (0.9128, 0.7096, 0.5299).
- The condition is the facing test, not "the reflection dips below the surface": with the latter watertest
  got worse (more than 16 off 0.215 % -> 0.849 %). REBORN_WEIGHTNS keeps the bumped normal's cosine.
- watertest within 1 level 96.75 % -> 99.60 %, more than 16 off 0.215 % -> 0.016 % (passes);
  channelmarker 96.72 -> 98.69; b3dboxanim, camerascene, discogateway, duck slightly better; none worse.

## Mesh shading normals at silhouettes

- The hit triangle's own normal G, turned toward the ray, decides the side; the smoothed (vertex) normal is
  put on that side and shades as it is, even where it then tilts away from the ray. gdb on skeletondream's
  Render to Disk (workdata/disknorm.sh: per hit ctx+0x150 geometric and ctx+0x168 shading normal at return):
  pixel (287, 205), hit (-0.06671177, 1.18046682, -1.20075862) on Mesh 3, geometric (0.003876, 0.515105,
  0.857118), colour (0.35700, 1.12823, 0.60698): the radial light's share is that of N·L 0.572, the
  smoothed normal (-0.434, -0.718, -0.545) on G's near side (N·d = +0.058); the flat normal would give
  N·L 0.925. Ours had kept the mirror image, which faced the ray by that hair, and left the point unlit
  (0.366, 0.338, 0.363); it is now (0.3570, 1.1283, 0.6070). At return ctx+0x168 holds -G there (the
  tracer's replacement of a shading normal that faces away, after the light loop); at pixel (289, 204) it
  holds the smoothed normal (0.561825, 0.785070, 0.260802).
- Ported in Mesh::intersect; Scene::intersect marks mesh hits as front hits so the tilted normal is not
  taken for an inner face. REBORN_MESHSMOOTHFACE turns the smoothed normal to face the ray as before.
- skeletondream more than 16 off 0.187 % -> 0.046 % (within 1: 98.52 %), duck 0.304 -> 0.147,
  asteroidcloud slightly better; no scene worse.

## Night light colour is the clamped one

- The sun object's colour at night is sky+0x3d0 = min(C, (0.374, 0.374, 0.438)) (0x58f795..0x58f804,
  selected at 0x58fdc1 / 0x58fe50 and copied at 0x590222; static decode in docs/re-notes/moon.md), not C
  itself. gdb light loop on lighttut (workdata/lightpx.sh lighttut 240 315): colour (0.3599, 0.3599,
  0.4380), I 1.1255; our C is (0.3599, 0.3599, 0.4496), which gave the ground a blue 2 levels too high
  (sample (0.63654, 0.57522, 0.46355) against (0.6365, 0.5752, 0.4692)). ExactDome::night_light clamps.
  REBORN_NIGHTCRAW keeps C.
- lighttut within 1 level 91.10 % -> 99.58 %, lightcompleted 84.35 -> 91.31; identical pixels animatemat
  54.4 % -> 88.1 %, animatematcompleted 53.2 -> 86.8. No scene worse.

## Shadow transmittance uses the bumped normal

- The transmittance of 0x5e32f0 at a transparent hit, T(1 + c((0.98 |cos|)^0.8 - 1))(1 + c |cos|^4), takes
  the cosine of the bumped (shading) normal: the material is evaluated at the hit, bump included. gdb ray
  tree on animatecamera's Render to Disk (workdata/disktreep.sh animatecamera 505 300): the sun's shadow
  ray (-0.36271226, 0.37783610, 0.85186836) from the seabed leaves the OCEAN slab (T 0.8644, ior 1.31) at
  (0.05989347, 0.08789062, -7.27075568) with 0.41321095; the flat normal's cosine 0.3778 gives 0.4198, the
  bumped normal's (0.0158, 0.99987, -0.00076) gives 0.414. The seabed sample (0.50274, 0.45840, 0.32981)
  was (0.5046, 0.4601, 0.3308) and is now (0.5027, 0.4584, 0.3298); the pixel (0.33604, 0.40880, 0.53620)
  is (0.3361, 0.4090, 0.5364).
- The bump tilts the surface's outward normal; cube-like shapes return the normal facing the ray, so a ray
  leaving the object it is inside turns it back first (render::shadow_cos, used by both shadow walks).
  REBORN_SHADOWGEOCOS keeps the geometric normal's cosine.
- Within 1 level: camerascene 88.02 % -> 99.41 %, animatecamera 91.94 -> 99.75, animatecameracompleted
  91.96 -> 99.77, discogateway 93.00 -> 95.34; identical pixels b3dboxanim 90.8 -> 93.4. No scene worse.

## Darker skies at night: the dome's B is white

- gdb at the dome's entry (workdata/skydome.sh prints the set-up fields: sun +0x348, c324, c330, A +0x360,
  B +0x36c, c378, c380, C +0x3dc, +0x3d0, c3e8, c3f0, c4c0, c418): materials1 (flags 0x36008285, sun y
  -0.5608) and rendertut (0x3e008285, -0.4953) have A = B = (1, 1, 1), c378 13.304632 / 12.812004 as our
  formulas give. So the night branch of flag 4, HLS(1, (140 + 128y)/255, y + 1), yields white (hue exactly
  1), and B = (A + B)/2 = 1; ours converted it to (0.385, 0.150, 0.150). lighttut (flag 2 night, hue
  0.863) has B (0.77073, 0.65224, 0.74982) in memory, the same as ours.
- Dome on materials1's ray (-0.7463, 0.1684, -0.6440) (workdata/domestages3.sh): (0.0269, 0.0221, 0.0221);
  ours was (0.0198, 0.0125, 0.0125), now the same. REBORN_DARKNIGHTB keeps the conversion.
- Within 1 level: materials1 85.72 % -> 96.19 %, materialscompleted 82.11 -> 92.78, rendertut 80.55 ->
  90.67. No scene worse.

## Negative bump heights

- The material's bump value keeps its sign. gdb at the bump step 0x5617e2 on materials1's logs (bump value
  -1.0 in the record; workdata/bumpnear.sh materials1 "2.6130 0.4010 0.3800 0.03"): amount -20.000000,
  vectors (0.050640, -0.008004, -0.038774) and (-0.054404, -0.000078, 0.083560) at (2.598236, 0.408340,
  0.382492) and (2.601180, 0.408928, 0.395971). Our importer clamped the value to 0 and left the logs
  smooth; with the sign kept our vectors there are (0.050752, -0.008004, -0.038730) and (-0.054479,
  -0.000079, 0.083393). The logs' colour texture already matched (workdata/mixnear.sh, the channel mixer
  0x561110 filtered by hit point: slot A colours (0.4824, 0.3961, 0.3255), (0.4706, 0.3765, 0.2980), ...
  equal ours). REBORN_BUMPNEG=0 drops negative bumps as before.
- Within 1 level: materials1 96.19 % -> 98.34 %, materialscompleted 92.78 -> 96.70, animatemat 92.08 ->
  95.21, animatematcompleted 93.64 -> 96.50; more than 16 off roughly halves in all four. No scene worse.

## Picture lookup, exactly (0x5c789a..0x5c7a64, blend 0x5c76f0)

- x = w u and y = h - h v are truncated toward zero (ftol), and the fractions are x - trunc(x), y - trunc(y):
  negative for negative coordinates (v > 1 gives y < 0). A negative index i wraps to n - (-i mod n) - 1,
  a non-negative one to i mod n; the neighbour is that index + 1, wrapped. The blend of two texels
  (0x5c76f0) returns the first when the fraction is <= 0 (0x62c548), the second when it is >= 1
  (0x62c550), else a + trunc((b - a) f) per byte; it runs along x for both rows and then along y on the
  resulting bytes. So below zero there is no blending along that axis at all, and each stage truncates.
- gdb on materials1's ball (workdata/mixnear.sh for the channel mixer's slot colour, pictprobe.sh for the
  lookup's (u, v); examples/picttexel for the texels): at (1.09304, 1.48069) on the 180 x 180 picture the
  slot colour is (155, 154, 87, 146)/255 = texels (16, 93) (153, 153, 79, 144) and (17, 93) (156, 155, 91,
  148) blended by 0.747, with nothing of row 94; at (1.02244, 1.44144) it is texel (4, 100). Our float
  blend with Euclidean wrapping took the wrong row (101) and extrapolated with the negative fraction.
- Both pictures probed take the interpolating path (workdata/pictpath.sh: the test at 0x5c7887 is 1 for
  materials1 and kairock). Image::sample_bryce / bump_bryce / wrap_bryce. REBORN_PICTFLOAT restores the
  old lookup.
- Within 1 level: earth 97.46 % -> 99.99 % (identical 70.9 -> 99.8), materials1 98.34 -> 99.87, kairock
  identical 81.8 -> 96.4, technocity 93.66 -> 97.98, arrangingobjectscompleted 97.79 -> 99.10,
  calypsospacebase 97.18 -> 98.66, camerascenecompleted 98.22 -> 99.43, animatetutor(completed) and
  editingmapcompleted 99.21 -> 99.89; 20/54 pass. No scene worse.

## Mapping mode 6, cylindrical (0x5602f4..0x56058e)

- With P the object-local point (memory frame, the [-1, 1] box) and the local bounding box's y range:
  theta = atan(-P.x / P.z), plus pi when P.z < 0 (0x629688 = -pi is subtracted); for P.z == 0 it is 0 when
  P.x < 0 and pi/2 otherwise; u = theta / 2 pi (the divisor is read through 0x63bfc8; 2 pi fits the probe);
  v = (P.y - min.y) / (max.y - min.y) (the factor is 1 for a flat box); the texture point is (u, v, 1)
  through rotation, frequency and offset like modes 7 and 8.
- gdb at the component builds (workdata/bumpcomp.sh rendertut "1.4926 1.1836 -0.3922 0.01") on log 3's
  "WavesBump" (scale 0.75, 0.51, 0.51): the two components' noise points (80.095354, 469, 211.721210) and
  (50.884107, 345, 155.743747) are (0.23558, 0.45143, 1) through their matrices, values 0.736901 and
  0.416187; ours with the new mapping: point (0.235574, 0.451430, 1), values 0.736897 and 0.416213, and the
  colours at three probed points equal Bryce's slot colours (workdata/mixnear.sh). It was mapped as world
  space before. examples/bumpat prints the texture point, component values and mapping.
  REBORN_NOMODE6 keeps the old mapping.
- rendertut: within 1 level 91.02 % -> 92.34 %, more than 16 off 0.879 % -> 0.382 %. No other scene moves.
- Bump with mode 6 (0x560489..0x56058e): the texture's (g.x, g.y) becomes U g.x + V g.y with U the local
  vector (-P.z, P.x, 0) and V the local y axis, each multiplied by the object's matrix as a row vector (its
  transpose) and normalised. gdb on log 3 at (1.492610, 1.183577, -0.392202): component vector (0.141780,
  -0.025826, 0.242142), material vector (0.013732, 0.155513, 0.059451); ours now (0.013722, 0.155459,
  0.059429). Disk-path sample (workdata/disknorm.sh rendertut 40 300): colour (0.14403, 0.10537, 0.07733),
  shading normal (0.299189, -0.822370, -0.483935); ours now (0.1440, 0.1054, 0.0773), (0.298, -0.823,
  -0.484). rendertut within 1 level 92.34 % -> 94.83 %, more than 16 off 0.382 % -> 0.251 %.

## Haze origin of rays spawned under a continuation

- A straight continuation (flag-2 / flag-8 child) is hazed from the eye, but the rays its hit spawns by
  reflection or refraction are hazed over their own length. gdb ray tree on citydesertdusklanding's Render
  to Disk (workdata/disktree.sh citydesertdusklanding 259 312): below two continuations (pad, dome) the
  depth-6 reflected ray from (31.041, 1.674, 18.916) returns the terrain as (0.2833, 0.1122, 0.0586) and
  the depth-5 ray from (33.446, 1.435, 29.244) the ground as (0.1240, 0.0742, 0.0552), our values for those
  rays traced alone ((0.2835, 0.1143, 0.0589) over 69.6, (0.1241, 0.0768, 0.0553) over 19.4); inside the
  tree ours hazed them over 94.97 and 44.74 because the continuation's origin leaked down.
  Scene::trace_surface now takes the origin for its own hit and clears it. REBORN_HAZEINHERIT restores
  the leak.
- citydesertdusklanding within 1 level 93.80 % -> 94.98 %, more than 16 off 3.534 % -> 2.270 %; b3dboxanim,
  sulfurplanet, thelight marginally better; none worse.

## Shadow rays through flag-0x2008 surfaces

- A surface material with flags 0x2000 and 8 lets shadow rays through unchanged. gdb ray tree on
  citydesertdusklanding (workdata/disktree.sh citydesertdusklanding 259 312): the sun's shadow ray from the
  ground under a dome crosses the object with flags 0x12048 at (22.552, 2.893, 19.469) and (22.934, 3.124,
  18.844) with T 1.0000 both times; ours stopped there. The ground sample (0.0363, 0.0440, 0.0746) was
  (0.0263, 0.0440, 0.0163) and is now (0.0363, 0.0440, 0.0749); the pixel (0.2851, 0.1110, 0.0961) is
  (0.2855, 0.1116, 0.0965). calypsospacebase's one flag-0x12040 object (no flag 8) keeps blocking: with it
  let through that picture got worse (more than 16 off 0.284 % -> 3.547 %), so the rule is limited to what
  the probe shows. render::glow4. REBORN_SHADOW2000 keeps the block.
- citydesertdusklanding within 1 level 94.98 % -> 97.13 %, more than 16 off 2.270 % -> 0.726 %.

## Plane crossings in boolean groups are taken in ray order

- For the interval evaluation a plane lists two crossings (its surface and the far side 1e6 below). They
  must be in the order along the ray, the first being the entry: a ray that goes up from below the plane
  (a shadow ray out of a crack) enters at the far side and leaves through the surface. gdb ray tree on
  eteggs's Render to Disk (workdata/disknorm.sh eteggs 400 500): the sun's shadow ray from the crack wall
  at (0.13997984, -0.66706653, -2.21699125) is stopped by the negative terrain at (0.30156967,
  -0.47101674, -2.61990452), T 0, colour of the wall (0.0947, 0.0765, 0.0583). Ours listed the surface
  first whatever the direction, the plane then had no span along that ray and the wall was sunlit (0.276,
  0.257, 0.162). examples/hitalong (Scene::intersect along a ray; REBORN_CSGDEBUG prints each member's
  crossings) now gives (0.301570, -0.471017, -2.619904). REBORN_PLANECROSSORDER keeps the old order.
- eteggs within 1 level 92.27 % -> 93.69 %, more than 16 off 1.996 % -> 0.998 %. No other scene moves.

## Value channels with three slots (selector 4)

- A value channel (diffusion, ambience, specularity, reflection, metallicity) whose block holds three
  textures with selector 4 is mixed like a colour channel: A + clamp(C)(B - A) on the slots' values. gdb at
  the tracer's material call (workdata/chanspec.sh, which adds S+0x30 / S+0x40 / S+0x48 to chanprobe.sh;
  FILT="7.6433 10.199 30.1503 0.15" on eteggs's cliff): specularity S+0x40 = 0.8012, 0.8694, 0.8719 with a
  record constant of 0, where the mixer's slots (workdata/mixnear.sh) have vA 0.58775, 0.44311, 0.20210,
  vB 0.80121, 0.86935, 0.87192 and vC 1. Ours took slot A alone. Material::value_ch / val_mix.
  Disk-path sample (workdata/disknorm.sh eteggs 195 83): (0.59987, 0.56622, 0.23607); ours was (0.3097,
  0.2762, 0.1393), now (0.5997, 0.5661, 0.2360). REBORN_NOVALMIX keeps slot A.
- eteggs within 1 level 93.69 % -> 97.07 %, more than 16 off 0.998 % -> 0.426 %; b3dboxanim marginally
  better; none worse.

## Shadow rays from a boolean group's terrain face

- A boolean face that is a terrain's surface starts its shadow rays like a plain terrain hit, at hit +
  1e-4 G on the light's side, G the hit triangle's flat normal. gdb ray tree on eteggs's Render to Disk
  (workdata/disknorm.sh eteggs 258 310): the green shard (Terrain 1 cut by spheres), geometric normal
  (0.371542, 0.352769, -0.858784), shading normal (-0.014104, 0.368260, -0.929616); the sun ray starts at
  (-0.50054087, 1.27186547, 0.16417546) and is stopped by the group's sphere face at (-0.23303282,
  1.59642115, -0.50283768); pixel (0.11246, 0.15613, 0.05884). Ours started along the shading normal,
  on the other side of the sheet, went free and gave (0.4434, 0.5955, 0.1823); now (0.1125, 0.1561,
  0.0588). Scene::intersect_csg_interval hands the flat normal on (REBORN_CSGNOGEO: not).
- The members' crossing walks (Scene::csg_crossings) start a little before the origin on each side, so a
  crossing within the intersection routine's minimum distance of the origin (the sheet the shadow ray
  just left, 1.0e-4 behind) is always listed; at the exact origin it was found or missed by rounding.
  REBORN_CSGWALK0 starts at the origin.
- eteggs more than 16 off 0.426 % -> 0.216 %, within 1 level 97.07 % -> 97.26 %. No other scene moves.

## Inside a transparent solid: reflections off other objects, and the shadow ray's inside object

- A ray reflected off another object while it travels inside a transparent solid stays in that solid, so
  what it returns passes the solid's interior filter, like a reflection off the solid's own inner face.
  gdb ray tree on thelight's Render to Disk (workdata/disktree.sh thelight 300 215): inside the glass ball
  a ray reflects off the inner sphere at (-31.181, 39.914, 57.211); its child (0.7703, 0.0202, 0.8509) is
  added as (0.6601, 0.0172, 0.7156): weights (0.857, 0.851, 0.841), the ball's interior colour (0.859,
  0.867, 0.843). With it the nodes of that tree at depths 5 to 1 equal Bryce's to 3 decimals ((0.6616,
  0.0175, 0.7174), (0.5169, 0.4193, 0.7268), (0.4439, 0.3634, 0.6128), (0.5109, 0.4620, 0.5362), (0.4388,
  0.4109, 0.5191)). REBORN_NOMEDIUMREFL keeps the plain weight.
- A shadow ray's inside object is the incoming ray's: for a hit seen from outside whose shadow ray goes
  through the surface (the light is inside the object) the inside cost is not charged. gdb light loop
  (workdata/lightpx.sh thelight 150 107), the ball's outer surface lit by the lamp at its centre: after
  the shadow call T 1.00000, filter (1, 1, 1), I 6.4 -> 5.77255; ours had T 0.982 and filter (0.873,
  0.880, 0.859). Rays from the ball's inner face keep the cost. (Dropping the cost for every ray that
  ends at a light inside the solid made thelight much worse: more than 16 off 1.8 % -> 6.7 %.) The first
  hit's highlight is then (0.209, 0, 0.651) against Bryce's (0.2054, 0, 0.6318); the pixel (0.7625,
  0.4996, 1.2259) against (0.7418, 0.4993, 1.1618): still open. REBORN_SHADOWINGEOM restores the
  geometric rule.
- thelight within 1 level 90.76 % -> 91.59 %, more than 16 off 1.795 % -> 0.589 %. No other scene moves.

## A plane lit from its far side through a bumped normal

- A plane (not a boolean face) whose bumped normal turns toward a light that is on the other side of the
  plane from the viewer is lit in full, without a shadow ray. gdb ray tree with shadow rays (ALL=1
  workdata/disktreep.sh sulfurplanet 444 157): the cloud plane at y = 20 hit from below at (17.78089857,
  20, 56.76671262) returns (1.03431, 0.10125, 0) and spawns no shadow ray; that is the ambient term plus
  the whole diffuse term at N·L 0.46. Ours started a shadow ray 1e-4 below the plane, met the plane itself
  (T 0) and kept only the shadow floor, (0.7320, 0.0557, 0); now (1.0343, 0.1013, 0).
  REBORN_FARSIDESHADOW traces the ray as before.
- sulfurplanet within 1 level 88.42 % -> 99.32 %, more than 16 off 1.712 % -> 0.264 %. No other scene
  moves (boolean faces owned by a plane, eteggs's crack walls, are left out: with them eteggs lost 0.16).

## Secondary rays start at the hit point

- Reflected, transmitted and continuation rays start at the hit itself (minimum distance 1e-4), not 1e-3
  along. gdb ray tree on animatecamera's Render to Disk (workdata/disktreep.sh animatecamera 437 155), a
  shoreline pixel: the refracted ray from the water surface at (2.19345038, 0.08789062, -2.90414158) meets
  the terrain at (2.19394697, 0.08714472, -2.90358988), 0.00105 further, colour (0.45988, 0.41588,
  0.29826), pixel (0.44006, 0.47805, 0.60970). Ours started 1e-3 along the ray, the terrain then lay
  inside the intersection minimum, and the ray went on to the seabed: (0.3916, 0.4132, 0.5449); now
  (0.4401, 0.4781, 0.6097). render::child_off (zero, growing with the coordinates where f32 cannot hold
  the hit that closely). REBORN_CHILDOFF=1e-3 restores the old start.
- camerascene more than 16 off 0.144 % -> 0.033 % (passes), animatecameracompleted 0.055 -> 0.048
  (passes), animatecamera 0.061 -> 0.054, thelight 0.589 -> 0.549; ten more scenes marginally better.
  discogateway (95.34 -> 95.31 within 1) and eteggs (97.26 -> 97.20) lose a little: kept, because the
  probe shows where Bryce's ray starts; what those two scenes then show differently is still open there.

## Terrain hits beyond a nearer surface (our bug)

- TerrainShape::intersect accepted a hit up to 1e-3 beyond the distance limit it was given (a slack meant
  for the box exit), so a terrain lying just under another surface replaced it. At animatecamera's
  shoreline Bryce meets the water at (-0.21952590, 0.08789062, -4.11266417) first and the terrain 0.0004
  under it (workdata/disktreep.sh animatecamera 373 208: pixel (0.38577, 0.43593, 0.55260)); ours returned
  the terrain, 0.0007 further along the ray, as the first hit ((0.4964, 0.4561, 0.3488)); now (0.3858,
  0.4359, 0.5526). examples/hitalong shows the first hit along any ray. REBORN_TERRSLACK keeps the old test.
- animatecamera more than 16 off 0.054 % -> 0.008 %, animatecameracompleted 0.048 -> 0.003, renderanimate
  0.069 -> 0.034 (all pass now), arrangingobjectscompleted 0.371 -> 0.305, camerascenecompleted 0.252 ->
  0.229, lighttut 0.124 -> 0.109; none worse; 24/54 pass.

## Shadow rays start on the light's side of the geometric surface (all solids)

- The shadow ray starts at hit + 1e-4 G on the light's side of the geometric normal G, also when only the
  bumped normal faces the light. gdb ray tree with shadow rays on discorock (workdata/disknorm.sh discorock
  306 192): Sphere 1 at (-1.60700343, 5.14283583, 1.97393929), geometric normal (-0.358422, 0.669752,
  0.650359), shading normal (0.320256, 0.676205, 0.663463), G·L = -0.0015 for the lamp: the shadow ray
  starts at (-1.60696759, 5.14276886, 1.97387425) = hit - 1e-4 G, inside the sphere, and is stopped by the
  sphere itself 0.03 further (T 0); pixel (0.7261, 0.7054, 0.8501). Ours started on the viewer's side,
  grazed past the sphere and lit the point (1.0992, 1.0868, 1.5202).
- Ported in Scene::shade (light_side for every shape but meshes; the walk then sees the object's own far
  wall through the entered-object marker). Meshes keep the old side: with the flat normal's side duck got
  worse (more than 16 off 0.146 % -> 0.250 %; REBORN_MESHGEO tries it). REBORN_SHADOWSIDEN keeps the old
  side everywhere.
- discorock 99.83 % -> 100.00 % within 1 level, no pixel more than 16 off; booleanwaist 0.054 % -> 0.002 %
  more than 16 off; watertest, materials1, dockworld4 and six others better; 26/54 pass.
  animatemat (95.21 -> 95.04) and animatematcompleted (96.50 -> 96.36) lose a little: their logs sit inside
  the fire's volume, and our shadow walk, meeting the volume first, skips through to its exit and misses
  the log's own far wall (the old viewer-side start entered the log before the volume). Open: the walk
  must look for surfaces inside a marched volume.
- Closed right after: the shadow walks (render::volume_skip) advance past a marched volume only as far as
  the next surface inside it, so that surface is met. animatemat within 1 level 95.04 % -> 96.07 %, more
  than 16 off 0.831 % -> 0.241 %; animatematcompleted 96.36 -> 97.35, 0.612 -> 0.108; materialscompleted
  0.187 -> 0.113. No scene worse. REBORN_VOLSKIPALL skips the whole volume as before.

## Flag-8 lerp continuation at the ray depth limit

- At the depth limit (ctx+0xf0 >= 6, 0x5e59f6) reflection and weighted transmission are skipped, but a
  flag-8 surface still lerps toward its straight continuation (0x5e674c), which is traced at depth 7 and
  beyond. gdb ray tree on sulfurplanet's Render to Disk (workdata/disknorm.sh sulfurplanet 21 127): the
  cloud plane met at depth 6 behind five fuzzy continuations has local (1.0207, 0.2408, 0) and returns
  (0.46686, 0.09135, -0.00129) = lerp by T 0.6164 toward the depth-7 child (0.12215, -0.00164, -0.00209);
  the pixel is (0.71622, 0.08804, -0.00020). Ours returned the local colour at the limit: pixel (0.8009,
  0.1109, 0); now (0.7162, 0.0880, -0.0002). REBORN_NOLIMITLERP keeps the stop.
- sulfurplanet within 1 level 99.32 % -> 99.84 %, more than 16 off 0.264 % -> 0.011 % (passes); thelight
  0.549 -> 0.490. No scene worse; 27/54 pass.

## No cut-off on light through transparent surfaces

- A shadow ray keeps going through transparent surfaces however little is left, and its filter colour is
  the product of the surfaces' filters; only an opaque hit ends it with a black filter. gdb ray tree with
  shadow rays on camerascenecompleted (workdata/disknorm.sh camerascenecompleted 534 372): the sun's ray
  crosses the ball twice (0.3729 each, transparent colour (1, 1, 0.502)) and the tube twice (0.2373 each),
  T 0.00782877, and the sand under them is (0.38989, 0.34795, 0.21886): the shadow floor with the yellow
  filter. Ours stopped below 0.01 with a black filter, (0.3219, 0.2872, 0.2075); now (0.3899, 0.3479,
  0.2189). REBORN_SHADOWCUT keeps the cut-off.
- rendertut within 1 level 94.90 % -> 97.85 % (the tube's shadow), camerascenecompleted more than 16 off
  0.229 % -> 0.082 %, camerascene, eteggs, sulfurplanet slightly better; none worse.

## Cone cap: surface parameters (0, 0)

- The cone's base cap has (u, v) = (0, 0) for parametric mappings. gdb at the picture lookup
  (workdata/pictprobe.sh arrangingobjectscompleted "1.5395 1.7465 1.1898 0.02"): on the umbrella's
  underside (the cap, normal (-0.1677, -0.9513, -0.2588)) the lookup's arguments are (0, 0), on its side
  (1.95138, 0.05628). Disk-path sample (workdata/disknorm.sh arrangingobjectscompleted 471 143): (0.1, 0,
  0), the picture's corner colour in shadow; ours carried the side's (u, 0) on and got (0.1, 0.1, 0.1).
  ParamShape::uv. REBORN_CONECAPUV keeps the old parameters.
- arrangingobjectscompleted more than 16 off 0.305 % -> 0.252 %, rendertut 0.251 -> 0.163, renderanimate
  0.034 -> 0.023. No scene worse.

## Interval evaluation for every group with a negative or intersect member

- Groups with a negative or an intersect member are now evaluated along the ray (Scene::
  intersect_csg_interval, Bryce's all-hits evaluation), not only those with a terrain: point containment
  loses slivers thinner than its test step. gdb ray tree with shadow rays on arrangingobjectscompleted
  (workdata/disknorm.sh arrangingobjectscompleted 574 273): the sun's ray from the sand is stopped by the
  umbrella at (1.78040626, 1.45736411, 2.09648726) (T 0), where it enters Cone 1 through the cap 0.0011
  from the rim and leaves at once; the old routine found no hit there (REBORN_CSGDEBUG shows the
  crossings: Cone 2 at 0.27934 and 0.28357, Cone 1 at 0.28823).
- Two things the wider use needed: a closed negative member's cut face gets its normal turned toward the
  viewer's side (terrains and planes keep theirs; REBORN_CSGMEMBERN: not), and a crossing at the ray's own
  origin (a reflected ray starting on a cut wall) is taken by both crossing walks within a small band and
  merged, so rounding can neither drop nor double it (vlx: inside its drilled sphere a dropped crossing
  flipped the parity of one cylinder and the reflected ray flew through a wall).
- Groups of positive members only keep the old routine: with the interval evaluation calypsospacebase,
  syncrovelo and torusballet got slightly worse (their unions of transparent members; open).
  REBORN_CSGINTERVAL=terrain restores the terrain-only rule, =all widens it to every group.
- vlx within 1 level 98.34 % -> 99.94 %, no pixel more than 16 off (passes); channelmarker 98.73 -> 99.08,
  0.175 % -> 0.023 % (passes); arrangingobjectscompleted 0.252 -> 0.157; rendertut 0.163 -> 0.144; none
  worse; 29/54 pass. vlx renders about three times slower (14 members walked per ray).

## Picture lookup: the lower row's columns when x + 1 wraps

- Bryce's bilinear picture lookup (0x5c797c..0x5c79df) takes the upper row at columns x and x+1 (wrapped),
  but derives the lower row's columns from the already wrapped x+1: "dec, wrap; inc, wrap". Away from the
  seam that is x and x+1 again; in the last column, where x+1 wraps to 0, the decrement wraps to w-1...
  of the *wrapped* value 0 minus 1 taken as w-2+1: the lower row reads columns w-2 and w-1 instead of
  w-1 and 0.
- gdb (workdata/chanspec.sh, FILT on the Blanket of arrangingobjectscompleted, a 160x160 stripe picture
  whose column 159 is (3,124,201) and column 0 white): at picture x 159.394, y 381.53 Bryce's colour is
  (0.1961, 0.5804, 0.8275) and at x 159.973 it is (0.4471, 0.7137, 0.8824) - the upper row blends toward
  white, the lower row does not. `bumpat` gives both colours exactly with the rule above; the picture
  bump lookup (bump_bryce) uses the same lower column. REBORN_PICTLOWERX restores columns x and x+1.
- arrangingobjectscompleted more than 16 off 0.157 % -> 0.039 % (passes), camerascenecompleted
  0.082 -> 0.045 (passes), rendertut 0.144 -> 0.121, six passing scenes slightly better; none worse;
  31/54 pass.

## Camera rays in doubles; a ray spawned on a flat or convex shape does not meet it again

- Bryce's rays are doubles. Our camera ray was built in single precision, so the small component of a
  near-level ray carried the rounding of the large ones (about 3e-8 absolute) and a hit 1400 units out
  moved by 0.005 - more than the grain of a fine noise texture. gdb ray tree, creatingobjectscompleted
  pixel (146, 241) (workdata/disktreep.sh): direction (-0.85328898, -0.00202873, 0.52143437) meets the
  water at (-1210.65081048, 0.09784955, 735.92466343), colour (0.6497, 0.7175, 0.7291); ours met it at
  (-1210.646, 0.098, 735.922), colour (0.5396, 0.6491, 0.7122). Camera::ray64 works the direction in
  doubles and rounds once (first sample and the seven antialiasing samples); ours now (0.6496, 0.7174,
  0.7293). The screen coordinate is a double too: rounded to f32 first the old colour comes back.
  REBORN_RAYF32 restores the single-precision ray.
- A ray reflected or transmitted at a hit on an ungrouped flat shape (plane, disk, square), or reflected
  off the outside of an ungrouped convex one (sphere, cube, cylinder, cone), skips that object
  (scene::SPAWN_PLANE): a line cannot meet it again, and Bryce's double hit point lies on the surface so
  its second crossing falls under the 1e-4 minimum, but our f32 hit point can lie 1e-7 inside and a
  grazing ray then crosses the surface again. Same scene, pixel (442, 265): the ray reflected off the
  water slab at (-37.98219548, 0.09784955, 57.69874156) with direction y +0.00042202 goes to the sky
  (object 0), pixel colour (0.36760402, 0.51996177, 0.59915537); ours met the slab's top again 0.0004 on
  from below, (0.1234, 0.3954, 0.5436); now (0.3676, 0.5200, 0.5992). REBORN_PLANEREHIT restores it.
- creatingobjectscompleted within 1 level 98.59 % -> 99.30 %, more than 16 off 0.090 % -> 0.015 %
  (passes); duck 99.41 -> 99.54; skeletondream 0.046 -> 0.038; none worse; 32/54 pass.

## Mesh triangles seen from behind: bump before the turn, shadow start on the flat normal

- A mesh triangle whose flat normal (as wound) points along the ray is bumped like any surface seen from
  behind: the bump goes on the surface's own normal and the result is turned toward the viewer afterwards
  (the light loop's negation, 0x5e2725..0x5e27d2), which mirrors the tilt. Our mesh hits already return
  the turned smoothed normal and count as front hits, so the rule was skipped. gdb, duck's Render to Disk
  pixel (291, 176) (workdata/disknorm.sh): geometric normal (0.268557, 0.120702, -0.955672), shading
  normal (-0.267385, 0.586189, 0.764779), colour (0.44575641, 0.41527420, 0.40427446); ours bumped the
  turned normal to (-0.101, -0.551, 0.828), away from the sun, colour (0.1435, 0.1398, 0.1465). Hit.back
  carries the flag; REBORN_MESHBACKBUMP restores the old order.
- The shadow ray from a mesh starts at hit + 1e-4 x the triangle's flat normal on the light's side, as for
  terrains: same pixel (ALL=1), the sun's ray starts at (2.57414176, 4.64145836, -3.64628258) = hit
  (2.57411490, 4.64144629, -3.64618702) + 1e-4 G and goes free. With the smoothed normal's side ours was
  stopped by the neighbouring triangle. (Tried alone earlier it made duck worse; with the bump rule it
  is right.) REBORN_NOMESHGEO keeps the smoothed side. Ours now (0.4460, 0.4155, 0.4045).
- asteroidcloud within 1 level 91.24 % -> 99.77 %, more than 16 off 1.400 % -> 0.001 % (passes); duck
  99.54 -> 99.98, 0.143 -> 0.002 (passes); skeletondream 0.038 -> 0.019; none worse; 34/54 pass.

## What lies behind a volume is hazed from the eye

- The ray that continues behind a volume object (a visible light's sphere, a cloud volume) carries the
  haze path on, like a flag-2 continuation: its hit is hazed over the whole distance from the eye, not
  over the stretch behind the volume. gdb ray tree, skeletondream pixel (251, 238) (workdata/
  disktreep.sh): through the radial light's sphere the ground, 10.9 from the eye and 3.05 behind the
  sphere, returns (0.35196763, 0.87587053, 0.14016025); its local colour (0.14926, 0.80510, 0.01045)
  + 0.3101 x reflection (0.6536, 0.2967, 0.3680) + transmission gives (0.3610, 0.8985, 0.1336), which is
  what ours returned; hazed over 10.9 it is (0.3520, 0.8759, 0.1402). REBORN_VOLLOCALHAZE restores the
  local haze.
- Still open there: the sphere's own glow is 0.4293 x the light's colour in Bryce and 0.4277 in ours.
- skeletondream within 1 level 98.65 % -> 99.83 % (passes); lightcompleted 91.34 -> 93.57; pendulum
  97.09 -> 97.31; none worse; 35/54 pass.

## Near-tied hits ordered in doubles; inner faces culled for camera rays only

- Bryce's tracer works in doubles and tells apart surfaces 1e-7 apart. lighttut's lantern: the glass
  Cylinder 2's top cap is at y 3.4069822966 and the roof Cone 1's base at 3.4069824158 (record doubles:
  origin 3.3112791716 + 0.5 x 0.19140625, origin 3.4548339783 - 0.5 x 0.095703125; gdb ray tree,
  Render to Disk pixel (557, 129), workdata/disknorm.sh, shows hits at y 3.40698230 on the cylinder and
  3.40698241 on the cone). A ray inside the glass leaves through the cap, and the cone's base 1e-7 on is
  under the 1e-4 minimum. In single precision the two heights are the same number and ours met the
  cone's base first. Xform::hi keeps the placement in the record's doubles (object chain and group chain,
  where the single-precision placement is just their rounding), and two hits closer than 4e-6 of their
  distance are ordered by the distances worked from it (Object::t64). REBORN_XFORM32: not.
  (Using the double placements for every primitive hit instead moved hit points by rounding noise and
  made four scenes slightly worse while the rays themselves are single precision; not kept.)
- The rule that a ray inside an opaque solid does not see its inner faces holds for rays from the camera
  only (sulfurplanet, kairock). Same tree: the depth-6 ray from the cap at (-1.95663354, 3.40698230,
  3.65354459), already above the cone's base, hits the cone's inside at (-1.95599924, 3.42948355,
  3.67907497), geometric normal (0.092944, 0.916811, 0.388355) along the ray, colour 0.0494.
  REBORN_CULLALL culls for every ray as before.
- Bryce's ray (4.86134200, 0.23046533, -1.38476976) -> (-0.75880009, 0.35487038, 0.54615880): Bryce
  (0.25244972, 0.33449721, 0.43456680), ours before (0.2967, 0.3788, 0.5060), now (0.2525, 0.3345, 0.4346).
- lighttut more than 16 off 0.108 % -> 0.007 % (passes); lightcompleted 0.096 -> 0.028; materialscompleted
  0.113 -> 0.093; rendertut 0.121 -> 0.110; none worse; 36/54 pass.

## A key's texture fades in with the key fraction; volume march runs to the hit point

- A channel texture that arrives with a later key of the colour track (see REBORN_KEYTEXHOLD) is mixed
  with the channel's plain colour by the key fraction: colour = (1 - f) x plain + f x texture, plain being
  the track's interpolated colour. gdb, pendulum's bob (a 0x100 volume) at 1.4 s between keys at 0
  (plain) and 1.53 s (texture Starflowers), f 0.915 (workdata/volcol.sh): march samples
  (-0.6792, 1.0320, -0.4194) -> (0.2411, 0.2792, 0.3219) and (-0.6871, 1.0817, -0.4494) ->
  (0.2483, 0.2577, 0.2609); with the plain colour (0.0506, 0.1184, 0.7899) and our texture bytes
  (66, 75, 71) and (68, 69, 54) the rule gives (0.24114, 0.27919, 0.32189) and (0.24831, 0.25766,
  0.26088). Ported for the volume colour (Volume::color_fade); REBORN_KEYTEXFULL: texture alone.
  A surface's diffuse channel presumably fades the same way; no scene shows it, not ported.
- A 0x100 volume's march runs up to the hit point of an object standing inside it (the continuation
  ray still starts just short of that object). gdb, materialscompleted pixel (498, 256)
  (workdata/disktreep.sh): the ray enters the fire ball at (2.62754517, 0.46114871, 0.53883149), meets
  log 3 at (2.40751073, 0.45405730, 0.51205263), result (0.3055, 0.2376, 0.0406); volcol.sh shows the
  samples at the log with densities 0.03 .. 0.16 within 0.003 of each other. Ours stopped 0.002 short:
  opacity 0.350, (0.2001, 0.1612, 0.0523); to the hit point 0.494, (0.3041, 0.2369, 0.0407).
  REBORN_VOLSHORT keeps the short march. Light beams (0x5e9f20) keep it too: with the long march
  lightcompleted got slightly worse (within 1 level 93.63 % -> 93.35 %); their end sample is unprobed.
- pendulum within 1 level 97.31 % -> 99.98 % (passes); materialscompleted 98.56 -> 99.53 (passes);
  animatematcompleted 97.35 -> 99.42 (passes); animatemat 96.06 -> 97.15, more than 16 off 0.237 % ->
  0.021 %; rendertut 98.25 -> 99.32; none worse; 39/54 pass.

## A volume entered from outside is marched one ray level deeper

- Bryce's hit on a volume's surface only spawns the straight child; the march belongs to that child's
  shading (the ray inside the volume), so its depth is one more than the ray that met the volume, and
  rays deeper than 1 take steps multiplied by their depth (0x5e868b). gdb ray tree, rendertut pixel
  (442, 401) (workdata/disktreep.sh): the ray reflected off the tube (depth 1, direction (-0.94060168,
  0.29681240, 0.16483589)) crosses the fire ball from (1.55276716, 1.36566490, -0.19095431) to
  (1.15614281, 1.49082205, -0.12144781) on a depth-2 ray and returns the sky's (0.0913, 0.0896, 0.1110)
  untouched; the pixel is (0.06309088, 0.05870376, 0.06174632). Ours marched with the depth-1 step,
  picked up flame and gave (0.1505, 0.1283, 0.0467); now (0.0634, 0.0590, 0.0620).
  REBORN_VOLDEPTH0 restores the old depth. (A ray that starts inside the volume keeps its own depth.)
- rendertut more than 16 off 0.072 % -> 0.043 % (passes); lightcompleted within 1 level 93.63 % ->
  93.92 %; none worse; 40/54 pass.

## The volume march starts 1e-4 along the ray

- The march's first point is P0 = o + d·t_entry of the ray inside the volume, and t_entry is the
  tracer's 1e-4 minimum: the first sample of a ray that entered a sphere lies just under its surface
  and has a little density instead of none. gdb, animatemat's Render to Disk pixel (240, 335), every
  ray and march sample of its first sample (workdata/diskvol.sh): the sun's shadow ray enters the fire
  ball at (2.569885, 0.444542, 0.617598), direction (-0.155716, 0.712193, -0.684496); samples
  (2.569869, 0.444614, 0.617529) density 0.013128, (2.556589, 0.505354, 0.559151) 0.205335, three with
  0, the last at the exit (2.507806, 0.728471, 0.344711); the ray's transmittance is 0.16659237
  = (1 - 0.013128)^7.374 x (1 - 0.205335)^7.374 (20 x step 0.36869). Ours started on the surface
  (density 0) and had 0.181; pixel Bryce (0.44940984, 0.40610975, 0.31325921), ours before
  (0.4528, 0.4092, 0.3161), now (0.4494, 0.4061, 0.3132). REBORN_VOLSTART0 restores the old start.
- A camera ray that starts inside the volume marches from the camera itself: with the offset there too,
  vlx (camera inside its beam volume, exact before) fell from 99.94 % to 99.42 % within 1 level; without
  it 99.96 %. The beam marches of child rays take the offset like the others (lightcompleted identical
  pixels 58.5 % -> 72.6 %).
- New probes: workdata/diskvol.sh (rays and march samples of one disk-render pixel), workdata/volline.sh
  (march samples near a segment, on-screen path).
- animatemat within 1 level 97.15 % -> 99.81 % (passes), identical 93.2 % -> 98.6 %; animatematcompleted,
  materialscompleted, rendertut, asteroidcloud identical 93 % -> 97..99 %; none worse; 41/54 pass.

## Turbulence: the spiral accumulators leave the point buffer alone

- In the turbulence routine 0x5a5830 the next axis starts from the buffer as the previous axis'
  accumulator left it. The halving accumulators (0, 1, 2) halve it in place; the spiral ones (5, 6) walk
  their octaves on a copy, so every axis starts from the same turned point (rotated). Bryce's evaluator
  run on a memory dump with its noise calls logged (workdata/texnoise.py; lunarspacetracking's
  paintedlayers10 at the origin, texture-wide turbulence of noise type 26 with accumulator 5): each of
  the three axes calls the noise at (0, 0, 0), (276.25, 476.45, 339.95), (399.362671, 812.251709,
  560.917480); ours continued from the first axis' last point, (812.25, 560.92, 399.36). After the fix
  the two components' values at the origin are 0.58790 and 0.47785 (Bryce 0.58786, 0.47784; before
  0.8848, 0.8995), and workdata/texall.py's value error for the texture falls from 0.533 to 0.0005
  (the rest is the routine's single-precision buffer: 476.450012 for 476.45).
  REBORN_SPIRALINPLACE restores the old walk.
- New tools: workdata/texnoise.py (noise calls of an emulated texture evaluation), workdata/noiseat.py
  (one noise routine at given points), workdata/globnear.sh (texture point and the three per-hit globals
  at hits with a given normal), workdata/th_tmp.sh (per-component values at points); texat.py takes the
  globals from G358 / G388 / G500; REBORN_GLOBALS and REBORN_NOISEDEBUG on our side; texval prints the
  component values with REBORN_TEXCOMPS.
- texall.py over the other failing scenes (technocity, storm, calypsospacebase, eteggs, syncrovelo,
  citydesertdusklanding): all textures agree to 6e-5 except LowSmog2 at one of eight random points (a
  threshold case; three chosen points agree exactly).
- lunarspacetracking within 1 level 98.63 % -> 100.00 %, identical 99.99 % (passes); none worse; 42/54.

## Atmosphere off: the sky's fog path is the dome's, scale / (2·d.y)

- With the atmosphere off the flat background still passes the haze/fog routine 0x594620, called from
  the dome's tail (return 0x594104) with the same path length as a full dome, t = scale / (2·d.y), not
  with an endless one. gdb, calypsospacebase's Render to Disk pixel (362, 190), every ray and haze call
  of its first sample (workdata/diskhaze.sh): the ray reflected off a tower at (-8.85263, 1.79247,
  29.16891), direction (0.85815, 0.34277, -0.38222), arrives with t = 14.245011 = 9.765625 / (2 x
  0.34277) and colour (0.01569, 0.12549, 0.23137), and leaves as (0.04220, 0.13907, 0.23787): the fog
  (height 3.5, density 0.02) takes 0.0325 of it. Ours passed 1e5, which for a ray starting under the
  fog's top is all fog, (0.7137, 0.4548, 0.3772); now (0.04220, 0.13907, 0.23787). Camera rays start
  above the fog here, so only reflections showed it. REBORN_OFFDOMEHAZE=<distance> sets a fixed path.
- New probe: workdata/diskhaze.sh (rays and haze calls of one disk-render pixel: context, t, the
  context's haze distance +0x68 and origin +0x70, colour before).
- calypsospacebase within 1 level 98.70 % -> 99.76 %, more than 16 off 0.279 % -> 0.007 % (passes);
  none worse; 43/54 pass.

## Specular colour channel is mixed; an away-facing bumped normal gives a plain mirror ray

- The specular colour channel (record block 384, S+0x30) with three texture slots and selector 4 or 2 is
  mixed like the diffuse and ambient channels (A + clamp(value of C)·(B - A), or by altitude). We took
  it for the diffuse colour whenever its first slot was the diffuse texture. gdb, technocity's pipe:
  at the material call (workdata/chanspec.sh, FILT near (2.87, 0.099, 0.42)) diffuse (0.8980, 0.8157,
  0.7255), specular colour (0.1961, 0.2667, 0.2784), value 0.4; in the light loop of Render to Disk
  pixel (396, 189) (workdata/disklight.sh: x 0.994970, power 0.777130, distance term 2.581731,
  intensity 3.372549, light colour (1, 0.49827, 0.10851)) the highlight is 0.059732 red, 0.040089 green.
  Bryce's pixel (0.58476400, 0.35539517, 0.28064623); ours before (0.8371, 0.4050, 0.2826), now
  (0.5848, 0.3554, 0.2806). Material::spec_mix; REBORN_NOSPECMIX keeps the first slot alone.
- The light loop's accumulation, read from 0x5e2ed3..0x5e319c: per light, sum += light colour x I x F x
  (diffuse term + specular colour x specular value x x^(255(1-e)) x light colour), F = 1/d' or 1/d'^2
  (light flag 0x80000000), d' the stack value 0x5e3136 divides by (distance + 1 here).
- A bumped shading normal that faces away from the viewer is replaced by the geometric normal after the
  light loop (ctx+0x168 = -G at the hit's return), so the reflected ray is the plain mirror ray. gdb,
  technocity pixel (18, 111) (workdata/disknorm.sh, disktex.sh): window edge of cube 37 at (0.50833424,
  0.85834951, -0.98019531), geometric normal (0, 0, 1), shading normal at return (0, 0, -1), reflected
  ray (-0.28429149, -0.17660469, -0.94233175), pixel (0.4206, 0.2399, 0.2202). Our bump there (vector
  (-0.2027, 0, 0.4488) x 8.63 on the inward normal; the bump itself agrees with workdata/bumpcomp.sh at
  the two neighbouring points Bryce sampled) turned the normal to (-0.52, 0, 0.854) and the ray went
  sideways: (0.0614, 0.0412, 0.0265); now (0.4206, 0.2399, 0.2202). REBORN_AWAYREFL keeps the old ray.
- New probes: workdata/disklight.sh (light loop of one disk-render pixel), workdata/disktex.sh (its
  texture calls: name, texture point, normal, globals).
- technocity within 1 level 98.03 % -> 99.86 %, more than 16 off 0.269 % -> 0.021 % (passes); wetdune2
  99.65 -> 99.80; none worse; 44/54 pass.

## Open: citydesertdusklanding's square light and the sun's shadow rays

- gdb ray tree, Render to Disk pixel (130, 268) (workdata/disknorm.sh): the sun's shadow ray from the
  ground under a dome at (27.00330957, 0.03135, 28.50121848) is stopped (T 0) at (32.18957532,
  3.16062876, 20.03031775), which in ours is "Square Light 5" (material flags 0x12048), a face with
  normal (0, -1, 0); the ground's colour is (0.0398, 0.2055, 0.0314). Ours lets the ray through (the
  flag-0x2008 rule from pixel (259, 312), where Bryce's ray crossed the same object at (22.552, 2.893,
  19.469) and (22.934, 3.124, 18.844) with T 1 both times) and adds the sun: (0.0597, 0.2055, 0.1830).
  The two crossings with T 1 are at different heights and the stop is at y 3.1606, so the light's body
  is probably a pyramid whose slanted sides pass shadow rays and whose flat cap stops them; ours builds
  it as a box. Not ported: the square light's real shape is not decoded. About 1300 pixels (the dark
  strips along both domes' near rims).

## A continuation that reaches the sky is a ray from its haze origin

- The haze origin (ctx+0x70) carried through flag-2 / flag-8 / volume continuations is also what the
  dome's haze and ground fog take as the ray's start (the fog reads its height, ctx+0x78), not the
  continuation's own origin. gdb, b3dboxanim's Render to Disk pixel (235, 329) (workdata/diskhaze.sh,
  disknorm.sh): the ray reflected off the water at (0.24465, -0.05680, -4.32611), direction (-0.829035,
  0.274829, 0.487001), enters the cloud sphere at (-26.228306, 8.719093, 11.224936), leaves it at
  (-43.320161, 14.385115, 21.265231), and the depth-3 continuation's dome call has +0x70 = (0.24465,
  -0.05680, -4.32611), +0x68 = 52.54882 and returns (0.77861053, 0.92951155, 1.0). Our sky from the water
  point: (0.77861, 0.92951, 1.00000); from the sphere's far side (what we used): (0.45717, 0.70533,
  0.98172). Pixel: Bryce (0.49304855, 0.63011122, 0.66394538), ours before (0.3468, 0.5312, 0.6569), now
  (0.4931, 0.6302, 0.6640). REBORN_SKYOWNORIGIN keeps the continuation's own origin.
- b3dboxanim more than 16 off 0.811 % -> 0.322 %, within 1 level 96.45 % -> 97.47 % (what is left is the
  far mountain's stale-point bump); citydesertdusklanding 97.12 -> 97.28; none worse; 44/54 pass.

## A beam light has one volume; a volume crossing is two ray levels

- A cone or sphere light whose material is a beam (flags 0x400 without 0x100) and whose flag word has
  0x200 (body in the scene) is one volume, the lit one built with the light (for a cone light the cone
  continued past its base), not that plus a second "body" volume inside it. gdb, lightcompleted's Render
  to Disk pixel (430, 97) (workdata/disktreep.sh, diskvol.sh): the camera ray enters the spotlight's cone
  at (-0.64875370, 2.96758292, 1.27326318) and leaves at (-2.63471010, 3.95409867, 2.23127513); one
  depth-1 march covers it, 29 samples 0.0833 apart; result (0.11017831, 0.11984365, 0.21580875). Ours
  marched the outer 1.75, stopped at the body's base and marched the rest one level deeper at twice the
  step: (0.1071, 0.1154, 0.2036); now (0.1102, 0.1199, 0.2158). REBORN_BEAMBODY keeps the second object.
- The ray beyond a volume entered from outside is two levels below the ray that met it (surface hit d,
  inside ray d + 1, beyond d + 2); an object standing inside the volume is met by the inside ray itself
  (d + 1). Same scene, pixel (553, 138): inside the lantern the depth-4 ray meets the cone at
  (-2.04416401, 3.36611356, 3.55528231), depth 5 crosses it, depth 6 goes on to the glass at
  (-1.84231307, 3.27250270, 3.51854434) and the depth-7 hit there returns black; pixel (0.10647862,
  0.10911171, 0.13726105), ours now (0.1065, 0.1091, 0.1373). Pixel (551, 128): the camera ray meets the
  cone first and the depth-1 inside ray meets the lantern glass; (0.19746703, 0.22748268, 0.28999653),
  ours (0.1977, 0.2278, 0.2909). REBORN_VOLDEPTH0 keeps one level.
- lightcompleted within 1 level 94.59 % -> 96.96 %; more than 16 off 0.028 % -> 0.037 % (85 -> 115
  pixels, all in the lantern, where the base was already 10..15 levels too dark and is now 15..25: e.g.
  (549, 134) reference (44, 76, 128), before (32, 65, 118), now (29, 60, 106)). Kept although that
  count is worse, on the three probed pixels above; the lantern's remaining error is the glow picked up
  by rays reflected inside it (pixel (549, 134): Bryce's glass reflection returns (0.1940, 0.2279,
  0.4248) from the sky through the cone, open). No other scene changes; 44/54 pass.

## The altitude mix's scene top excludes the beam stand-in; the stand-in is longer

- The scene bounding box that selector-2 mixes divide by takes a cone light's own cone, not our long
  stand-in for the lit cone. gdb at the material call on lightcompleted's dunes (workdata/chanspec.sh):
  at (-3.29354, 1.05553, 0.03315), (-3.30089, 1.05714, 0.06516), (-3.29729, 1.05634, 0.04915) the
  ambient colour is (0.8488, 0.7629, 0.5644), (0.8289, 0.7401, 0.5340), (0.8234, 0.7339, 0.5309) = A +
  0.057 (B - A) with our A and B (the diffuse colours there agree exactly), so (y / 4.42)^2. With the
  stand-in in the box our top was 144 and the ambient colour A alone, 3 % brighter dunes. Ours now
  (0.82339, 0.73386, 0.53093) at the third point. REBORN_BEAMTOP keeps the stand-in's top.
- The stand-in is 128x the light's cone (it was 64x), so that the march's own limit of 200 local units is
  reached before the cone ends: lightcompleted pixel (549, 134), the ray reflected off the lantern glass
  down the beam takes 511 samples (workdata/diskvol.sh, vsamples.sh). REBORN_BEAMLEN=<factor>.
- lightcompleted within 1 level 96.96 % -> 99.61 %, identical 73.1 % -> 85.9 % (passes); none worse;
  45/54 pass.

## Storm: antialiasing samples and chaotic mirror paths (open); the double-precision lane (opt-in)

- storm's remaining errors are single pixels between exact neighbours. Its pixels take their first sample
  through the centre and the seven antialiasing samples as elsewhere; workdata/diskaa.sh lists Bryce's
  antialiasing samples. Pixel (260, 195): reference red 170, ours 164; seven of the eight samples agree
  with Bryce's to 0.002, the one along (0.75434893, -0.51113086, -0.41195016) is (0.9653, 0.9901,
  1.1992) in Bryce, (0.7851, 0.8019, 0.9664) in ours for that exact direction and (0.7333, 0.7232,
  0.9361) for the same direction rounded to f32: the path mirrors off three cones up to 9.6 apart and a
  change of 1e-7 in the direction changes its colour by 5 %.
- Pixel (330, 265) (workdata/diskmat.sh, disknorm.sh): cone 150's matrix in memory, rows (0.0992107,
  0.0011248, 0), (0.0000148, -0.0013084, 0.3968660), (0.0022496, -0.1984202, -0.0006542), origin
  (4.5777327, 0.2327510, -10.5271877), is half ours row for row (the 2-unit primitive), the hit point
  agrees, Bryce's normal is (-0.860301, -0.484380, 0.158927), ours (-0.86031, -0.48437, 0.15893).
- scene::RAY64 / HIT64 carry a ray's doubles (camera ray, mirror and straight children) to primitives
  with a double placement; REBORN_LANE64 switches it on. It needs the tracked objects' matrices in
  doubles (tracking target centres included) before it can help storm; not done.

## Glass: ray weight cut-off, absorption inside solids, shadow rays' inside state by crossings

All from one ray tree, torusballet's Render to Disk pixel (440, 300) (workdata/disknorm.sh, diskw.sh,
disklight.sh with ALL=1, shadowlist.sh); the pixel is (0.68050110, 0.16752766, 0.10186758) in Bryce, was
(0.7102, 0.1712, 0.1045) in ours and is now (0.6805, 0.1675, 0.1019).

- Weight cut-off. A reflected or transmitted ray is spawned only while the mean over the three channels
  of (accumulated weight of the parent ray x the child's weight) is above 0.001 (0x5e5ecb..0x5e5ee3 and
  0x6480..0x5e6498: sum x 0.333333 [0x62c9f8] compared with 0.001 [0x62ca10]); ctx+0xd8 holds a ray's own
  weight (workdata/diskw.sh prints it). The floor hit at (-1.46601450, 0.00097656, 1.44120298), reached
  through weights (0.7454, 0.4443, 0.4823) x 0.2507 x 0.1042 x 0.2222 x (0.8935, 0.5326, 0.5782), has no
  reflected child (x 0.3137 -> mean 0.00072) and returns (1.0679, 0.3400, 0.0026); ours reflected there
  (local threshold 0.005 on the weight alone). render::RAY_W; REBORN_NOWEIGHTCUT.
- Absorption. What a ray brings back over a stretch d inside a refracting solid is multiplied by max(1 -
  u 0.02 d, 1 - u), u = 1 - e^(-2 (ior - 1)) (0x5e43ea..0x5e44df), besides the interior colour: reflected
  children of inner hits come back with 0.222184 x 0.97503 (d 1.9314) and 0.104235 x 0.97463 (d 1.9627),
  the transmitted child of the outer hit at (1.18508906, 0.15479250, 1.21072369) with its weights x
  0.97887 (d 1.6336); all three give u = 0.6463 (ior 1.52). Scene::absorb; REBORN_NOABSORB.
- Shadow rays. (a) A hit seen from inside a solid sends its shadow ray as a ray inside that solid even
  when the ray starts on the outer side of the surface: at the exit hits (1.549904, 2.199723, 1.098460),
  (0.050600, 1.514855, 1.868251), (0.643973, 1.672115, 1.479490) the lamp's ray meets nothing and returns
  T 0.330382, 0.342026, 0.341203 = direction y x cloud factor x 0.37 (= 1 - u), the sun's 0.0561, 0.0552,
  0.0560. REBORN_SHADOWOUTFREE. (b) Whether a crossing enters or leaves is counted, not measured: a
  shadow ray that starts inside a solid it is not known to be in "enters" it where it leaves and pays 1 -
  u when it then meets nothing: hit on the outside at (2.976622, 1.995509, -0.147233), lamp behind the
  glass, T 0.203214 (our exit crossing alone 0.574); at (1.185089, 0.154792, 1.210724) 0.470644 (ours
  1.33). thelight's ball lit from its centre (no crossing) still pays nothing. REBORN_SHADOWGEOMIN.
- Also in that log: lamp shadow rays that reach the sky get the cloud factor (1 - k) x direction y, as the
  sun's (floor: 0.796772 at y 0.865; a point of the second torus with k = 0: T = y = 0.744309).
- torusballet within 1 level 90.13 % -> 97.23 %, identical 78.4 % -> 93.3 %; citydesertdusklanding
  identical 79.3 % -> 88.3 %; thelight 84.4 -> 88.7; eteggs within 1 level 97.49 -> 97.96; syncrovelo
  97.67 -> 98.21; animatecamera identical 95.9 -> 99.2; none worse; 45/54 pass.

## The origin offset follows the Obj_eOrigin track

- An object's origin offset (record 0x164, the t1 of world = m2·(m1·x + t1) + t2) is animated by its own
  track, Obj_eOrigin, and the record's copy can be stale. gdb, torusballet's Render to Disk
  (workdata/diskmat.sh, pixels (273, 102) and (440, 300)): in memory Torus 1 is rows (0.8124930, 0,
  -0.0638765), (-0.0489322, -0.5238716, -0.6224060), (-0.0410590, 0.6243265, -0.5222601), origin
  (-0.1611144, 2.6300000, 0.0063235), as ours; Torus 2 (linked to Torus 1) has our rows and the origin
  (-2.8989570, 4.8278793, 2.0795568), where ours was (-2.8977294, 4.8189378, 2.0735872). Torus 2's
  Obj_eOrigin key in force is (5.203584796, 0.449386466, 6.903093192), its record holds (5.187661034,
  0.445919441, 6.889195153); parent · (L · offset + position) with the key gives (-2.8989536, 4.8278760,
  2.0795656). Applied for every placed object (not cameras); REBORN_NOORIGINTRACK keeps the record.
  examples/shapeof prints matrices with REBORN_SHOWMAT; REBORN_DUMPREC prints the placement records.
- workdata/treecmp.sh scene px py prints Bryce's ray tree for a disk-render pixel beside ours.
- torusballet within 1 level 97.23 % -> 99.66 %, identical 93.3 % -> 99.0 %, more than 16 off 0.158 % ->
  0.073 %; no other scene changes; 45/54 pass.

## Torus: grazing chords (our solver)

- Our torus intersection walks the ray looking for a sign change of the implicit function and stepped
  over chords shorter than its step. gdb, torusballet pixel (399, 477) (workdata/treecmp.sh: the whole
  tree agrees to 4 digits except the first hit; disklight.sh with ALL=1): the lamp's shadow ray from the
  floor at (4.292304, 0.001077, -2.872598), direction (-0.412252, 0.863460, 0.290664), crosses Torus 1's
  rim at (2.318907, 4.134351, -1.481227) and (2.257467, 4.263037, -1.437908), 0.149 apart, T 0.009835;
  the floor is (0.2447, 0.0752, 0.0277). Ours missed the chord: (0.6697, 0.3802, 0.0291). The walk now
  looks for a dip between two positive samples and, when it goes below zero, for the crossing before it;
  ours is (0.2447, 0.0752, 0.0277). REBORN_TORUSNOGRAZE keeps the plain walk.
- torusballet more than 16 off 0.073 % -> 0.010 %, within 1 level 99.94 % (passes); rendertut 0.043 ->
  0.023; camerascenecompleted 0.041 -> 0.011; eteggs 0.186 -> 0.167; none worse; 46/54 pass.

## A backlit transparent surface scales a lamp's light by its transparency

- As for the sun (0x5e2adc: I x S+0x60), a local light behind a transparent surface (N·L < 0) reaches it
  with its intensity times the surface's transparency. gdb light loop, thelight's Render to Disk pixel
  (361, 235) (workdata/disklight.sh; workdata/treecmp.sh shows the rest of the tree agreeing to 4
  digits): the glass ball's outer surface at (-31.648280, 40.065958, 58.283089), lamp inside (N·L =
  -0.954): after the shadow call (T 1) the intensity is 5.772549 = 6.4 x 0.90196; the highlight is
  0.99608 x 5.772549 / 1.453639 x 0.032058 red (x 0.855526, powers 0.044123, 0, 0.210056 for the exponent
  colour (0.9216, 0.5294, 0.9608)). Pixel: Bryce (0.4997, 0.3963, 0.8825), ours before (0.5135, 0.3963,
  0.9348), now (0.4997, 0.3963, 0.8825). The lightning mesh (T 0.6441) at (-31.164216, 39.720333,
  57.862718): 6.4 -> 4.122034. REBORN_LAMPBACKFULL keeps the full intensity.
- Open in thelight: the lightning mesh's diffuse colour at the material call is the texture's colour
  (CityLitsC22; Bryce's evaluator on a memory dump agrees with ours, (57, 42, 18) at the hit's texture
  point) plus about (31, 22, 9.5)/255 at the two points read (workdata/chanspec.sh: (97, 71, 31) and
  (99, 72, 31) where ours has (66, 49, 21) and (68, 50, 22)); where that comes from is not found. Our
  mesh texture point is also 0.0004 off Bryce's ((0.000481, -0.037536, -0.036649) against (0.000210,
  -0.037438, -0.037050)).
- thelight within 1 level 92.61 % -> 95.72 %, more than 16 off 0.482 % -> 0.367 %; channelmarker
  identical 81.8 % -> 87.3 %; none worse; 46/54 pass.

## The camera in doubles; camera rays start 5e-6 / hy behind the camera

- The camera's position, axes, field of view, zoom and pan are kept in the record's doubles
  (scene::CameraHi, used by Camera::ray64 where no link, path or tracking moved the camera): rounded to
  f32 they moved a ray by 1e-7, which a fine noise far away turns into another colour.
- Bryce's camera rays do not start at the camera's position but 5e-6 / hy behind it along its axis, hy =
  tan(0.4 fov) / aspect the image plane's half height at distance 1. Ray origins from gdb ray trees
  against the records (REBORN_CAMDEBUG prints them): discogateway (-5.07574724, 3.61785846,
  -16.48794284) for the position (-5.0757470946, 3.6178584631, -16.4879278700), axis (0.0099236, 0,
  0.9999508): 1.4971e-5 back; storm (-1.13235958, 5.26333231, -6.59626404) for (-1.1323493468,
  5.2633238510, -6.5962709682): 1.4976e-5; torusballet / creatingobjectscompleted (9.99998540, 3,
  -9.99998540) for (9.9999748102, 3, -9.9999748102): 1.4976e-5 (all 60 degrees at 4:3, hy 0.33392);
  thelight (fov 1.02387, hy 0.32570) 1.536e-5; technocity (640 x 384, hy 0.26714) 1.871e-5. Each is
  5.000e-6 / hy. REBORN_EYEATPOS starts the rays at the position; REBORN_CAMF32 keeps the f32 camera.
- Check: discogateway's Render to Disk pixel (434, 320) (workdata/treecmp.sh, diskaa3.sh): Bryce's centre
  ray (0.16610403, -0.10993779, 0.97996078) returns (0.077256, 0.350600, 0.348457); ours had the ray
  (0.166103929, -0.109937795, 0.979960799) from the unshifted position and returned (0.0317, 0.1236,
  0.1484); now (0.0773, 0.3506, 0.3484).
- Mean identical pixels over the 54 scenes 97.28 % -> 98.28 %. discogateway within 1 level 95.48 % ->
  98.11 %, more than 16 off 0.113 % -> 0.036 %; storm 94.43 -> 96.94; channelmarker 99.08 -> 99.93;
  kairock, lavalake, watertest, wetdune2, sulfurplanet, lighttut, materials1 identical 96..98 % ->
  99.5..99.9 %. vlx (camera inside its beam volume) 99.96 -> 99.90, the only scene that loses; kept, the
  origin being measured. 46/54 pass.

## The double-precision ray lane is on

- The lane (scene::RAY64 / HIT64: the camera ray and the rays spawned from a hit found in it carry their
  doubles; primitives with a double placement are solved from them) was opt-in while the camera was f32
  and its rays started at the record's position: then it only moved noise. With the camera in doubles
  and the measured ray origin (previous section) it is what Bryce's double ray contexts do, and it is
  now the default; REBORN_NOLANE64 switches it off.
- Full A/B over the 54 scenes: storm within 1 level 96.94 % -> 99.64 % (identical 90.33 -> 98.22),
  discogateway 98.11 -> 99.30, creatingobjectscompleted identical 98.33 -> 99.20; channelmarker,
  renderanimate, technocity, thelight, wetdune2 slightly better; no scene worse. 48/54 pass; mean
  identical 98.51 %, within 1 level 99.62 %, more than 16 off 0.067 %.

## Terrain facets: reflection test, boolean crossings in one pass, the face's side; shadow walk of 100

- The "reflected ray goes below the surface" test (0x5e5d47, R.G < 0 -> mirror in G) uses the hit facet's
  own normal where the hit has one (terrains). gdb ray tree, eteggs' Render to Disk pixel (211, 334)
  (workdata/treecmp.sh): leaving the glass terrain at (-0.61867312, 0.64289898, 2.13297089) along
  (0.22057776, -0.28149385, 0.93386651), Bryce's reflected ray is (-0.17516147, -0.95809316, -0.22666264),
  the mirror in the facet normal (0.2826, 0.4832, 0.8288); ours mirrored in the smoothed normal (0.108,
  -0.797, -0.594) to (0.287, -0.770, 0.570), behind the facet. REBORN_REFLSMOOTHG tests against the
  smoothed normal.
- Shadow rays continue through transparent surfaces while their depth is under 100 (0x5e50fc `mov eax,
  [esi+0xf0]; cmp eax,0x64` .. 0x5e5144 `jae`). gdb (workdata/disklight.sh with ALL=1, eteggs pixel (61,
  479)): the sun's ray from the sand crosses the glass terrain at depths 0..8 and at depth 9 meets an
  opaque object at (-2.77028, 0.54600, -2.38315): T 0, pixel (0.5384, 0.4813, 0.3712). Ours walked 8
  surfaces and kept the filter colour, (0.6007, 0.5375, 0.3961); now (0.5384, 0.4813, 0.3712).
  REBORN_SHADOWWALK=8 restores the short walk.
- A terrain that is a boolean member lists all its crossings of the line in one pass (Terrain::all_hits,
  Bryce's 0x5543d0), not by a stepping walk that needs 2e-4 between two crossings. New probe
  workdata/diskcsg.sh prints the terrain's hit list after 0x5543d0 (this+0x908, count +0x920, t at +0 of
  each 0xf0-byte hit). eteggs pixel (232, 334): the sun's ray from (0.300710, 0.001077, 4.157199) along
  (0.339243, 0.411588, -0.845878) crosses Terrain 1 at 1.393502 1.658769 1.923322 1.982028 1.982118
  2.040297 2.090177 2.096615 2.154330 (nine: inside from 2.154 on) and is stopped by the group's sphere
  face at t 2.4545; ours listed eight (1.98203 once) and let it pass. Pixel (354, 279): 8.678144
  8.762957 8.762976 8.765049; ours now 8.678143 8.762957 8.762975 8.765048 (crossings nearer than 5e-7
  (1 + t) are one, the shared-edge case). REBORN_CSGTERRWALK keeps the stepping walk.
- A boolean face that is a terrain's surface takes its side (front / back) from the crossing's own
  triangle, as the tracer does from ctx+0x150. gdb (workdata/disknorm.sh eteggs 530 621): crack wall at
  (-0.78380760, -0.12858997, -5.19677157), geometric normal (-0.818827, -0.289966, 0.495421), facing the
  ray, shading normal at return (-0.904027, -0.250651, 0.346278), no shadow ray, pixel (0.0353, 0.0249,
  0.0239); ours decided from the smoothed normal and lit the wall. (That pixel itself still differs:
  our crossing's triangle there has the normal (0.786, 0.295, -0.544); open.) REBORN_CSGNOFRONT: side
  from the smoothed normal.
- eteggs within 1 level 98.05 % -> 99.37 %, more than 16 off 0.166 % -> 0.025 % (passes); no scene
  worse. 49/54 pass; mean identical 98.54 %, within 1 level 99.65 %, more than 16 off 0.064 %.

## Every keyed track has a time map

- After the last key's value each keyed track carries the time map already known from Obj_ePathT (count
  at +8, 28-byte (x f32, y f32, word) points from +44; evaluation br3::time_map, Bryce's 0x51bf70): the
  keys are bracketed at t' = map((t - t0) / length) x length + t0. The default map, (0, 0) (1, 1), is the
  identity, which is why two-point tracks were right without it.
- gdb, syncrovelo (workdata/diskmat.sh, which now also prints the hit member's matrix, MEMBERMAT, from
  ctx+0x8c): the blob group's matrix (object +0x388) has the rows (0.4476453, 0.8941538, 0.0101290)
  (-0.8941488, 0.4474514, 0.0168870) (0.0105674, -0.0166162, 0.9998061); Sphere 1's, (0.6799732,
  1.3582197, 0.0153859) (-1.3583003, 0.6798731, 0.0123974) (0.0027292, -0.0125501, 0.9872665), origin
  (-0.0774993, 7.5882208, -0.8305158). The group's Obj_eOrient track has keys at 0 and 13.090825 (spin
  2) and the map (0, 0) (0.208455, 0.076028) (0.763200, 0.873671) (1, 1); the document's time is 13. The
  slerp (0x514c90) at the linear fraction 0.993062 is 0.045 off the rows; the fraction that reproduces
  them to 3e-6 is 0.997548; the map at 0.993062 gives 0.9975476. Ours now places Sphere 1 with the rows
  (0.6799737, 1.3582194, 0.0153862) .. and origin (-0.0774993, 7.5882206, -0.8305158).
- REBORN_NOTIMEMAP brackets at t itself. REBORN_ORIENTDEBUG with REBORN_ORIENTHEX dumps an orientation
  track's words.
- syncrovelo identical 97.55 % -> 99.97 %, within 1 level 98.21 -> 99.99, none more than 16 off (passes).
  No other scene moves. 50/54 pass; mean identical 98.58 %, within 1 level 99.68 %, more than 16 off
  0.059 %.

## The shifted-point state a Render to Disk starts with comes from the nano preview

- When Bryce's own on-screen render after loading is done, it redraws the nano preview, and that render
  is the last to write the texture evaluator's shared shifted points (0x6374b8 / 0x6374d0 / 0x6374e8).
  The nano preview (driver 0x5eb900, recursion 0x5ed4a0, decoded statically in
  docs/re-notes/nano-preview.md with the model workdata/notes/finalstage/nano_preview_reference.py) is
  the adaptive renderer's scheme: 4 x 4 cells in raster order, corners TL TR BR BL traced where the
  pixel has no value yet (corners beyond the last row / column every time), test 0x5d9920 with 20,
  split TL TR BR BL or fill by interpolation; pixel centres; its render context has ray depth limit 3.
- gdb, b3dboxanim (new probes workdata/nanowrites.sh, nanoprev.sh, nanowait.sh, nlsum.sh, diskseed.sh):
  1104 preview rays at load (no 0x5a5970 call), the on-screen render (71556 calls), then 4229 preview
  rays on a lattice of 80 x 60 pixel centres over the main view's field (first at (-0.9935, 0.7424) of
  the half-width-1 image plane, 0.1006 per 4 pixels, corners out to column 80 and row 60). The last
  0x5a5970 call, at preview ray 4226, has the base point (2.596440245, -0.038087599, -1.192570584); the
  Render to Disk then starts with (2.600557245, -0.034304592, -1.188485413) (2.599512973, -0.033182458,
  -1.188483760) (2.599603586, -0.034662608, -1.187667851).
- Ported: Scene::adaptive_walk (the cell walk, also used for the on-screen render of files with render
  flag 0x4000) and Scene::stale_seed, which now takes the 80 x (80 h / w) preview's last write first.
  Ours gives (2.6005573, -0.0343046, -1.1884853) (2.5995130, -0.0331825, -1.1884837) (2.5996036,
  -0.0346626, -1.1876678). The preview height for other aspects is inferred. REBORN_NONANOSEED skips
  the preview, REBORN_NOADAPTSEED the adaptive on-screen walk; REBORN_STALESEED="nine numbers" forces a
  state and REBORN_STALEFIND="x y z" lists the on-screen writers nearest a point (diagnostics).
- b3dboxanim (its far mountain's bump reads that state): within 1 level 97.57 % -> 99.93 %, more than 16
  off 0.314 % -> 0.005 % (passes).

## Shadow rays and surface materials with flag 0x2000

- 0x5e4e7b `test ah,0x20` .. 0x5e4eac: a shadow ray that meets a surface whose material has flag 0x2000
  passes it unchanged (-> 0x5e514a) unless the object's inside parity (vfunc +0x168) is 1 and the ray's
  parent (ctx+0xc8) is not a shadow ray: the first surface met by the shadow ray of a point that lies
  inside the object is treated like any other surface (its transparency). Flag 8 does not enter (the
  earlier "0x2000 and 8" rule was a fit to one pixel).
- gdb ray trees on citydesertdusklanding: pixel (259, 312), the sun's ray crosses the pad (Square Light
  5, flags 0x12048) at (22.552, 2.893, 19.469) and (22.934, 3.124, 18.844) with T 1; pixel (130, 268),
  ground seen through the dome's glass (a member of the pad's group): the ray from (27.00330957,
  0.03135, 28.50121848) is stopped (T 0) at the pad's top, (32.18957532, 3.16062876, 20.03031775),
  which is where ours meets the pad too; so the square light's body is the box we build, and the open
  "pyramid" guess of the earlier section is withdrawn.
- Ported as Scene::shadow_passes (inside: the walk started with ENTERED in the hit object or its
  boolean group). REBORN_SHADOW2008 restores the old rule, REBORN_SHADOW2000 blocks always.
- citydesertdusklanding within 1 level 97.54 % -> 98.17 %, more than 16 off 0.724 % -> 0.382 %;
  calypsospacebase (flag 0x12040) unchanged; no scene worse. 51/54 pass; mean identical 98.65 %, within
  1 level 99.74 %, more than 16 off 0.047 %.

## Cylinder surface parameters; the refraction ratio inside other media

- A cylinder's parametric (u, v): its caps have none, (0, 0), like the cone's base, and the side's u is
  atan2(z, x) / 2 pi wrapped (the cone's), not the old azimuth. gdb texture calls (workdata/disktex.sh
  citydesertdusklanding 244 276), Cylinder 14 (picture "TechnoStruct" on its ambience channel): the end
  cap hit (21.157227, 0.339921, 25.535685), normal (1, 0, 0), is looked up at (0, 0) (ours (0.1204, 0));
  side hits at (0.574417, 0.039666), (0.749712, 0.079753), (0.925006, 0.199173), (0.100301, 0.318592),
  which ours now gives to 6 decimals (before: 0.75 minus those u). REBORN_CYLCAPUV, REBORN_OLDCYLUV.
- The transmitted direction's ratio (0x5e5ffc..) is n(current medium) / n(next medium). Entering an
  object from inside another transparent solid takes that solid's index: gdb ray tree, pixel (282,
  268): a ray reflected inside the dome (ior 1.02) crosses the tube (ior 1.02) at (17.35209917,
  1.14066124, 25.11242845) and (17.21597414, 0.93300627, 24.82071399) unbent, (-0.35534645,
  -0.54207119, -0.76150359). Leaving, the current medium is the surface the ray got in by when that was
  a flag-0x2000 continuation (pixel (264, 300): the pad's continuation leaves the dome at (17.21056654,
  1.18595275, 27.82870311) unbent, (0.65672617, -0.45333202, -0.60266145)), and the next medium is the
  transparent solid holding the point (Scene::enclosing_ior), else air. Switches: REBORN_ENTERAIR,
  REBORN_LEAVEAIR, REBORN_AIRMEDIUM (both), REBORN_LEAVENOENCL, REBORN_LEAVEANYMEDIUM (any entered
  solid as the current medium when leaving: thelight within 1 level 95.75 -> 95.73, not proven, off).
- citydesertdusklanding within 1 level 98.17 % -> 99.25 %, more than 16 off 0.382 % -> 0.041 % (passes);
  no scene worse. 52/54 pass; mean identical 98.66 %, within 1 level 99.76 %, more than 16 off 0.041 %.

## Open: thelight, light paths inside the glass ball (opt-in pieces)

- Refraction ratio from a per-ray media list (render::MEDIA: a transmitted or straight-continuation child
  that enters X pushes X, one that leaves X removes it; seeded with the objects holding the camera),
  REBORN_MEDIA. gdb ray tree, thelight pixel (250, 329) (workdata/treecmp.sh): the camera ray crosses the
  lightning mesh (ior 1.01), bending to (0.49983399, -0.04725755, -0.86483103), and goes on unbent into
  and out of the glass ball (ior 1.01); a ray reflected inside the ball leaves it at (-31.73897632,
  40.36697082, 58.14068405) unbent, (-0.29404561, -0.19721060, 0.93522466): still in the mesh's medium.
  With the list those nodes are Bryce's, but thelight as a whole goes 95.75 -> 95.73 % within 1 level, so
  it stays opt-in.
- The same pixel shows two more differences not yet understood: (1) the lamp's shadow ray from the ball's
  inner face at (-31.738976, 40.366971, 58.140684) (reached by a ray reflected twice inside) comes back
  with T 1 and filter (1, 1, 1), while from (-31.297985, 40.662735, 56.738091) (reached by one reflection)
  it carries the ball's interior colour once (filter (0.812, 0.867, 0.825) after two mesh crossings, T
  0.41482278 = 0.64406693^2); (2) at (-31.297985, ..) Bryce adds the reflected child without the interior
  filter (node (1.3775, 0.6823, 1.3891) = local (0.1178, 0, 0.2228) + 0.343317 x (2.7446, 1.1182, 2.6491) +
  (0.880445, 0.825393, 0.700577) x sky (0.3605, 0.3615, 0.3667)). A rule "no inside cost when a lamp ray
  reaches the lamp with something behind it" (REBORN_LAMPREACHFREE) fits (1) but takes thelight to 79.9 %.
  Diagnostics added: tracepx's REBORN_PROBEALL prints transmit[d] lines (eta, normals, directions).

## Sample mode 5: a 4 x 4 grid jittered by msvcrt rand(); tracks with a time-map tail

- Document sample word 2 (statue) is the render context's sample mode 5 (0x5d8dfe..0x5d8eb8): 16 samples,
  m = 4, sample i at dx = (i % 4 + 0.5) / 4 + (-0.125 + 0.25 r1 / 32767) / 4, dy = (i / 4 + 0.5) / 4 + (-0.125
  + 0.25 r2 / 32767) / 4, r1 then r2 from rand() ([0x63cba4], msvcrt: s = s * 214013 + 2531011, out = (s >>
  16) & 0x7fff); each sample clamped to 0..1 in f32, summed, times 255 / 16, truncated (0x5d546c..0x5d54bb).
- gdb (new probes workdata/diskrand.sh, diskcam16.sh): the x-jitter draws of statue's first five pixels,
  9347 32679 1743 .. 32088, are every other output of the generator from the state 0x2483bac0 (72 of 72);
  that state is 1382400 = 240 x 180 x 16 x 2 calls from seed 1: the on-screen render Bryce makes at the
  file's saved size (240 x 180, same sample mode) right after loading; nothing else draws. Pixel (24, 0)'s
  offsets (dy 0.150989372, dx 0.141757523), (0.115782456, 0.378344638) .. equal ours. Ported as
  Scene::jitter_pixel (Scene::jitter_grid from Composite::sample_word() == 2): pixel (x, y) starts after
  (screen w x h + y W + x) x 32 calls. REBORN_NOJITTERGRID traces the centre once as before.
- The same probe's camera rays at those offsets, (-0.890235812, -0.440725865, -0.115069157) at pixel 24 and
  (-0.693437848, -0.443750098, 0.567652888) at pixel 600, are ours with the field of view 1.0471975 (the
  perspective camera's Cam_eFOV track at t = 10, its last key) to 2e-7; the record holds 1.046152, which
  made the picture 0.11 % too narrow. The track (big-endian, 3 keys 52 bytes apart) has a time map after its
  last key, so its length does not split into equal keys and track_key0 gave up; it now falls back to key
  0's first double and lets the key-layout search find the stride (REBORN_NOTRACKTAIL: unread as before).
- statue within 1 level 95.34 % -> 98.63 %, more than 16 off 1.542 % -> 0.010 %; no other scene moves.
  mean identical 98.79 %, within 1 level 99.82 %, more than 16 off 0.012 %; 52/54 pass.
- The reference pictures were rendered with no rand() call before the Render to Disk: examples/randfit
  (sample-mode-5 pixels under every count of earlier calls, multiples of 32 from 0 to 1382400) keeps only 0
  after 31 of statue's pixels; in the gdb-attached run above Bryce's own on-screen render had completed
  first (the reference worker presses Escape 30 s after launch). Default 0; REBORN_RANDBEFORE=n sets the
  count. statue identical 99.97 %, within 1 level 99.98 %, nothing more than 16 off: passes; 53/54.
- Probe diskcam16.sh also prints each sample's returned colour (SAMPLECOL, at 0x5d5372: esp+0x2a4); statue
  pixel (207, 1)'s 16 colours equal ours to 7 digits.

## Mesh faces flagged 3 are flat; meshes inside a transparent solid

- Face record words 15..17 (one per corner, after the face's own normal at +36) are 3 in thelight's
  lightning and dockworld4's mesh and 0 elsewhere (examples/shapeof with REBORN_MESHHDR prints them). gdb
  (workdata/disknorm.sh thelight 170 233): the lightning's hits at (-30.34525035, 40.12362323,
  57.90019793) and (-30.34498133, 40.12365469, 57.89981132) are shaded with exactly the triangle's normal
  (ctx+0x168 = -/+ ctx+0x150: (0.629602, 0.766161, -0.128834), (-0.078223, -0.580473, 0.810514)); our
  interpolated vertex normal (-0.254, -0.483, 0.838) gave the lamp N·L 0.399 against Bryce's 0.235.
  Such faces now take the flat normal (mesh::Tri::flat). REBORN_MESHSMOOTH3 keeps the vertex normals.
- A mesh (an open sheet) inside a transparent solid: (1) its shadow rays start inside that solid when the
  incoming ray's inside object does not say otherwise (same pixel, the lightning hit at (-30.344981,
  40.123655, 57.899811) reached by another lightning hit's continuation: the lamp's shadow call returns
  T 0.631314 = 0.644068 x 0.98018 and the ball's interior colour as filter); (2) its weighted transmitted
  child passes that solid's interior filter and absorption unless the incoming ray already travels in
  the solid (that hit adds its child with (0.5097, 0.5582, 0.5259) = T x transparent colour x the ball's
  interior; the first lightning hit, reached through the ball's surface, with T x transparent colour
  alone). Scene::enclosing_solid; REBORN_MESHNOENCL leaves both out.
- thelight within 1 level 95.75 % -> 96.93 %, more than 16 off 0.365 % -> 0.131 %; no other scene moves.
  53/54; mean within 1 level 99.87 %, more than 16 off 0.008 %.
- A lamp's shadow ray from a mesh inside a transparent solid that reaches the lamp without crossing anything
  pays nothing for the stretch (it pays at the transparent surfaces it crosses). gdb light loop, thelight
  pixel (335, 173): the lightning hit at (-31.202135, 39.681551, 57.857699) gets the lamp with T 1 and
  filter (1, 1, 1) (I 6.4 -> 4.122034, the backlit transparency only); from (-31.193253, 39.637046,
  57.854048) the ray crosses the lightning 0.038 on: T 0.644058 and the ball's interior as filter.
  REBORN_MESHREACHPAY charges it. thelight within 1 level 96.93 -> 96.96 %, more than 16 off 0.131 ->
  0.128 %.
- Open (REBORN_MESHOPEN, off): crossing a mesh leaves the shadow ray's inside object as it is. From the
  ball's inner face at (-31.091910, 39.129231, 57.812392) (same pixel) Bryce's lamp ray crosses the
  lightning twice: T 0.406526 = 0.644068^2 x 0.98, filter 0.69697 = the lightning's 0.97210^2 x the
  ball's interior 0.859^2 (paid at both crossings). With meshes open ours pays a third time on reaching
  the lamp; thelight 97.14 % / 0.158 %.

## Meshes intersected in doubles, faces by their stored plane

- New probe workdata/diskwray.sh scene dx dy dz row: the weighted ray tree (with each hit's member and
  geometric normal) of the camera ray with that direction, antialiasing samples included (it waits for
  pixel (639, row) first). thelight pixel (267, 253), antialiasing sample (0.75, 0.25) along
  (0.48614771, 0.04522054, -0.87270585): Bryce (1.485849, 1.021985, 1.305332), ours (0.6797, 0.6046,
  0.9183). Bryce's ray from the inner sphere at (-30.86539866, 40.01360613, 57.75781277) meets the
  lightning (member 0x2496dd8, geometric normal (0.953202, 0.135209, -0.270416)) at (-30.61471076,
  40.04167641, 57.73007951), within 3e-5 of the edge two of its faces share; ours, in single precision,
  passed between them (examples/meshnear lists the faces near a point and tests a ray against them).
- Ported: meshes keep the record's double vertices (MeshShape::verts64) and the object's double placement
  (Xform::hi, now also for meshes, factor 1), and are always intersected in doubles
  (MeshShape::intersect64); each face by the plane through its first corner with the stored face normal
  (record face +36, three doubles) and barycentric coordinates in the coordinate plane that drops the
  normal's largest axis, accepted from -1e-8 to 1.00000001 (0x5b9510 -> 0x5ba1b5..0x5ba611, constants
  0x62c038 / 0x62c040). The ray now meets the lightning at (-30.614712, 40.041676, 57.730080).
  REBORN_MESH32 keeps single precision, REBORN_MESHMT the corners' plane.
- thelight within 1 level 96.96 -> 96.97 %, more than 16 off 0.128 -> 0.125 %; the other mesh scenes
  (skeletondream, duck, asteroidcloud, dockworld4, sulfurplanet, statue) unchanged within 0.01.

## Open: a second lamp-sized term at some lightning hits (thelight)

- thelight pixel (411, 179), the lightning hit (-31.57732834, 40.46869205, 57.33094612) reached by another
  lightning hit's continuation (workdata/diskw.sh, disklight.sh): Bryce's colour before the weighted
  transmission is (1.33517265, 0.35390827, 1.11532426); its light loop gives the lamp T 0.631314, light
  colour (0.84803, 0.87655, 0.84702), N·L 0.908 and the diffuse sum (0.238650, 0.174535, 0.074801), the
  ambient colour is (0.867, 0, 0.969). That leaves (0.2295, 0.1794, 0.0715) more, about the lamp's diffuse
  again; ours has ambient + one lamp term, (1.101, 0.176, 1.047). The child is added through the ball's
  interior as ours (0.4978 x 0.5097). At the hit of pixel (170, 233) (N·L 0.235) there is no such extra
  term. Not explained yet.

## Object-space textures on meshes use the record's box

- A mesh record stores its bounding box (doubles at 0x294: min x y z, then max x y z); Bryce's object-space
  texture mapping (mode 0) normalises by that box, not by the vertices'. gdb texture calls
  (workdata/disktex.sh thelight 411 179): the lightning's CityLitsC22 is evaluated at (0.047179326,
  0.035701253, -0.007015245) and (0.047195952, 0.035736178, -0.006784894); ours were 1.0200 times those,
  the vertex box being (+-1.9607843, +-1.5996276, +-1.7179534) against the record's (+-2, +-1.6316202,
  +-1.7523125). Now (0.047179480, 0.035700984, -0.007015094) and (0.047196088, 0.035735741,
  -0.006784570). This was the open "lightning diffuse colour + (31, 22, 9.5)/255" (the texture's steep
  colour ramp at a 2 % shifted point) and the "second lamp-sized term" of the section above.
  MeshShape::rec_bounds; REBORN_MESHVERTBOX keeps the vertices' box.
- thelight within 1 level 96.97 % -> 98.09 %, more than 16 off 0.125 % -> 0.033 %; the other mesh scenes
  (skeletondream, duck, asteroidcloud, dockworld4, sulfurplanet, statue) unchanged.

## A shadow ray leaving an object returns to the medium outside it

- The shadow walk keeps the media it left behind (render::shadow_inside_stack): entering a closed object
  (meshes included) remembers the previous inside object, leaving it returns there (Bryce's walk outward,
  0x5e7890; docs/re-notes/shadow-inside.md). gdb light loop, thelight pixel (335, 173): from the glass ball's
  inner face at (-31.091910, 39.129231, 57.812392) the lamp's ray crosses the lightning twice (T 0.644068
  each) and comes back with T 0.406526 = 0.644068^2 x 0.98 and filter 0.69697 = the lightning's 0.97210^2 x
  the ball's interior 0.859^2: the ball is paid at the first crossing and again on reaching the lamp, the
  stretch between the crossings lying in the lightning (ior 1, white filter: free). Ours left the inside
  state empty after the second crossing. REBORN_SHADOWNOSTACK keeps the single inside object.
- thelight within 1 level 98.09 % -> 98.996 %, more than 16 off 0.033 % -> 0.030 %; torusballet identical
  99.32 -> 99.60 %; citydesertdusklanding slightly better; none worse. 53/54.

## Child rays of mesh hits start at the hit

- Bryce's child contexts start at the hit point with the minimum distance 1e-4. Ours start a little along
  the direction where single precision cannot hold the hit point (child_off); meshes are now solved in
  doubles, so children of a mesh hit start at the hit (render::child_off with LANE_MESH, saved and restored
  around each trace). gdb ray tree, thelight pixel (357, 346) (workdata/treecmp.sh): the lightning's
  continuation from (-30.88994718, 39.80166357, 56.84196324) meets the lightning again 1.57e-4 on, at
  (-30.88991117, 39.80181164, 56.84200269); ours, started 1.14e-4 along, missed it and the tree lost a
  level. REBORN_LANEOFF keeps the offset (lane_off: the same for the double lane's start; for every
  primitive's children it made thelight 0.16 points worse, so meshes only).
- thelight within 1 level 99.00 % -> 99.15 %, more than 16 off 0.030 % -> 0.025 % (passes); no other scene
  moves. 54/54 pass; mean identical 98.92 %, within 1 level 99.91 %, more than 16 off 0.006 %.

## Tracks, materials, lights and pictures as written (2026-12-23)

Checked by comparing files saved by the original with ours, record for record.

### Who owns a track

A record names each of its tracks by pointer; every one of the 11401 tracks of the 87 sample scenes
is named by exactly one record. Where a track stands in the file says nothing.
(REBORN_TRACKS_BYPLACE: by place, as before.)

| Record | Byte: track |
| --- | --- |
| Objects, lights, groups, paths, camera | 488 PathT, 492 Position, 496 Orient, 500 Scale, 504 Shear, 508 Origin |
| Camera | 780 CraOrient, 784 Bank, 788 FOV, 792 PanX, 796 PanY, 800 ZoomX, 804 ZoomY |
| Lights | 688 Light_C, 692 Light_Int; cone 844 ConL_eFallOff; square 844 PyrL_eFallOffX, 848 ..Y; parallel 844 CubeL_eFalloffX, 848 ..Y |
| Heightfield | 752 GradShift, 756 HFMem, 760 gradient, 764 ClipMin, 768 ClipMax |
| Torus | 660 minor, 664 major |
| Material | 900 + 4n, 18 of them |
| Texture | 356 Mapping, 360 scale, 364 offset, 368 rotation |
| Sky | 508 + 4n, 43 of them |
| Sun | 884 DiscClr, 888 HaloClr, 892 SunVctr |

A track: 192 bytes of head (word 8 the number of keys, word 16 the length of the time map at the end,
word 20 the play mode: 0 once, 1 circular, 2 pendulum, 3 repeat; the first key's time an f64 at 148),
then the first value, then for each further key 44 bytes (its time an f64) and its value. Position and
Origin take 48 bytes, Orient 36, Scale and Shear 24. The time map: words 1, 0, the number of points at
8, and from 44 on 28 bytes a point (x and y f32, a word, 2 = curved).

### Terrains

A terrain's own tracks (pointers in the table above) hold, after the head of 192 bytes:

- **HF_eHFMem**, the heights: per key four words in the track's byte order (bytes of the grid, 0, 0, the grid's
  side), then the grid as unsigned 16-bit numbers that are always big-endian (real/uj4). Keys of one track can
  have grids of different sizes, so this is the one track whose keys are not all as long. Head word 156 is 0.
  Between keys the heights are mixed point by point (0x515b40).
- **HF_eClipMin, HF_eClipMax**: f64. **HF_eGradShift**: i32.
- **HF_eGradient**: 16 bytes (00 04 00 00, then zeros) and 256 colours of 4 bytes, ff R G B, lowest height first.
  A terrain with one takes its diffuse colour from it, by height (0x558600, 0x5e4860), unless the material has a
  texture there. The colours and their shift are kept only in these tracks. No sample scene has one.

Sample scenes with height keys: eteggs and etw (Terrain 2), lavalake (Terrain 5), brycetitleart (Terrain 1).

### Lights

Colour f32 x 3 at 644, intensity f64 at 656. Softness: cone f64 at 836; square and parallel f32 at 836
and 840. The class C3dCubeLight is the **parallel** light and C3dPyrLightType the square spotlight.
Word 0x110: 0x100 on, 0x200 body seen, 0x400 no falloff, 0x800 no shadows, 0x1000 volume seen, 0x2000
infinite, 0x80000000 squared falloff. Word 0x10c of new ones: 0x08000040 radial, 0x14000040 the others.

### Materials and textures

Word 0x10c the flags. Six colour channels from 272, 56 bytes apart: three (tag, pointer) pairs, the
selector at 24, the colour at 28. Seven value channels from 552, 40 bytes apart, the value at 28.
Selector: 0 none, 0x10000000 to 0x80000000 one tray, 2 A and B, 4 A, B and C; with 0 and a texture in the
first slot it is still used (0x562331). Then density 860, volume colour 872, refraction 884, quality 896.

### Pictures

CPictTexture is a texture record with words 1 at 0, 4, 0x108 and 0x1f4 and the picture's pointer at
0x1f8. C3dCImage holds "rle2", 60 zero bytes and four planes: alpha, red, green less red, blue less
red. In each a byte n under 0x80 repeats the next byte n times (3 to 126), 0x80 + n is followed by n
bytes as they are (up to 125). The block after it is the size: "imgeiv32", then big-endian words 4,
width, 4 x width, height, four zeros, width, height, eight zeros. Our writer gives the same bytes for
every one of the 17 different pictures in the sample scenes.

### Texture libraries

A .brt file holds for each preset a C3dTexture, a txtprevcimage (its 96 x 96 picture) and a
txtpresetdesc, all three under one pointer.

### Block tables and preset files

- A block table has 128 entries or a multiple of it (its size word over 12): Boolean Objects.obp's
  second has 256, Paths.obp's third 640, Tutorial.obp's only one 768. br3write.rs read 128 of each and
  lost its place after such a table. REBORN_WRITER_TABLE128.
- An object list entry is four words: class, base class, the member's address, and the address of the
  list of what hangs on it, or 0. The last one counts: addresses are used again by other presets.

### Addresses are told apart by the field they stand in

- Records name each other by the address they had in memory. Preset files are put together from many
  runs of the program, so the same address stands for several things there: in Rocks&Trees.obp 485 of
  the 2444 material tracks named by a material have an address that another material holds in
  another field. A pointer means the record of the one class its field is for (`br3::belongs`): object
  tracks at 488 to 508, material tracks at 900 to 972, texture tracks at 356 to 368, a picture's image at
  0x1f8, an object's material at 0x118. Within one class every address is its own in all shipped
  files. Before, the rock preset "Rock" wore another preset's picture. REBORN_ADDRESS_ALONE.
- An object's material is the one at its 0x118. The one written just before it is the same for all 2268
  objects of the sample scenes, but not in preset files (Boolean Lesson #1). REBORN_MAT_BYPLACE.

## Written for the original to read (2026-12-24)

Our saves were opened in the original, and its own saves of the same edits compared word by word.

* **Head of a placement track** (Obj_ePosition, eOrient, eScale, eShear, eOrigin; 192 bytes before the first key):
  word 1 is 1 in new ones, word 2 the number of keys, word 4 the length in bytes of the time map after the keys, word 5
  the play mode, and the word at 156 is 2. Word 4 is 0 or exactly that length in all 6049 placement tracks of the 87
  scenes. With 0x9c there and no map the original does not open the file (real/gzb, gze); such heads had been copied
  from another object's track. REBORN_TRACK_HEADS: as before.
* **Obj_eShear** holds (h0, h1, h2) of rows = diag(S) [[1, 0, 0], [h0, 1, 0], [h1, h2, 1]] R. duck grouped, turned
  about two axes and sized in World space: turn (0, 0, 0.1668), size (1.0228, 1.2710, 1), shear (-0.1327, 0, 0)
  (real/gsk2; ours the same to seven digits).
* **A height field's first matrix** (0x11c) is 1/side, 1/65535, 1/side. With the unit matrix there the terrain is not
  to be seen in the original. REBORN_TERRAIN_KEYM1.
* **The document's camera** is the first one named "perspective" when there are several. REBORN_CAM_LAST. The star
  before its name marks a camera with keys; view memories can have it too and may come before it (kairock's
  "*dot1" and "*dot2", thelight's "*dot3").
* **What hangs on a path** has its place in the record counted from the path's second matrix alone (0x17c, 0x1c4), as
  with any parent: statue's camera at (7.45192, 2.58978, 1.60398) and the path at (-1.02450, 8.06357, -4.03237) make
  the opened view's (6.42742, 10.65338, -2.42838). Reading and saving went by both of the path's matrices, so that
  bouncingbal's ball, moved and saved by us, stood 0.63 units off in the original. REBORN_PATHPARENT_WHOLE.
* **The horizon line** of the wireframe goes by the focal length with the zoom in it (sulfurplanet row 375,
  channelmarker row 85).
