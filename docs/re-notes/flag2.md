# Material flag 2: pass-through surface with path-length opacity (tracer 0x5e55fb, 0x5e79e0)

Static analysis of `workdata/disasm/bryce.dis` plus constants read from `Bryce 3D.exe` (image base
0x400000). Tags: **[C]** confirmed from the quoted instructions, **[I]** inference.

Names: `ctx` = ray context (`esi` in the tracer 0x5e3f40). `S` = shading sample at `[esp+0x118]`
(S+0 = material flag word, S+0x60 = transparency T f64). `child` = the continuation ray context the
tracer builds at `[esp+0x2a8]` (so `[esp+0x2a8+X]` = child+X). `O` = hit object `ctx+0x88`.
`t_mat` = material float mem 0x2a8 (file 700, the material's transparency value).

"Flag 2" means the value 2 (`test byte ptr [esp+0x118], 2` at 0x5e55fb), i.e. bit 1 of the flag word.
[I] Most likely Bryce's "Fuzzy" surface option: the result is a surface whose opacity grows with
the length of the path through the object, so edges fade out.

## 0. Constants

| addr | f64 | use |
|---|---|---|
| 0x62c9a8 | 0.0 | zero tests / clamp |
| 0x62c998 | 1.0 | clamp, 1 − x |
| 0x62ca08 | 2.0 | bbox normalisation 2/size; base of k |
| 0x62ca18 | 0.5 | k |
| 0x62ca40 | 1.8 | k |
| 0x62ca48 | 3.0 | k upper clamp |
| 0x62ca50 | −1.0 | (t_mat − (−1)) term |
| [0x63c4c4] | LREAL_INF (Axiom import) | child tmax |
| literal 0x3f1a36e2_eb1c432d | 1e-4 | child tmin (0x5e565d/0x5e5665) |

## 1. Which hit does what: the parity counter (vfunc +0x168) [C]

* Primitive vtables put `0x532f40` at +0x168: `mov eax,[ecx+0x890]; and eax,1; ret 4`. It is the
  parity of a per-object counter, **not** a geometric test.
* The tracer increments that counter around the continuation trace: 0x5e5734 `inc dword ptr
  [eax+0x890]` (eax = ctx+0x88) before `call 0x5e3f40` at 0x5e5793, 0x5e579e `dec` after.
* So for a ray R0 that hits closed object O from outside: inside R0's tracer the count is 0;
  R0's continuation R1 runs with count 1, so when R1 hits O's far side the vfunc returns 1.
  **al == 1 means "this ray is already inside O" = the exit (far) surface**, al == 0 = the entry
  (near) surface. (The brief said the al==1 case is the entry; the counter says it is the hit made
  from inside. A gdb pair "parent colour == child colour" would be R1 (exit hit) and R2 (beyond).
  Worth re-checking against the ray tree labels.)
* Vfunc +0x17c ("is a closed volume"): `0x5b8fa0 = mov al,1; ret` in most primitive vtables
  (sphere vtable 0x62aec0, 0x627c30, 0x6280e0, 0x628330, 0x628528, 0x628728, 0x628940 [cylinder,
  depth vfunc 0x5496d0], 0x628b60, 0x628d30, 0x62a370, 0x62a5a0, 0x62acd0, 0x62b0d0, 0x62be28,
  0x62c0f8); `0x5794f0 = xor al,al; ret` in 0x627eb0, 0x629de0, 0x62a170, 0x62b2c0, 0x62b4c0
  (these also have +0x168 = 0x532f30 = always 0; 0x627eb0's bbox 0x636eb8 has y extent 0, i.e. a
  flat primitive [I] plane/disc/square/terrain-like); 0x6290c0 uses 0x551600 = `([ecx+0xb60] & 0x3f)
  != 0`. Vtables found by scanning .rdata for code-pointer arrays (`workdata/notes/flag2/vt.py`).
* Vfunc +0x184 = local bounding box (min f64x3, max f64x3). Sphere 0x59b0a0 → 0x6371d0 =
  [−1,1]³ (initialised at 0x59a560); cylinder 0x547a70 → 0x636fe0 = [−1,1]³; 0x532f50 → 0x636e88 =
  [−1,1]³; 0x534fb0 → 0x636eb8 = [−1,1]×[0,0]×[−1,1].

## 2. The continuation ray (0x5e55fb..0x5e5793) [C]

```
0x5e5603  a = 1.0                       ; [esp+0xb0], set for EVERY material before the flag test
0x5e55fb  if !(S.flags & 2) goto 0x5e596e
0x5e562a  w = (1,1,1) f32               ; [esp+0x14..0x1c]
0x5e5642  range = {tmin = 1e-4, tmax = *LREAL_INF}   ; [esp+0x44], [esp+0x4c]
0x5e566d  0x5e7890(ctx, &ctx.218, &ctx.219, &medObj, &medSub)   ; §4
0x5e567a  if !O->vfunc17c():            ; not a closed volume: the ray stays in its current medium
              medObj = ctx.128; medSub = ctx.12c
0x5e56cb  child = RayCtx(parent = ctx, origin = &ctx.hitpoint(+0x138), dir = &ctx.dir(+0x18),
                         &w, &w, &range, medObj, medSub, ctx.134)
```
0x5e3ce0 argument mapping (ret 0x24): arg1 → child+0xc8 (parent), arg2 → +0x00 origin (6 dwords
copied, 0x5e3ce8..0x5e3d10), arg3 → +0x18 direction (via 0x40a830, a 24-byte copy), arg4 → +0xd8
f32x3, arg5 → +0xe4 f32x3, arg6 → +0x40 (tmin, tmax) and +0x50 = tmax, arg7/arg8 → +0x128/+0x12c
medium, arg9 → +0x134; depth +0xf0 = parent+1 (0x5e3e48); colour +0x21c = 0.

So: **origin = the hit point exactly (no offset), direction unchanged, tmin = 1e-4, tmax = ∞,
weights (1,1,1)**. Then 0x5e56d0..0x5e5725 copy ctx+0x68..+0x84 into child+0x68..+0x84 (overwriting
the constructor's origin copy at +0x70 with the parent's, [I] the primary-ray origin and +0x68 the
accumulated distance used by haze), 0x5e572c child+0x98 = 0, 0x5e5785 child+0x130 = ctx+0x130.
Around the trace the medium stack is updated (§4): 0x5e5743..0x5e577a before, 0x5e57ad..0x5e57e4
after. No depth test is done in this block [I] (the child tracer may stop on depth itself).

## 3. After the trace (0x5e57f2)

### 3a. Exit surface: al == 1 (ray was inside O) [C]

```
0x5e5800..0x5e5846  e = ctx
                    loop: p = e.parent(+0xc8); stop if p == 0 or p.dir != ctx.dir (3 exact f64 compares)
                          if p.obj(+0x88) == ctx.obj: e.flag98 = 1; e.pA0 = ctx.hitpoint; stop
                          e = p
0x5e5885            ctx.colour(+0x21c) = child.colour([esp+0x4c4])
                    return                         ; no local shading, haze or volume compositing
```
The marked ray `e` is the child of the ray that hit O's entry surface, i.e. the continuation that
started at the entry point; +0xa0 receives the exit point. Rays hitting other objects in between
(nested objects, same direction) are skipped by the walk.

### 3b. Entry surface: al == 0 (0x5e58b0) [C]

```
0x5e58c6  a = S.T ([esp+0x178]);  S.T = 0          ; surface treated as opaque from here on
0x5e58ea  q = child.flag98 == 1 ? &child.pA0 (esp+0x348) : &child.hitpoint (esp+0x3e0)
0x5e58fa  obj = [esp+0x60]                         ; [I] the hit object O (also passed as material owner)
0x5e5902  if obj->vfunc17c() == 1:
0x5e5929      a = 0x5e79e0(p = &child (its origin = entry point), q, obj, obj, T = a)
          else:
0x5e5930      a = 1 − T
0x5e5944  [esp+0xb0] = a                           ; a = opacity of the fuzzy surface
0x5e5959  B = child.colour  ([esp+0x10c..0x114] = [esp+0x4c4..0x4cc])
          → shading continues at 0x5e596e
```
So q is the exit point of O when the continuation chain reached it with the same direction;
otherwise (e.g. continuation stopped at something else that changed direction) the child's own
hit point. [I] If the child hit nothing, child+0x138 is whatever the child left there (not checked).

## 4. 0x5e7890: medium bookkeeping (thiscall ecx = ctx; args p1,p2,p3,p4; ret 0x10) [C]

```
*p1 = *p2 = 0; *p3 = *p4 = 0
if !O->vfunc168(ctx):                      ; entering O (0x5e798e)
    *p1 = 1   (ctx+0x218 "entering")
    *p3 = O; *p4 = ctx+0x8c               ; new medium = the hit object
else:                                      ; leaving O
    *p2 = 1   (ctx+0x219 "exiting")
    cur = O
    for r = ctx; r; r = r.parent(+0xc8):
        if r.obj != cur: continue
        m = r.medium(+0x128); s = r+0x12c
        if m == cur: continue
        if m == 0 or m->vfunc168(ctx): *p3 = m; *p4 = s; return   ; still inside m (or none)
        cur = m                                                   ; already left m too: keep looking
    ; chain exhausted: use global medium stack 0x637a18 (count +0x10, 16-byte entries at +8)
    i = top index (0x5e25a0); if empty → (0,0)
    e = entry i−1 (0x5e25c0); if none → (0,0) else (*p3,*p4) = (e.obj, e.sub)
```
Medium stack: 0x5e23e0 = push (obj, sub) (grows by 10 entries), 0x5e24f0 = remove the topmost
matching (obj, sub). Tracer use around the continuation trace: after the `inc`, vfunc168 true →
push, false → remove; after the `dec` the same test again. With the parity counter this pushes O
while the child is inside O (entry hit) and removes it while the child is outside (exit hit), and
restores the previous state afterwards.

## 5. 0x5e79e0: opacity from the path length through the object [C]

Plain stdcall (ecx is overwritten at 0x5e79f2 before any use), `ret 0x18`, 6 dwords of args:
`(f64* p, f64* q, Object* matOwner, Object* shape, f64 T)`. The tracer passes
`(&child, q, O, O, S.T)`; the shadow path passes `(rayAtEntry, &ctx.hitpoint, O, O, S.T)`.

```
bb = shape->vfunc184()                             ; 0x5e79f4, {min[3], max[3]} f64
for axis i: size = bb.max[i] − bb.min[i]           ; 0x5e79fc / 0x5e7a30 / 0x5e7a65
            s[i] = (size == 0) ? 1.0 : 2.0 / size  ; → [esp+0x1c], [esp+0x14], [esp+0xc]
X = shape+0x168                                    ; transform block
if !(X.flags(+0xf8) & 4):                          ; 0x5e7aa9, lazily cached
    X.M(+0x280) = inverse(X.worldMatrix())         ; 0x604cb0 then 0x5c8a60 (1/det · adjugate) [I]
    X.flags |= 4                                   ; copies 0x60 bytes (3x3 + translation, f64)
P = transform(M, p) ⊙ s                            ; 0x5e7af2 (0x5c8c00: row vector p·R + t), 0x5e7af7..
Q = transform(M, q) ⊙ s                            ; 0x5e7b6d, 0x5e7b72..
d = sqrt(|Q − P|²)                                 ; 0x5e7b99..0x5e7bca (CMath::sqrt_)
t = (f32) matOwner->material(+0x88c)->[+0x2a8]     ; t_mat, 0x5e7bd0..0x5e7be6
k = 2.0 − (0.5 − t)·1.8 = 1.1 + 1.8·t              ; 0x5e7bea..0x5e7bfa
k = clamp(k, 1.0, 3.0)                             ; 0x5e7c00..0x5e7c26
x = min((d / k)², 1.0)                             ; 0x5e7c2c..0x5e7c49
if T == 0:  r = 1 − x                              ; 0x5e7c4f..0x5e7c63
else:       r = 1 − x + (T − t)·(t + 1)            ; 0x5e7c6b..0x5e7c8c (t − (−1.0))
r = clamp(r, 0, 1)                                 ; 0x5e7c8e..0x5e7cc4
return 1 − r                                       ; 0x5e7ca3 / 0x5e7cca
```
No loop and no texture sampling: it is a closed form in the length of the segment p→q measured in
the shape's local frame, normalised so the local bbox spans 2 units per axis (the [−1,1]
primitives are unchanged; a unit sphere's diameter is 2). Through the centre of a sphere with
t_mat = 0.5: k = 2, d = 2 → x = 1 → fully opaque; a chord of length 1 → x = 0.25.
Without transparency textures T = t_mat (br3-format: S+0x60 = min(1, 1 − v + t_mat)), so the
correction term vanishes and the opacity is simply x. T only shifts it when a texture changes T.

## 6. What the tracer does with a (0x5e596e .. return) [C]

* 0x5e596e.. normal local shading with S.T = 0 (shader `call [ebx+4]` at 0x5e59f0 writes ctx+0x21c),
  reflections etc. (0x5e5a02..0x5e6689; nothing there reads S+0x60 per a grep of `[esp+0x178]`).
* 0x5e6696 haze / ground fog 0x594620 on the local colour.
* 0x5e669b..0x5e6743: `if a != 1.0` (exact compare with 0x62c998):
  `C = B + a·(C − B)` per channel, C = ctx+0x21c (`edi = [esp+0x60]`, which holds &ctx+0x21c since
  0x5e599b), B = [esp+0x10c..0x114] (the continuation colour). For non-flag-2 materials a = 1.0
  from 0x5e5603, so nothing happens.
* 0x5e674c: the flag-8 transmission lerp needs S+0x60 > 0 (0x5e675a..0x5e6782); S.T was zeroed, so
  for flag-2 entry hits it never runs.
* 0x5e69c9..0x5e6a5d: interior volume layer composited over C (`C += A·(V − C)` or additive), then
  return. This uses the medium the ray arrived through, not O.

## 7. Implementable pseudo-code

```
trace(ray):
    hit = intersect(ray)  ...  S = shade_sample(hit)
    a = 1.0
    if S.flags & 2:
        oldMedium = ray.medium
        entering = (O.parity == 0)                        # vfunc168 = O.counter & 1
        newMedium = entering ? O : enclosing_medium(ray)  # 0x5e7890
        if !O.closed: newMedium = oldMedium               # vfunc17c
        child = Ray(origin = hit.p, dir = ray.dir, tmin = 1e-4, tmax = INF,
                    parent = ray, depth = ray.depth + 1, medium = newMedium)
        O.counter++; update medium stack; B = trace(child); O.counter--; restore stack
        if !entering:                                     # far surface seen from inside
            mark: walk parents with the same dir; at the first parent whose obj == O,
                  set its child-in-chain .exitPoint = hit.p
            return B
        T = S.T; S.T = 0
        if O.closed:
            q = child.exitPoint if set else child.hit.p
            a = fuzzy_opacity(p = hit.p, q, O, T)         # §5
        else:
            a = 1 − T
    C = local_shading(S) (+ reflections) ; C = haze(C)
    if a != 1: C = B + a·(C − B)
    (flag-8 transmission skipped because S.T = 0)
    C = composite_interior_volume(C)
    return C

fuzzy_opacity(p, q, O, T):
    s = 2 / bbox_size(O.localBBox)  (per axis, 1 where size == 0)
    d = |(toLocal(q) − toLocal(p)) ⊙ s|
    t = O.material.transparency (mem 0x2a8)
    k = clamp(1.1 + 1.8·t, 1, 3)
    x = min((d/k)², 1)
    r = (T == 0) ? 1 − x : 1 − x + (T − t)(t + 1)
    return 1 − clamp(r, 0, 1)
```

## 8. Shadow rays (0x5e4eb2..0x5e4fe6, for reference) [C]

Same flag test on S at 0x5e4eb2. Factor f = 1.0 (0x5e4ec9) and filter (1,1,1). If O is closed and
the shadow ray is not inside it (entry), f stays 1 (0x5e4f15 → 0x5e4fd9). Otherwise (exit hit, or
non-closed object): T = S.T, S.T = 0; walk parents while they are shadow rays (+0xc1) to find the
child of the ray that hit O (`ebx`, default ctx itself); a = 0x5e79e0(ebx (its origin = entry
point), &ctx.hitpoint, O, O, T) for closed objects, else 1 − T; then
f = 1 − a·(1 − t_mat) (0x5e4fc3..0x5e4fd1, `edi` = material). f is multiplied by the absorption
[esp+0x70] and, at 0x5e50f5, into ctx+0x228 (shadow transmittance).

## 9. Uncertainties

* Which hit is "entry" in the gdb ray tree: by the parity counter the colour copy (al == 1) is the
  far surface; the entry surface gets the lerp. Re-check with the ray tree.
* `[esp+0x60]` = hit object at 0x5e58fa is inferred (it is used as object for vfunc17c and +0x88c
  material, and later reused as &ctx+0x21c).
* 0x5c8a60 is read as a matrix inverse (1/det × cofactors); the cached matrix is used as
  world → local.
* If the continuation chain does not reach O's far side with an unchanged direction, q = child's
  own hit point (possibly not on O); if the child hit nothing, q is undefined here.
* The material type name ("Fuzzy") for flag 2 is a guess.
