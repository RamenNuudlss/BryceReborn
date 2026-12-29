# Changelog

## 0.1.0 (28 December 2026)

The first public release, for 64-bit Windows.

- Opens, edits, animates and renders Bryce 3D scenes (`.br3`), with the original's workspace drawn from your own copy of Bryce 3D.
- The renderer matches the original on all 54 scenes it is measured on: 99.63 % of the pixels are identical and 99.97 % are within one colour level ([table](docs/FIDELITY.md)).
- Saves scenes the original can open. An unedited scene saves back byte for byte, and your own files are never overwritten.
- Materials Lab, Texture Editor, Terrain Editor, Sky & Fog, Light Lab and Advanced Motion Lab.
- Renders to pictures and to AVI films, and from the command line with `reborn-render`.
- A modern, resizable window with F11.
- Keeps a recovery copy of your scene should the program go down.

Known differences from the original:

- You need your own Bryce 3D folder. The program asks for it the first time and does not run without it.
- The digits in number boxes and some menu text have a slightly different font.
- Print, Page Setup and Help are stand-ins.
- Random things, such as a new stone or cloud, differ each time, as in the original.
- Velocity presets of your own are not kept between sessions.
- The program is not signed, so Windows may warn about it the first time.
- macOS and Linux are untested.
