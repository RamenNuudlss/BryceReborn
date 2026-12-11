# Materials Lab preview (in progress)

Real Bryce, oldcanyon, terrain 5 selected, Materials Lab opened (Ctrl+M) under gdb
(`$TEMP/ui/real/labprobe*.sh`):

* The preview is the nano renderer: 0x5eb900 is called once from 0x50011a (the lab's render
  routine at 0x4fff80, `this` = lab + 8), with 6672 calls of the recursive cell 0x5ed4a0 and
  62 305 ray builds 0x5e3ce0. See nano-preview.md for the context layout.
* Camera block (N+0x10): rows (0.70711, 0, 0.70711), (0, 1, 0), (-0.70711, 0, 0.70711), so it is
  level and looks along (-0.70711, 0, 0.70711). Ray origin N+0xe0 = (3.2500079, 1.25, -3.2500079),
  toward the origin at the eye's height. Image-plane base N+0xf8 gives a plane 1.123e-5 ahead
  with a half-size of 5e-6, i.e. a 48.0° field across 96 px (sx = sy = 1.0417e-7).
* The lab's own world (lab+4, vtable 0x621148) holds a C3dSphere (scale 1.25, centred at
  y 1.26, box (-1.25, 0.01, -1.25)..(1.25, 2.51, 1.25)), a C3dPlane, a C3dSunLight, a
  C3dBaseCamera, a C3dBaseSky (lab+0x1118, vtable 0x62abd8) and C3dTexture objects. Class names
  come from each vtable's name getter (`$TEMP/ui/vtname.py`).
* For a selected terrain the real preview shows the terrain large (past the frame edges, peak at
  the horizon), lit bright from the camera side, with a white haze band at the horizon. Fitting
  the selection to the sphere's 2.5 box, or to 8..16 units, under the dumped camera does not
  match (preview error 33..47). Which object the lab renders for Current Selection, and its
  transform, sun and sky, are still to be read.

## Next

* Find the selection copy in the lab world (walk the world's object list from lab+4) and dump
  its matrix; dump the C3dSunLight direction and the sky's colours.
* In-memory objects do not match their .br3 records at a fixed offset (sky: 21 doubles agree
  at -72 bytes, 19 at +336), so the records cannot simply be re-read from memory.

## Used by the Materials library preview

The Materials library's big preview (objlib.rs `preview_scene`, Materials kind) now uses this
world: a sphere of radius 1.25 centred at y 1.26, the camera at (3.25, 1.25, -3.25) looking
level at the y axis with a 48° field, and the sky's sun direction (0.707, 0.707, 0) from
+0x348, with a white sun (the real preview's floor is neutral grey 151). Against the real
library capture the preview error drops from 11.38 (fitted view) to 11.28, and the sphere's
size, place and shadow line up. Still different: the real sky has a white band at the
horizon and its shadow is lighter (51..63 vs our 32). REBORN_OBJLIB_OLDPREV restores the
fitted view.

Lab world values read from the dump (labp/labdump.bin; class names via vtname.py):

* The lab's C3dSunLight (0x23333b0) has colour floats (1, 1, 1) at +0x1f0, the same as the
  scene's own sun object: the white sun used above is read, not fitted.
* The lab's C3dBaseSky (0x233f0a0), next to the scene's sky (0x16c7ab0, oldcanyon):
  floats +0x170..0x178 are (0.8, 0.8, 0.8) in the lab and (0.294, 0.580, 0.922) in the scene
  (the sky colour). +0x1e0..0x1ec, +0x228..0x230, +0x240..0x248 and +0x360..0x368 are all 1 in
  the lab, against coloured triples in the scene. Doubles: +0x198 0.5 (scene 0.7), +0x1a8 0.25
  (0.1), +0x208 0.1 (0.31), +0x238 0.4 (0.9). Mapping these slots to record fields (haze,
  ambient, fog) is still to do. A grey sky with a white haze colour fits the white horizon band.
* Slot names, by pairing the scene sky's memory doubles with oldcanyon's sky record
  (`skyf64.exe`; the memory-to-record offset is +0x58 near the start, +0x70 by 0x238 and -0x48
  from 0x2c8): mem 0x168 = Sky_eSkyLevel (272; lab 36.13, scene 73.63), 0x198 = Sky_eCover (320;
  lab 0.5, scene 0.7), 0x1a8 = Sky_eFrequency (336; lab 0.25, scene 0.1), 0x238 =
  Sky_eHazeAmount (456; lab 0.4, scene 0.9), 0x300 = record 840 (lab 0, scene 35). 0x208 (lab
  0.1, scene 0.31) pairs with the scene's Sky_eShadowInt value (416, 0.31). So the lab sky has
  haze 0.4 with white colours: the source to port for the white horizon band.
* Colour triples, matched the same way (oldcanyon's raw record via `rawrec.exe`): flags (268)
  at +0x160 = 0x3e000083 (mode 3, Soft, no cloud bit, sun not linked); sky colour (280) +0x170
  0.8 grey; cirrus (292) +0x17c white; base colour (368) +0x1d8 (0.2, 0.2, 1.0); horizon (380)
  +0x1e4, ambient (424) +0x210, haze colour (444) +0x228 and fog colour (464) +0x240 white;
  ambient intensity (436, f64) +0x220 = 1.0. Sun sizes / halo / tint at +0x280..0x2b0 equal the
  record defaults (1, 4, 1, 5, 2.5; 1, 1).

### Ported: lab sky, floor and sun

`MatLab::lab_sky` builds the exact Bryce dome from those values. `MatLab::lab_floor` is the lab
plane's material (C3dBaseMaterial 0x23145e8 at the plane's +0x88c): colour blocks 0x2c apart
from +0x178 in record order (diffuse colour 0.499, ambient colour white, …), values 0x1c apart
from +0x254 (diffusion 1.0, ambience 0.1965). The sun is white at the set-up's intensity 287/255.
Check: the real library preview's lit floor 151 = (0.499 · 1.1255 · cos 45° + 0.1965) · 255 and its
shadow 51 = 0.1965 · 255 + 1; both now match to the unit, and the sky pixel (25, 67, 198) is
exact. Preview error: lab Current Selection (oldcanyon) 14.80 -> 2.85; Materials library
11.28 -> 8.11. The library's empty preview ball then takes the same default material (the only
C3dBaseMaterial in the lab's object list): every sampled sphere pixel of real/mlib/s1 agrees
within 3 (lit 143, rim 187, shade 55), preview error 8.11 -> 0.84 (REBORN_OBJLIB_FITBALL keeps
the fitted 0.7 grey). Switches: REBORN_LAB_FLATSKY / REBORN_OBJLIB_FLATSKY (flat
gradient), REBORN_LAB_OLDFLOOR, REBORN_LAB_PRESETAMB, REBORN_LAB_SUN1.

Placement fields do sit at a fixed offset: an object's record placement (0x11c m1, 0x164 t1,
0x17c m2, 0x1c4 t2, `examples/recxf.rs`) is at memory +0x14c (+0x268, +0x2b0, +0x2c8, +0x310).
The lab sphere reads m2 = 1.25 I, t2 = (0, 1.26, 0). The two C3dHeightFields reached from the
lab world (0x1eb15e0, 0x230b218) carry exactly the placements of oldcanyon's records 78 and 86,
so they are scene objects, not the lab's copy of the selection (record 116, the selected
terrain, scale 128 x 15.18).

The copy is in the lab's object list block 0x22b5ac0 (vtable 0x621388), whose entries from +0x178
are: C3dPlane, C3dHeightField 0x177afb0, C3dSunLight, C3dBaseCamera, C3dBaseSky (x2),
C3dTexture (x2), C3dBaseMaterial, C3dSphere. The heightfield 0x177afb0 is not a scene object
(only lab blocks reference it) and reads m2 = diag(5.9998, 1.5, 5.9998), no rotation,
t2 = (0, 0.91, 0), m1 = the usual 0.002 grid scale. So the lab shows a selected terrain as a
fixed 6 x 1.5 x 6 box standing at y 0.91 (the selection's own 128 x 15.18 proportions and
rotation are dropped), under the same camera and sun as the sphere. matlab.rs uses this for
terrain selections: preview error against labp/lab.png 33.51 -> 14.80 (`labexp.sh`); the peak,
framing and right-edge cut-off line up. Still different: the white haze band at the horizon
(ours shows the grey floor). REBORN_LAB_FITSEL keeps the fitted view.

A selected sphere (arrangingobjectscompleted, Beach Ball clicked at (855, 662), then Ctrl+M;
`labprobe4.sh <dir> <x> <y>`, dump in labball/): the lab's selection slot (+0x17c) holds the lab
sphere 0x2332870 itself, the same object as the +0x19c slot, still m2 = 1.25 I, t2 = (0, 1.26, 0).
The preview is the ball's material on the lab sphere in the lab world. matlab.rs uses this for
sphere selections and for the plain sphere preview: error against labball/lab.png 48.81 -> 1.73
(`labball.sh`). REBORN_LAB_FITSPHERE keeps the fitted view. Cubes, cylinders, cones, meshes and
the cube / flat preview options have not been dumped and keep the fitted view.

A selected group (lighttut, the lighthouse clicked at (885, 542); labgrp/): the selection slot
holds a C3dHeightField 0x1779c68 with the same fixed placement, diag(6, 1.5, 6) at y 0.91: the
group's first member, the terrain "light house base", is what the lab shows. Our preview has
the same silhouette, but it is far too bright: error 49.72. The walls facing the camera are
real 171..180, ours 243..254. The base's material is diffuse colour 0.953, diffusion 1,
ambience 0.2 and white ambient. Ours equals what an up-facing normal gives,
(0.953 · 1.1255 · 0.707 + 0.2) · 255 = 244. Real is close to the walls' own steep normals
(cos 0.5 to the sun: 188). But Bryce's heightfield normals also go through the inverse matrix
(terrain-boolean.md, 0x532d40), like ours. Across the preview, ours is a fairly steady 1.5-1.6
times real (196/132, 241/149, 220/135, 178/111), which looks more like a colour or intensity
factor than a normal. No part of the group has a ~0.6 grey material (Cone 1, Cylinder 1 and
Torus 1 are red, Cylinder 2 is 0.976 white). Read from the dump: the copy's material
(0x22b3f58 at its +0x88c) is the lab default, 0.498 grey, diffusion 1, ambience 0.1965, white
colours, the same values as the lab floor. So with a group selected, the lab opens on its
default material, not the first member's. main.rs `open_matlab` does this when more than one
object is selected: preview error 49.72 -> 1.52, whole screen 0.47 -> 0.12 (the material
controls match too; `labgrp.sh`). Only checked with members whose materials differ.
REBORN_LAB_GROUPFIRST keeps the first member's material.

Group preview, the residual (now 1.23, labgrp2/, `labprobe6/7/8.sh`): it is all on the terrain's
walls, where ours shows twice real's fine detail (high-pass spread 2.29 against 1.13, the
patterns correlate at 0.32). Ruled out, all read from the lab's copy 0x1779c68 (vtable 0x6290c0):
its grid (G = +0xc08 inline, N = +0xc0c = 512, heights at [+0xc40]) equals our import of the light
house base to within 1 in 65536 (`examples/hfraw.rs`); m1 = (1/512, 1/65536, 1/512) and m2 =
diag(6, 1.5, 6) as ours; the smooth byte +0xb68 is 1 (vertex normals on); and flipping or
transposing our grid makes it worse (1.73, 1.61, 1.71, 1.74). Our wall pixels (20..23, 70) go
150 151 156 156 where real goes 150 151 152 153. Solved: real's shading normals (labprobe9.sh,
breakpoint 0x553f37, out at esp+0xbc / hit point at esp+0xec, grid coordinates centred on 0) equal
the terrain-normals.md formula on the real grid to four places (labgrp2/nrmcmp.py). Projecting
the hit points through the lab camera shows the order: pixel corners on a four-pixel lattice
first, cells split where they differ, quarter-pixel antialiasing samples last. The lab preview is
drawn by the adaptive renderer (adaptive-renderer.md), not traced pixel by pixel: on the walls
most pixels are interpolated from cell corners, hence the gentler detail. With
`Scene::adaptive_render` the group preview error is 0.14 (and sphere, cone, pyramid 0.00).

Statue, clicking its mesh at (700, 607) and at (702, 638) (labmesh/, labmesh2/): neither click
selected anything visible. Both times the lab's selection slot held Path 1 (C3dPath 0x1ea7a78,
m2 diag(0.168, 0.357, 0.770), t2 (0, 1.26, 0), the lab default material), and the preview is
the empty lab world (a path renders nothing). The mesh is animated, and statue's capture shows
objects at a stale place, so a lone mesh still needs a scene with a still, clickable one.

Nothing selected (dockworld4, a click at (499, 600) that selected nothing; labcube/): Ctrl+M
still opens the lab. The selection slot holds the lab's own sphere (identity m1, m2 1.25 at
y 1.26) with the default material, and the controls read diffusion 100, ambience 19.7. Ours
used to refuse ("select an object"); `open_matlab` now opens on `lab_floor()` with the sphere
preview, and `close_matlab` applies nothing without a selection. Whole screen 25.57 -> 0.14,
preview 1.30 (`labnone.sh`). REBORN_LAB_NEEDSEL refuses as before. What real does with edits
made with nothing selected is not read.

A selected cylinder (duck, a new cylinder from the Create palette icon at (591, 282), then
Ctrl+M; labcyl/): the slot holds a cylinder (vtable 0x628940), identity m1, m2 = 1.25 I,
t2 = (0, 1.26, 0): the sphere's placement, not the selection's size. matlab.rs `lab_cyl`
does the same (our unit cylinder is ±0.5, so diag 2.5): preview 40.11 -> 8.21, screen
0.40 -> 0.18 (`labcyl.sh`); the outline is within 1..2 px of real's, and the rest is
shading. Only checked with a new (2 x 2 x 2) cylinder. REBORN_LAB_FITCYL keeps the fitted
view.

A selected cube (duck, a new cube from the icon at (625, 285); labcube2/): a cube (vtable
0x628528), identity m1, m2 = 2.5 I, t2 = (0, 1.26, 0), so 2.5 on a side on Bryce's ±0.5 cube.
matlab.rs `lab_cube`: preview 50.47 -> 10.29, screen 0.48 -> 0.19 (`labcubep.sh`); the
outline matches, and our lit face is a little darker. REBORN_LAB_FITCUBE keeps the fitted view.

A selected cone (duck, a new cone from the icon at (679, 277); labcone/; sel.png shows the
red cone selected): the slot holds a **C3dCircle** (vtable 0x627eb0), not a cone. Its m2 rows
are (1.25, 0, 0), (0, 0, -1), (0, 1.25, 0) at (0, 1.26, 0): a disk of radius 1.25 standing
in the xy plane (the preview ellipse is 0.71 as wide as tall). The sun (1, 1, 0) lies in its
plane, so it is lit by ambient only and is dark. matlab.rs `lab_cone`: preview 39.70 ->
2.45, screen 0.40 -> 0.14 (`labconep.sh`). REBORN_LAB_FITCONE keeps the fitted view. Not
read: why a cone becomes a circle; meshes, pyramids and the other Create shapes.

A selected torus (duck, a new torus from the icon at (570, 272); labtorus/): a C3dTorusType
with m2 rows (0.3125, 0, 0), (0, 0, -0.375), (0, 0.3125, 0) at (0, 1.25, 0). Its world box
(object +0x898) is x ±1.25, y 0..2.5, z ±0.375: it stands in the xy plane, outer radius 1.25,
tube half-thickness 0.375 across the plane. matlab.rs `lab_torus` (ring 1.5, tube 0.5 in our
import's units, matrix 2 m2): preview 37.96 -> 3.38, screen 0.39 -> 0.15 (`labtorusp.sh`).
REBORN_LAB_FITTORUS keeps the fitted view.

A selected pyramid (duck, a new pyramid from the icon at (660, 285); labpyr/): the same upright
C3dCircle as for a cone (m2 rows (1.25, 0, 0), (0, 0, -1), (0, 1.25, 0) at (0, 1.26, 0); world
box x ±1.25, y 0.01..2.51, z 0). Ported: a Create-palette pyramid is a mesh in ours, now marked
`MeshShape::primitive = Some("C3dPyramid")` (no name test), and the lab shows it as the cone's
upright disk: preview 26.10 -> 2.45 (`labpyrp.sh`). REBORN_LAB_PYRMESH shows the lab sphere
instead. Pyramids read from files are not covered (no scene here has a C3dPyramid record, and
the importer has no pyramid shape).

A selected mesh (duck, a new stone from the icon at (495, 285); labstone/; sel.png shows the red
stone): the slot holds the lab's own sphere 0x2332870 (m2 = 1.25 I at (0, 1.26, 0), world box
±1.25, y 0.01..2.51). matlab.rs: a Mesh selection takes the lab sphere (REBORN_LAB_FITMESH keeps
the fitted view): preview 36.21 -> 10.74 (`labstonep.sh`). The rest is the material: real's new
stone carries a textured (blue, marbled) material, ours a plain grey one; that is the Create
palette's stone material. Read from the dump: material 0x22b3f58 has a C3dTexture 0x16a9458 named
"Stormy19" on its colour channels, specular colour (0.9725, 0.9255, 0.7451), diffusion 0.9686,
ambience 0.2118. One sample only: whether every new stone gets Stormy19 or a random preset is
not known, so it is not ported. Pyramids are excluded (see above).

New stones' material: a second session with two stones (labstone3/, `labprobe5.sh` clicks the
stone icon twice) gave the second stone "TurbulentMarble6". Both names are textures in
Presets/Rocks&Stones.mat, and the number is the preset's position there: 19 = "Marble, Blue and
White" (the blue marbled lab ball), 6 = "Pitted Granite" (grey, speckled). So a new stone takes
a whole preset material from that library at random. main.rs `create` now does the same with
objlib `mat_file_preset`, picking by the stone's seed; Bryce's own pick is not read, so the
chosen preset differs (the labstone check: preview 10.74 grey -> 15.11 with another preset,
screen 0.71 -> 0.55). The first stone of the second session looks like the first session's, so
Bryce's sequence may restart each session (then the first new stone would always be preset 19);
not confirmed. REBORN_STONE_GREY keeps the plain grey material.

Bryce's stone material pick, read with gdb (real/matrng, `matrngprobe.sh`; the call chain came
from a CreateFileA trace, `openprobe.sh`): the stone command 0x41a140 calls 0x41d1f0(2, &mat).
That steps an Axiom generator (0x41d30b..0x41d343: state words s, i, j; s ^= T[i & 31],
s ^= T[32 + (j & 31)], i += 1, j += s; T is 64 words from Axiom), scales by 2^-32 (the
0x63c4e0 import returns 2.3283e-10), and takes index = trunc((count - 1) * s * 2^-32)
(0x41d34c..0x41d36f, ftol 0x61fba0). Two stones: count 33, s 2269790381 -> 16, 2670210983 ->
19. So the last of the 33 presets is never chosen. The generator had stepped 5 times before the
first stone, and the first stone's preset differs between sessions (16 here, 18 in labstone:
"Stormy19" is the 19th preset, the suffix is the 1-based position), so real's pick is not
reproducible. Ours keeps the seeded pick, limited to the first count - 1 presets
(REBORN_STONE_ALLPRESETS: all of them).

Where the generator's state comes from: CMath::gs() (Axiom.dll 0x10038bd0) returns the global
CRndSeed at 0x100d3f90, which Axiom's static initialiser sets to (0, 1, 1); the table is
CMath::noise32() at 0x1009b860, the same 64 words matrng/rand.txt recorded at run time. The exe's
0x509ae0 overwrites the state with (timeGetTime(), 1, 1) (0x509aeb..0x509b03). Stepping
matrng's recorded state (2398094896, 5, 4105178571) back four steps gives (5822586, 1, 1): a
millisecond count, Windows' uptime when that code ran. So a new stone's preset depends on how
long the machine has been up.

Ported (crates/reborn-core/src/axiom_rng.rs, main.rs `create`): stepping (5822586, 1, 1) with
Axiom.dll's table gives the recorded state at step 4, the first stone's draw (16) at step 5 and
the second stone's 2670210983 (19) at step 10, so every new stone takes four steps and then the
pick. Ours reads the table from the user's Axiom.dll (VA 0x1009b860, .rdata) at run time, seeds
with timeGetTime() at start as Bryce does, and runs the same steps: the same rule, and with
REBORN_RNG_SEED=5822586 the same picks as that real session (16, 19; `axiomrng` example and
REBORN_STONE_LOG). REBORN_STONE_HASHPICK: the earlier pick by the stone's seed (also the fallback
when Axiom.dll cannot be read). Stone shapes do not draw from this generator yet. With a seed whose first
pick is labstone's preset 18 (REBORN_RNG_SEED=21937), the stone's lab preview matches real's
exactly (labstonep.sh: preview 0.00, screen 0.18; the earlier seeded pick gave 13.64 / 0.56).

One texture, two records: oldcanyon's Terrain 5 keeps its bump channel's "WAVE60" in a texture
record of its own beside the colour channels' "WAVE60" (same name and placement; the bump
block's selector picks its slot A). Real's lab shows one tray, A, with Bump Height on A; ours
showed a second tray B. matlab.rs now treats records of the same name and placement as one slot:
lab screen error 0.54 -> 0.11 (labexp.sh), the other lab captures unchanged.
REBORN_LAB_SLOTPTR: one slot per record.

New objects' material: the cube's and cylinder's remaining error was shading. Real's lit cube
face equals its floor (151, both at 45° to the sun), ours was 129 (shadow side 43 vs 50). Our
Create palette gave new objects matte 0.5. Real's lab dumps of new objects (labcyl, labcube2)
show the selection's material as 0.498 grey, diffusion 1, ambience 0.1965, white colours: the
lab floor's values. main.rs `create` now uses `MatLab::lab_floor()` (REBORN_NEWMAT_MATTE keeps
matte 0.5). Previews: cube 10.29 -> 1.47, cylinder 8.21 -> 1.18, cone 2.45 -> 1.15, torus 3.38 ->
1.43, pyramid 2.45 -> 1.15; whole screen 0.11 each.

oldcanyon terrain preview, the residual (54 pixels more than 3 off, mean 0.135; 2026-12-11).
Every existing render switch leaves it unchanged (21 shadow switches, the antialiasing threshold,
no sweep, no depth step). real/labp2 (`labprobe10.sh`: labprobe9 with the cap raised to 30000
hits, 29200 recorded): for the worst pixel (89, 65), real 187 against ours 60, real records a
hit at grid (166.343, -5595.8, -30.102), where our ray meets the terrain at (166.3, -5592,
-30.1), the same point, with shading normal (0.4457, 0.1612, -0.8805). Ours with the bump off
(REBORN_BUMPMIN=100) is (0.447, 0.161, -0.880), so the hit and the smooth normal match and the
breakpoint records the normal before the bump. With WAVE60's bump ours turns to (0.256, 0.088,
-0.963), N.L 0.43 -> 0.24. The pixels (60, 49) and (23, 85) are the same: the bump moves each
between dark and lit (0.21 <-> 0.51, 0.02 <-> 0.56). So the residual is in the bump's perturbed
normal at a few points where WAVE60 changes quickly (a different noise cell or finite-difference
step would do it), not in the geometry.

Solved (same day): not the texture. real/labn (`labnorm.sh`: every ray context near that point
at return, geometric ctx+0x150 and shading ctx+0x168) shows the bumped normal (0.9279, 0.3522,
-0.1221), lit 0.751; real/labt (`labtex.sh`: the evaluator 0x5a8170 at that texture point) gives
the bump vector (0.000567, -0.000690, -0.093345), ours (0.000606, -0.000689, -0.093221). Real
tilts n by -g, ours by +g: the lab gave a selected terrain ParamShape::Cube, so its bump took
the cube rule (negative faces bump the inward normal) wherever the terrain's normal points mostly
along a negative axis. The scene import parameterises terrains as Other; matlab.rs now does the
same for a selected terrain: preview pixels more than 3 off 54 -> 17, mean 0.135 -> 0.05, pixel
(89, 65) exact; group preview unchanged (0.00). REBORN_LAB_SELCUBE: Cube as before.
