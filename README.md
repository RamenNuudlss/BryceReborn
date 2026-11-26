# Bryce Reborn

A fan-made, clean-room, cross-platform reimplementation of **Bryce 3D** (MetaCreations, 1997).
The goal is a 1:1 recreation: same interface, same tools, same render output, and the
ability to open and save original `.br3` scenes. It runs natively on modern Windows, macOS and Linux.

Bryce Reborn is an unofficial fan project (formerly called "Hoodoo"). Bryce is a trademark of
Daz 3D; the name is used only to say which program this recreates. This project is not affiliated
with or endorsed by Daz 3D.

## How it stays legal to publish

- None of the original program's code, art, presets or sample scenes are in this repository.
- Behavior is reimplemented by observing the original program and its file formats.
- To get the authentic look, Bryce Reborn loads the original interface art and presets **at startup from your own
  Bryce 3D install** (the same approach used by OpenRCT2 and OpenMW). Without that install it falls back to plain placeholder art.

## Layout

```
crates/
  reborn-core/   scene model, terrains, materials, sky, raytracer (no UI, no platform code)
  reborn-cli/    reborn-render: renders a scene to PNG; reborn-ui-dump: inspects Data/*.dat
  reborn-app/    bryce-reborn: the Bryce workspace (palettes, menus, wireframe view, create/edit tools)
```

## Build & run (Windows)

1. Install Rust from https://rustup.rs (the default "stable-x86_64-pc-windows-msvc" toolchain; the
   installer offers the Visual Studio C++ build tools it needs).
2. Open "Developer PowerShell" (or any PowerShell) in this folder and build:
   ```
   cargo build --release
   ```
3. Point Bryce Reborn at your own Bryce 3D folder (the one containing `Bryce 3D.exe` and `Data`) and open a
   scene (or none, for a new document):
   ```
   $env:REBORN_BRYCE = "C:\Program Files\Bryce 3D"
   .\target\release\bryce-reborn.exe "C:\path\to\scene.br3"
   ```
   To make the setting permanent: `setx REBORN_BRYCE "C:\Program Files\Bryce 3D"` (new windows only).

Saving writes `<name> (Bryce Reborn).br3` next to the scene; your originals are never overwritten. New
documents are built from one of your own Bryce scenes (the install's sibling `scenes`, `Samples` or
`Tutorial` folder, or the folder in `REBORN_TEMPLATES`). Preferences, texture presets and the picture
library live in `%APPDATA%\Bryce Reborn` (an old `%APPDATA%\Hoodoo` folder is moved there on first run).

On macOS / Linux the same `cargo build --release` works; set `REBORN_BRYCE` with `export`.

### What works

The whole Bryce workspace: every menu command, the Create / Edit / Sky & Fog / control / time /
display palettes, Materials Lab (trays, numeric colour dialog, quick and deep texture editors, presets),
Terrain Editor (elevation, filtering, pictures, brushes, crop, sea level), Attributes (general, linking,
animation tabs), camera dialog, Light Lab (knobs, falloff, gels), Time Room (keys, velocity presets),
Document / Animation Setup, Multi-Replicate, Preferences, 2D picture editor, file chooser for Open,
Merge, Import Object (OBJ, DXF) and Open Image. `docs/ui-coverage.md` lists every interface element
and what handles it.

### Command-line tools

```
./target/release/reborn-render "Calypso SpaceBase.br3" calypso.png 960 720 3
./target/release/reborn-render --info "Calypso SpaceBase.br3"
./target/release/reborn-ui-dump "C:\Program Files\Bryce 3D\Data\editlight.dat"
```
`reborn-render` arguments: `scene out.png width height aa` (`scene` may also be `classic` or `checker`).

`tools/verify.sh` is the full check (build, tests, render fidelity against reference renders, save
compatibility with real Bryce, smoke tests, menu and interface coverage).

`tools/` has the Python scripts used to reverse-engineer the format.

## Roadmap (Bryce 3D feature parity)

- [x] Raytracer: shadows, reflection, refraction, Fresnel, antialiasing, volumes, booleans
- [x] `.br3` reader and writer (edits, new objects and new documents load in the real Bryce)
- [x] Interface shell from the user's own Bryce art: palettes, menus, labs and dialogs
- [x] Terrains, primitives, stones, symmetrical lattices, 2D disks / faces / pictures, mesh import
- [x] Lights: radial, spot, square, parallel; softness, falloff, gels
- [x] Animation: keys, auto-key, Time Room, motion paths, playback modes, frame export
- [ ] Render output matching the original to the verify thresholds (structure >= 32, colour <= 25)
- [ ] Video export (frames are written as PNG today)
- [ ] Web build (WASM)
