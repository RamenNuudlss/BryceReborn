# Axiom interface blitting (static RE of Axiom.dll, 1997-11-24 build)

Static analysis only, of workdata/ui/re/Axiom.dis (MS dumpbin disassembly; Axiom.dll exports
C++-mangled names, so most functions are named). Addresses are Axiom VAs (image base 0x10000000).
"Derived" = read from the disassembly at the address given. "Guess" = inferred, not verified.

## 1. Per-pixel blend primitives (CImVector, 32-bit 0xAARRGGBB)

All blend helpers use the same channel formula (derived, 0x100066C0, 0x10005A20, 0x100063D0,
0x10005940 `CImVector::BlendC`):

    out = (dst + (((src - dst) * a) >> 8)) & 0xff        per channel, a in 0..255

* The product is a signed 32-bit int shifted *logically*, but only the low byte of the
  sum is kept, so this equals `dst + floor((src - dst) * a / 256)` (floor toward minus infinity)
  modulo 256. No rounding, no +1 / a+1 correction.
* So a = 255 does NOT reproduce src in the plain variants: src 255 over dst 246 gives 254,
  src 249 gives 248, src 236 gives 236 (floor(-2550/256) = -10). This is measured fact (a).
* Variants (derived):
  * `Blend(K a, CImVector* src)` 0x100066C0 (alias `Blend_`): formula above with the *given* a,
    no special cases at all; result alpha byte = 0 (writes 0x00RRGGBB).
  * `Blend255(K a, src*)` 0x100069B0: a == 0 -> dst unchanged; a == 255 -> exact copy of the
    whole src word (alpha included); else formula, result alpha 0.
  * `Blend255_` 0x10005A20: a == 255 -> exact copy; else formula (a == 0 also goes through the
    formula, which leaves dst unchanged anyway), result alpha 0.
  * `Blend(src*)` 0x100063D0 / `Blend(K argb)` 0x10006480: a = src >> 24. a == 0 -> no-op,
    a == 255 -> exact copy, else formula; result alpha 0.
  * `BlendARGB(K a, src*)` 0x10005960: formula applied to all four channels, alpha included.
  * `BlendRGB255_` 0x10005AC0: a == 255 -> copy RGB, keep dst alpha; else formula on RGB, dst
    alpha kept.
  * `BlendC(a, s, d)` 0x10005940 = d + ((s - d) * a >> 8) (full 32-bit, used for scalars).

## 2. How an image element (CImElement, "imel") draws itself

`CImElement::Render` 0x1007EEB0 calls `CCoElement::Render` then `CImElement::ImRendering`
0x1007BAB0 (derived). ImRendering is called once per layer (arg 1 = layer number) and draws,
in this order, whichever parts live on that layer:

1. shadow (if layer == obj+0x1F0 and has-shadow 0x231, not tiled): `ApplyCompressedShadowIVs`.
2. glow (if layer == obj+0x228 and has-glow 0x233, not tiled): `ApplyCompressedGlowIVs` with glow
   colour = obj+0x11C (use-fill-colour 0x235) or obj+0x224; if glow-auto 0x236 and State0 == 1
   the colour is first scaled by 0x80 (`CImVector::Scale_`, i.e. halved).
3. the image itself (if layer == ImLayer obj+0x1B8).

### Element opacity -> integer weight K (derived, 0x1007BAD5)

    K = (int)(opacity * 256.0 + 0.5)        opacity = float at obj+0x22C (ImOpacity 0x1000F320)
                                            constants 0x1009D228 = -256.0, 0x1009D208 = 0.5
    K == 0 -> nothing is drawn at all.

So opacity 1.0 gives K = 256 (not 255).

### Which blitter (derived, 0x1007C1B7..0x1007C2BF)

Flags: RendReverse obj+0x23E, AutoTile 0x23A, UseAlpha 0x237, AutoTint 0x23B; tint colour
= obj+0x11C (the element's fill colour). Image = obj+0x1A4 (the prepared rendering image,
offset by AbsoluteLorg), destination = the canvas offscreen.

| RendReverse | AutoTile | UseAlpha | AutoTint | call |
|---|---|---|---|---|
| 1 | - | - | - | `CopyIVs` from the destination INTO the element's image (grabs the background; nothing drawn) |
| 0 | 1 | a | t | `BlendTiledIVs(K, im, t ? &tint : NULL, a)` 0x10068F50 |
| 0 | 0 | 1 | 1 | `BlendTintedScaledAlphaIVs(K, im, tint)` 0x10068A20 |
| 0 | 0 | 1 | 0 | `BlendScaledAlphaIVs(K, im)` 0x10067DA0 |
| 0 | 0 | 0 | 1 | `BlendTintedIVs(K, im, tint)` 0x100684D0 |
| 0 | 0 | 0 | 0 | `BlendIVs(K, im)` 0x100671E0 |

### BlendIVs(K, src) 0x100671E0 -- UseAlpha off (derived)

* K == 0: no-op. K == 256: `CopyIVs` (exact copy of all 32 bits, per-pixel alpha ignored).
* else, per pixel, RGB only: `d + ((s - d) * K >> 8)` (same floor formula), result alpha 0.
* The source alpha plane is never read. This is why "camera XZ enabled" (whose alpha is a
  near-inverted mask) comes out as a plain copy: its imel has UseAlpha = 0 (guess for that
  element; the rule itself is derived).

### BlendScaledAlphaIVs(K, src) 0x10067DA0 -- UseAlpha on (derived)

Per pixel: `a = (srcA * K) >> 8` (so with K = 256, a = srcA exactly; no 255 -> 256 remap).
Each clipped row is split in two parts:

* The first `4 * ceil((w - 4) / 4)` pixels (none when w <= 4), w = clipped row width, go
  through a 4-pixel helper at 0x10068060 that works on packed lanes (mask 0x00FF00FF for R/B,
  0xFF00FF00 for A/G). Per channel it computes `d + floor((s - d) * a / 256)` with NO special
  case for a = 0 or a = 255 (a = 0 leaves d). Alpha is blended like a colour channel. The
  packed SWAR arithmetic can let the low lane's borrow leak into the high lane (R from B, A
  from G), which changes R by -1 only when (sR - dR) * a is an exact multiple of 256 and
  sB < dB; ignore unless matching bit-exactly.
* The remaining 1..4 pixels of the row go through `Blend255_` 0x10005A20: a == 0 skipped,
  a == 255 exact copy, else the same formula with result alpha 0.

This explains measured fact (a): src 255, a 255 over 246 -> 246 + floor(9*255/256) = 254;
249 -> 248; 236 -> 246 + floor(-2550/256) = 236. Pixels in the last 1..4 columns of the
element's clipped row would instead be exact copies at a = 255.
Fact (b) (plopup arrows ~15 %): consistent with opacity ~0.15 -> K = 38, a = (255*38)>>8 = 37,
183 + floor((50-183)*37/256) = 163. Where the 0.15 comes from: see section 3.

### imel record (0xD4 = 212 bytes; big-endian 32-bit fields) -- derived from CImElement::SetupFromRes 0x1007EFE0 and its byte-flip proc 0x1007FDB0

The byte-flip proc swaps 32-bit words at 0x18, 0x3C, 0x60, 0x64, 0x88..0xC8 (every 4), 0xD0;
0xCC..0xCF are bytes. First 8 bytes are compared against two 4-byte tags (header).

| off | type | meaning (object field) |
|---|---|---|
| 0x18 | i32 | image resource id (used when flags bit1 = 0) |
| 0x1C | char[32] | image resource name (flags bit1 = 1) |
| 0x3C | i32 | ixim resource id |
| 0x40 | char[32] | ixim resource name |
| 0x60 | u32 | ixim parameter (passed to CIxImage ctor, K) |
| 0x64 | i32 | PdProc id (setup procedure, bits 20..22) |
| 0x88 | 2 x i32 | logical origin (obj+0x1A8) |
| 0x90 | 2 x f32 | logical origin map |
| 0x98 | u32 | image layer (obj+0x1B8) |
| 0x9C..0xA8 | 3 x i32 + f32 | shadow data (offset x, y, ?, float) |
| 0xAC | u32 | shadow layer (obj+0x1F0) |
| 0xB0..0xBC | 3 x i32 + f32 | glow data |
| 0xC0 | u32 ARGB | glow colour (obj+0x224) |
| 0xC4 | u32 | glow layer (obj+0x228) |
| 0xC8 | f32 | OPACITY, clamped to [0, 1] (obj+0x22C) |
| 0xCF | u8 | opacity-test (hit test through alpha) (obj+0x230) |
| 0xD0 | u32 | flags, below |

imel flags (0xD0): bit0 has image (SetImage); bit1 image by name; bit2, bit3 SetImage options;
bit4 image named after the element; bit5 auto-destroy; bit6 has shadow; bit7 shadow on
physical; **bit8 UseAlpha**; bit9/bit10 resize element around image; bit11..13 ixim present /
by name / variant; bit14 take the image from the ixim; bit15 create a blank image of the
element size filled with a colour (SetIVs); **bit16 AutoTile**; **bit17 AutoTint**; bit18 fitH;
bit19 fitV; bit20..22 PdProc; bit23 has glow; bit24 glow on physical; bit25 glow uses fill
colour; bit26 glow auto. No RendReverse bit in the record (set only by API).

Data check (createpalette / controlpalette, via workdata/ui/re/dump.py):
* "create/edit/sky&fog plopup": opacity = 0.15, flags 0x327 (UseAlpha) -> K = 38 -> explains (b).
* "camera XZ control": flags 0x7800 (no UseAlpha) -> BlendIVs with K = 256 -> plain copy (c).
* "camera YZ/XY control": flags 0x7900 (UseAlpha) -> BlendScaledAlphaIVs, K = 256.

## 3. Draw order

Derived from `CHoElement::RenderRasterizeRange` 0x10051D30, `CElement::RenderAnalysis`
0x1004B9B0, `CExSystem::SortByPriority` 0x10092CA0, `PrioritySortP` 0x10092C90,
`CElRegistry::ConstructFromRes` 0x1004E470, `CExSystem::Register` 0x10092DB0.

1. RenderAnalysis builds a flat rendering list (CRendEntry, 0x1C bytes: element, rect, origin)
   by walking the tree. For an element with descendants it first sorts the descendant table
   by priority (only when a dirty flag at system+0xBC is set; MSVCRT `qsort`, comparator =
   a.priority - b.priority, ascending). Then:
   * descendants whose priority < the element's own priority (obj+0x88) are recursed first,
   * then the element itself is appended,
   * then the remaining descendants, in sorted order.
   A descendant is skipped when it is not Visible (obj+0x10C), when its Wanted mask (obj+0xF0)
   lacks bit 16 (0x10000 = "wants render"), or when its rect (plus PhDelta margins at
   obj+0xD0/0xD8) misses the update area.
2. RenderRasterizeRange then loops `for layer in 0..layers` (CHoElement+0x180) and, inside,
   over the rendering list in order, calling each element's `Render(layer, image)` (vtable
   +0xB8). So everything on layer 0 is drawn first (list order), then layer 1, etc. Image
   elements draw the parts whose layer number matches (shadow / glow / image layers, imel
   0xAC / 0xC4 / 0x98).
3. Finally `RenderBlitEntries` 0x10051A80 copies the finished offscreen to the window
   (`CImage::Blit` to an HDC, or `CopyIVs` into a parent image). No blending at that stage.

Priority source: the eset record ("element set", children of an element). Layout (derived
from 0x1004E6C6 and data): 0x00 tag "eset0100", 0x48 u32 count, entries of 80 bytes from
0x4C: +0x00 class tag ("imel", "elem", "txel" ...), +0x10 i32 resource id, +0x14 char[32]
name, +0x34 i32 PRIORITY (-> AddDescendent -> Register arg 2 = sort key at entry+8),
+0x38 i32 user data, +0x3C bit0 flag. Control palette example: background 0; camera XZ 1;
camera YZ / XY 2; nano preview 2; render buttons 2; view options menu 16; multiplex text
container 256. This is why XZ is drawn first and YZ/XY over it (fact c).
Ties: equal priorities are ordered by whatever MSVCRT qsort does (not stable; guess: the
classic CRT algorithm, insertion-free "shortsort" selection of the max for <= 8 items,
median-swap quicksort above). Safer to keep eset order for ties and check against
screenshots.

## 4. elem record (472 bytes) -- derived from CElement::SetupFromRes 0x1004C530

| off | meaning |
|---|---|
| 0x18 / 0x38 / 0x58 | three names (0x58 = group name, e.g. "control palette") |
| 0x88 / 0x8C | descendant eset id / name (kind bits 4..6, 15) |
| 0x110 | ixtx id for the element text (0x1D0 flags) |
| 0x114 / 0x118 | link symbol table id / name (kind bits 16..18) |
| 0x138 / 0x13C | PdProc (setup procedure) id / name (kind bits 26..28) |
| 0x15C / 0x160 | positioner ("posi") id / name (kind bits 19..21) |
| 0x180 | rect, 4 x i32 (top, left, bottom, right) -> SetLocation |
| 0x190 | positioning options (obj+0xAC), see below |
| 0x194 | positioning, 2 x f32 (obj+0xB0) |
| 0x19C | scaling, 2 x f32 (obj+0xB8) |
| 0x1A4 | origin, 2 x i32; 0x1AC origin map, 2 x f32 |
| 0x1B4 / 0x1BC | PhDelta upper / lower (2 x i32 each): extra margins for hit/render |
| 0x1C4 | priority (obj+0x88) |
| 0x1C8..0x1CB | State0..State3 (signed bytes; State0 = current state index used by ixim/glow) |
| 0x1CC | Wanted message mask (obj+0xF0). bit16 (0x10000) = wants Render; without it the element is never drawn. Low bits = other messages (pointer/button/key ...) |
| 0x1D0 | text flags: bit0 has text (ixtx), bit1 by name, bit2 local |
| 0x1D4 | "kind" = option bits, below |

kind (0x1D4) bits: bit0 Visible (Show at end of setup); bit1 Active; bit2 Blitter (obj+0x10E);
bit3 BlitterOpt (0x10F); bit4 has descendants (bit5/6/15 = how the eset is named);
bit7 HitOnButton; bit8 HitOnKey; bit9 HitOnCustom; bit10 InvisibleBeats; bit11
ResizeAroundDescendants with params bit12, bit13, bit14, !bit22, bit23; bit16..18 link table;
bit19..21 positioner; bit24 PhysicalHits; bit25 HitOnPointer; bit26..28 PdProc; bit29
ContainerMode. Decoding the seen values: 0x7 visible+active+blitter; 0xf +opt;
0x77 / 0x7f + has descendants; 0x100e / 0x100f / 0x140e / 0x140f HIDDEN (bit0 = 0) or visible,
bit12 (no effect without bit11 in CElement), 0x140x InvisibleBeats; 0x180f resize around
descendants; 0x307f, 0x107f descendants + bits 12/13; 0x2000107e/f ContainerMode.
Hidden elements (bit0 = 0, e.g. 0x100e, 0x140e, 0x2000107e) are not drawn until shown by code.

Positioning options (0x190), applied in `CElement::EvaluateLocation` 0x10043140 against the
parent rect P (W = P.right-P.left, H = P.bottom-P.top), ftol = truncation:
* 0x01 width = scale.x * W; 0x02 height = scale.y * H.
* 0x04 left = P.left + pos.x * W; with 0x10 also minus pos.x * own width (anchor fraction).
* 0x08 top = P.top + pos.y * H; with 0x20 also minus pos.y * own height.
* 0x40 keep height, top = P.top... (pin edges): 0x40 top, 0x80 left, 0x100 bottom, 0x200 right.
* 0x400 centre horizontally, 0x800 centre vertically ((W - w)/2, integer, toward zero).
* 0x1000 / 0x2000 position by pos.x / pos.y relative to the element's own original rect.
With no positioner and options 0 the rect is used as stored.

Note on a = 255 in the packed path: d + floor((s - d) * 255 / 256) equals s exactly whenever
s <= d (floor rounds the negative toward s), and s - 1 whenever s > d. So dark art over a
light background looks "exact" at alpha 255 (fact c), light art over a darker background
loses one level (fact a).

## 5. Other record classes

* **coel** (CCoElement, "colour element"; base of imel/txel) -- derived from
  CCoElement::SetupFromRes 0x10041A30 and CoRendering 0x10040410: 0x18 fill colour ARGB
  (obj+0x11C; also the tint colour used by imel AutoTint), 0x68 fill layer (obj+0x120),
  0x6C..0x78 shadow data, 0x7C shadow layer, 0x90 glow colour, 0x98 f32 opacity [0,1]
  (obj+0x194, K = round(op*256) as for imel), 0x9C flags: bit0 solid fill (obj+0x198), bit1
  has shadow, bit2 shadow/glow deltas, bit10..12 glow options, bit3..6 ixco (indexed colour)
  resource. A solid-fill coel draws `CImage::BlendIVs(K, colour)` 0x10066760 over its rect on
  its fill layer, BEFORE the imel image (CImElement::Render calls CCoElement::Render first).
  Only elements that have a coel record get these; none in control/create palettes.
* **ixim** (indexed images): "ixim0100", then 40-byte entries from 0x18: i32 id, char[32]
  image name, u32 flags (3). Entry k = image for state k (normal/enabled, hilited, selected).
* **ixtx** (indexed text): "ixtx0100", then from 0x18 strings stored as u16 BE length,
  bytes, NUL, padded to an even offset ("25Control" / "12Nano Preview"): the help text shown
  in the control palette's multiplex text area. Not drawn by the element itself: Bryce
  3D.exe 0x4062F0 takes atoi of the two-digit prefix as the font size (> 23 -> 22; all -> 9
  when [this+0x1C] < 460), writes it into each txel's style matrix, and sets the rects
  (Mac order top, left, bottom, right at obj+0x9C) from the "smpte" txel (global 0x634F28):
  bottom line smpte.top - size - 6 .. smpte.top - 4 with opts 0x400; top line bottom =
  bottom line's top + 2, top = that - size - 1, opts 0x440. With no second line the bottom
  txel is hidden and the top one gets opts 0x500, moved up by smpte's height + 4.
* **txel** (CTxElement, 268 bytes): 0x18 the string (e.g. "00:00:00.00" for "smpte"), 0x88
  fost name ("smpte fost"); remaining fields (0xD8.. layers, logical origin, opacity 1.0 at
  0xE4/0x104) parallel imel (guess from data).
* **fost** (CFoStyle, 104 bytes) -- derived from CFoStyle::SetupFromRes 0x1008B4F0:
  0x18 font id, 0x1C char[32] font name (OutlineFont resource), 0x3C 2x2 f32 matrix
  (transform; diagonal = pixel size of the em), 0x4C colour ARGB (obj+0x14), 0x50 2 x f32
  justification, 0x58 f32 spacing, 0x5C f32 leading, 0x60 u32 ?, 0x64 flags: bit0 outline,
  bit1 "alpha" (obj+0x2C), bit2 has font, bit3 font by name, bit4 font named after style,
  bit5 ignore descender.
* **OutlineFont** (system.dat: "helvetica", "helvetica bold"): Axiom's own vector font.
  Meta "outf0100", u32 numPoints, u32 numGlyphs, 4 x f32 bounds (em units). Data
  (big-endian): 256-byte char->glyph map, u32 loca[numGlyphs] (first point of each glyph),
  f32 advance[numGlyphs], u8 flags[numPoints], 2 x f32 points[numPoints] (em units). Sizes
  check: 256 + 260*8 + 7056*9 = 65840 for "helvetica". Flags (derived from RasterizeGlyph
  0x10089020): bit0 on-curve, bit1/bit2 contour markers; implied midpoints 0.5*(a+b) between
  off-curve points, i.e. TrueType-style quadratic contours (AddLine / AddQuad).
* **canv** (68 bytes): 0x20 height, 0x24 width, 0x3C colour (0xff6a6a6a for the create
  palette) applied through a canvas virtual when 0x40 bit0 is set (likely the background
  colour -- guess). **imca**: canvas background image name at 0x1C ("create palette
  background"). **hoca**: holder canvas (layers etc., not decoded).

## 6. Text

* Palette text is NOT drawn with GDI. Axiom imports CreateFontA but only uses it in
  `CConsole::DoPaint` 0x10062960 (debug console: height -10, weight 400). Palette text goes
  CTxElement::Render 0x1005C060 -> TxRendering 0x100596D0 -> CFoStyle::Draw 0x1008B4C0 ->
  COutlineFont::Draw 0x10089F70 -> RasterizeGlyph 0x10089020 (anti-aliased scan conversion
  of the quadratic outlines into an 8-bit mask) -> BlastColor 0x10087330.
* TxRendering temporarily replaces the style colour's alpha byte with
  `(int)(TxOpacity * 255 + 0.5)` (constants 0x1009C798 = -255.0, 0x1009C768 = 0.5), draws,
  then restores it.
* BlastColor per pixel (derived): mask byte m (255 = no ink, 0 = full ink); m == 255 skipped;
  w = ((65535 - 258*m) * (A + 1)) >> 8; each of R, G, B: d + ((c - d) * w >> 16) (arithmetic
  shift = floor); destination alpha kept.
* The control palette time readout is txel "smpte" (in the eset "multiplex text container",
  priority 256): text "00:00:00.00", fost "smpte fost" = font "helvetica bold", matrix 12 x 12
  (12 px em), colour 0xff676767 (103 grey; measured ~104), flags 0x2c (font by name, ignore
  descender). "SIGGRAPH smpte fost" is a 9 px variant. Multiplex texts: 25 px (top) and
  12 px (bottom), same font and colour.

## 7. Still uncertain / not done

* Exact coverage computation in the outline rasterizer (ScanAGlyphH/V 0x100863F0/0x10086800,
  MultAGlyphH/V 0x100866E0/0x10086A60, AddLine 0x10086E30, AddQuad 0x10087050): only the
  pipeline is known, not the sampling. A generic area-coverage rasterizer at the fost size
  should be close but not bit-exact.
* MSVCRT qsort tie order for equal eset priorities: done (ui.rs msvc_qsort, docs/ui.md "thelight's x = 891 column").
* BlendTintedIVs / BlendTintedScaledAlphaIVs / BlendTiledIVs arithmetic (not read; no
  palette element seen with AutoTint or AutoTile set in the two palettes checked).
* How State0 selects the ixim entry and when the exe changes opacity/state on hover.
* elem kind bits 12/13 without bit 11; txel layout beyond 0x18/0x88.

## 8. Sky & Fog palette widgets (Bryce 3D.exe; port: crates/reborn-core/src/skywidgets.rs)

Two elements of Data/skyfogpalette.dat are drawn by the exe into the element's own image (no
alpha: written words are 0x00RRGGBB), then blitted like any imel. Inputs come from globals the
palette loader 0x449380 fills from the scene (memory sky = [[0x635018]+0x76c], the sun = the
object whose type is 'sunl'). Memory sky offsets = record offsets + 88 after the flag word
(+0x160 = record 268 + 84; +0x168 = 272, +0x1a0 = 328, +0x1a8 = 336); memory sun = record + 2084
(+0xb68 = 836, +0xb80 = 860). Derived; all checked against the two captures below.

Globals (f64 maths, ftol = truncation, 0x61fba0):

| global | value | where |
|---|---|---|
| 0x635188 | ftol(0.5 - ((level*1024 - 5000) * 6.25e-6) * -100), level = sky +0x168 | 0x4496da |
| 0x635194 | ftol(0.5 - (amp * 0.2) * -500), amp = sky +0x1a0 | 0x449738 |
| 0x635190 | ftol(0.5 - (freq * 0.5) * -200), freq = sky +0x1a8 | 0x44975c |
| 0x6351a0/a8/b0 | sun +0xb80/b88/b90 (f64 sun vector) | 0x449c5e |
| 0x6351dc | packed ftol(c*255) bytes of sun +0xb68 (f32 colour), R<<16 G<<8 B | 0x449ca4 |

(0x447230 reloads the same globals from a 0xd8-byte "sky memory" slot.)

### "cloud freq & amp" (left 326, top 28, 76 x 43) -- 0x447EF0

* Element image rect via `CiRect(0, 0, img+0xb4, img+0xac)` = Mac (top, left, bottom, right).
  `half = ((right-left)/2)*2`, image `CImCreation(spool, 2w, 2h)` filled with
  `SetIVs(0x00004e58)` (teal 0,78,88). Colours: light `Set(0,0xae,0x73,0x5a)`, dark
  `Set(0,0x57,0x39,0x25)` (CImVector::Set(a,r,g,b) packs a<<24|r<<16|g<<8|b, Axiom 0x10005F60).
* For x = -half..=half, column = x + half (clamped to 2w-1 = navigator +0x20):
  `0x5a8170(x/half * (freq*0.005)*2, h188*0.01*160000 - (-30000), 107.0, T)`, T = sky+0x5a8
  (+0x1d0) = the high cloud texture's evaluator; v = T+0x3a0.
  `y = clamp(((2v - 1) * (amp*0.002)*5 - (-1)) * 0.5, 0, 1)`, row = ftol(2h - y*2h) clamped to
  2h-1 (navigator +0x24). If row != 0 the pixel at row-1 is dark; rows row..2h-1 are light.
* `elemImage->Resample(&big, filter 0)` (Axiom 0x10064750): smaller destination -> 0x10076F40;
  exact 2:1 in both axes -> 0x10076BD0 = point sampling of the even pixels, out(x,y) = big(2x,2y).
* Measured: earth (st-tab-sky.png, ints 20 / 25 / 100) 0 differing pixels. oldcanyon (s1.png,
  ints 44 / 10 / -196): 27.6 % of pixels differ. Its high cloud texture has a frequency matrix
  ~1e4 (comp 0 noise 6, 8 octaves, turbulence 14), so the evaluated point is ~1e9 lattice units
  out; the port's evaluator returns |v| ~ 1e57 there (every column saturates, as in the capture:
  all 76 columns are full or empty), but the sign pattern is chaotic and only 55/76 columns
  agree. Running Bryce's own evaluator (tools/re/texemu.py loading) gives smooth 0.3..0.7 values
  that match neither, so the in-memory texture differs from what that loader builds. Not solved.

### "sun light control" (left 413, top 11, 60 x 60) -- 0x4484F0 / 0x4485F0 / 0x4488D0

Object words (this = the control): 0x110 w, 0x114 h, 0x120 R = w>>1, 0x124 step = 0x40000/R,
0x12c th = ((R-2)<<20)/R, 0x128 k = 0x40000/(0x100000-th), 0x138 sqrt table
S[i] = isqrt(0xffdc0 - (i<<10)), i < 1024 (Axiom CMath::isqrt_ 0x1003A1D0 = floor sqrt),
0x134 K = (0x600 - S[1024 - (((0x400-(R>>10))^2>>10)^2>>10)]) << 6 (= (0x600-S[0])<<6 for R < 1024).

Ramps (0x4485F0): colour c = 0x6351dc with each byte clamped to 0x20..0xe8; for i < 256,
f = ftol(i * 0.6666666666666666): A[i] (this+0x1138) = (f*c >> 8) per channel,
B[i] (this+0x1584) = (f*0x40 >> 8) grey. A[256+k] (k < 16) = A[255] + ((255-A[255])*(k*256/16) >> 8)
per channel; B[244+k] (k < 12) = B[255] + ((255-B[255])*(k*256/12) >> 8) (B[255] re-read each
step, overwritten last). B[256..270] (this+0x1984..) are never written; not reached in practice.

Draw (0x4488D0), all integer except the light set-up:
* ix = ftol(vx*100), iz = ftol(vz*100) (0x448260); ax = ftol(ix*(R-8) * 0.01f), az likewise
  (0x622510 is an f32); lx = ftol((ax<<10)/R), lz = ftol((az<<10)/R) (x87 divide);
  if lx²+lz² > 0xffdc0: q = isqrt(.), lx = lx*1000/q, lz = lz*1000/q (idiv).
  e = 0xffdc0 - lz² - lx², s = isqrt(e), rx = s*lx >> 9, rz = s*lz >> 9,
  D = (e >> 9) - 0x400, negated when vy < 0.
* For j = R-1 down to 0 (m = R-j, Y = j*step >> 8, c = rz*Y, d = rx*Y) and i = 0..=j
  (X = i*step >> 8, r2 = X²+Y², stop when r2 > 0x100000):
  Z = S[r2 >> 10]*D + K; value v -> v < 0 ? B[min(-v >> 12, 270)] : A[min(v >> 12, 270)].
  Eight writes, in this order: (R-1-i, m-1) Z-a+c; (R-1+i, m-1) Z+a+c; (R-1-i, m-1+2j) Z-a-c;
  (R-1+i, m-1+2j) Z+a-c; (m-1, R-1-i) Z+b-d; (m-1, R-1+i) Z-b-d; (m-1+2j, R-1-i) Z+b+d;
  (m-1+2j, R-1+i) Z-b+d, with a = rx*X, b = rz*X (pointer arithmetic, pitch = w).
  If r2 > th, the same eight pixels (in the order L, R, (m-1,R-1-i), (m-1+2j,R-1-i), (m-1,R-1+i),
  (m-1+2j,R-1+i), b-row L, b-row R) are darkened by s = (r2-th)*k >> 10: each channel
  ch + low byte of ((-(ch*s)) >>> 8), i.e. ch - ceil(ch*s/256). Coinciding pixels (i = 0) are
  written twice / darkened twice. Pixels outside the ball are not touched.
* Verified: a Unicorn run of the three routines (Python stubs for CImNavigator: +8 base, +0x10
  pitch in pixels, +0x14 pitch in bytes, +0x18/+0x1c size, +0x20/+0x24 max x/y) equals both
  captures exactly (oldcanyon and earth: 2825 written pixels, 0 different), and the port equals
  the emulator word for word on 30 vectors / colours / widths (8..61).

## 9. Materials Lab tray thumbnails (Bryce 3D.exe; port: crates/reborn-core/src/labthumbs.rs)

Each tray's three 44 x 44 images (colour, value, bump) are drawn by 0x5b0b30 (thiscall,
`ret 0x14`; args colour image, value image, bump image, row, step; `this`+0x1d0 = T, the texture
evaluator block). Derived, then checked against a capture (below).

* Caller 0x4b32bc..0x4b32ef loops rows with a step from a helper: a coarse pass (step > 1,
  0x5b0c59..0x5b0f01: one sample fills a 4 x 4 block, rows copied by the import 0x63cba0 (dst, src, n; memcpy-like, guess), bump
  constants -256 / 64 and black when no bump) and the final step-1 pass (0x5b0f06..0x5b105b),
  one sample per pixel. Only the final pass is modelled.
* Set-up 0x5b0b39..0x5b0be0: T+4 (output word) |= 2, so the evaluator always yields a colour;
  component bump words T+0x54/0x164/0x274 and T+0x420 rewritten from the flags' bit 4 (restored
  at 0x5b1072..0x5b10a6; bit 2 of T+4 is not). N = width of the colour image (fild at 0x5b0b74).
* Row: v = 1 - row / N (0x62b6d8 = 1.0) -> global 0x637500 (`Globals::g500`).
* Pixel: u = col / N; 0x637358 = |u| (`g358`), 0x637388 = 1 - |u| (`g388`);
  0x5a8170(u * 0.2, v * 0.2, 0.0, T) (0x62b728 = 0.2). The texture mapping (scale, offset,
  rotation; renderer 0x55f440) is NOT applied.
* Colour (0x5b0fef): T+0x380 written as is (0x00RRGGBB); 0x7f7f7f if T+4 bit 1 clear (never,
  after the set-up). No dithering.
* Value (0x5b100f): ftol(T+0x3a0 * 254.0) & 0xff (0x62b818; no clamp, low byte kept).
* Bump (0x5b0f7e): if any used component has flag bit 4, with n = T+0x388/0x390/0x398:
  e = clamp(ftol(128 - (n.x - (n.y * -8 + n.z * -5)) * -64), 0, 255) (0x62bc40, 0x62b740,
  0x62b980, 0x62bc30), grey = 255 - e; else 0x7f7f7f. ftol = truncation (0x61fba0).
* Measured (crates/reborn-core/examples/labthumbs.rs; oldcanyon "WAVE60", capture
  %TEMP%/ui/real/ocmat/s2.png, thumbnails at screen (795, 337), (843, 337), (892, 337)): value
  and bump 100 % identical; colour mean abs diff 0.05, 0 % off by > 16, 87.5 % identical (the
  rest are +1 in one channel: rounding inside btexture's colour maps / colour blend, not the
  thumbnail code). 11 of the scene's 12 "WAVE60" copies give these numbers; one (record
  0x46c4c70) has different parameters and is not the one shown.
