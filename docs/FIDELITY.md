# Render fidelity: all 54 scenes

Every scene below was rendered by Bryce Reborn and by the original Bryce 3D (under Wine) at the same size, then compared pixel by pixel with `tools/calib/fullres.py`. For each pixel, *d* is the largest difference of its red, green or blue value (0 to 255).

| column | meaning |
|---|---|
| identical | pixels with d = 0 |
| within 1 | pixels with d ≤ 1, which is the rounding of the last bit of an 8-bit colour |
| within 4 | pixels with d ≤ 4 |
| off by >16 | pixels that differ visibly (d > 16) |
| max d | the single worst pixel |

A scene passes when **within 1 ≥ 99 %** and **off by >16 ≤ 0.05 %**. Result: **54 of 54 pass** (measured 25 December 2026).

| | identical | within 1 | within 4 | off by >16 |
|---|---:|---:|---:|---:|
| **mean of 54 scenes** | **99.63 %** | **99.97 %** | **99.99 %** | **0.001 %** |

Sorted from closest to least close (by "within 1"):

| # | scene | size | identical | within 1 | within 4 | off by >16 | max d | result |
|---:|---|---|---:|---:|---:|---:|---:|:---:|
| 1 | `brycetitleart` | 640×480 | 100.00 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 2 | `clouds` | 640×480 | 100.00 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 3 | `discorock` | 640×480 | 99.90 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 4 | `dockworld4` | 640×292 | 100.00 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 5 | `heirspinner` | 640×480 | 99.99 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 6 | `kairock` | 640×640 | 99.84 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 7 | `lunarspacetracking` | 640×480 | 100.00 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 8 | `movingsmoker` | 640×640 | 100.00 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 9 | `pendulum` | 640×480 | 99.97 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 10 | `randomspheres` | 640×480 | 99.98 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 11 | `spacestation` | 640×480 | 99.99 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 12 | `terrain1` | 640×480 | 99.90 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 13 | `wetdune2` | 640×480 | 99.90 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 14 | `beautdesert2` | 640×480 | 99.99 % | 100.00 % | 100.00 % | 0.000 % | 9 | ✅ |
| 15 | `earth` | 640×480 | 99.94 % | 100.00 % | 100.00 % | 0.000 % | 6 | ✅ |
| 16 | `watertest` | 640×480 | 99.97 % | 100.00 % | 100.00 % | 0.000 % | 9 | ✅ |
| 17 | `animatetutor` | 640×480 | 99.82 % | 100.00 % | 100.00 % | 0.000 % | 4 | ✅ |
| 18 | `animatetutorcompleted` | 640×480 | 99.82 % | 100.00 % | 100.00 % | 0.000 % | 4 | ✅ |
| 19 | `duck` | 640×480 | 99.90 % | 100.00 % | 100.00 % | 0.000 % | 10 | ✅ |
| 20 | `editingmapcompleted` | 640×480 | 99.82 % | 100.00 % | 100.00 % | 0.000 % | 4 | ✅ |
| 21 | `renderanimate` | 640×480 | 99.91 % | 100.00 % | 100.00 % | 0.000 % | 8 | ✅ |
| 22 | `channelmarker` | 640×480 | 99.58 % | 99.99 % | 100.00 % | 0.000 % | 14 | ✅ |
| 23 | `materials1` | 640×480 | 99.89 % | 99.99 % | 100.00 % | 0.000 % | 4 | ✅ |
| 24 | `creatingobjectscompleted` | 640×480 | 99.90 % | 99.99 % | 100.00 % | 0.000 % | 14 | ✅ |
| 25 | `lavalake` | 640×480 | 99.95 % | 100.00 % | 100.00 % | 0.001 % | 23 | ✅ |
| 26 | `statue` | 640×480 | 99.98 % | 99.99 % | 100.00 % | 0.000 % | 14 | ✅ |
| 27 | `bouncingbal` | 640×480 | 99.86 % | 99.99 % | 100.00 % | 0.000 % | 13 | ✅ |
| 28 | `camerascene` | 640×480 | 99.79 % | 99.99 % | 100.00 % | 0.001 % | 112 | ✅ |
| 29 | `animatematcompleted` | 640×480 | 99.79 % | 99.99 % | 100.00 % | 0.001 % | 37 | ✅ |
| 30 | `torusballet` | 640×480 | 99.91 % | 99.99 % | 100.00 % | 0.001 % | 42 | ✅ |
| 31 | `technocity` | 640×384 | 99.90 % | 99.99 % | 100.00 % | 0.001 % | 34 | ✅ |
| 32 | `camerascenecompleted` | 640×480 | 99.82 % | 99.99 % | 99.99 % | 0.000 % | 16 | ✅ |
| 33 | `syncrovelo` | 640×480 | 99.95 % | 99.99 % | 100.00 % | 0.001 % | 60 | ✅ |
| 34 | `skeletondream` | 640×480 | 99.72 % | 99.99 % | 99.99 % | 0.004 % | 26 | ✅ |
| 35 | `sulfurplanet` | 640×480 | 99.67 % | 99.99 % | 100.00 % | 0.000 % | 17 | ✅ |
| 36 | `oldcanyon` | 640×480 | 99.93 % | 99.99 % | 99.99 % | 0.001 % | 28 | ✅ |
| 37 | `booleanwaist` | 640×480 | 98.22 % | 99.98 % | 100.00 % | 0.000 % | 18 | ✅ |
| 38 | `materialscompleted` | 640×480 | 99.66 % | 99.99 % | 100.00 % | 0.001 % | 34 | ✅ |
| 39 | `animatemat` | 640×480 | 99.72 % | 99.98 % | 99.99 % | 0.001 % | 40 | ✅ |
| 40 | `b3dboxanim` | 640×480 | 99.52 % | 99.98 % | 99.99 % | 0.002 % | 33 | ✅ |
| 41 | `arrangingobjectscompleted` | 640×480 | 99.78 % | 99.98 % | 99.99 % | 0.001 % | 44 | ✅ |
| 42 | `lighttut` | 320×240 | 99.85 % | 99.98 % | 100.00 % | 0.000 % | 9 | ✅ |
| 43 | `discogateway` | 640×480 | 99.80 % | 99.97 % | 100.00 % | 0.000 % | 22 | ✅ |
| 44 | `storm` | 640×480 | 99.66 % | 99.96 % | 99.99 % | 0.000 % | 31 | ✅ |
| 45 | `rendertut` | 640×480 | 99.45 % | 99.96 % | 99.99 % | 0.001 % | 20 | ✅ |
| 46 | `eteggs` | 640×640 | 99.84 % | 99.96 % | 99.99 % | 0.002 % | 39 | ✅ |
| 47 | `animatecameracompleted` | 640×480 | 99.69 % | 99.96 % | 100.00 % | 0.000 % | 20 | ✅ |
| 48 | `animatecamera` | 640×480 | 99.70 % | 99.96 % | 100.00 % | 0.000 % | 20 | ✅ |
| 49 | `calypsospacebase` | 640×368 | 99.58 % | 99.94 % | 99.99 % | 0.000 % | 15 | ✅ |
| 50 | `lightcompleted` | 640×480 | 99.35 % | 99.94 % | 99.98 % | 0.002 % | 42 | ✅ |
| 51 | `vlx` | 640×480 | 94.63 % | 99.90 % | 99.99 % | 0.000 % | 17 | ✅ |
| 52 | `citydesertdusklanding` | 640×384 | 97.59 % | 99.83 % | 99.98 % | 0.001 % | 36 | ✅ |
| 53 | `asteroidcloud` | 640×480 | 99.60 % | 99.78 % | 99.89 % | 0.000 % | 15 | ✅ |
| 54 | `thelight` | 640×480 | 98.37 % | 99.51 % | 99.89 % | 0.006 % | 49 | ✅ |

## Reproducing these numbers

You need your own Bryce 3D install, its 54 sample and tutorial scenes, and reference renders made by Bryce itself (`tools/reference/` has the Wine scripts used to make them). Then, from Git Bash:

```bash
export REBORN_BRYCE=/path/to/Bryce3D REBORN_SCENES=/path/to/scenes REBORN_REFS=/path/to/refs
python tools/calib/score.py   /tmp/check             # renders all 54 scenes
python tools/calib/fullres.py /tmp/check 99 0.05     # this table; prints FULLRES-PASS
python tools/calib/fidelity.py /tmp/check 0.999 2    # thumbnail check; prints FIDELITY-PASS
bash tools/verify.sh                                 # everything; prints VERIFY-ALL-PASS
```

## What the remaining differences are

The pixels that are still more than 1 level off sit almost entirely on edges where a ray grazes a surface, and in a few places where Bryce's exact order of floating-point operations is not yet reproduced (the glass sphere in `thelight`, the green dome grid in `citydesertdusklanding`). The open questions are written up in [`re-notes/shadow-inside.md`](re-notes/shadow-inside.md) and at the end of [`br3-format.md`](br3-format.md).
