# Render fidelity: all 54 scenes

Every scene below was rendered by Bryce Reborn and by the original Bryce 3D (under Wine) at the same size, then compared pixel by pixel with `tools/calib/fullres.py`. For each pixel, *d* is the largest difference of its red, green or blue value (0 to 255).

| column | meaning |
|---|---|
| identical | pixels with d = 0 |
| within 1 | pixels with d ≤ 1, which is the rounding of the last bit of an 8-bit colour |
| within 4 | pixels with d ≤ 4 |
| off by >16 | pixels that differ visibly (d > 16) |
| max d | the single worst pixel |

A scene passes when **within 1 ≥ 99 %** and **off by >16 ≤ 0.05 %**. Result: **54 of 54 pass.**

| | identical | within 1 | within 4 | off by >16 |
|---|---:|---:|---:|---:|
| **mean of 54 scenes** | **98.92 %** | **99.91 %** | **99.97 %** | **0.006 %** |

Sorted from closest to least close (by "within 1"):

| # | scene | size | identical | within 1 | within 4 | off by >16 | max d | result |
|---:|---|---|---:|---:|---:|---:|---:|:---:|
| 1 | `clouds` | 640×480 | 100.00 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 2 | `randomspheres` | 640×480 | 99.98 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 3 | `pendulum` | 640×480 | 99.97 % | 100.00 % | 100.00 % | 0.000 % | 1 | ✅ |
| 4 | `beautdesert2` | 640×480 | 99.98 % | 100.00 % | 100.00 % | 0.000 % | 9 | ✅ |
| 5 | `terrain1` | 640×480 | 99.90 % | 100.00 % | 100.00 % | 0.000 % | 13 | ✅ |
| 6 | `kairock` | 640×640 | 99.81 % | 100.00 % | 100.00 % | 0.000 % | 6 | ✅ |
| 7 | `brycetitleart` | 640×480 | 99.98 % | 100.00 % | 100.00 % | 0.000 % | 2 | ✅ |
| 8 | `dockworld4` | 640×292 | 99.94 % | 100.00 % | 100.00 % | 0.000 % | 12 | ✅ |
| 9 | `heirspinner` | 640×480 | 99.99 % | 100.00 % | 100.00 % | 0.001 % | 59 | ✅ |
| 10 | `discorock` | 640×480 | 99.79 % | 100.00 % | 100.00 % | 0.000 % | 13 | ✅ |
| 11 | `spacestation` | 640×480 | 99.99 % | 100.00 % | 100.00 % | 0.003 % | 224 | ✅ |
| 12 | `earth` | 640×480 | 99.90 % | 100.00 % | 100.00 % | 0.002 % | 32 | ✅ |
| 13 | `lunarspacetracking` | 640×480 | 99.99 % | 100.00 % | 100.00 % | 0.004 % | 53 | ✅ |
| 14 | `watertest` | 640×480 | 99.88 % | 100.00 % | 100.00 % | 0.000 % | 19 | ✅ |
| 15 | `movingsmoker` | 640×640 | 99.99 % | 100.00 % | 100.00 % | 0.001 % | 30 | ✅ |
| 16 | `animatetutor` | 640×480 | 99.81 % | 100.00 % | 100.00 % | 0.002 % | 158 | ✅ |
| 17 | `animatetutorcompleted` | 640×480 | 99.81 % | 100.00 % | 100.00 % | 0.002 % | 158 | ✅ |
| 18 | `editingmapcompleted` | 640×480 | 99.81 % | 100.00 % | 100.00 % | 0.002 % | 158 | ✅ |
| 19 | `materials1` | 640×480 | 99.88 % | 99.99 % | 100.00 % | 0.000 % | 4 | ✅ |
| 20 | `statue` | 640×480 | 99.98 % | 99.99 % | 100.00 % | 0.000 % | 14 | ✅ |
| 21 | `syncrovelo` | 640×480 | 99.97 % | 99.99 % | 100.00 % | 0.000 % | 17 | ✅ |
| 22 | `bouncingbal` | 640×480 | 99.85 % | 99.99 % | 100.00 % | 0.000 % | 13 | ✅ |
| 23 | `lavalake` | 640×480 | 99.84 % | 99.99 % | 100.00 % | 0.001 % | 23 | ✅ |
| 24 | `wetdune2` | 640×480 | 99.79 % | 99.99 % | 100.00 % | 0.000 % | 17 | ✅ |
| 25 | `duck` | 640×480 | 98.68 % | 99.99 % | 100.00 % | 0.001 % | 19 | ✅ |
| 26 | `camerascene` | 640×480 | 99.69 % | 99.99 % | 100.00 % | 0.001 % | 112 | ✅ |
| 27 | `renderanimate` | 640×480 | 99.84 % | 99.99 % | 99.99 % | 0.005 % | 52 | ✅ |
| 28 | `booleanwaist` | 640×480 | 98.22 % | 99.99 % | 100.00 % | 0.000 % | 18 | ✅ |
| 29 | `oldcanyon` | 640×480 | 99.86 % | 99.98 % | 99.99 % | 0.001 % | 28 | ✅ |
| 30 | `sulfurplanet` | 640×480 | 99.56 % | 99.98 % | 100.00 % | 0.001 % | 29 | ✅ |
| 31 | `lighttut` | 320×240 | 99.82 % | 99.98 % | 99.99 % | 0.000 % | 9 | ✅ |
| 32 | `camerascenecompleted` | 640×480 | 99.70 % | 99.97 % | 99.99 % | 0.005 % | 37 | ✅ |
| 33 | `channelmarker` | 640×480 | 92.52 % | 99.96 % | 99.97 % | 0.014 % | 198 | ✅ |
| 34 | `skeletondream` | 640×480 | 98.62 % | 99.96 % | 99.97 % | 0.008 % | 45 | ✅ |
| 35 | `animatecamera` | 640×480 | 99.67 % | 99.95 % | 100.00 % | 0.001 % | 20 | ✅ |
| 36 | `animatecameracompleted` | 640×480 | 99.67 % | 99.95 % | 100.00 % | 0.001 % | 20 | ✅ |
| 37 | `animatematcompleted` | 640×480 | 99.72 % | 99.95 % | 99.96 % | 0.015 % | 175 | ✅ |
| 38 | `animatemat` | 640×480 | 99.65 % | 99.94 % | 99.96 % | 0.017 % | 140 | ✅ |
| 39 | `torusballet` | 640×480 | 99.60 % | 99.94 % | 99.96 % | 0.009 % | 106 | ✅ |
| 40 | `materialscompleted` | 640×480 | 99.54 % | 99.93 % | 99.95 % | 0.016 % | 64 | ✅ |
| 41 | `arrangingobjectscompleted` | 640×480 | 99.67 % | 99.93 % | 99.95 % | 0.024 % | 111 | ✅ |
| 42 | `b3dboxanim` | 640×480 | 99.31 % | 99.93 % | 99.96 % | 0.005 % | 48 | ✅ |
| 43 | `creatingobjectscompleted` | 640×480 | 99.20 % | 99.91 % | 99.99 % | 0.001 % | 29 | ✅ |
| 44 | `technocity` | 640×384 | 98.49 % | 99.91 % | 99.95 % | 0.010 % | 126 | ✅ |
| 45 | `rendertut` | 640×480 | 99.35 % | 99.90 % | 99.95 % | 0.016 % | 76 | ✅ |
| 46 | `vlx` | 640×480 | 95.19 % | 99.90 % | 99.99 % | 0.000 % | 17 | ✅ |
| 47 | `lightcompleted` | 640×480 | 87.21 % | 99.86 % | 99.94 % | 0.025 % | 66 | ✅ |
| 48 | `calypsospacebase` | 640×368 | 99.39 % | 99.79 % | 99.91 % | 0.006 % | 30 | ✅ |
| 49 | `asteroidcloud` | 640×480 | 99.61 % | 99.78 % | 99.89 % | 0.000 % | 15 | ✅ |
| 50 | `storm` | 640×480 | 98.22 % | 99.64 % | 99.90 % | 0.009 % | 60 | ✅ |
| 51 | `eteggs` | 640×640 | 98.70 % | 99.37 % | 99.76 % | 0.025 % | 69 | ✅ |
| 52 | `discogateway` | 640×480 | 97.80 % | 99.30 % | 99.84 % | 0.013 % | 36 | ✅ |
| 53 | `citydesertdusklanding` | 640×384 | 89.62 % | 99.26 % | 99.75 % | 0.041 % | 113 | ✅ |
| 54 | `thelight` | 640×480 | 97.89 % | 99.15 % | 99.73 % | 0.025 % | 70 | ✅ |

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
