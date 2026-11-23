# Hoodoo

A fan-made, clean-room, cross-platform reimplementation of **Bryce 3D** (MetaCreations, 1997).
The goal is a 1:1 recreation: same interface, same tools, same render output, and the
ability to open original `.br3` scenes. It runs natively on modern Windows, macOS and Linux, and in the browser.

"Hoodoo" is a working name, after the rock spires of Bryce Canyon. Bryce is a trademark
of Daz 3D, and this project is not affiliated with or endorsed by Daz 3D.

## How it stays legal to publish

- None of the original program's code, art, presets or sample scenes are in this repository.
- Behavior is reimplemented by observing the original program and its file formats.
- To get the authentic look, Hoodoo loads the original interface art and presets **at startup from your own
  Bryce 3D install** (the same approach used by OpenRCT2 and OpenMW). Without that install it falls back to plain placeholder art.

## Layout

```
crates/
  hoodoo-core/   scene model, terrains, materials, sky, raytracer (no UI, no platform code)
  hoodoo-cli/    hoodoo-render: renders a scene to PNG; hoodoo-ui-dump: inspects Data/*.dat
  hoodoo-app/    hoodoo: the Bryce workspace (palettes, menus, wireframe view, create/edit tools)
```

## Build & run

On Windows: install Rust from https://rustup.rs, then in this folder run
`cargo build --release`. Point Hoodoo at your Bryce 3D folder (the one containing
`Bryce 3D.exe` and `Data`), for example in PowerShell:

```
$env:HOODOO_BRYCE = "C:\Program Files\Bryce 3D"
.\target\release\hoodoo.exe "C:\path\to\scene.br3"
```

The workspace window opens in wireframe; the menu bar appears when the cursor touches the top
edge. Render, create, select, edit (resize/rotate/reposition) and camera trackball work so far.

```
cargo build --release
./target/release/hoodoo-render classic classic.png 1280 720 3
./target/release/hoodoo-render checker checker.png 1280 720 3
./target/release/hoodoo-render "Calypso SpaceBase.br3" calypso.png 960 720 3
./target/release/hoodoo-render --info "Calypso SpaceBase.br3"
```
Arguments: `scene out.png width height aa`. `scene` is `classic`, `checker` or a path to an original `.br3` file (`aa` sets n×n samples per pixel; use 3 or more for a "Fine Art"-style render).

`tools/` has the Python scripts used to reverse-engineer the format.

## Roadmap (Bryce 3D feature parity)

- [x] Raytracer core: shadows, reflection, refraction, Fresnel, antialiasing
- [x] Terrains: fractal generation, erosion, smoothing, edge falloff, smooth-shaded heightfield tracing
- [x] Sky: gradient dome, sun disk and glow, cloud layer, haze, ground fog, shadow intensity
- [x] Materials: diffuse/ambient/specular/reflection/transparency/refraction/bump, altitude, checker and mottle textures
- [x] Primitives: sphere, cube, infinite plane
- [x] `.br3` container reader: all 54 CD scenes open (see `docs/br3-format.md`)
- [x] `.br3` import: terrains, spheres, cubes, slabs, cylinders, cones, planes, transforms, camera, sun
- [ ] `.br3` import: materials, sky colours, groups, torus, meshes, picture objects, animation tracks
- [ ] `.br3` writer
- [ ] Asset loader for the user's Bryce 3D install (UI art, preset libraries)
- [ ] Interface shell (wgpu window): Create / Edit / Sky & Fog palettes, trackball camera, nano preview
- [ ] Terrain Editor (all filters, brushes, picture import, grid sizes)
- [ ] Materials Lab with the full procedural Deep Texture Editor
- [ ] Remaining primitives: cylinder, cone, torus, pyramid, disc, square, rock, stone, symmetrical lattice, metaballs
- [ ] Booleans (positive / negative / intersect), groups, links, alignment tools
- [ ] Moon and stars, cumulus vs stratus clouds, the Sky Lab extras
- [ ] Spot, radial, parallel and square lights; gels
- [ ] Animation: timeline, keyframes, motion paths, AVI/video export
- [ ] Model import (.3ds, .dxf, .obj, .lwo, …)
- [ ] Pixel-for-pixel render comparison against the original renderer
- [ ] Web build (WASM + WebGPU)
