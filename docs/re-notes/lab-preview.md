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

Placement fields do sit at a fixed offset: an object's record placement (0x11c m1, 0x164 t1,
0x17c m2, 0x1c4 t2, `examples/recxf.rs`) is at memory +0x14c (+0x268, +0x2b0, +0x2c8, +0x310).
The lab sphere reads m2 = 1.25 I, t2 = (0, 1.26, 0). The two C3dHeightFields reached from the
lab world (0x1eb15e0, 0x230b218) carry exactly the placements of oldcanyon's records 78 and 86,
so they are scene objects, not the lab's copy of the selection (record 116, the selected
terrain, scale 128 x 15.18). The copy the lab renders for Current Selection is still to be
found; the preview is left on its fitted view until then.
