# Interface resources (Bryce 3D Data/*.dat)

Bryce Reborn draws Bryce's interface from the user's own install at runtime. Set REBORN_BRYCE to the
folder holding Bryce 3D.exe and Data/. No Bryce art is stored in this repository.

* Data/*.dat are CCmF composites, the same container as scenes. Classes:
  * ImageIV32ARGB: rle2 images, decoded like C3dCImage. The size comes from an "imge" "iv32"
    header: in the record's meta block, or matched by pixel count.
  * elem (472 bytes): Mac Rect at 0x180 (top, left, bottom, right), flags at 0x1cc, kind at
    0x1d4. Kind low nibble 0xe marks pop-up menu items.
  * ixim: state image names for an element (normal / hilited / selected ...). Same resource id
    as its elem.
  * canv: the palette canvas, height at 0x20 and width at 0x24.
  * imel, ixtx, txel, fost, menu, hoca, eset, coel, imca: not decoded yet.
* Workspace (measured by template matching on a screenshot of the original): 800×600 with the
  control palette at (0,0), create/edit/sky tabs at (140,0), time palette at (300,560), display
  palette at (780,200), doc view 640×480 at (140,80).
* Tools: `reborn-ui-dump <file.dat> [out.png]` lists elements and composes a palette.
  `bryce-reborn [scene.br3]` opens the workspace window (winit + softbuffer). It shows hover states
  and renders the scene into the doc view; render buttons re-render.
  REBORN_SNAPSHOT=out.ppm writes one frame headless.
* Next: the wireframe view (Bryce opens in wireframe), palette tab switching (Create / Edit /
  Sky&Fog), and the control palette's camera tools.
* The doc view opens in wireframe (reborn-core::wire): sphere latitude and longitude rings,
  cube edges, cylinder and cone rings, torus rings, thinned mesh edges, terrain grids, and
  ground planes as a magenta grid. Projection matches the renderer's camera. A render button
  switches to the rendered image.
* Clicking the Create / Edit / Sky&Fog labels swaps the top palette.
* Interaction:
  * Clicking in the doc view selects the object under the cursor (drawn red).
  * The create buttons add primitives at the origin, resting on the ground: sphere, ellipsoid,
    squashed sphere, cube, brickoid, cylinder, cone and their variants, torus, tuboid, and the
    ground, water and cloud planes. A new document uses Bryce's factory camera, at (-10, 3, 10)
    looking level toward the origin.
  * Dragging the trackball orbits the camera; the XY, XZ and YZ cross controls move it.
  * REBORN_SCRIPT ("create:sphere;pick:460,320;orbit:40,0;pan:5,5;tab:2;render") drives these
    steps headless together with REBORN_SNAPSHOT.
* Menus come from Data/menus.dat "menu" records: 40-byte items holding a 32-byte name, flags,
  the key equivalent at 33, a modifier at 35 and a four-character command at 36 ("sepr" is a
  separator). Ids below 100 are the Windows menus (File, Edit, Objects, Help); 1xx are the Mac
  copies. The bar appears when the cursor reaches the top edge, as in Bryce.
  Commands wired so far: New Document, Render, Clear and Render, Clear/Cut (delete selected),
  Duplicate, Quit. Menu text uses the public-domain font8x8 glyphs, not Bryce's fonts.
* View control: clicking cycles camera view → top, bottom, front, back, left, right (orthographic;
  Camera::ortho holds the half-height), then back to the document camera.
* Nano preview: an 80×60 render of the current view in the control palette's preview box.
* Status: object count, polygon count (meshes plus terrain triangles) and the time readout.

## Materials Lab (materialcomposer.dat, colorpicker.dat)

* A modal 640×480 panel, centred on the workspace. Element rects are relative to their group:
  * the top bar is at (0,0)
  * the middle panel is at (0,40)
  * the texture trays are at (446,39)
  * the time controls are at (0,413)
  * the colour rows ("grid top") are at (295,121)
  * the value/optics panel ("standard back") is at (150,235)
  * the value sliders are at (108,245)
  * the preview is at (40,72)
* The panel art's alpha is a cut-out mask, so it's drawn opaque. Slider bars and dots use their alpha (drop shadows).
* Value bars show the right-hand `12 + 47·v/100` columns of the orange (surface) or green (optics) side bar.
* The diffusion…bump rows sit at y 8, 27, 45, 64, 82 and transparency, reflection at y 113, 132 (relative to standard back). Their first-column dot is "grid dot 1".
* Opened from Objects ▸ Edit Material… (emat) or Ctrl+M. Behaviour:
  * dragging a slider changes its value by 1 per pixel
  * pressing a colour dot pops up the colour picker image and picks the colour under the cursor on release
  * ✓/Enter applies the material, ✗/Esc cancels
* **Texture trays.**
  * The material's distinct textures become slots A–D, in channel order: diffuse, ambient, volume colour, then diffusion, ambience, specularity, bump, transparency, reflection.
  * Tray k is drawn at (457, 42 + 98k) using the "tray" image. Its colour, alpha and bump thumbnails (44×44) sit at x 17, 65, 114, y 23.
  * The grid marks a texture-driven channel with "grid dot 6" in the slot's column (x 30, 49, 68, 87 in the row).
  * Clicking a column assigns that slot; clicking it again, or clicking the value column, clears it.

## Sky & Fog palette (skyfogpalette.dat)

* Each control is a 48×36 thumbnail whose state image follows its value:
  * shadow, haze, cloud height and cloud cover: 21 states, value/5
  * fog: 6 × 12 states, index = intensity·11/100 · 6 + height·5/100
  * sky mode: soft / darker / custom / atmosphere off
* Dragging right or up raises a value (0.5 per pixel). The fog control uses x for intensity and y for height. The sun control turns the sun about the vertical axis (x) and the horizontal axis (y).
* Palette values map to sky record fields (file units):
  * haze = record 456 × 10
  * cloud cover = 320 × 100
  * cloud height = level 272
  * fog = 484 × 100
  * fog height = 476
* Edits re-derive the render densities the way the importer does. Saving writes only the changed fields. Checked in Bryce: haze 60 / cover 40 saved from Bryce Reborn renders hazier than the original.
* Shadow intensity changes only the render for now; its record field is not known yet.

## Terrain Editor (terraineditor.dat)

* A modal 640×480 panel. Background is "terrain editor bk", with "elev background" at (14, 0); the elevation-panel element rects are relative to that panel.
* Views:
  * 2D height view: 256×256 at (338, 7). Painting raises the terrain; the right button or Alt lowers it.
  * 3D preview: 256×192 at (21, 242), re-rendered after each operation or stroke.
* Brush size, hardness and flow are drag controls whose state images follow their values.
* Elevation buttons: New, Invert, Undo, Erode, Fractal, Eroded, Raise/Lower, Sharpening, Smoothing, the three edge shapes, the three noise kinds, and the "2" effects (spikes, mounds, dampen, equalize, posterize, sawtooth, subcontours).
* ✓/Enter applies the edit to the terrain, ✗/Esc cancels.
* Saving rebuilds the C3dHeightField record (`br3::heightfield_record`), keeping run-length grids run-length. All 90 terrains in the samples re-encode exactly.
* Checked in Bryce: the inverted beach dunes drop below the water there too.
* Opened from Objects ▸ Edit Object… (edit). Not built yet: the Filtering and Pictures tabs, resolution, and the zoom area.

## Undo, selection and groups

* Undo/redo keep up to 32 whole-scene snapshots, taken before every edit (create, delete, duplicate, drags on the edit and sky palettes, Materials Lab and Terrain Editor applies). Edit ▸ Undo is `undo`.
* Shift-click adds or removes an object from the selection. Select All (`sela`), Deselect All (`desa`) and Invert Selection (`invs`) work.
* Several selected objects move together, and rotate and resize about their common centre. Delete and Duplicate act on the whole selection.
* Objects ▸ Group Objects (`grup`) / UnGroup Objects (`ugrp`): grouped objects select together.
* Groups made in Bryce Reborn are saved as Bryce groups (a C3dGroupType and its own object list); their members keep their places. Members of a group already in the file can't join a new group yet. Groups already in a file are imported flattened for editing, and moving, resizing or rotating their members is saved back relative to the group.

## Time palette (timepalette.dat)

* Start, previous frame, next frame, end and play work. Dragging the scrubber moves through time; one pixel is 1/100 of the animation.
* The status panel shows Bryce's timecode (hh:mm:ss.frames at the document's frame rate).
* Changing the time re-evaluates the file's tracks at that time. The app keeps its own objects, material edits and the view control's camera, and takes the animated placements, camera, sun and lights.
* Play advances in real time at the document's frame rate until the end.
* Not built yet: adding and removing keys, auto-key, the time room, and the guide bar's working-range handles.

## Object Attributes (editobjattrs.dat)

* Objects ▸ Attributes… (`attr`) opens the General tab for the selected object.
* Fields:
  * Name
  * Origin / Position: the object's centre; the two move together
  * Rotate: XYZ Euler degrees
  * Size: world extent along each local axis, as Bryce shows for primitives
* Click a field and type; Tab moves to the next field, Enter commits, ✓ applies (undoable) and ✗/Esc cancels.
* Not built yet: the Neutral/Positive/Negative/Intersect boolean flags, Hidden/Locked/Show-as-box, and the Linking and Animation tabs.
* **Boolean roles.** The Attributes dialog's Neutral/Positive/Negative/Intersect radios set the object's boolean role. A role takes effect only when the object is grouped (Objects ▸ Group); ungrouped, it's kept but does nothing, as in Bryce. In-app group ids start at 1,000,000 so they never collide with group pointers from the file.
* Checked: a positive sphere grouped with a negative cube renders with the cube's corner carved out.

## Export

* File ▸ Export Image (`expt`) and Render to Disk (`drnd`) write "<scene>.png" next to the scene: 640×480 by default, with 2× antialiasing.
* File ▸ Render Animation (`mrnd`) renders every frame of the document's duration at its frame rate (320×240 by default) into "<scene> frames/frameNNNN.png". animatetutorcompleted gives 74 frames of the bouncing ball.
* Bryce wrote AVI/QuickTime movies; turning the frames into a movie is left to any encoder for now.

## Edit palette tools

* **Align.** The nine buttons, laid out relative to the align tool, line the selection's world boxes up on X, Y or Z: min, centre or max against the box around the whole selection.
* **Randomize** jitters the selection's position, rotation and size.
* **Convert** swaps the selection's shape for sphere, cube, cylinder, cone, torus or plane, keeping its placement and material.
* **Land** (script `land`) drops each selected object onto whatever lies below it, or onto the ground at y = 0.
* All four are undoable.
* **Terrain Editor Filtering tab** ("filter background").
  * The nine filter buttons pick a height curve (`tedit::filter_curve`): identity, invert, square, square root, smooth step, terraces, ridge, plateau, spikes.
  * Source and filtered previews (128×128) sit in the "filter src image" / "filter dest image" rects.
  * Apply runs the curve over the grid; Smooth smooths it; Reset returns to the identity curve.
  * The curve shapes are Bryce Reborn's own approximations of Bryce's icons; Bryce's filter is a hand-drawn curve.
* **Terrain resolution.** The resolution control cycles the grid through 16, 32, 64, 128, 256, 512 and 1024, resampling bilinearly. Saving a resized grid hasn't been checked in Bryce yet. Run-length records store the side at 0x2e0; plain records may keep it elsewhere in the header.
* **Materials Lab volume mode.**
  * Clicking the surface knob beside "SURFACE" (37×37, at (183, 126)) switches to volume mode. The knob then shows the "volume pre" art.
  * Volume mode keeps Diffusion, Ambience and Specularity and replaces the other rows with Base Density, Edge Softness, Fuzzy Factor and Quality/Speed, at the density, edge, fuzziness and quality slider rects (y 68, 86, 104, 122).
  * Base density drives `Volume::base`. Edge softness, fuzzy factor and quality are shown but don't affect the render yet.
  * The darkened overlay behind the volume rows is Bryce Reborn's stand-in for Bryce's volume panel art, whose placement isn't known yet.
