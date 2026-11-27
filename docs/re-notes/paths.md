# Objects on paths: Obj_ePathT and C3dPath evaluation (bouncingbal)

Result: Bryce's ball at t = 5 is (1.8949, 1.0807, 1.8949). The model below gives
(1.894902, 1.080665, 1.894902), within 4e-5. The current port gives (1.8958, 1.0771) with uniform
u = t/duration and no TCB.

## 1. The Obj_ePathT track

Channel names table at 0x629dc0, indexed by channel: 0 Obj_eUnused, **1 Obj_ePathT**,
2 Obj_ePosition, 3 Obj_eOrient, 4 Obj_eScale, 5 Obj_eShear, 6 Obj_eOrigin (used at 0x578efe and
0x5790e6). Loader: 0x5c5100 gets track 1 (`lea ecx,[obj+0x114]; call 0x51e910`), then 0x5ccee0.

Record layout (offsets from the record start, big-endian here; the "+156 = 2" in the brief is key 0's word):
* +0 version 1, +4 byte-order word (anything other than 1 means swap), +8 key count (2),
  +0x10 size of the trailing time-map block (0x198 = 408), keys from +0x94 (148).
* Keys are 48 bytes here, matching the port's rule (value length + 44): key k = time f64, word
  (interpolation, 2), 32 bytes, then the value, an **f32 path parameter in node-index units**.
  Key 0: t = 0, value 0.0 (+192). Key 1: t = 5.04 (+196), word 2 (+204), value **5.0** (+240) = the
  last node of a 6-node path (5 segments).
* Time map at +244 (= 652 − 408), read by 0x5cefc0 into a 0x78-byte object (ctor 0x51b660) hung
  on the track at +0x20 (flag +0x24 = 1): +0 version 1, +4 byte order, +8 count (13, at +252),
  points from header + 0x2c (+288), stride 0x1c: x f32, y f32, word (2 = curved), 16 bytes.
  The 13 points run from (0,0) to (1,1).

Evaluation, 0x5182f0 (confirmed in code):
1. Clamp t to [first key time, last key time − 1e-5] (consts 0x627368 / 0x627370).
2. If a time map exists: x = (t − t_first) / length, clamped to [0,1] (0x627300 = 0, 0x627318 = 1),
   then 0x51bf70 maps it: t' = y(x)·length + t_first.
3. Find the key (0x51ce60), frac = (t' − t_k)/(t_k+1 − t_k), interpolate the value.

The time map, 0x51bf70 / segment builder 0x51c660 / coefficients 0x51ccd0 (confirmed):
* x within 1e-10 of 0 or 1 returns the end point. Otherwise find the segment where point.x ≥ x.
  If the point's word has bit 2, the segment is a cubic Bézier P0,H0,H1,P1 in 2D. x is solved with
  the cubic solver 0x5e1900, the root in [0,1] is kept, y comes from 0x51be80 and is clamped to [0,1].
  Without the bit the segment is linear.
* Handles use the constant 0.4 (0x6275d8) and CMath::sqrtinv (IAT 0x63c724):
  dx = x1 − x0. With a previous point: V = (P0 − Pprev)·dx + (P1 − P0)·(x0 − xprev), and
  H0 = P0 + 0.4·dx·V/|V|. At the last segment H1 = P1 + 0.4·dx·unit(H0 − P1) (0x51c86c).
  The inner in-handle (0x51c8fe) is decoded by symmetry only (inferred).
* bouncingbal: x = 5/5.04 = 0.992063 gives y = 0.991620, t' = 4.99777.

Value between keys: **linear** (s = 5·0.991620 = 4.958102), checked numerically only. Bryce's
two-key midpoint Bézier from the general track rule would give 4.938, which is wrong here. The
code path that makes this track linear is not traced.

## 2. Path curve, C3dPath (vtable 0x629de0, object 0xc40 bytes)

* The node list is at path+0xb34 (array +0x10, count +0xb4). Nodes in memory are 0x68 bytes:
  xyz f64, then **T +0x18, C +0x1c, B +0x20** (f32), and flags +0x60 (bit 1 means curved, read at 0x57df31).
  The file node (100 bytes from record 0x2bc) has the same f32s at +24/+28/+32.
  **bouncingbal has T = 0.96 at nodes 1 and 3 (the bounces).**
* Parameter s at path+0xbf0 (f64). Segment i = ftol(s) (0x61fba0), f = s − i, read at 0x579ae3.
  The segment builder is 0x57ddd0 and the point evaluator 0x57cb20 (de Casteljau, f32 f; it is
  linear between 0xb78 and 0xbc0 when path+0xb30 bit 2 is clear). Parameterisation is **uniform per
  segment**, with no arc length.
* Controls are stored at 0xb78 (P0), 0xb90 (H0), 0xba8 (H1), 0xbc0 (P3). This is Kochanek–Bartels with **0.25**
  (0x629ffc; constants 1.0 at 0x629ff8, −1.0 at 0x629f9c), decoded at 0x57e43d..0x57e4a5:
  * out(p) = 0.25(1−T)[(1+C)(1+B)(p−prev) + (1−C)(1−B)(next−p)]
  * in(p)  = 0.25(1−T)[(1−C)(1+B)(p−prev) + (1+C)(1−B)(next−p)]
  * End node p (neighbour q, h = q's handle on this segment):
    p + a(q−p) + a(1+C)(h−q), with a = T + 0.25 (0x62a000 = −0.25; 0x57e6ce, 0x57e7c2).
* For bouncingbal's last segment: P0 = N4, H0 = N4 + 0.25(N5 − N3), H1 = N5 + 0.25(N4 − N5) + 0.25(H0 − N4).
  The port's (next−prev)/4 end tangent is wrong. A best fit along this curve gives f = 0.95808,
  and the time map predicts 0.95810.

## 3. Linked child position

The ball centre equals the path point exactly (path t1 + t2 = 0 with identity matrices, so path
space is world space here). The sphere's own t2 (2.49, −1.69, 2.49) does **not** enter. Whether
there is a tangent-aligned frame (orientation) cannot be tested on a sphere. Inferred: the child's
position is replaced by the placed path point.

## Check script

```python
import numpy as np
N=np.array([(-3.16998,4.75947,-3.16998),(-1.85132,1.01907,-1.85757),(-0.69567,3.90512,-0.69567),
            (0.20446,1.02065,0.20446),(1.02425,2.86134,1.02425),(1.91055,1.01808,1.91055)]); T=[0,.96,0,.96,0,0]
W=np.array([(0,0),(.13961777,.11914343),(.19225787,.19100314),(.21250406,.24130493),(.39471981,.40658236),
 (.44735989,.42814028),(.49595076,.47125608),(.57288635,.56467378),(.58908325,.62216151),(.71460962,.773067),
 (.76320052,.79462487),(.8158406,.82336879),(1,1)])
u=lambda v:v/np.linalg.norm(v)
P0,P1,Pp=W[11],W[12],W[10]; dx=P1[0]-P0[0]
H0=P0+.4*dx*u((P0-Pp)*dx+(P1-P0)*(P0[0]-Pp[0])); H1=P1+.4*dx*u(H0-P1)
B=lambda p,a,b,c,d:(1-p)**3*a+3*p*(1-p)**2*b+3*p*p*(1-p)*c+p**3*d
lo,hi,x=0,1,5/5.04
for _ in range(60):
    m=(lo+hi)/2; lo,hi=(m,hi) if B(m,P0,H0,H1,P1)[0]<x else (lo,m)
s=5*B(lo,P0,H0,H1,P1)[1]; i=int(s); f=s-i            # s = 4.958102
out=lambda k:.25*(1-T[k])*(N[k+1]-N[k-1])
h0=N[i]+out(i); h1=N[i+1]+.25*(N[i]-N[i+1])+.25*(h0-N[i])   # last node: end rule, a = T+0.25
print(s,B(f,N[i],h0,h1,N[i+1]))                        # (1.894902, 1.080665, 1.894902)
```

## Port changes implied (not made)

The port's `path_point` (br3.rs ~2394) needs TCB per node with the 0.25 rule, the end-node rule
a = T + 0.25, and s in node units from the PathT track (time map applied, linear value), not
u = now/duration.
