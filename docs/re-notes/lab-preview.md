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
