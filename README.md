<div align="center">

<img src="docs/images/hero.jpg" alt="An island coastline with snow-capped mountains and clouds, rendered by Bryce Reborn" width="100%">

# Bryce Reborn

**A from-scratch reimplementation of Bryce 3D (MetaCreations, 1997) for today's Windows, written in Rust.**

It opens original `.br3` scenes and renders them the way Bryce does: 99.6 % of the pixels are identical.

### [⬇ Download for Windows](https://github.com/RamenNuudlss/BryceReborn/releases/latest)

<sub>64-bit Windows 10 or later. You need your own copy of Bryce 3D.</sub>

![Scenes matched](https://img.shields.io/badge/scenes_matched-54%2F54-2ea44f)
![Pixels within 1 level](https://img.shields.io/badge/pixels_within_1_level-99.97%25-2ea44f)
![Pixels identical](https://img.shields.io/badge/pixels_identical-99.6%25-2ea44f)
![Rust 2024](https://img.shields.io/badge/rust-2024_edition-b7410e?logo=rust)
![Platform](https://img.shields.io/badge/platform-Windows-0078d4)
[![Build](https://github.com/RamenNuudlss/BryceReborn/actions/workflows/build.yml/badge.svg)](https://github.com/RamenNuudlss/BryceReborn/actions/workflows/build.yml)
[![Licence](https://img.shields.io/badge/licence-all_rights_reserved-lightgrey)](LICENSE)

[Install](#install) · [Gallery](#gallery) · [How close is it?](#how-close-is-it) · [Build it yourself](#build-it-yourself) · [How it was made](#how-it-was-made) · [Fidelity table](docs/FIDELITY.md) · [File format notes](docs/br3-format.md) · [Changelog](CHANGELOG.md) · [Licence](#licence)

<sub>Every picture on this page is a real render by Bryce Reborn's own raytracer, from the sample and tutorial scenes that shipped with Bryce 3D.</sub>

</div>

---

## What this is

Bryce 3D was the landscape renderer of the late '90s: fractal terrains, procedural skies, glass spheres over glowing water. It only runs on old Windows and classic Mac OS today.

Bryce Reborn brings it back as a native program for modern Windows:

- **A renderer that matches the original.** All 54 calibration scenes come out of Bryce Reborn with 99.97 % of pixels within one colour level of Bryce's own render, and 99.6 % identical.
- **The original file format.** It reads and writes `.br3` scenes, and the real Bryce opens what Bryce Reborn saves. An unedited scene saves back byte for byte.
- **The original workspace.** Palettes, menus, Materials Lab, Terrain Editor, Sky & Fog, Light Lab and the Time Room are all there. They are drawn with the interface art from *your own* Bryce install.

> [!NOTE]
> Bryce Reborn is an unofficial fan project. Bryce is a trademark of Daz 3D; the name is used only to say which program this recreates. This project is not affiliated with or endorsed by Daz 3D.

## Install

You need 64-bit Windows 10 or later and your own copy of Bryce 3D. None of Bryce's files are in the download.

1. Download `BryceReborn-0.1.0-windows-x64.zip` from the [latest release](https://github.com/RamenNuudlss/BryceReborn/releases/latest) and unzip it anywhere.
2. Start `bryce-reborn.exe`.
3. If it asks, choose your Bryce 3D folder, the one with `Bryce 3D.exe` and `Data` in it. It remembers your choice and never writes into that folder.

The program is not signed, so Windows may warn about it the first time: choose **More info**, then **Run anyway**. The release page has the SHA-256 checksum of the zip if you want to check your download. There is nothing to install; to remove Bryce Reborn, delete its folder and `%APPDATA%\Bryce Reborn`. It does not use the internet.

### Known differences from the original

- The digits in number boxes and some menu text have a slightly different font.
- Print, Page Setup and Help are stand-ins.
- Velocity presets of your own are not kept between sessions.
- It has been tested on Windows 11. macOS and Linux are untested, and there is no download for them.

Found something else? [Open an issue](https://github.com/RamenNuudlss/BryceReborn/issues/new/choose) and say what the original does, if you can.

## Gallery

<table>
<tr><td colspan="2"><img src="docs/images/gallery/thelight.jpg" alt="thelight: a glass sphere with lightning inside, green light beams"><br><sub><b>thelight</b> · glass spheres, a lightning mesh, 30 cones of light</sub></td></tr>
<tr>
<td width="50%"><img src="docs/images/gallery/torusballet.jpg" alt="torusballet: reflective red tori over a mirror floor"><br><sub><b>torusballet</b> · two tori, reflection and transparency over a mirror</sub></td>
<td width="50%"><img src="docs/images/gallery/discogateway.jpg" alt="discogateway: a huge glass bubble over iridescent water"><br><sub><b>discogateway</b> · 24 spheres, refraction and reflection</sub></td>
</tr>
<tr>
<td><img src="docs/images/gallery/technocity.jpg" alt="technocity: a lit city at dusk seen from above"><br><sub><b>technocity</b> · 103 boxes, picture-mapped windows, box and sphere lights</sub></td>
<td><img src="docs/images/gallery/citydesertdusklanding.jpg" alt="citydesertdusklanding: glowing green wireframe domes in a red canyon"><br><sub><b>citydesertdusklanding</b> · grouped boolean domes, six terrains</sub></td>
</tr>
<tr>
<td><img src="docs/images/gallery/skeletondream.jpg" alt="skeletondream: a glowing skeleton over green water"><br><sub><b>skeletondream</b> · 20 imported meshes, glowing transparent materials</sub></td>
<td><img src="docs/images/gallery/duck.jpg" alt="duck: a stone skull rising out of the sea"><br><sub><b>duck</b> · imported meshes, bump-mapped rock, water</sub></td>
</tr>
<tr>
<td><img src="docs/images/gallery/earth.jpg" alt="earth: the planet Earth against stars"><br><sub><b>earth</b> · picture-mapped sphere, star field</sub></td>
<td><img src="docs/images/gallery/sulfurplanet.jpg" alt="sulfurplanet: a red planet looming over a burning sea"><br><sub><b>sulfurplanet</b> · terrains, spheres, clouds and sky gradient</sub></td>
</tr>
<tr>
<td><img src="docs/images/gallery/oldcanyon.jpg" alt="oldcanyon: eroded mountain ranges under a hazy sky"><br><sub><b>oldcanyon</b> · ten terrains, haze</sub></td>
<td><img src="docs/images/gallery/lavalake.jpg" alt="lavalake: a glowing lava lake inside a crater"><br><sub><b>lavalake</b> · luminous textures, three terrains, glowing lights</sub></td>
</tr>
<tr>
<td><img src="docs/images/gallery/vlx.jpg" alt="vlx: a sphere with glowing holes casting light rays into fog"><br><sub><b>vlx</b> · a boolean sphere pierced by 13 cylinders, visible lights</sub></td>
<td><img src="docs/images/gallery/statue.jpg" alt="statue: a golden figure on a checkerboard floor"><br><sub><b>statue</b> · 16-sample jittered anti-aliasing, reproduced exactly; mesh on a motion path</sub></td>
</tr>
<tr>
<td><img src="docs/images/gallery/booleanwaist.jpg" alt="booleanwaist: a striped stone sphere in the desert"><br><sub><b>booleanwaist</b> · sphere and torus boolean, 3D rock texture</sub></td>
<td><img src="docs/images/gallery/watertest.jpg" alt="watertest: a sunset over rippling water"><br><sub><b>watertest</b> · water bump, sun glare</sub></td>
</tr>
<tr><td colspan="2"><img src="docs/images/gallery/calypsospacebase.jpg" alt="calypsospacebase: domed spaceships beaming yellow light onto mountains"><br><sub><b>calypsospacebase</b> · six spotlights with visible cones, four terrains</sub></td></tr>
</table>

<details>
<summary><b>All 54 calibration scenes</b> (click to expand)</summary>
<br>
<img src="docs/images/all-scenes.jpg" alt="Contact sheet of all 54 calibration scenes rendered by Bryce Reborn, each labelled with its match against Bryce 3D">
</details>

## How close is it?

Each of the 54 sample and tutorial scenes that came with Bryce 3D is rendered twice: once by the original Bryce 3D (run under Wine) and once by Bryce Reborn, at the same size. The two are then compared pixel by pixel.

| | identical | within 1 level | within 4 levels | visibly off (>16) |
|---|---:|---:|---:|---:|
| **mean of all 54 scenes** | **99.63 %** | **99.97 %** | **99.99 %** | **0.001 %** |
| scenes passing the bar (≥ 99 % within 1, ≤ 0.05 % off by >16) | | **54 / 54** | | |

"Within 1 level" means no red, green or blue value differs by more than 1 out of 255. That is the size of a rounding difference in the last bit. 22 scenes match to 100.00 % within one level. The full per-scene table is in **[docs/FIDELITY.md](docs/FIDELITY.md)**.

These numbers are checked automatically: `tools/calib/fullres.py` and `tools/calib/fidelity.py` exit with a failure if any scene drops below the bar.

## Features

<table>
<tr><td valign="top" width="50%">

**Renderer** (`reborn-core`)
- Bryce's own adaptive raytracer: the coarse preview pass, the refinement walk and the anti-aliasing modes, including 16-sample jitter driven by the same `rand()` sequence
- Fractal terrains and symmetrical lattices with Bryce's exact triangle split, normals and booleans
- Spheres, tori, cylinders, cones, cubes, pyramids, stones, 2D disks, faces and pictures, and imported meshes
- Boolean solids: positive, negative and intersect, nested in groups
- Materials Lab: 2D, 3D and picture textures, the full set of noise functions, bump, transparency, reflection, Fresnel, refraction through nested media, volumes
- Sky & Fog: sun and moon, cloud layers, haze, fog, stars and sky gradients
- Lights: radial, spot, square and parallel, with softness, falloff and gels; shadows through up to 100 transparent surfaces
- Animation: key tracks with Bryce's time curves, so any frame renders like Bryce's

</td><td valign="top">

**Workspace** (`reborn-app`)
- Create, Edit, Sky & Fog, control, time and display palettes
- Materials Lab with trays, numeric colour dialog, quick and deep texture editors and presets
- Terrain Editor: elevation, filters, pictures, brushes, crop, colours, animated terrains
- Attributes, linking and animation tabs; camera dialog
- Light Lab, Advanced Motion Lab, Document and Animation Setup, Multi-Replicate, Preferences, 2D picture editor
- Open, Merge, Import Object (OBJ, DXF), Open Image
- Every menu command handled; see [docs/ui-coverage.md](docs/ui-coverage.md) for all 537 interface elements

**File format** (`reborn-core`)
- Reads every scene that shipped with Bryce 3D
- Writes `.br3` that the original program opens. Saving an unedited scene gives the same bytes back.

</td></tr>
</table>

## Build it yourself

The [licence](LICENSE) lets you build the unmodified source for your own use. You need [Rust](https://rustup.rs) (stable, 2024 edition) and, to run it, your own copy of Bryce 3D. Bryce Reborn ships none of Bryce's files. It reads the interface art, presets and scenes from your install when it starts.

```powershell
git clone https://github.com/RamenNuudlss/BryceReborn.git
cd BryceReborn
cargo build --release
```

Then open a scene, or give no scene for a new document:

```powershell
.\target\release\bryce-reborn.exe "C:\path\to\scene.br3"
```

It finds a Bryce 3D folder (the one with `Bryce 3D.exe` and `Data`) beside itself or in the usual install places, and otherwise asks for it once. The environment variable `REBORN_BRYCE` names another one; the command-line tools need it set.

On macOS or Linux, the same `cargo build --release` works; set `REBORN_BRYCE` with `export`. Only Windows has been tested so far.

`bash tools/package.sh` puts the finished program and a short guide into a zip in `dist/`.

### Classic or modern interface

By default Bryce Reborn looks and behaves like the original: it takes the whole screen, centres the workspace on black, renders the scene as it opens, and shows the File / Edit / Objects / Help menu bar only while the cursor touches the top edge of the screen. Press **F11** to switch to the modern interface: a normal resizable window with the menu bar always shown, a dark surround, and the workspace scaled smoothly to fit. Press F11 again to go back. The choice is saved with your preferences. `REBORN_MODERN=1` or `0` overrides it for one run.

Saving writes `<name> (Bryce Reborn).br3` next to the scene, so your originals are never overwritten. Preferences, texture presets and the picture library live in `%APPDATA%\Bryce Reborn`. A changed scene is also copied there every five minutes and offered at the next start should the program ever go down.

### Rendering from the command line

```powershell
.\target\release\reborn-render.exe "Calypso SpaceBase.br3" calypso.png 1200 900 1
.\target\release\reborn-render.exe --info "Calypso SpaceBase.br3"
.\target\release\reborn-ui-dump.exe "C:\Program Files\Bryce 3D\Data\editlight.dat"
```

The `reborn-render` arguments are `scene out.png width height aa`. The scene's own anti-aliasing setting is used. `scene` can also be `classic` or `checker` for two built-in test scenes that need no Bryce files.

## How it was made

Bryce Reborn was built by studying the original program, by running it under a debugger and by reading its disassembly, and then writing the same behaviour anew. It is not a clean-room project in the legal sense: the people who read the original also wrote the new code.

1. **Probe.** Bryce 3D runs under Wine with a debugger attached. Scripts in `workdata/` (kept out of the repository) stop it at chosen addresses and print what it computes: one camera ray, the colour of one pixel, the random numbers drawn for one sample. Where that is not enough, the machine code around the address is disassembled and read.
2. **Reimplement.** The behaviour is written fresh in Rust. Each rule cites the address or probe output it came from, in a code comment and in [docs/br3-format.md](docs/br3-format.md).
3. **Compare.** All 54 scenes are re-rendered and compared with Bryce's own renders. A change stays only if no scene gets worse, unless there is evidence that the old behaviour was wrong.
4. **Keep a switch.** Each change has a `REBORN_*` environment switch that restores the old behaviour, so any rule can be tested on its own.

Some of what that turned up:

- The camera keeps its position and axes in double precision, and camera rays start slightly behind the camera.
- Before the real render, Bryce runs a tiny 80-pixel preview that leaves texture state behind. That state changes the final picture, so Bryce Reborn runs the same preview.
- `statue` uses 4×4 jittered sampling driven by the Microsoft C runtime's `rand()`. With that sequence reproduced, it matches 99.98 % identically.
- Animation keys pass through a time curve stored after each track. Some tracks only make sense once that curve is applied, such as `statue`'s field-of-view track.
- Imported meshes are intersected in double precision with Bryce's own face test, and textures are scaled by a bounding box stored in the file rather than the one computed from the vertices.

The decoded format and every rule are written up in [docs/br3-format.md](docs/br3-format.md) (178 sections), with longer write-ups in [docs/re-notes/](docs/re-notes).

### What is not in here

- None of the original program's code, art, presets or sample scenes are in this repository, nor in its history. One table was read out of a file the original saved: the settings of a new, empty document ([`newdoc_table.rs`](crates/reborn-core/src/newdoc_table.rs)), so that new scenes start with the same values.
- The interface art, presets and scenes are loaded at startup from your own Bryce 3D install, the same approach OpenRCT2 and OpenMW use. Without an install the program asks where it is; the renderer still draws its two built-in test scenes.
- The pictures on this page are Bryce Reborn's own output, rendered from the sample scenes that came with Bryce 3D. Those scenes were made by their original artists.

## Project layout

```
crates/
  reborn-core/   scene model, .br3 reader and writer, terrains, meshes, materials, sky, raytracer
                 (no interface or platform code)
  reborn-cli/    reborn-render (scene to PNG) and reborn-ui-dump (inspects Bryce's Data/*.dat)
  reborn-app/    bryce-reborn, the Bryce workspace: palettes, menus, labs, editors
docs/
  FIDELITY.md    per-scene match against Bryce 3D
  br3-format.md  the .br3 format and every render rule, with evidence
  re-notes/      longer reverse-engineering write-ups
  ui.md, ui-coverage.md   the interface and what handles each element
tools/
  verify.sh      the full check: build, tests, render fidelity, save compatibility, smoke tests, UI coverage
  calib/         scoring scripts (score.py, fullres.py, fidelity.py)
  reference/     scripts that make reference renders with the original Bryce under Wine
  re/            disassembly and emulation helpers
```

## Checks

`tools/verify.sh` is the definition of done. It prints `PASS` or `FAIL` for each item, and `VERIFY-ALL-PASS` only when every one passes:

- release build and `cargo test`
- all 54 scenes rendered and scored against Bryce's references (the full-resolution bar is `tools/calib/fullres.py`)
- an unedited scene saves back byte for byte
- a new object, replicated height fields and a new group survive a save, and the real Bryce 3D loads the result
- scripted smoke tests of the workspace
- every menu command and every interface element has a handler

## Roadmap

- [x] Raytracer: shadows, reflection, refraction, Fresnel, anti-aliasing, volumes, booleans
- [x] `.br3` reader and writer (edits, new objects and new documents load in the real Bryce)
- [x] Interface from the user's own Bryce art: palettes, menus, labs and dialogs
- [x] Terrains, primitives, stones, symmetrical lattices, 2D disks, faces and pictures, mesh import
- [x] Lights: radial, spot, square, parallel; softness, falloff, gels
- [x] Animation: keys, auto-key, Time Room, motion paths, playback modes, AVI films
- [x] Render output matching the original at full resolution on all 54 scenes
- [ ] The last edge pixels in `thelight` and `citydesertdusklanding` (see [docs/FIDELITY.md](docs/FIDELITY.md))
- [ ] Testing on macOS and Linux
- [ ] A signed program

## Licence

Copyright © 2026 Landon Musgrave (RamenNuudlss). **All rights reserved.**

You may use the released programs free of charge for any purpose, read the source, and build it unmodified for yourself. What you make with Bryce Reborn is yours. You may not copy, change, redistribute or sell the programs or the code without written permission. The full text is in [LICENSE](LICENSE).

The open-source libraries inside the programs keep their own licences: [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

Bryce is a trademark of Daz 3D. Bryce Reborn is an unofficial fan project, not affiliated with or endorsed by Daz 3D.
