# Interface resources (Bryce 3D Data/*.dat)

Bryce Reborn draws Bryce's interface from the user's own install at runtime. Set REBORN_BRYCE to the
folder holding Bryce 3D.exe and Data/. No Bryce art is stored in this repository.

* Data/*.dat are CCmF composites, the same container as scenes. Classes:
  * ImageIV32ARGB: rle2 images, decoded like C3dCImage. The size comes from an "imge" "iv32"
    header: in the record's meta block, or matched by pixel count.
  * elem (472 bytes): Mac Rect at 0x180 (top, left, bottom, right) in the parent's frame,
    positioning options 0x190 with fractions at 0x194 (position) and 0x19C (scale), priority
    0x1C4, message mask 0x1CC (0x10000 = drawn), kind 0x1D4 (bit 0 visible). Full layout in
    docs/re-notes/ui-blit.md.
  * imel: the element's picture: image name 0x1C, image layer 0x98, opacity 0xC8, flags 0xD0
    (bit 8 UseAlpha, bit 16 AutoTile).
  * eset: an element's children, named after the parent; 80-byte entries naming each child
    with its priority.
  * ixim: state image names for an element (normal / hilited / selected ...). Same resource id
    as its elem, but ids are not unique across classes, so the resting image (entry 0, name at
    0x1C) is taken from the ixim named after the element. Entry 0 is the resting look: the
    edit tools' "resize" / "rotate" / "reposition" hold the whole tool (alpha 0 only where
    the axis parts go) and copy opaque (st-tab-edit.png). REBORN_UI_NORMAL_FIRST=1 rests on
    the "... normal" state instead.
  * canv: the palette canvas, height at 0x20 and width at 0x24.
  * ixtx, txel, fost, hoca, coel, imca: see docs/re-notes/ui-blit.md.
* Drawing, as Bryce's Axiom library does it (docs/re-notes/ui-blit.md):
  * The palette is the element tree from its esets: children sorted by priority, placed by
    CElement::EvaluateLocation's rules (edge pins, centring, scale to parent), hidden ones
    (kind bit 0 clear, or no 0x10000 in the mask) left out with their children.
  * Each picture is drawn straight onto what is already on screen, with weight
    K = (int)(opacity × 256 + 0.5). Without UseAlpha K = 256 copies the colour; with it
    a = srcA × K >> 8 and each channel is d + floor((s − d) × a / 256), except that the last
    1–4 pixels of each row copy exactly at a = 255. AutoTile pictures repeat over the element.
  * Time palette buttons rest at opacity 0 and the tab arrows at 0.15, as in the files.
  * The palette background picture (the canvas's own) copies exactly at alpha 255.
  * Tab labels ("edit text") are only drawn under the cursor (measured).
  * Camera controls (trackball and the three crosses) are switched off by Bryce 3D.exe
    0x409410 in the orthographic views and in camera view when the camera tracks an object
    (Linking > Track; the camera's target pointer at +0x870). They then ignore drags and the
    trackball shows "trackball selected" (grey; earth on st-tab-create.png). The crosses keep
    their look in that capture although the exe sets their state too; not explained yet.
    REBORN_CAMCTL_ALWAYS=1 keeps them live.
  * REBORN_BLEND_LEGACY and REBORN_UI_FLAT bring back the earlier measured blend and the flat
    file-order drawing.
* Workspace (measured on Wine captures of the original, workdata/ui/open-*.png): the screen is
  black and the workspace, (area + 160) × (area + 118), is centred 19 px low. The area is the
  document resolution, at least 480×360. Control palette at (0,0), create / edit / sky tabs at
  (140,0), display palette right of the area and bottom-aligned with it, time palette under the
  area from x = 140 to the workspace's right edge (stretched; its own positioning options keep
  the controls at the right). White under the control palette and the area, grey 106 at the top
  right; the area is tiled with docwindow.dat's "paper". The render is centred in a 1 px grey
  128 frame.
* Opening a scene renders it, as the original does (REBORN_OPEN_WIREFRAME opens in wireframe).
* Screen fit (not the original's behaviour, which centres its workspace on black; user
  reports: tiny on 2560 x 1440, then "doesn't fit", then black bars). The classic interface opens
  in a maximized window with the normal title bar (Alt+Enter or the `fullscreen` pref or
  REBORN_FULLSCREEN: borderless full screen). Its pixels are scaled by one factor, the largest at
  which the document's own workspace fits the window, whole within 2 % (crisp sharp-bilinear
  otherwise; REBORN_PIXSCALE_WHOLE: whole multiples only, REBORN_PIXSCALE_DPI: the display scale
  factor). The view area then grows to fill what is left of the window, as it does for a larger
  document, and starts at the window's top edge: the menu bar drops over it (REBORN_NOFILL: the
  workspace at its own size, centred; REBORN_FILL_MENUGAP: 19 rows kept clear for the bar;
  REBORN_FILL: fill in a REBORN_SCREEN snapshot too).
* Rendering after moving the camera (user report: a render kept showing the file's view, so a new
  stone placed in the moved view never appeared). Rays are cast from the file's camera doubles
  (Camera::hi); they are dropped once the camera no longer matches them. None of the ten wf_
  scenes drops them on opening. The zoom and 2D pan tools count as moves.
  REBORN_CAM_KEEPHI: keep them. Objects carry their placement in doubles the same way (Xform::hi);
  a dragged object rendered where the file had it until those are dropped too
  (REBORN_XFORM_KEEPHI: keep them).
* Full-window render (not the original's behaviour, which renders at the document's render
  resolution, centred on the paper; user request: the render "to match the full window at full
  resolution", the original's quality with more pixels). In the classic window a render first
  shows the document-size picture as before, then a second one made by the same tracer and
  settings at the view area's size in window pixels (2217 x 1115 on a maximized 2560 x 1440
  window; duck takes about a minute) replaces it, drawn pixel for pixel, not scaled with the
  interface. It runs on its own threads so the window stays live, and is dropped when anything
  changes. It keeps the document's vertical framing and shows more to the sides. The wireframe
  still shows the document's own 4:3 frame. REBORN_RENDER_DOCRES: the document-size render
  only. Snapshots, REBORN_SCREEN and the modern interface are unchanged.
* What a press in the view selects is shown when the pointer moves or the button comes up: bouncingbal
  opened with its ball selected, the ground pressed for two seconds, is as it was (real/bb2 s1, s2).
  REBORN_PRESS_SHOWS: at once, as before. A dragged object is held at the depth of the surface under
  the middle of the pressed pixel: the ground dragged up to the horizon had its nearest lines 10 px off
  (9,914 px differing, now 6; gr1 212, now 0). REBORN_DRAG_PIXELCORNER: under its corner, as before.
  The key goes down as the object moves, so its motion path and squares show all along (bb2 s3, s5).
  REBORN_DRAG_KEYATEND: at the release, as before.
* Dragging a group in the document moves its box with it (the boxes are wire-only objects from
  the file; they stayed behind while the members moved, user report). Checked on
  arrangingobjectscompleted's umbrella group. REBORN_DRAG_STATICBOX: left behind, as before. The
  Edit palette's resize, rotate and reposition tools give the box the same change as the members
  (same scene: rotate, reposition and resize in turn, box and members stay together).
* The nano preview in the orthographic views is rendered without haze (real/views, duck: the
  skull at full contrast in the four side views). Mean level difference from the real preview,
  with haze and without, views top, right, front, left, back, bottom: 88 -> 20, 148 -> 122,
  91 -> 9, 83 -> 14, 105 -> 46, 26 -> 26. REBORN_ORTHO_HAZE: haze kept, as before.
* Link Sun to View (sky flag 0x200) turns the sun with the camera in use, not only with the
  file's camera at import. gdb at the dome call 0x5e4667 in real duck (real/skyray.sh): the
  front view's ray from (0, 1, -500) along (-0.007, 0.009, 1.000) and the left view's from
  (-500, 1, 0) along (1.000, 0.009, 0.007) both return (0.0421, 0.0491, 0.6565). Summed mean
  channel difference of the 80x60 preview from real/views, before -> now, top, right, front,
  left, back, bottom: 59 -> 0, 367 -> 0, 27 -> 0, 41 -> 0, 137 -> 0, 79 -> 0.5. A sun the
  camera carries under the horizon brings the night with it (Sky::resolve_night, the importer's
  own rule): gdb at the light loop 0x5e28b9 (real/skylight.sh) has the sun's colour (1, 1, 1)
  in the top view and (0.1857, 0.1857, 0.2321) in the bottom view, both at 1.1255; without
  that the bottom view was 25 off (REBORN_SUNLINK_NONIGHT). The same rule applies when the
  camera view's camera is turned: real duck with the trackball dragged and the scene saved
  (real/sunorb, shot4.sh) keeps the sun record (0.743, 0.557, -0.371) while the camera's
  forward goes from (0.707, 0, -0.707) to (-0.448, 0, -0.894) in place; ours after
  orbit:125,0 (1.25 rad at 0.01 a pixel) has that same forward and its preview differs from
  real's by 0.0 (252.7 with REBORN_SUNLINK_WORLD). Reopened in both, that saved scene is 3
  pixels apart over the whole screen. Those rays also show the real side views are drawn from a point 500 units
  out, not with parallel rays. REBORN_SUNLINK_WORLD: the sun stays where the import put it.
* Control palette in the orthographic views. Bryce 3D.exe 0x409456..0x4095a6 sets the state
  of six controls in a row (+0x1094..+0x10a8; 2 on one with three images, else 1): besides
  the trackball and the crosses, the banking and field of view buttons show their second
  picture (the white balls). The XZ cross's second picture is drawn before the YZ and XY
  ones: it carries the neighbours' orange arrows in its upper corners, opaque, and real/views
  shows the YZ and XY crosses' own grey lower arrows there. Pixels of the control area
  (160..480, 384..520) more than 3 levels from real/views, each of the six views: 646 -> 0;
  whole screen, top, right, front, left, back, bottom: 836, 683, 693, 1197, 1159, 1473 ->
  176, 23, 33, 537, 499, 813 (what is left is wireframe). REBORN_CAMCTL_STATE1: as before.
* The camera's wire body is 0x000bf4, depth-faded like any line (gdb at the rasteriser
  0x5e1490 in real duck's left view, real/orthoras.sh: the camera 488.9 deep in a fade range
  of 487.50..523.49 is drawn in 0x040ff3..0x0712f2, its lens in 0x060606). The (90, 96, 222)
  used unfaded before is what that fade gives at middle depths. Pixels more than 3 levels
  from real/views, whole screen, top, right, front, left, back, bottom: 176, 23, 33, 537,
  499, 813 -> 94, 14, 17, 35, 36, 661; Director's View 6 -> 6; the seven wf_ scenes'
  blurred difference unchanged but arrangingobjectscompleted 0.009 -> 0.007.
  REBORN_WIRE_CAMBODYOLD: as before.
* Rendering, against real duck (opened as shot.br3; real/crender from the camera view,
  real/orender from the front view, the Render button at 310,628):
  * A render from an orthographic view has no haze, like its preview; the 320 x 240 picture
    differed from real's by 90 levels a channel on average with haze, 0.03 without (18 of
    76,800 pixels more than 8 off). REBORN_ORTHO_HAZE: haze kept.
  * While the render shows, the status text is the document's name over its size at 12 px
    ("12%s", exe 0x22d7f0): "shot" / "640 x 480", in both views; the text area is then
    pixel-exact. REBORN_INFO_NORENDER: the object and polygon counts as in wireframe.
  * Whole screen after the render, pixels more than 3 levels off: camera view 5, front view 87.
  * Escape in the main window switches between wireframe and render, both ways (real/esc:
    render, Escape, wireframe, Escape, the same picture; ours after render;esc is 4 pixels
    from real's wireframe and after render;esc;esc 5 from its picture). It is the finished
    bitmap that comes back, whatever has changed since: real duck rendered from the camera
    view, switched to the top view (wireframe, 94 pixels from ours) and then Escape shows the
    camera view's picture again (real/rview; ours 76,788 pixels off while it rendered afresh,
    4 with the kept bitmap). A render button renders afresh. REBORN_ESC_RERENDER: Escape
    renders afresh. REBORN_NOESCTOGGLE: no toggle.
  * Not every file is rendered when it opens. What the picture is goes by the scene's
    companion picture, the .bmp of the same name beside it, and by word 8 of the file's
    document block (the word after the repeated height and width; br3 `open_render_word`;
    0x10 in 46 of the sample scenes, 2 in one, 0 in 36). Real duck opened four ways and left
    alone (real/e1..e4):

    | .bmp beside it | word 8 | picture |
    |---|---|---|
    | none | 0 | white |
    | none | 0x10 | white |
    | a 320 x 240 gradient | 0 | that gradient, pixel for pixel |
    | a 320 x 240 gradient | 0x10 | the scene, rendered |

    With a .bmp present the word alone decides: 1, 4, 8, 0x10, 0x20 and 0x100 all render
    (real/ow_duck*). The picture behaves as a finished render: Escape shows the wireframe,
    Escape again the picture (real/pr_open s3), a render button renders. Having opened a
    scene the original writes back beside it: word 8 becomes 0x10 if it was 0 (the only byte
    of the scene file that changes) and a .bmp of the picture shown is written, so a scene
    that opened white is rendered the next time. (An earlier note here said such scenes open
    on a black picture: that was the test rig's own left-over black .bmp being shown.)
    Ours rendered every file. Now it follows the table, with one difference kept on purpose:
    it writes nothing beside a scene on opening. In place of the original's written .bmp it
    keeps the list of scenes opened in its own settings folder (opened.txt) and shows white
    only the first time a scene without a .bmp is opened; snapshot runs count every scene as
    opened before (REBORN_OPEN_SEEN=0 / 1 sets it). Whole screen against the original, pixels
    more than 16 levels off, in the four cases: 1, 1, 0, 1 (duck rendered on every open
    before: about 77,000 in the three that are not renders); lighttut just opened 557 -> 0.
    REBORN_OPEN_RENDER: render every file on opening. Not checked: whether this depends on
    the original's "Image with Scene Open/Save" preference, which was as installed.
  * Straight after opening, the status text is empty (only the time code), whatever the
    picture: all four cases above and lighttut. The name and size appear with the first
    Escape or render. Ours showed them at once. REBORN_OPEN_INFO: as before.
  * File > Open in a running session goes by the .bmp alone and writes nothing back (the
    files' times unchanged afterwards). The water scene saved from the start-up document,
    opened three ways (real/fo_b, fo_c, fo_d): beside a 480 x 360 gradient .bmp with word 8
    at 0x10 and at 0, the gradient is shown pixel for pixel (started with the file, the set
    word renders instead); with no .bmp it opens in wireframe with no status text, though
    the file's own selection (Plane 2) shows, and Escape then shows white with its name and
    size. Ours rendered or showed white as for a scene given at start. Whole screen against
    the original, pixels over 16 levels: 76 in all three after opening and after Escape,
    all of it the Keyframe Indicator. REBORN_SESSIONOPEN_OLD: as before.
    The indicator is dark in the original for this file and for every capture of the
    start-up document, grey in ours; lighttut and arrangingobjectscompleted show it grey.
    All three files hold one key at time 0 on every track, with duration 0, and no word of
    their document blocks sets the dark ones apart, so what decides it is still not known
    (REBORN_KEYIND_LOG prints the key times).
  * A click on the finished render does nothing (real/crender2: the picture stays, and after
    Escape nothing is selected; the same click in wireframe selects Mesh 2).
    REBORN_RENDER_CLICKPICK: it picks and drops to wireframe, as before.
* The trackball and the three camera crosses follow Bryce 3D.exe's own arithmetic. Its control
  loop (0x407490, all four controls) polls the cursor, sends the document handler 0x415510 the
  move since the last poll and puts the cursor back on the press point (SetCursorPos), with the
  pointer hidden; no clock enters.
  * Crosses: 0.02 units a pixel (0x6217b0) along the camera's axes, whatever the scene's size:
    XZ -dx right + dy forward, XY -dx right + dy up, YZ dy up - dx forward. Checked on duck: the
    real XZ cross moved the saved camera 0.98 units sideways (49 steps) and left the ground grid
    at 14..587, 325..439; ours after camdrag:camera XZ control,49,0 is 14..587, 325..439.
  * Trackball: yaw and pitch change 0.01 rad a pixel (0x6217a8), 0.005 in Tripod mode
    (0x6217a0), no clamp, the camera turning about a pivot set on the press by its mode
    (0x41578b): Trackball, the centre of the box round every object; Center to Selection, the
    selection's box; Tripod and Free (duck), the camera's own place. The mode is read from the
    camera's flag word (0x2000, 0x4000, 0x8000, 0x10000). Dragged right the scene goes left,
    dragged down the horizon rises (real/tball; 4 steps move duck's grid 30 px, ours 30).
  * Under Wine with xdotool the cursor is not put back, so every poll sees the same offset again
    and the camera drifts while the button is held (real/tball); that is the test rig, not the
    program.
  * Zones (loop 0x40784f, jump table 0x407c6c): the alpha byte of the control's image under the
    press, 1 drops dy, 2 and 4 drop dx, 3 and 0 keep both; the YZ cross in zone 2 then takes
    (dx, dy) = (-dy, -dx). The cross images carry those bytes (script hit:x,y prints them: XZ's
    side arrows 1, its near arrow 2, its middle 3; XY's upper and lower arrows 4). On the
    trackball Alt drops dy and Alt+Ctrl drops dx. REBORN_CAMCTL_NOZONE: both axes always.
  * Pointer (loop 0x407490): hidden while the button is down and put back on the press point
    after every move, so a drag never runs out of screen and the pointer reappears where it
    went down. Not checked in a live window (scripted drags have no pointer).
    REBORN_CAMCTL_POINTER: the pointer stays visible and travels.
  Not done: a Free camera whose pivot is not its own place,
  and the camera mode of the director camera.
  REBORN_CAMCTL_OLD: the earlier orbit about the target and moves scaled by its distance.
* A camera-control drag takes the mouse's own movement (raw motion events) while the pointer is
  held at the press point, and falls back to the pointer's positions when none arrives.
  An absolute pointer (remote control, tablet) cannot be held: its next report is its true
  place again, the whole way from the press point, so the camera raced (user report). It is
  recognised by raw "movements" that are screen positions on 0..65535 (the user's session
  logged 3559,31651 then 3585,31651 ...), or by the pointer reporting its old place right
  after being put back; from then on the pointer stays visible and camera drags follow it
  as it travels. REBORN_CAMCTL_POSDELTA: positions only. REBORN_CAMCTL_POINTER: never hidden
  or held. REBORN_CAMLOG: print each step.
* Responsiveness (user report: dragging lagged). REBORN_* switches are read once
  (reborn-core::envflag): checking them per pixel made opening oldcanyon with its render take
  2.9 s, now 0.6 s with identical pixels. During a drag only the newest cursor move is handled per
  event-loop pass (REBORN_NOCOALESCE: all), the nano preview waits for the release
  (REBORN_NANO_LIVEDRAG: every move), and a move keeps the motion-path cache
  (REBORN_DRAG_NOPATHCACHE: rebuilt, a 400 ms stall in duck). A duck drag step: 400 ms -> 15 ms.
  REBORN_PROFILE prints each frame's timings.
* The time guide: line from 14 px into the guide to 34 px short of its end; always 0.01 s per
  pixel (Bryce 3D.exe +0x1d4, only the zoom handler 0x44fe70 changes it). It scrolls rather than
  fits (0x44e341): a current time past the visible span moves the start to time - span, one
  before it moves the start to it. Recorded span green, clamped to the line, with the 5 px end cap
  only when the duration's end is in view (0x451de0). Ticks every 25 px (0.25 s), white at alpha
  127, the first at 25 - ftol(start / scale) mod 25 (0x451c00): this is why earth's and statue's
  ticks sat 2 px right (start 5.48 s). The scrubber's centre is ftol(t / scale + 16) - scroll,
  clamped to 14..466 with the overflow kept as scroll (0x4512e0). All read live on statue (start
  5.48, span 4.52, clamp 14/466, scroll 550; probe tgprobe.sh). REBORN_GUIDE_FIT restores the
  fitted guide. The labs' own guides (matlab.rs draw_guide) still fit.
* The menu bar is a real Windows menu bar (muda), shown while the cursor is at the top edge of
  the screen; the workspace does not move. Shortcuts come from the item's flag word (bytes
  34–35): 0x10 has a key, 0x20 Ctrl, 0x40/0x80 Alt, 0x100 Shift, 0x02 greyed, as Bryce 3D.exe
  builds its menu text (code at 0x4fc8c6): Document Setup is Ctrl+Alt+N, Animation Setup
  Ctrl+Shift+N. REBORN_DRAWNMENU keeps the drawn bar.
* Tools: `reborn-ui-dump <file.dat> [out.png]` lists elements and composes a palette.
  `bryce-reborn [scene.br3]` opens the workspace window (winit + softbuffer). It shows hover states
  and renders the scene into the doc view; render buttons re-render.
  REBORN_SNAPSHOT=out.ppm writes one frame headless.
* Next: the wireframe view (Bryce opens in wireframe), palette tab switching (Create / Edit /
  Sky&Fog), and the control palette's camera tools.
* The doc view opens in wireframe (reborn-core::wire): sphere latitude and longitude rings,
  cube edges, cylinder and cone rings, torus rings, thinned mesh edges, terrain grids, and
  ground plane grids, in each object's family colour (see "Wireframe view" below). Projection
  matches the renderer's camera. A render button
  switches to the rendered image.
* Clicking the Create / Edit / Sky&Fog labels swaps the top palette.
* Interaction:
  * Clicking in the doc view selects the object under the cursor (drawn red).
  * The create buttons add primitives at the origin, resting on the ground: sphere, ellipsoid,
    squashed sphere, cube, brickoid, cylinder, cone and their variants, torus, tuboid, and the
    ground, water and cloud planes.
  * **New document.** File > New in the original, saved at once (real/nd_save/newdoc.br3,
    154,280 bytes), holds 73 records: the sky with its 35 tracks, the sun with 3, sixteen
    cameras (perspective, the six sides, director, eight memory dots; the perspective one
    with nine tracks), a ground plane "Plane 1" with a material and five tracks, the two
    cloud textures, a root list of the cameras then the plane, and a 640 x 480 document
    block (0x3bf, 15 frames a second). Ours had emptied a scene from the user's folder and
    kept that scene's sky, cameras and size, with no ground: 393,272 pixels from the
    original's new document on screen (real/nd_save/n1). `br3write::default_document` now
    builds the original's: the records' non-zero words are in `newdoc_table.rs` (made by
    the example `newdocgen` from that file; about 890 values), pointers are given anew, the
    cloud textures and the container come from the user's scene, whose own records of those
    classes leave the lists. Ours' new document on screen is ours opening the original's
    file to the pixel, and 544 pixels from the original's own screen (258 of them by one
    level); with a sphere added 1,990 (1,581 by one level, 309 by more than 3). The original
    opening ours' saved new document against its own, and after adding a sphere to each
    (real/ndo_ours, ndo_own): 0 pixels on the whole screen.
    REBORN_NEWDOC_STRIP: the emptied scene, as before.
    File > New opens Document Setup first, over the document still open, titled "Untitled"
    with 640 x 480, 4 : 3 and 1 : 1.00 chosen (real/nd_sph2/s2); OK makes the new document
    with the size in the dialog, Cancel leaves the open document as it was (0 pixels from
    the untouched duck). Ours' dialog against the original's differs as ours' Document
    Setup already does on the duck (17,633 pixels by more than 3 levels in the dialog's
    box against 17,465: shadow, field digits, list text), and the original's two dialogs
    differ from each other as ours' two do (7,296 against 7,336). After OK: the 544 pixels
    above. REBORN_NEWDOC_NOSETUP: the new document at once, as before.
    Not done: the template's unlisted records stay in the file (537 KB against 154 KB).
    Before Document Setup the original asks "Do you want to save your changes?"
    (real/nd_sph/s1.png), on a scene just opened and untouched too (real/nd_clean: no key
    or click before Ctrl+N). It is saverevert.dat's "save changes" elements on 236 grey,
    259 x 50 at (511, 487) on the 1280 x 1024 screen, each button its "normal" picture
    (Save's is the dark one). Cancel leaves the screen as it was (real/nd_prompt/s2.png
    equals s0, 0 pixels); Save writes the scene and goes on to Document Setup (s4;
    saved.br3 differs from the file opened); Don't Save goes on without (real/nd_sph2).
    Ours now asks the same: the panel against the original 0 differing pixels in its
    259 x 50; after Cancel 0 pixels against the untouched screen; Save and Don't Save both
    reach the same Document Setup (0 pixels between them), Save having written the scene
    (ours saves beside the original file, as File > Save does). Whole screen with the
    question up: 1,614 pixels more than 3 levels off, 76 more than 16, all in the drop
    shadow as it was fitted then; with the shadow drawn from system.dat's pictures (see
    the drop shadow notes) the whole screen differs in 1 pixel by more than 3 levels. Whether the original also asks on a new document nobody touched is not
    checked. REBORN_NEWDOC_NOPROMPT: no question, as before.
    Open and Quit ask the same question first: in the original, Ctrl+O on the untouched
    duck puts up the same 259 x 50 panel at the same place, Escape takes it down with the
    screen as before, and Ctrl+Q puts it up again (real/pr_open). Ours: the question on Open
    and on Quit is pixel for pixel the one on New; against the original the whole screen
    differs in 1 pixel by more than 3 levels; Cancel leaves the screen untouched; Don't Save
    goes on to the file list exactly as Open did before; Save writes the scene first.
    REBORN_OPEN_NOPROMPT, REBORN_QUIT_NOPROMPT: no question. Not checked: what the original
    does after Save or Don't Save on Quit and Open beyond going on.
    Closing the window asks too: Alt+F4 on the just-opened duck puts up the same panel at
    the same place and Escape takes it down (real/closebtn s1, s2). Ours closed at once; now
    the close button is Quit (with a dialog already up the window closes as before;
    REBORN_CLOSE_NOPROMPT: always at once). The same keys after Ctrl+S neither asked nor
    closed the original in the test rig (the bottom palette changed instead), but
    with an unchanged document the exe goes straight on to quit (0x43aa30, the branch taken
    when bit 0 of [doc+0x4d8] is clear), as ours does; the test rig's window did not close.
    After a save in the wireframe view the status text is empty, as after the other keys
    (real duck, Ctrl+S: only the time code left, real/closebtn s3; whole screen 963 -> 1
    pixels over 16 levels); in the render view the name and size stay (real/dirty_a s1).
    REBORN_SAVE_INFO: the text kept.
    Started without a scene, the original's document is 480 x 360 whatever the screen (800 x
    600, 1024 x 768, 1280 x 1024 and 1600 x 1200 tried, real/nofile*; nothing in prefs.dat or
    the registration store holds a size). It is a new, unchanged document: Escape shows it
    white, Escape again the wireframe, New goes straight to Document Setup and Open to the
    file list (real/nofile s1..s5). Ours started at 640 x 480, rendered the sky on Escape and
    asked to save. Whole screen against the original, pixels over 16 levels: at start
    285,552 -> 0, after Escape 461,053 -> 0 at all four screen sizes; Document Setup 643
    (field digits). REBORN_START_640: as before.
    Its settings are not File > New's. Saved untouched (real/nsave1/empty.br3), its document
    block differs from the one ours built from File > New's (real/nd_save) in nine words:
    480 x 360 (words 0..3, 6, 7), the render flag word 0x23bf (word 14; 0x2000 is the
    antialiasing sweep), and 1 in words 20 and 22. Nothing else that renders differs: ours'
    built document with those nine words set renders the same as ours renders the
    original's file, and both are within one level of the original's own render (223
    pixels). Before, the start-up document rendered without the sweep and sampled at the
    pixel centre instead of its corner: 64,608 pixels off the original's render, a water
    plane with a radial light 1,669 pixels over 16 levels at the picture's edge; now 0 and 0.
    REBORN_START_OLDWORDS: File > New's words, as before.
    The render menu (the triangle by the Render button, real/rmenu1..3, wrend2):
    AntiAliasing and Spatial Optimization show the opened document's words 20 and 21 (0
    Off, 1 [Normal Quality] / Low, 2 Fine Art / High): the start-up document and files saved
    from it show Normal and Low, duck the two Offs; File > New keeps whatever the session had.
    Report Render Time belongs to the session: ticked when the program starts without a
    scene and still after New and Open, unticked when it starts with a scene, whatever the
    file's words. Ours showed the two Offs and no tick for every document.
    REBORN_DOC_OPTS_OLD: as before. Normal antialiasing renders with the sweep alone; ours
    also took 2 x 2 samples a pixel there (REBORN_AA_SUPER: as before).
    After Ctrl+R the status text is empty, on duck and on the start-up document, at full and
    half render resolution (real/crst2, crst3, erend1); the Render button and Escape into
    the render show the name and size (real/crender, wrend2 s7). Ours showed them after
    Ctrl+R too. REBORN_KEYRENDER_INFO: as before.
    With Report Render Time ticked, a render begun by Ctrl+R or the Render button ends with
    the Render Report (reportrender.dat) centred on the screen at (485, 357), as in the
    original (real/erend1 s1, rmenu1 s5, wl1 s4); OK or Return closes it, and the screen is
    then the original's (0 pixels over 16 levels). Its paper is white (the 13 rows between
    the art and the bottom bar). Title and time are centred, the numbers right-aligned with
    their ink 7 px inside the totals' rects and 6 inside the per-pixel ones, though every
    text element has the flags 0x63. Numbers of a million or more read "1.02 mil", shares
    two decimals, the time mm:ss. The counts come from the tracer, each pixel's from its last
    tracing: pixels; pixels the antialiasing sweep took; primary rays (from the eye, seven
    per antialiased pixel, and those a hit spawns); shadow rays. On the original's empty
    start-up document every number matches (172800, 958, 179506, 92147, 271653, ...); a
    sphere on it matches in pixels, antialiased pixels, primary and shadow rays (1401,
    182607, 93751); the water plane with a radial light is within 0.01% (21520 / 21522,
    559683 / 559711, 462397 / 462420). Hits, misses and intersect attempts count every object
    a ray is tested against, as the original's: planes by every ray, other objects when the
    ray enters their box padded by 1% before its nearest hit (its k-d tree, read live:
    docs/re-notes/render-report.md). Ground and sphere: 102781 / 193377 / 296158, two
    spheres 102781 / 213177 / 315958, both exactly the original's; water and light
    472539 / 1.57 mil / 2.04 mil against 472514. They had been one per ray (attempts =
    rays). REBORN_REPORT_PERRAY: as before. Window pixels over 16
    levels on the empty document: 1,713, all glyph shading within 0.3 px. REBORN_NOREPORT:
    no report, as before.
    Only a changed document asks. The program tests bit 0 of the document's flag word (Bryce
    3D.exe 0x43aa0f for New: set, the question; clear, Document Setup). A file just opened
    has it set (duck and lighttut ask straight after opening, real/nd_clean and real/dirty_b);
    after Ctrl+S, Ctrl+N opens Document Setup at once and Ctrl+O the file list
    (real/dirty_a). Ours: after a save, New and Open go straight on (the same pictures as
    after Don't Save, 0 pixels apart), and ask again after an edit. Which actions set the bit
    again in the original is not read; in ours any other command, any click outside a dialog
    and any undo step does. REBORN_ASK_ALWAYS: always ask.
    File > Revert to Saved has its own question, "Revert to last saved version?" with Cancel
    and Revert (saverevert.dat's "revert changes" elements, 224 x 50), shown under the same
    test (0x43ad88; unchanged, the file is read again at once). Ours reverted without asking.
    Now: the question; Cancel leaves the screen as it was (0 pixels), Revert reads the file
    again, and after a save there is no question. Its look comes from the dialog file alone:
    the original's could not be captured (Revert has no key and the test rig's menu bar did
    not open). REBORN_REVERT_NOPROMPT: no question.
    A new document is not a changed one and has no picture: in the original, after File >
    New and Document Setup's OK, Escape shows the document white, Escape again the
    wireframe, and Ctrl+N opens Document Setup with no question (real/newesc s3..s6). Ours
    rendered the empty scene on Escape and asked. Now, pixels more than 16 levels from the
    original: new document 228, after Escape 74, after two 228, New again 648 (the dialog's
    digits); what is left on the plain new document is the Keyframe Indicator, dark in the
    original there and grey in ours, and a few pixels of the camera's dotted lines. The
    indicator belongs to the new document, not to the one before: lighttut shows it grey
    and the new document made from it dark (real/keynew). Ours now shows it dark on a new
    document at time 0 (new document against the original: 228 -> 154 pixels over 16
    levels; REBORN_KEYIND_NEWGREY: grey). What turns it grey again there is not known.
    New's Document Setup starts from the open document's size, not from 640 x 480: from
    lighttut (480 x 360) it shows 480 x 360 with 1 : 1.00 selected, and the new document is
    that size (real/keynew s2, s3). Ours started from 640 x 480; now the new document made
    from lighttut is 0 pixels over 16 levels from the original (285,552 before, the whole
    workspace being the wrong size). REBORN_NEWDOC_640: 640 x 480. REBORN_NEW_ESC_RENDER: Escape renders.
    Document Setup opens centred the first time, panel at (443, 351) on a 1280 x 1024 screen,
    and 16 px up and left of that, (427, 335), every time after: three times running on
    duck (real/dset3) and again after File > New (real/newesc s2, s6). Animation Setup and
    the save question open in the same place each time (real/aset3). Ours now does the
    same: second and third opening against the original 293 pixels over 16 levels, as the
    first (292, the digits). REBORN_DSET_NOSHIFT: always centred.
  * Dragging the trackball orbits the camera; the XY, XZ and YZ cross controls move it.
  * REBORN_SCRIPT ("create:sphere;pick:460,320;orbit:40,0;pan:5,5;tab:2;render") drives these
    steps headless together with REBORN_SNAPSHOT.
* Menus come from Data/menus.dat "menu" records: 40-byte items holding a 32-byte name, flags,
  the key equivalent at 33, a modifier at 35 and a four-character command at 36 ("sepr" is a
  separator). Ids below 100 are the Windows menus (File, Edit, Objects, Help); 1xx are the Mac
  copies. The bar appears when the cursor reaches the top edge, as in Bryce.
  The drawn bar (REBORN_DRAWNMENU, or off Windows) uses the public-domain font8x8 glyphs.
* View control: clicking cycles camera view, top, right, front, left, back, bottom, Director's
  View and round again, as real duck does (real/views, seven clicks). Each orthographic view is
  the file's own camera record of that name ("top", "right", ...: 500 units out along its axis, a
  10 degree field of view, its own pan and zoom; Import::view_cameras), so the framing is the
  original's: against real/views at 1280 x 1024 the document differs by 173, 17, 16, 522, 481 and
  810 pixels (off by more than 3) in the six views. The camera is drawn in them (the blue body
  and dotted pyramid, also for duck's camera, whose record carries the "not drawn" bits), the
  three crosses show their second, pale image and the control its own picture for the view.
  A file without those records falls back to an orthographic look along the axis
  (Camera::ortho). REBORN_VIEW_OLDCYCLE: the earlier order (top, bottom, front, back, left,
  right) with that fallback and none of the above.
  Director's View draws the camera even when its record carries the "not drawn" bits (real/views
  s7, duck: its dotted view pyramid crosses the document): 3726 pixels off by more than 3 -> 0.
  Not matched yet: the nano preview in these views (see the nano preview bullet below).
* Nano preview: an 80×60 render of the current view in the control palette's preview box.
* Status: at rest only the time readout shows under the control palette, as on the original.

## Wireframe view (reborn-core::wire)

Matched against the real workspace right after opening (shot.sh, Escape) for oldcanyon,
arrangingobjectscompleted, duck, calypso and lighttut (captures under `real/wf_<scene>/s0.png`,
outside the repo).

* **Depth Cue button.** Real oldcanyon, the display palette's Depth Cue clicked after hovering
  (status "Wireframe / Depth Cue"), then the camera nudged with the trackball (real/dcA without
  the click, dcB with it): the two redrawn wireframes are pixel for pixel the same, and so is the
  button. Ours now changes nothing on that click either; the modern UI and REBORN_DEPTHCUE keep
  our fading of far lines as a toggle.
* **Family colours.** Each object's lines use its family colour: record word 0x1e0 as 0x00RRGGBB,
  with the family number at 0x1dc (`br3::family_colour`, `Object::wire`). Default family grey 85,
  water planes (217, 31, 255), oldcanyon black with a blue family 2, calypso purple 0x640080 and
  blue 0x005fde. REBORN_WIRE_NOFAMILY draws everything in the default colour.
* **Strokes.** Anti-aliased (Wu) lines at half opacity in the family colour, blended over the
  paper, so crossings darken. A pixel is centred on its integer coordinate. Evidence:
  * a centred calypso purple row reads (158, 111, 171) over paper 222;
  * the duck horizon fills row 552 alone.
  REBORN_WIRE_SOLID gives the old solid lines on flat grey; REBORN_WIRE_HALFPX centres pixels at
  k + 0.5.
* **Rasteriser.** Bryce's own anti-aliased line (0x5e1490; x-major 0x5e1020, y-major 0x5e0b60), in
  16.16 fixed point: coverage halved ((255 − f) / 2 and f / 2 of 256 between the two rows), the
  first and last pixels weighted by the fractional span (ceil(x0) − x0, x1 − floor(x1)) so the
  shared end of two segments is covered once, and every pixel blended straight into the image,
  d += (c − d) · a / 256, with no per-object layer. (The per-object layers ours used before were
  making up for full end pixels darkening every polyline vertex.) REBORN_WIRE_OLDRASTER: the old
  line and layers; REBORN_WIRE_BLEND=layers: the new line with layers.
* **Line clip.** Before the rasteriser every line is clipped by 0x5e0860 (called from 0x5d33c0):
  Cohen–Sutherland in single floats on x in [1, w − 2], y in [1, h − 2] (bounds from the bitmap's
  size at +0x18 / +0x1c minus 2, and 1.0 at 0x62c854), the outside end moved in the order x < 1,
  x > max, y > max, y < 1, at most eight rounds. A line on the view's outer rows or columns is
  therefore not drawn: in real lighttut's Director's View the camera's far rectangle lies on the
  view border and none of it shows. Blurred difference: arrangingobjectscompleted 1.82 → 1.68,
  lighttut 1.48 → 1.29, oldcanyon 0.20 → 0.15, thelight 1.09 → 0.77, the rest unchanged.
  REBORN_WIRE_NOCLIP2D: no clip.
* **Ground shadows.** The wire loop 0x5d39f0 runs the object list twice while view +0x1de is set;
  the first run sets +0x1f8 and is the shadow pass. There the line-list add (0x5d30a0) sets both
  ends' world y to 0 after the underground cut (0x5d322b) and draws the segment with the ordinary
  rasteriser in the shadow colour +0x1d0, depth-faded toward +0x1d4 (0xcacaca) like any line
  (0x5d32c5). That colour is the object's (+0x888) moved 0.8 of the way to 0xcacaca, per channel
  in floats of 1/255, truncated (0x5d3fed–0x5d4097; 0.8 = 0x3f4ccccd); a selected object's is
  0xb09090 (0x5d40ae). Ground planes also take the depth fade (their lines go through the same
  add). Blurred difference against the line-clip build: calypso 1.70 → 0.70, duck 0.30 → 0.05,
  oldcanyon 0.15 → 0.08, statue 0.71 → 0.61, arrangingobjectscompleted 1.68 → 1.46, lighttut
  1.29 → 1.22, thelight 0.77 (unchanged). REBORN_WIRE_OLDSHADOW: the earlier fitted shadows (the
  object colour at 0.1); REBORN_WIRE_PLANENOFADE: planes unfaded.
* **Camera.** Its wire (0x52f7c0, vtable 0x627c30 +0x190), gdb at 0x5d322b on real
  arrangingobjectscompleted: the four view rays to a far frame 21.84 units ahead (cut at the
  ground), a lens line from 1 to 2 units ahead of the eye, a square 1 unit ahead with corners 1
  unit out along right and up, and its corners joined to a point 1 unit behind the eye (from
  behind, a square with a cross). Blurred difference, arrangingobjectscompleted 1.46 → 1.37.
  REBORN_WIRE_OLDCAMBODY: the earlier fitted square with diagonals.
* **Group boxes.** Each group (vtable 0x628d30, wire 0x54f1e0) adds its box's twelve edges with
  0x5d4350 through the ordinary line add in its own colour, so at full strength (the half
  strength fitted before the depth fade existed is gone). Blurred difference:
  arrangingobjectscompleted 1.37 → 0.52, thelight 0.77 → 0.64, calypso 0.70 → 0.65, lighttut
  1.22 → 1.17. REBORN_WIRE_GROUPALPHA=0.5: the old rule.
* **Group box corners.** The group wire then adds a triangle across each corner of the box,
  through the points 0.15 (0x628f08) of the way along the three edges meeting there (gdb on
  arrangingobjectscompleted: 36 segments for the two groups holding Cone 1 and Cone 3, 12 for
  the rest). It does so when 0x54d210 finds a direct member whose flags (+0x87c; the record's
  word 0x110) have bit 0x8 set and bit 0x4 clear and that passes its own check (a group
  recursively; other objects' vtable +0x174, 0x5b8fa0, returns true). Thelight's Group 7 holds
  Mesh 1 (0x12000048) and has them too. Blurred difference: arrangingobjectscompleted
  0.52 → 0.23, calypso 0.41 → 0.33. REBORN_WIRE_NOTICKS: none.
* **A mesh in a group box** counts by the box its record keeps (six doubles at 0x294), not its
  vertices. Real thelight's Group 7 is x −33.042..−28.958, y 38.785..41.415,
  z 55.5615..59.4385: Mesh 1's saved box (−2, −1.6316, −1.7523)..(2, 1.6316, 1.7523), placed
  and padded by 1%; its vertices reach only ±1.79 / 1.60 / 1.68. Ours now gives the same box.
  Blurred difference, thelight 0.66 → 0.42. REBORN_GROUPBOX_MESHVERTS: the vertex extent.
* **Locked objects.** When an object or a group above it has flag +0x878 bit 1 (vtable +0xb4 =
  0x575ec0), 0x5d3f02–0x5d3fa0 moves its colour 0.6 of the way (0x3f19999a) to 0xcacaca, per
  channel in floats of 1/255, truncated, and it is drawn at the usual strength; its shadow still
  starts from the unlocked colour. Blurred difference: lighttut 1.17 → 0.69, the rest unchanged.
  REBORN_WIRE_LOCKHALF: the earlier fitted half opacity.
* **Lights linked to a path camera.** statue's two spotlights are children of its camera, which
  rides Path 1. Bryce places them by the camera's place on the path, not its record's stale
  position: gdb at 0x5d322b (segprobe.sh) puts the cone centres at (6.616, 6.894, −2.200) and
  (−8.489, 4.955, −3.512); camera on path + light position · camera matrix gives (6.616, 6.890,
  −2.203) and (−8.485, 4.944, −3.502). With the record's position they sat 7 units lower, which
  is why they had looked hidden; every light is now drawn. REBORN_LINKPATHREC: the record's
  position; REBORN_WIRE_LIGHTHIDE4: the old hidden-light rule (bit 4 of word 0x110).
* **Spotlight outline.** gdb on statue (segprobe.sh) gives each cone light 13 segments. In its
  record frame (light at the origin) they are a hexagon of radius 1 at y −1 with vertices
  (sin 60k, −1, cos 60k), each vertex joined to the next and to the apex (0, 1, 0), then the
  axis (0, 0, 0)..(0, −2, 0); fitted to the segments to 0.001. Blurred difference, calypso
  0.646 → 0.408. REBORN_WIRE_SQUARECONE: the four-sided pyramid fitted before.
* **A light saved selected** (bit 0 of word 0x10c, as for objects) opens selected when no
  object is: real statue opens with Spotlight 1 boxed, its chiclets, and "Spotlight 1" /
  "32 polygons" in the status lines. The count is the light class's vtable +0x180, the one
  the status loop at 0x42ad34 sums: spotlight 32 (0x539aa0), radial light 256 (0x59b070),
  square spotlight and parallel light 6 (0x58a430). Blurred difference, statue 0.607 → 0.370.
  REBORN_NOFILELIGHTSEL: not selected; REBORN_INFO_NOLIGHT: the scene's counts instead.
  Open: the real capture shows the lights where the camera's path puts them at time 0 while
  the view is at time 10 (light 1 projects to (75, 89) of the document, where real draws a
  yellow cone), and gdb, attached later, sees them at the time-10 place. This looks like
  a stale first draw and is not copied.
* **Depth fade.** Every object line moves toward (202, 202, 202) with depth (view flag +0x1df, set
  to 1 at 0x5d21b1 / 0x5d2280 and never cleared, so the Depth Cue button does not touch it). Near
  and far are the camera depths of the eight corners of the scene's world box (0x56dc40,
  0x5d36fc–0x5d3906); t = clamp(trunc(((z0 + z1) / 2 − near) · 0.5 / max(far − near, 1) · 256),
  0, 256) and the colour moves by t / 256 (0x5d327d–0x5d339c). The scene box is the union over
  the scene's list (camera and lights included) of each item's local box (vtable +0x184) taken to
  world by its corners (0x5ca1c0); gdb per item on real arrangingobjectscompleted and calypso:
  planes flat at their height, terrains their whole box, the sun light −1..1 about the origin,
  the camera a unit cube turned by its heading. Near / far, ours against real: oldcanyon
  −81.707 / 947.687 against −81.71 / 947.70, arrangingobjectscompleted −9.611 / 18.011 (equal),
  calypso −1 / 352.766 (equal). Light lines get the same fade and underground cut.
  REBORN_WIRE_NOFADE: no fade; REBORN_WIRE_FADETIGHT: the objects' outlines as the box;
  REBORN_WIRE_LIGHTNOFADE: lights unfaded.
* **Intersect members are dashed.** Real thelight's teal Sphere 2 (word 0x110 = 0x10000060, bit
  0x20 Intersect) leaves short gaps along its lines where only the grey Sphere 0001 below shows.
  Bryce's line routine (0x5e1020 and its y-major twin) tests each body pixel's count of pixels
  still to go against the drawer's mask (word +8): `test esi, mask; jne skip`. The two end
  pixels are always drawn. The view keeps masks 0x20 / 0x10 / 0x8 at +0 / +4 / +8 (0x5d21c2).
  Mask 4, four pixels on and four off counted back from each segment's end, is the one that
  reproduces the capture. Thelight with no mask / 2 / 4 / 8 / 16:
  * blurred 0.423 / 0.330 / 0.269 / 0.364 / 0.419;
  * pixels off by more than 20: 4126 / 5808 / 421 / 4783 / 4199.

  The other six wf_ scenes have no Intersect members and are unchanged.
  REBORN_WIRE_ISECTMASK=<mask> tries another mask (0: solid). Checked on the way and found to
  match real (sphprobe.sh, examples/recxf):
  * 2080 segments per sphere, with the same 33 latitudes (the two pole rings are zero-length,
    and 0x5e1490 draws nothing for them) and the same 32 meridians;
  * the grey sphere under the teal one, segment for segment, in real's draw order;
  * depth fade near / far -3.9785 / 108.657;
  * no sub-pixel offset or scale.
* **Draw order.** Real draws the scene list in order, and a group as its box followed by its
  members (tlprobe.sh, per-object order at 0x5d3ca0). Calypso: the 24 loose cylinders and
  cones, then for each dish group a pink hidden sphere, the group box (36 segments), its two
  cone lights and its blue sphere. The blue dish sphere covers the white top edge of its box,
  which we used to draw last, so it showed as a pale stripe on row 427. Each item is now keyed
  by the record positions on its path from its top-level ancestor (`Scene::wire_order`, br3).
  This order matches real item for item on thelight and lighttut. On calypso the two lights
  fell after the blue sphere, and the hidden sphere after its group's box: a C3dObjList member
  list shares its owner's pointer and comes after the members, and the key took its position.
  Keys now use each object's own (first) record (REBORN_WIRE_POSLAST: as before), and calypso
  matches real item for item too (tlprobe2.sh, matched by t2). The blurred score does not move
  (those strokes do not overlap).
* **Statue's lights.** Real's two cone lights (tlprobe3/4.sh: world matrix at +0x388, segments at
  0x5d30a0) sit exactly where ours do: Spotlight 1 at (6.614, 6.890, -2.200), apex (7.469, 7.360,
  -2.420), same 13 segments (`lightpos` example). Its selection box (it is saved selected) is
  world-aligned around the cone (hdlprobe4.sh: corners projected at 0x5d44f2..0x5d45db for the
  box drawn by 0x5ef749): the bounds of apex, axis end and the radius-1 circle at y -1 in the
  record frame. Ported in `wire::light_box` (REBORN_LIGHTBOX_OWN: the turned box); statue
  0.369 -> 0.283, its one handle at (837, 685) against real's (836, 685).
* **Horizon.** 0x5d4d60 takes the camera's world matrix (0x604cb0 on camera+0x168) and of its
  three axes the height alone: A = right.y, B = up.y, C = forward.y. With hw, hh half the
  document and d = hw / aspect / tan(0.4 fov) (no zoom in it) the left end is
  trunc(f32(hh + (d C - hw A) / B) + pan), the right one trunc(hh + (d C + hw A) / B + pan),
  the first kept as a float before the pan is added, the second in the FPU all along: that order
  decides the row where the horizon lies on a whole one (thelight 144 and 143, its copies with
  another field of view 144 and 144, with another zoom 144 and 143). With |B| at or under 1e-10
  there is none. One formula for level, rolled and pitched cameras: thelight, tlfov, tlzoom,
  oldcanyon (95 to 100), duck, dockworld4 (-96), discogateway and arrangingobjectscompleted all
  give the original's rows (real/kp1, dm2, tz3). REBORN_WIRE_HORIZONCASES: a rule each for level,
  rolled and pitched ones, as before; REBORN_WIRE_HORIZONOLD: the projected ends.
* **Renders place objects by their tracks.** The view draws each object from its record (real
  statue's Sphere 1 on the wireframe's matrix stack), but real's renders place it by its tracks at
  the document's time: torusballet's tori sit between keys at the saved 10.04 s (fractions 0.986,
  0.972) and real's render shows them there. `import_at` imports a second time with the objects'
  tracks evaluated (tracking objects keep their records, as storm's render needs) and keeps each
  changed placement in `Scene::render_poses`; renders take it while the object is where it opened
  (`Scene::for_render`; REBORN_RENDER_OBJREC: records). Sample renders against real's: torusballet
  71 581 -> 28 pixels off, syncrovelo 341 -> 1, eteggs 103 -> 104, lightcompleted 79 -> 78, the
  rest unchanged; all ten compared opening wireframes stay at 0.
* **A document opened on its last frame renders at its saved time** (more exactly: opens as its
  records have it and renders where its tracks put it). Real statue's view opens with
  the camera at 149/15 s (the last frame), but its renders start every camera ray at
  (6.429194132633919, 10.651033338396159, -2.424354835656749) (gdb at the tracer 0x5e3f40 for Ctrl+R,
  real/crays.sh, and Render to Disk, real/dtree_st.sh): the camera path's last node at 10 s, worked
  in doubles as (6.429184, 10.651022, -2.424352), 1.5e-5 behind along the view. The import keeps the
  camera and lights at the saved time (`Scene::saved_time`) and every render takes them while the
  view's camera and lights are as opened (`Scene::for_render`; REBORN_RENDER_LASTFRAME: the view's).
  Statue's render 5430 -> 0 pixels off real's; its opening wireframe stays at 0.
* **Renders take the camera's doubles too.** The camera's own-up test above also gives the
  renderer its doubles where the record's up is tilted. Real's camera rays on calib1 (gdb at
  0x5e3f40, real/crays.sh, 17 digits) start at (9.654466092651733, 5.522847619238653,
  -3.6509911413671103): the doubles give the same to 1e-14 and the singles 3e-7 off; and real's
  first rays fall on its 640/30-pixel grid to 5e-6 of a pixel in the doubles' frame, 5e-5 in the
  singles'. examples/camframe prints our frame. Sample renders against real's: city 100 -> 58,
  skeletondream 26 -> 12, technocity 25 -> 5 pixels off by over 16; calib1..14 and earth 5 -> 11
  (scattered single pixels, left to find).
* **Cloud wind with a keyed wind track.** A Sky_eWindSpeed track that holds a key (252-byte
  record) moves the clouds without sky flag 0x200: the sky_m3 / sky_m9 tests (watertest with the
  flag cleared) render with watertest's wind in real, 214 129 / 207 400 pixels off without it and
  3 / 1 with; wetdune2, calib and earth (key-less tracks, no flag) have none. Real's sun there is
  ours (gdb at 0x5e7091, real/sunp.sh). REBORN_WINDBITONLY: the flag alone.
* **File lights drawn at their record's place.** A light with no lit-volume item was drawn after
  every item. Real draws it where its record is in the scene's list: city's cube light and two
  sphere lights (records 306, 309, 312) go down before Sphere 34 (record 315), whose white lines
  then cross their green (real/rascity9, the line drawer's calls in order). Each such light now
  goes before the first item whose record key comes after its own, carried in
  `Scene::light_made` like a light made in the app (REBORN_WIRE_FILELIGHTSLAST: after every item).
  City's opening screen 38 -> 0 pixels; all ten compared opening screens now match real's.
* **Wire lines from the camera's doubles.** The line ends real hands its line drawer, read to 9
  digits (real/rasall3.sh on city: real/rascity9), sat a constant 3e-4 px right of and 4.5e-4 px
  above ours on every line: a rotation of the view frame, not a shift of the camera. Ours built
  the frame in singles from position and target; the record's doubles (`Camera::hi`) were
  dropped for city because its single camera keeps the world's up (0, 1, 0) where the record has
  the camera's own (0.2042, 0.9526, -0.2257), and the import and the app's stale test compared
  the vectors as stored. They now compare the camera's own up that each gives
  (REBORN_CAMHI_UPSTRICT: as stored), and with the doubles the wireframe works camera space out
  in them (`Projector::cam`; REBORN_WIRE_CAMF32: singles). City's ends now agree with real's to
  2e-6 px on average (3e-5 spread); its edge to x 444.999969 (ours 445.00027 before) starts its
  anti-aliased body on column 445 as real's does. City 49 -> 38 pixels; the other nine opening
  screens stay at 0. REBORN_WIRE_LINEDUMP=9 dumps the ends to every digit.
* **Lights that are off or dark, and square lights made solid.** Real citydesertdusklanding (gdb at
  the line drawer 0x5e1490 on opening, real/rascity) draws every light record as a light. Square
  Light 6 (word 0x110 = 8: switched off, intensity 0) adds its three visible edges just before the
  sphere lights; ours had left switched-off and zero-intensity lights out of the scene. They are now
  lights again, `off` or at intensity 0, and `Light::dark` keeps them out of every render loop.
  REBORN_NODARKLIGHT: left out, as before. Square Light 4 and 5, switched off in a boolean group,
  render as solid pads (C3dCube, see br3's `square_solids`) but are drawn as the parallel lights
  they are: twelve edges, face by face, and the axis from the centre down one box height (thirteen
  segments, `light_solid_edges`), where ours drew a cube's 48-segment lattice.
  REBORN_WIRE_LIGHTSOLID_LATTICE: the lattice, as before. City's opening screen against real's:
  252 pixels off -> 49.
* **Lights in the draw order.** Real draws each light where its record sits in the scene's list,
  so later objects cover its lines (calypso: each dish's rings go over its two cone lights' white
  strokes). Ours draws a light at its lit-volume item (`Scene::light_slots`, matched by the light
  record's pointer); REBORN_WIRE_LIGHTSLAST draws every light last as before. Calypso 0.290 -> 0.283.
* **Negative dashes.** A negative member's two-on, two-off dash is the line drawer's mask 2 on the
  pixels still to go, as for intersect members' mask 4 (arrangingobjectscompleted's umbrella:
  its negative cone over the positive one now matches pixel for pixel). 0.229 -> 0.197.
  REBORN_WIRE_NEGWU: the old Wu-line dashes.
* **Moved origins.** An object whose origin is off its centre (record t1 at 0x164 not zero) gets
  a line from its centre to the origin as the first segment of its wire (tlprobe7.sh: the Beach
  Ball's 2081 segments start with local (0, 0, 0) .. t1). `Scene::origin_lines`;
  REBORN_WIRE_NOORIGINLINE: none. arrangingobjectscompleted 0.197 -> 0.158.
* **Motion paths are drawn as ribbons.** Every C3dPath shows in the wireframe like an object
  (real statue's camera path; gdb on the line adds, real/ltstat; shadow pass and main pass
  both). The line goes through 41 points at even steps of the path parameter (node units;
  ours match real's to 0.01 with `path_eval`), not even in time. Two rails 0.30 apart
  (0x57bbfe, 0x57bc83), a rung at every other point (0x57bd14), and on the last node segment
  a rung at every point after its first (0x57bdfa). Bryce takes the side from a frame along
  the path (0x57ee10); the horizontal perpendicular used here is within about 15 degrees of
  real's. Statue 0.134 -> 0.109. REBORN_WIRE_NOPATHS: none.
  Each path once: statue's C3dPath record comes twice in the file's list, and drawn twice
  its shadow was 5-7 levels too dark (gdb on real's y-major line 0x5e0b60: one blend of
  0xbbbbbb at weight 109 takes paper 222 to 207, real's screen value; a second gave our 198).
  Statue 0.060 -> 0.027. REBORN_PATHDUP: both copies.
- Camera sight lines depth-faded: gdb on real arrangingobjectscompleted shows the camera's rays
  reaching the rasteriser as faded greys (0x66..0x76) like any line the list add (0x5d327d) takes;
  ours were the unfaded 0x5a. The camera body stays unfaded (fading it scored worse). Arranging
  0.040 -> 0.034, others unchanged. REBORN_WIRE_CAMNOFADE: unfaded.
- Cone light box from six points: real statue's spotlight matrix (gdb, matrix stack at view
  +0xc4 during its line adds, lmat.sh) has our axes but origin (6.614782, 6.892208, -2.205331);
  with it, the bounds of apex, axis end and the four cross points (+-1, -1, 0), (0, -1, +-1) give
  real's twelve box edges (boxw.sh) to 4e-6, where the full circle missed by 0.0027. Statue
  0.027 -> 0.026. REBORN_LIGHTBOX_CIRCLE: the circle.
- Camera-linked lights at the last frame: real's origin for that spotlight is the record's centre
  plus exactly the camera's step from the saved time to the last frame (-0.001767, 0.002358,
  -0.004029), axes unchanged; Spotlight 2 likewise (-8.486602, 4.946289, -3.506540). Their frames
  now move with the camera when it is swapped in (Import::camera_lights); their saved positions
  stay. Statue 0.026 -> 0.013. REBORN_LASTFRAME_LIGHTSTAY: frames stay.
- Camera ray colours: gdb at the fade (0x5d328b, rayz.sh) on real arrangingobjectscompleted
  gives each ray's depths exactly as ours; what differs is the colour before the fade. The rays
  are 0x444444 (drawn 0x66, 0x6a, 0x76, 0x75 at t 66, 74, 97, 94), their ground shadows 0xa1a3d2
  at full line weight, dotted (0xaaacd0 .. 0xafb1cf at t 62 .. 96), every channel exact.
  Arranging 0.034 -> 0.015, lighttut 0.009 -> 0.002, oldcanyon 0.012 -> 0.009.
  REBORN_WIRE_CAMOBJCOL / REBORN_WIRE_CAMSHADOWOLD: the earlier colours.
- Camera lens line in dark grey: real lighttut looks straight down it; gdb at the rasteriser
  (0x5e1490, rascen2.sh) shows the 0.06 px lens line drawn in 0x1f1f1f, taking the centre pixel
  from 222 to 137; ours drew it in the body's blue. lighttut now has no pixel more than 3 levels
  off. In arrangingobjectscompleted the same lens line is 0x565656 (rasarr.sh): the lens is
  black, depth-faded like any line (t 110 there). The camera body's and lens's ground shadows
  are the body blue's shadow colour 0xb3b4ce unfaded (0xb2b3ce .. 0xb3b4ce at the rasteriser).
  Arranging 0.015 -> 0.009. REBORN_WIRE_BLUELENS: the lens in body blue;
  REBORN_WIRE_CAMBODYSHFADE: body shadows faded.
* **Lights drop ground shadows.** Real statue's faint yellow cone at the top left of its
  camera view is Spotlight 2's outline flattened to y 0: the light itself (at its gdb-read
  position, tlstatue3) is above the view, and its apex on the ground lands on the cone's tip.
  Shadows use the light's colour before the depth fade, like an object's. Statue 0.109 ->
  0.098, calypso 0.015 -> 0.009. REBORN_WIRE_LIGHTNOSHADOW: none.
* **The depth fade's scene box takes in the lights and the camera's full turn.** gdb on
  real statue's view (+0x1ec / +0x1f0) gives the fade range -3.2549 .. 21.3006, which needs
  each light's -0.5..0.5 cube through its frame and the camera's unit cube turned by its
  whole frame (it looks 47 degrees down); ours is now -3.2560 .. 21.2995. The colour fields
  match real's (line 0x555555, shadow 0xb2b2b2, target 0xcacaca). Statue 0.098 -> 0.069,
  others unchanged. REBORN_WIRE_FADEHEADING / REBORN_WIRE_FADENOLIGHTS: the old box.
  A light's lit volume does not count (real/op_movingsmoker s2). REBORN_WIRE_FADEVOLUMES.
* **The selection box is drawn like any line.** Real draws its twelve edges (0x5d4350; adds
  0x5d44ed..0x5d45d6) through the line-list add, main pass only, in 0xb09090 (view +0x1cc
  at the add, gdb on real statue) depth-faded toward 0xcacaca. Statue's pinkish lines at the
  bottom are selected Spotlight 1's box, from the corner handle at (837, 684). Statue 0.069
  -> 0.060. REBORN_WIRE_OLDSELBOX: the earlier fit, (102, 32, 32) at 0.1.
* **Modern interface checked against classic.** REBORN_MODERN=1 (or F11) shows the same
  workspace frame in a resizable window: duck's opening wireframe snapshot in modern mode
  (800 x 598) equals the classic 1280 x 1024 screen's frame at (240, 232) in every pixel.
  Clicks map back with the inverse of the drawing transform (to_ws: floor((x - dx) / k),
  drawing samples floor((x + 0.5 - dx) / k)); at whole-number scales the two always agree,
  at fractional ones they can differ by one interface pixel. Not yet driven live in a window.
* **Strokes blend into the paper itself.** The document's wireframe is drawn on its own paper
  (tiled from its corner) instead of a transparent layer, and each stroke pixel takes Bryce's
  integer blend (0x5e1230..: pair + (((colour - pixel) * weight) >> 8) on 0x00RRGGBB words in
  0xff00ff pairs; weight 0 skips, 256 copies). The transparent layer rounded every blend and
  was composited again later, leaving crossings 1 to 3 levels light (calypso: 26883 pixels +1,
  7839 +2 against 247 -1). The opaque document is then copied, not blended at alpha 255 (which
  took a level off the paper). Blurred view differences: arranging 0.161 -> 0.040, calypso
  0.283 -> 0.015, duck 0.050 -> 0.004, lighttut 0.132 -> 0.009, oldcanyon 0.066 -> 0.012,
  statue 0.178 -> 0.134, thelight 0.264 -> 0.035. REBORN_WIRE_LAYERPAPER: the transparent
  layer; REBORN_WIRE_CHANBLEND: channel by channel; REBORN_DOC_BLEND: blend the document.
* **The camera in its own view.** Every view draws the document camera unless the camera is
  hidden; the camera view too. Its frame is four corners 25 units out along the rays through the
  view's corners, pan and zoom included, so in camera view the rays and frame lie on the view's
  edges and only the frame's dotted ground shadow shows (gdb on the camera's line adds
  0x5300d4..0x530955, real/camoc: oldcanyon's corners each 25.0 from the eye and on the view's
  corners; its shadow across the bottom of the view now lands on real's, oldcanyon 0.082 -> 0.066).
  Duck, calypso, statue and thelight hide their camera: the draw loop's first test (0x5d3cba,
  vtable +0xb0 = 0x575e70) skips an object whose flag word (+0x878, record 0x10c) has bit 0x4
  or 0x10 (duck 0x28010044: never drawn, real/camduck; oldcanyon 0x20010060 is drawn).
  REBORN_WIRE_CAMOLD: the earlier unpanned frame 21.8 ahead; REBORN_WIRE_NOSELFCAM: no camera in
  camera view; REBORN_CAMSHOWN: ignore the hidden bits.
* **Camera dots.** The camera's dotted rays are the line drawer's mask 1, counted from each line's
  far end, and the rays are cut at y -0.01 like every line of the list (both rays below the eye in
  arrangingobjectscompleted now light the same pixels as real: pixels off by over 40 51 -> 0).
  Blurred 0.158 -> 0.161: the far frame's edge near the ground is a little darker or lighter than
  real's depending on the cut, and depth-fading it with the objects' fade overshoots (0.213).
  REBORN_WIRE_CAMWU / REBORN_WIRE_CAMGROUND: the old dots / cut.
* **Lab preview copied, not blended.** The preview render is laid down as its own bytes: our cube
  preview renders its faces at 50 and 151, real's capture (real/labcube2) shows 50 and 151, and the
  alpha-255 blend we used put 49 and 150 on screen. Preview error cube 1.47 -> 0.67, cone 1.15 ->
  0.70, pyramid 1.15 -> 0.70, torus 1.43 -> 1.13, sphere 1.73 -> 1.39, no selection 1.30 -> 0.99;
  cylinder 1.18 -> 1.39, oldcanyon 2.85 -> 2.96 and group 1.52 -> 1.73, those now a level brighter
  than real on the object. REBORN_LAB_BLENDPREVIEW: the blend.
* **Lab preview samples the pixel corner.** One ray per pixel through its corner, not its centre:
  preview error cube 0.67 -> 0.35, sphere 1.39 -> 0.35, cylinder 1.39 -> 0.49, cone 0.70 -> 0.15,
  torus 1.13 -> 0.23, pyramid 0.70 -> 0.15, no selection 0.99 -> 0.34, group 1.73 -> 1.23,
  oldcanyon terrain 2.96 -> 0.44. Curved faces had led real's by about half a pixel.
  REBORN_LAB_SAMPLE=centre: the centre.
* **Lab preview drawn adaptively.** Bryce's adaptive renderer (4 x 4 cells filled from their
  corners or split, then the antialiasing sweep) draws the preview (gdb, docs/re-notes/lab-preview.md).
  Preview error: sphere, cone, pyramid 0.00, torus 0.02, no selection 0.03, cylinder 0.09, group
  0.14, oldcanyon terrain 0.14, cube 0.28. REBORN_LAB_FULLRENDER: every pixel traced.
* **Cube edge ties.** A ray meeting two cube faces at the same distance takes the later axis
  (z, then y, then x). Real's lab cube preview looks down a vertical edge from the diagonal, an
  exact x / z tie, and shows the -z face there. Cube preview error 0.28 -> 0.01.
  REBORN_CUBETIE_X: x first.
* **Default material grey.** New objects and a selected group open with diffuse colour 127/255
  (0.49803924, read from real's lab dump), not the lab floor's 0.499: the group preview's terrain
  was a level too bright. Preview error group 0.14 -> 0.00, cube 0.01 -> 0.00, cylinder 0.09 -> 0.00.
  REBORN_DEFMAT_499: 0.499.
* **Plane grid order.** Real draws a plane's nine lines along z, then the nine along x
  (tlprobe10.sh on statue); ours did them in pairs (REBORN_WIRE_PLANEPAIRS). Not measurable.
  Statue's grid lines in the top-right corner sat up to a pixel off. Real's rasteriser input on
  opening (rasprobe3.sh, gdb attached before the scene loads) and its view fields (projprobe.sh:
  focal +0x1e4, centre +0x1fc / +0x200, zoom +0x388 / +0x38c; F written from 0x52e150 as
  (w/h) x [+0xb40] x [+0xb38] x 0.5e-5 / tan(0.4 x fov)) showed two causes. The opened view's
  field of view is the camera record's 59.94012 degrees, not its Cam_eFOV track's 60 at the saved
  time (br3.rs: at the saved time the record's fov, pan and zoom are kept; REBORN_CAMSCALARTRACK
  evaluates the tracks). And statue is saved at the end of its animation (10 s of 10, 15 fps):
  real opens on the last frame, 149/15 s, where the camera's tracks put it (6.427417, 10.653380,
  -2.428382), to every printed digit; the lights stay at the saved time (REBORN_LASTFRAME_OFF:
  the saved time). That is what its camera record holds, and every file simply opens as its records
  have it, whatever rides a path included: sulfurplanet put at its end (4 s) and saved (real/fx3), statue
  nudged and saved in the original (real/fx13: 1243 pixels off -> 13) or by us (gz5: 2795 -> 978), the
  ball of bouncingbal moved (9433 -> 174). REBORN_LASTFRAME_TRACKS: on the last frame, as before
  (REBORN_LASTFRAME_ANYCAM: cameras off a path too). dockworld4, saved mid-animation, opens
  with its record's camera. Every plane
  line now matches real's rasteriser input to 0.001 px; blurred difference statue 0.283 -> 0.178,
  the other scenes unchanged. A sphere's own segments also follow real's order: rows
  from the top pole down, at each vertex the ring edge from the previous vertex, then the
  edge up. Blurred difference, before → after: calypso 0.330 → 0.290,
  arrangingobjectscompleted 0.228 → 0.229, lighttut 0.129 → 0.132, thelight 0.269 → 0.274.
  Total over the seven scenes: 1.449 → 1.426. The small lighttut and thelight losses come
  from other remaining differences that the wrong order hid.
  REBORN_WIRE_INDEXORDER and REBORN_WIRE_SPHORDER0 restore the old orders.
  REBORN_WIRE_ORDERDUMP prints the order.
* **Horizon.** Drawn by 0x5d4d60 (colour 0x7fff) only while "hide underground shadows" is on,
  with both end rows truncated to integers (0x5d4e88, 0x5d4eb9): real arrangingobjectscompleted's
  horizon at 499.97 sits on row 499. REBORN_WIRE_HORIZONF: fractional rows.
* **Result** (blurred difference, before the rasteriser → now): oldcanyon 0.845 → 0.197,
  thelight 3.132 → 1.093, calypso 4.446 → 1.695, duck 0.992 → 0.299, statue 0.859 → 0.714,
  lighttut 1.470 → 1.478, arrangingobjectscompleted 2.351 → 1.816.
* **Paper.** The document is transparent. The workspace paper shows through it, tiled from the
  document's own top-left corner: real oldcanyon inside the frame is the workspace tiling shifted
  by (8, −26), and now matches pixel for pixel. Only the 128 frame's edges are drawn.
  REBORN_DOC_WSPAPER continues the workspace tiling instead.
* **Hidden objects.** Objects Bryce hides from the render (0x110 = 1 with 0x20 in 0x10c, usually
  tracking targets) stay in the wireframe in their family colour: calypso's three pink balls
  (family 14, 0xfc078d) and the statue's grey sphere. They live in Scene::wire_only, drawn after
  the others and never selectable. REBORN_WIRE_NOHIDDEN drops them as before.
* **Horizon.** One blue line, (0, 126, 254) at half opacity, where level directions meet the
  image, drawn first. REBORN_WIRE_NOHORIZON hides it.
* **Density.**
  * Terrains: Bryce's height field wire routine (vtable +0x190, 0x554970) takes step =
    max(1, res / N) and draws lines at 0, step, 2 step, ... plus always the last sample row and
    column (res − 1); each line is segments of one step and a closing segment to res − 1, so N = 32
    gives 33 lines a side. Segments are cut where they cross the terrain's clipping band, not
    dropped whole. Blurred difference, old grid → this: arrangingobjectscompleted 2.346 → 2.317,
    calypso 4.930 → 4.516, lighttut 1.456 → 1.440, oldcanyon 1.926 → 1.965 (REBORN_WIRE_TOLDLINES;
    REBORN_WIRE_TLINES forces N).
  * Spheres, tori, cones and cylinders: 32 steps around (and 31 parallels on spheres). On the real
    beach ball the lines 32 adds over 16 land on real lines 89% of the time, those 64 adds 57%;
    on the cones 91% against 26% for 48 (REBORN_WIRE_SPHN, REBORN_WIRE_PRIMN, REBORN_WIRE_COARSE).
  * Meshes: every k-th triangle from the first, k = triangles / 307. Each real capture singles out
    one stride: duck 1243 → 4, statue 5476 → 17, thelight 20088 → 65 (precision 0.76 / 0.92 / 0.88
    against about 0.65 for neighbours), so the divisor lies in (304.4, 309.05]
    (REBORN_WIRE_MSTRIDE). Duck: 1.88 → 0.34. The code has the exact rule (triangle mesh vtable
    0x62c0f8 +0x190 = 0x5bcb80): stride = max(1, trunc(triangles × 0.01 × (1 − (N − 1)/127)⁴)),
    triangles / 306.2 at N = 32 and / 125.5 at N = 8; ours now uses it (REBORN_WIRE_MSTRIDEFIT: the
    fitted divisors).
  * Planes: 8 cells a side over local −5..5. Against the real duck's grid that scores F1 0.988;
    the old 10 cells over ±20 scored 0.19 (REBORN_WIRE_PLANE=cells/2,extent).
* **Ground shadows.** Every stroke is also dropped straight down onto y 0 and drawn under
  everything at opacity 0.1 in its own colour. Real duck shows a grey copy of the duck and a pale
  pink copy of the raised water-plane grid under them; real calypso shows blue bands under the
  floating terrain and filled ellipses under the dishes. Fit on duck / calypso (blurred diff):
  ground y 0 gives 0.24 / 1.68, y −0.5 0.40 / 1.81, y 0.5 0.40 / 1.85; opacity 0.15 gives
  0.27 / 1.72, none 0.34 / 1.99. Strokes lying on the ground are their own shadow and are
  skipped (a ground plane would otherwise darken itself). Strokes reaching below the ground
  are skipped too: oldcanyon's terrains reach under y 0 (14.88 with them, 14.20 without).
  REBORN_WIRE_SHADOW=<alpha>[,<ground y>] (0 hides them), REBORN_WIRE_SHBELOW keeps the
  below-ground strokes. Cost: oldcanyon 13.75 → 14.20, where the shadow adds to a terrain band
  that is already too dark (see the opacity item below); arrangingobjectscompleted 1.22 → 1.25,
  statue 0.207 → 0.221.
* **Near clip.** Bryce's line list (0x5d33c0) cuts each segment in camera space (the view's
  matrix +0x148, whose rows have unit length: gdb on real oldcanyon) where its depth crosses 0.5
  (0x62c6b8), before the perspective divide; ours clips at 0.5 units in front of the eye. It
  replaces the quarter-distance plane fitted before to oldcanyon, whose near terrains are in fact
  removed by the ground cut below. Blurred difference, old → new: oldcanyon 0.964 → 0.845,
  thelight 8.052 → 3.132, arrangingobjectscompleted 2.317 → 2.351 (others unchanged).
  REBORN_WIRE_NEARREL=<fraction of the camera's distance from the origin> (0.25 was the old
  rule), REBORN_WIRE_NEAR=<units>.
* **Underground cut.** With the display option "hide underground shadows" on (Bryce's default),
  the line-list add (0x5d30a0) drops every object segment whose ends are both below world
  y = −0.01 (0x62c6e0) and cuts one that crosses it (0x5d3151–0x5d3227); the option sets the
  view's flag +0x1dd (0x409721, toggled at 0x41455c, string 0x62f72c). gdb on real oldcanyon: 173
  of the first terrain's 681 segments pass. Blurred difference without → with: oldcanyon
  1.965 → 0.964, calypso 4.516 → 4.446, lighttut 1.440 → 1.476. REBORN_WIRE_UNDERGROUND: no cut.
* **Measuring aids.**
  * REBORN_WIRE_ONLY=<i> draws one object (−1 for none).
  * REBORN_WIRE_DEPTHDUMP=<file> writes the per-pixel camera depth as f32.
  * Examples: `wireobjs` (per-object line precision against a capture), `wirecam`, `families`,
    `camposes`.
* **Result.** Blurred mean difference inside the document, old → new:
  * oldcanyon 20.2 → 7.81
  * arrangingobjectscompleted 2.00 → 1.16
  * duck 2.86 → 0.21
  * calypso 4.90 → 1.68
  * lighttut 1.62 → 0.51
* **Zoom buttons.** One zoom-in click divides the camera's 2D zoom by 1.5 (zoom out multiplies):
  real oldcanyon saved before and after one click stores 0.60150 then 0.40100. Ours used to
  multiply by 1.25, which zoomed out. REBORN_ZOOMK=<k> for another step, REBORN_ZOOMBACK for the
  old direction.
* **Formerly open, since matched.** Lighttut's lighthouse box and the group boxes (Group
  boxes below), arrangingobjectscompleted's terrain shadows, calypso's cone lights and
  oldcanyon's missing terrain rows (Underground cut): the opening screens of lighttut,
  calypso, arrangingobjectscompleted, oldcanyon, duck, statue, thelight, tlzoom and tlfov all
  match real's real/wf_ captures to the pixel (rechecked 2026-12-15).

## Selection in the wireframe view (docwindow.dat chiclets)

Matched against real captures of duck with the Create palette's ellipsoid just clicked
(`real/sel/s1.png`) and arrangingobjectscompleted with the umbrella group picked
(`real/sel2/s1.png`), outside the repo.

* **Box and handles.** The selection's bounding box is drawn in faint lines ((102, 32, 32) at
  opacity 0.1: −12, −19, −19 on paper 222), with a black 3 × 3 square on each of its eight corners
  and a 77 grey one on each of the six face centres. A handle sits at floor + 1 of its projected
  point. All 14 handles of the new ellipsoid land on the real pixels. The box is world-aligned,
  around each selected object's own (turned) box; a terrain's own box is its whole unit cube,
  not the span of its heights. Real oldcanyon, a terrain picked at screen (640, 560)
  (real/akoldsel s1): all six visible handles and the attribute icon column land on real's;
  the terrain's turned box put the corners 35 px off and the icons 45 px high (view difference
  0.667 -> 0.119). REBORN_SELBOX_OWN: the object's own box; REBORN_SELBOX_FIT: a terrain's
  heights. The view fit keeps each object's own box (`object_own_box`).
  Selecting does not change the Keyframe Indicator (real/akoldsel: s0 and s1 identical there),
  and the status shows the selection's name (blank for oldcanyon's unnamed terrain) over its
  polygons, "524288 polygons", as ours.
  REBORN_WIRE_NOHANDLES hides them.
  Across, a handle's floor is of the point worked in doubles from the camera's own doubles. In a
  new document the camera's matrix, read live (real/np_new, view +0x148) and the same in the
  scene files, has 0.7071067811866524 and 0.7071067811864427 where the sine and cosine of 45
  degrees would be equal, so a point on the diagonal plane through the camera falls 1e-11 px
  to one side of the centre column: of a new ellipsoid's four handles there the two far
  corners sit at x 700 and the others at 701 (real/keyind2 s1). In singles all four project
  to exactly 240.0 and ours drew all at 701. New ellipsoid in a new document, pixels over 16
  levels: 13 -> 1. REBORN_HANDLE_F32: singles, as before.
* **Chiclets.** The 17 × 15 "<name> chiclet" images of docwindow.dat, 13 apart, in the order
  attributes, family, link, target, material, then edit (seen on a light), ungroup (seen on the
  group) and land down / up (objects off the ground). The family one carries an 8 × 8 swatch of
  the family colour at (3, 3). The column starts 6 right and 1 below the box's rightmost corner
  handle and stays inside the document, 3 px from its right edge, 2 from its bottom and 5 from
  its top (real/selplain, duck's skull selected, one capture; REBORN_CHIC_TOP2: 2). Column
  mean difference from real 1.8. The anchor corner rests on one capture. REBORN_NOCHICLETS hides
  them.
  Their opaque pixels are the pictures' own values (copied, not put through the packed blend
  that takes a level off at alpha 255): on a new ellipsoid's five chiclets (real/attr s1,
  1,139 pixels) 217 pixels differed by one level before and 9 do now, at translucent edges
  over wire lines. REBORN_CHIC_BLEND: as before.
  While the Object Attributes or Family popup opened from a chiclet is up, that chiclet wears
  a white frame, 10 x 10 and one pixel wide, 2 px inside its corner (real/attr and real/fam:
  with the pointer parked away, those 36 pixels are all that changes outside the popup and
  its shadow). REBORN_CHIC_NOFRAME: none. Both popups' shadows follow the dialogs' rule (see
  the drop shadow notes): against the original no pixel of either shadow margin is more than
  3 levels off. Whole screen against the original, pixels over 3 levels: new ellipsoid 0
  (any difference 2,158 -> 1,950), Family popup 279 -> 243 (its caption's system font),
  Object Attributes 1,428 -> 951 (field digits and the name's selection), of which 477 were
  the "Absolute Coordinates" label, whose ink is 191 and was drawn 200 (REBORN_ATTR_ABS200).
* **A selected mesh** (real duck, the skull picked at screen (660, 560), real/selplain; whole
  screen 22,761 pixels more than 3 levels off before):
  * The selection's red is 0xff0000 before the depth fade (gdb at the rasteriser 0x5e1490,
    real/selras: 0xf52424 near to 0xf22f2f far). 22,761 -> 10,593. REBORN_WIRE_SELOLDRED:
    (220, 30, 30).
  * The box and handles sit on the box stored in the mesh's record, 2% larger than the
    vertices' span here. 10,593 -> 1,312. REBORN_SELBOX_MESHVERTS: the vertices' span.
  * With the column's top margin above: 1,312 -> 0.
  * The same three on the other selection captures, whole screen: oldcanyon's terrain
    (real/akoldsel) 2,549 -> 383, arrangingobjectscompleted's umbrella group (real/sel2)
    17,434 -> 11.
* **Selection rectangle** (real duck, real/marq and marq2; ours had none). A press on empty
  space in the wireframe and a drag draw a rectangle that inverts the pixels under its
  one-pixel outline (33 on paper 222, 45 on 210); the selection stays until the button comes
  up, then the objects whose box centres lie inside become the selection. From (400, 330): to
  (900, 700) the skull and the water plane ("2 objects" / "1244 polygons"), to (1000, 500) the
  skull alone (its centre projects to (629, 493)), to (1000, 470), (470, 400) and (430, 780)
  nothing. A click without a drag selects nothing. Whole screen against real, pixels more than
  3 levels off: mid-drag 3, after each of the five 1 to 4. REBORN_NOMARQUEE: a press on
  empty space deselects at once.
  * With Shift the rectangle toggles what it covers: the skull selected, Shift-drag from
    (400, 330) to (1000, 720) leaves "Water Plane 1" alone selected (real/marq3 s5; ours 0
    pixels off). REBORN_MARQUEE_NOSHIFT: no rectangle with Shift.
  * Objects of different families selected together show a (0, 1, 0) family swatch.
    REBORN_FAMILY_FIRST: the first object's colour.
  * Shift-click on a selected object takes it out of the selection (the skull, leaving
    "Water Plane 1" / "1 polygons"), as ours did.
  * A selected plane has a flat box on its grid square, with handles and the chiclet column
    (land down for the plane 0.64 up): ours had none, 3,236 pixels off -> 0.
    REBORN_SELBOX_NOPLANE: none.
* **Dragging an object** (real/marq3: nothing selected, press on the skull at (660, 560), drag
  by (100, -40), let go).
  * The pressed point stays under the cursor: the selection moves in the plane through the
    surface point under the press (depth 18.39 here), not through its centre (14.47, which
    left the handles 18 to 22 px short). All eight visible handles land on real's.
    REBORN_DRAG_CENTREDEPTH: the centre's depth.
  * The status text stays as it was until the button comes up ("5 objects" / "2324 polygons"
    mid-drag, then "Mesh 2" / "1243 polygons"). REBORN_INFO_DRAGLIVE: updated at once.
  * Whole screen: mid-drag 34,077 pixels more than 3 levels off -> 9,060, let go 47,087 ->
    11,535 (document mean difference 0.22 and 0.27 levels). What is left is the skull's lines
    a fraction of a pixel apart; a drag depth 0.5% either way doubles it. Open.
* **Nudge keys** (real duck's skull selected, real/keys and keys2; ours had none). The arrow
  keys and Page Up / Page Down move the selection half a unit along the world axes: Right +X,
  Left -X, Up +Z, Down -Z, Page Up +Y, Page Down -Y; Shift+Right a whole unit, Alt+Right the
  plain half, Ctrl+Right nothing. Each is one undo step (Ctrl+Z after Right, Up takes back
  the Up). The status text is empty after a nudge and back after Undo. Whole screen against
  real, pixels more than 3 levels off: Right 0, Right Up 0, then Undo 0; Left 0, Down 0,
  Page Up 8, Page Down twice 0, Shift+Right 0, Alt+Right 0. REBORN_NONUDGE: no nudge keys.
  REBORN_NUDGE_INFO: the status text kept. Shift with the other keys and Alt with them were
  not captured and follow Right.
* **Selection box under the ground.** Its edges take the underground cut like any line (the
  skull nudged half a unit down: 1,611 pixels off -> 0). The same cut takes oldcanyon's
  selected terrain (real/akoldsel) from 383 to 15 and leaves the umbrella group (real/sel2) at
  8. REBORN_SELBOX_UNDERGROUND: uncut.
* **Selections off the view** (real duck, Tab through its objects, real/tab s1..s4; Mesh 1
  and Sphere 1 lie off the left edge). Whole screen against real, status text aside:
  Mesh 1 4,002 pixels more than 3 levels off -> 1, Sphere 1 3,552 -> 1, Water Plane 1,
  Mesh 2 1.
  * A box wholly outside the view puts the chiclet column 5 px in from the document's left
    and top (ours kept it by the left edge at the box's height). REBORN_CHIC_OFFVIEW: as
    before.
  * A motion curve is cut at the ground like any line and a key under the ground is a 3 x 3
    blue ring, not a solid square (Mesh 1's path lies 1.3 units under it: real shows two
    rings and no curve, ours drew a dark line across the view).
    REBORN_MOTION_UNDERGROUND: uncut and solid.
  * A linked object that keeps its place on its parent has no motion curve of its own (Sphere 1,
    linked to Mesh 1, keyed at 0 and 10.08 s; ours drew the curve its parent carries it along).
    REBORN_MOTION_WORLD: as before. Its key square is there, though: discogateway's spheres on
    Sphere 13 show theirs (real/dm2), Sphere 1's only lies off the view.
    REBORN_MOTION_RIDEHIDE: none, as before.
  * Which handle the chiclets stand by (0x5ef3b5..0x5ef46c): of fifteen, the six face centres
    (-x +x -y +y -z +z), then the corners (lo lo lo, hi lo lo, lo lo hi, hi lo hi, lo hi lo,
    hi hi lo, lo hi hi, hi hi hi) and one that is never placed and stays at 0, 0; the last one at
    least as far right as all before it. Those less than 0.01 before the eye are left out. The
    column stands 5 px right of it, kept 5 px inside the left edge and 20 inside the right, its
    top 5 and 95 inside the top and bottom (real/tz1..tz5, hg2, tq5, mk8).
    REBORN_CHIC_TOPMOST: the topmost of the rightmost, as before.
  * Keys that do not move still show, all on one spot, with no curve: real kairock's cube
    (position keys at 0 and 6.66 s in one place) selected has one pure blue 3 x 3 square on
    its centre, from the key-node handle class (vtable 0x62cfc8, draw 0x602290: colour 0xff)
    (real/kair s0; deselected, real/kair1, none; neither its role bit nor the document's
    word 8 changes it, real/kair0, duckd). REBORN_MOTION_NOSTILL: none. Key squares go down
    before the objects (the cube's red line crosses the square's middle row, red at half
    over blue) and at floor + 1 of the point in doubles, like the handles; REBORN_MOTION_
    KEYSLATE: last and in singles. The handles' row is taken in doubles too (the cube's
    centre is level with the camera: singles put its middle handles a row low);
    REBORN_HANDLE_F32Y: in singles. kairock against real: 18 pixels off -> 0.
* **Duplicate** leaves the status text empty (real/keys s7, Ctrl+D with everything
  selected: 1,335 pixels off -> 291; real/tab3 s5, Mesh 2 and the Water Plane: 0). Open in
  the first: a copy of a linked or moving object is neither in ours, so the copies show a
  group chiclet (270 pixels) and no key rings (21).
  REBORN_DUP_INFO: the copies' text.
* **Tab** (ours had no Tab in the main window). Real keeps a counter over the objects, in
  object order and around; Tab steps it and selects the object it lands on, Shift+Tab adds
  that object to the selection. The counter is its own: a click or Select All does not move
  it. Real duck (Mesh 1, Sphere 1, Water Plane 1, Mesh 2): from a fresh document Tab gives
  Sphere 1, Water Plane, Mesh 2, Mesh 1, Sphere 1 (real/tab), so it starts on the first object
  and steps before it selects; after Select All, Tab gives Sphere 1; after a click on Mesh 2,
  Shift+Tab adds the Water Plane, not Mesh 1 (real/tab3). The status text keeps what it
  showed. Whole screen against real over 16 steps of four captures (real/tab, tab2, tab3,
  keys s5): 0 or 1 pixel each. The counter starting over with each document is assumed
  (every capture is a fresh start). REBORN_NOTABSELECT: no Tab.
* **A turned sphere or cone in a selection box** counts by the points Bryce's box function
  merges for it (the sphere's 25 x 24 grid, 0x59c480; the cone's ring and apex, 0x538f20; the
  same points the group boxes use), not by its cube's corners. Real duck's Sphere 1 with the
  Water Plane (real/tab s6): the box's top corners at (404, 569), (585, 615), (917, 590),
  ours with the cube's corners (404, 568), (585, 613), (917, 588); whole screen 4,273 pixels
  off -> 1. One capture, with the disassembled box functions. REBORN_SELBOX_CUBEPTS: the
  cube's corners.
* **Chiclets of several objects** (real/tab2 s4, s5; tab s6; keys s6; marq s5).
  * Several meshes keep the edit chiclet (Mesh 2 with Mesh 1: A, family, link, target, M, E,
    G, land; ours had no E). REBORN_EDIT_SINGLE: one object only.
  * No group chiclet while a selected object is linked to a parent: Sphere 1 (linked to
    Mesh 1) with the Water Plane, with both meshes, and everything selected show none; Mesh 2
    with the Water Plane and Mesh 2 with Mesh 1 (the parent) show it. Select All against
    real: 270 pixels off -> 0. REBORN_GROUP_LINKED: shown.
* **View keys** (ours had none; real duck, every digit, `-`, `=`, `` ` ``, space and the
  letters a to m pressed in turn from a fresh document, real/pk1, pk2). 1 is the camera view,
  2 from top, 3 from right, 4 from front, `` ` `` Director's View; 5 to 0, `=` and space do
  nothing. The status text is empty after a view key, also when that view was up already.
  Whole screen against real, pixels more than 3 levels off: 1 623, 2 91, 3 11, 4 14,
  `` ` `` 3. Open in the first: after 1 real has a faint line (197, 197, 208) two rows high
  across the document at y 338, which is not there before the key and not in ours.
  REBORN_NOVIEWKEYS: none. REBORN_VIEWKEY_INFO: the text kept.
* **Zoom keys.** `-` and `+` are the zoom out and zoom in buttons, 1.5 times a press about
  the view's centre: real duck's top view grid is 98, 66, 44 px wide after 2, `-`, `-`, then
  66 and 98 after `+` twice; the front and camera views alike (real/pk4). `=` alone does
  nothing. Against real: camera view 0 and 0; front 8; top 338, 141, 334, 603 (line
  differences of that view). The status text is empty after them in every capture, each of
  which has a view key first; that the zoom key empties it by itself is assumed.
* **Boolean role keys**, for a selection: n Negative, i Intersect, p Positive, o Neutral
  (real duck's skull, real/pk2, pk3, pk6, pk7, pk8). n draws it dotted and i dashed, shadow
  included, in a group or not; p and o solid. The Attributes dialog opened after p shows
  Positive, after i then o Neutral. A second n changes nothing, the status text is empty
  after each, and they are no undo steps: Ctrl+Z after n, n, i, p, i leaves the dashes and
  only brings the status text back (ours does the same when there is nothing to undo;
  REBORN_UNDO_NOINFO). Against real: n 0, n n i 0, p 0, i 0, then Ctrl+Z 0, o 0 pixels.
  REBORN_NOROLEKEYS: none. REBORN_WIRE_ROLEGROUPED: dashes only for group members;
  REBORN_WIRE_SHSOLID: solid shadows, both as before. A file's ungrouped object keeps its
  role (as group 0, which renders leave alone): real duck with its skull's word 0x110 set to
  0x10 opens with the skull dotted (real/duckneg s0), ours 3,741 pixels off -> 0.
  REBORN_FILEROLE_DROP: dropped, as before.
* **Time/Selection palette.** The time palette's file (timepalette.dat) holds both: the
  containers "time controls" and "key controls" are placed, "selection container" and "vcr
  container" are not (bit 0 of the kind). The button at the right end ("page flip") and the s
  key swap the two pairs: toggled once ours is 1 pixel off real/sp1 s1, twice 1 pixel off s0.
  What is put away takes no pointer and the Keyframe Indicator is not drawn. REBORN_NOPAGEFLIP.
  * Under the pointer an icon or arrow shows its own picture over the background at half
    weight, steady (real/sp1 s2..s24: fitted weight 125..128 of 256 for all 20, residual under
    half a level); the toggle shows "page flip prelite" whole. With the help text ("Select" /
    "Volumetric Slabs" and so on, from the file) all 24 pointer positions are 0 to 25 pixels
    off, the 25 a row of the Slabs picture. REBORN_SELPAL_NOHOVER.
  * A one-line help text with a descender ("Select Options…") sits higher by the descender's
    depth, so the ink box's foot stays put, not the baseline: 720 pixels off before, 1 after
    (real/sp1 s19). REBORN_HELP_NODESC.
  * A type icon selects every object of its type and does nothing when there is none
    (real/sp4 s5, s6; real/sp2 s2, s3). The large arrows step through the types the scene has,
    in the icons' order and round again, to the first object of the type; the small arrows
    step through the objects of the selection's type, round again (real/sp4, real/sp5). What
    is current is the selection's type, not a counter (real/sp7). Replayed in ours, the 17
    steps of real/sp4 give the same status text at every step. REBORN_NOSELPAL.
  * The triangle opens Select Camera (grey), Select Meshes, Select Groups (grey), Select
    Inverse, Select All, Select None, Alternate VCR Mode: the same box as real/sp3 s4.
  * Solo Selection (the ball between the arrows) shows only what is selected at the click,
    with its shadow, in the wireframe and in the small preview, until clicked again; with
    nothing selected only the horizon is left and the preview is the sky. The ball is then the
    picture "solo mode" (red). It stays on through the palette toggle, the arrows do nothing
    while it is on, and the selection is as it was afterwards. Ours against real/sp8 s2, s3,
    s5, s9, s11: 3, 0, 3, 0, 0 pixels. REBORN_NOSOLO. Not probed: a render, and clicks in the
    document, while it is on.
  * Select Meshes opens a submenu when the pointer comes to it: Select All Meshes, a line,
    then each mesh by name, flush against the menu's right edge with its top at the row's,
    the row staying lit and marked by a 4 x 7 arrow (real/sp6 s7, s9). Choosing Mesh 1 gives
    "Mesh 1" / "824 polygons", Select All Meshes "2 objects" / "2067 polygons", as real/sp9 s6
    and s10 (ours 1 pixel off s6; status text and document the same on s10). The menus' text
    itself is smoothed in ours and not in the Wine rig, about 2,600 pixels on this menu.
  * Alternate VCR Mode (ticked in the menu while on, real/sp10 s22): the large arrows step
    through every object in the scene's order and round again, starting as the Tab key does
    (Sphere 1, Water Plane 1, Mesh 2, Cube 1, Cube 2, Mesh 1, Sphere 1 in real/sp10 s8..s14);
    the small arrows step through the families, selecting all of each (Water Plane 1, then
    "5 objects" / "2335 polygons", and so on, s17..s21). Replayed in ours the 17 arrow steps of
    real/sp10 give the same status text every time, and the whole screen is 0 pixels off in
    each (with the new objects' line colour below). Assumed: that Tab and these arrows
    share one counter, and that the selection's family is what is current. REBORN_NOALTVCR.
  * The small arrows do nothing while several objects are selected (real/sp11 s9).
  * In Solo mode what is hidden cannot be clicked (a click on the hidden skull deselects,
    real/sp12 s4), Tab still steps and Delete removes the selection while the mode stays on
    with what is left (s9, s10). The 11 steps of real/sp12 replayed in ours are 0 to 6 pixels
    off (31,000 to 49,000 in three of them before). REBORN_SOLO_PICKALL.
  * The Families icon opens a menu of the families in use, the camera's among them: "Default
    Family", "Family 3", "Family 17" for the duck, the same box height as real/sp3 s6 (3
    pixels wider, the font). Choosing one selects its objects: Default Family with two cubes
    added reads "5 objects" / "2335 polygons" as real/sp10 s5. Choosing the camera's family
    does nothing in ours, which cannot select the camera.
  * Stones and lights are types too (real/sp13: a stone and a radial light added to the duck).
    The Stones icon selects the new stone, Radial Lights the light (s4, s5); Next over and
    over gives Water Plane 1, Stone 1, Sphere 1, Radial Light 1, Water Plane 1 (s10..s14); the
    stone is not in the Select Meshes menu (s7). Replayed in ours the status text is the same
    in 10 of 13 steps (the other three read the stone's polygon count, which is random) and
    the screen outside the stone and the preview is 0 pixels off. A light icon selects every light of
    its type (two radial lights: real/ml1 s4). REBORN_SELPAL_NOSTONE,
    REBORN_SELPAL_NOLIGHTS.
  * Not done: Select Camera and Select Groups (grey in every capture); stones and symmetrical
    lattices loaded from a file are not told apart from meshes.
* **The land chiclet of several objects.** It goes by the first selected object in the
  scene's order, not by the lowest point of them all. Real duck: a new cube on the ground
  selected with a second one raised four Page Ups has none, where the raised one alone has it
  (real/sp11 s8, s6; ours 0 pixels off both); both meshes, the sphere and two new cubes on the
  ground have it (real/sp10 s5: 211 pixels off before, 0 now). Six earlier selections of
  several objects draw the same as before. REBORN_LAND_UNION.
* **A new object's line colour.** New objects are in the Default Family and drawn in its
  (85, 85, 85); ours drew them in (90, 90, 90). Solving real's pixels for the colour where two
  new cubes' lines lie over the duck's paper gives 85.1 in each channel (real/sp10 s8). One
  stroke differs by 2.5 levels, under the comparison's threshold, so it only showed where lines
  cross: the sphere over two unselected cubes was 580 pixels off (real/sp4 s7) and is 0; three
  Alternate VCR steps were 48, 45, 55 and are 0, and at a threshold of 1 level 2,294 pixels
  became 1. REBORN_NEW_WIRE90.
* **A new light.** It becomes the selection (real/sp13 s2: made while a stone was selected,
  the light is selected and the stone is not; ours kept the stone), it is named "Radial Light
  1" and so on and the status text reads its name over its polygon count (ours had no name and
  showed the scene's counts), and selecting anything else deselects it (s10..s12; ours showed
  it selected again whenever no object was). REBORN_LIGHT_KEEPSEL, REBORN_LIGHT_NONAME,
  REBORN_LIGHT_STICKY.
  A light made in the session also counts in the totals ("6 objects" / "2580 polygons" for
  the duck with one, real/sp14 s2), takes its turn with Tab where it was made (s4..s9), is
  selected by a click on it (s10) and deleted by Delete (s11), and while selected its ground
  shadow is the selection's and its box and handles are drawn over it, not under (s1: the
  document 1,133 pixels off before, 0 now). The 11 steps of real/sp14 replayed in ours:
  status text the same in all and the document 0 to 25 pixels off, where four steps were
  7,000 to 23,000 off.
  Several lights, and lights with objects, are selected together. Real duck with two new
  radial lights: the Radial Lights icon turns both red inside one box, the status text reads
  "2 objects" / "512 polygons" and the chiclets are A, the lights' yellow, link, target, M,
  E, G and land (real/ml1 s4); Select All reads "6 objects" / "2836 polygons" with both red
  (s7), and Delete then leaves an empty document reading "1 objects" / "0 polygons" (s8).
  With Shift held, Tab after Tab adds the water plane, Mesh 2, one light, the other and
  Mesh 1 to Sphere 1 (real/ml5 s5..s10); two lights with Mesh 1 show a black swatch and no E
  (real/ml2 s11). Replayed in ours: real/ml1 steps 1 to 5, 7 and 8, the ten steps of
  real/ml5 and the first ten of real/ml2 are 0 pixels off over the whole screen (ml1 s4, s7
  and s8 were 4,426, 3,603 and 4,294 off). `xdotool key shift+Tab` is not reliable in the
  rig: the original reads Shift after the rig has let it go, so some presses replace the
  selection (real/ml1 s6, ml2 s12, s13, ml3, ml4); real/ml5 holds Shift down across the
  presses and every one adds. The box and handles are drawn over unselected lights as well
  (real/ml5 s5: the box's faint edge crosses the lights' yellow; 105 pixels before).
  REBORN_LIGHT_SINGLE, REBORN_SELA_NOLIGHTS, REBORN_WIRE_HANDLES_SELLIGHT.
  Not done: Shift and a click on a light. (Moving and the other edits: see "Edits reach
  lights" at the end.)
  A file's lights behave the same. Real duck saved with a spotlight and a square spotlight
  and opened again (real/fl1): Tab over and over gives Sphere 1, Water Plane 1, Mesh 2,
  Spotlight 1, Square Spotlight 1, Mesh 1 (s1..s6), the lights where their records stand
  among the objects'; Select All reads "6 objects" / "2362 polygons" with both red (s10) and
  Delete then leaves "1 objects" / "0 polygons" (s11). The eleven steps replayed in ours are
  0 pixels off over the whole screen (steps 4 to 7, 10 and 11 were 3,900 to 18,900 off). A
  deleted file light's record leaves the file at the next save: that scene with Spotlight 1
  deleted in ours and saved opens in the original with the square spotlight alone, and its
  five Tab steps there and in ours are 0 pixels apart (real/fl3). A file's light with a lit
  volume object is not deleted. REBORN_FILELIGHTS_FIXED.
  Lights made in the session are saved. Before, they were left out of the file: the duck with
  a new radial light, saved and opened again, had none. Each is written as a copy of a light
  of its class from the file or the Bryce folder's scenes, with the fields and the material
  the original gives a new one (`br3::save_new_light`, `br3write::new_light_material`: read
  from real/rad_s, spot_s, sq_s and par_s, the duck saved by the original with each kind).
  The duck with a new radial light, spotlight or parallel light saved from ours opens in ours
  as it was (0 pixels) and in the original as the original's own screen after making that
  light, but for one pixel of the small preview (real/fo_rad, fo_spot, fo_par against
  real/rad_s, spot_s, par_s s1). A light's selected bit is written too. A new square
  spotlight is saved only when the file or the library has one to copy (the sample scenes
  have none): a message says so. A light edited in the Light Lab is saved with a new light's
  falloff word. REBORN_NOLIGHTSAVE.
  The file writer no longer moves the document-settings block when records are added: with
  it moved, the original opened any scene saved from ours with a new object or light in a
  small 640 x 480 layout (real/fo_sph; real/fo_sph2 with the block left in place opens as
  usual, the new sphere there, 47 pixels from ours). REBORN_DOCMOVE.
  A new object or light is saved as the original saves a new one, not as the object its
  record was copied from: without that object's Locked and Show Origin bits (record words
  0x10c bit 1, 0x110 bits 1 and 2; REBORN_NEWREC_FLAGS), with one-key tracks, the shear and
  origin ones zero (the duck's Sphere 1 has two keys in each and a moved origin: the new
  sphere opened in the original with a blue dot in it; REBORN_NEWREC_TRACKS), and, while it
  still has the material it was made with, with a new object's material (the copy showed
  dark blue in the small preview once reopened; REBORN_NEWREC_MATERIAL). Read from
  real/famsave and real/lock1, the duck saved by the original with a new ellipsoid. The duck
  with a new sphere saved from ours: ours before saving against ours reopened 0 pixels (was
  36), the original opening it against ours 1 pixel of the small preview (was 47; real/fo_sph6).
  A new object's material edited in the Materials Lab is still the template's with the
  edited channels written over it.
  A new square spotlight is saved from a parallel light's record under the class
  "C3dPyrLightType" and the root-list tag 'pyrm': the original's two records differ only in
  names and pointers (real/sq_s, par_s). The duck with one saved from ours opens in the
  original as its own screen after making one, but for the preview pixel (real/fo_sq).
  REBORN_NOSQSAVE.
  A record copied from a library scene comes from one in the file's byte order: a torus
  copied into the duck (a Mac file) from a Windows scene made a file the original opens as
  an empty untitled document (real/fo_tor). REBORN_ANYORDER_TEMPLATE.
  A new object's flag words are a new object's (0x10c = 0x08000040, 0x110 = 0: real/famsave,
  lock1, tor_s), not the template's: the copied torus was drawn dotted by the original.
  A new torus's first matrix is the original's (a quarter size, stood upright; real/tor_s),
  its placement written for the record's torus (ring 3, tube 1): before, it came back four
  times the size in both programs (real/fo_tor2). It is made turned the way the original's
  is, so the saved second matrix is the identity as in the original's file.
  REBORN_NEWTORUS_M1, REBORN_TORUS_ROT=x. The duck with a new torus saved from ours opens in
  the original as its own after making one, but for the preview pixel (real/fo_tor3).
* **The torus's lattice is the original's.** gdb on the original (torprobe.sh, torprobe2.sh;
  real/tor_seg, tor_seg2): a torus is 32 sections by 32 points, 2048 segments, and 16 by 16,
  512 segments, when selected, in a fixed order (a section from its top outward, the next
  section, the links between the two, and so on; `wire::outline_n`). Before, 16 circles and
  32 sections fitted by eye. Spheres follow the same selected / unselected rule (2080 and
  528 segments: sphprobeA/B/C.sh on real/famsave, the file's own Sphere 1 and the new one
  alike), as ours already drew them. The duck with a new torus: ours against the original
  0 pixels (was 4,495); the original's saved file opened, and then deselected: 0 pixels
  both. REBORN_WIRE_TORUS=16,32,32: the fitted lattice.
* **Every Create-palette primitive is the original's.** Each of sixteen icons clicked in the
  duck, the original against ours on the whole screen (`$TEMP/ui/newsweep.sh`, real/nw_*):
  sphere, ellipsoid, cylinder, cube and cone were 0 pixels; now all sixteen are. Before:
  squashed sphere 4,740, "tuboid" 11,448, stretched / squashed cylinder 13,952 / 3,443,
  stretched cube 9,720, brickoid 7,538, pyramid 1,779, stretched / squashed pyramid 9,614 /
  3,887, stretched / squashed cone 12,686 / 9,392.
  * The variants' sizes and turns are the new record's first matrix in the duck saved by the
    original right after the click (`$TEMP/ui/newsave.sh`, real/ns_*): squashed sphere
    2 x 1 x 2 with its poles along z; "tuboid" a cylinder ("Cylinder 1") 4 long along x and
    0.5 thick, not a torus; stretched cylinder 2 x 4 x 1; squashed cylinder 2 x 0.5 x 2;
    stretched cube and stretched pyramid 1 x 4 x 2; brickoid 0.5 x 0.5 x 2; squashed pyramid
    2 x 0.5 x 2; stretched cone 1 x 4 x 2; squashed cone 4 long lying along z and 1 across.
    REBORN_NEW_OLDSHAPES: the old (2, 1, 2) / (2, 4, 2) scalings and the torus.
  * A pyramid is a primitive of its own: its wire is eight edges, the base square and each
    corner to the apex (gdb, pyrprobeA/B.sh, real/pyr_segA, pyr_segB), not a mesh's triangles
    (which added the base's diagonal and drew every edge twice); it has no Edit button; and
    pyramids in files (class C3dPyramid, spanning what a cube does) are read: before they
    were left out. The duck saved by the original with a new pyramid, opened in both: 0
    pixels selected and deselected (was 4,886). REBORN_WIRE_PYRMESH, REBORN_PYR_EDIT,
    REBORN_NOPYRAMID.
  * A handle is a ring whenever it is under the ground at all, not only from 0.0001 under:
    the lying cylinder's box dips 2.07e-13 below it (the rounding in its turned matrix, kept
    in ours) and its lower handles are rings; a new cube's, at 0 exactly, are solid and turn
    into rings when it is nudged down (real/hol1). REBORN_WIRE_RING1E4.
* **Planes and 2D shapes from the Create palette.** The same sweep for the water, cloud and
  ground planes and the four 2D icons (`$TEMP/ui/newsweep3.sh`, real/ns_wa2, ns_cld, ns_gn2,
  ns_hdk, ns_hfa, ns_vdk, ns_vfa). Before: 37,849 / 31,041 pixels for the planes, 3,269 and
  2,881 for the flat disk and face.
  Now the ground plane and all four 2D shapes are 0 pixels; the water and cloud planes are 0
  outside the small preview (1,337 and 1,998 there, the look of their materials: below).
  * **Which icon a click belongs to.** Of overlapping elements the one drawn on top takes
    the pointer: among an element's children the higher priority, then the later one (the
    cloud plane, priority 1, over the water and ground planes' rectangles; the brickoid over
    the cube; the torus over the squashed sphere; the picture over the standing disk). The
    original's click at eight overlap points, told by the record it made (real/ns_wat,
    ns_gnd, ns_ov1 .. ov5). Before, the smallest rectangle won. Elements that are not
    siblings are still told apart by size. REBORN_HIT_SMALLEST.
  * **Names.** "Plane 2" for any of the three planes in the duck (planes count by kind: its
    Water Plane 1 is the first), "2D Disk 1", "2D Face 1".
  * **Placement** (the saved record's first matrix and centre): water plane (0.4, 1, 0.4) at
    height 1, cloud plane the same at 4, ground plane (0.8, 1, 0.8) at 1/1024; flat disk and
    face at 0.25; standing ones turned local y to -z at 1. Each new plane is raised by
    rand() / 32767 thousandths (Bryce 3D.exe 0x4196aa: the first of a session by 41 / 32767,
    saved heights 1.0000012512588885 and 0.000977813758888516). REBORN_PLANE_NOJITTER.
    Not known: what 0x419410 tests before a water plane is made (when it returns 0 the plane
    goes one unit lower; in the duck it does not).
  * **Family and material.** A water plane joins family 2 (217, 31, 255) and a cloud plane
    family 8 (202, 208, 132), shown by the button column's swatch; a water plane wears a
    random preset of Waters&Liquids.mat and a cloud plane one of Clouds&Fogs.mat, picked by
    the session generator the stones use, without the stone's four steps first (0x419649,
    0x419805; gdb real/rng_wat, rng_cld: seed 164387290, one step, index 23 of 30). With
    REBORN_RNG_SEED=164387290 ours picks the same two: "Backyard Pool" and "Lint". A ground
    plane stays grey in the default family. REBORN_PLANE_GREY.
  * **A library's presets count by the material class's slots**, not by record order: the
    list the pick indexes, read with gdb (real/rng_wat2), has Waters&Liquids' materials as
    block ids ..., 161, 313, 321, 329, 337, 345, 353, 473, 503, 207, 253, 309, 573. The
    stones' library has both orders alike. `cargo run --example presetdescr -- <file.mat>`
    lists both. REBORN_PRESET_FILEORDER.
  * **2D wire.** A 2D disk is its rim alone (32 segments from +z towards +x, 16 when
    selected) and a 2D face its four edges (gdb: real/seg_hdkA, seg_hdkN, seg_hfaA). Before,
    the disk had a cross and the face both diagonals. REBORN_WIRE_2DCROSS.
  * **The button column keeps seven buttons' room above the document's bottom** however few
    it shows (the ground plane's five: 28 px under the last; raised by Page Up one and four
    times, ours against the original 0 pixels: real/gp1, gp4). REBORN_CHIC_CLAMPN.
  * **Surface or Volume: the plane icons' menu, and slabs.** Holding the water, cloud or
    ground plane icon opens a two-item menu under the pointer, "Surface" and "Volume" (the
    items are in createpalette.dat; real/sl_hold). "Surface" makes the plane a click makes
    (real/sl_srf2); "Volume" a slab: the command's word 8 is the choice, and 1 sends it to
    0x419ad0 / 0x419c80 / 0x419e30, which make a C3dSlab where the plane routines make a
    C3dPlane (gdb with "Volume" chosen reads 1 at 0x4148b7, real/sw_wat; forced to 1 for the
    three icons, real/sv_wat, sv_cld, sv_gnd). Pressing elsewhere closes the menu and makes
    nothing (real/sl_dis2). The slab's saved record is the plane's but for class, name
    ("Slab 1") and height: 2 thick, centred at 0 (water), 5 (cloud) and -0.9990234375
    (ground), plus the plane's rand() / 32767 thousandths; same first matrix, family,
    colour and material. Its status text is "2 polygons" (ours counted a slab as a cube's
    6), and its bottom face carries the same grid as its top (the cloud slab's is above the
    ground: 18,240 pixels with the bottom square alone).
    Ours against the original after making each: 0 pixels in the document and the status
    text for all three (the ground slab 0 everywhere; the water and cloud slabs 1,337 and
    4,190 in the small preview, their materials' look as for the planes). Ours' saved slab
    opened in the original against the original's own: document and text 0 for all three.
    The menu open, ours against real/sl_hold: 355 pixels in the menu (the text's smoothing,
    as in the other menus) and 74 on the icon, which stays drawn pressed while the menu is
    open. New slabs are saved from a plane's record under the class C3dSlab and the root
    tag 'slab' (`br3write::add_slab`).
    The icon must be held ten ticks of a sixtieth of a second: 0x40b910 times the press with
    timeGetTime() x 3 / 50 and loops while fewer than 10 ticks have passed, making the plane
    if the button is let go in the loop and opening the menu otherwise (gdb: the menu's
    CreatePopupMenu is reached from 0x40b9cd, real/hbt). 150 to 167 ms by where the press
    falls in a tick; ours waited 100 ms. Press lengths under Wine do not show it (0.15 s
    opened the menu once, 0.13 to 0.16 s did not in another run, real/hold3, hold4).
    Alt and a click makes the slab without the menu: the click's branch (0x40ba28) puts the
    application's OptionDown (key 0x12) in the same word the menu's choice goes in
    (real/altw: "Slab 1" after Alt and a click on the water icon). REBORN_NOALTSLAB.
    The routine is the three plane icons' alone (registered at 0x40b11e, 0x40b137 and
    0x40b14f). Their hover routine (0x40b5e0, 0x40b400) is the icons' pulse as measured: the
    weight set to 160 less a step of 20 on arriving, then a step when more than 60 ticks
    have passed since arriving and more than 2 since the last, turning at 0 and 256.
    REBORN_NOSLABMENU (a press makes the plane at once, as before), REBORN_PLANE_HOLD_MS,
    REBORN_NOSLABSAVE, REBORN_SLAB_POLYS6, REBORN_WIRE_SLABTOPGRID. Script:
    `create:water slab`, `planemenu:water plane` then `popup:Volume`, `alt` then
    `planeclick:water plane`.
  * **A new object is saved as the original saves it.** In the original's own saves of the
    duck with one new object (real/ns_*, sv_*: 28 kinds) the record's first matrix holds the
    whole shape, the second is the identity and the centre is a double (a plane's height
    1.0000012512588885), with a position key of the centre, a scale key of ones and an
    orientation key (0, 0, 0, 1). Ours kept the copied record's first matrix, put the rest
    in the second and wrote single precision (a water plane: first matrix 1, second
    0.40000003576278687, height 1.2512589364632731e-06 for a slab's 1.251258888515885e-06).
    While a new object is still as it was made, ours now writes the original's values
    (`br3::save_as_made`; the table in `App::create`, with the rounding the original's
    quarter turns leave, e.g. -1.0347278589506459e-13): for all of them the twelve doubles
    of each matrix and centre equal the original's (`$TEMP/ui/madecmp.sh`), and ours' save
    opened again in ours against the new object is 0 pixels (the water and cloud planes and
    slabs differ in the small preview alone). Moved, turned or resized objects are saved
    as before. A plain sphere, an ellipsoid (real/ns_sph2, ns_ell2) and a stone, whose
    centre is its builder's in doubles (`MeshShape::place64`), are covered too: 28 kinds.
    REBORN_NEWREC_M2: as before.
  * **A 2D disk is class "C3dCircle".** The original's saves of a new 2D disk have that
    class and the root tag 'circ' (real/ns_hdk, ns_vdk). Ours looked for a "C3dDisk", which
    no file has: the original's disks were left out when its files were opened (ours
    opening real/ns_hdk and ns_vdk against ours' own new disk: 660 and 548 pixels, now 0),
    and ours' disks were saved as flattened cylinders. REBORN_NOCIRCLE.
  * **Pyramids, 2D faces and 2D disks are saved from any plain primitive's record.** The
    original's new sphere, cube, cone, cylinder, plane, slab, pyramid, 2D face and 2D disk
    have the same 640-byte record but for name, pointers, matrices and family words; the
    class and the root tag tell them apart (`br3write::add_primitive`). Before, "can't save
    Pyramid 1 yet" left a new pyramid out of the duck. Ours' saves of a new pyramid, a
    stretched pyramid, a flat and a standing 2D disk and a squashed sphere, opened in the
    original against the original's own: 1 pixel on the whole screen each, 0 in the
    document and the status text (real/fo_made_*). REBORN_NOPRIMFROM.
  * **A new terrain is the original's own.** Its generator (Bryce 3D.exe 0x555800, 0x555b70
    and five helpers) is ported from the disassembly (`terrain::HeightField::bryce_new`): an
    8 x 8 grid of the C library's rand(), doubled four times with noise that grows with
    height, a bell-shaped falloff at 32 and at the end, the border at 0, and a stretch to
    the full range. rand() starts from seed 1 in each session, so the first terrain is always
    the same one: the heights in the duck saved by the original after the click (real/ns_ter)
    equal the port's, all 16,384 (a unit test holds their sum, peak and eight samples). Named
    "Terrain 1", record matrix diag(7.99875, 1.9999994, 7.99875) about (0, 1, 0). Ours
    against the original after the click: 0 pixels on the whole screen, small preview
    included; the original's saved file opened in ours against ours' new one, deselected: 0.
    Before, a fractal of ours: the same box, another mountain. REBORN_TERRAIN_OURS,
    REBORN_TERRAIN_LOWER (the name).
  * **A symmetrical lattice is a height field and its mirror image.** The original's lattice
    is class C3dHeightField with the word at record 0x2e4 set (object +0xb38 = 1, Bryce 3D.exe
    0x41a3dd): the surface above the lower clip altitude, and the same surface mirrored in
    that altitude (heights 2 lo - h; wire routine 0x554970 from 0x554d0e). A new one has the
    new terrain's generator heights, clip 0.03 .. 1.00001, first matrix diag(1 / 64.01,
    1.5259019568319286e-05, 1 / 64.01), the identity about (0, 1, 0) and the name "Lattice 1",
    32768 polygons (real/ns_sym). Ours reads the word from files (`TerrainShape::mirror`:
    wireframe, rays, inside test), makes the same one from the Create palette and saves it:
    new lattice against the original's screen 20,925 pixels -> 0; ours' saved one opened in
    the original 3 pixels (the small preview). Before, a file's lattice was read as a plain
    terrain and a new one was a mesh of ours, 8 x 3 x 8, "sym lattice 1", 15876 polygons.
    Not checked: a lattice's render against the original's (the seam where the two halves
    meet is cut per hit height, as terrain clipping is). REBORN_NOLATTICE (files),
    REBORN_OLDLATTICE (new ones), REBORN_LATTICE_BOX1 (its box).
  * **A saved terrain record follows its grid's side.** The record is a copy of a terrain
    record in the file or a library scene with the new heights put in; when that one's grid
    had another side (512 for the duck's template) its side word, first matrix (1 / side)
    and box (side / 2 + 0.01) stayed, and the original opened ours' new terrain as "524288
    polygons" of spikes: 32,236 pixels off the original's own new terrain. Now those follow
    the grid (`br3::heightfield_record`): 60 pixels, 57 of them in the small preview (the
    saved material is not the original's new-terrain material word for word) and 3 on handle
    edges (the second matrix is written from single precision). REBORN_HF_KEEPSIDE.
  * **A new stone is the original's own.** The original's stone builder is ported
    (`mesh::bryce_stone`, docs/re-notes/stone.md; Bryce 3D.exe 0x5c0230): a cube or a globe
    (the session generator's first draw), 12 to 32 segments (its next three), each cell cut
    one of three ways by a draw of the C library's rand(), every vertex pushed out along its
    direction by three octaves of the lattice noise and the whole scaled in height; its box
    1 % wider than the vertices', the first matrix 2, placed at (0, -2 box.lo.y, 0) less the
    box's centre. Five first stones of sessions of the original (real/ns_sto, st_1 .. st_4:
    three cubes of 73 vertices and 142 faces, two globes of 340 and 676) are reproduced face
    for face, vertex for vertex to 2.2e-16, with the saved place. On screen after the palette
    click: cube 8,833 pixels -> 12 (the small preview), globe 0. The session generator starts
    from the start time, as the original's does, so which stone a session gets differs as it
    does there; REBORN_STONE_SHAPE=<type>,<segments> replays one. Before, a lump of ours of
    320 polygons. REBORN_STONE_OURS.
  * **A new stone's normals and its saved record are the original's.** Each corner's normal
    is the mean, not made unit, of the unit normals of the faces round its vertex within 85
    degrees of its own face (the stone builder passes 85.0 to 0x5be340 at 0x5c0651; all 2,454
    corners of two of the original's stones are that mean): ours makes the same 98 and 411
    normals with the same index in every face (`stoneproto`). A new stone is now saved, as a
    C3dTriMeshType2 record built round another mesh's header (`br3::stone_record`: first
    matrix 2, word 0x110 = 0x02040000, counts, the 1 % wider box, vertices, normals, 76-byte
    faces): ours' saved stone opened in the original against the original's own new stone
    is 0 pixels in the document and the status text (1,619 in the small preview, which the
    opened file renders with the stone in it); vertices and normals in the file within
    2.9e-8 of the original's record (the normals pass through single precision), box and
    family words equal. Before, "can't save Stone 1 yet" and the stone was left out of the
    file. REBORN_NOSTONESAVE.
  - **A new plane's, slab's or stone's preset is saved with its textures.** The original's
    save of a new water plane holds the preset's material record from Waters&Liquids.mat
    (bit 0x10000 set in word 0x10c, 1.0 in the seven float pairs at 0x248 + 0x28 k, texture
    pointers renumbered) and its 1588-byte texture record BumpWaves6; a new cloud plane's
    the same from Clouds&Fogs.mat with LowSmogg2 (real/ns_wa2, ns_cld against the library
    records: 17 and 18 words differ in the material, 9 and 4 in the texture, the latter
    values the original works out on loading and left as the library has them).
    `br3write::preset_material_into` writes that; ours had saved the template object's
    material, so the plane lost its waves on opening the file. The original opening ours'
    saved water plane and cloud plane against its own, made in the same file (real/ns_sph2,
    saved by the original) and opened again (real/pm_a_*, pm_c_*): 0 pixels on the whole
    screen, small preview included. In a file of the other byte order the preset goes in
    in its own: real's save of a new cloud plane in the big-endian duck (real/ns_cld) holds
    the little-endian LowSmogg2 material and textures byte for byte but for those words;
    ours had kept the template's material there ("gave up at check 6"), and the original
    opened ours' save with a thick plain cloud over the skull. Now the original opens ours'
    and its own save 0 pixels apart (real/cldours, cldreal); REBORN_PRESET_SAMEORDER: only
    in the file's order, as before. Only when the preset has no picture
    texture. A stone's goes the same way (ours new against ours reopened: 0 pixels, 1,444
    in the small preview before); the original picked another stone in that file, so that
    one is not compared in the original. REBORN_NOPRESETSAVE: as before;
    REBORN_PRESET_LOG says what was written. Record by record (`tailrecs`), ours' file and
    the original's for the same new water plane: the five tracks byte for byte the same
    (240, 228, 216, 216, 240 bytes), the plane record and the material differing in their
    pointers only, the texture in the nine words the original fills on loading.
  - **A new object's preset textures are placed on it.** The importer places a file's
    textures in the object's frame (`Material::place_textures`); a new plane or stone kept
    the preset's unplaced. The original's small preview of a new water plane is the same
    before and after saving and reopening (real/pm_b_wat, pm_c_wat: 0 pixels); ours' new
    plane was 1,734 pixels from the original's in the small preview and is 27 now (the
    reopened file's: 24). REBORN_NEWPRESET_UNPLACED: as before.
  Not done: a new stone's render is not compared with the original's. The small preview of
  the cloud preset is 1,714 pixels from the original's (the cloud's streaks: the renderer).
  Not done: a new object is still saved with the template's first matrix and its own
  placement in the second, where the original keeps the creation matrix in the first.
  A new light's falloff is the one the original saves (record flags 0x1100 for radial, spot
  and parallel lights: real/rad_s, spot_s, par_s); with the old one the small preview was
  352 pixels off after a new radial light and is 0 now. REBORN_LIGHT_FALLOFF1.
  A square spotlight's axis line starts at the light's centre, a third of the way down its
  box, not at the apex (real/spot_s s2 and real/pl_sq s1: the document 98 pixels off in both
  before, 0 now). REBORN_WIRE_SQAXIS_APEX.
  A new spotlight's beam is shaped from its cone's apex, one unit above the light, as a
  spotlight read from a file is (real/spot_s: the saved record is the identity at (0, 3, 0),
  softness 0; ours shaped a new one's beam from the light itself and lit a smaller patch:
  the small preview 12 pixels off, 0 now). REBORN_SPOT_NOAPEX.
  A square spotlight is in the file's class registry as "C3dPyrLightType" (real/sq_s and
  real/spot_s, the duck saved with a new one), a name ours did not know, so such a light was
  not read at all; it is read now. REBORN_NOPYRLIGHT. Its apex is (0, 0.5, 0) in its record
  frame (twice the identity for a new one), the light itself at the record's centre, and the
  beam is the pyramid from the apex, half as wide as it is far down the axis, with a hard
  edge: real/sq_s s1 lights the same 28 pixels of the small preview at full strength up to
  the edge, each about a fifth brighter than a light at the apex gives (1 / (d + 1) at 3.25
  and 4.25 units). A new one in ours is held the same way. The saved file opened in ours, a
  new square spotlight made in ours, and a spotlight and a square spotlight together
  (real/spot_s s2) are the original's whole screen to the pixel (the preview was 25 to 56
  pixels off). REBORN_PYRAPEX1, REBORN_PYR_APEXPOS, REBORN_SQBEAM_SOFT, REBORN_SQSPOT_CENTRE.
  REBORN_INFO_NOLIGHTCOUNT, REBORN_TAB_NOLIGHTS, REBORN_NOLIGHTPICK,
  REBORN_NOLIGHTDELETE, REBORN_WIRE_LIGHTSHRED, REBORN_WIRE_LIGHTLAST.
* **A cube's wireframe.** Drawn on the 3 x 3 x 3 lattice of its box: the twelve edges and a
  line across the middle of each face both ways, every one in two halves. gdb on real
  rendertut (real/cubeprobe): each of its 26 cubes (vtable 0x628528) adds 48 segments in one
  order (the grid of one face, the ring round the middle, the grid of the opposite face, then
  the sixteen between), where a group's box (0x628d30) adds 12. Ours drew the twelve edges
  whole. Now a new cube selected and three new cubes are 0 pixels off real/sp5 s1 and s3 (2,149
  and 1,844 before; with the lines whole 318 and 395, the halves end on other pixels); two new
  cubes unselected beside a new sphere 580 (2,385), what is left being points where the
  sphere's lines cross; the city scene 8,142 (11,873);
  arrangingobjectscompleted, calypso and lighttut as before. Group boxes and objects drawn as
  their box keep the twelve edges. REBORN_WIRE_CUBE_PLAIN.
* **Other plain keys.** m turns the whole screen black in the Wine rig and it stays
  so (real/pk2 s14, pk5), so what it does is not known. a to h, j, k, l, q, r, t to z, 5 to 0,
  `=` and space change nothing on a selected skull.
  The nudge, Tab, view, zoom and role keys act only while no menu, popup, room or dialog is
  up.
* **Status text, top line.** It stops where the bottom line's rect begins: real's "5 objects"
  and "2 objects" lack the lowest row of the j's tail (y 796). With it the duck captures above
  (deselected, rectangle mid-drag and done, skull selected) are 0 pixels off, from 3 each.
  REBORN_INFO_NOCLIP: the whole glyph.
* **The kept render after an edit.** Real duck: render, Escape, select the skull, Delete,
  Escape shows the picture with the skull again, Escape the wireframe without it (real/escedit);
  ours at the three steps is 3, 4 and 3 pixels off. Loading a scene drops the kept picture.
* **Clicks.** Attributes, material, edit, group / ungroup and land act; family, link and target do
  nothing yet.
* **New ellipsoid.** Upright 1 × 2 × 1 with its base on the ground (box 143 px across its
  diagonal, 203 tall), not lying along x. REBORN_OLDELLIPSOID.
* **Formerly open, since matched.** The umbrella group pick (Group picking below, real/
  sel2), group boxes in their family colour (Group boxes) and a selected light's box and
  chiclets (real/ml5).

## Window art is copied, not blended

Dialog and lab backgrounds are laid down with `ui::copy_art`: a plain copy of the art's colour, as
Axiom draws a window's own background. Before, they were blended with alpha 255, which gives
d + (s − d)·255/256. That left the art 1–2 levels toward whatever was underneath, and twice where
the art was first laid on a grey fill. Real Bryce shows the art's own values: art 96 shows as 96,
where the blend gave 94. Changes in mean difference over each dialog (exact pixels in brackets):

* Deep Texture Editor (real/dte3): 1.65 → 0.26.
* Light Lab (real/ll): 2.54 → 1.66 (39% → 84%).
* Object Attributes (real/attr): 2.71 → 1.54 (18% → 84%).
* Families (real/fam): 0.18 → 0.17.

The colour dialog, forms, picture editor, quick textures and the time room use the same call.
`REBORN_BLENDBG` blends as before.

## Light Lab (editlight.dat)

Matched against the real "Edit Lights" dialog. The capture opens duck, clicks the radial light in
the Create palette (785, 295), then the light's E button (709, 575): `real/ll/s2.png`, outside the repo.

* **Size and place.** The real dialog is 239 × 175, as large as its elements: title bar from
  (521, 425), last column 759, last row 599. It is centred with odd sizes rounding right and
  down. Ours was 240 × 176 at (520, 424), with a 1-pixel border of fill grey.
  REBORN_LL_OLDSIZE gives the old size.
* **Bottom strip.** This is a colour element (`coel`): ARGB at 0x18 of the record, ff 71 71 71 in
  editlight.dat, which is the real bar's 113 grey. `UiFile::colors` reads these. The gel button
  art blends over it (123 over our old 180 fill, 113 over the real strip).
* **Status line.** Empty when the lab opens. It shows the knob value only while a knob is
  dragged. REBORN_LL_STATUS shows the intensity all the time, as before.
* **Preview.** A floor under a black sky, lit only by the light: rows 0–38 of the 102 × 77
  preview are black, the floor is 50 grey at the horizon, and a saturated pool sits near the
  bottom. There is no ball. Fitted with REBORN_LLP (camera 1 up looking level at 45°, light 1.15
  up and 1.6 in front, ambient 0.79, floor 0.7): mean difference 5.2, against 29 for the old ball
  view (REBORN_LL_BALL). The real pool is a softer ellipse than ours.
* **Drop shadow.** Floating dialogs cast a shadow: the dialog rectangle moved (10, 10),
  Gaussian-blurred with σ 6, darkening by up to 0.635 (fitted on before/after ratios; squared
  error 0.0019). The bands right of and below the dialog go from 29 / 31 to 7.7 / 6.4 mean
  difference. REBORN_DLG_NOSHADOW turns it off.
  Measured again on the original's own captures, as the ratio of every pixel after and
  before the dialog opens (Document Setup 394 x 323, real/dset_duck; Animation Setup
  350 x 230, real/aset_duck; both over real/wf_duck/s0, where the ratio's spread along an
  edge is 0.003): the same shadow for both sizes; nothing above or left of the dialog; 0.302
  of the backdrop left at the right and bottom edges, gone 29 px out; a rise over about
  40 px starting 3 px inside the top and left edges, half way at 24 px (down) and 21 px
  (across). `drop_shadow` now draws a box from (21, 24) inside the dialog's corner to 5 px
  past its far corner, at full strength, under the blur of Axiom's shadow maker (Axiom.dll
  0x100747f0 MakeShadow, blur at 0x10075050: 1-2-1 passes over a 16-bit line at spacings r,
  then half rounded up, down to 1; r = 11), multiplied into the backdrop and rounded down.
  The box's edges and r were fitted on Document Setup and hold on Animation Setup: mean
  error of the ratio 0.0037 on both (the Gaussian: 0.0114 and 0.0118). Pixels more than 3
  levels from the original in the dialog's box with its shadow: Document Setup 17,465 ->
  7,519, Animation Setup 10,930 -> 2,891; any difference 30,154 -> 22,028 and 21,018 ->
  14,454. REBORN_DLG_SHADOW_OLD: the Gaussian.
  Not explained: the far ends of the right and bottom bands fall in 6 px steps before the
  last 33 px (up to 0.09 off there), the corner is rounder than a separable blur gives, and
  which routine draws it. The dialog files give every element a shadow of offset (10, 10),
  blur 12, opacity 1 (coel 0x6c..0x78, read at Axiom.dll 0x10041d6a; the example
  `shadowfields`), which does not give the measured shape, and none of the library's shadow
  or blur routines runs when Document Setup opens (gdb breakpoints on all of them,
  real/shprobe; they do run for text at start-up).
  **Explained since (2026-12-13).** The shadow is not blurred at run time at all. A dialog
  is a window of its own, 29 px larger than its panel to the right and below: with the save
  question up, the main window's surface still holds the untouched screen and the shadowed
  pixels are in a second, 288 x 79 surface (gdb memory search, real/shp5). The program fills
  the margin from five grey pictures in system.dat, "top shadow" (32 x 44), "right shadow"
  (32 x 45), "corner shadow" (32 x 32), "left shadow" (43 x 32) and "bottom shadow" (45 x 32),
  loaded at Bryce 3D.exe 0x50c940, and multiplies the screen behind by them. Layout, from
  matching every shadow row and column of three original dialogs (259 x 50, 394 x 323,
  350 x 230) to picture rows: right of the panel the top picture's 44 rows, then the right
  picture stretched over the remaining height; below it the left picture's 43 columns, then
  the bottom picture stretched over the remaining width; the corner picture at the far
  corner; all cut at 29 px. The steps at the far ends are the pictures' last 15 rows /
  columns, stretched. The stretch is CImage::Resample with filter 0 (helpers 0x50dec0 and
  0x50e090; Axiom.dll 0x10064750): shrinking (NearestScDown 0x10076f40) reads source
  floor(i * 45 / n); enlarging (NearestScUp 0x10077070) reads row floor(y * 44 / (n - 1)) and
  gives source column k the pixels from floor(k * n / 45) on. The multiply is measured: grey g
  scales a channel by g + (g >> 7) of 256, rounded down (2,443 distinct value pairs on
  Document Setup, all but 21 exact). The exceptions are the same 26 pixels on each dialog,
  the last four columns of the left picture and of the stretched bottom one where g is under
  128, one level brighter: (v * g + 255) >> 8 there; that is copied as measured, the routine
  behind it is not read. `drop_shadow` now does this. Against the original, pixels differing
  at all in the dialog's box with its shadow: save question 7,563 -> 77 (none by more than 3
  levels; 1,613 before), Document Setup 17,595 -> 959 (more than 3 levels: 3,051 -> 297),
  Animation Setup 14,425 -> 809 (2,891 -> 613); what is left is the fields' digits and the
  one-level line residue of the wireframe behind. REBORN_DLG_SHADOW_FIT: the fitted blurred
  box, also drawn when system.dat lacks the pictures.
* **Result.** Dialog area mean difference 23.4 → 2.3.

## Materials Lab (materialcomposer.dat, colorpicker.dat)

* A modal 640×480 panel, centred on the workspace. Element rects are relative to their group:
  * the top bar is at (0,0)
  * the middle panel is at (0,40)
  * the texture trays are at (447,39), the "tray area" element's own x (446 left the whole area 1 px off)
  * the time controls are at (0,413)
  * the colour rows ("grid top") are at (295,121)
  * the value/optics panel ("standard back") is at (150,235)
  * the value sliders are at (108,245)
  * the preview is at (40,72)
* The panel art's alpha is a cut-out mask, so it's drawn opaque. Slider bars and dots use their alpha (drop shadows).
* Value bars: the first `12 + (w − 12)·v/100` columns of the orange (surface) or green (optics) side bar show, ending at the value box, so the rounded cap slides out from under it. Refraction runs 0..300. Checked against a real-Bryce capture of oldcanyon's Materials Lab (`REBORN_LAB_OLDBAR`, `REBORN_LAB_REFR100` restore the earlier guesses).
* The diffusion…bump rows sit at y 8, 27, 45, 64, 82 and transparency, reflection at y 113, 132 (relative to standard back). Their first-column dot is "grid dot 1".
* Opened from Objects ▸ Edit Material… (emat) or Ctrl+M. Behaviour:
  * dragging a slider changes its value by 1 per pixel
  * pressing a colour dot pops up the colour picker image and picks the colour under the cursor on release
  * ✓/Enter applies the material, ✗/Esc cancels
* **Texture trays.**
  * The material's distinct textures become slots A–D, in channel order: diffuse, ambient, volume colour, then diffusion, ambience, specularity, bump, transparency, reflection.
  * Tray k is drawn at (457, 42 + 98k) using the "tray" image. Its colour, alpha and bump thumbnails (44×44) sit at x 17, 65, 114, y 23.
  * The grid marks a texture-driven channel with a dot in the slot's column (x 30, 49, 68, 87 in the row): "grid dot 1" (blue) for slot A in the real lab. Dots 1–12 run blue → green → yellow; what picks the others is not known.
  * Clicking a column assigns that slot; clicking it again, or clicking the value column, clears it.

* **Matched to the real lab** (oldcanyon, all objects selected, Ctrl+M; real-Bryce capture at 1280×1024):
  * The lab takes the whole screen; everything outside its 640×476 is black (`REBORN_LAB_OVERWS` draws it over the workspace).
  * The panel art is copied exactly. Two alpha blends had left it 2 levels dark.
  * The values are the record's own (`Material::lab`): oldcanyon's bump 0.271 shows 27.1. Channels left alone keep the original material when the lab closes.
  * Text uses Bryce's outline fonts and the lab's txel styles:
    * "slider text": helvetica 12, white, centred in (60, 3, 92, 18) of the row.
    * "refraction text": centred in (168, 153, 250, 168) from the value grid.
    * "tray name" and "tray mapping mode": no style of their own; helvetica 12, grey 164, right-aligned 2 px in (txel flag 0x20).
    * The tray shows the texture record's name ("WAVE60") and its mapping mode, from the lab's ixtx list (Object Space, World Space, Parametric, Parametric Scaled, World Top, Spherical, Cylindrical, Reflection Map, Random, Object Top, Object Front).
  * Colour swatches are drawn through the "color dot" mask. They are black for a texture-driven channel. The specular halo shows the record colour at 468.
  * `REBORN_LAB_BITMAPTEXT`, `REBORN_LAB_FLATDOT`, `REBORN_LAB_DOT6`, `REBORN_LAB_OLDHALO` and `REBORN_LAB_DERIVED` restore the earlier drawing.
  * Tray thumbnails come from reborn_core::labthumbs, Bryce's own routine (0x5b0b30; docs/re-notes/ui-blit.md §9). On oldcanyon's WAVE60 the value and bump thumbnails are identical to the capture, and colour is within 1 level. `REBORN_OLDTHUMBS` keeps the old sampling.
  * Trays sit 1 px in from (457, 42): art, thumbnails and texts.
  * The clock is timecontrols.dat's "smpte" txel: helvetica 12, grey 165, centred in (490, 45, 557, 58). The time controls sit 406 px down the lab (fitted).
  * Preview: opening the lab picks "Current Selection", the first item of the lab's preview options menu (Box, Sphere, Cone, ... follow), so the selected object is rendered, not a sphere (`REBORN_LAB_SPHEREPREVIEW` keeps the sphere).
    * The object keeps its own proportions, largest side 2 wide, standing on the floor (`REBORN_LAB_UNITSEL` squashes it into the unit box).
    * The camera is almost level and close in front, so oldcanyon's terrain fills the frame with its ridge tops at ~45 % height, as in the capture. It was fitted on that one capture; taller objects step back in proportion.
    * The sun comes from the upper left, in front (`REBORN_LAB_BACKSUN` keeps the preset's).
    * The sky is a flat deep blue, (29, 69, 203) in the capture, brightening only just above the horizon (`REBORN_LAB_PALESKY` keeps the earlier pale gradient).
  * Time controls: timecontrols.dat's elements sit at y 413 in the lab. That puts its "key" (423, 46) on the capture's yellow key and "guide working" on the green rows; the lab is at screen (320, 272) at 1280×1024.
    * The guide follows the workspace rule: up to 100 px/s from the "guideline" rect's left, white ticks every 25 px.
    * The scrubber is 16 px before the current time at the element's y 29 (exact on the capture).
    * The key icon is always shown; what hides it is not known.
    * The time palette's Keyframe Indicator (element "key", image "key") is lit while a key sits
      at the current time, within half a frame: real's is dark in all five animated reference
      scenes (multi-key tracks keyed at their saved time) and grey in arrangingobjectscompleted
      and lighttut, whose tracks hold one key each; reopened in one session each keeps its own
      (real/aklight, real/akold). Key area error 2.57 -> 0.00 in the five. REBORN_KEYIND_OFF: grey.
    * The clock is left-aligned in the smpte rect like the workspace readout.
    * `REBORN_LAB_NOGUIDE` and `REBORN_LAB_OLDCLOCK` restore the earlier drawing.
  * Scale sliders: the "blue scale bar" over slot A's column shows with its top at lab (325, 82), cut off at row 113 (exact fit). Real captures with WAVE60's scale patched to 0.1, 0.75 and 1.0 put it in the same place, so its driver is not known. It is drawn for every filled slot (`REBORN_LAB_NOSCALEBARS`).
  * Tray well: "tray area mask" is a shadow overlay drawn after the trays. Each pixel moves toward the mask's colour by its alpha (0 inside the rounded well). The tray tops darken by exactly (1 − a/255), e.g. 126 → 79 at a = 94 (`REBORN_LAB_FLATTRAYAREA`).
  * The tray's T button shows "tray texture sel" for a procedural texture and P shows "tray pict sel" for a picture (`REBORN_LAB_NOKINDSEL`).
  * Result: 2.8% of pixels off by more than 16 levels (was 12.1%); 8.2% differ at all (was 20%). What remains:
    * the preview's terrain detail: Bryce's camera framing is fitted, not derived
    * the stone texture in parts of the background

## Sky & Fog palette (skyfogpalette.dat)

* Each control is a 48×36 thumbnail whose state image follows its value (`Sky::thumb_states`, from Bryce 3D.exe 0x4496da..0x44987f and 0x447840..0x447b59; `REBORN_OLDSKYSTATES` restores the earlier guess):
  * Scene load turns the record into integer values:
    * cloud height = round(100·(level·1024 − 5000)·6.25e-6)
    * cloud cover = round(40·cover)
    * shadow = round(100·(1 − record 416))
    * haze = trunc(20·haze), at least 1 when haze > 0
    * fog = round(100·fog)
    * fog height = trunc(100·√(0.2·height))
    * Without sky flag 0x80, haze, fog and fog height are 0.
  * shadow, haze, cloud height and cloud cover have 21 states: 0 for value 0, else trunc(v·20·0.01f + 1), at most 20. The f32 constant matters: 20·20·0.01f + 1 truncates to 4.
  * fog has 6 × 12 states ("fog A, B"), index A + 6B: A = trunc(fog·0.06f + 1) (0 for fog 0, at most 5), B = trunc(height·0.12f) (at most 11).
  * sky mode: soft / darker / custom / atmosphere off
  * Checked: all five thumbnails match real Bryce captures of oldcanyon and earth.
* The cloud graph ("cloud freq & amp", 0x447EF0) and the sun ball ("sun light control", 0x4488D0) are drawn by reborn_core::skywidgets (see docs/re-notes/ui-blit.md §8; `REBORN_NOSKYWIDGETS` turns them off).
  * The sun ball matches the oldcanyon and earth captures exactly.
  * The cloud graph matches earth exactly. On oldcanyon, 55 of 76 columns match: its cloud texture is evaluated about 1e9 lattice units out, where our texture evaluator differs.
  * Both widgets are drawn once, at scene load. Edits don't redraw them yet.
* Colour chips under the thumbnails fill each picker element's rect (`REBORN_NOSKYCHIPS` turns them off). Bytes are trunc(255·colour), as Bryce's `_ftol` gives:
  * shadow: ambient 424
  * fog: 464
  * haze: 444
  * cloud height: 392
  * cloud cover: 280
  * sun: the sun light's colour (C3dSunLight 644)
  * sky mode with custom sky (flags & 0xF = 9): three parts, sun light 848, sky 368, horizon 380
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

Rewritten after the program's own code (`tedit.rs` the editor, `tview.rs` the 3D view, `core/hfops.rs` the
height tools, `tedui.rs` what the app does for it) and checked step by step against 13 recorded sessions
(real/te1 to te9, tea to ted: every step the same but for the menus' font and what goes by the clock). There
is no switch for the earlier editor.

* 640×480 on black, at (320, 272) of 1280×1024. The left panel's elements are relative to (14, 0).
* **The four heights kept** (0x4e17a0): as opened, before the last tool, the tool's full effect, and now. Undo
  swaps "now" and "before", again and again. OK always writes (0x4e1c60); clip altitudes of 0 and 1 are
  written as −0.00001 and 1.00001.
* **Elevation tab** (0x4e4210): a click does a tool in full, a drag mixes it in or out by the way gone, and the
  shaped tools (edges, posterize, noise, ridges) are made anew for every place of the pointer. Erode goes on
  while held. Ctrl or Realtime Linking has the 3D view follow. Space keeps the effect for the brush only; Alt
  makes Posterize a mosaic; Ctrl + New is the terrain as opened. "elev switch" shows the second set.
* **rand()** is the C library's from state 1 (0x509ae0 seeds only the other generator), so each tool's first
  result in a session is always the same one.
* **Brush**: size, hardness and flow dials step one state for 5 pixels; the level control only acts when dragged.
  Behaviours: Elevation, Paint Effect, Unpaint Effect, Erosion, Minimum, Maximum. Shift keeps a stroke
  level, upright or at 45°. Space over the 2D view takes the height there.
* **Filtering tab**: the curve is drawn by hand or taken from the nine "ramp k" pictures, twice smoothed. The
  small result picture is made when the tab opens and when the curve changes, not after Apply (0x4e6996).
* **Pictures tab**: two pictures and what they make: Blend, Minimum, Subtract, Add, Pict Blend. Load opens a
  file, with Ctrl held the Pictures window (`REBORN_TPIC_FILE`). Apply takes no snapshot (0x4e774b).
* **Bracket and colours**: heights outside the bracket are cut away and left alone by the tools; Alt puts it
  back. The ramp's colours shift when dragged; the ball in the colour icon goes back to greys.
* **Zoom Area**: Crop makes the framed part the terrain, Fit puts the terrain into the frame.
* **3D view**: a drag turns it, Ctrl goes on turning, Shift sizes, Ctrl+Shift raises, for as long as held. With
  Ctrl held or Realtime Linking it is drawn from 128 heights across (0x4e0ff0).
* **Rip To Screen** (0x4eb120): the 3D view on a grey (50) sheet over the whole window, half its shorter side
  tall, 4 : 3, half again as high, until the next click; turning if Auto Rotate is on (real/uf1).
* **Solid** and **Smooth** (0x4ea820): walls and a floor for the terrain, and each triangle's own normal. In the
  file, see br3-format.md. `REBORN_TERR_OPEN` ignores the words.
* **Keys** (0x4ed9a0, table 0x4eef44), with Ctrl: A the whole bracket, C copy as a picture, E Erode (Shift: Eroded),
  F the colours end for end, I Invert, L level at the top (Shift: bottom), N New (Alt: as opened), O a picture
  from a file, V paste a picture, W Rip To Screen, X all down by the level (Shift: up), Z Undo. Tab goes to the
  next tab, Shift+Tab to the other set of tools.
* **Bracket ends** open as the terrain has them, −0.00001 and 1.00001, and not cut to 0 and 1 (0x4ef09a). Space
  with a press on the 2D view takes the height there and paints as well (0x4e0220).
* **Time controls** (0x4ef6e0 to 0x4f3240, the same as the Materials Lab's): a new time shows the terrain as its
  own keys have it (0x4ef060). With Auto-Key an edit keys all of the terrain's properties at that time; without
  it only the terrain changes. + makes those keys, − takes them away, Shift and − the whole tracks (0x4ef190).
  The key is lit when there is one at that time. New terrains and lattices get their keys at the time they are
  made whatever Auto-Key says (0x41a0b9, 0x41a529). `REBORN_TERR_STILL`: keyed terrains stand still;
  `REBORN_TERR_NOKEYS`: new ones have none.
* **Keep Gradient**: choosing the ball or a column of the colour strip gives the terrain those 256 colours, lowest
  height first (0x5587c0). OK drops them without Keep Gradient and keeps them and their shift with it. A terrain
  that has colours opens with the last column and Keep Gradient on (real/ufa).
* **After OK or Cancel** the status text is blank until something is said, unless the pointer is on a control then;
  the same after the Materials Lab. `REBORN_CANCEL_COUNTS`: the counts at once.
* **Not done**: Unify Timeline and the numpad's + (all height keys to one grid size), Ctrl+Alt + Load (a texture
  made in the Deep Texture Editor), Alt + Load (the picture's colours in the 3D view), the turning of "elev
  switch", Rip To Screen playing a keyed terrain.
* Saving rebuilds the C3dHeightField record (`br3::heightfield_record`), keeping run-length grids run-length.
  All 90 terrains in the samples re-encode exactly.

## Undo, selection and groups

* Undo/redo keep up to 32 whole-scene snapshots, taken before every edit (create, delete, duplicate, drags on the edit and sky palettes, Materials Lab and Terrain Editor applies). Edit ▸ Undo is `undo`.
* The original has one level of undo, and Ctrl+Z again takes the undo back. Started without a
  scene, a new ellipsoid then a new cube, then Ctrl+Z four times: the cube is gone, back, gone,
  back, and the ellipsoid stays throughout (real/names2 s3..s6; also real/names1 s5, s6). Ours
  went back up to 32 steps. In the classic interface Ctrl+Z now redoes when the last thing done
  was an undo; the modern interface keeps the 32 steps and Redo. REBORN_UNDO_MULTI: 32 steps
  in the classic interface too.
* Taking back a new object leaves nothing selected ("3 objects / 257 polygons", the ellipsoid
  grey), not the selection of before it was made; the redo selects the new object again. Ours
  carries the selection over an undo that removes objects and drops the ones that are gone.
  REBORN_UNDO_KEEPSEL: the earlier selection, as before.
* A deleted light comes back selected like an object (real/un1 s5), a copy taken back leaves nothing
  selected and done again is selected (s13, s15). REBORN_UNDO_LIGHTSEL: nothing, as before. What was
  cut comes back not selected (real/un2 s13). REBORN_UNDO_CUTSEL: selected, as before.
* A light made in the app is drawn in the wireframe where it comes in the order of making,
  like any object, and the Director's View camera goes over it. New document: a sphere then
  a radial light has the light's lines over the sphere's where they meet; a light then a
  sphere, the sphere's over the light's; the camera's blue square lies over the light either
  way (real/ord_a, real/ord_b, real/lights1). Ours drew such lights after everything, the
  camera included. Nine captures (radial, spot, radial, square spot, undo; both orders with
  the light, the sphere and nothing selected), whole screen, pixels over 16 levels: 57 to
  217 before, 0 in eight and 1 in one now. Names seen: "Radial Light 1", "Spotlight 1",
  "Radial Light 2", "Square Spotlight 1"; a water plane then is "Plane 2".
  REBORN_WIRE_NEWLIGHTSLAST: after everything, as before. The small preview of a new water
  plane differed by 2,268 pixels only because the preset picked follows the session's
  random generator, seeded from the machine's uptime (index 22 in the original's session,
  23 in ours); with the same seed (REBORN_RNG_SEED) it is 0 pixels over 16 levels, with and
  without lights, and the original's saved water plane opened in ours matches it to the
  pixel.
* A new object's number never goes back while the document is open: an ellipsoid made, undone
  and made again is "Sphere 2"; after Sphere 1 and 2, with Sphere 2 deleted, the next is
  "Sphere 3" and the one after "Sphere 4"; a cube then is "Cube 1" (real/keyind2 s3,
  real/names1). Ours numbered by the objects of that name present. REBORN_NAME_COUNT: as
  before. Both sequences against the original, 13 steps, whole screen, pixels over 16 levels:
  0 in twelve and 1 in one (before: up to 8,292 after an undo, 49 for the name).
* Shift-click adds or removes an object from the selection. Select All (`sela`), Deselect All (`desa`) and Invert Selection (`invs`) work.
* Several selected objects move together, and rotate and resize about their common centre. Delete and Duplicate act on the whole selection.
* Objects ▸ Group Objects (`grup`) / UnGroup Objects (`ugrp`): grouped objects select together.
* Groups made in Bryce Reborn are saved as Bryce groups (a C3dGroupType and its own object list); their members keep their places. Members of a group already in the file can't join a new group yet. Groups already in a file are imported flattened for editing, and moving, resizing or rotating their members is saved back relative to the group.

## Time palette (timepalette.dat)

* Start, previous frame, next frame, end and play work. Dragging the scrubber moves through time along the guide (100 px per second, or the guide length over the duration when longer).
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
* **Locked.** Saved as bit 1 of record words 0x10c and 0x110 (real/lock1: a new ellipsoid in the duck
  scene, Locked ticked and saved, 0x08000040 / 0 -> 0x08000043 / 2, with the selection bit). A locked
  object's wireframe lines are half as strong (real/lock2 against real/nolock, deselected: darkness
  locked / unlocked 0.489, 0.48-0.51 in every darkness band); selected it is drawn as usual. Files'
  locked objects load locked: lighttut's Terrain 1, light house base, Cylinder 1 and Torus 1 are
  the faint ones in real's view (blurred difference 0.492 -> 0.226). Locked objects are left out of
  Select All. Toggling Locked is saved, for new objects too. `REBORN_WIRE_LOCKFULL`: full
  strength; a locked plane is pale too (renderanimate's, 2289 pixels off -> 0), REBORN_WIRE_PLANELOCKFULL; `REBORN_NOFILELOCK`: neither read nor written.
* **Boolean roles.** The Attributes dialog's Neutral/Positive/Negative/Intersect radios set the object's boolean role. A role takes effect only when the object is grouped (Objects ▸ Group); ungrouped, it's kept but does nothing, as in Bryce. In-app group ids start at 1,000,000 so they never collide with group pointers from the file.
* Checked: a positive sphere grouped with a negative cube renders with the cube's corner carved out.

## Export

* File ▸ Export Image (`expt`) writes the picture as it was last rendered, at 72 dpi (0x4274b0), and Render to Disk
  (`drnd`) renders one of any size. Both ask where: see "Files written where the user says".
* File ▸ Render Animation (`mrnd`) renders every frame of the document's duration at its frame rate (320×240 by default) into "<scene> frames/frameNNNN.png". animatetutorcompleted gives 74 frames of the bouncing ball.
* Bryce wrote AVI/QuickTime movies; turning the frames into a movie is left to any encoder for now.

## Edit palette tools

* **Align.** The nine buttons, laid out relative to the align tool, bring every selected thing's box to that of the **first
  selected** one on X, Y or Z: least, middle or greatest, the front being the least Z (0x6107b0; real/al2, al6, al7, al8).
  Locked things stay; a group is one thing. One linked to another goes along with that and is then moved itself (the duck's
  Sphere 1, real/al1 to al4). REBORN_ALIGN_ALLBOX: to the box round them all.
  * The triangle's menu (editpalette.dat "align options"; REBORN_NOALIGNMENU: none): Snap To Grid puts each one's middle on
    the nearest even coordinates (0x610ba0), Snap Together the middles on the first one's, Snap To World Center each middle on
    the origin, Snap To Ground each bottom at y = 0, Snap To Land is Land.
* **Randomize** jitters the selection's position, rotation and size.
* **Convert** swaps the selection's shape for sphere, cube, cylinder, cone, torus or plane, keeping its placement and material.
* **Land** (script `land`) drops each selected thing onto whatever lies below it, or onto the ground at y = 0; see the last section.
* All four are undoable.
* **Materials Lab volume mode.**
  * Clicking the surface knob beside "SURFACE" (37×37, at (183, 126)) switches to volume mode. The knob then shows the "volume pre" art.
  * Volume mode keeps Diffusion, Ambience and Specularity and replaces the other rows with Base Density, Edge Softness, Fuzzy Factor and Quality/Speed, at the density, edge, fuzziness and quality slider rects (y 68, 86, 104, 122).
  * Base density drives `Volume::base`. Edge softness, fuzzy factor and quality are shown but don't affect the render yet.
  * The darkened overlay behind the volume rows is Bryce Reborn's stand-in for Bryce's volume panel art, whose placement isn't known yet.

## Interface style

* Classic (default): the original's look and behaviour, as described above.
* Modern (F11, the `modern_ui` preference, or REBORN_MODERN=1): a resizable window with the
  native menu bar always shown, the workspace frame alone (no screen margin) scaled to fit the
  window (whole multiples stay sharp, other sizes are bilinear) on a dark surround (#1f2023).
  Window positions map to interface pixels through the same transform for clicks and hover.

## Palette text

* Palette text uses Bryce's own outline fonts from Data/system.dat ("helvetica",
  "helvetica bold"; reborn-core::font), set by the text element's style ("fost": font, size,
  colour). The time readout is txel "smpte" in "smpte fost": helvetica bold, 12 px, grey 103,
  blended like Axiom's BlastColor. Pen and baseline were fitted to the capture
  (examples/fontprobe.rs): 0.875 px left of the element, baseline 9 px below its top. The
  coverage rasterizer is a generic exact-area one, so edges can differ by a level or two.
* Hover help: each element may have an "ixtx" record named after it (u16 length, the
  bytes, a NUL, padded to an even offset, from 0x18) holding lines such as "25Create" and
  "12Sphere". Bryce 3D.exe 0x4062F0 reads the two digits as the size (anything over 23
  becomes 22) and places the lines relative to the readout: the bottom line spans
  smpte.top - size - 6 .. smpte.top - 4, the top line ends 2 px into it and is size + 1 tall
  (one line alone sits just above smpte.top - 4). Both are centred, rounded to a whole pixel.
  The baseline is ceil(0.75 size) below the rect's top, fitted to st-hover-sphere.png and the
  readout (not read from Axiom). A txel with an empty style name uses the fost named after
  itself (the multiplex texts). Not modelled: the exe drops both sizes to 9 when an
  unidentified value at [this+0x1C] is below 460.
* Status counts: with no help up, real Bryce shows the document's counts in the same two
  lines (oldcanyon: "11 objects" over "4358144 polygons"; earth: "2 objects", "256 polygons";
  they stay after a tab click). Bryce 3D.exe 0x42ac0a..0x42ae11 formats docwindow.dat's
  "image info" ixtx strings ("14%ld objects", "14%ld polygons", 14 px) and posts them as
  message 4 (0x50f270):
  * The object count is the object list's length less one (the camera). The list includes
    the sun and groups but not the view cameras.
  * A visible light counts once: the cone or sphere body our importer adds for its render is
    not in Bryce's list (gdb at 0x42acff on calypso, real/listcal: 47 entries, six spotlights
    and six cones). Calypso 52 objects / 527233 polygons -> 46 / 527041, as real.
    REBORN_INFO_BODIES counts the bodies; REBORN_INFODUMP prints what is counted.
  * The polygon count is the sum of each object's vtable +0x180, skipping cameras and
    groups:
    * spheres and tori: 256
    * cones and cylinders: 32
    * cubes and pyramids: 6
    * slabs: 2
    * planes, squares, discs and paths: 1
    * the sun: 0
    * terrains: 2·side²
    * meshes: their triangle count
    * Lights count by their shape.
  * With a selection, both count the selection only; a single selected object shows its name
    instead of the count.
  * `Import::info` holds the counts at load, and edits update them.
  * The lines sit 1 px right of where hover help would put them. This is fitted on all four
    lines of the two captures, not read from the handler; `REBORN_INFO_NOSHIFT` drops it, and
    `REBORN_NOINFO` hides the counts.
  * Not modelled: the "%s" / "%ld x %ld" variant (the document name and size) that
    st-rest.png shows.

## Groups and lights in the wireframe view

Measured against real Bryce 3D captures of the tutorial scenes and of new lights made in the duck
scene (blurred mean difference over the document, `wfscore.py`).

- **Group boxes.** Every group shows its bounding box in the group's family colour, selected or
  not (the umbrella of arrangingobjectscompleted, lighttut's lighthouse). The box bounds the
  members in the group's own orientation, each member counted as its unit cube (a cube or mesh as
  its own extent): 0.918 of our box pixels in lighttut lie within a pixel of a real-only line,
  0.694 with tight outline bounds (`REBORN_GROUPBOX_TIGHT`). They were first drawn at half
  strength, fitted before the depth fade existed; they are now at full strength (see Group boxes
  under the wireframe rules above).
  `REBORN_WIRE_NOGROUPBOX` hides them.
- **Light shapes.** A spotlight is a four-sided pyramid from the apex at the top centre of its
  box to a base two thirds of the way down, with its axis drawn on to the box's bottom; a radial
  light is a coarse sphere (6 meridians, 6 bands) filling its 2 x 2 x 2 box. A new spotlight's
  box is 2 x 3 x 2 (all eight selection handles land on the real ones; document difference 1.81,
  radial 1.93). `REBORN_WIRE_LIGHTSTAR` keeps the old star.
- Square spotlights and parallel lights. Real duck with one of each made from the Create palette
  ($TEMP/ui/real/pl_sq, pl_par; classes from their vtables under gdb, fitprobe8.sh): the cube
  button's Parallel Light is C3dCubeLight, the Square Spotlight C3dPyramidLight (docwindow.dat's
  default names run Parallel, Radial, Spotlight, Square Spotlight, Cylinder Light, the order of
  Cube, Sphere, Cone, Pyramid, Cylinder). Both are made at (0, 3.25, 0), a quarter above the
  others, with twice the identity: a 2 x 2 x 2 cube from y 2.25 to 4.25. The box (selection and
  Fit in View) also takes the box points (0, -1, 0), so it runs 1.25 .. 4.25. A parallel light
  draws the cube and a line from its centre to the box's bottom; a square spotlight a pyramid from
  the cube's top centre to its bottom corners and the axis from the apex. Both in the light colour,
  with the light chiclets. Mean difference from real over the light: 5.8 -> 2.9 (square spotlight),
  5.6 -> 2.7 (parallel). An imported C3dCubeLight is drawn and boxed as a parallel light (it still
  renders as before), and C3dPyramidLight records are now imported, as square spotlights
  (in a file the class is named "C3dPyrLightType": see "A new light" in the selection notes).
  REBORN_WIRE_OLDSQUARE: as before (a square spotlight as a spotlight, a parallel light as a star);
  REBORN_LIGHT_SAMEY: new ones at y 3.
- Parallel light rendering. Bryce's cube light beam (0x543380, vtable slot 0x1b4) lights a point
  when, in the light's +-0.5 frame, y <= 0.5 and |x|, |z| <= 0.5: a square column straight down,
  not the whole scene, edged by (1 - 4x^2)^a (1 - 4z^2)^b (exponents record 840 / 844). Real duck
  with a new one (par_r render, par_s saved: intensity 5, flags 0x1100, matrix 2I at (0, 3.25, 0))
  changes only a square on the water under it. Ours (Light::column, shadow rays only up to the
  light's top face, falloff 1/(d + 1) from its centre): that square (83.2, 61.7, 175.0) real,
  (85.8, 62.9, 175.2) ours, mean render difference 0.045, both for the saved file and a parallel
  light made in our app (now intensity 5, falloff 1/(d + 1)). Before, ours lit everything (34875
  pixels changed against real's 126). Imported C3dCubeLights now light this way too.
  REBORN_OLDPARALLEL: as before.
- **Imported lights** are drawn in their record's family colour (word 0x1e0; a new light's is
  (252, 239, 7)) from the record's matrix, doubled, with the same extra half height for a
  spotlight: real calypso's Cone Light 6 is a white pyramid the height and width of the light's
  2 x 2 x 2 cone with the axis running on below the base. `REBORN_WIRE_LIGHTREC` uses the
  record's cube unscaled.
- **Light bodies and lit volumes** (the second cone or sphere br3 builds for a light, flag 0x200,
  and the scattering volumes) render but are not drawn: real calypso shows only the pyramids
  where we drew six dense white cones. Calypso 1.678 -> 1.459. `REBORN_WIRE_LIGHTVOL` draws them.
- **Lights that are not drawn.** None: statue's two cone lights had seemed hidden, but gdb shows
  real statue drawing both; they were off the view because we placed them by the path camera's
  stale record (see "Lights linked to a path camera"). `REBORN_WIRE_LIGHTHIDE4` brings back the
  old bit-4 rule.
- **Light chiclets.** A selected light gets the same chiclet column as an object, with the E
  (edit) chiclet opening the Light Lab (real duck scene, new radial light: E at (709, 575)).

- **Picking groups.** A click selects a file group by its bounding box: real
  arrangingobjectscompleted, a click at screen (760, 590), inside the umbrella group's box but 6
  pixels off the pole and over the terrain, selects the umbrella group. The nearer of the box and
  the surface under the cursor wins (`REBORN_NOBOXPICK`: surfaces only; `REBORN_NOFILEGROUPS`:
  members pick on their own). A selected group draws its members and all its boxes in the
  selection colour, shows the chiclets A, family, link, target, M, U, land (the same seven as
  real), and carries the handles on the world-aligned box around its boxes: real corner handles
  at document (270, 18) and (270, 270), ours (273, 24) and (276, 264); face handles (189, 144),
  (219, 156), (333, 342), (393, 144) against (198, 144), (228, 153), (336, 324), (390, 141). The
  group's own tilted box (`REBORN_GROUPSEL_OWN`) puts them up to 180 pixels away. Document
  difference after the click 15.81 -> 13.02.

Ungrouping a file group, as real does it (real/ugrp2: arrangingobjectscompleted, click (760,
590) selects Group 4, the U chiclet at (927, 708), Ctrl+S): only the outer group goes. The
status line reads "2 objects" (inner Group 3 and Cone 3 stay selected, Group 3 still a group) and
the U chiclet becomes G. The saved file loses Group 4's record, its C3dObjList and its
Obj_eScale / Obj_eShear tracks; Cone 3's placement (0x17c, 0x1c4) becomes absolute ((0, 0.25, 0)
-> (1.21, 1.80, 1.82)) and Group 3's record is rewritten at 0x17c..0x1db.

Ours now does the same: Ungroup takes off the outermost file group only (br3 Import's
object_chains / box_chains, App::peel_file_groups); its box goes, inner groups keep theirs, and
the status line counts a whole file group as one item, named when alone ("Group 4" / "2
objects", from the records' names; REBORN_INFO_PEROBJECT counts objects). Boxes of every fully
selected file group draw in the selection colour (REBORN_GROUPSEL_ONE: only for a lone group).
On save, `br3write::ungroup` puts the group's members in the list that held it, empties its
list, and folds its placement into member groups (`br3::fold_group_placement`); object members
are re-placed by save_edits. Ours saved and reopened: the wireframe is identical to the
original's apart from Group 4's box; real Bryce 3D opens it with the umbrella where real's own
save puts it (real/ugours vs ugreal). REBORN_UNGROUP_FLAT: every level at once, as before;
REBORN_NOUNGROUPSAVE: not written.

- **Saved selection.** Bit 0 of record word 0x10c (in the record's byte order) marks an object
  saved selected (real/famsave: the selected new sphere 0x08000041, the others 0x08000040;
  real/ugrp2: Cone 3 0x40 -> 0x41). 14 of our scenes carry one; real opens animatetutorcompleted
  with Beach Ball and torusballet with Torus 2 selected (real/sel_*), and so does ours now
  (`br3::selected_bit`, Import::selected). Save writes the current selection back
  (`br3::put_selected_bit`). REBORN_NOFILESEL: neither. A group selected whole is saved as the
  group record's own bit, its members' bits clear (real/gsel: arrangingobjectscompleted, the
  umbrella clicked and saved: Group 4 0x40 -> 0x41, nothing else set; groups carry no "base"
  tag, so the byte order comes from the placement, `br3::group_selected_bit`). Ours writes the
  same (`br3write::set_groups_selected`; ours picking the umbrella and saving, and ours
  re-saving real's file, both give Group 4 alone), and a file group saved selected opens with
  its members selected (the status line reads "Group 4", as real's does opening that file:
  real/gsel_open). REBORN_NOGROUPSEL: members' bits.

- **Motion paths.** A selected object animated in the file shows its path (real/sel_
  animatetutorcompleted: the bouncing ball): a grey curve drawn like an object line (85 at half
  opacity) and a 3 x 3 pure blue square at each key. Ours samples the object's position from the
  first to the last key (20 steps from key to key, one file import each, cached until the next
  edit) and its key squares land on real's (all six). The Animation tab's "never" hides it.
  REBORN_NOMOTIONPATH: none.

Group boxes (Bryce 0x54fb70, read with gdb on arrangingobjectscompleted through the fit-in-view
loop, $TEMP/ui/real/fitprobe4.sh: each object's box function is its vtable +0x188, a group's
0x5500d0): a group's box is the union of its direct children's boxes in the group's own frame, a
child group counting as its own box, then grown by 1% of its size on every side (0.01 at
0x628f10), so each level of nesting adds 2%: Group 4 is Group 3 grown 1.020 on each axis. Ours
does the same (`br3::nested_box`) and all six of that scene's group boxes agree with Bryce's to
three decimals (Group 4 (0.315, 0.719, 0.896)..(2.034, 2.428, 2.623)); the umbrella's nested red
boxes now lie on real's (real/gsel_open s0) and the selection handles land within a pixel of
real's ((211, 113) / (132, 239) / (161, 251) against (212, 113) / (131, 239) / (160, 251) in the
crop at (520, 280)). REBORN_GROUPBOX_FLAT: every member at once, unpadded, as before. Open: a faint lavender curve
near the ground in real animatetutorcompleted (not the ball path's ground track, which would be
straight) is not identified; the group's tracks
(Obj_eScale / Obj_eShear) stay in the file, unreferenced; calypso's group boxes sit on real lines for only two thirds of their
pixels. A cone light in a group counts by its box points (see Fit in view), not its lit volume:
calypso's Groups 7 and 8 now agree with Bryce's to three decimals (Group 7 (-17.574, -10.523,
15.946)..(0.953, 11.585, 45.197)); the rotated Group 6 now agrees too: Bryce takes a sphere by its 25 x 24 point grid (0x59c480, the
radial light's) and a cone by its 15-degree base ring and apex (0x538f20), not by the unit cube, which
only matters in a turned group (Group 6 (-47.663, -9.742, 16.452)..(-24.260, 11.577, 39.652), real's to
0.001; it was 0.36 out). REBORN_GROUPBOX_CUBEPTS: the unit cube, as before. REBORN_GROUPBOX_LIGHTVOL: the volume, as before. (In arrangingobjectscompleted the dense blue grid was the clipped Blanket terrain, now
drawn as real draws it: see Terrain wire density. Its blue square with a cross at the top left is the camera's body, the
document being saved in Director's View; ours now draws it within 3 px, see Director's View.)

### Slabs

An infinite slab (C3dSlab, infinite across x and z) is drawn as the ground plane's grid, 8 cells
over local -5..5 (the slab's box in Fit in View), on its top and bottom faces, in its family colour.
Real lighttut (real/wf_lighttut) draws its OCEAN as magenta lines over rows 85-130 under the horizon;
ours drew the slab's 20000-unit box, which collapsed into one line on the horizon. Magenta pixels
within a pixel of real's (precision / recall): both faces 0.68 / 0.90, top face only 0.78 / 0.67,
16 cells over -20..20 0.63 / 0.91, the old box 0 / 0. Real's magenta is a little fainter than ours
(median green 145 against 136). `REBORN_WIRE_SLABBOX`: the box; `REBORN_WIRE_SLABFACES=top`;
`REBORN_WIRE_SLABGRID=<cells/2>,<half extent>`.

Exact since (gdb, segprobe.sh on lighttut, real/seglt): OCEAN adds 38 segments, all on local
-5..5. First the 15 diagonals x + z = c of the top face, then the 15 diagonals x - z = c
(c = -8.75 .. 8.75 in steps of 1.25, eight cells a side, cut to the square), then the top square,
then the four vertical edges down to the ground cut. Anything on the bottom face is under the
ground in lighttut and unseen; ours drew the box's bottom square alone there. A new cloud slab,
whose bottom face is 4 above the ground, shows the same diagonals on it (real/sv_cld: ours against
it 0 pixels in the document with them, 18,240 without). `REBORN_WIRE_SLABTOPGRID`: the top face's
alone.
`REBORN_WIRE_SLABOLDGRID`: the axis-aligned grid on both faces above.

### Terrain wire density (open)

Two fixes first (real/gsel_open, arrangingobjectscompleted saved with the umbrella selected,
and the seven real/wf_ captures): a terrain's grid vertices sit at 1/N of its box, as the
renderer places them (they were at 1/(N-1)), and grid lines whose two ends are both outside the
terrain's clipping bracket are not drawn (the "Blanket", clip 0.0117, is 99% zero; real draws
only its raised towel). The Blanket's blue lines now match real's (precision 0.79, recall 1.00
within a pixel; before, 0.08 / 0.10). Blurred mean difference of the view, old → new:
arrangingobjectscompleted 7.89 → 3.15, calypso 5.63 → 5.00, lighttut 3.76 → 3.69, oldcanyon
1.93 → 1.93, duck, statue, thelight unchanged. REBORN_WIRE_TOLDGRID: 1/(N-1);
REBORN_WIRE_TCLIP=off|any|both (both is the default; any scores lower on the Blanket). With
both fixes, 16 lines a side still suits lighttut (2.94) and oldcanyon (1.59) better and 32
suits calypso (5.00 against 10.25) and arrangingobjectscompleted (3.15 against 5.22), so the
rule below stays open. On arrangingobjectscompleted's dunes alone 32 still wins (2.73 against
3.34). lighttut's Terrain 1 is the same terrain as arrangingobjectscompleted's (same heights,
16 x 4 x 16), and side by side real's ridge shows about 32 lines there too; what favours 16 is
line strength: real draws lighttut's terrain and lighthouse faint (darkest 173 on paper 210,
ours 147; on arrangingobjectscompleted real 108, ours 90). Not the family colour (85 grey in
both) and not depth cueing (ours with it on: 205, far too faint). Per object (real darkness over
ours on the pixels our object covers alone, `REBORN_WIRE_ONLY`): in lighttut the two height fields
are the faint ones (Terrain 1 0.49, the light house base 0.59) where Plane 1 and Cone 1 are 0.91
and 0.92; in arrangingobjectscompleted the same terrain is 0.87, the Blanket 0.83, its primitives
0.90-1.16. So it is not the class alone. Solved: they are the locked ones (see Object Attributes, Locked); with them at half strength, 32
lines a side suits lighttut better than 16 (0.226 against 0.310).

Real scenes disagree about how many grid lines a terrain gets. Blurred difference with 16 / 32
lines a side (`REBORN_WIRE_TLINES`): arrangingobjectscompleted 0.946 / 1.140, oldcanyon 6.633 /
7.811, lighttut 0.389 / 0.511, but calypso 2.425 / 1.459 (and calypso's row-crossing counts match
32). The dense blue grid we draw in arrangingobjectscompleted is the flat "Blanket" terrain at 32
lines; real shows it sparse. Ruled out as the deciding quantity: the height field's resolution
(256 in both calypso and arrangingobjectscompleted), the terrain's world size (oldcanyon's 144-unit
terrains prefer 16), the top byte of flag word 0x10c (0x08 in both calypso and oldcanyon), and an
adaptive right-triangle mesh (`REBORN_WIRE_TADAPT=<error>,<depth>`: 0.02,10 gives arranging 0.868
but oldcanyon 9.349 and calypso 2.163). Found in the code since: N is 32 for every unselected
object and 16 for a selected one (see Wire resolution), with no per-scene or per-object count, so
the remaining differences between scenes are not the line count.

The blue square with a cross and the dotted lines at the top left of arrangingobjectscompleted
are its camera seen in Director's View; ours draws them (see Director's View).

## Object Attributes dialog

Compared with real Bryce 3D: duck scene, new ellipsoid, click on its A chiclet (capture
real/attr). Mean difference over the dialog 36.2 before, 3.0 after.

- **Under the cursor.** Real, cursor parked on eleven controls of the dialog (cancel, accept,
  two tabs, two radios, the coordinates menu, the name, the lock, a field, the transfer box) and
  the dialog grabbed 0.45 s and 1.2 s later (`real/dlg1`): nothing changes but the caret. Ours
  has no hover look in the dialog either.
- **Selected name.** The highlight is the text's own width, 9 rows from the field's top row, and
  a one-pixel black caret blinks in the column after it (`real/dlg1`). Ours filled 5 px a letter
  one row lower and drew no caret; now it follows (`REBORN_ATTR_OLDSEL`; blink taken as
  Windows' default 530 ms, not measured). Name field difference 13.1 -> 5.2, dialog 3.3 -> 2.8.
  What is left is the letters: real's are the system's edit-control font (under wine, 30 px for
  "Sphere 2" against our 33) and its highlight colour (10, 36, 106) the system's.
- **Place.** Opened from the A chiclet the dialog hangs off it: chiclet at (703, 504), dialog at
  (725, 516), so chiclet + (22, 12), kept on the screen. From the menu it stays centred (not yet
  captured). `REBORN_ATTR_CENTRE` centres it always. It casts the dialogs' drop shadow.
- **Fields** are white with small centred text; values are in Bryce units, 10.24 to one of ours,
  with at most two decimals and no trailing zeros: the 2 x 4 x 2 ellipsoid resting on the ground
  reads Origin and Position 0 / 20.48 / 0, Rotate 0 / 0 / 0, Size 20.48 / 40.96 / 20.48. Typed
  values are taken in the same units. `REBORN_ATTR_RAWUNITS` shows ours, `REBORN_ATTR_OLDTEXT`
  the old grey fields.
- **Name.** The name is selected when the dialog opens (white on navy) and typing replaces it.
  A new ellipsoid in a scene with one sphere is "Sphere 2": spheres and ellipsoids are named
  after their class (`REBORN_OLDNAMES` keeps the palette name). Other classes' names are not yet
  captured.
- **Labels.** "Transfer Material of Negative Boolean" is the image element "transfer negative" at
  its opacity of 0.5 (full when the role is negative); "Absolute Coordinates" is drawn greyed
  beside the menu triangle. The bottom strip takes its colour element (113 grey).

Open: the field font is Bryce's helvetica at 8 px where real uses a lighter face; the Linking and
Animation tabs and the coordinate menu are not yet compared.

### Linking and Animation tabs

Real captures real/attr2 (same steps, then a click on each tab). Difference over the dialog:
Linking 14.1 before the tab could be scripted, 2.45 with it, 1.21 now; Animation 1.14 -> 0.86.

- Set options carry Bryce's own marks: the red "radio on" dot for one-of-several and the red
  "check on" tick for switches (also the General tab's flags), not black squares.
- A new object has Show Handles ticked, Show When Selected, Do Not Align and Make One-Shot.
- The parent and track fields are white with bold grey text, "None" when empty; the position on
  a path shows only for an object that has one.

## Family dialog

The family chiclet opens the Family dialog beside it (chiclet at (703, 517), dialog at (725,
529): the same (22, 12) offset as Object Attributes). Art and layout from Data/editfamily.dat;
the 25 swatch colours are read off the real capture real/fam (each swatch one flat colour; family
0 is the default grey 85, and the umbrella group's (0, 102, 83) is family 22). Each swatch is its
element's rectangle with a one-pixel outline, red on the chosen family; the bar's slot shows the
chosen colour and the status line "Default Family". Difference over the dialog 1.5. OK gives
every selected object the family's wire colour.

Names: real/fama and real/famb click every swatch in turn; the status line reads "Default
Family" for the first and "Family 2" to "Family 25" for the rest, as ours does.

Colour slot (real/famc, famd): a plain click shows nothing; pressing it drops Data/colorpicker.dat's
strip with its left edge on the slot's and its top 2 px below it (739, 693 on duck). While held,
the slot's right half shows the colour under the cursor, from the strip or from anywhere on the
screen (over family 13's swatch it shows that blue); letting go recolours the chosen family's
swatch and slot, and OK gives the selection that colour. Ours over real: slot exact, strip 0.33
mean, dialog 1.59. REBORN_FAMILY_NOPICKER: the slot does nothing. Script step
`familyslot:x,y,x2,y2[,1]` holds the slot, moves, and optionally lets go.

Save (real/famsave: duck, new ellipsoid given Family 13, Ctrl+S): each object record holds its
family number at 0x1dc (0-based: 12) and colour at 0x1e0, in the record's byte order. Ours writes
both for objects whose colour no longer matches their record (`br3::save_families`); duck's
ground given Family 13 saves with exactly those 8 bytes changed. The number is the one chosen in
the dialog, else the palette's, else the record's. REBORN_NOFAMILYSAVE: not written;
REBORN_FAMDEBUG prints what is written.

A new object of a kind the file has no record of is saved too (rechecked 2026-12-15: duck with a
new cube, cone, torus, pyramid, radial light, terrain or stone each saves the new record; real
opens the cube's save exactly as ours does, 0 pixels apart, real/nsopen).

## New objects from the Create palette

Real Bryce 3D captures real/new_<class> (duck scene, one click on the palette icon, then a click
on the A chiclet). "Handles" counts 3 x 3 cells of the selection handles and chiclet outlines that
coincide with the real ones; the difference is the blurred mean over the document.

| class | handles (real / ours / shared) | difference | change |
|---|---|---|---|
| sphere | 49 / 49 / 49 | 1.00 | wire steps |
| ellipsoid | 49 / 49 / 49 | 1.05 | wire steps |
| cylinder | 49 / 49 / 49 | 0.88 | wire steps |
| cone | 49 / 49 / 49 | 0.90 | wire steps |
| pyramid | 49 / 49 / 49 | 0.89 | none |
| cube | 49 / 49 / 49 | 1.01 | was hanging one unit above the ground |
| torus | 56 / 56 / 56 | 0.98 | was lying flat and floating; now upright, 2 x 2 x 0.5 |
| terrain | 45 / 45 / 22 | 2.28 | box 8 x 2 x 8 (was 8 x 3 x 8), one massif on a flat base |
| stone | 48 / 47 / 5 | 1.76 | rests on the ground; its shape is random in both |

- **Wire resolution.** Bryce's wire pass (0x5d3ca0) gives each object's wire routine the view's
  count 32 (set at 0x5d21c2), or 16 (0x5d21c8) when the object is selected (flag bit 0, 0x571f10)
  or is a selected group (vtable +0xa8); the camera always gets 32. Members of a selected group
  keep their own bit clear, so they stay at 32. Ours now draws the selection at 16 and everything
  else at 32 (REBORN_WIRE_HALFSESSION: the old rule below). The old observation: objects made in
  the session (selected on creation) are drawn in 16 steps, objects loaded from a file in 32 (blurred difference at 32 / 16: new cylinder 2.48 / 1.50, new cone 2.01 / 1.58, new
  ellipsoid 4.42 / 2.28; loaded calypso 1.459 / 1.642, arrangingobjectscompleted 8.51 / 9.05
  whether its group is selected or not). A new terrain likewise gets 16 grid lines. This is
  explained by the selection rule above. `REBORN_WIRE_NOHALF`: 32 for all.
- **Names.** "Sphere 2" (ellipsoid, one sphere already in the scene), "Pyramid 1", "Cone 1",
  "Cylinder 1" in the real dialogs: the class name, capitalised, and a count. Cube and Torus
  follow the pattern but their dialogs were not captured (the click missed the chiclet).
- **Sizes** read in the real dialogs: pyramid, cone and cylinder Position 0 / 10.24 / 0, Size
  20.48 cubed, as ours now show.

Open: the real terrain's box reaches about two pixels lower than ours; the stone's size and its
low-polygon look; real draws the ground shadow of a new terrain where ours has none.

### Hover states

Real captures `real/hov1` (duck scene, cursor parked on twelve points of the Create palette, the
time controls and the document), `real/hov2` (eighteen points of the left palette and the display
palette), `real/hov4` (the display palette's tools) and the time series `real/pul1`-`pul4` (one
element grabbed every 51 or 256 ms) against ours with `REBORN_SCRIPT=hover:<x>,<y>[,<ms>]`, the
third number being how long the cursor has been there:

- **Icons pulse.** The hilited image of an icon under the cursor (Create palette objects, the
  left palette's camera controls) is blended over the resting one with a weight that moves in
  time: 140 / 256 when the cursor arrives, held about 1.05 s, then one step of 20 every 51.3 ms
  (104 steps in 5.33 s): down to 0, then bouncing between 0 and the whole image, 26 steps
  (1.33 s) a turn. Measured on the sphere icon as the least squares weight of real - idle on
  hilited - idle (`pul1`, 60 frames; `pul2`, 30 frames at a quarter of the rate, which shows the
  steps follow the clock and not the grabbing). Ours at 500, 1300, 2150 and 2500 ms against the
  real frames of those times: 0.003 to 0.028 levels on average, 9 at most. The first version drew
  a fixed 39 / 256, which was one sample of the pulse. `REBORN_HOVER_STILL` keeps 140,
  `REBORN_HOVER_K=<weight>` any fixed weight, `REBORN_HOVER_FULL` the whole image.
- **Tab titles** ("Edit" in the Create palette) do not pulse (`pul3`: one picture for 2.6 s):
  the title's own image at half weight over the faint one in the background, 0.03 levels from
  real on average, 1 at most. `REBORN_HOVER_TEXT`.
- **Display palette.** The strip right of the document is bare until the cursor comes to it:
  its tools are elements of opacity 0. Real shows them in two parts (`hov4`, `hov5`, `hov7`,
  `pul4`, `pul5`; the cursor jumps from point to point in these captures):
  - the options above the foot, once the cursor is on that part of the strip: the image
    "tools background" replaces the strip, and each option that is on draws its own image over
    it. In the duck scene "plop render mode" and "hide underground shadows" are on; the other
    seven are as the background has them. An option that is off shows its image at half weight
    under the cursor (depth cue: 162 to 174 of 186).
  - zoom in, zoom out and pan at the foot ("display top", 20 x 66), once the cursor is on the
    foot or within 8 px of it: the image "display tools bottom", and the tool under the cursor
    in its "prelite" image over that, clipped to the palette. Steady, no pulse.
  - a part that shows stays while the cursor is on the other; both go when the cursor is beside
    the palette ((1070,600), (1070,760), (1029,800)). After a jump far away real leaves them
    showing ((300,300), (1100,500), (1029,850)), which a mouse cannot do, so ours hides both
    anywhere off the palette's 8 px surround.
  Eight cursor paths against real: the strip (40 x 375 px) differs in one pixel each. It showed
  nothing before. `REBORN_HOVER_NOREVEAL`, `REBORN_TOOLS_ALLON`.
- **Help text** in the status lines: the bytes are Mac Roman and the outline fonts are indexed
  by byte, so "Render Options" now ends in its ellipsis (0xC9) instead of a breve. The help is
  drawn one pixel right, as the object counts already were: the sum of the two lines' mean
  error over ten helps falls from 249 to 132 and every one of the eighteen `hov2` frames gets
  closer or ties. `REBORN_HELP_NOSHIFT`. Real's glyphs still sit up to half a pixel from ours
  (best unrounded offsets run from 0.5 to 1.5 px by string), so its centring rule is not found;
  `REBORN_TEXT_CENTRE` and `REBORN_TEXTDEBUG` are there to measure it.
- The view control, the buttons and the option menus of the left palette change nothing in real
  or ours; neither do the time controls or the document.
- Mouse drags of an object in the view and of the link and target chiclets never reached their
  handlers (the general cursor arm matched first; only scripted drags worked). They come first now.

Measuring tools: `REBORN_SCRIPT=elems` lists the elements that react to the cursor (`elems:1`
every element) with their rectangles; `REBORN_HOVERDEBUG` prints the hovered element's palette,
and with `REBORN_HOVERDUMP=<dir>` writes its images (colour beside alpha).

Open: The help line is blank in real on the first
hover of some elements (marker pen, zoom in once) where ours shows the text. Which display option
images belong to a rendered view ("image mode 0 / 1"). Hover over the dialogs.

### Edit tools by part

Resize, Rotate and Reposition are made of parts: the cube and its six handles, three rings, six
arrows. Ours took each tool as one piece (one highlight, one kind of drag).

- **Which part.** The alpha of a tool's resting image is the map: 255 around the tool, and on
  it the index of the state that belongs to the part ("resize": 1 all, 2 x+, 3 x-, 4 z+, 5 z-,
  6 y+, 7 y-; "rotate": 1 y, 2 x, 3 z; "reposition": 1 x+, 2 x-, 3 y+, 4 y-, 5 z+, 6 z-).
  Real with the cursor parked on 80 points over Resize (`real/grid_rs`): the 29 points that
  change the picture show exactly the state the alpha under them names, the other 51 have 255.
- **Hover** shows that part's "normal" image whole and steady (weight 254-255 of 256 at 0.45 s,
  no pulse), with the tool's options triangle left over it; the pressed part shows its
  "selected" image. Ours against the real frames at ten of the points: nothing differs on the
  tool. `REBORN_EDIT_WHOLE`: one piece, as before.
- **Drags**, numbers read off real's Object Attributes after dragging on a new sphere (size
  20.48, origin 0 / 10.24 / 0; `real/ed1`-`ed4`), ours reads the same:
  - Resize X+ handle, 30 px right: size X 26.62, origin X 3.07. One hundredth of the size at
    mouse down a pixel, the far side stays put. 30 px up changes nothing. The X- handle grows
    the other side. The cube, 20 px right: 24.58 on all three axes about the centre.
  - Rotate Y ring, 30 px right: Rotate Y 15, half a degree a pixel (ours was 1.15); the X and
    Z rings read -15 (`ed5`, `ed6`).
  - Reposition: a drag to the right moves along + of the arrow's axis whichever end is taken,
    1.024 Bryce units a pixel: the X- arrow 30 px right reads origin X 30.72 (`ed7`), and after
    the X+, Y+ and Z+ arrows the wireframe's bounding box is within 11 px of ours on moves of up
    to 130 px (ours moved a fifth of that, in the view plane).
  - A drag up or down does nothing on a handle, a Y arrow or the Y ring (`ed1`, `ed7`).
  `REBORN_EDIT_RATE`, `REBORN_MOVE_RATE`; script `resize:dx,dy,part[,1]`.

Object Attributes shows two decimals and a bare 0 (real: 25.60, 15.00, -15.00, 0; `ed4`-`ed8`),
where ours dropped trailing zeros. `REBORN_ATTR_TRIM`.

With Alt held the X+ handle resizes both ways about the centre (30 px: size X 26.62, origin X
0; `ed9`), as ours does. A drag that starts on the tool but on none of its parts does nothing
(`ed10`); ours resized there.

The alpha part map is confirmed on the other two tools as well: Rotate on all 34 points of
`real/grid_ro`, Reposition on all 80 points of `real/grid_rp` (a 7 px grid over the tool; 27 on
an arrow, each lighting the arrow the map names, 53 on none and lighting nothing).

The part under the cursor pulses, as an icon's highlight does but from the top (`real/pul6`:
cursor parked on Resize's X+ handle, 70 frames 51 ms apart): the "normal" state whole until
0.94 s, then 20 of 256 less each 51.3 ms tick down to nothing (1.60 s), up to whole (2.26 s) and
so on, 26 ticks a turn. Ours drew it whole and steady; with the first tick 896 ms in it is
within 5 of 256 of real on all 70 frames (`REBORN_PART_STILL`: as before). The mouse held down
on a part shows its "selected" state whole.

With Alt held a handle shows the state of its axis both ways. Real, each of Resize's seven
parts grabbed 0.45 s after the cursor arrives and again with the mouse down on it
(`real/alt2`; weight 1.00 and residual 0.10 on all 14, and the seven presses without Alt give
the handles' own "selected" states): X+ and X- show "resize x normal" and pressed "resize x
selected", Y and Z likewise, and the cube stays "all". Ours showed the handle's own state; now
it follows (`REBORN_NOALTLOOK`), the same picture as real on Y- as Alt goes down (`real/alt1`
s9, 0 difference).

### Sky & Fog palette under the cursor

Real, cursor on ten points along the palette (`real/hov8`): no picture changes at all, only the
help lines. Ours agrees on the picture. Elements that have help but no states (the cloud
frequency graph, the sun control) were not found under the cursor, so their help did not show;
now every element with help is (`REBORN_HOVER_STATESONLY`: as before). "Clouds /
Frequency/Amplitude" then matches real.

A help line of two characters or fewer (only the size, "00") is emptied by Bryce 3D.exe
0x4063c4 / 0x40646d, and with the bottom line emptied the top one takes the lone-line path at
0x4066c6, as a help with no second line does. Real puts every lone line on one baseline whatever
its size: "Zoom Out" and "Pan Tool" (12 px) at 808.4 and 809.1, "Render" (22 px) at 808.3, "Sun
Control" (21 px) at 809.0 (`real/hov9`, `real/hov8`; fitted in quarter pixels, and the same
frame comes back on each of three visits to "Render"). Ours had 808, 808, 806 and 803; now 809
for all (`REBORN_HELP_LONE`, `REBORN_HELP_OLDLONE`), summed mean error over the four 36.3 ->
13.3. 0x4066c6 gives the top text opts 0x500 and moves its rect by smpte.top - smpte.bottom - 4;
if the rect starts at the foot of the multiplex container (not read) that is 787..812, and the
fitted baseline is 3 px above its bottom, so 0x100 would be bottom alignment. Real's
half-pixel spread between strings of one size is not explained.

Off every element with help the lines keep one of two states (`real/hov11`, `real/hov12`: the
cursor glided 5 px at a time, 31 stops). Leaving an element with help blanks both lines, and
they stay blank over palette background and beside the palettes (Render to (300,700); Sun
Control to (540,290) and on to (900,270); (800,822) to (450,800)). The view area brings the
object counts back (Sphere to (600,330); (450,800) to (640,228) across it), and from there they
stay over palette background ((370,760), (900,270), (1000,270), (699,797)). Ours showed the
counts whenever no help did; now it follows this (`REBORN_HELP_NOBLANK`), the five states
compared matching real (blank exactly; counts and "Render" at the text's usual 3.5-4.1).

When the cursor is jumped from point to point instead, real often shows no help at all on
arrival (`real/hov9`, `real/hov10`: 8 of 13 and 9 of 12 stops blank, not repeatable for the same
element) and can keep a help showing where a glide would have blanked it (`real/hov8`). A mouse
cannot jump, so this is not modelled; captures of help need the glide (`real/shot3.sh`).

### Pressed look

With the mouse held down on it an element shows its "selected" image whole, and an edit tool the
"selected" image of the part pressed. Real (`real/prs1`, a frame taken with the button down) on
the YZ camera control, the sphere icon, Resize X+, Resize all and the Rotate X ring: ours has no
pixel more than 4 levels off on any of the five (it kept the hover look before).
`REBORN_NOPRESSLOOK`; script `press:x,y`.

## Deep Texture Editor

Compared with real Bryce 3D: oldcanyon, Ctrl+A, Ctrl+M, then the second button at the top left
of texture tray A (812, 325), which opens the editor on WAVE60 (`real/dte2`, `real/dte3`; the
first button opens the "Edit Texture" popup instead, `real/dte1/edittex.png`). The editor sits
at (320, 272), centred. Everything real draws over "dte background" was located by differencing
the two and matching the difference to dteditors.dat's elements. Mean difference over the
editor 9.3 before, 3.5 after (outside the four previews 4.1 -> 1.1). `REBORN_DTE_OLD` draws the
earlier stand-in.

- **No panel at first.** Real opens with none of the noise, filter and phase panels showing;
  a rock or a component's corner button opens one. Ours showed the noise panel.
- **Swatches** are the colour through "color tab", a 15 px disc (ours were squares).
- **Output buttons.** A component's C, A and B buttons show their pressed art ("c1 color" ..)
  when on; component flags 0x6 light C and B, as on all three WAVE60 components, so C = 2,
  A = 1, B = 4. The combination's own buttons are not drawn. Ours drew yellow bars.
- **Tabs 2 and 3** light ("comp2 hilite", "comp3 hilite") when the component is there.
- **Corner buttons.** The component the panels act on shows its noise, filter and phase
  buttons ("c1 noise" ..): component 1's three are lit on opening.
- **Preview shape.** The flat button shows "flat selected".
- **Blend names** come from the file's menu, the stored mode 1-based: WAVE60's 1 and 10 read
  "Combine" and "Blend Slope". Style "blend mode" (Helvetica 14, grey 0xa7), centred in the
  element. Ours printed "Multiply" and "Max" in the bitmap font.
- **Status line** reads "Deep Texture Editor" in style "status text" (Helvetica Bold 15, grey
  0x8e), 1 px up and left of its rect (best of 35 shifts). Ours printed the component's noise
  settings. `REBORN_DTE_STATUS0`: at the rect.
- **Flat previews** sample as the tray thumbnails do (point (u * 0.2, v * 0.2, 0) with the
  slope globals, `labthumbs`): real's previews are that large-scale picture, stable after 20 s
  (`real/dte3`), and the editor difference falls 6.8 -> 3.5. Scales 0.3 to 0.8 all score worse
  (`REBORN_DTE_PSCALE`). `REBORN_DTE_OLDPREVIEW`: ours as before. Real's finer detail is the bump
  lighting (see "Component previews lit by the bump" below).

- **Panels** (`real/dte4`: the noise, filter and phase rocks clicked in turn). Each rock adds its
  panel and the others stay, so all three can show; ours showed one at a time. They sit where
  ours did (0 px). Text is in the file's styles: the filter's name from its "filter function"
  menu indexed by the kind (WAVE60 component 1: 9, "X(a*Slope+b)") in "filter list", centred;
  a, b and c in "filter values" with up to four decimals and no trailing zeros (-4, 2.4747,
  2); the noise and phase values in "np values". The selected component's bullet ("filter
  bullet", "np select bullet") marks its dot; the phase pin sits at the left end for 0, the
  noise pin at the middle with the value 0 (WAVE60's frequency is 41.9, so the noise slider is
  taken to be a change from the texture as opened; `REBORN_DTE_NOISEFREQ` shows the
  frequency). A click goes to the showing panel under it, topmost first; a second click on a
  rock is taken to hide its panel (not captured). Difference with all three open: filter panel
  38.8 -> 3.8, noise 22.6 -> 2.1, phase 2.8 -> 1.9, editor 14.0 -> 4.0.

- **Menus** (real/dteb, real/dtef: oldcanyon's WAVE60). A click on a blend mode opens a
  native popup of 19 modes at the click + 3: Parallel, Combine, Average, Multiply, Maximum,
  Minimum, Add, Sub, Blend v1, Blend v2, Blend Slope, Blend Altitude, Blend Orientation,
  Fast Slope, Blend Random, Blend Min, Blend Max, Proc Blend, Difference. The stored mode is
  the item's index (WAVE60: Combine 1 and Blend Slope 10 ticked), and the status line reads
  "Blend Mode". The filter panel's function name opens its 14 functions the same way, with
  the kind ticked. Ours cycled through 8 modes and the functions on each click
  (REBORN_DTE_BLENDCYCLE keeps that). Both menus match real's rows, tick and width within
  2 px; their text is our outline Helvetica, where real has wine's unsmoothed bitmap font
  (menu diff 12.4).
- **Black surround.** With the editor open real shows only the editor on black. Ours left
  the lab's time strip showing below it (screen diff 2.65 -> 0.95). REBORN_DTE_OVERWS keeps
  what is underneath.

- **Filter curve** (real/dtef s4). Bryce's routine 0x47b8ad does not plot the filter against its
  input: for each column i of the preview (w 101, h 67) it sets t = i / (w - 1), puts t in the
  slope, altitude and orientation globals (0x637358, 0x637500, 0x637388), feeds the filter
  (0x5a41d0) the test signal (1 - sin 12.48t) / 2 (0x5aa880 mode 0; 12.48 at 0x6233f0) and
  plots y = bottom - trunc(trunc(h f) 0.95) - 2 (0.95 at 0x6233f8, just under 0.95 as a double,
  so 60 gives 56). That is why WAVE60's "X(a*Slope+b)" (a -4, b 2.4747) oscillates and is 0
  once a*t+b goes negative. Each column is lit (0, 126, 97) at its point and fades linearly
  towards its neighbours' points; column 0 is not drawn. Preview difference 0.04 levels (two
  top pixels real leaves dark, at columns 1 and 31, not explained); filter panel 3.99 -> 3.35.
  The modern editor plots the same curve. REBORN_DTE_OLDCURVE: the filter at constant slope.

- **Edit light and panel text** (real/dte4 s5, s7). The noise and phase panels' edit button
  ("noise edit", "phase edit": no states of their own) rests lit as soon as its panel opens:
  "np edit prelite" at 3/4 opacity (13 -> 0.3 levels over the button). The panel texts are
  lower than the top-of-rect baseline the blend-mode names use: a, b, c and the noise and
  phase values (sizes 11 and 12 in 16 px rects) 3 px, the filter's name (14 in 19) 2 px. All
  these txels have flags 0x23 (`txels` example); what places them is not decoded. Filter panel
  3.35 -> 1.65, noise 1.21 -> 1.02, phase 1.70 -> 1.50. REBORN_DTE_NOEDITLIGHT and
  REBORN_DTE_TEXTTOP restore the earlier drawing.

- **Noise editor** (real/dten s8: noise rock, then its edit button; real/dten2: X right twice,
  XY right, YZ left, then Type). Each component stores its noise's direction and frequency as
  integers after its noise word (c+0xc: XY, YZ in degrees, X, Y, Z; the phase noise's at c+0x28),
  and Bryce shows exactly these (WAVE60 component 1: 12, 195, 36, 109, 36; the read-out code is
  0x47ea90, the values truncated). The file's matrix is built from them: rows X (cos a, sin a cos
  b, -sin a sin b), Y (-sin a, cos a cos b, cos a sin b), Z (0, sin b, cos b) with a = XY, b = YZ
  (`btexture::noise_matrix`); the phase matrix is the same with XY + 90 and the scales over 360
  (`phase_matrix`). Both reproduce every component of every scene in workdata/scenes (5390;
  worst relative difference 9e-11, `npcheck` example). The editor shows the type and mode
  (accumulator) by name from the file's Type and Mode menus (27 and 13 items), "Octaves: n"
  from the left of "octaves text", the five values centred in white "np values" type, and the
  1D / 2D / 3D button of the dimension lit. Each arrow steps its value by 1 (YZ wraps at 360)
  and the matrix is rebuilt; Type opens its menu at the click with the type ticked (Mode is
  taken to do the same, not captured). The preview is Bryce's 0x47f570: a cube corner at (34,
  26), faces sampled at whole-pixel points through the values' matrix times 0.00625, the raw
  accumulated noise (no turbulence or filter) as 255 - trunc(v k) with k 160 / 100 / 255 for
  the left, right and top faces, 63 x 63 with the last row and column black. Dialog difference
  10.1 -> 2.6 levels, the preview 122.7 -> 0.00 (equal to real), also after the four arrow
  clicks; texts within a pixel; the Type menu 2.3 (font). Direction and Frequency only light
  (their function is not known). REBORN_DTE_OLDNEDIT and REBORN_DTE_OLDNPREVIEW restore the
  earlier editor.

- **Component previews lit by the bump** (real/dte3 s13 flat; real/dtes s7 cube, s11 sphere).
  Bryce's preview routine 0x5b16e0 lights every preview: the normal less 10 times the
  texture's bump vector, s = (nz + 1) / 2 + 0.8 ny clamped to [0, 2], each channel trunc(c s).
  The "finer detail" ours lacked was this relief. Colour when a component has the colour
  output, else grey trunc(254 v) for alpha, else 0x7f7f7f; the combination bumps when any
  component's bump word is set. The cube: A = (x - c - 12) / c, B = (c - 12 - y) / c (c = n / 2)
  picks the front (both negative; point (0.2 A, 0.2 B, 0)), right (A > B; (0, 0.2 (B - A),
  0.2 A), normal x) or top face ((0.2 (A - B), 0, 0.2 B), normal y), slope 1 - |ny|,
  orientation |ny|, altitude 1 + 3 py. The sphere: normal (x - c, c - y, c - r) normalised, the
  point 0.2 times it inside r <= c and the origin outside, slope 1 - |ny|, orientation nx in
  [0, 1]. Previews (c0, c1, c2, c3): flat 21.6 / 8.2 / 5.1 / 42.8 -> 0.8 / 0.9 / 0.6 / 0.9,
  cube 70.5 / 55.4 / 16.3 / 60.3 -> 0.9 / 1.2 / 0.7 / 1.2, sphere 55.5 / 57.9 / 19.4 / 71.5 ->
  0.6 / 0.4 / 0.3 / 0.6. REBORN_DTE_NOPSHADE leaves them unlit; REBORN_DTE_OLDSHAPES keeps the
  old cube and sphere.

Saving (Ctrl+S after the editor's OK): the edited texture goes back into the material's own
C3dTexture record (`btexture::write_diff`, called from `br3::save_materials`): only the fields
that differ from the record as the file has it, each written as `Texture::parse` reads it (flags,
noise and phase words, frequencies, filters, colour maps, matrices, blend modes, component
count). No texture record is shared between materials (1044 diffuse textures over the 88
library scenes), so the edit stays with its object. examples/texwrite: every one of the 3198
texture records in the library writes nothing when unchanged and reads back each changed field.
oldcanyon, its rock noise switched from RND Linear to Sine and saved: one byte differs (the noise
word, 22 -> 6), and real Bryce opening that file shows Type Sine in its noise editor
(real/texsave s6). Textures that ours only approximates are not written. REBORN_NOTEXSAVE: not
written.

Menu hover (real/dteh: noise editor Type menu open, cursor on Sine, Square, RND Linear): the
item under the cursor gets the selection navy (10, 36, 106) across the menu, x 591..721, 19 rows
(441..459, 460..478, 517..535) with white text; ours lands on the same pixels, and the tick on
the current type (RND Linear) is the same 7 x 7 mark. Left: the item text, 13 levels over the
text columns. Real's menus are drawn in the system font, here Wine's Tahoma 8 pt clone; ours
uses Bryce's helvetica. Neither MS Sans Serif 8 (sserife.fon) nor Windows' own Tahoma 8 drawn by
GDI gives Wine's glyphs (the S is 5 px wide in both, 6 in Wine), so this follows the system the
capture was made on, not Bryce.

### Hover

Real (real/dteh, oldcanyon's WAVE60, cursor glided onto ok, the cube preview, the Noise rock,
c0's colour mode and add texture):

- The status line shows the element's help line from dteditors.dat (ixtx records, no size prefix
  here: "ok", "Render Preview:  cube", "Noise Dialog", "Color Mode", "Texture Library..."), in
  "status text", 1 px up from the rect's corner (the title "Deep Texture Editor" is also 1 px
  left). The smallest element under the cursor with help or a prelite wins; panel elements count
  only while their panel shows.
- Buttons light with their prelite state when their imel flags have 0x800 (ok, cancel, rocks,
  shapes, colour modes); "add texture" (0x33) has a prelite image but stays unlit, as real.
  State names can carry a stray leading byte ("Fcube prelite") and the shape buttons' lit art is
  filed as "cube hilite" / "sphere hilite"; both are looked up. Lit regions match real within
  0.4 - 1.1 levels (the cube was 22.3).
- REBORN_DTE_NOHOVER turns this off; REBORN_DTE_HELPUP puts the help line 1 px higher, as
  before. The preview shape that is shown does not light (REBORN_DTE_SHAPELIT).

## Advanced Motion Lab

Compared with real Bryce on duck (real/amb1 s4: timepalette ▸ time room button, nothing
selected). Whole lab: mean difference 44.8 → 2.5 levels (rows 69.9 → 0.9, curve panel 13.7 →
1.0, preview 111.9 → 13.3). `REBORN_TR_OLD` restores the earlier stand-in (dark panels, bitmap
text, keyed-here objects only, rendered preview, invented easing).

- **Rows.** Every top-level object in scene order, then the camera; objects linked to another
  object are folded under it (duck's Sphere 1 sits in Mesh 1's member list, so it has no row and
  Mesh 1 shows "bar label arrow closed", which stays closed when its property rows open, so it
  may instead mark the current object). Each row is timeroom.dat's 20 px "bar": "show" eye,
  name in "big bar font" (caps from row + 4), "bar empty" groove, "bar green" from the first key
  to the last, and a 2 px "timemarker" per key (red for the camera, green otherwise; only these
  two colours are seen).
- **Keys from the file.** The importer collects each object's Obj_e / Cam_e key times
  (`Import::key_times`, by block id; key 0 at 0, later keys' time 44 bytes before the value).
  Rows keep keys set in this session when there are any; file keys are shown but not dragged.
- **Time scale.** Opens at 100 px a second whatever the animation's length (duck's 20 s shows 0.0
  to 4.4). White ticks every 10 px, 4 px every 20, 6 px every 40 with "timescale font" labels; the
  scrubber is a 2 px light line over the rows. The scale indicator's arrow sits 15 px in at this
  scale; its place at other scales is not measured.
- **Velocity presets.** The eight buttons show their curves: control points measured from the
  capture (cyan), joined by a Catmull-Rom curve in anti-aliased blue on 43 grey. Easing now follows
  these curves (the oscillating preset ends back at the start).
- **Curve panel.** 43 grey, scales ticked as real (25 along the top, 17 down the right) and
  labelled "0.0"; the curve is drawn only for a selected object (not compared).
- **Read-outs.** Time code in white "timescale font"; the object read-out shows the selected
  object; the time-range read-out is empty, as real's.
- **Preview.** The workspace wireframe drawn at 232 x 176 over docwindow.dat's paper; rendering
  waits for the render buttons.

- **Property rows** (real/amb2: Mesh 1's name clicked, then Rotation). Clicking an object's
  name opens rows for its tracks, in file order, named Position, Rotation, Scale, Shear, Origin
  (Obj_ePosition, Obj_eOrient, Obj_eScale, Obj_eShear, Obj_eOrigin; `Import::track_times`).
  They have no eye; their names are "small bar font" from x 42, yellow when selected; each
  shows that track's keys. The arrow does not change when a row opens. Once the rows overflow,
  the scroll bar is drawn (groove, knob, arrows). Mean difference 2.5 (opened) and 2.7 (Rotation
  selected).
- **Property curve.** With a property row selected the curve panel shows purple axes, a dashed
  line (4 on, 4 off, 95 grey at half strength, so overlapping keys are brighter) at each key's
  time up the 0..length side, the object's preset curve in blue from corner to corner and cyan
  corner marks; both scales read 0 to the animation length (sixths along the top, quarters up the
  side); the read-outs show the property and the object. Selecting only an object shows none of
  this (real/amb2 s2). Camera tracks are named by their class (Cam_eFOV → "FOV"); real's
  names for them are not seen.

- **Unanimated tracks.** A property row whose track has a single key is named in dark grey (72):
  all five of Water Plane 1's (real/amb3).
- **Hover.** The button under the cursor shows its "prelite" state (zoom in / out, memory dots,
  which share "memory dot prelite"); the lab shows no help text (real/amb4). Lit regions match
  real within 0.3 levels. Selecting a row does not redraw the preview (real/amb2, amb3).

- **Buttons** (real/amb6). Presses go to the smallest element under the cursor ("top controls"
  covers the transport row and is drawn after it), by placed (nested) rectangles. The four
  beside the preview zoom it in / out by 1.5 about its centre and fit it (the blue box 19 → 29 px
  wide); they no longer change the time line. "drawer 2" .. "drawer 7" under the preview are the
  transport: to start, frame back, stop, play / pause, frame on, to end. "drawer 1" opens
  Animation Setup over the lab (real duck capture amb7: the dialog at the same place as from the
  menu); "drawer 8" changes nothing in real and does nothing here (REBORN_TR_NOSETUP: drawer 1
  only redraws). A held button shows its "hilite" state ("memory dot hilite" for the dots).
  While playing, and after a jump, the time line keeps the scrubber in view: past the end it
  moves so the line ends at the scrubber, starting on a tenth of a second, and its labels count
  from its first tick (duck played to 20.0 s reads 15.4 ... 19.8). At the end the lab matches
  real within 1.4 levels.
- **Preview content.** Real's preview is not the camera's view (real/amb1 s4, duck): it is the
  lab's own camera (Bryce class 0x52e0d0, kept at lab+0xbc), looking back at the scene camera,
  which is drawn as in Director's View (a blue box with an X on its lens face, dotted lines
  opening toward the viewer). Read with gdb on duck ($TEMP/ui/real/fitprobe.sh, breaking at
  0x460c60): on opening, the lab camera sits at (0, 3, -14.1421) in a frame turned -45 degrees
  about the vertical, so at world (10, 3, -10), looking level along (-0.7071, 0, 0.7071), field
  of view 1.0471973 rad (60 degrees), zoom 1, pan 0. The lab writes these on making the camera
  each time it opens (0x45844f-0x458600, the same constants as fit in view), so they hold on
  every scene. Ours uses that camera: dark-line F 0.946 on
  amb1 s4, against 0.892 for the view fitted before (eye 30 units from the camera at 187
  degrees, 0.906 of its zoom), which REBORN_TR_OLDVIEW (or REBORN_TR_VIEW=distance,azimuth,
  elevation,zoom[,aim right,aim up]) brings back; REBORN_TR_CAMVIEW shows the scene camera's own
  view.
- **Fit in view** (Bryce 0x460c60, called from 0x459b22 only while the preview shows the lab's
  camera). It puts the lab camera back at its opening place, zoom 1 and pan 0, then turns it,
  eye kept, to face the middle of the scene: the centre of the box round every object's box
  (0x56f680), the active camera's included, suns and other cameras left out. gdb on duck
  ($TEMP/ui/real/fitprobe2.sh, breaking at 0x460eac and 0x460f15): an infinite plane counts as
  its local 20 x 20 square (Water Plane 1, scale 0.4: x and z -4.1..3.9); the scene camera as
  the box -1..1 across and up and 0..1 ahead on its own axes (x -11.79..-9.67, z 7.56..9.68);
  the whole box (-11.79, 0.22, -5.62)..(23.49, 8.12, 9.68), centre (5.85, 4.17, 2.03), and the
  camera's frame now has its origin there, the eye 12.78 back, still at world (10, 3, -10).
  Each class has its own box (vtable +0x188; gdb on lighttut and arrangingobjectscompleted
  too, $TEMP/ui/real/fitprobe5.sh): a terrain its whole unit box (not its heights); an
  infinite slab (lighttut's OCEAN) the plane's square at its own thickness; a sphere its
  ellipsoid's box; cones, cylinders and tori round boxes (radius times the length of the
  local x and z axes' world images); the camera (0x530f20) the four corners (+-1, +-1) one unit
  ahead plus the points one unit behind and two ahead, from the table (-1, -1, -1, 1, 1, 1) at
  0x636e88. The camera counted is the scene's camera object, not the director:
  arrangingobjectscompleted, saved in Director's View, counts its Camera at (-10, 3, 10). Ours
  gives Bryce's whole box on all three scenes (lighttut (-8, -0.515, -8)..(8, 4.021, 8); arr
  (-10.71, 0.001, -8)..(8, 4.926, 10.71)).
  Cone lights and groups count too (gdb on calypso, $TEMP/ui/real/fitprobe6.sh: 46 boxes, its
  six cone lights and three groups among them). A cone light's box (0x53bd10) is its matrix times
  a ring (sin a, -1, cos a) every 15 degrees from 0 to 345 and the points (0, 1, 0), (0, 0, 0)
  and (0, -2, 0): ours from the record matrix agrees to 0.02 on all six. A group's box is its
  1%-padded box (see Group boxes), which sets calypso's bottom (y -10.523; the lights alone reach
  -10.306). Ours: calypso (-120.651, -10.523, -23.229)..(84.230, 112.946, 330.537) against real's
  (-120.657, -10.523, -23.229)..(84.230, 112.946, 330.537); duck, lighttut and arr unchanged.
  REBORN_TR_FITNOLIGHT, REBORN_TR_FITNOGROUP: without them, as before.
  Radial and square lights (gdb on citydesertdusklanding, $TEMP/ui/real/fitprobe7.sh: 83 boxes,
  two radial and three square lights among them). A radial light's box (0x59e630) is its matrix
  times (sin t sin p, cos p, cos t sin p) for p = k pi/24, k = 0..24, and t = j 2pi/24,
  j = 0..23: Sphere Light 3's x 3.151..18.397 is ours exactly. A square light's (0x5464c0) is
  its record matrix times the +-0.5 cube's corners (globals 0x636fa8.., set at 0x5420a0) and
  (0, 0, 0), (0, -1, 0). Every light object counts: Square Lights 4 and 5 are solids here (see
  the square-light rule in br3.rs) and Square Light 6 is off with intensity 0, yet real takes
  all three; Light 6 (rows 64 at y 13) sets the whole box's y range, -51..45. Ours keeps such
  lights' points in Scene::light_fit and uses them in group boxes too (city's 16 group boxes
  equal real's either way). Ours: city centre (69.686, -3.000, -2.620) against real's
  (69.686, -3.000, -2.621); y was 6.62 before. Calypso unchanged. REBORN_LIGHTPTS_CONEONLY:
  cone lights only, as before. Suns are left out. Square spotlights (C3dPyramidLight, 0x58dab0)
  take their base corners, apex, (0, 0, 0) and (0, -1, 0); a parallel light is C3dCubeLight, above.
  Ours: centre (5.83, 4.17, 2.08); after a pan, fit in view (real/pk s23) is dark-line F 0.84,
  against 0.22 when it only reset the zoom (REBORN_TR_OLDFIT). A later drag in the preview
  orbits about that centre instead of the world origin, as the camera's frame has moved. Open:
  Bryce also counts lights other than the sun; none of the probed scenes has one, so their box
  was not read and ours leaves them out.
- **Render preview and pan** (real/pa, real/pi: duck, lab open). Pressing "render preview" (the
  round button above the zooms) does not render: the preview turns to the camera's own view,
  still in wireframe, and stays so (pa s13 to s16). Ours matches within 3.5 levels.
  REBORN_TR_RENDERBTN: the button renders as before. "pan" (the bottom button) is a rate
  control: while it is held, the preview moves as many pixels a second as the cursor is from
  where it was pressed, the way it points (pi: 10 px below the press, the horizon goes 88 →
  105 → 123 at about 1.75 s steps; 20 px below, twice as fast). Ours lands on the same horizon
  rows (88, 123 after 3.5 s; script step `trhold:x,y,ms`). REBORN_TR_NOPAN: the button pans the
  time line as before. A second "render preview" press goes back to the view before it
  (real/pk: s27 is s23 again); ours toggles likewise. The horizon stays blue throughout in real
  (checked row by row on pi, pj, pk; a downscaled sheet had made it look grey). Once the view
  moves under "pan" or a drag, real draws it in draft until the button is let go: the duck
  is every 9th triangle, as in a workspace drag (pk s20 against s21; the same triangles show
  in ours, dark-line F 0.65 against 0.52 drawn in full, the rest being the known 14 px eye
  offset). Ours does the same; REBORN_TR_NODRAFT draws in full. "fit in view" after a pan (pk s23): see Fit in view.
- **Preview drag** (real/pj: duck, 40 px right in the preview, let go, then 20 px down). The
  drag orbits the view: across turns it about the vertical, down raises the eye so the
  horizon climbs. Ours orbits the eye and its aim round the world origin, 1 degree a pixel
  across and half a degree a pixel down (fitted: dark-line F 0.89 after the first drag, 0.87
  after the second). REBORN_TR_ORBIT=across,down[,pivot x,y,z] overrides; REBORN_TR_NOORBIT
  turns it off. The drag is drawn in draft, as for "pan". The lab camera's frame has its origin at the world
  origin until "fit in view" (gdb, see Fit in view), which fits ours turning about the origin; the
  drag routine itself was not read. Our horizon after the tilt is at row 37, real's 35.

Open: the end dots, dragging keys of file tracks, what the arrow
marks (only Mesh 1 shows one on duck: the object with a linked child, or perhaps the current
object).

## Setup dialogs (edittime.dat, docsetup.dat, prefs.dat, replicate.dat)

form.rs draws them from the file's art; compared with real Animation Setup (duck from the Motion
Lab's drawer 1, oldcanyon from Ctrl+Shift+N) and Document Setup (duck, animatecamera, Ctrl+Alt+N).
REBORN_FORM_OLD restores the earlier flat look.

- **Placement.** Centred on the screen, odd sizes rounding right and down (Document Setup 394 x 323
  at 443, 351; Animation Setup 350 x 230 at 465, 397), with the labs' drop shadow.
- **Art.** The background and panels are copied exactly; an alpha-255 blend left them 1-2 levels
  dark. Colour elements without art are filled ("bottom color strip" 113 grey, also under OK and
  Cancel). A file whose backdrop is not an element (prefs.dat's "prefs back") gets its largest
  free image at the corner.
- **Fields.** The white boxes are in the art; values are drawn in Helvetica 8, centred, black,
  1 px below the ftext baseline rule. Minutes, seconds and frames read "00". Document Setup opens
  with the width focused and selected: Windows highlight (10, 36, 106) one pixel round the
  glyphs, white text; typing replaces it.
- **Checks.** An on radio is the file's "microbead" (red dot, "button on" in prefs.dat) at the
  element's corner, matching real to the pixel. A lone check shows "check selected" ("check
  on"), the red tick of Constrain Proportions.
- **Labels.** "text mode" reads "Current" in its ixtx style. Labels centre when the ixtx flags
  have 0x80 without 0x40 (doc title 0xa3 centred; 0xfc and 0x63 left). This rule is inferred from
  those three only. The doc title is the document's file name.
- **Animation Setup values.** Frames truncate. Duck's 20.05 s at 15 fps reads 20:00 / 300 and
  oldcanyon's 10.03 s at 24 fps reads 10:00 / 240 (REBORN_ASET_ROUND rounds). Both open with
  "Extend or Clip" set (REBORN_ASET_SCALE: Scale).
- **Document Setup list.** The render resolutions are listed as real lists them: 1 : 0.25, 0.50,
  1.00, 1.50, 2.00, 3.00, 4.00, with the ixtx ratio at 5 px in and the size right-aligned 4 px in
  (Helvetica Bold 12, 0x696969). The chosen row is a bar of the row's colour element (black) over
  its rect, with ee-grey text.
- **AntiAliasing.** Real duck (flags 0x23bf) and animatecamera (0x63bf) both open with
  AntiAliasing, Normal and Superfine off, so the check is not the document's 0x2000 or 0x4000
  bit. Here it is on only after "Antialiased Render".
- **Match.** Animation Setup is within 0.41 of real; the red dots are exact and the rest is
  digit anti-aliasing. Document Setup is within 2.1: the title reads "shot" in the capture
  because the scene was copied under that name, and the row fonts differ slightly.

- **"Current" menu.** Clicking "Current ▾" opens a native menu 3 px right of and below the click:
  Current Time, Working Range Low, Working Range High, with a tick on the one shown. Choosing one
  keeps the edited time, shows the chosen one in the Current fields and relabels them "Low" or
  "High" (real aset_cur and aset_low captures; the Low state is within 0.40 of real). The
  working range defaults to the whole animation, and OK keeps it (`work_range`).
- **Hover.** None: real shows no change with the pointer over OK, Cancel, a radio, a field or
  "Current".

Open: Preferences' memory rows (Bryce Reborn's render-thread share) sit below the original
art; real has not been captured. Nothing uses the working range yet (playback and rendering
still cover the whole animation).

## Popup menus

Real Bryce's option popups are the system's own menus (under wine they show wine's menu look and
font). In an interactive run on Windows ours are too: the same items, separators, greyed rows
and ticks as a Win32 popup menu 3 px right of and below the click, so their font, highlight,
keyboard use and look are the system's, as Bryce's are on that machine (native_menu::popup).
Scripted runs (REBORN_SCRIPT / REBORN_SNAPSHOT) and REBORN_DRAWNPOPUP keep the drawn copy below,
which is what the captures are compared with.

Option popups are drawn in the native menu look measured on the real "Current" menu under wine:
- a flat 212,208,200 box placed 3 px right of and below the click, with 19 px rows;
- black text 19 px in (Helvetica 10.5, set as wide as the real font) and a 7 x 7 tick at
  (6, 5) on the ticked row;
- the row under the pointer in the selection navy with white text (confirmed by the real
  aset_mh capture: 10,36,106 over the full width and exactly the row's 19 px);
- the box 42 px wider than its longest item.

The box lands within a pixel of real. The glyphs differ, because the real font is a crisp
bitmap (render menu 13.9 overall). REBORN_POPUP_OLD keeps the earlier boxed list and items.

Further rules, measured on the real menus:
- **Separators** are 19 px rows: a 128 grey line at +8 and a white one at +9, full width.
- **Disabled items** are 128 grey over a white copy 1 px right and down. They take no
  highlight, and a click on one or on a separator leaves the menu open.
- **"&"** marks an access key: it is not drawn and the next letter is underlined.
- **Placement:** a menu too tall for the space below moves up to end 3 px above the screen's
  bottom (the render menu, clicked at y 638, sits at 603..1020).

### Palette option menus

Each one's items and ticks are the real program's on duck (captures opts, opt_view, opt_cam,
opt_edit with everything selected, opt_sky). All eleven land on real's rows, separators and
ticks, with widths within 2 px:
- **Nano preview:** Sky Only, Full Scene ✓, Wireframe | Auto-Update ✓ | Current View ✓,
  Director's View, Camera View, From Top, Right, Front, Left, Back, Bottom.
- **View options:** Director's View, Camera View ✓, From Top, Right, Front, Left, Back,
  Bottom | Reset Views.
- **Camera options:** Center Scene, Center Selection, Eye-Level Camera | Camera >> Director,
  Director >> Camera | Edit Current Camera....
- **Trackball options:** Trackball, Center to Selection, Tripod (all three greyed with
  nothing selected), Free Camera ✓. The default camera mode is now Free, as real duck shows.
- **Render options:**
  - AntiAliasing Off ✓ / [Normal Quality] / Fine Art [Slow];
  - Spatial Optimization Off ✓ / Low / High;
  - Report Render Time;
  - Perspective ✓ / 360 Panorama / Mask / Distance / Altitude Render;
  - Default 480:360, Small 320:240, Standard 640:480, Super 16mm 640:384, Cinemascope
    640:240, Photo 768:512.
- **Materials options:** Edit 2D Pict Textures..., Edit 3D Solid Textures....
- **Resize / Rotate / Reposition:** Object, World ✓ or Camera Space | Unscale, Unrotate or
  Unreposition | (Resize: Flip X, Y, Z |) 3D Transformations....
- **Randomize:** 2D Disperse ✓, Rotate, Size, Size/Rotate, then the same four for 3D.
- **Sky&Fog:** Auto Update, Link Sun to View ✓ | Stratus Clouds, Cumulus Clouds | Reset
  Sky | Edit Sky&Fog....
- **Sky mode:** Soft ✓, Darker, Custom Sky, Atmosphere Off.
- **Convert object** opens no menu in real.

What the items do here:
- **Views:** the From views and Camera View switch the view; Reset Views puts all eight cameras
  back (see "Render modes and resets").
- **AntiAliasing:** sets the render's supersampling (1, 2, 3). Document Setup's AntiAliasing
  check is on for Normal and Fine.
- **Render presets** set the document size. Report Render Time toggles.
- **Camera and editor items:** Center Scene aims at the objects' mean, and Center Selection,
  Eye-Level, Edit Current Camera and the two editors open as before.
- **Edit items:** Unscale, Unrotate and Unreposition reset size, rotation and position, and
  Flip mirrors along the object's own axis.
- **3D Transformations...** opens edit3dtrans.dat. Its offset, rotate (degrees) and scale (%)
  apply to the selection on OK. The form sizes itself from the art, because the background
  element claims 1088 px.
- **Sky&Fog toggles:** Link Sun to View, Stratus Clouds and Cumulus Clouds are the scene's sky
  flags (268: 0x200, 0x10, 0x40). The real menus tick only Link Sun on duck and only the two
  cloud layers on oldcanyon. Toggling them changes the flags, but the render keeps the layers
  it was loaded with. REBORN_SKYMENU_OPTS keeps the old session-only ticks.
- **Edit Sky&Fog...** opens Environmental Attributes (see below).
- **Auto Update** of Sky&Fog renders the picture again after every change of the sky (0x44a01c,
  0x44b320 press "clear & render button"). REBORN_SKY_NOAUTO: a tick only.
- **Spatial Optimization** is kept and saved, but only says how the original sorts its objects for
  the renderer: nothing in the picture depends on it.
- **Director's View** (real/dir1, duck): the file's "director" camera, which matches real's
  view; the view control shows its "view control 7" chair, the menu ticks Director's View and
  the nano preview follows. The document camera shows as dotted lines (one pixel on, one off)
  from it through its view's corners to a frame 21.8 units ahead, cut at the ground, with a
  dotted bluish shadow (fitted on duck: the lines land pixel for pixel; 92% of real's camera
  pixels lie within 2 px of ours). The camera's body is a flat blue square 2.1 units across
  with an X, centred on it (real arrangingobjectscompleted, saved in Director's View: 78 x 74
  px, centred within 3 px of ours). Camera View returns to the document camera; while either
  view is shown the other keeps its camera. Opening a file saved in Director's view starts
  there. REBORN_NODIRECTOR: the item does nothing; REBORN_WIRE_NOCAMOBJ: no camera lines;
  REBORN_WIRE_CAMLEN: the frame's distance.
- **Camera >> Director / Director >> Camera** copy one view's camera onto the other (by the
  names; not captured).
- **Not built yet:** the camera's own body near its position (off screen on duck).

The palette titles' triangles open the preset libraries (Objects, Materials, Sky&Fog). Those
are not built.

Script: `cursor:x,y` sets the pointer for snapshots, `click:<element>` opens at it, and
`where:<element>` prints an element's screen rectangle.

## Environmental Attributes (editskyfog.dat)

The Sky&Fog menu's "Edit Sky&Fog..." opens a 370 x 353 dialog with three tabs: Sun & Moon,
Cloud Cover and Atmosphere. Each tab's picture is the file's "tab N back" (370 x 315 at 0,20),
which already shows its own tab raised. The header art holds the title. Clicking another tab
keeps the values typed so far. Code: crates/reborn-app/src/skyedit.rs.

Matched against real captures of duck and oldcanyon (each tab), and the Sun & Moon tab of
watertest, thelight, torusballet and asteroidcloud:
- **Sun X / Y / Z:** the sun record's direction (860) ×100, truncated. Duck's 0.743, 0.557,
  -0.371 reads 74, 55, -37.
- **Shadow, cloud Density / Height, Fog / Height / Haze:** the palette's integers, by the
  scene-load rules (Sky::env_values). Duck shows Fog 4 where the record's fog is 0, which is
  not explained yet.
- **Amp., Scale, Speed, Turbulence:** sky record 328, 336, 848, 856 ×100. Amplitude and scale go through
  0.5 - (v x 0.2) x -500 (0x449738), so oldcanyon's -1.97 reads -196, not -197.
- **Checks** are sky flags (268), decoded by comparing which checks each scene shows:
  - Link Sun to View 0x200, Stratus 0x20, Cumulus 0x40.
  - Rings 0x10000, Use Moon Image 0x20000, Moon Phase 0x40000, Horizon Illusion 0x100000.
  - Secondary Ring 0x2000000, shown only with Rings on (duck has the bit with Rings off and
    shows it off).
  - 0x10 is not Stratus: watertest has it with only Cumulus on, and its Sky&Fog menu ticks
    only Cumulus. The Sky&Fog menu's Stratus tick now follows 0x20.
  - A lone check's red tick is Document Setup's "check selected", the same picture.
- **Sun & Moon values:** sky record 688 earthshine, 704 softness, 720 illusion, 744 ring
  intensity and 752 ring width, shown ×100, ×100, ×10, ×100, ×10 and rounded (thelight's 0.99
  reads 99). The record's 588..676 holds the matching animation tracks' pointers in the same
  order (Sky_eMoonPhES, Sky_eMoonPhHard, Sky_eMaxIllScl, Sky_eRingInt, Sky_eRingPriWid, and on
  to the wind's 840..856).
- **Moon disc:** the file's "moon image" picture with Use Moon Image on, its "moon" picture
  otherwise, cut to the inscribed circle.
- **Moon phase:** with Moon Phase on, real Bryce lays a black mask over the picture (static
  disassembly, 0x4a50a0 with its tables from 0x4a4b20). The light is
  L = (sin A cos B, sin A sin B, cos A) (0x4a5040) from the sky record's 680 (Sky_eMoonPhAng)
  and 696 (Sky_eMoonPhTA), in whole degrees: oldcanyon 220 / -30, thelight 349 / -71.
  - With R = half the control's height, L's x and y are scaled by (R - 8) / R into 1/1024
    units (Lx', Ly'). They are cut to length 1000 if longer than 1023.9, and give
    S = 0xffdc0 - Lx'^2 - Ly'^2 and q = isqrt(S). The terms are a = (q Lx') >> 9,
    b = (q Ly') >> 9 and c = (S >> 9) - 1024, with c negated when cos A > 0.
  - For a pixel (X, Y) from the centre (R - 1, R - 1), y down, in units of 0x40000 / R >> 8:
    - Pixels with X^2 + Y^2 > 1024^2 are left alone (outside the disc).
    - Otherwise dot = c * z + K + a X - b Y, with z = isqrt(0xffdc0 - (r^2 >> 10 << 10)) and
      K = 32832 for these sizes.
    - dot >= 0 is opaque black. Otherwise the alpha is ramp[min(255, -dot >> 12)], where
      ramp[255 - i] = trunc(i^s / 256^(s - 1)) and s = 11 - 0.1 * softness.
    - It is filled in eight symmetric octants.
  - The mask is drawn over the picture at (100 - earthshine) * 2.55.
  - Real oldcanyon shows a dark disc with a thin crescent at the lower right; ours matches it.
    Sun & Moon diff: oldcanyon 0.69 -> 0.48, thelight 0.42 -> 0.38. Watertest has Moon Phase
    off and is unchanged (0.35).
  - REBORN_SKYEDIT_MOONDARK keeps the earlier picture darkened by the earthshine.
- **Disabled fields:** a feature's fields are window grey (212, 208, 200) with no text while
  its check is off.
- **Focus:** the dialog opens on the first field that takes input, with its text selected.
- **Cloud Cover tab:**
  - The wind knob ("cloud dir active" ball and "cloud dir scrubber") is drawn with its alpha.
  - The Speed and Turbulence bars are coloured to their value.
  - Only the Stratus Edit arrow is dark.
  - The swatches are (0, 36, 255), (125, 255, 255) and white.
  - The Stratus box shows the scene's "high cloud texture" and the Cumulus box its "low cloud
    texture". Each is the Materials Lab colour thumbnail at 92 x 92, scale 0.2, and all four
    boxes match the real ones pixel for pixel (example cloudprev). REBORN_SKYEDIT_NOPREVIEW
    leaves the grey boxes.

Diffs against the real dialog (mean per pixel over the dialog):
- **Duck:** 0.23, 0.33 and 0.07.
- **Oldcanyon:** 0.48 (5.21 before the Sun & Moon values, 0.69 before the moon phase), 0.29
  and 0.08.
- **Sun & Moon elsewhere:** watertest 0.35, thelight 0.38, torusballet 0.38, asteroidcloud
  0.23.
- **Script:** `click:sky&fog menu;popup:Edit Sky&Fog...` opens the dialog, and
  `formclick:tab 2` / `formclick:tab 3` switch tabs.

**Every control of the window works** (real/ef1..ef9, eg1..eg5 and the routines 0x49f110..0x4a6780). What the
recordings show, all of it the same in ours:

- **One window for the whole session.** Opened again, whatever the document, it shows the tab, the Edit arrow and the
  wind knob where they were left.
- **Bars and sliders** (Speed, Turbulence, Earthshine, Softness) and the **small pictures** beside Horizon Illusion,
  Rings, Rainbows, Volumetric World and Blend with Sun are dragged: a pixel across is one of the first number, a
  pixel up one of the second (0x4a3930, 0x4a3b00, 0x4a4110, 0x4a4340, 0x4a44c0), with their check on only. A held
  slider is the file's "value bead". Letting go selects the number of the box being typed in.
- **The moon** turns under the pointer with Moon Phase on (0x4a4c90). Its shadow darkens the art's rim too, and its
  strength is (mask x opacity) >> 8.
- **The wind knob** goes round the ball after the pointer; the ball, let go, stops the clouds (Speed and Turbulence 0).
- **Cloud buttons** (+ and - of Turbulence and Complexity, Randomize, Editor, Reset) light while held, wherever the
  pointer goes, and act when the button comes up. They change the layer the dark arrow points to. Randomize draws
  from the session's generator; real/ef4's texture comes out number for number from that session's seed. Editor is
  the Deep Texture Editor on the cloud's texture.
- **Colours:** a held swatch opens the strip under it; the colour under the pointer, anywhere on the screen, goes to the
  texture, whose picture is drawn in blocks of 4 x 4 meanwhile. With the texture's colour mode off there are none.
- **Typing:** the number is looked at with every key. One past its limits (PAL_FIELDS) becomes the limit, all of it
  selected. The bars and the moon stay as they are until dragged or the window is opened again.
- **Checks that hang on another** (Secondary Ring, Secondary Bow, Rough and Fine, Blend Fog and Blend Haze) show only
  while it is on and are remembered meanwhile. Volumetric World with neither turns on Rough, Blend turns on Fog.
- **OK** makes the sun anew from its three boxes always (0x49f110), puts the numbers of a switched-off Horizon
  Illusion, Rings or Moon Phase back to what they were, and turns Secondary Ring, Rough, Fine, Blend Fog and Blend
  Haze off with their check. The moon's angles come back from the direction, a degree off now and then.
- **Disable Sunlight** is bit 0x100 of the sun record's word at 272. The palette's skull goes dark with it.
  REBORN_NOSUN_268: the word before it, as before, where nothing looks.
- **Numbers** are the record's value times 100 or 10 cut off in plain doubles: the program's C library runs the x87 at 53
  bits. 0.3 reads 30 and 0.99 reads 99. REBORN_PAL_X87: with longer products, 29 and 98.
- The file's 21 "illusion N" pictures are never shown by the original, which only works out which it would be.

REBORN_SKYEDIT_STILL turns all of these off: bars, moon, knob, buttons and pictures only look right, as before.
REBORN_SKYEDIT_SUNKEEP: OK leaves the sun alone unless one of its boxes was changed.

Open: which of Starfield and Comets is which bit of the sun record's word at 268. Real thelight shows both on with
0x08000040, and no scene has only one of them.

REBORN_SKYEDIT_OLD: the menu item only logs. REBORN_SKYEDIT_NOACTIVE: no "cloud dir active" ball.

## Pictures window (picttextures.dat)

Code: pictedit.rs (the window) and pictui.rs (what opens it, what its OK does). Read from the program
(0x4cbe10 opening, 0x4cdc00 clicks, 0x50eaa0 / 0x50e880 / 0x4d0f60 buttons) and compared with
captures pa1 to pad, ph5, ph6, pha: pixel for pixel, but for the file chooser's look and the
renaming dialog's box font (Windows' own, substituted under Wine).

- **The 2D Picture icon opens it** and the face is made at its OK, upright, as wide as the picture's
  proportions; Cancel makes nothing. OK in the main window puts the picture on every selected object
  and into the default material: diffuse, ambient and, by its alpha, transparency (0x4cff30).
- **The list is the document's**: the file's pictures, else "leo", the gold figure (0x4211a0). A scene
  is saved with the pictures in use only. What is done to the list stays after Cancel too.
- **Previews and cells** keep the picture's proportions (0x4d0780), sampled at floor(i * size / n).
  The result is shown over a checkerboard of 8 px squares.
- Load (picture, alpha, both), copy and paste, black and white, invert, rename, delete, save list and
  open list (added to what there is) work as the original's; delete, paste, black and white ask
  first. The Windows clipboard takes part (clipboard.rs). Files are BMP, PSD and TIFF as in
  the original (`picfile.rs`: TIFF uncompressed, LZW or PackBits; PSD's merged picture), and PNG.
- A **list file** (.lst) is a preset file of CPictTexture records with their C3dCImage pictures.
- The status line has the original's soft shadow, the only text that has one (its style's words
  0xd8 to 0x108; Axiom 0x100747f0).
- The Terrain Editor's Picture button and its Pictures tab's Load open it with Ctrl held (0x4e2347);
  otherwise a file is chosen. With Ctrl and Alt the original draws a texture for it in the Deep
  Texture Editor: not done. REBORN_TPIC_FILE.
- **Picture gels** (Edit Lights): how the picture lies depends on the light. Radial: as on a sphere
  (0x59cf60). Spotlight: angle and distance from the axis on the bottom of its cone (0x539d8d). Square
  spotlight and parallel light: straight across their bottom (0x58a7c5, 0x54359a). REBORN_LIGHTGEL_SPHERE.
  Previews and scene exact in pa4, ph7, ph8, ph9.

## Asset test (REBORN_ASSET_TEST)

`REBORN_ASSET_TEST=<dir>` loads every asset through the app's own loaders, renders each
small, headless, and writes report.txt (OK / WARN / FAIL per item) with a picture per item
(crates/reborn-app/src/assettest.rs): the 89 reference scenes, every object and material
preset category, the 42 Sky & Fog presets (each also scored against the preview Bryce saved
with it) and every texture of Presets/*.brt. First run: 724 OK, 34 WARN, 115 FAIL. Found and
fixed:
- **Sky presets on a new document** did nothing. Applying one re-read the scene's file, and
  a new document has none ("not applied"); the app now uses the document it holds
  (skylib::apply_bytes; REBORN_SKYLIB_FROMFILE: the file, as before). Even then the new
  document's 35 sky tracks, keyed at time 0, put its own sky back over the preset's record;
  the preset is now read without them (br3::SKY_RECORD_ONLY; REBORN_SKYLIB_TRACKS: as
  before). Against Bryce's previews: 57..150 levels off -> mean 7.8 (on duck the same
  presets were already 0..24 off).
- **Sky presets' clouds:** each preset's sky record points at its own high and low cloud
  textures (record 500 and 504; Sky Presets.bsk, and duck's sky at its "high cloud texture"
  and "low cloud texture"). They now replace the document's (REBORN_SKYLIB_NOCLOUDTEX: kept):
  mean 7.8 -> 2.9 levels, worst 36.8 (Abisko Winter Dusk) -> 12.2 (Fall Weddings).
- **Sky presets through Save:** the app kept the preset only in the live sky, so Save wrote
  the sky the file was opened with. The document now keeps the preset's records
  (REBORN_SKYLIB_NOKEEP). As in real Bryce (File > New, "Simple Black Background", Save:
  real/skynew3/probe_sky.br3 against real/nd_save/newdoc.br3), each single-key sky and sun
  track takes the preset's value as its key (br3::set_single_keys_from_records;
  REBORN_SKYLIB_NOKEYS), and the records keep their own name and pointer words (sky 8..36,
  500..680, 864; sun 688..696, 884..896; REBORN_SKYLIB_WHOLEREC). Ours against that file: all
  38 tracks byte-identical; the records differ only in the pointer values, which each session
  assigns. The asset test opens each saved document again: all 42 skies as applied (before,
  on a new document, 82 levels off on average: the tracks put the old sky back).
- **Imported Objects.obp** (all 31) added nothing: their meshes keep 64-byte faces with no
  texture coordinates (length - vertices end = faces x 64 in every record), which the
  importer rejected as a bad layout (REBORN_MESH64_OFF: rejected).
- **Twelve material presets**, each the last of its file (Nice Water, Jetstream, Lint, ...),
  were unreadable: the material shares the descriptor's pointer but lies outside the
  preset's blocks (Nice Water: descriptor 361, material 309). Taken by pointer now
  (REBORN_MATPRESET_RANGE: by blocks only).
- Pictures a preset shares with an earlier one (Rocks&Trees "Square 1") were dropped with
  the other presets' records; images are now kept like textures (REBORN_PRESET_DROPIMAGES).
- **Picture trees** (Rocks&Trees #11..#23, #26..#30) drew as dark or green squares: their
  materials (flags 0x48) hold the picture in the transparency value block too, and ours read
  pictures only in the colour and the other value blocks. The channel now takes the picture's
  fourth byte as its value, min(1, 1 - v + transparency) as for a texture (0x5624e0); the
  trees match Bryce's preset previews (REBORN_NOTRANSPICT: the constant).
- **Path presets** (all 30 of Paths.obp) added nothing. A merged preset's paths now join the
  document's drawn paths (REBORN_MERGE_NOPATHS). Preset ranges now end at each preset's
  preview, not its descriptor (REBORN_PRESET_DESCRANGE): "Four Leaf Clover" has its preview
  at 679 and its descriptor last in the file (1037), so it took the whole file and "Super 8
  CrisCross" nothing. No other preset's result changed.
- **Path lines** drew in straight pieces on long paths: ours sampled 41 points over the whole
  path; Bryce's ribbon loop (0x57b8e8..0x57be1f) steps each node segment's Bezier by 0.05
  (0x629fc0) to 1.0 (0x629fb0), 20 steps per segment, which is statue's 41 points over its
  3 nodes. Real Bryce's save of the 12-node "Water Rafting" path (real/pathlib2) now draws
  with the same curve (REBORN_PATH41: 41 points, as before).
- **Path nudge** (REBORN_PATH_NONUDGE): the arrow keys and Page Up / Page Down move a selected
  path as they move objects, half a unit (real/pathpgup: "Path 2" raised by two Page Ups, its
  translation's y at 0x1cc 16.68 to 17.68, nodes unchanged). The status text goes blank and
  the land chiclet shows; the whole screen after the second Page Up matches real's
  (real/pathpgup s11) but for the status text, now blank too. A merged path saved after it
  moves carries the move in its translation and position key
  (`br3write::translate_record`, REBORN_PATH_SAVEUNMOVED): its record and tracks match
  real's save of the same steps but for pointers and the selected bit. A path that came
  with the file saves its move the same way (REBORN_FILEPATH_SAVEUNMOVED): real's own
  document, its path picked, two Page Ups and Save, writes translation y and position key
  16.68 -> 17.68, and ours writes the same (real/fpgup); the screen after the second Page Up
  is 6 pixels off real's.
- **Path rendering** (REBORN_PATH_NORENDER, REBORN_PATH_RENDERALL): a path is rendered only
  when bit 0x00400000 of its record's word 0x110 is clear. Every path real Bryce writes has
  it set (Paths.obp's 30, bouncingbal, statue, real's own save of an added preset) and
  shows in no render or nano preview (real/rp_own, real/pathnano). Ours saved one path with
  the word cleared; real rendered it as a ribbon in the path's material (real/rp_rend, the
  nano preview in real/rp_duck), and ours now does the same for such a path: a strip of
  triangles between the wireframe ribbon's rails (`wire::path_render_objects`), added to
  the scene it renders (the app's `visible_scene`, the nano preview, reborn-render) and not
  to its objects. On the sky the ribbon is (51, 52, 55) in both; mean difference from real's
  render 6.42 levels, 7.05 without the ribbon. Saving now keeps the bit
  (REBORN_PATH_CLEAR110). Deleting a merged path and undoing it (REBORN_NOPATHDELETE,
  REBORN_UNDO_NOPATHS) match real (real/pathdel: "2 objects" / "1 polygons", then "Path 2"
  selected again): 0 pixels off after the delete, and undo puts the path back (before, undo
  of a path preset left it).
- **Deleting a file's own path** (REBORN_NOFILEPATHDELETE): real Bryce, its own document
  with a plane and "Path 2" (real/rp_own), the path clicked and Delete, reads "2 objects" /
  "1 polygons" from "3 objects" / "2 polygons", and Save writes the file without the path:
  its root object list goes from 0x12 entries to 0x11 (real/ownpdel s3, saved.br3; real
  writes the whole file afresh, so its other bytes move). Ours now deletes it the same way,
  with undo, and Save takes the path's entry out of the root list as it does for a deleted
  object (`br3write::remove_object`); the loader skips a path no object list holds, as it
  skips objects (REBORN_PATHUNLISTED: drawn anyway). Real opens our saved file without the
  path: a click on the plane and Delete leave "2 objects" / "1 polygons" there, as on its
  own file with the path deleted (real/ownpread, real/ownpctl). Whole screen after the
  delete against real: 0 pixels off (74 in the Keyframe Indicator before its rule was
  read from the code, below).
- **Keyframe Indicator rule** (REBORN_KEYIND_OLDRULE: any multi-key track keyed now, as
  before): read from real's code at 0x452190. Lit when the view is the camera's (doc +0x760
  is view camera 0) and a camera track has a key now; or, with a selection, when one of a
  selected object's first six tracks has one (0x51f9d0); with nothing selected, when the
  sky's or the sun's tracks have one (doc +0x76c, +0x770). A track counts with any number of
  keys (vtable +0x60 returns its key count, +0x58) within a small epsilon of the time
  (0x51dda0). gdb at open (real/keyprobe.sh): the duck in its camera view, camera keyed at
  0: lit; lighttut in Director's view, nothing selected, sky and sun with no tracks: grey;
  real's own new document in Director's view, one object selected, the sky's 43 tracks keyed
  at 0: lit (kp_duck, kp_tut, kp_own). Ours now reads the sky's and sun's key times too and
  gives real's state in all eight reference scenes.
- **Path drag** (REBORN_NOPATHDRAG): a press on the selected path and a drag move the whole
  path with the cursor, as real does (real/fpdrag s3: real's own document's "Path 2" pressed
  at (735, 470) and dragged up, the whole ribbon moved). Ours moves it like an object, in the
  plane facing the camera through the path point nearest the press, so that point stays
  under the cursor; one undo step, and Save writes the move as for the nudge keys (ours,
  dragged from (735, 470) to (735, 430): translation y 16.68 -> 17.68). The rig's held drag
  drifts a little (memory: Wine cursor warp); real dragged on its line 40 px up saves
  translation y 17.7011 (real/fpdragl), ours 17.7015. A press on a node square drags that
  node alone (REBORN_NONODEDRAG: the whole path): real, node 10 pressed at (735, 470) and
  dragged up, saves it higher and the rest unchanged (real/fpdrag); gdb at the readout
  (0x602ce5, real/posp) shows the node 0.12525 higher every 5 px, ours' step too; 40 px
  right moves it along the camera's right, real (+0.755, -0.096, +0.755), ours (+0.708, 0,
  +0.708) (real/fpdragh). The line is redrawn through the moved node (`br3::path_points`)
  and Save writes the node (`br3write::move_path_node`). Real's drag events
  put the node under the cursor's pixel centre (x + 0.5, y + 0.5), not by the cursor's steps:
  its first step (+0.0465, +0.0292, +0.0465) is that snap to 0.01 px (REBORN_NODE_KEEPOFFSET:
  by the steps); with it ours saves node 10 as real does to 4 places, up (1.0807, -10.6383,
  0.1769) and right (1.7892, -11.6402, 0.8854). While a
  node is dragged the status reads "Position" over "x: .. y: .. z: .." with the node's place
  in its frame (REBORN_NODE_NOPOSINFO): real's 0x602ce5 writes "%d%s" (16, "Position") and
  "%dx: %2.2f  y: %2.2f  z: %2.2f" (10); ours draws both lines where real does (real/fpdrag
  s3: "x: 1.08  y: -10.64  z: 0.18", ours at 34 px "x: 1.03  y: -10.69  z: 0.13", the gap
  being real's first event). Headless ops `objdrag:x0,y0,x1,y1` and `objdraghold:..` (button
  still held).
- **The selected path's box** is the one its record keeps (+0x28c low, +0x2a4 high, node frame),
  centred on the path's origin: real's own "Path 2" keeps x -8.0344 .. 8.0344 where its nodes
  reach -8.0344 .. 7.7024. Ours drew the curve's extent, the bottom handle one pixel left;
  with the record's box the opening screen matches real/fpdrag s0 to the pixel (was 6 px).
  Used until a node is dragged (what real draws then is not known). REBORN_PATHBOX_CURVE:
  the curve's extent.
- **A path saved selected opens selected** (REBORN_NOFILEPATHSEL) when no object or light
  is: real opens its own document, whose "Path 2" record has bit 0 of 0x10c set, with the
  path red, its node squares and "Path 2" / "1 polygons" (real/fpdrag s0; gdb counts one
  object selected, real/kp_own). Ours opened it with nothing selected and "3 objects"; the
  whole screen is now 6 pixels off real's. Statue's and bouncingbal's paths have the bit
  clear.
- **Path saving** (REBORN_NOPATHSAVE): a path merged from a preset is written as its preset's
  own C3dPath record with its five tracks (`br3write::add_object_from_library`). Three fixes
  made the file one real Bryce opens: the writer follows chained blocks (Paths.obp's
  Obj_eScale and Obj_eOrigin class lists are chained; REBORN_WRITER_NOCHAIN), a preset's
  pointers are looked up inside its own block range first (pointers repeat between presets;
  REBORN_PRESET_ANYPTR), and the root list's count and new entry are written in the file's
  own byte order, not the little-endian template's (REBORN_ROOT_TEMPLATEORDER). Before,
  real Bryce opened the new document and the duck with "Path 2" as empty documents
  (real/rp_new, rp_duck). Now both open, the duck's nano preview showing the path, and ours
  reopens the duck with "6 objects" / "2325 polygons". The saved record matches real's
  (probe_path.br3) but for pointers and display bits 268 and 274 (selected).
- **Path selection** (real/pathlib2, pathlib3: File > New, Objects > Paths, first cell, OK;
  then a click on empty paper, then on a node): a selected path is drawn in the selection
  colour with a 3 x 3 pure blue square at each node, its box and handles round its line
  (`wire::path_box`), its ground shadow in the selection's 0xb09090, the A / family / link /
  target / M column, and "Path 2" / "1 polygons" in the status line. A path preset comes in
  selected (REBORN_MERGE_PATHNOSEL); a merged path adds one object and one polygon to the
  counts ("3 objects" / "2 polygons" on a new document); a click within 4 pixels of a path's
  line selects it (REBORN_NOPATHPICK; the distance is ours). Presets are listed in descriptor
  order (REBORN_PRESET_PREVORDER): real's first Paths cell is "Super 8 CrisCross", whose
  descriptor comes first, where its preview order put "Four Leaf Clover" first; every other
  preset file has both orders alike. Whole 1280 x 1024 screen against real: added and
  selected 6 pixels more than 16 levels off, deselected 0, clicked again 6.
Now: 838 OK, 34 WARN, 1 FAIL (User.brt, Bryce's empty user library). What is left:
- **Paths: a rendered path's twist (open).** A
  path rendered (its 0x110 bit clear, below) has the wireframe's twist; real's render turns
  it differently in places (real/rp_rend: 13 px across on the segment in the sky where ours
  is 10, 3 to 4 over the skull where ours is 6 to 8, at half size).
- User.brt / User.mat are Bryce's empty user libraries (2248 bytes, nothing to read).
- Tutorial "Blanket" shows a speck: 400 of its 65536 height cells (a 20 x 20 towel) lie above
  its clip altitude, in a 16-unit box the test frames whole; the same record renders as the
  towel in camerascene. Not a load fault.
- WARN textures: flat over the sample square (altitude and slope textures need a surface;
  some are approximations, flagged as such).

The triangle right of the Sky&Fog title ("sky&fog plopup", 14 x 11, no states) opens the
preset library, from any tab. Code: crates/reborn-app/src/skylib.rs. Matched against real
captures of duck (large layout) and oldcanyon (small layout):
- **Window:** 458 x 407 on white, at the top palette's corner + (15, 5): duck 395, 237;
  oldcanyon 475, 297. The "skyfog title" picture sits at "preset title"; the strip's Add,
  Delete, Import and Export are their "normal" faces.
- **Presets:** Presets/Sky Presets.bsk, read at runtime. Each "skyprevcimage" record (rle2,
  130 x 86) is one preset, in record order. Its C3dBaseSky, C3dSunLight and CPresetDescr share
  the preview's slot pointer.
- **Chained blocks:** the previews of the first two presets are stored in pieces. A block's
  header (alloc, size, next) gives the piece's size and the next piece's offset; the table
  gives the whole size. Read flat, a preset record lands inside the picture. The composite
  reader now joins the pieces (REBORN_BLOCKCHAIN=0 reads flat).
- **Grid:** grid0..28 are relative to "preset grid" (first cell at 25, 142). Each holds a
  preview shrunk to 63 x 42 with a triangle filter (2.0..2.9 mean error per cell). The scroll
  arrow ("scroll down" at "scroll item") covers grid29; 29 presets show per page.
- **Big preview:** the current sky in real's own preview world (gdb, skyprobe2.sh / skyprobe3.sh
  on oldcanyon and duck): the lab camera at (3.25, 1.25, -3.25) looking level along (-0.7071, 0,
  0.7071), 48 degrees across the 130 pixels, a ball of radius 0.2 at (0, 0.8, 0) in the lab's
  default material, no visible floor, pixel-corner samples with the antialiasing sweep. A sky
  with Link Sun to View has its sun turned with this camera. Preview error duck 3.70 -> 0.00,
  oldcanyon 12.37 -> 0.00. REBORN_SKYLIB_FITPREV: the fitted view (REBORN_SKYLIB_PREV tunes it);
  REBORN_SKYLIB_WORLDSUN: the linked sun left in the world; REBORN_SKYLIB_FLOOR: the lab floor.
- **Picking and OK:** clicking a cell frames it in 1 px pure red just outside its 63 x 42 and
  shows its preview and CPresetDescr name (real duck, grid5: "Psychedelic Sunset"). OK swaps
  the preset's sky and sun records into the scene file's records (same sizes only) and
  re-imports the sky. The preset's cloud textures are not carried over. After OK on duck the
  nano preview matches the real one to 0.01 mean per pixel.

Diffs against the real window (mean per pixel): duck 0.92, oldcanyon 0.92; outside the
preview 0.98 on both; duck with grid5 picked 1.09 (the name in "preset name"'s own helvetica
20, 1 px left of the element).

Add / Delete / Import / Export and the scroll arrow's paging are shared with the Objects and
Materials libraries; see the Add / Delete / Import / Scrolling / Export notes under the
Objects preset library below (main.rs `lib_button`, `skylib::scroll`).

REBORN_SKYLIB_OFF: the triangle does nothing. REBORN_SKYLIB_CENTRE: the window is centred.

## Objects preset library (objmatpresets.dat)

* **Empty previews.** Both libraries draw the lab world (docs/re-notes/lab-preview.md) with
  one sample per pixel through its corner: the Objects library without the ball (preview error
  against real/olib/s1 7.58 -> 0.00), the Materials library with the ball in the default material,
  127/255 grey (real/mlib 0.84 -> 0.04). REBORN_OBJLIB_FITVIEW: the old fitted Objects view;
  REBORN_OBJLIB_CENTRE: pixel centres; REBORN_OBJLIB_BALL499: the floor's 0.499 grey.

The triangle right of the Create title ("create plopup") opens the Objects library at the same
place as the Sky&Fog one (duck: 395, 237). Code: crates/reborn-app/src/objlib.rs. Matched
against a real duck capture:
- **Window:** 409 x 406 on white. The "objects title" picture sits at "preset title"; the strip
  is the same as the Sky&Fog library's.
- **Categories:** the .dat's own ixtx list of ".obp" names (Boolean Objects, Mountains,
  Rocks&Trees, Paths, Imported Objects, Tutorial, User), without the extension. They are
  right-aligned to the element's right edge in helvetica 14. The open one's ink reaches 10 and
  the others' 150 (the style's own grey is 105). Clicking one reads that file; User.obp is
  listed but not installed, so it shows no presets.
- **Grid:** grid0..28 (42 x 42 inside "preset grid") hold each preset's 96 x 96
  "objprevcimage", shrunk whole (a crop fits worse). The "objpresetdesc" sharing its slot
  pointer holds the name and, from byte 64, the description.
- **Pick (real/olib2, Boolean Lesson #3):** the red frame, the preview (exact), the name in the
  style named "preset name" (helvetica 20, not the ixtx's "category text" 14) and the
  description in "preset description" (helvetica 11, grey), wrapped at word breaks to the
  element's width, 11 px per line. Picked window: 3.11 mean per pixel.
- **Empty preview:** the Materials Lab's preview sky over a 0.8 grey floor, seen level with a
  65 degree view (fitted: mean error 31.9 -> 7.6).

Diffs against the real window (mean per pixel): 2.78 overall; grid 3.65, categories 5.19,
strip 0.28.

- **OK:** the picked preset's objects are merged in, made one group when there are two or
  more, and selected (real/olib2: "Group 3" selected). The preset is read on its own: a
  preset file keeps each preset's records together, ending at its descriptor, so every
  scene-object record outside that id range is dropped from its class list before importing
  (Composite::keep_objects; the tracks, textures and materials stay). Boolean Lesson #3 on
  duck: 2 objects, at the real place; the whole screen is 0.76 mean per pixel from the real
  one. The real ball is drawn a little larger (the group record's own transform, C3dGroupType,
  is not read yet). REBORN_OBJLIB_NOADD only logs the pick.

- **Materials library:** the triangle right of the Edit title ("edit plopup") opens the same
  window over the .dat's ".mat" list (Simple&Fast .. User), "matprevcimage" pictures and
  CPresetDescr names (real/mlib, duck). Its empty preview is the lab's grey ball on the floor:
  ball grey 0.7, camera 1.1 high at 50 degrees (mean error 40.6 with the lab's own camera ->
  11.4). Window 3.91 mean per pixel from the real one; grid 3.67.
- **Materials OK:** the picked preset's last C3dBaseMaterial (with its C3dTexture records) goes
  on every selected object, as one undo step (br3::preset_material). Real/mlib2: "Shiny Red
  Plastic" on duck's Mesh 2 gives a nano preview 0.00 and a screen 1.18 mean per pixel from
  the real one. Picture (2D) textures inside presets are read as a scene's are
  (`br3::picture_textures`), and the preset is placed with the object's own texture box and
  shape (`br3::texture_box`, as the importer does). Real/mpict: Simple&Fast's "Terrain Editor
  #1" (preset 33, a picture in mapping mode 10, Object Front) on Mesh 2: nano preview 34.2
  (pictures left out) -> 12.95 (read, but mode 10 as world space and a +-1 box) -> 0.05.
  REBORN_PRESET_NOPICT, REBORN_PRESET_UNITBOX, REBORN_NOMODE10 undo each step.
- **Negative booleans** are drawn dashed, two pixels on and two off along each line from its
  start (real/olib2: Boolean Lesson #3's cube; on arrangingobjectscompleted the umbrella canopy
  region moves 25.95 -> 24.95 mean from the real wireframe). REBORN_WIRE_NEGSOLID: solid.
- **The preset's group** comes in as a file group with its own bounding box, drawn at full
  strength while selected (real: green 131 on paper 222, as object lines; unselected boxes stay
  at half). REBORN_OBJLIB_NOBOX: an in-app group without a box; REBORN_WIRE_SELGROUPHALF.
- **Merged objects** keep the file wire resolution, 32 steps, not the 16 of objects made in the
  session (REBORN_WIRE_MERGEHALF). With the box and dashes, the screen after OK is 0.645 mean
  per pixel from the real one (0.761 before).
- **Land chiclet:** none for the preset's box standing 0.26 Bryce units up; the 1.5 unit
  tolerance below the ground is assumed above it too (REBORN_LAND_EXACT).

- **Add** (real/ladd, madd, oadd): Add Preset (addpreset.dat) opens centred on white over the
  library: the preview (the current sky at 96 x 96; the library's preview: the empty one, the
  selection's material on the ball, or the selected objects), "preset name N" (the .dat's
  "preset name %ld", N = presets shown: 42 skies, 48 in Simple&Fast) selected, an empty
  description. Its OK puts the preset last in the library, named and previewed without the red
  frame, the grid scrolled so it fills the last cell (real/madd: screen region 5.1 mean from the
  real one; Add Preset itself 2.6). OK in the library then applies it like any preset.
- **Delete** (real/mdel): with a preset picked, deletepreset.dat ("Are you sure you want to
  delete ?") on 236 grey with the dark Delete and grey Cancel faces (2.1 mean); Delete removes it.
- **Where they go:** real Bryce rewrites its own preset file. Bryce Reborn never writes into the
  Bryce folder: added presets (the document as saved, the listed objects by index and name, the
  preview) and deletions go to an overlay in the settings folder's Presets
  (REBORN_USERPRESETS), merged in whenever a library opens (userpresets.rs).
- **Selection preview:** with objects selected, the libraries' preview shows them (real/oadd,
  osph); the framing is a weak fit (see objlib::selection_preview). REBORN_OBJLIB_NOSELPREV:
  the empty preview always.
- Preset names lose the tab Bryce stores after them. REBORN_LIBEDIT_OFF: the buttons do
  nothing.

- **Import** (real/limp, limp3): a file chooser for the library's kind of file (.bsk, .obp,
  .mat); the chosen file's presets go on the end of the library, which shows again from its top
  with nothing picked (real: Sky Presets.bsk grew by 136 KB importing a copy of itself). Ours
  keeps a copy of the file in the overlay (`imp`); deleting one of its presets is `hideimp`.
  Real uses the system Open dialog; ours is Bryce Reborn's own chooser, as for File > Open.
- **Scrolling** moves one preset per click, not a row (real/limp3: seven clicks on the down
  arrow put preset 7 in the first cell; ours now matches that grid at 1.42 mean). With both
  arrows showing, the upper half goes back (assumed). REBORN_LIB_ROWSCROLL: the old row step.

- **Export** (real/lexp2): with a preset picked, a save dialog named after the library file
  ("Sky Presets.bsk"), writing a small preset file with just that preset's records (two
  C3dTexture, C3dBaseSky, C3dSunLight, skyprevcimage, CPresetDescr: 36 KB). Ours is Bryce
  Reborn's chooser in save mode (a name field under the list, Save), starting in the overlay
  folder and refusing the Bryce folder. reborn_core::presetfile rebuilds real's file block for
  block (ids, sizes and offsets equal; only runtime pointers and unset bytes differ), and real
  Bryce imports ours (real/limpours: the preset joins the end of its library with its picture).
  Sky and material presets of the Bryce file or of an imported file can be exported; object
  presets and presets added in Bryce Reborn cannot yet. With nothing picked Export does nothing
  (real/lexp), as ours.

Picture textures in material presets: see Materials OK above.

REBORN_OBJLIB_OFF: the triangle does nothing. REBORN_OBJLIB_PREV=floor,height,fov overrides
the preview fit.

- Modern window clicks: `to_ws` maps a window pixel through its centre (x + 0.5), the same rule
  `redraw_modern` uses to pick the interface pixel it draws there. Before, at fractional scales
  (e.g. 1.37) about a third of window columns clicked the neighbouring interface pixel; whole
  scales were already exact. REBORN_CLICK_FLOOR: the old corner mapping.

- Wireframe horizon, rolled camera looking level: real's horizon ends are the document centre plus
  the vertical pan, plus or minus half the width times the slope, truncated (0x5d4d60), not the projected
  horizon. Real oldcanyon passes the rasteriser rows 95 to 100 (rasall.sh: (238, 99.958) - (1, 95.021));
  the projection gave 96.13 to 100.93. oldcanyon wireframe: 360 pixels off by more than 3 (up to 85)
  -> none (max 2); the other six scenes unchanged.
  (Now one formula for all cameras: see Horizon above.)

- Wireframe horizon colour 0x007fff, as real passes it to its rasteriser (rasall.sh on thelight and
  oldcanyon); the earlier (0, 126, 254) was fitted from screenshots before the rasteriser port. Pixels
  differing at all: duck 1744 -> 1307, lighttut 857 -> 571, oldcanyon 105 -> 47, arranging 4236 -> 3817,
  calypso 5040 -> 4664, thelight 12121 -> 12002. REBORN_WIRE_HORIZON7EFE: the old colour.

- Animated objects at the saved time keep their record's placement, as the camera already did: real
  statue's wireframe draws Sphere 1 from its record (centre (-0.4971771, 2.9765034, -0.3669174),
  wstprobe.sh at 0x5d30a0); our position-track evaluation at fraction 0.998 gave (-0.5000, 2.9827,
  -0.3667). statue wireframe: 326 pixels off by more than 3 -> 38. REBORN_OBJTRACK: evaluate the tracks.

- Classic / modern switch (F11), live-tested on Windows: create a sphere, orbit with the trackball,
  switch both ways. The selection's attribute buttons (A, M, ...) are placed with the document, so a
  layout change now also updates the document: before, they stayed at the old layout's position (a
  stray column left of the classic workspace, and none in the modern window after switching back).
  REBORN_RELAYOUT_NODOC: palettes only.

- Motion-path ribbons: the 0.15 side offset is carried along the path (horizontal at the start,
  then turned by the rotation between consecutive central-difference tangents), not taken
  horizontal at each point. gdb on real statue (real/wstpa): within 0.17 degrees of real's sides,
  against up to 17.8. statue: pixels off by more than 3 levels 38 -> 0, differing at all 1361 -> 579.
  REBORN_WIRE_PATHHORIZ: horizontal sides.

- Status lines: one selected item's name is drawn at 13 px, not 14. 0x42ad85 formats "13%s"
  (0x62f9b0) with the item's name when the selection count [+0x86c] is 1, else string 3 (the
  count). Real statue's "Spotlight 1" is 65 px of ink; ours at 14 px was 69, now 64. The line still
  sits about 0.6 px left of real's: unexplained (whole-pixel glyph pens were tried and are worse
  on every line). REBORN_INFO_NAME14: 14 px.

- Centred text placement (draw_text, txel flag 0x80). Axiom draws a string into its own image
  with the string's ink box at the image origin: gdb at COutlineFont::Draw 0x1008a1ff on real
  statue (real/txpen.sh) gives the start pen as minus the ink box's left and top, e.g. "32
  polygons" at 14 px (-0.369, 10.076) = -(0.02637, 0.71973) em x 14, the box being the union of
  the glyph boxes (0x10087f00 over 0x10087540, control points included; OutlineFont::ink_box gives
  the same numbers). That image lands on whole pixels: the ink box's left is rect left +
  floor((rect width - ink width) / 2) + 1/2 and its top rect top + 1/2 in our pixel convention,
  which fits all seven status lines of five scenes where centring the advance width (rounded) was
  up to 1 px out, and explains the half-pixel spread between help strings of one size (each
  string's own ink top). Status text error 5.6 -> 1.0 per scene; pixels off by more than 3 on
  the whole screen about 40% fewer in every wf_ scene. REBORN_TEXT_OLDPLACE: as before.

- Axiom's glyph scan conversion, ported (OutlineFont::draw_axiom), used for centred text and the
  time readout. RasterizeGlyph 0x10089020, per glyph, each glyph blended on its own: points are
  nudged 1/64 up when within 1/256 of a whole number (AddLine 0x10086e30, AddQuad 0x10087050;
  0x1009d604-0c); each line or quadratic's crossings of the whole-number columns (y values) and
  rows (x values), strictly inside the segment, are listed and sorted (0x10086330); pixel centres
  are on whole numbers. ScanAGlyphH 0x100863f0 turns each row's crossing pairs into 8.8 spans:
  left pixel mask frac + 0x80, the next frac - 0x80 (floored at 0), the inside 0, the right end
  mirrored, all keeping the most ink, and for a span inside one pixel only the left value and the
  right neighbour's. ScanAGlyphV 0x10086800 then does the columns but writes only the four end
  pixels, the inner two keeping the least ink (written when larger, 0x100869a6 / 0x100869d9).
  (MultAGlyphH/V take the place of both when RasterizeGlyph's last argument is set; not used here.)
  Many status pixels now equal real's exactly; wf_ scenes, pixels more than 3 off on the whole
  screen: about 750 -> 44-76 (statue 417, thelight 138, with their wireframe residuals). The time
  readout's ink box goes at whole pixel (left - 1, top), where its fitted pen had put it to within
  0.06 px. One row stays unexplained: real has no ink on the row where the top status line's 'j'
  ends (13.14 px below its ink top), which is inside the next line's rect; clipping the string to
  its ink box was tried and is worse. REBORN_TEXT_OLDRASTER: the generic area rasterizer and the
  fitted readout pen.

- Lab and dialog text (ftext) uses the same Axiom scan conversion. The string's ink box goes at
  whole pixels: top on the rect's top; left, centred, or right edge 3 px in. Oldcanyon Materials
  Lab (real/labp/lab.png): mean error 0.121 -> 0.042, pixels more than 3 off 3621 -> 1697. The
  value boxes are right-aligned in real ("slider text", txel flags 0xa3), "Air" centred
  ("refraction text", 0xb4); the tray name (0x23) and mapping mode (0x34) right-aligned. The
  txel blocks are otherwise identical, and the lab clock (0xa3 too) is left-aligned, so the flags
  alone do not decide it: the caller does (CTxElement::Render 0x1005c060 reads bits 0-18 of the
  flags for the text's source, none for alignment). The rule used, 0x80 centres only with 0x10 or
  0x40 or without 0x20, fits these captures only. REBORN_TEXT_CENTRE80: 0x80 alone centres;
  REBORN_TEXT_OLDRASTER: the generic rasterizer and the old pen.
  Dialogs, checked against the old text code: Document Setup 2.08 -> 1.53 (its list's sizes now
  end 3 px in, not 4, under the ink-box placement: column error 11.8 -> 5.0;
  REBORN_FORM_ROWRIGHT4 keeps 4), Animation Setup 0.41 -> 0.34, materials and objects
  libraries' category names 11.0 / 5.2 -> 0.02. The dialogs' edit-field values are not Axiom
  text in real: with Animation Setup open (real/asetpen.sh, breakpoint on COutlineFont::Draw)
  only "Current" reaches Draw, so the fields (ftext flag 0x8000_0000, ours) keep the generic
  rasterizer. What real draws them with is not identified.
  Dialog rows and titles are centred in their rect's height, not top-aligned. Measured on
  real/dset_duck/s1.png from the first and last rows of the stems: the render-resolution
  rows (rect 15 high, size 12, ink 8.78 high) have their ink's top 3.01 px below the rect's
  top, the title (16 high, size 16, ink 11.8) 1.98 px; that is (15 - 9) / 2 and
  (16 - 12) / 2, the ink's height taken up to a whole pixel (`ftext` flag 0x4000_0000).
  Ours had the rows' ink 2 px down and the title's on the rect's top (half a pixel and a
  pixel and a half high). Against the original with the same title ("shot"): title 346
  differing pixels -> 0; rows 3,270 -> 316, none more than 3 levels (3,024 before); whole
  dialog more than 3 levels 4,765 -> 1,400 (what is left is the edit fields and OK / Cancel).
  Which labels centre is inferred from three: ixtx flags with bits 0 and 1 and none of 0x1c
  (the rows' 0x63, the title's 0xa3); Animation Setup's "Current" (0xfc) is exact with its
  ink's top on the rect's and stays so (613 pixels there before and after, all in the
  fields). REBORN_FORM_ROWTOP2 and REBORN_FORM_LABELTOP: as before.
  The on row's text is 149 grey on its black bar in real (stems 149 on 0; the other rows
  105 on 233), not the ee grey drawn before (REBORN_FORM_ROWWHITE=ffeeeeee).

- **View memory dots from the file.** The control palette's eight dots light ("view dot full") for
  the memories a scene file stores (br3 `Composite::memory_views`): root object list slots 8..15
  in files whose slot 7 is "director", the record's flag word 0x10c with 0x10000 and without the
  live camera's 0x2000_0000. A slot's record keeps the name it was copied from, so position decides
  (thelight: slot 0 "dot3", slot 11 the live camera "perspective"). Bryce 3D.exe registers the dots
  from the "view %d dot" names with click handler 0x408110 (store with option, else recall from
  the dot's user slot 2) at 0x4053c8. thelight: real lights dot 4, and ours now does; pixels more
  than 3 off 138 -> 64. Tools: examples/memflags.rs, memviews.rs. Recalling a file's stored memory
  with a click is not implemented (only dot 0 stores and recalls). REBORN_NOMEMDOTS: none lit.

## Live mouse test fixes (2026-12-11)

Found by driving the full-screen app with the real mouse on duck.br3:

- **Transport buttons did nothing.** timepalette.dat's `background blank` (the scrubber's
  guide, 0,0-500,38, with states) is listed before the start/prev/play/next/end buttons it
  contains, and the hit test took the first element in file order, so every click on play
  went to it (log: "clicked background blank"). The hit test now takes the smallest element
  under the point. REBORN_HIT_FIRST: first in file order, as before.
- **Clicks right after launch missed.** The classic frame was sized to the window only on
  redraw; the full-screen window took mouse moves and clicks before its first redraw and
  hit-tested them against the default 1024 x 768 layout. The layout is now synced before
  every mouse event and on resize. REBORN_LAYOUT_ONDRAW: on redraw only.
- **Animation Setup forgot Play.** Once / Repeat / Pendulum always reopened as Once, and
  playback always stopped at the end. The choice is now kept, and playback follows it:
  Repeat starts over at the end, Pendulum turns back and forth (checked live: 3 s duration,
  the readout fell back through 0.00 to 1.03 instead of stopping at 3.00). REBORN_PLAY_ONCE:
  always once.

## thelight's x = 891 column (solved)

The 12 remaining off pixels in column 891 of the wireframe captures are in the Create palette, not
the wireframe: "spotlight" (local 412-432) and "square spotlight" (431-456) overlap by one column.
Real shows spotlight's last column there (with its faint blue tint, examples/imgfind.rs on
real/wf_*/s0.png: arranging, lighttut, oldcanyon, statue, thelight all match "spotlight normal"
col 19); we draw square spotlight's first column over it, in file order. Nothing in the file sets
the pair apart: both are layer 0, element priority 0, eset priority 0, imel flags 0x7800
(examples/elfields.rs, esets.rs). Drawing equal-priority children in reverse (as an insert-before
sort would) fixes the column but adds 18 off pixels in every scene at overlaps where file order
is right (stretched pyramid / cone and others), so the general order stands. RenderAnalysis
(0x1004B9B0) walks an already sorted child array (32-byte entries, priority at +8); the code that
builds it has not been read.

Solved: the array is sorted with MSVCRT's qsort (0x1002d330 and nine other call sites: element
size 0x20, comparator 0x10092c90 = a.priority - b.priority; re-sorted when a priority changes,
dirty byte +0x14). qsort is not stable, so equal priorities come out in the order its quicksort
and 8-element selection sort leave them, which is neither file order nor reverse. ui.rs
`msvc_qsort` ports the CRT's qsort.c. Pixels more than 3 off, wireframe captures (arranging,
calypso, duck, lighttut, oldcanyon, statue, thelight): 46 52 68 44 76 417 64 -> 34 40 56 32 64 405
52, the column fixed everywhere and nothing else moved. REBORN_UI_STABLESORT: the stable sort.

Outline text, AddQuad (0x10087050): it nudges only the curve's two end points (stack arguments a
and b, not the control point), and a curve whose second difference a - 2c + b is under 0.01 on
either axis (0x1009d610) is sent to AddLine (0x10086cc0) as the straight line a-b. font.rs
draw_axiom did both differently (every point nudged, every curve solved). Pixels the change
touches in the wireframe captures: exact 1 -> 52 of 69 (thelight), 0 -> 40 of 54 (duck), 0 -> 33
of 45 (statue), mean error about 3.6 -> 2.5 there; the counts more than 3 off are unchanged.
REBORN_FONT_NUDGEALL: as before.

Outline text, contour start (real/gm3, real/gq: gdb on real Bryce hovering the Create palette,
every glyph mask handed to BlastColor (call at 0x100898f5; mask struct +8 data, +0x10 row bytes,
+0x18 width, +0x1c height) and every AddQuad / AddLine call of the glyphs "o" and "C"): a contour
whose first point is off-curve starts at the midpoint of its last and first points even when the
last point is on-curve, and closes with a straight line from the last point to that start. Ours
started at the first on-curve point (the TrueType shape). With the change, examples/glyphmask.rs
reproduces the nine masks of "Fog Color" exactly (0 of 1066 pixels differ; before, 12 differed by
up to 34 on the left / right extremes of o, g and C). Also ported, with no change to those masks:
AddQuad's crossing arithmetic (0x10086030 / 0x100861c0: f32 coefficients normalised by 1/A, the
constant stepped per line, roots kept for 0 < t <= 1; REBORN_FONT_QUADF64 solves in doubles as
before). ScanAGlyphH / V (0x100863f0 / 0x10086800), the crossing sort (0x10086330) and _ftol were
read and match the port. Pixels more than 3 off, wireframe captures: 34 40 56 32 64 405 52 -> 6 14
25 6 39 383 16; Materials Lab screen 1657 -> 1627. REBORN_FONT_TTSTART: the TrueType start.

## Dialog edit fields are native EDIT controls (open)

The values in Animation Setup's fields (and the other setup dialogs' edit fields) are not drawn by
Axiom. Bryce 3D.exe 0x50b1a5-0x50b228 makes each field a Windows `EDIT` child window
(CreateWindowExA, class string at 0x634180, style 0x50010080 plus ES_CENTER / ES_RIGHT from the
field's alignment), sends it WM_SETFONT with GetStockObject(12) = ANSI_VAR_FONT (MS Sans Serif)
and subclasses it (0x50af10). Probes on real Bryce opening Animation Setup (real/asetpen.sh,
asetgdi.sh, asetras.sh): COutlineFont::Draw only sees "Current"; Axiom's and the exe's
CreateFontA / DrawTextA / ExtTextOutA see no field text (ExtTextOutA only fills, empty strings);
every RasterizeGlyph call comes through the txel path. The text is drawn inside user32's EDIT code
(ExtTextOutW), which the probes do not cover.

So the reference captures show wine's rendering: wine 6.0's MS Sans Serif files are bitmap-only
(ms_sans_serif.ttf has strikes, no outlines), yet the captured digits are grayscale
anti-aliased (FontSmoothing=2 in the prefix), 6 px tall, with a footed "1" and crisp horizontals /
grey verticals (light hinting). Of the fonts in the prefix and the WSL system, Liberation Serif at
8 px is the closest shape (wine's Times New Roman stand-in); Axiom helvetica fits no size or
offset (best mean error about 16 levels a pixel, examples/fieldfit.rs). On Windows the same
controls draw MS Sans Serif's bitmap glyphs, crisp black.

Chosen (by the user, 2026-12-11): the Windows look. form.rs draws the fields with MS Sans
Serif's 13 px strike read at run time from the user's own %WINDIR%\Fonts\sserife.fon
(crates/reborn-core/src/winfont.rs; REBORN_FIELD_FONT names another .fon): black, the cell's top on
the control's top, centred with flag 0x80, right-aligned with 0x20, else left, no margins (the
EDIT margins for a raster font are not measured); a selection fills the selected cells with the
highlight colour, the text white. Against the wine captures this is worse (Animation Setup dialog
0.34 -> 1.41 mean), since those show wine's substitute. REBORN_FIELD_OLDFONT (or no font file): the
outline font as before.

The controls' background is the window colour: on real/dset_duck/s1.png the four Document Setup
fields are pure white exactly over their element rects (doc res x 167,69-196,81 and the other
three), where the dialog's art is 241 grey; Animation Setup's fields are white too, over art that
is white already. form.rs now fills each field's rect white before its text
(REBORN_FIELD_NOWHITE: the art shows through, as before). Document Setup against the original,
pixels more than 3 levels off in the dialog: 1,400 -> 383 (any difference 1,786 -> 768); what is
left is the digits themselves (the Windows font against wine's) and OK / Cancel (86).

OK and Cancel: Document Setup's "ok normal" / "cancel normal" pictures hold their glyph already
over the strip's grey 113, with an alpha plane beside it (e.g. 139,139,139 alpha 106), and their
imels are at full opacity without UseAlpha (1.0, flags 0x7800), which Axiom copies (BlendIVs).
Ours blended them by that alpha again, thinning the edges (123 where real has 139). Copied now:
the bottom strip against the original 155 differing pixels -> 0; the whole dialog 768 -> 613, all
of them in the four fields' digits. Animation Setup's buttons (imel weight 0) are drawn as before
and were exact already. REBORN_FORM_OKBLEND: blended always.

## Live mouse test, second pass (2026-12-11)

- **A stuck drawn menu.** With the native bar hidden, a click on the top 14 rows opened our drawn
  menu (the stand-in for a missing native bar), which then stayed on screen, Escape and all, under
  the native one. Clicks now open drawn menus only when there is no native bar, as hover already
  did. REBORN_DRAWN_MENU_CLICK: as before.
- **Materials Lab grid on a material without textures.** Clicking Diffuse / A did nothing (the
  grid only took clicks on existing slots). Real (real/matgrid: new sphere, Ctrl+M, Diffuse / A)
  fills slot A with "CheckBlue", the blue and white checker of Presets/Basic.brt, World Space,
  and the preview shows it. The first empty column now takes the click and gets CheckBlue from the
  user's Basic.brt. Why real picks CheckBlue (it is not named in the exe) is not known.
  REBORN_LAB_NOAUTOTEX: as before.
- **Lab values on a rounding edge.** A new sphere's ambience 0.1965 showed 19.6; real shows 19.7
  (real/matgrid): the stored f32 widened to double, times 100, is 19.6500003. The text is now made
  that way. REBORN_LAB_F32TEXT: the f32 product, as before.
- **Lab preview of a selected terrain, bump flipped.** The lab parameterised the selection as a
  cube, so the terrain's bump took the cube's negative-face rule; now as the scene import does
  (Other). oldcanyon's Materials Lab preview: pixels more than 3 off 54 -> 17
  (docs/re-notes/lab-preview.md). REBORN_LAB_SELCUBE: as before.
- Checked and matching real: Select All's "4 objects" on duck (real/selall), the Terrain
  Editor's Invert with its clipped white block preview (real/terinv), the Sky&Fog options menu and
  Environmental Attributes tabs, the native File / Edit / Objects / Help menus.

## Edits reach lights, and stay when the time changes (2026-12-22)

- **Lights are moved, turned, resized, landed, copied, cut, pasted and duplicated** like objects,
  alone or with objects. Real duck with a new radial light, against ours (pixels more than 16
  off): arrow and page keys (real/lm1 s1..s4) 0, a drag (real/lm2 s4) 0, Select All moved
  (real/lm3) 0, a 30 degree turn (real/lm8 s5) 0. Landed (real/lm5 s2) 48, thin lines of the ball
  less than a pixel off, not explained. A radial light's selection box stays upright when the
  light is turned (real/lm8 s5). REBORN_LIGHT_NOEDIT, REBORN_LIGHTBOX_OWN.
- **Saved:** a moved file light, a turned and resized new spotlight and the Light Lab's colour,
  intensity, falloff and softness go into the file; the spotlight opens in the original 1 pixel
  from ours (real/lq2, first run). REBORN_LIGHT_NOLABSAVE.
- **Time:** what was moved stays moved when the time changes, and new lights stay. An object the
  file animates keeps the change at the key it was made at and is back on the file's path at the
  next one, its key's blue square moved with it: real duck's skull and a new light moved at time 0,
  then the last frame and the first (real/lm6 s5..s7): the document is 0 pixels off in all three.
  The last frame is the animation's 20.05 s, which the readout shows as 20.00. Between two keys
  ours fades the change evenly; the original's curve there is not captured.
  REBORN_TIME_RESET, REBORN_MOTION_FILEKEYS.
- **Paste empties the status text** as Duplicate does (real/lm5 s6). REBORN_DUP_INFO.
- **Cubes and pyramids made here and then resized or turned were saved half their size.** Every
  kind of the Create palette was made, moved, resized, stretched, turned, saved and opened again
  (31 kinds, 6 edits): the wireframes are now the same. REBORN_NEWCUBE_HALF.
- (Lights are keyed since, by Auto-Key and the key buttons, and velocity curves are saved.)

## Animation keys, Document Setup and the time in the file (2026-12-22)

- **An object moved at another time gets a key by itself**, only in the track that changed, and
  the keys are saved (`objkeys.rs`). Real duck with a new sphere moved at the end (real/kk5) and
  the skull moved at 0 and at the end (real/kk1, kk4): the document 0 pixels off in every step,
  the saved position tracks the same numbers. Real/kk4's file has one key more at the end than
  ours, the same time twice. REBORN_NOOBJKEYS, REBORN_NOKEYSAVE.
- **Inside the Terrain Editor and the Materials Lab** the same two buttons (0x4f2c40, 0x4f2e20) know
  only the keys of what is being edited (0x4ef190, 4 and 5; 0x4bc750, 0x4bc7ce), leave the guide's
  stretch and tick marks as they were (real/ulh s11), and the 3D view is drawn at rest again when the
  button or the scrubber is let go (real/uli s11, ulj s11). "start", "end" and the memory dots leave it
  as while something is held, without cast shadows (0x4ef060, real/ulh s5). Off with REBORN_LAB_OBJKEYS
  and REBORN_LAB_GUIDEFOLLOW.
  *Deliberate difference:* a clicked button stays lit in the original until the pointer has been over it
  again (0x636924 is lost with the click); ours goes dark.
- A **new path's** Geometry key (0x41cc6x) exists only while the program runs: the track's class has no
  name and is in none of 1190 recorded saves.
- **Previous / Next Keyframe** (0x44ed60, 0x44f280) go along the selection's own keys, with nothing
  selected along those of the camera (in its view), the sky and the sun, and to the start or the end
  when there are no more (real/kk4, kk5, kn1 to kn3, uj7). Held, they go on every third of a second.
  The square button stops ("Stop" is its help). REBORN_VCR_FRAMES, REBORN_VCR_SELONLY,
  REBORN_STOP_AUTOKEY.
- **The + and − buttons** (0x44fd40, 0x452280; `keymenu.rs`, `core/propkeys.rs`). Let go at once, + makes
  keys at this time on the selected things' place, turn, size, shear and origin; with nothing selected on
  all of the sky and the sun and, in its view, the camera. A property without a track gets one, with
  that one key. − takes the keys at this time away, with Shift the whole tracks; what has no track left
  stays as it is. A track that repeats or goes back and forth gets the key at the time it shows (real/ukb:
  5.467 s is 0.653 s). A key counts as "at this time" when it is the last one not after it and within
  0.0001 s. There is no Undo for either, as in the original.
  Held for ten ticks they open a menu: Camera, Sky, Sun, then the selected things by name, each with "All
  Timelines" and its properties; − lists only what has a key now. The saved tracks are the original's in
  real/uk2 to uk5, uka to ukd and ukg. REBORN_KEYS_OBJONLY, REBORN_KEYS_UNPLAYED.
- **Time options** (the arrow at the time palette's right, 0x44e0d0): Auto-Key, and Ticker Marks with six
  spacings. The labs' own arrow has Animation Setup and Ticker Marks (0x4f1150). REBORN_NOTIMEMENU.
- **The motion path** is drawn with 20 steps from key to key, pales with the distance, lies just
  under its own object and over the rest, and has a ground shadow: animatetutorcompleted
  (real/ap1) 1530 -> 7 pixels off in the document. REBORN_MOTION_64, REBORN_MOTION_CURVELATE,
  REBORN_MOTION_NOSHADOW.
- **What a click changed puts the document's status text up** over the button's help (real/kk4
  s2). REBORN_HELP_STAYS.
- **Saving away from time 0** wrote linked objects in the wrong place: the file was read at 0 and
  the scene stood at another time. Each record now gets the pose of the current time and the keys
  stay, as in the original's file (real/tsv, opened again in real/tso: ours 0 off).
  REBORN_SAVE_ATZERO.
- **Document Setup and Animation Setup are saved:** size, render size, antialiasing, Report Render
  Time, duration, frame rate, current time and range (`br3::save_doc`), word for word the
  original's (real/dsv, aa1, aa2, asv, tsv). Repeat and Frame Count are not in the file. Ticking
  AntiAliasing picks Normal, and Superfine is kept. REBORN_DOC_NOSAVE, REBORN_DSET_AAOLD.
- **A new terrain or lattice saved from a scene without a plain one** took its template's shear key
  along and came back slanted, in the original too; the key is now zero. 31 kinds and 6 edits:
  wireframe and render the same after opening again. REBORN_NEWREC_SHEAR.

## Links, groups and the camera in the file (2026-12-22)

- **The Linking and Animation tabs work on the file's own links**: parent, tracked object, Propagate,
  trajectory options and align are read, shown, acted on and saved (`links.rs`, `follow.rs`,
  `br3write::relink`). Linking, tracking, unlinking and grouping in ours and in the original give the
  same records and keys (real/oa5, oa6, ul1, gn1). The original opens our files, and its renders of
  them are 0 to 1 pixels off ours. REBORN_LINKS_OLD.
- **A new group** stands level at the centre of its members' boxes with their keys in its frame
  (real/gn1). REBORN_GROUP_TEMPLATEPOSE, REBORN_GROUP_TOPONLY.
- **Tangents, the ribbon and the path's shadow** are drawn as the original's (real/oa2).
  REBORN_MOTION_SHADOWRED, REBORN_MOTION_SELONLY.
- **The play mode** (Make Repeat, Pendulum, Circular) is saved in the object's position track alone,
  as 3, 2 and 1 at +0x14 (real/pm1, pm2, pm3), and plays that way (0x51d0e0): the turn and the size
  stop at their last key. REBORN_NOPLAYMODE.
- **A moved camera was never saved.** The camera's and the director's place, turn, bank, field of
  view, pan and zoom now go into their records and tracks (`camsave.rs`), the same numbers as the
  original's own saves (real/cmtb, cmxz, cmbk, cmfv). REBORN_NOCAMSAVE.
- **The banking button** tilted the wrong way (real/cmbk: 53,171 -> 0 pixels in the document); Alt
  puts the camera level. The field of view goes in steps of 5 % (real/cmfv), Alt gives 60 degrees
  (real/cmfva), and a click on the fly through control is Fly Around. REBORN_CAMCTL_FOVOLD.
- **The trackball's pivot is saved and read**: a camera turned about a point keeps it as its record's
  second translation, its own offset from it as the first. The point is the middle of the box round
  every object, light and group, the sun counting as -1..1 at the origin (gdb at 0x416d90, real/pv3,
  pv4; saved the same in real/cmt, cmd1). The camera and the director each have their own trackball
  mode. REBORN_CAMCTL_ONEMODE.
- **The crosses move the camera along its own banked axes** (real/cmbx). REBORN_CAMCTL_NOBANK.
- **A camera moved at a later time** gets a key there on every track it has (real/cmt4, cmt5).
  REBORN_CAMKEYS_CHANGED.
- **The view the file was saved in** is kept, the orthographic ones too, and opens again (real/cmdv,
  cmtv, cotv: 7 pixels of the whole screen). REBORN_NOSIDEVIEW.
- **The view control** goes to the view before on its left half and after on its right half, and a
  drag steps one view for every 4 pixels (0x407310; real/dc1). REBORN_VIEW_CLICKON.
- **The camera dialog** reads and writes the original's numbers: places times 10.24, pitch, yaw and
  the bank turned round, the pan in the document's pixels, the scale as 100 over the zoom, held to
  1..1000, the field of view to 1..180 (0x4863d0). Position moves the pivot too, Rotate turns about
  it, Origin cannot be typed (real/ce3, ce5, ce6, ce7: our saves are equal). The four ticks are saved
  and an Invisible camera is not drawn (real/ce1). The camera's trackball modes are greyed with Free
  on; the director's can be picked, its ticks not, and it has the General tab alone (real/ce2). A
  double click on the trackball, a cross, banking or field of view opens it (real/dc1).
  REBORN_CAMDLG_OLD, REBORN_CAMCTL_NODBL.
- **Fly Around** is the original's (0x42e3e0, `fly.rs`): its own camera from the box round the scene,
  -0.075 a frame, the pointer tilts, Up and Down change the speed, Space holds, A stops the time,
  Return keeps the place, a click or Escape ends it (real/cd2).
- **Textures of animated objects** were placed for the saved record and not for the pose the render
  shows (real/oa5's ball: 2181 -> 0 pixels). REBORN_POSE_TEXREC.
- **After the Object Attributes dialog's OK the status text is empty** (real/oa2, oa5, oa6).
  REBORN_ATTRS_INFO.

## The labs, the light editor and the libraries rebuilt (2026-12-23)

Read from the program's own code and checked against captures of it (named in the comments of
matlab.rs, matui.rs, lightlab.rs, lightui.rs, lab.rs, objlib.rs, skylib.rs).

### Materials Lab

- Opening shows the material of the first selected object (0x4b8640), else the document's
  **default material**. A group has none.
- OK always writes, with nothing changed too: the whole material, with all 18 of its tracks, onto
  every selected object (members of groups, not cameras), and into the default material (0x4b89a0).
  The textures stay the same records, shared. New objects wear the default; lights and pictures
  don't. A pick from the library in the main window sets it too. It is not in the file.
  REBORN_LAB_OKBARE, REBORN_DEFMAT_FIXED, REBORN_MATCOPY_BARE.
- With Auto Key on, a change makes a key in that property's track only; the add-key button makes one
  in all 18 material tracks and none in textures. A key past the end lengthens the animation at once.
- An empty tray gets a random texture of the library's first group: the generator's next value over
  the number of them, what is left (0x4cb0d6). Where it takes the place of another texture in that
  channel it lies as that one did (0x4b8c70). REBORN_LAB_PICKSCALED, REBORN_LAB_NEWOWNMAP.
- Shift and a tray's name opens the **Textures library** (0x4b8221): its preview shows the colours
  the texture gives, OK puts it in the tray. REBORN_LAB_NOTEXLIB.
- The preview's wireframe while it is dragged is the document's own fast one: 8 steps a shape, no
  fading, black lines, the light in the selection's red (0x502940).
- Neutral Sky off: the document's sky and sun light the preview, a sun linked to the view relative to
  the lab's camera (0x501c33). Neutral Ground off: the floor wears the material (0x501bca).
- Only the deep edit button opens the Deep Texture Editor. Alt and a colour dot opens the numeric
  colour dialog, on the colour on the screen (0x4039ca).

### Edit Lights

- Opens on the first selected light, and every change applies all of its fields to all the selected
  lights at once (0x48e690); Cancel puts them back. Ctrl+E with things that are no lights selected
  too opens nothing.
- A step of the two knobs is 2 pixels; the preview follows when the button is let go (0x48f810).
- OK without a change writes nothing. The menu's arrow stays grey, the status text empty.

### Libraries

- Thumbnails of 42 pixels take the nearest pixel; the sky library's of 63 x 42 the mean of 2 x 2.
- A picked material is shown on the library's own ball as it renders now, not by its small picture;
  the library keeps the last one from one opening to the next (0x4c26c0).

### Timeline

- A click beside the scrubber moves the nearer end of the working range, not the time. The clock
  shows that end while the button is held and the time again after it (REBORN_GUIDE_KEEPCLOCK).

### Deliberate differences

Where the original has a fault, ours keeps the sensible behaviour:

- an object with only position keys keeps its size and rotation at the first click after reopening;
- a group's handles follow its members after a change of time;
- the moon's angles don't drift while the sky is edited;
- Escape closes an open popup menu;
- a stretched animation keeps its stretch when saved;
- the Motion Lab's key marks stand in the right place on new rows, its curve stays visible after a
  rubber band, and a velocity preset can be undone;
- the chiclets go on working after Escape;
- undo keeps an object's place in the list, undoes sky changes, and recalled view memories have the
  right names;
- the maximised window's layout; the marker pen's see-through line; image mode without trails;
- "." or "-" first in a number box is accepted instead of turning into 999, and Ctrl+C and Ctrl+V
  work there;
- duplicating a path does not copy the camera that rides it, nor its lights;
- unsaved scenes are kept for the next start after a crash (crash.rs);
- a material with one key follows an edit made with Auto Key off;
- the trackball is lit again as soon as the thing the camera followed is deleted; the original leaves it
  grey until the view is switched, though it works (real/ja1, ja3).

### Preset files

- A category shows its presets in the order of the file's list of what they are: C3dBaseMaterial,
  C3dRootObjList or C3dTexture (0x4c2075). Tutorial.obp starts with the terrain, then the blanket.
  REBORN_PRESET_DESCORDER.
- An object preset is its own root list and what hangs on it, wherever that stands in the file: the
  Umbrella's outer groups are among the terrain's blocks, and the ranges hold leftover copies that
  belong to nothing (real/ph1 to ph4, pa7: exact). REBORN_PRESET_LOOSE.
- With things selected, the Objects library's preview shows the first of them as it stands in the
  scene (0x4c0e0d). A description breaks into lines as Axiom breaks text (0x1008a26a) in the width
  its style gives: 265 for objects and materials, 250 for skies.
- While a library is open that its triangle opened, the status area is empty (real/pa7, olib, mlib).
  REBORN_HELP_STAYS.
- **Several presets at once** (0x4c7370): Shift and a click frames all from the first framed one shown
  down to the one hit; Delete and Export take all of them. A plain click takes every frame away first,
  also in the gap between two thumbnails (real/pi3 s7). REBORN_LIB_ONEPICK. Not done: Ctrl and a click
  puts the picture, name and description shown in place of the preset's own, without asking (0x4c78bc).
- Object presets can be exported (`presetfile::extract_objects`); the asset test exports and reads back
  each of the shipped ones. One added in Bryce Reborn cannot be yet, and a message says so.
- With a library closed the counts are back in the status area (real/pi2, pi3).

## Differences found by replaying every recording (2026-12-24)

- **Motion Lab.** The time knob and the two markers of the working range are drawn at half strength
  (128 of 256) and at full only while held, all three on one row (REBORN_LAB_KNOBTHIRD: two
  thirds, the markers a pixel off). A preset's points go over the line that leaves them (0x4633c8),
  the first at its column cut off. The curves' line is (66, 135, 254). A key's dashed line in the
  curve panel is drawn once for each key, so two keys on one row make it darker (real/la8 s5).
- **The curve panel keeps its curve.** In the original a click on a track's bar beside its markers
  leaves the panel empty though the row stays lit (real/ld2 s12, s19): it forgets the track without
  drawing the row again (0x46b6df). Ours goes on showing the curve. Deliberate.
- **Sky mode and the other switches** (what only sets a flag of the sky) make no key, so the key
  indicator stays dark (real/sg6). REBORN_SKY_MODEKEY: as before.
- **Undo of a sky edit.** The original's undo leaves the cloud level at 36.13 and the wind's
  turbulence at 0.8, the values of a freshly made sky (0x58ea70), so its cloud graph is another
  one after Ctrl+Z (real/uu2 s5, uc1 s5). Ours brings back what was there. Deliberate.
- **Edit Sky & Fog, OK.** Typed sun numbers are made a unit vector at once, so the palette's ball
  shows the sun that is saved (real/uc8 s7). The moon phase's two angles are held as a direction and
  read back with 57.29577951 degrees in a radian and cut off, so every OK takes one off both
  (220, -30 are saved as 219, -29). REBORN_MOON_KEEP: they stay.
- **The camera's dialog** opened by a double click on a camera control (real/lh8): the control is at
  rest and its name stays in the status text while the dialog is up; after OK it lights up afresh and
  the text is empty. REBORN_CANCEL_COUNTS: as before. A camera control clicked and not dragged keeps
  its name in the text (REBORN_HELP_CAMCLICK: the counts).

## Render modes and resets (2026-12-24)

- **360° Panorama** (0x5d820f): from the camera's own place, with u and v from -0.5 to 0.5 across the
  picture, the ray is sin(2πu) right + πv up + cos(2πu) forward. Field of view, zoom and pan do not
  count. Exact on duck (real/rnk4).
- **Mask** is white where a selected object is seen and black elsewhere (rnk3). **Distance** and
  **Altitude** are greys between the nearest and the farthest corner of a box round all the objects:
  of the depth in the camera's space, or of the height (0x5d9519..0x5d9886). The box starts at zero,
  and the planes, which have no end, are not in it. Exact on duck (rnk1, rnk2), 3 pixels on oldcanyon
  (rnk5, rnk6).
- They are the document's: bits 0x400, 0x800 and 0x1000 of the settings block's flag word are Mask,
  Distance and Altitude, and bit 0x10000 of word 0x110 of the camera and the director (0x4000 off) is
  the panorama. Files saved with one of the first three were not known to have a settings block, so
  their size, time and animation were lost. REBORN_KIND_NOLOAD, REBORN_RENDER_PERSPECTIVE.
- **Reset Views** (0x413991, 0x4202b0) puts every camera back: the camera at (-10, 3, 10), the
  director at (0, 3, -14.142), the sides 500 away, zoom 0.5, and shows the director's view.
  REBORN_RESETVIEWS_CAMERA: the camera's view only.
- **Reset to Defaults** (Ctrl+H, 0x43af10): the sky, the options, the views as above; the key icon
  is dark after it (real/rd3). The original goes on showing the camera's icon and nano preview while
  the view is the director's; ours shows the director's. **Reset Palettes** (Ctrl+Shift+H, 0x439830)
  only takes the view out of Interface Max and puts the palettes back (real/rsp). REBORN_RESP_CREATE.
- **The nano preview's menu** (real/np1..np4): full or sky only or wireframe or none, by itself or when clicked, and from
  the camera, the top, the side or the front.
- **Deep Texture Editor:** the round button by the combination opens the texture library (0x4790a0)
  and what is chosen there takes the texture's place; "combination" has a menu of the library's
  groups (0x478200), with Shift the library, with Ctrl nothing. The buttons 1, 2 and 3 say how many
  components there are: a click on the last one lit takes it away (0x475213). A click on an empty
  component brings it (0x476f7c). REBORN_DTE_ADDCOMP: the button adds a component.

## Files written where the user says (2026-12-24)

* **Save As, Export Image, Render to Disk.** Each puts up the file chooser with a name in it (files.rs). A name that is
  there already is asked about first. The kind is added when it was left out: .br3, or .png for pictures; .bmp is
  written when named so. A file is written whole under another name and then renamed, so a full disk leaves the old one.
* **Save** (0x43ae4d..0x43ae9f) asks only for a document that has no name. A scene of the user's own is never written
  over by Save: the copy "<scene> (Bryce Reborn).br3" is, until Save As has named a file. The original writes over it.
* The chooser lists the drives above a drive's top folder.
* REBORN_SAVE_NOASK: a fixed name beside the scene for all of them, as before.

**Render to Disk's window** (exportrender.dat, 266 x 252 at 507,386; real/rte1..rte3):

* It opens with the size of the render on the screen (duck, 640 x 480 at 1 : 0.50: 320 x 240) and 72 dpi, the width
  selected. Pixels, inches and dpi follow one another while typing; the other side follows by the aspect ratio.
* The last two lines give the aspect ratio and the size on disk, 4 bytes for each pixel (320 x 240: 307 Kilobytes).
* Ticking "auto-rotate" leaves the box being typed in as it was. The picture is then turned 90 degrees
  counterclockwise when written.
* The digits in our boxes are Windows' MS Sans Serif, as in the other windows; the recordings show Wine's stand-in.

## OK and Cancel (2026-12-25)

* A window's OK or Cancel is lit when the mouse button goes down on it and does its work when it comes up.
  REBORN_OK_ONPRESS: when it goes down, as before.
* In Sky & Fog, Animation Setup, Preferences, the Materials Lab and the Terrain Editor it stays lit and works wherever the
  pointer is by then (real/eh1 s21..s23, ei9, ek8, ei3, ei5). Everywhere else it is lit only while the pointer is on it
  and works only there; let go beside it, nothing happens (Document Setup real/ei1, Render Animation ei2, Object
  Attributes ei4, Texture Editor ei6, the save question ei8, Light Lab ei10, Multi-Replicate ej3, 3D Transformations ej4,
  the camera ej5, Family ej6, Render to Disk ek10, Add Preset ek2, the colour picker ek3, the libraries ek4, ek5). So do
  the libraries' Add, Delete, Import and Export, Don't Save, and the Light Lab's Pict Gels and Texture Gels (ek9).
* Meanwhile the box being typed in keeps its caret and selection (ei1 s5, ei4 s6), the Texture Editor's bottom line stays
  (ei6 s9), and keys wait for the button (ei2 s11..s13).
* The bars of the colour picker can be dragged in the Texture Editor too.
* Family: Return is OK, Escape Cancel, other keys do nothing (ek7, ek11, ej1). REBORN_FAMILY_NOKEYS: they went to the main
  window, where Escape shows the picture. Beside OK the original leaves the colour chiclet as it was until the object is
  selected again; here it has the new colour at once.
* Escape does not close Add Preset (ek2 s17). REBORN_ADDPRESET_ESC.
* The counts stay away beneath the questions of a library (ek2 s3, ek6 s5).
* Left as it is: when Escape brings the wires back from the picture, the original draws the selected object's icons but they
  take no press until something is selected again; a press there starts a selection frame (real/bo7 s16..s19, el1, el2).
  Ours work at once.

## Preferences and Render to Disk (2026-12-25)

* Preferences is as big as its picture and has no more than the original shows (real/ej2, ek8). REBORN_PREF_SHARE: with the
  share of the processors to render with below it, as before; without it the last share chosen is kept.
* Render to Disk (real/eh6, eh7, all 52 steps): Up and Down only move the caret, a box shows what was typed until another
  number changes (75.5 dots per inch, 75 counted), inches are held as the original does (5 high at 75 is 499 wide), and the
  size on disk is counted in 32 bits (65535 x 65535 is "4.29 Gigabytes").
* Numbers with two decimals round halves away from zero, 4.625 to 4.63 (eh6 s12). REBORN_HALF_EVEN.

## Texture editor and library together (2026-12-24)

* The texture library opens from the Deep Texture Editor's arrows and what is picked goes into the texture being edited.
  While it is up it has all clicks; they used to go to the editor beneath (real/ta2 s14, s22). REBORN_DTE_CLICKSFIRST.
* The editor's bottom line shows its name until the pointer first meets something with a help line; from then on it is
  empty where there is none (real/ta1 s6, s8). REBORN_DTE_NAMEBACK. Beneath the library the last line stays, and is
  gone when the library closes (real/ta2 s12, s16).
* The combination, and a texture in the library, is in colour when only values come out of its components but it maps them
  to colours itself (0x5b1848; real/eg1 s17). REBORN_DTE_GREYWHOLE: grey, as before.
* Randomize of a component or of the whole draws as the original does, from the session's generator
  (REBORN_DTE_OWNRANDOM: ours as before). A component's Reset brings back the one the editor was opened with
  (REBORN_DTE_PLAINRESET: a plain one).
* Escape closes an open menu or library first, then the editor. REBORN_DTE_KEYSFIRST: the editor at once.
* After a change of the outputs, the blend modes or the number of components the texture's combination is settled
  anew. REBORN_DTE_NOSETTLE: the components go together as in the file whatever was changed.

## Motion paths and the camera in the view (2026-12-24)

* An opened object's path has squares at its position keys only; the keys of its size and turn had some too
  (real/fx13, statue's Sphere 1 with its size keyed at 2.78 s). REBORN_MOTION_ALLKEYS.
* The path goes through the keys' own places. A time curve on the track says when each is reached and moves neither the
  path nor its squares (real/fx13, tq5). REBORN_MOTION_CURVED: where the curve puts the object at the keys' times.
* The camera's body is cut at the ground like every line (real/xa_b3dboxanim_0). REBORN_WIRE_CAMBODYWHOLE.

## Damaged files

A list whose count says more than its record can hold is read as far as the record goes (a count of four billion took ten
seconds). BMP pictures larger than their file are refused, and coordinates in OBJ and DXF files that are no numbers
count 0. A scene that was cut short (blocks listed past the end of the file, which no whole scene has) is opened as far
as it goes, with a message saying so. REBORN_OPEN_NOCHECK. Checked with 2,700 damaged scenes read, and 300 opened, edited, rendered and saved in the program.

## Skew of stretched objects (2026-12-24)

* An object or a group that was turned and is then sized along other axes than its own gets a skew. It is keyed in
  Obj_eShear as the original does (objects real/sp2, groups real/gsk2) and is there after saving and opening; before,
  objects lost it and a group lost the whole stretch. REBORN_KEYS_NOSHEAR.

## Ways of the original kept on purpose

* **Saving works the animation out at the current time.** All keyed objects are put where their keys have them at the
  time shown, and that goes into the file (real/tp3, tp4, tq5, tq6). A scene saved untouched can so look a little
  different when it is opened again, in both programs. On opening the places in the file are shown as they are.
* **Duplicating a path with a camera on it** copies the camera and what is linked to that in the original, though only
  the first camera counts from then on (statue, Select All and Duplicate: two "perspective" cameras). Ours does not
  copy the camera.

## Room for deep scenes

The program's main thread has a 64 MB stack (build.rs): groups nested in groups are walked by functions that call themselves.

## Replicate, copies and undo (2026-12-24)

* **Replicate** (Alt+D, 0x4171b0) makes a copy and moves, turns and resizes it by the last move, turn and
  resize made of the selection, each only the last one (real/rp1 to rp9). A plain Duplicate keeps those
  steps for the copy, so Ctrl+D and then Alt+D goes on (real/rp9, rpa). REBORN_REPL_OLD: the step of the
  Multi-Replicate dialog. What hangs on a copied object is copied with it but not selected.
  REBORN_COPY_CHILDSEL: selected.
* **Undo keeps the view** where it was: only a step that moved a camera puts the camera back (real/uv1,
  uv3, uv5). REBORN_UNDO_VIEW: every step brings its view back, as before.
* **Undo of Group** leaves what was linked to another object linked to nothing (real/un8).
  REBORN_UNDO_GROUPLINK: linked again.
* A click beside everything brings the counts back into the emptied status area (real/rpa s9),
  REBORN_NUDGE_INFO; so does Escape out of a button's menu, and the button goes dark (real/uv4 s5),
  REBORN_HELP_STAYS.
* A **group without key tracks** that has a turn or size of its own gets all five tracks when it is moved.
  The original writes only the position track then and opens the file with the group shrunk (real/xr1,
  rf1, sg2). REBORN_GROUP_POSONLY: as the original writes it.
* The **colour map menu** of the Deep Texture Editor (dteditors.dat menu 0x3ec) has RGB and HLS, a line and
  the 17 modes; RGB or HLS and the mode are ticked. REBORN_DTE_COLOURSTEP: a click takes the next of
  five modes, as before.
* The texture and material libraries keep the last one picked on show when another category is opened (real/txc s28, lb2 s8).
  REBORN_LIB_PREVBACK: back to the edited one.
* Each **side view keeps its camera** as it was left, and Save writes its shift and size (real/sd1: the top view
  dragged, 1.2 and 0.8 in the record). Undo puts back the camera of the view it was moved in (real/uv9).
  REBORN_SIDE_RESET: as the file had them.
* **Show as Box** and Show as Lattice are no undo steps and are not taken back with an earlier one, nor do they bring
  back an emptied status text (real/un5). REBORN_UNDO_BOX, REBORN_BOX_INFO.
* The G button goes by the links as they are now (real/un8 s5). REBORN_GROUP_FILELINK: as the file had them.
* Ctrl and an arrow key in a side view makes the original stop with "An unexpected error has occurred (out of memory)"
  (real/ky4 s12, ky5 s8). Ours does nothing.
* The arrow under the **texture library's preview** opens its menu (0x4cb1d0): on a flat, a cube or a sphere, and with
  the texture's bumps. REBORN_LIB_NOPREVMENU: no menu.
* A **menu** takes the item the button is let go over, after a press on its arrow and a drag (all of them; real/tp1,
  tp2). REBORN_POPUP_CLICKONLY: only a click on it. While one is open in the Deep Texture Editor, what it was opened
  from stays lit and named (real/cm1 s9). REBORN_DTE_MENUHOVER: the editor follows the pointer.
* The texture preview's **cube** gives the points along the front edge to the right face where B, kept in single
  precision and rounded down (0x5b18ca), lost something (real/tp2 s19). REBORN_CUBE_TIES: all to the top.
* A click on a palette's title brings the emptied status text back (real/rp3 s9); one on the control palette, between its
  controls, does not (real/un11 s11).
* **After Select All, Replicate does nothing**, nor is it an undo step (real/rpb, rpe, rpj, rpk to rpn); the same objects
  picked with Shift are copied (real/rpf). REBORN_REPL_ALL: copied, as in the modern interface.
* A press on a **selected group's box** keeps the selection, as one on its surfaces does (real/un11 s13, dk3 s8).
  REBORN_PRESS_SURFACES: surfaces only. A click on what is selected brings the emptied status text back (real/dk1 s6).
* The **role keys** (P, N, I, O) take the undo step away: Ctrl+Z then changes nothing (real/ud1 s8, ud2 s10, s14).
  REBORN_ROLE_UNDO: the step before is taken back, and the role with it.
* A **role is saved** in word 0x110 of the object's record: 0x8 positive, 0x10 negative, 0x20 intersect (real/ud1, ud2).
  REBORN_NOFILEROLE: lost, as before.
* With **a whole group selected** the role is the group's own, not its members': its record has the bit, its box and
  the box's shadow are drawn dotted or dashed, the rest stays solid (real/rl2, rl5 s8). REBORN_ROLE_MEMBERS: all in it
  get it; REBORN_WIRE_GROUPSOLID: the box stays solid.
* The **corner triangles** of a group's box follow the roles as they are now: duck all Positive, then grouped, has them at
  once (real/rl5 s6). REBORN_GROUPTICKS_FILE: after Save and opening again.
* **Ungroup** takes the group out of the count in the status area too (real/un4 s13). REBORN_UNGROUP_COUNT: it stays counted.
* The **materials library's preview** shows the material on the shape, sky and ground its menu says (menu 0xc8, 0x501ff0,
  as in the Materials Lab; real/mm3 to mm5) and turns with a drag (0x5025f0): Ctrl for the distance, Space to slide, Alt and
  a click to put it back. How it was set stays for the next time (real/mm3 s30). REBORN_MATLIB_BALL: always the ball, no
  menu; REBORN_LIB_STILL: no turning; REBORN_LIB_LOOKNEW: the ball again each time.
* The **objects library's** has Normal View, Up Close and Render With Neutral Sky (menu 0xc9). They redraw the stage with the
  selection on it, so with nothing selected it is empty, also in place of a preset's picture (real/om2 s8).
  REBORN_OBJLIB_STILL: a picture only.
  While its preview is dragged the selection is drawn in red lines (real/pd2 s30). The **sky library's** preview does not
  answer to a drag on the screen (real/pd3).
* The original puts the pointer back where it was pressed after every step of such a drag (0x4f7fc0), so in recordings
  each step counts from there (real/pd1 s10 is 20 and then 30 pixels). Ours follows the pointer.
* **Alt** pressed during such a drag, in the labs too, puts the view back as it was (0x502706; real/pd5 s11).
* The **description** in a library stands with its highest letter, of all its lines, at the top (real/pd2 s22).
  REBORN_TEXT_FIRSTTOP: with the first line's.
* **Undo of UnGroup** does not bring the group back: only the status text returns, and the file is saved without it
  (real/un10 s6, un7 s5, un6 s7). REBORN_UNDO_UNGROUP: grouped again, as in the modern interface.
* UnGroup takes the group out of the file at once, so what is copied next has no group (real/un11 s9).
  REBORN_UNGROUP_LATE: with Save or the next Group. The keys of something that was linked to another object and goes
  into a group are in the group's frame (real/gsk1: Sphere 1's position 10.955, -2.020, 0.150).
* **Small objects** are no longer dropped: a placement is squashed flat only under a determinant of 1e-30.
  sulfurplanet's "Mesh 1", 2048 units wide and scaled by 0.00005 (1e-13), was missing: 12 objects where the original
  counts 13 (real/sg1 s2). REBORN_SMALL_GONE: under 1e-12, as before. All 88 scenes now import every placed record.
* A **file name** with one of `: * ? " < > |` in it is refused when saving, exporting or rendering to disk: under Windows
  "a:b" is a file on drive A, and what followed said "saved".
* The **Materials Lab's preview** keeps its shape, distance, turn, sky and ground for the next time too, also after Escape
  (real/mm7 s12); its library's are apart from it. REBORN_LAB_LOOKNEW: the selection each time.
* **Edit** on a mesh opens **Edit Mesh** (editpoly.dat; real/me0), on a torus **Edit Torus** (edittori.dat; real/to0);
  before, ours did nothing. REBORN_NOSHAPEED: nothing.
  * Edit Mesh: the bar beside the first ball is an angle, 0 to 180 degrees, 85 at first and kept while the program runs.
    Smooth and Unsmooth work at once on every selected mesh (0x49b850). Smooth gives every corner the average of its face's
    normal and those of the faces at that vertex within the angle of it (0x5be340), Unsmooth marks the faces flat
    (0x5bf110). "Solid When Boolean Rendering" is bit 0x2000000 of record word 0x110, written with OK.
  * Edit Torus: the number is the tube's radius in 256ths of a record unit, 1 to 512; the ring's radius makes up the sum, 4 as a
    torus is made (0x4ab2c0). Dragging the picture or the bead changes it by 1 a pixel; with Alt the ring stays as it is.
    The picture is 16 sections of 16 seen along the axis, in a field of 48 degrees from 5.596 away.
* A menu opened with the button held chooses the item the button is let go on. In recordings over the main window Wine
  leaves such a menu's picture standing, and the next click goes through it (real/om1 s10, mm2 s38): not taken over.
  * Undo after Edit Torus brings the radii back, but in the original the handles stay round the changed torus until something
    moves (real/to1 s20). Not taken over: ours has them round the torus.
  * With Auto-Key on, OK in Edit Torus sets keys on the two radii (tracks Tor_eMinorRad and Tor_eMajorRad, numbers 7 and 8;
    real/to4), and the torus changes shape between them. REBORN_TORUS_NOKEYS: none.
  * Escape closes Edit Torus, not Edit Mesh (real/me2 s18). The button beside the object has a white frame while its window is open.
* **Land** takes all that is selected out of the way first, then moves each thing, a group being one, from the middle of its
  box's bottom to the first surface, up when it is below the ground (0x4174a0). REBORN_LAND_ONEBYONE: each object down, also
  onto the others that are selected.
* The **menus' commands are grey** when they cannot be used, and their keys do nothing then (0x42b250; real/gm1): Cut, Copy,
  Clear, the material and matrix commands, Duplicate, Replicate, Multi-Replicate, Deselect All, Invert Selection, Attributes,
  Show As Box and As Lattice need something selected, Group two things, Ungroup a group, Revert a saved file that was changed,
  and Edit Object that all are of one kind that can be edited (lights of any kind count as one): with the whole duck
  selected Ctrl+E does nothing (real/ed1). REBORN_MENU_NOGREY: all can be chosen, as before.
* **Return** on the picture goes back to the wireframe and empties the status text (real/me3 s12). REBORN_RETURN_STAYS.
* **Create Path** with nothing selected makes a path of its own: four nodes up and down, 6 wide and 4 high, standing on the
  ground in the middle of the scene (0x41cb30, 0x57ceb0; real/gm2, matched to the pixel). REBORN_NODEFPATH: nothing, as before.

## Saving and grouping at the document's time (2026-12-24)

* **Everything is saved where it stands at the document's time.** On save the original writes every
  record (objects, groups, lights; the first offset too) at its tracks' pose for that time, not where
  the file had it (real/gq1, gq2). REBORN_SAVE_ATZERO: at 0 s the records stay as opened.
* **The first action wakes a document.** The objects go to their tracks' pose. That is no edit and
  makes no key; moving the time to 0 and saving leaves every key as it was. REBORN_WAKE_RECORDS.
* **Group order.** Members stand in the document's order, but what was selected first comes first
  (real/gq5, gq1). REBORN_GROUP_DOCORDER.
* **Group centre.** The middle of all the members' boxes; a plane counts five units each way
  (real/gq1). REBORN_GROUP_CENTRE_PLANE1.
* **Riding a path.** A thing taken off its path by grouping loses its Obj_ePathT track, stands where
  it was and gets no position key (real/gq5). REBORN_PATHT_STAYS.
* **What hangs on a member is no member.** Clicking heirspinner's Group 1 counts 2560 polygons, its
  ten spheres; the chains of spheres hanging on them stay grey and go along once (real/hx1). With
  Select All each of them is selected as well and the moves add up (real/hx2).
  REBORN_CHAIN_HANGING.
* **Copies of children.** Duplicating a parent and its child both selected makes a copy of the child
  by itself and another that came along with the parent. The second keeps the selected mark in its
  record and is drawn selected, but it is not in the selection and moves with its parent only
  (real/gq3, rp4). REBORN_COPY_GROUPDEEP, REBORN_COPY_NOMARK.
* **Replicate after Select All** does nothing (real/rpb), but the copies of a Select All can be
  replicated (real/rp4, rp7). REBORN_REPL_COPIESALL.
* **Groups in Mac files.** Many group records have no byte order tag at 0x114 (calypso, vlx,
  heirspinner). Copied as the template of a new group they are read in the order their matrix
  makes sense in. REBORN_TEMPLATE_TAGORDER: by the tag, which made no group at all there.
* **Ungrouping** puts the keys of groups that were inside where they stood, not only their records.
  REBORN_UNGROUP_FOLD.

## Copy, Cut, Paste, marks and linked things (2026-12-24)

* **Duplicate** copies each selected thing where it hangs, parents before children, in the document's
  order but with what was selected first in front. A group that hangs on something comes after it:
  calypso's Sphere 1 becomes Sphere 8 with Group 6 alone, then Group 9 is made beside that on
  Sphere 1 (real/hy1). REBORN_COPY_GROUPSFIRST, REBORN_COPY_OLDGROUP.
* **Copy and Cut** take the outermost selected things with everything below them. **Paste** puts them
  down once, the trees they were: the outermost things get new numbers, what hangs on them keeps its
  names, and all of it is selected (real/hy3, hy5, hi2). REBORN_PASTE_EACH.
* **New things** have their first keys at the document's time (`objkeys::made_at`), not at 0.
  REBORN_NEW_KEYSZERO.
* **The mark** is bit 0 of record word 0x10c. Selected things have it. Copies that came along with a
  parent keep it without being selected. A marked thing
  * is drawn in the selection's colour with 16 wire steps (real/hz2 s4, hk5 s4; REBORN_WIRE_MARKFULL),
  * shows its motion path (real/hk5; REBORN_MOTION_NOMARKS),
  * counts in the family swatch (real/hz2 s8; REBORN_FAMILY_NOMARKS),
  * is deselected by Invert Selection (real/hk5, hk6; REBORN_INVERT_MARKS),
  * is saved with the bit, lights and paths too (real/ld2, al8, gm2, hj3; REBORN_NOPATHMARK).

  Members of a selected or marked group never have it (real/hk3, gq1, hg5, hk6;
  REBORN_LIGHTMARK_MEMBERS, REBORN_COPY_MARKMEMBERS). Bit 0x20 of the same word is a working bit of
  the original's; it is not compared.
* **Motion paths of groups and paths.** Selected as such they show their own (real/hk3, hk5, hz2).
  REBORN_MOTION_NOGROUPS.
* **Groups with only lights in them** are groups like the others: they go into a group, are deleted
  and copied whole. Moved, the group gets the key and its lights keep theirs (real/hk3).
  REBORN_LIGHTGROUP_LOOSE, REBORN_LIGHTGROUP_KEYSMEMBERS.
* **Locked groups** are not ungrouped (real/hz5). REBORN_UNGROUP_LOCKED.
* **Riders.** What hangs on a path that was moved goes with it and gets no key (real/hz2).
  REBORN_PATH_KEYSRIDER.
* **Creating something** deselects lights, paths and the camera too, but leaves marks (real/hz2 s8).
  REBORN_NEW_KEEPSPATH.
* **The land arrow** goes by the box of what was selected first (0x5ef519). After Duplicate that is
  its copy until something is moved (real/hz2 s4, s6). REBORN_FIRST_STAYS.
  A group selected first goes by its whole box, among other things too (real/op_eteggs s8).
  REBORN_LAND_FIRSTMEMBER.
* **A camera that tracks something** shows it one step late in the wireframe while that is moved
  with the arrow keys. A move of something else, another view, a render and the saved file have it
  right (real/hk1, hk2, hk4). REBORN_TRACK_PROMPT.
* **The first action** moves the lights and the camera to where the document's time has them, besides
  the objects. The view shows the camera so with the redraw after, and the nano preview waits for the
  first edit (real/tq5, ld2). REBORN_WAKE_LIGHTSTAY, REBORN_WAKE_CAMSTAY.
* **Lights on a camera** go along when the file is read at another time (real/ld2).
  REBORN_CAMLIGHT_FRAMESTAY.
* **What tracks something** is saved by its own turn and size: a sphere's record holds half of what
  it measures. REBORN_STAND_WHOLE. A cube of a file is half a unit wide, a new one a whole unit.
  REBORN_BOX_CUBE1.
* **Saving twice gives the same bytes.** `br3write::Writer` keeps its blocks shared and its instances
  in a sorted map, so big scenes (storm, a few hundred objects) save in seconds and always alike.
* **Undo with a carried camera.** Statue's camera goes back with its path; the view shows it in its
  place but still aimed from where it had been carried, until the next redraw (real/iq1).
  REBORN_UNDO_CAMCARRIED.
* **The icon beside the view control** ("perspective toggle") goes from the camera to the director's
  view and back (real/iq2). In a side view it is not there, and a click on its place is one on the left
  half of the view control: the view before (real/ir1, ir2). REBORN_PERSPTOGGLE_DEAD.
* **Groups with lights, by the tools and keys.** A light in a selected group is stretched and turned
  with the whole group, not by itself (channelmarker's; real/is5). REBORN_GROUPTOOL_LIGHTOWN.
* **`=`** (0x571720) takes the turn away about the world's origin and then puts the middle on whole
  units, not about the thing's own place (real/is4, is8). REBORN_UNIT_TURNHERE. The original sets no
  key for it on animated things, unlike `*` and `/`; ours does, on purpose: the change would be gone
  with the next change of time.
* **The camera can track a group** (syncrovelo; real/is1). REBORN_TRACK_NOGROUP. Its lens line in the
  wireframe goes as far as what it tracks (0x530b0e), and it can't be aimed by that line (0x40f729).
  REBORN_TRACK_SHORTLENS.
* **Files that open in the Director's View** have their camera's links as well, and it is the camera
  that follows what it tracks, not the director (real/is1). REBORN_DIRECTOR_NOLINK,
  REBORN_DIRECTOR_FOLLOWS. The first action puts it where the document's time has it (wetdune2's, in a
  moving group; the save of real/gq4). REBORN_WAKE_DIRSTAY.
* **What a camera tracks cut or deleted**: it goes on looking where that was, and is saved so, also
  when its keys say otherwise (real/ja1, ja2, ja3). REBORN_CAMAIM_LOST. The trackball stays grey until
  the next change of view in the original; ours is free at once.
* **A copied group's box** stands where the document's time has it (syncrovelo's turning group
  duplicated at 13 s: real/is9). REBORN_COPYBOX_RECORD.
* **Edit Camera's trajectory and Align options** are in the camera's own record, in the word at 0x10c
  like an object's. They were neither written nor read. REBORN_CAMWORD_LOST, REBORN_CAMWORD_STD.
* **Page Up and Page Down** take the fine step with Alt like the arrow keys and do nothing with Control
  (real/is10). In the recordings is6 and is7, with key and modifier in one stroke, the modifier was
  lost for the page keys only.
* **Edit Torus's number boxes**: Ctrl+A selects nothing in the original; ours selects all, as any
  edit box today.
* **Side views have no ground fog either**, in the preview and in renders: animatecamera's sea from the
  top is (33, 66, 56), not the fog's (204, 213, 237) (real/op_animatecamera s2, s4: 0 pixels apart now).
  REBORN_ORTHO_FOG.
* **The preview after Animation Setup** is redrawn in ours when the time was stretched; the original
  leaves the old one until something is edited (real/wr1 s14, wr4 s12). On purpose.

* **Families are given to everything selected** (real/fd1 .. fd7, the saved records): lights, paths,
  the camera when it is selected, and a selected group with all that is in it, objects and lights,
  each getting the number at 0x1dc and the colour at 0x1e0. The dialog opens on the family the button
  column's swatch shows, the default one when several are selected. The camera's body is drawn in its
  family's colour. Ours before gave it to objects only (REBORN_FAMILY_OBJECTS). In the original the
  swatch keeps the old colour until the column is next rebuilt; ours shows the new one at once, on
  purpose.
* A selected group of nothing but lights is an item of its own: the status line reads its name
  ("Group 1", brycetitleart, real/fd1 s9; REBORN_INFO_LIGHTGROUP), its button column has A, the
  family, link, target, M, U and land, no E or G (REBORN_CHIC_LIGHTGROUP), and lights of a group saved
  selected open selected (REBORN_GROUPSEL_NOLIGHTS).
* Switching the view (keys, the menu, the view control, the view dots, Reset Views) counts as a first
  action in an opened document, after which everything stands where its keys have it at the time shown
  (REBORN_VIEW_NOWAKE).
* **The Darker sky's glow at night** is the sun's own second colour, not white. The original turns
  (1, l, s) into a colour with a routine that writes nothing for a hue of exactly 1 (0x5cbd60), so what
  was there stays (channelmarker's right view, real/vr_chm3 and op_channelmarker s4: 0 pixels apart).
  REBORN_DARKNIGHTWHITE.
* **Volumetric World** (Sky & Fog's Atmosphere page) lights the air in renders and previews; ours had the
  boxes but no effect. docs/re-notes/sky-flag-800000.md. REBORN_NOAIR.
* **Rainbow, Secondary Rainbow, Use Sun Color and the rainbow's limits** (Sky & Fog) are drawn: over the
  sky, over surfaces farther off than the bow, and in what water and mirrors show. Real duck with a bow
  (real/vb1, vb2, vb3): full renders 0 pixels apart. REBORN_NORAINBOW.
  In a side view the bow shows on surfaces but not on open sky: the original turns the haze off there with
  sky flag 0x400, which skips the sky's bow too (real/vfe). REBORN_SIDEBOW.
* **Lamps behind volumes**: a shadow ray that meets a volume object goes on past the lamp to whatever lies
  behind it, so a lamp standing in a halo over water leaves the air above it dark (dockworld4, real/vfd,
  va6: 0 to 5 levels apart). Lamps' own lit bodies do not count: shadow rays leave them out (0x5e74e7).
  REBORN_VOLLIGHTLIMIT.
* **The moon's phase, Earthshine, its tilt and softness** shape the night's moon (real/vb4: 1 pixel).
  REBORN_NOPHASE draws it full, as before.
* **Link Clouds to View** starts the clouds at the camera instead of the origin (real/vb5).
  REBORN_NOCLOUDLINK.
* **Cast Shadows and Receive Shadows** (the Materials Lab's option menu) can be switched off for a
  material. REBORN_ALLCAST, REBORN_ALLRECEIVE.
* **Distance Blur** weakens a bump with the distance. REBORN_NODISTBLUR.
* **Full Shading volumes** are lit point by point as surfaces are; ours drew them as solid objects.
  REBORN_NOFULLVOL.

* **Volume materials on any shape**: meshes, tori, terrains and the rest are filled by the original's own
  march, not our fitted one. Flat shapes and terrains without sides cannot be seen with such a material, as in
  the original (real/ve1, ve2: 0 and 68 pixels apart in the render). REBORN_OTHERVOL_FITTED.

## Wireframes in doubles, members by themselves (2026-12-25)

Found by comparing every shipped scene in every view with the original (real/op_*) and by reading the
line ends the original draws with gdb (topras.sh). Each switch named puts back what was before.

* **Line ends**: the wireframe is projected in doubles (REBORN_WIRE_SCREEN32), the lens numbers are
  rounded to 1e-5 of the film's scale (0x52e150; record 0x2dc: 5 for the view from above, 1 otherwise;
  REBORN_LENS_UNIT), and shadows and the camera's own view lines go the same way
  (REBORN_WIRE_SHADOW32, REBORN_WIRE_CAMRAYS32). Side views keep their cameras' doubles
  (REBORN_SIDECAM32) and a pan of any size (REBORN_SIDEPAN_SMALL). Pendulum, randomspheres and
  lighttut: ends equal or within 3e-5 pixels.
* **Infinite slabs** reach 1e7 units, so no ground shows under the horizon of a side view (REBORN_SLABEND).
* **Motion paths** are drawn stretch by stretch: the key's square, the arms, then the curve (0x56fd32;
  REBORN_MOTION_KEYSFIRST, REBORN_MOTION_ARMSLATE). A square stays a pixel inside the view
  (REBORN_MOTION_KEYSEDGE). A selected light has its path too (REBORN_MOTION_NOLIGHTS), a path's shadow is
  a darker shade of its colour (REBORN_MOTION_SHADOWTEAL), and a path in a group that moves stands where the
  group is at the document's time (REBORN_MOTION_RECGROUP).
* **Origin squares**: things selected with a whole group have none (REBORN_ORIGIN_MEMBERS).
* **The button column** holds as many rows as the document's height less 95 allows and is cut off at its
  lower edge (REBORN_CHIC_CLAMPMORE, REBORN_CHIC_SPILL); corners nearer than the cut count for its place
  (REBORN_CHIC_NEARCUT). E shows when all that is selected is of one kind that can be edited, not for a
  whole group (0x5f0db0; REBORN_EDIT_MESHES).
* **Members of groups selected by themselves**: a file can hold a member selected without its group
  (REBORN_FILESEL_WHOLE). It is moved, copied, deleted and coloured alone; a copy made beside it is taken
  into the group's box (0x54fe32). Tab stops at members marked with word 0x110 & 4 as at things of their
  own (REBORN_TAB_GROUPONLY); such a member keeps its colour while its group is selected (0x575ec0;
  REBORN_OWNWAY_RED) and does not count for the group's box (0x54fc6e; REBORN_GROUPBOX_ALL). A copy of the
  member by itself loses the mark, one in a copied group keeps it. A camera in a group counts by its body's
  points (REBORN_GROUPBOX_NOCAMERA).
* **Picking from inside a group's box**: its far side is what a click meets there, so a member before that
  is selected by itself (real/vi2; REBORN_PICK_INSIDEGROUP). From outside, a light of a group gives the
  group (REBORN_GROUPLIGHT_ALONE).
* **Object Attributes**: a group's Origin and Position are where its tracks have it at the document's time
  (REBORN_GROUPATTRS_RECORD). A thing without a name is given the next one of its kind when the dialog
  opens (0x48a59c, 0x41d9b0), and keeps it when the dialog is cancelled (real/vi3 s8; REBORN_ATTRS_NONAME).
* **Keys**: whether something changed is told against where its tracks have it, not its record
  (REBORN_KEYS_FROMRECORD). What is turned by something it tracks has its size told less finely, so a
  change of time and a save give it no key (storm's Cone 245; REBORN_KEYS_TRACKTIGHT).
* **Tracking**: what the camera follows is what it follows now, not when the file was opened
  (REBORN_TRACK_ASOPENED); undoing a move turns the camera back too (REBORN_UNDO_CAMTURNED).
* **Nano preview**: with Auto-Update off it waits for a click (REBORN_NANO_ALWAYS); it looks through the
  camera its menu names (REBORN_NANO_CURVIEW), Sky Only through one of its own (0x408a30;
  REBORN_NANO_SKYCAM); Wireframe is a mode of it (REBORN_NANO_NOWIRE).
* **Smaller things**: a dialog's typed box keeps its caret when a check is pressed
  (REBORN_FORM_CHECKLETGO); a torus under a selected group is drawn with half the lines
  (REBORN_TORUS_GROUPFULL); a light in a group is aligned with it only (REBORN_UNIT_LIGHTS); the status
  text over the Edit icon shows the counts (REBORN_TEDIT_ICONQUIET); cubes and a square spotlight's beam
  are filled by the original's own march (REBORN_CUBEVOL_FITTED).

Known and left: the first switch of wetdune2 from the director to the camera shows a dotted shadow of the
camera's frame in the original only, and not the second time; the camera frame's far edge at 45 degrees in
duck's director view is a last-digit tie.
