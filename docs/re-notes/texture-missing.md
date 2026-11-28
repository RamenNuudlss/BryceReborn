# Texture evaluator: noise type 8, accumulators 7 and 12, colour mode 14

Static decode of `Bryce 3D.exe` (ImageBase 0x400000) from `workdata/disasm/bryce.dis`; constants read
from the image with pefile. Nothing was run in an emulator (no Unicorn on this machine), so the status
of every item is **decoded, self-consistent, not yet compared value-for-value with the original**.
What was checked numerically is listed under "Cross-checks". Rust to paste:
`workdata/notes/texmissing/snippets.rs`; Python twin: `workdata/notes/texmissing/texmissing_model.py`.

| feature | reached through | routine |
|---|---|---|
| noise type 8 | type table 0x5af120, entry 8 = stub 0x5af0a5 (`mov eax, 0x5aed40`) | 0x5aed40, helper 0x5aea80 |
| accumulator 7 | dispatch 0x5b05c0, table 0x5b0670 entry 6 (k − 1) = 0x5b0638 (`mov [esi], 0x5af450`) | 0x5af450 |
| accumulator 12 | table 0x5b0670 entry 11 = 0x5b0665 (`mov [esi], 0x5b04f0`) | 0x5b04f0 |
| colour mode 14 | colour routine 0x5a4d60, table 0x5a55bc entry 14 = 0x5a53be | 0x5a53be, falls into 0x5a5446 (mode 4) |

Tables as read from the image:

- 0x5af120 (noise types 0..26): 0x5af084, 0x5af087, 0x5af08d, 0x5af093, 0x5af099, 0x5af117, 0x5af111,
  0x5af09f, **0x5af0a5**, 0x5af0ab, ... Each stub is `mov eax, <routine>; ret`. Entry 9 = 0x5af0ab =
  0x5acfb0 (type 9), which type 8 calls directly.
- 0x5b0670 (accumulators 1..12): 0x5b0602, 0x5b060b, 0x5b0614, 0x5b061d, 0x5b0626 (5 → 0x5af750),
  0x5b062f (6 → 0x5af520), **0x5b0638 (7 → 0x5af450)**, 0x5b0641 (8 → 0x5afa60), 0x5b064a (9 → 0x5aff60),
  0x5b0653 (10 → 0x5afc40), 0x5b065c (11 → 0x5b0280), **0x5b0665 (12 → 0x5b04f0)**.
- 0x5a55bc (colour modes 0..16): 0x5a55a9, 0x5a5547, 0x5a556d, 0x5a5593, 0x5a5446, 0x5a4d7b, 0x5a4dff,
  0x5a4e0f, 0x5a4e6d, 0x5a4fa3, 0x5a5026, 0x5a5119, 0x5a51a8, 0x5a52d5, **0x5a53be**, 0x5a5497, 0x5a549f.

## 1. Noise type 8 (0x5aed40)

`double f(double *px, double *py, double *pz, int mode)`: the point is displaced by "vortex cells" of
several sizes, then read through noise type 9 (0x5acfb0). In 1-D it is read through a 1-D lattice
instead.

### Helper 0x5aea80: `void swirl_cell(double *pa, double *pb, int n, int k, double *off)`

Constants: 0x62b6a0 = 0.0. The lattice table is 0x637508 (P); `A(i) = P[i & 255] + (i >> 8)`.

```
hn = n / 2 ; qn = n / 4                         ; 5aea95..5aeaab (cdq/sub/sar: signed, toward zero)
la = cell_local(a, n)                           ; 5aea87..5aeb34
     a > 0 : a − (trunc(a/n) − (a/n < 0))·n     ;   5aeab8..5aeaec  (fsubr [a])
     else  : t = −a ; n − (t − floor(t/n)·n)    ;   5aeaf0..5aeb2e  (fsubr t ; fsubr st(1) = n − ...)
lb = cell_local(b, n)                           ; 5aeb38..5aebb5  (same two branches)
ia = trunc(a/n) − (a/n < 0)                     ; 5aebb7..5aebe2
ib = trunc(b/n) − (b/n < 0)                     ; 5aebe0 fdivr [b] (= b / n), 5aec0e..5aec15
h  = P[(A(ia) + ib) & 255]                      ; 5aebfa..5aec1d
ox = h % hn + qn                                ; 5aec24..5aec2e (idiv esi)
oy = P[(h + 1) & 255] % hn + qn                 ; 5aec30..5aec3f, 5aec5a
da = la − ox ; db = lb − oy                     ; 5aec49..5aec6f (fild ; fsubr local)
R  = trunc(hn − sqrt((hn−ox)² + (hn−oy)²))      ; 5aec45..5aec95 (integer squares, sqrt_ [0x63c5d8],
                                                ;   fsubr (double)hn, _ftol)
d  = sqrt(da² + db²)                            ; 5aec9a..5aecb6
if d > R: return                                ; 5aecbc..5aeccc (fld d ; fcomp R ; test ah,0x41 ; je exit)
u   = (R − d) / R                               ; 5aecce..5aecdc (fsubrp st(2) = R − d ; fdiv st(1))
ang = (u·u)·(u·u) · k                           ; 5aecde..5aece6 (fimul k)
c = cos ang ; s = sin ang                       ; 5aecea..5aecf2
off[0] += (c·da − s·db) − da                    ; 5aecf4..5aed0a
off[1] += (s·da + db·c) − db                    ; 5aed0c..5aed21
```

So: one vortex per n×n cell, centre (ox, oy) hashed exactly as the existing `cellular` 2-D branch
(`h`, `P[h+1]`), radius R the largest integer keeping the disc inside the cell (centre at (hn, hn)).
A point inside is rotated about the centre by k·u⁴ radians; the displacement is accumulated.
R ≥ 11 for every hash and every size used (checked exhaustively), so R is never 0.
The lattice cell (`ia`, `ib`: floor-like) and the local position (`cell_local`: mirrored for a ≤ 0) are
inconsistent for negative coordinates, exactly as in `cellular`; copied literally.

### Main routine

Constants: 0x62b6c0 = 0.5, 0x62b6d0 = 0.25, 0x62b6e8 = 3.0, 0x62bb48 = −2.0,
0x62b7f8 = 0.00130718954248366 (1/765), 0x62b728 = 0.2, 0x62bb70 = −0.2, 0x62bb78 = −40.0,
0x62bb80 = 40.0. Local `off[3]` (doubles) zeroed at 5aed4c..5aed74.

```
mode == 0:                                              ; 5aed82..5aeee4
    swirl_cell(x, y,  80,  8, off)                      ; 5aed8a (push 8 ; push 0x50)
    swirl_cell(x, y, 170,  6, off)                      ; 5aed9d
    swirl_cell(x, y, 280,  7, off)                      ; 5aedb3
    swirl_cell(x, y, 120, −9, off)                      ; 5aedc9 (push −9 ; push 0x78)
    v  = y + off[1]                                     ; 5aedd9 fld [esi]=y ; fadd off[1]
    n1 = n1(v · 0.5)                                    ; 5aede2..5aee53   stored [esp+0xc]
    n2 = n1(v · 0.25)                                   ; 5aee5b..5aeec8
    return (n1 − n2·(−2.0)) · 0.00130718954248366       ; 5aeeca fmul −2 ; 5aeed0 fsubr n1 ; 5aeed8 fmul
  where n1(w): i = trunc(w) ; f = w − i ;               ; _ftol, fisub
               a = P[A(i) & 255] ; b = P[A(i+1) & 255]
               (b − a)·(−((2f − 3)·f·f)) + a            ; = bnoise.rs `n1raw`

mode != 0:
  if mode == 2:                                         ; 5aeefb..5aefbc
    r = sqrt(x·x + z·z)                                 ; 5aeefb..5aef13
    a = r·0.2 − (−2.0)                                  ; 5aef19, 5aef26
    c = cos a ; s = sin a                               ; 5aef31..5aef3b
    off[0] = off[0] − (c·x − s·z)·(−0.2)                ; 5aef41..5aef57 (fsubp ; fmul ; fsubr off[0])
    off[2] = off[2] − (s·x + z·c)·(−0.2)                ; 5aef5b..5aef73 (fxch ×3 ; faddp st(2) ; fsubr off[2])
    y = y − (−40.0)        (written to the caller's buffer) ; 5aef79..5aef81
    swirl_cell(z, y,  80, 8, off)                       ; 5aef22..5aef83 (push ebx=pz, esi=py)
    swirl_cell(z, y, 170, 6, off)                       ; 5aef8b
    swirl_cell(z, y, 120, 9, off)                       ; 5aefa1 (push 9: positive here)
    y = y − 40.0           (written back)               ; 5aefb1..5aefbc
  swirl_cell(x, y,  80,  8, off)                        ; 5aefbe
  swirl_cell(x, y, 170,  6, off)                        ; 5aefd1
  swirl_cell(x, y, 280,  7, off)                        ; 5aefe7
  swirl_cell(x, y, 120, −9, off)                        ; 5aeffd
  swirl_cell(x, y, 320, 12, off)                        ; 5af010 (push 0xc ; push 0x140)
  return noise9(x + off[0], y + off[1], z + off[2], mode)   ; 5af023..5af054 call 0x5acfb0
```

Notes:

- The mode-2 vortices run on (z, y + 40) but the helper always writes `off[0]` and `off[1]`, so the
  z-plane vortices move **x** and y. That is what the code does (the same `off` pointer, `lea eax,
  [esp+0x18]`, is pushed in every call).
- Mode 0 reads y (and x for the vortices) although it is the 1-D mode: the lattice coordinate is the
  displaced y, x only enters through the vortex cells.
- `(y + 40) − 40` stays in the caller's buffer, so y can drift by one ulp per call; the Rust `noise`
  takes the point by value and cannot reproduce that drift between octaves (expected effect far below
  the 1e-9 test tolerance, but it is a real difference).
- A mode word of 3 takes the `mode != 0`, `mode != 2` path and passes 3 on to type 9.
- For negative `v` in mode 0 the truncating lattice gives a negative fraction and the result leaves
  [0, 1] (same property as types 14 / 16, which share `n1raw`).

## 2. Accumulator 7 (0x5af450)

`double f(noise_fn fn, double *buf, int mode, int n)`; a null `fn` returns 0.5 (5af463).
Constants: 0x62bb88 = 0.173, 0x62bb90 = −0.984, 0x62bb98 = −733.0, 0x62bba0 = −523.0,
0x62bba8 = 425.0, 0x62ba98 = 0.6.

```
r = fn(buf, mode)                                   ; 5af470..5af483
if n <= 0: return r                                 ; 5af48d..5af491
repeat n times:                                     ; 5af497..5af505
    ny     = ((x·0.173 − y·(−0.984)) − (−733.0)) · 0.6     ; 5af497..5af4b6 (fsubp ; fsub ; fmul), kept on the stack
    buf.z  = (z − (−523.0)) · 0.6                          ; 5af4bc..5af4ca
    buf.x  = ((425.0 − x·(−0.984)) − y·0.173) · 0.6        ; 5af4cc..5af4ea (fsubr 425 ; fsubp)
    buf.y  = ny                                            ; 5af4ec
    r      = fn(buf, mode) · r                             ; 5af4ee..5af4fd
return r
```

The same spiral as accumulators 5 (0x5af750, scale 0.65, weighted sum) and 6 (0x5af520, scale 0.75,
minimum), with scale 0.6 and a running **product**. Both new coordinates use the old x and y.

## 3. Accumulator 12 (0x5b04f0)

Same signature; null `fn` returns 0.5 (5b0503). Constants: 0x62b7a0 = 0.95, 0x62bc00 = −331.33.

```
r = fn(buf, mode)                                   ; 5b0510..5b0523
if n == 0: return r                                 ; 5b052d
x0 = buf.x                                          ; 5b0533..5b053c (raw 8 bytes)
if n > 0: repeat n times:                           ; 5b0540..5b059c
    buf.x = buf.x·0.95 − (−331.33)                  ; 5b0546..5b055b
    buf.y = buf.y·0.95 − (−331.33)                  ; 5b055d..5b056b
    buf.z = buf.z·0.95 − (−331.33)                  ; 5b056d..5b057b
    v = fn(buf, mode)                               ; 5b057d
    if r < v: r = v                                 ; 5b0580 fld r ; fcomp st(1) ; test ah,1 ; je keep
buf.x = x0                                          ; 5b059e..5b05a8  (only x is restored)
return r
```

Maximum of n + 1 samples. y and z are left moved in the buffer; only x is put back. That matters for
turbulence (the buffer is rotated and reused for the next axis) and for colour mode 7, which reads
the buffer back. (An unordered compare also sets C0, so a NaN `v` would replace `r`; `if r < v` in
Rust differs only in that case.)

## 4. Colour mode 14 (0x5a53be)

Colour routine 0x5a4d60(out, map, tex, colour-in): `esi` = map, `[esp+0x34]` = tex (value t at
+0x20), `[esp+0x2c]` = out. Constants: 0x62b760 = −0.4, 0x62b7c0 = 0.85. Globals: 0x637398 /
0x6373a0 / 0x6373a8 = component A's point x / y / z (written by 0x5a60b0 from the matrix at tex+0xb0),
0x637500 = g500 (texture-space y), 0x637358 = g358 (1 − |n.y|).

```
buf = { [0x637398], [0x6373a8], [0x6373a0] }        ; 5a53be..5a53ff: locals +0x10, +0x18, +0x20 = x, z, y
n = noise9(&buf[0], &buf[1], &buf[2], 2)            ; 5a53f0..5a5409 call 0x5acfb0 → noise9(x, z, y)
w = ([0x637500] − n·(−0.4)) − [0x637358] − [0x637358]   ; 5a540e fmul ; 5a5417 fsubr ; 5a541d, 5a5423 fsub
if w > 0.85: *out = 0xffffff ; return               ; 5a5429 fcomp ; test ah,0x41 ; jne → gradient
else: colour mode 4 (0x5a5446: smooth three-colour gradient 0x5a4bd0 at t)
```

Snow line: white where altitude + 0.4·noise − 2·slope > 0.85, the smooth gradient elsewhere.
`lookup` has no access to the globals today; the snippet adds a `g: &Globals` parameter.

**Open point (existing code).** Colour mode 10 (0x5a5026) builds its buffer with the very same
instructions (x, z, y), but `btexture.rs` mode 10 calls `noise(pm, 9, q0[0], q0[1], q0[2], 2)`.
My reading of the argument order was calibrated on mode 7's jitter (0x5a45a9..0x5a4609), whose
first call comes out as n(x, y, z), matching the verified Rust. So either mode 10 has y and z swapped
in the port, or it was verified on a texture where it does not show. The mode-14 snippet follows the
listing (x, z, y).

## Cross-checks (texmissing_model.py, pure Python, permutation read from the exe)

- Vortex radius: minimum over all 256×256 hash pairs is 11 / 24 / 41 / 17 / 46 for n = 80 / 170 / 280
  / 120 / 320: no zero radius, the disc always fits its cell.
- 200 000 random points (both signs): outside the rim nothing is added; inside, the displaced point
  keeps its distance to the vortex centre to 1e-9 (pure rotation, so the cos/sin signs and the
  `− da` / `− db` terms are consistent); within 0.05 of the rim the displacement is below 5e-9
  (continuous at the rim, so `u = (R − d)/R` has the right orientation).
- Type 8 range over 20 000 points per mode: mode 0 in [0.08, 0.95] for positive lattice coordinates
  (confirms `n1 − (−2)·n2` with 1/765 = 1/(3·255)); modes 1 / 2 in [0.07, 0.89] with mean 0.500.
- Accumulators: 12 ≥ first sample and x restored bit-exactly; 7 between 0 and the first sample.

Not checked: bit-level agreement with Bryce (x87 extended intermediates, `fsin`/`fcos`), and the
per-scene effect. Reference vectors printed by the model (permutation of this exe):

```
type 8  (1.3, 2.7, 0.4)        mode 0 0.5788424019607843   mode 1 0.5907946533681577   mode 2 0.447834666187405
type 8  (55.5, -31.2, 8.1)     mode 0 0.9239639897669981   mode 1 0.44153913725854077  mode 2 0.5082675176159517
type 8  (-140.25, 77.5, 301.0) mode 0 0.32718227765845437  mode 1 0.6011417154488206   mode 2 0.29897110504913194
acc 7,  type 6, mode 2, n 3, (1.3, 2.7, 0.4)    0.12998557127725144   buf after (392.0868688615464, 906.3887334857446, 615.1343999999999)
acc 12, type 6, mode 2, n 3, (1.3, 2.7, 0.4)    0.6865594663327824    buf after (1.3, 947.4337375, 945.461775)
acc 7,  type 6, mode 2, n 3, (55.5, -31.2, 8.1) 0.042519961305337764
acc 12, type 6, mode 2, n 3, (55.5, -31.2, 8.1) 0.6547082435614183
```

These are the model's values, useful to confirm the Rust port equals the model (e.g. in the
`noisetest` example); they are not ground truth from Bryce.

## Where the Rust goes

- `bnoise.rs`: new `swirl_cell` beside `cellular`; arm `8 =>` in `noise`; 8 added to `supported`;
  arms for 7 (merged into `5 | 6` or stand-alone) and 12 in `accumulate`.
- `btexture.rs`: `ACC_OK` gains 7 and 12 (length 12); `lookup` gains `g: &Globals` (five callers in
  `eval`) and arm `14 =>`; 14 added to the four colour-mode lists in `supported` / `approximated`.
- `crates/reborn-app/src/dte.rs` has its own `NOISE_TYPES` list (and `COLOUR_MODES`) for the editor;
  optional.
