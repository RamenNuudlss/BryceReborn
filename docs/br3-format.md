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
Grid row/column orientation is **likely** z-rows, x-columns; this needs checking against real Bryce renders.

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
