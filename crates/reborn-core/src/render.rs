//! The raytracer: shading, shadows, reflection, refraction and antialiasing.

use crate::scene::{Ray, Scene};

thread_local! {
    /// Path length and eye point carried into a flag-2 continuation ray: the child context copies
    /// ctx+0x68..0x84 (distance, eye) from its parent (0x5e3e8d..), so its haze runs from the eye.
    static HAZE_FROM: std::cell::Cell<(f32, Option<Vec3>)> = const { std::cell::Cell::new((0.0, None)) };
    /// The accumulated weight of the ray being traced (product of the reflection / transmission weights
    /// that led to it; white for a camera ray). Bryce spawns a reflected or a transmitted ray only while
    /// the mean of this times the child's own weight is above 0.001 (0x5e5ecb..0x5e5ee3 and
    /// 0x5e6480..0x5e6498: sum of the three channels x 0.333333 [0x62c9f8] compared with 0.001 [0x62ca10]).
    /// gdb ray tree with weights, torusballet pixel (440, 300) (workdata/diskw.sh): the floor hit at
    /// (-1.46601450, 0.00097656, 1.44120298) on a depth-5 ray reached through weights (0.7454, 0.4443,
    /// 0.4823) x 0.2507 x 0.1042 x 0.2222 x (0.8935, 0.5326, 0.5782) has no reflected child (x 0.3137:
    /// mean 0.00072) and returns (1.0679, 0.3400, 0.0026); another depth-5 hit, reached through 0.7754 and
    /// (0.7282, 0.4341, 0.4712) instead, spawns its depth-6 child (mean 0.0044). Ours reflected at the
    /// floor (local threshold 0.005 on the weight alone): (1.0788, 0.3504, 0.0121).
    /// REBORN_NOWEIGHTCUT keeps the local threshold.
    static RAY_W: std::cell::Cell<Vec3> = const { std::cell::Cell::new(Vec3::ONE) };
    /// The media the ray travels in, innermost last (Bryce's per-ray inside list): a transmitted or
    /// straight-continuation child of a hit that enters object X has X pushed, one that leaves X has it
    /// removed. Used for the refraction ratio n(innermost before) / n(innermost after).
    static MEDIA: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The index of the medium a ray travels in when it is not the one its hit tells: the ray behind a
    /// volume (a visible light's cone) carries the volume's (see trace_volume); a transmitted child clears it.
    static CUR_IOR: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    /// Set by trace_volume for trace_volume_exact: where the march ends when an object stands inside the volume.
    static MARCH_END: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    /// Set by trace_volume for trace_volume_exact: an object stands inside the volume on this ray.
    static INNER_OBJ: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The volume a ray is still in when it meets an open shape's volume, which it goes through unchanged
    /// (`open_shape`).
    static STILL_IN: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// Set for trace_volume by its caller: the haze path before the volume's ray (length, origin).
    static VOL_HAZE: std::cell::Cell<Option<(f32, Vec3)>> = const { std::cell::Cell::new(None) };
    /// The volume whose march produced the current continuation ray (not marched again from inside).
    static MARCHED: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Set while REBORN_PIXPROBE re-traces its pixel: trace prints its shading terms.
/// The Render Report's counts of one render (Bryce's reportrender.dat window): pixels, pixels the
/// antialiasing sweep took, rays traced from the eye or spawned by a hit (Bryce's "Primary Rays":
/// 172800 + 7 x 958 = 179506 on the original's empty start-up document), shadow rays, and the
/// rays that met something or nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct RayCounts {
    pub pixels: u64,
    pub antialiased: u64,
    pub primary: u64,
    pub shadow: u64,
    pub hits: u64,
    pub misses: u64,
}

/// How many rows of the picture being rendered are begun, for a film's progress.
pub static ROWS_DONE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Set to have the next `render` keep its counts in `LAST_COUNTS`.
pub static WANT_COUNTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The counts of the last render made with `WANT_COUNTS` set.
pub static LAST_COUNTS: std::sync::Mutex<Option<RayCounts>> = std::sync::Mutex::new(None);

/// A point of a volume to be lit as a surface: the object, the normal and the material.
type LitPoint = (usize, Vec3, std::sync::Arc<Material>);

thread_local! {
    /// The next `trace_surface` lights this point, at distance 0 on its ray, and returns its colour
    /// alone: no haze, nothing behind (the light loop 0x5e2680 called by the march 0x5e8610).
    static LIT_POINT: std::cell::RefCell<Option<LitPoint>> = const { std::cell::RefCell::new(None) };
    /// Whether the march is for a shadow ray, which wants its opacity only.
    static SHADOW_MARCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

thread_local! {
    /// Rays of the pixel being traced on this thread: primary, shadow, hits, misses.
    static RAYC: std::cell::Cell<[u32; 4]> = const { std::cell::Cell::new([0; 4]) };
}

fn ray_count(k: usize) {
    RAYC.with(|c| {
        let mut v = c.get();
        v[k] = v[k].wrapping_add(1);
        c.set(v);
    });
}

fn shadow_count(hit: bool) {
    ray_count(1);
    ray_count(if hit { 2 } else { 3 });
}

/// `f` run with this thread's ray counts from zero; its result and the counts.
fn counted<R>(f: impl FnOnce() -> R) -> (R, [u32; 4]) {
    RAYC.with(|c| c.set([0; 4]));
    crate::scene::TESTC.with(|c| c.set([0; 2]));
    let r = f();
    let mut n = RAYC.with(|c| c.get());
    // Hits and misses as Bryce counts them: per object tested, not per ray (Scene::test_counts).
    // REBORN_REPORT_PERRAY: one per ray, as before.
    if crate::scene::COUNT_TESTS.load(std::sync::atomic::Ordering::Relaxed) {
        let t = crate::scene::TESTC.with(|c| c.get());
        n[2] = t[0];
        n[3] = t[1];
    }
    (r, n)
}

static SHADE_PROBE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turn the per-hit shading printout on or off (examples/tracepx).
pub fn set_shade_probe(on: bool) {
    SHADE_PROBE.store(on, std::sync::atomic::Ordering::Relaxed);
}

use crate::material::Material;
use glam::Vec3;
use rayon::prelude::*;

/// Bryce's ray depth limit: the tracer skips reflection and transmission when the ray's depth
/// (ctx +0xf0) reaches [[ctx+0x38]+0x8c] (0x5e59f6 `cmp eax,[ebp+0x8c]; jae 0x5e6689`). gdb reads 6
/// there in syncrovelo and materials1, and rays reach depths 0..6. REBORN_MAXDEPTH overrides it.
pub fn bryce_max_depth() -> u32 {
    std::env::var("REBORN_MAXDEPTH").ok().and_then(|v| v.parse().ok()).unwrap_or(6)
}

pub struct RenderSettings {
    pub width: usize,
    pub height: usize,
    /// Antialiasing samples per side (n×n per pixel). 1 = Bryce's normal render, 3+ = "Fine Art".
    pub aa: usize,
    pub max_depth: u32,
}

thread_local! {
    static CROP: std::cell::Cell<Option<[usize; 4]>> = const { std::cell::Cell::new(None) };
}

/// The next `Scene::render` on this thread makes only these pixels (left, top, right, bottom);
/// the others are black.
pub fn crop(r: Option<[usize; 4]>) {
    CROP.with(|c| c.set(r));
}

fn reflect(d: Vec3, n: Vec3) -> Vec3 {
    d - n * 2.0 * d.dot(n)
}

fn refract(d: Vec3, n: Vec3, eta: f32) -> Option<Vec3> {
    let cos_i = -d.dot(n);
    let k = 1.0 - eta * eta * (1.0 - cos_i * cos_i);
    if k < 0.0 { None } else { Some(d * eta + n * (eta * cos_i - k.sqrt())) }
}

fn schlick(cos: f32, ior: f32) -> f32 {
    let r0 = ((1.0 - ior) / (1.0 + ior)).powi(2);
    r0 + (1.0 - r0) * (1.0 - cos).powi(5)
}

/// Texture globals for a volume sample. Bryce's channel call in the march (0x5e82eb -> 0x561a30) sets the
/// texture globals like a surface hit (0x5b10c0: altitude = the texture point's y, ...); gdb on
/// materialscompleted's fire at (2.588, 0.699, 0.401): S+4 = (1, 0.9725, 0.6941), ours with the globals
/// (1, 0.9725, 0.698), with default globals (1, 0.839, 0.012). REBORN_VOLNOGLOBALS keeps the defaults.
fn vol_globals(tp: [f64; 3]) -> crate::btexture::Globals {
    if crate::envflag::flag("REBORN_VOLNOGLOBALS") {
        crate::btexture::Globals::default()
    } else {
        crate::material::globals(Vec3::Y, tp)
    }
}

/// Scale that maps an object's local box onto Bryce's [−1, 1] box (0x5e79fc..: s = 2/size), for the
/// closed primitives whose vfunc +0x17c returns 1; None for open shapes (planes, faces, terrains, meshes).
fn fuzzy_closed_scale(shape: &crate::scene::Shape) -> Option<f32> {
    use crate::scene::Shape;
    match shape {
        Shape::Sphere { radius, .. } => Some(1.0 / radius),
        Shape::Cube { min, max } => {
            let e = (*max - *min).max_element();
            (e < 1e3).then(|| 2.0 / e)
        }
        Shape::Cylinder | Shape::Cone => Some(2.0),
        Shape::Torus { ring, tube } => Some(1.0 / (ring + tube)),
        _ => None,
    }
}

/// Where a shadow ray starts: 1e-4 off the hit point. gdb (workdata/raytree2p.sh), sulfurplanet pixel
/// (60, 380): terrain hit (−1.96435876, 0.13375385, −9.43506286), shadow ray origin (−1.96433065,
/// 0.13366445, −9.43502796), 1.00e-4 away along (0.281, −0.894, 0.349); with the sun 2.3° up the ray is
/// stopped 0.018 further at (−1.948, 0.134, −9.444) and the hit keeps (0.2300, 0.0242, 0). Ours lifted the
/// start 1e-3 along the normal, cleared that ridge and lit the point (0.4579, 0.1571, 0). The side is still
/// ours (along the shading normal; Bryce's vector there points into the surface, toward the light's side
/// of the facet); a cloud plane seen from below keeps its self-shadow either way (pixel (242, 243): no
/// sun term in Bryce). The step grows with the coordinates' size (single precision).
/// REBORN_SHADOWSTART=normal restores 1e-3, =ray starts along the ray.
fn shadow_start(p: Vec3, n: Vec3, d: Vec3) -> Vec3 {
    let eps = (1e-4f32).max(p.abs().max_element() * 2e-6);
    match std::env::var("REBORN_SHADOWSTART").as_deref() {
        Ok("normal") => p + n * 1e-3,
        Ok("ray") => p + d * eps,
        _ => p + n * eps,
    }
}

/// How far along its direction a secondary ray starts from the hit point. Bryce's child rays start at the
/// hit itself with a minimum distance of 1e-4 (the tracer's child context copies ctx+0x138), so a surface
/// 1e-3 further on is still met. gdb ray tree on animatecamera's Render to Disk (workdata/disktreep.sh
/// animatecamera 437 155): at the shoreline the refracted ray from the water surface (2.19345038,
/// 0.08789062, -2.90414158) meets the terrain at (2.19394697, 0.08714472, -2.90358988), 0.00105 on, colour
/// (0.4599, 0.4159, 0.2983); ours started 1e-3 along, missed it by the intersection minimum and went on to
/// the seabed, (0.2066, 0.2754, 0.1495). Zero here (our intersections have the same 1e-4 minimum), with a
/// start that grows with the coordinates where single precision cannot hold the hit point that closely.
/// REBORN_CHILDOFF=<distance> sets a fixed start (1e-3 was the old one).
fn child_off(p: Vec3) -> f32 {
    if let Some(v) = std::env::var("REBORN_CHILDOFF").ok().and_then(|v| v.parse::<f32>().ok()) {
        return v;
    }
    // From a mesh hit (meshes are solved in doubles, so the start needs no slack): at the hit itself, see
    // lane_off. REBORN_LANEOFF keeps the offset.
    if LANE_MESH.with(|c| c.get()) && !crate::envflag::flag("REBORN_LANEOFF") {
        return 0.0;
    }
    let e = p.abs().max_element() * 2e-6;
    if e > 5e-5 { e } else { 0.0 }
}

thread_local! {
    /// Open flag-2 entry hits on the current ray chain: object, ray direction, exit point once marked.
    static FUZZ_EXIT: std::cell::RefCell<Vec<(usize, Vec3, Option<Vec3>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    /// The object a shadow ray starts inside, set by the caller for the next shadow walk.
    static SHADOW_IN: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// The shadow ray's inside object came from the mesh fallback (Scene::enclosing_solid): a lamp's ray
    /// that reaches the lamp then pays nothing for the stretch (see transmit).
    static SHADOW_IN_MESH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What a shadow ray pays for the stretch it travelled inside a transparent solid (0x5e4154..0x5e44e1 set
/// the pair, 0x5e4fe2..0x5e5012 apply it at a transparent hit and 0x5e45f7..0x5e464b when the ray meets
/// nothing): T × dim and filter × f, with f the interior colour (white with flag 8) and dim = max(1 −
/// u·0.02·d, 1 − u) at a hit d away, 1 − u on a miss, u = 1 − e^(−2·(ior − 1)) (ior taken as 1 with flags
/// 2, 4, 0x100, 0x200, 0x400). gdb ray tree, thelight's glass (ior 1.01): shadow rays that start inside it
/// and meet nothing come back with T 0.9802 = e^(−0.02). The 0x4000 / 0x8000 variants of f are left out
/// (such materials pay nothing here). Whether a hit enters the object is decided by containment just past it:
/// our cube hits always carry a normal that faces the ray. REBORN_NOSHADOWIN turns it off.
fn shadow_inside_cost(m: &Material, d: Option<f32>) -> (f32, Vec3) {
    if m.volume.is_some() || m.bflags & 0xc000 != 0 || crate::envflag::flag("REBORN_NOSHADOWIN") {
        return (1.0, Vec3::ONE);
    }
    let f = if m.bflags & 8 != 0 { Vec3::ONE } else { m.interior };
    let ior = if m.bflags & 0x706 != 0 { 1.0 } else { m.ior_raw };
    let dim = if ior > 1.0 {
        let u = 1.0 - (-2.0 * (ior - 1.0)).exp();
        match d {
            Some(d) => (1.0 - u * 0.02 * d).max(1.0 - u),
            None => 1.0 - u,
        }
    } else {
        1.0
    };
    (dim, f)
}

/// The object a shadow ray is inside after crossing `obj`'s surface. Bryce keeps count per object (the
/// inside list, counter at object +0x890) and does not look at the geometry: a crossing of the object the
/// ray is in leaves it, any other crossing enters, so a ray that starts inside a solid it was not known to
/// be in "enters" it where it really leaves and pays the inside cost when it then meets nothing. gdb,
/// torusballet pixel (440, 300) (workdata/disklight.sh, shadowlist.sh): the camera ray's hit on the outside
/// of a glass torus at (2.976622, 1.995509, -0.147233), lamp behind the glass: the shadow ray starts 1e-4
/// inside, leaves the torus (two rays in the tree) and returns T 0.203214; our exit crossing alone gives
/// 0.574, times e^(-2 (ior - 1)) = 0.37 and the cloud factor it is Bryce's. The same at (1.185089,
/// 0.154792, 1.210724): 0.470644 against our 1.33. (thelight's ball lit from its centre, no crossing at
/// all, pays nothing: T 1.) REBORN_SHADOWGEOMIN decides by containment as before.
/// A mesh is not a closed solid here: crossing it leaves the inside object as it is. gdb light loop,
/// thelight pixel (335, 173) (workdata/disklight.sh): from the ball's inner face at (-31.091910,
/// 39.129231, 57.812392) the lamp's ray crosses the lightning twice and comes back with T 0.406526 = 0.644068^2
/// x 0.98 and the filter 0.69697 (red) = the lightning's 0.97210^2 x the ball's interior 0.859^2: the ball's
/// stretch is paid at both crossings. Ours took the lightning as the inside object after the first and
/// paid the ball once. Opt-in (REBORN_MESHOPEN): that node then pays the ball three times (once more on
/// reaching the lamp) and thelight's pixels more than 16 off go 0.128 % -> 0.158 % (within 1 level 96.96 ->
/// 97.14 %); when the stretch to the lamp is paid is not settled.
/// shadow_inside_after with the media the ray left behind: entering a closed object keeps the previous
/// inside object, and leaving it returns to that one (Bryce's walk outward, 0x5e7890: the medium an
/// ancestor had when it met the object, if still inside it). gdb light loop, thelight pixel (335, 173)
/// (workdata/disklight.sh): from the glass ball's inner face at (-31.091910, 39.129231, 57.812392) the lamp's
/// ray crosses the lightning twice (T 0.644068 each) and comes back with T 0.406526 = 0.644068^2 x 0.98 and
/// the filter 0.69697 = the lightning's 0.97210^2 x the ball's interior 0.859^2: the ball is paid at the
/// first crossing and again on reaching the lamp (the stretch between the crossings lies in the lightning,
/// ior 1, white: free). Ours left the inside state empty after the second crossing and paid the ball once.
/// REBORN_SHADOWNOSTACK keeps the single inside object.
fn shadow_inside_stack(outer: &mut Vec<usize>, cur: Option<usize>, obj: usize, closed: bool, contains: impl FnOnce() -> bool) -> Option<usize> {
    if crate::envflag::flag("REBORN_SHADOWNOSTACK") || crate::envflag::flag("REBORN_SHADOWGEOMIN") {
        return shadow_inside_after(cur, obj, closed, contains);
    }
    if cur == Some(obj) {
        outer.pop()
    } else if closed {
        if let Some(c) = cur {
            outer.push(c);
        }
        Some(obj)
    } else {
        cur
    }
}

fn shadow_inside_after(cur: Option<usize>, obj: usize, closed: bool, contains: impl FnOnce() -> bool) -> Option<usize> {
    if crate::envflag::flag("REBORN_SHADOWGEOMIN") {
        return (closed && contains()).then_some(obj);
    }
    if cur == Some(obj) {
        None
    } else if closed {
        Some(obj)
    } else {
        cur
    }
}

/// A flag-4 (glow) surface material: shadow rays pass it unchanged (sample flag 0x80, 0x5e4db0 -> 0x5e514a).
fn glow4(m: &Material) -> bool {
    if m.volume.is_some() {
        return false;
    }
    // Surface materials with flags 0x2000 and 8 (additive, lerped: the tracer continues straight through
    // them) let shadow rays through as well. gdb ray tree on citydesertdusklanding (workdata/disktree.sh
    // citydesertdusklanding 259 312): the sun's shadow ray from the ground under a dome crosses the object
    // with flags 0x12048 at (22.552, 2.893, 19.469) and (22.934, 3.124, 18.844) with T 1.0000 both times;
    // ours stopped there (T 0) and left the ground unlit, (0.0263, 0.0440, 0.0163) against Bryce's
    // (0.0363, 0.0440, 0.0746). Only with flag 8 as well: calypsospacebase's flag-0x12040 object still
    // blocks (letting it through put 3.5 % of that picture more than 16 off). REBORN_SHADOW2000 keeps
    // the block.
    if m.bflags & 0x2008 == 0x2008 && !crate::envflag::flag("REBORN_SHADOW2000") && crate::envflag::flag("REBORN_SHADOW2008") {
        return true;
    }
    m.bflags & 4 != 0 && !crate::envflag::flag("REBORN_NOGLOW4")
}

/// Cast Shadows off (material flag 0x80): a shadow ray that meets the surface goes on as if nothing
/// were there (0x5e4dac -> 0x5e514a). REBORN_ALLCAST: every surface casts, as before.
fn casts_none(m: &Material) -> bool {
    m.bflags & 0x80 != 0 && m.volume.is_none() && !crate::envflag::flag("REBORN_ALLCAST")
}

/// Receive Shadows off (material flag 0x20): the light loop asks for no shadow ray at all (0x5e2b41
/// for every light, the sun too). REBORN_ALLRECEIVE: every surface receives, as before.
fn receives_none(m: &Material) -> bool {
    m.bflags & 0x20 != 0 && m.volume.is_none() && !crate::envflag::flag("REBORN_ALLRECEIVE")
}

/// Shapes whose volume is as deep everywhere (vtable +0x164 gives 1): all but spheres and the infinite
/// slab, whose depth is 1 - |y| (0x59a090). REBORN_CUBEVOL_FITTED: cubes and what a square spotlight
/// lights by the fitted march, as before; REBORN_OTHERVOL_FITTED: tori, meshes, terrains and flat shapes.
fn plain_volume(o: &crate::scene::Object) -> bool {
    use crate::scene::Shape;
    match &o.shape {
        Shape::Cylinder | Shape::Cone => true,
        Shape::Cube { .. } => !crate::envflag::flag("REBORN_CUBEVOL_FITTED"),
        Shape::Mesh(m) if m.primitive == Some("C3dPyramid") => !crate::envflag::flag("REBORN_CUBEVOL_FITTED"),
        Shape::Sphere { .. } => false,
        _ => !crate::envflag::flag("REBORN_OTHERVOL_FITTED") && !open_shape(o),
    }
}

/// A mesh without a far side is marched on without end (gdb at 0x5e8034, real/vfc: duck's Mesh 2 over
/// 478927 units of its own; the march stops at 200). REBORN_VOLOPENMESH0: not at all, as before.
fn endless_mesh(o: &crate::scene::Object) -> bool {
    matches!(&o.shape, crate::scene::Shape::Mesh(m) if m.primitive.is_none()) && !crate::envflag::flag("REBORN_VOLOPENMESH0")
}

/// Shapes a ray cannot be inside of (vtable +0x17c gives 0): flat ones, and a terrain without a side or
/// a lid (0x551600). Entering one with a volume material changes nothing, so it is not seen at all
/// (0x5e6b20 .. 0x5e6b3a: the ray goes on in what it was in): duck's sea and a new terrain with a volume
/// material (real/ve1 s6). REBORN_OTHERVOL_FITTED: they are marched as before.
fn open_shape(o: &crate::scene::Object) -> bool {
    use crate::scene::Shape;
    match &o.shape {
        Shape::Plane { .. } | Shape::Disk | Shape::Square => true,
        Shape::Terrain(t) => t.faces & 0x3f == 0,
        _ => false,
    }
}

impl Scene {
    /// Whether a shadow ray passes the surface of object `obj` unchanged: glow materials (glow4), and
    /// surface materials with flag 0x2000. 0x5e4e7b `test ah,0x20` .. 0x5e4eac: with the flag, the ray
    /// passes (-> 0x5e514a) unless the object's inside parity (vfunc +0x168) is 1 and the ray's parent
    /// (ctx+0xc8) is not itself a shadow ray, that is unless this is the first surface the shadow ray of
    /// a point inside the object meets; then the hit is treated like any other (its transparency).
    /// gdb ray trees on citydesertdusklanding: pixel (259, 312), the sun's ray from the ground crosses the
    /// pad (flags 0x12048) at (22.552, 2.893, 19.469) and (22.934, 3.124, 18.844) with T 1 both times;
    /// pixel (130, 268) (workdata/disknorm.sh), ground seen through the dome's glass, a member of the
    /// pad's group: the ray from (27.00330957, 0.03135, 28.50121848) is stopped (T 0) at the pad's top,
    /// (32.18957532, 3.16062876, 20.03031775), ground (0.0398, 0.2055, 0.0314); ours let it pass: (0.0597,
    /// 0.2055, 0.1830). `first`: no surface met yet on this walk; `entered`: the object the shaded ray is
    /// inside (ENTERED at the walk's start), the parity being the top-level object's (the boolean group).
    /// REBORN_SHADOW2008 restores the old rule (flags 0x2000 and 8 together always pass);
    /// REBORN_SHADOW2000 blocks always.
    fn shadow_passes(&self, obj: usize, first: bool, entered: Option<usize>) -> bool {
        let m = &self.objects[obj].material;
        if glow4(m) || casts_none(m) {
            return true;
        }
        if m.volume.is_some() || m.bflags & 0x2000 == 0 || crate::envflag::flag("REBORN_SHADOW2000") || crate::envflag::flag("REBORN_SHADOW2008") {
            return false;
        }
        let inside = entered.is_some_and(|e| e == obj || self.objects[e].csg.is_some_and(|(g, _)| g != 0 && self.objects[obj].csg.is_some_and(|(g2, _)| g == g2)));
        !(first && inside)
    }
}

/// Traces a volume's continuation ray with the haze path carried on from `vh` (see VOL_HAZE).
fn with_vol_haze<R>(vh: Option<(f32, Vec3)>, from: Vec3, child_o: Vec3, f: impl FnOnce() -> R) -> R {
    match vh.filter(|_| !crate::envflag::flag("REBORN_VOLLOCALHAZE")) {
        Some((len, origin)) => {
            HAZE_FROM.with(|h| h.set((len + (child_o - from).length(), Some(origin))));
            let r = f();
            HAZE_FROM.with(|h| h.set((0.0, None)));
            r
        }
        None => f(),
    }
}

impl Scene {
    /// The refraction index of the transparent closed solid (other than `skip`) that contains `p`, 1 when none.
    fn enclosing_ior(&self, skip: usize, p: Vec3) -> f32 {
        self.enclosing_solid(skip, p).map_or(1.0, |i| self.objects[i].material.ior_raw)
    }

    /// The transparent closed solid (other than `skip`) that holds `p`, if any.
    fn enclosing_solid(&self, skip: usize, p: Vec3) -> Option<usize> {
        self.objects
            .iter()
            .enumerate()
            .find(|(i, o)| *i != skip && o.material.transparency > 0.0 && o.material.volume.is_none() && !matches!(o.shape, crate::scene::Shape::Plane { .. } | crate::scene::Shape::Terrain(_) | crate::scene::Shape::Mesh(_)) && o.contains(p))
            .map(|(i, _)| i)
    }
}

/// Pushes (entering) or removes (leaving) `obj` on the MEDIA list for a child ray; restores it on drop.
struct MediaGuard(Option<Vec<usize>>, Option<f32>);
impl MediaGuard {
    fn new(obj: usize, inside: bool) -> Self {
        let cur = CUR_IOR.with(|c| c.replace(None));
        MediaGuard(Some(MEDIA.with(|m| {
            let mut m = m.borrow_mut();
            let old = m.clone();
            if inside {
                if let Some(i) = m.iter().rposition(|&o| o == obj) {
                    m.remove(i);
                }
            } else {
                m.push(obj);
            }
            old
        })), cur)
    }
}
impl Drop for MediaGuard {
    fn drop(&mut self) {
        if let Some(old) = self.0.take() {
            MEDIA.with(|m| *m.borrow_mut() = old);
        }
        CUR_IOR.with(|c| c.set(self.1));
    }
}

/// Traces `f` (the straight continuation behind a volume) with the volume's index as the ray's medium.
/// gdb ray tree, lightcompleted's Render to Disk pixel (556, 133) (real/dtree_any.sh): a ray transmitted
/// into the lamp's glass (Cylinder 2, memory 0x334 = 0.83) crosses the spotlight's cone (index 1) at
/// (-1.91047652, 3.35153161, 3.47304418); behind it the glass's cap at (-2.00578407, 3.40698230,
/// 3.54456606) and its side at (-2.10657044, 3.34834399, 3.62019962) are left with no bend, (-0.72516156,
/// 0.42190476, 0.54418479) and (-0.72516156, -0.42190476, 0.54418479): ratio 1 / 1. Ours took the glass as
/// the current medium (0.83 / 1) and bent both. REBORN_VOLMEDIUMKEEP keeps that.
/// Only while the ray is still inside the volume (an object inside it ended the march): one that crossed
/// the cone and left it is back in the glass. Same scene, pixel (555, 141): a ray reflected inside the glass
/// enters the cone at (-2.04213387, 3.40580914, 3.55035581), leaves it at (-1.91615293, 3.33988209,
/// 3.47557436) and is bent leaving the glass at (-1.86079726, 3.31091393, 3.44271560), (0.78417355,
/// -0.41036567, -0.46548025) -> (0.81206813, -0.34060352, -0.47385082): 0.83 / 1.
fn with_vol_medium<T>(inner: bool, ior: f32, f: impl FnOnce() -> T) -> T {
    if !inner || crate::envflag::flag("REBORN_VOLMEDIUMKEEP") {
        return f();
    }
    let was = CUR_IOR.with(|c| c.replace(Some(ior)));
    let v = f();
    CUR_IOR.with(|c| c.set(was));
    v
}

/// Puts a straight continuation of a lane hit (same direction, started `off` along) into the precision lane.
/// The double-precision start of a child ray in the lane: the hit point itself (Bryce's child contexts start
/// at ctx+0x138 with the minimum distance 1e-4), where the f32 ray needs the offset `off`. gdb ray tree,
/// thelight pixel (357, 346) (workdata/treecmp.sh): the lightning's continuation from (-30.88994718,
/// 39.80166357, 56.84196324) meets the lightning again 1.57e-4 on, at (-30.88991117, 39.80181164,
/// 56.84200269); ours, started 1.14e-4 along, missed it and the tree lost a level. REBORN_LANEOFF keeps the
/// offset in the lane too.
fn lane_off(off: f32) -> f32 {
    if crate::envflag::flag("REBORN_LANEOFF") || !LANE_MESH.with(|c| c.get()) { off } else { 0.0 }
}

thread_local! {
    /// The hit being shaded is on a mesh (lane_off applies to meshes only: with every primitive's children
    /// started at the hit in doubles thelight lost 0.16 points).
    static LANE_MESH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn lane_straight(h64: Option<(usize, f32, glam::DVec3, glam::DVec3, glam::DVec3)>, child: &Ray, off: f32) {
    if let Some(h) = h64 {
        crate::scene::RAY64.with(|r| r.set(Some((child.o, child.d, h.2 + h.4 * lane_off(off) as f64, h.4))));
    }
}

/// Puts a hit's own haze origin back when its shading ends (the caller set it for this hit).
struct HazeRestore((f32, Option<Vec3>));
impl Drop for HazeRestore {
    fn drop(&mut self) {
        HAZE_FROM.with(|h| h.set(self.0));
    }
}

/// Restores the entered-object marker when a shadow walk ends.
struct EnteredGuard(Option<usize>);
impl Drop for EnteredGuard {
    fn drop(&mut self) {
        crate::scene::ENTERED.with(|e| e.set(self.0));
    }
}

/// A shadow ray that crossed a transparent object's front face meets that object's far face too: Bryce
/// traces the continuation as a nested shadow ray from the hit (gdb ray tree, camerascenecompleted, sand
/// point (2.108, 1.188, 0.676): the sun's ray enters the tube at (2.050, 1.265, 0.710), T 0.2373, leaves it
/// at (1.978, 1.362, 0.753), T 0.2373 again, and returns 0.0563 = 0.2373²). Our intersect hides the inner
/// faces of mostly opaque solids unless the object is marked as entered, so the walk marks it.
/// REBORN_NOSHADOWEXIT keeps the single crossing.
fn shadow_mark(h: &crate::scene::Hit, d: Vec3, was: Option<usize>) {
    if crate::envflag::flag("REBORN_NOSHADOWEXIT") {
        return;
    }
    crate::scene::ENTERED.with(|e| e.set(if h.n.dot(d) < 0.0 { Some(h.obj) } else { was }));
}

/// A transparent hit's shadow filter colour. Flag-8 materials lerp the transparent colour f toward
/// white by the hit's T (0x5e4ddc `test [S],8`; 0x5686f0 builds 1 − f, 0x597860 scales it by T,
/// 0x597510 adds f): f + T·(1 − f). Others use f as is. REBORN_NOFLAG8FILTER keeps f.
fn shadow_filter(m: &Material, f: Vec3, t: f32) -> Vec3 {
    if m.bflags & 8 != 0 && !crate::envflag::flag("REBORN_NOFLAG8FILTER") {
        f + (Vec3::ONE - f) * t
    } else {
        f
    }
}

/// The cosine a shadow ray's transmittance uses at a transparent hit: the bumped (shading) normal's, the
/// material being evaluated at the hit like any other. gdb ray tree on animatecamera's Render to Disk
/// (workdata/disktreep.sh animatecamera 505 300): the sun's shadow ray (-0.36271226, 0.37783610,
/// 0.85186836) leaves the OCEAN slab (T 0.8644, ior 1.31) at (0.05989347, 0.08789062, -7.27075568) with
/// 0.41321; the formula gives 0.4198 at the flat normal's cosine 0.3778 and 0.4141 at the bumped normal's
/// 0.3714 (ours (0.0158, 0.99987, -0.00076)). REBORN_SHADOWGEOCOS keeps the geometric normal.
/// `exiting`: the ray is inside the hit object (the bump tilts the surface's outward normal; cube-like
/// shapes return the normal facing the ray).
fn shadow_cos(m: &Material, hp: Vec3, n: Vec3, d: Vec3, exiting: bool) -> f32 {
    if m.bump.is_none() || crate::envflag::flag("REBORN_SHADOWGEOCOS") {
        return n.dot(d).abs();
    }
    let outward = if exiting && n.dot(d) < 0.0 { -n } else { n };
    m.bumped_normal(hp, outward).dot(d).abs()
}

impl Scene {
    /// Bryce's shadow ray (0x5e7070 → tracer → 0x5e32f0 per transparent hit): returns the light
    /// amount T and the filter colour. Each transparent surface multiplies the colour by its
    /// transparent colour, and T by transparency·(1 + c·((0.98·|cos|)^0.8 − 1))·(1 + c·|cos|⁴),
    /// with c = 1 − e^(−10·(ior − 1)) (gdb: c = 0.99448 at ior 1.52, 0.09516 at 1.01). T can exceed 1:
    /// Bryce's glass brightens what lies behind it. Opaque surfaces stop the light; volumes pass it.
    /// A shadow walk's intersection; its first segment takes spheres from t > 0 (see scene::SHADOW_T0).
    fn intersect_shadow(&self, ray: &Ray, first: bool) -> Option<crate::scene::Hit> {
        if !first || crate::envflag::flag("REBORN_SHADOWTMIN") {
            return self.intersect(ray);
        }
        crate::scene::SHADOW_T0.with(|c| c.set(true));
        let h = self.intersect(ray);
        crate::scene::SHADOW_T0.with(|c| c.set(false));
        h
    }

    fn transmit(&self, o: Vec3, d: Vec3, max_t: f32) -> (f32, Vec3) {
        let r = self.transmit_ray(o, d, max_t);
        shadow_count(r.0 != 1.0 || r.1 != Vec3::ONE);
        r
    }

    fn transmit_ray(&self, o: Vec3, d: Vec3, mut max_t: f32) -> (f32, Vec3) {
        let mut ray = Ray { o, d };
        let mut travelled = 0.0;
        let (mut t, mut col) = (1.0f32, Vec3::ONE);
        let start = o;
        let mut fz_entry = None;
        let guard = EnteredGuard(crate::scene::ENTERED.with(|e| e.get()));
        let mut cur_in = SHADOW_IN.with(|c| c.take());
        let mut outer: Vec<usize> = Vec::new();
        let mut reached = true;
        let mut met = 0u32;
        for si in 0..shadow_walk_max() {
            let Some(h) = self.intersect_shadow(&ray, si == 0) else { break };
            if travelled + h.t >= max_t {
                break;
            }
            reached = false;
            met += 1;
            // A ray that has met a volume goes on without a limit (0x5e4823 .. 0x5e6ac0 gives the child the
            // constant [0x63c4c4], the surfaces' 0x5e514a what is left): what lies behind the light darkens
            // it too. dockworld4's lamps stand in haloes over the sea: gdb at 0x5eb007 (real/vfd), air above
            // them is dark, below them lit. REBORN_VOLLIGHTLIMIT: up to the light only, as before.
            // A light's own body is not met by shadow rays (0x5e74e7: class 'lght' is left out), so the way out
            // of pendulum's lit sphere to the other lamp keeps its limit.
            if self.objects[h.obj].material.volume.is_some() && !self.light_volumes.contains(&h.obj) && !crate::envflag::flag("REBORN_VOLLIGHTLIMIT") {
                max_t = f32::INFINITY;
            }
            // A marched volume dims a light's shadow ray by its march's opacity, as it does the sun's
            // (pendulum's bob, a 0x100 volume, throws a shadow from each of the two radial lights in the
            // reference). REBORN_LIGHTVOLT lets such rays through as before.
            if !crate::envflag::flag("REBORN_LIGHTVOLT") && travelled + h.t < max_t {
                if let Some((a, adv)) = self.shadow_volume_alpha(&ray, &h) {
                    t *= 1.0 - a;
                    if t <= 1e-4 {
                        return (0.0, Vec3::ZERO);
                    }
                    let adv = self.volume_skip(&ray, &h, adv);
                    travelled += adv;
                    ray.o = ray.o + ray.d * adv;
                    reached = true;
                    continue;
                }
            }
            if let Some(f) = self.fuzzy_shadow(&h, &ray, start, &mut fz_entry) {
                t *= f;
                if t <= 1e-4 {
                    return (0.0, Vec3::ZERO);
                }
                travelled += h.t + 1e-3;
                ray.o = ray.o + ray.d * (h.t + 1e-3);
                continue;
            }
            let m = &self.objects[h.obj].material;
            let vol = (m.volume.is_some() && !crate::envflag::flag("REBORN_VOLSHADOW")) || self.shadow_passes(h.obj, met == 1, guard.0);
            if !vol {
                if m.transparency <= 0.0 {
                    // An opaque hit ends the shadow ray; the filter gathered so far stays (Bryce's
                    // shadow context colour +0x230 keeps its product).
                    return (0.0, Vec3::ZERO);
                }
                // Flag-8 materials zero S+0xc0 / S+0xd0 (c) before the filter call: 0x5e4d61..0x5e4d98.
                let c = if m.bflags & 8 != 0 && !crate::envflag::flag("REBORN_NOFLAG8FILTER") { 0.0 } else { 1.0 - (-10.0 * (m.ior - 1.0).max(0.0)).exp() };
                let cos = shadow_cos(m, ray.o + ray.d * h.t, h.n, d, cur_in == Some(h.obj));
                let mut k = m.transparency;
                if c > 0.0 {
                    k *= 1.0 + c * ((0.98 * cos).powf(0.8) - 1.0);
                    k *= 1.0 + c * cos.powi(4);
                }
                if SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) {
                    let hp = ray.o + ray.d * h.t;
                    eprintln!("  lightray hit obj {} at {hp:.3} k {k:.4} trans {:.4} trans_at {:?} tc {:.4} flags {:#x}", h.obj, m.transparency, m.trans_at(hp, h.n), m.trans_color_at(hp, h.n), m.bflags);
                }
                t *= k;
                col *= shadow_filter(m, m.trans_color_at(ray.o + ray.d * h.t, h.n), k);
                if let Some(x) = cur_in {
                    let (dim, f) = shadow_inside_cost(&self.objects[x].material, Some(h.t));
                    t *= dim;
                    col *= f;
                }
                cur_in = shadow_inside_stack(&mut outer, cur_in, h.obj, !matches!(self.objects[h.obj].shape, crate::scene::Shape::Plane { .. }) && !(matches!(self.objects[h.obj].shape, crate::scene::Shape::Mesh(_)) && crate::envflag::flag("REBORN_MESHOPEN")), || self.objects[h.obj].contains(ray.o + ray.d * (h.t + 2e-3)));
                if t <= 1e-4 {
                    return (0.0, Vec3::ZERO);
                }
                shadow_mark(&h, d, guard.0);
            }
            // The next segment starts at the hit itself, its intersections from 1e-4 on, as Bryce's child
            // shadow ray does. gdb ray tree, thelight's Render to Disk pixel (345, 167) (real/dtree_any.sh):
            // the lamp's ray from (-30.794662, 39.115146, 57.434233) meets Mesh 1 at (-31.13675330,
            // 39.71419168, 57.81719701), its child starts there and meets the mesh's other face 0.00048 on
            // (-31.13716624, 39.71491474, 57.81765932): T 0.6441 x 0.6313 = 0.4065, tint (0.697, 0.751,
            // 0.695); ours stepped 1e-3 past that face (T 0.679). REBORN_SHADOWSTEP1E3 keeps the 1e-3 step.
            let step = if crate::envflag::flag("REBORN_SHADOWSTEP1E3") { 1e-3 } else { 0.0 };
            travelled += h.t + step;
            ray.o = ray.o + ray.d * (h.t + step);
            reached = true;
        }
        // Diagnostic, not Bryce's rule (thelight within 1 level 95.7 -> 79.9): REBORN_LAMPREACHFREE lets a lamp's
        // shadow ray that reaches the lamp with something behind it skip the inside cost (seen once in gdb,
        // thelight pixel (250, 329), the ball's inner face at (-31.738976, 40.366971, 58.140684): T 1, filter 1).
        let reach_free = reached && crate::envflag::flag("REBORN_LAMPREACHFREE") && self.intersect(&ray).is_some();
        // From a mesh inside a transparent solid (the solid being the shadow ray's inside object only through
        // Scene::enclosing_solid), a lamp's ray that reaches the lamp pays nothing; it pays at the
        // transparent surfaces it crosses. gdb light loop, thelight pixel (335, 173) (workdata/disklight.sh):
        // the lightning hit at (-31.202135, 39.681551, 57.857699) gets the lamp with T 1 and filter (1, 1,
        // 1) (I 6.4 -> 4.122034, the backlit transparency only); from (-31.193253, 39.637046, 57.854048) the
        // ray crosses the lightning 0.038 on and comes back with T 0.644058 (= 0.644068 x the stretch's
        // 1 - 0.0198 x 0.02 x 0.038) and the ball's interior as filter. REBORN_MESHREACHPAY charges it.
        let reach_free = reach_free || (reached && met == 0 && SHADOW_IN_MESH.with(|c| c.get()) && !crate::envflag::flag("REBORN_MESHREACHPAY"));
        if let (true, Some(x), false) = (reached, cur_in, reach_free) {
            let (dim, f) = shadow_inside_cost(&self.objects[x].material, None);
            t *= dim;
            col *= f;
        }
        (t, col)
    }

    /// Fraction of sunlight reaching point `p` (transparent blockers let some through).
    /// Whether an opaque surface lies on the ray within `max_t`. Volumes (clouds, glows) and
    /// mostly transparent surfaces let light through (dockworld4's lamp sits inside a glow sphere).
    fn light_blocked(&self, o: Vec3, d: Vec3, max_t: f32) -> bool {
        let b = self.light_blocked_ray(o, d, max_t);
        shadow_count(b);
        b
    }

    fn light_blocked_ray(&self, o: Vec3, d: Vec3, max_t: f32) -> bool {
        let mut ray = Ray { o, d };
        let mut travelled = 0.0;
        for si in 0..shadow_walk_max() {
            let Some(h) = self.intersect_shadow(&ray, si == 0) else { return false };
            if travelled + h.t >= max_t {
                return false;
            }
            let m = &self.objects[h.obj].material;
            let passes = m.transparency >= 0.5 || (m.volume.is_some() && !crate::envflag::flag("REBORN_VOLSHADOW"));
            if !passes {
                return true;
            }
            travelled += h.t + 1e-3;
            ray.o = ray.o + ray.d * (h.t + 1e-3);
        }
        false
    }

    /// The sun's shadow amount and filter colour. Bryce multiplies each transparent hit's S+0x54
    /// (the transparent colour, textured) into the shadow context's colour (+0x230) at 0x5e50f5,
    /// next to T (+0x228); gdb on camerascenecompleted's beach ball shadow: T 0.3729 per surface and
    /// filter = S+0x54 (0.8627, 0.3647, 0.2902) etc. REBORN_NOSUNFILTER keeps white.
    /// Opacity of a flag-2 object along the chord p..q (0x5e79e0), or 1 − T for open shapes.
    fn fuzzy_opacity(&self, obj: usize, p: Vec3, q: Option<Vec3>, t_tex: f32) -> f32 {
        let o = &self.objects[obj];
        let m = &o.material;
        match (fuzzy_closed_scale(&o.shape), q, &o.xform) {
            (Some(sc), Some(q), Some(x)) => {
                let d = ((x.to_local * (q - p)) * sc).length();
                let t = m.transparency;
                let k = (2.0 - (0.5 - t) * 1.8).clamp(1.0, 3.0);
                // The cap is 2 (0x5e7c38: `fld [0x62ca08]; fcomp st(1)`, 0x62ca08 = 2.0), so a textured T above
                // the material's value still leaves opacity on long chords. gdb (workdata/fzprobe.sh),
                // discogateway pixel (16, 128): a = 0.82057 with T 0.7438, t 0.251 (x = 1.437) and 0.46880
                // with T 1, t 0.29 (x = 1.385). REBORN_FUZZYCAP1 restores the cap of 1.
                let xx = ((d / k) * (d / k)).min(if crate::envflag::flag("REBORN_FUZZYCAP1") { 1.0 } else { 2.0 });
                let r = if t_tex == 0.0 { 1.0 - xx } else { 1.0 - xx + (t_tex - t) * (t + 1.0) };
                1.0 - r.clamp(0.0, 1.0)
            }
            _ => 1.0 - t_tex,
        }
    }

    /// A shadow ray meeting a flag-2 object (0x5e4eb2..0x5e4fe6): entering it costs nothing; leaving it
    /// multiplies by 1 − a·(1 − t_mat), a the chord opacity from where the ray entered (or started).
    /// Returns None for other materials. `entry` tracks the open flag-2 object.
    fn fuzzy_shadow(&self, h: &crate::scene::Hit, ray: &Ray, start: Vec3, entry: &mut Option<(usize, Vec3)>) -> Option<f32> {
        let m = &self.objects[h.obj].material;
        if m.bflags & 2 == 0 || m.bflags & 0x100 != 0 || crate::envflag::flag("REBORN_NOFLAG2") {
            return None;
        }
        let hp = ray.o + ray.d * h.t;
        if h.n.dot(ray.d) < 0.0 {
            *entry = Some((h.obj, hp));
            return Some(1.0);
        }
        let from = match *entry { Some((o, e)) if o == h.obj => e, _ => start };
        *entry = None;
        let t_tex = m.trans_at(hp, h.n).unwrap_or(m.transparency);
        let a = self.fuzzy_opacity(h.obj, from, Some(hp), t_tex);
        Some((1.0 - a * (1.0 - m.transparency)).clamp(0.0, 1.0))
    }

    fn sun_visibility_col(&self, p: Vec3, n: Vec3, own: Option<usize>) -> (f32, Vec3) {
        let r = self.sun_visibility_ray(p, n, own);
        shadow_count(r.0 != 1.0 || r.1 != Vec3::ONE);
        r
    }

    fn sun_visibility_ray(&self, p: Vec3, n: Vec3, own: Option<usize>) -> (f32, Vec3) {
        let mut ray = Ray { o: shadow_start(p, n, self.sky.sun_dir), d: self.sky.sun_dir };
        let mut vis = 1.0;
        let mut col = Vec3::ONE;
        let filt = !crate::envflag::flag("REBORN_NOSUNFILTER");
        let start = ray.o;
        if SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) {
            eprintln!("  sunray from {:.6} (hit {p:.6}, side normal {n:.4})", ray.o);
        }
        let mut fz_entry = None;
        let guard = EnteredGuard(crate::scene::ENTERED.with(|e| e.get()));
        let mut cur_in = SHADOW_IN.with(|c| c.take());
        let mut outer: Vec<usize> = Vec::new();
        let mut met = 0u32;
        for si in 0..shadow_walk_max() {
            let hit = self.intersect_shadow(&ray, si == 0);
            met += 1;
            // A volume on the way dims the sun by what its march lets through, not by the material's
            // transparency. gdb: the shadow ray through animatemat's fire ball (flags 0x10140, T 0) comes back
            // with T 1.0000 (workdata/raytree.sh: in at (2.384, 0.447, 0.664), out at (2.321, 0.733, 0.389)),
            // while asteroidcloud's cloud sphere (same flags) returns fractions such as 0.2415, 0.1886, 0.0794
            // (workdata/lightprobe.sh). Ported with the viewing march's opacity for the exactly marched
            // volumes; REBORN_SUNVOLT keeps the transparency.
            if let Some((a, adv)) = hit.as_ref().and_then(|h| self.shadow_volume_alpha(&ray, h)) {
                vis *= 1.0 - a;
                if vis < 0.01 {
                    return (0.0, Vec3::ZERO);
                }
                let adv = self.volume_skip(&ray, hit.as_ref().unwrap(), adv);
                ray.o = ray.o + ray.d * adv;
                continue;
            }
            match hit {
                None => {
                    if let Some(x) = cur_in {
                        let (dim, f) = shadow_inside_cost(&self.objects[x].material, None);
                        vis *= dim;
                        col *= f;
                    }
                    return (vis, col);
                }
                Some(h) if Some(h.obj) == own || self.shadow_passes(h.obj, met == 1, guard.0) => {
                    ray.o = ray.o + ray.d * (h.t + 1e-3);
                }
                Some(h) if self.objects[h.obj].material.volume.is_some() && self.objects[h.obj].material.bflags & 0x2080 != 0 => {
                    // Shadow rays skip the interior of volumes with flags 0x2000 / 0x80 (0x5e4172).
                    ray.o = ray.o + ray.d * (h.t + 1e-3);
                }
                Some(h) => {
                    if let Some(f) = self.fuzzy_shadow(&h, &ray, start, &mut fz_entry) {
                        vis *= f;
                        if vis < 0.01 {
                            return (0.0, Vec3::ZERO);
                        }
                        ray.o = ray.o + ray.d * (h.t + 1e-3);
                        continue;
                    }
                    let m = &self.objects[h.obj].material;
                    // Bryce's shadow ray reads the evaluated transparency (S+0x60), texture included.
                    let hp = ray.o + ray.d * h.t;
                    if SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) {
                        eprintln!("  sunray hit obj {} at {hp:.3} n {:.3} T {:.3} tc {:.3} flags {:#x}", h.obj, h.n, m.trans_at(hp, h.n).unwrap_or(m.transparency), m.trans_color_at(hp, h.n), m.bflags);
                    }
                    vis *= if crate::envflag::flag("REBORN_SHADOWNOTEX") { m.transparency } else { m.trans_at(hp, h.n).unwrap_or(m.transparency) };
                    // The sun's shadow rays go through the same transmittance as any light's (0x5e32f0): the
                    // transparency times (1 + c·((0.98·|cos|)^0.8 − 1))·(1 + c·|cos|⁴), c = 1 − e^(−10·(ior − 1))
                    // (0 with flag 8). gdb ray trees: animatecamera's sea (T 0.8644, ior 1.31) passes 0.4371 of
                    // the sun to the sand below, b3dboxanim's (0.6102, 1.1525) 0.7436; the formula gives 0.447 and
                    // 0.732 with our normals. Volumes keep the plain value. REBORN_SUNPLAIN: the plain value.
                    if m.volume.is_none() && !crate::envflag::flag("REBORN_SUNPLAIN") {
                        let c = if m.bflags & 8 != 0 && !crate::envflag::flag("REBORN_NOFLAG8FILTER") { 0.0 } else { 1.0 - (-10.0 * (m.ior - 1.0).max(0.0)).exp() };
                        if c > 0.0 {
                            let cos = shadow_cos(m, hp, h.n, ray.d, cur_in == Some(h.obj));
                            vis *= (1.0 + c * ((0.98 * cos).powf(0.8) - 1.0)) * (1.0 + c * cos.powi(4));
                        }
                    }
                    // Only an opaque hit ends the walk and blacks the filter out. Through transparent
                    // surfaces the amount may fall as low as it likes and the filter colour stays. gdb ray
                    // tree with shadow rays on camerascenecompleted (workdata/disknorm.sh
                    // camerascenecompleted 534 372): the sun's ray crosses the ball twice (0.3729 each,
                    // transparent colour (1, 1, 0.502)) and the tube twice (0.2373 each): T 0.00782877,
                    // and the sand there is (0.38989, 0.34795, 0.21886), the shadow floor times the
                    // yellow filter; ours stopped under 0.01 with a black filter: (0.3219, 0.2872, 0.2075).
                    // REBORN_SHADOWCUT keeps the cut-off.
                    if SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) {
                        eprintln!("    sun T so far {vis:.6}");
                    }
                    if vis <= 0.0 || (vis < 0.01 && crate::envflag::flag("REBORN_SHADOWCUT")) {
                        return (0.0, Vec3::ZERO);
                    }
                    if filt && m.volume.is_none() {
                        let t_hit = if crate::envflag::flag("REBORN_SHADOWNOTEX") { m.transparency } else { m.trans_at(hp, h.n).unwrap_or(m.transparency) };
                        col *= shadow_filter(m, m.trans_color_at(hp, h.n), t_hit);
                    }
                    if m.volume.is_none() {
                        if let Some(x) = cur_in {
                            let (dim, f) = shadow_inside_cost(&self.objects[x].material, Some(h.t));
                            vis *= dim;
                            if filt {
                                col *= f;
                            }
                        }
                        cur_in = shadow_inside_stack(&mut outer, cur_in, h.obj, !matches!(self.objects[h.obj].shape, crate::scene::Shape::Plane { .. }) && !(matches!(self.objects[h.obj].shape, crate::scene::Shape::Mesh(_)) && crate::envflag::flag("REBORN_MESHOPEN")), || self.objects[h.obj].contains(ray.o + ray.d * (h.t + 2e-3)));
                        shadow_mark(&h, ray.d, guard.0);
                    }
                    ray.o = ray.o + ray.d * (h.t + 1e-3);
                }
            }
        }
        (vis, col)
    }

    /// How far a shadow ray may advance past a marched volume it met at `h`: to the volume's far side
    /// (`adv`), or only to just before a surface that lies inside the volume, so that the walk meets it next
    /// (animatemat's logs inside the fire: a shadow ray that starts inside a log meets the fire's volume
    /// before the log's own far wall). REBORN_VOLSKIPALL always skips the whole volume.
    fn volume_skip(&self, ray: &Ray, h: &crate::scene::Hit, adv: f32) -> f32 {
        if crate::envflag::flag("REBORN_VOLSKIPALL") || adv <= h.t + 2e-3 {
            return adv;
        }
        let from = h.t + 1e-3;
        match self.intersect(&Ray { o: ray.o + ray.d * from, d: ray.d }) {
            Some(h2) if self.objects[h2.obj].material.volume.is_none() && from + h2.t < adv - 1e-3 => (from + h2.t - 1e-3).max(from),
            _ => adv,
        }
    }

    /// Opacity of an exactly marched, non-beam volume along a shadow ray that meets it at `h`, and how far
    /// to advance the ray past it. None for everything else.
    fn shadow_volume_alpha(&self, ray: &Ray, h: &crate::scene::Hit) -> Option<(f32, f32)> {
        if crate::envflag::flag("REBORN_SUNVOLT") {
            return None;
        }
        let o = &self.objects[h.obj];
        let v = o.material.volume.as_ref()?;
        // Light goes through a shape without an inside (the same code, 0x5e6b20).
        if open_shape(o) && v.exact.is_some() && !crate::envflag::flag("REBORN_OTHERVOL_FITTED") {
            return Some((0.0, h.t + 1e-3));
        }
        let ex = v.exact.filter(|e| !e.beam)?;
        if o.material.bflags & 0x2080 != 0 {
            return None;
        }
        let sphere = match &o.shape {
            crate::scene::Shape::Sphere { center, radius } => Some((*center, *radius)),
            crate::scene::Shape::Cylinder | crate::scene::Shape::Cone => None,
            _ if plain_volume(o) && !crate::envflag::flag("REBORN_VOLSHADOW_FEW") => None,
            _ => return None,
        };
        let inside = h.n.dot(ray.d) > 0.0;
        let (entry, exit_t, adv) = if inside {
            (ray.o, h.t, h.t + 1e-3)
        } else {
            let e = ray.o + ray.d * h.t;
            let endless = endless_mesh(o);
            let k = if endless { 1e-4 } else { 1e-3 };
            let x = o.intersect(&Ray { o: e + ray.d * k, d: ray.d }, f32::INFINITY).map(|(t, _)| t + k).unwrap_or(if endless { 1e6 } else { 0.0 });
            (e, x, h.t + x + 1e-3)
        };
        let was = SHADOW_MARCH.with(|c| c.replace(true));
        let a = self.march_exact(ray, o, entry, exit_t, v, &ex, sphere, 0).1;
        SHADOW_MARCH.with(|c| c.set(was));
        Some((a, adv))
    }

    /// Absorption of a ray over its stretch inside the solid with material `m` (up to its first hit).
    fn absorb(&self, m: &Material, child: &Ray) -> f32 {
        if crate::envflag::flag("REBORN_NOABSORB") {
            return 1.0;
        }
        shadow_inside_cost(m, self.intersect(child).map(|h| h.t)).0
    }

    /// Marks `o` as the origin of a ray spawned on object `obj` that cannot meet it again (see
    /// scene::SPAWN_PLANE): any ray off an ungrouped flat shape, and with `outward` (a ray reflected off
    /// the outside) an ungrouped convex one. Returns the previous mark for the caller to restore.
    fn spawn_on_plane(&self, obj: usize, o: Vec3, outward: bool) -> Option<(usize, Vec3)> {
        use crate::scene::Shape;
        let ob = &self.objects[obj];
        let flat = matches!(ob.shape, Shape::Plane { .. } | Shape::Disk | Shape::Square);
        let convex = matches!(ob.shape, Shape::Sphere { .. } | Shape::Cube { .. } | Shape::Cylinder | Shape::Cone);
        let on = (flat || (convex && outward)) && ob.csg.is_none_or(|(g, _)| g == 0) && !crate::envflag::flag("REBORN_PLANEREHIT");
        crate::scene::SPAWN_PLANE.with(|s| s.replace(if on { Some((obj, o)) } else { None }))
    }

    /// An infinite plane that is no part of a boolean solid. One that is gives the solid an inside: real
    /// duck grouped with its water (real/rgrpos) shows the sky under the water at 1 - u = 0.517 (ior 1.33),
    /// blue 159 of 255 where the free water has 163. REBORN_CSGPLANEFREE: free in groups too, as before.
    fn free_plane(&self, k: usize) -> bool {
        use crate::scene::Role;
        let o = &self.objects[k];
        matches!(o.shape, crate::scene::Shape::Plane { .. })
            && !o.csg.is_some_and(|(g, r)| {
                g != 0 && (r == Role::Positive || self.objects.iter().any(|q| q.csg == Some((g, Role::Positive)))) && !crate::envflag::flag("REBORN_CSGPLANEFREE")
            })
    }

    pub fn trace(&self, ray: &Ray, depth: u32, max_depth: u32) -> Vec3 {
        if depth == 0 {
            if let Some(c) = self.plain_kind(ray) {
                return c;
            }
            RAY_W.with(|w| w.set(Vec3::ONE));
            // Seeded with the objects that hold the ray's origin (Bryce's 0x5eb150 at the start of a render).
            let seed: Vec<usize> = self
                .objects
                .iter()
                .enumerate()
                .filter(|(_, o)| o.material.transparency > 0.0 && o.material.volume.is_none() && !matches!(o.shape, crate::scene::Shape::Plane { .. } | crate::scene::Shape::Terrain(_) | crate::scene::Shape::Mesh(_)) && o.contains(ray.o))
                .map(|(i, _)| i)
                .collect();
            MEDIA.with(|m| *m.borrow_mut() = seed);
        }
        let parent_mesh = LANE_MESH.with(|c| c.get());
        // REBORN_TRACETREE=1 prints each traced ray and the colour it returns, in the layout of the gdb ray
        // tree probes (real/dtree_*.sh), to set ours beside real's ray by ray.
        let tree = crate::envflag::flag("REBORN_TRACETREE");
        if tree {
            eprintln!("{}IN d{depth} o {:.6} dir {:.6} lane {:?}", "  ".repeat(depth as usize + 1), ray.o, ray.d, crate::scene::ray64_of(ray));
        }
        // Volumetric World: the lit air along a ray that is in no object (0x5e6eab).
        let air = (self.sky.flags & 0x180_0000 != 0 && crate::scene::ENTERED.with(|e| e.get()).is_none() && !crate::envflag::flag("REBORN_NOAIR"))
            .then(|| self.lit_air(ray, depth))
            .unwrap_or(Vec3::ZERO);
        let c = self.trace_surface(ray, depth, max_depth) + air;
        if tree {
            eprintln!("{}OUT d{depth} col {:.4}", "  ".repeat(depth as usize + 1), c);
        }
        LANE_MESH.with(|c| c.set(parent_mesh));
        if depth > 0 || !self.lights.iter().any(|l| l.visible.is_some() && !l.dark()) {
            return c;
        }
        let tmax = self.intersect(ray).map_or(f32::INFINITY, |h| h.t);
        c + self.light_glow(ray, tmax)
    }

    /// Volumetric World, the Sky & Fog option (sky flags 0x800000 rough, 0x1000000 fine; 0x5eac30, docs/
    /// re-notes/sky-flag-800000.md): what the lights and the sun give the air along the ray up to its hit
    /// or 64 units, in 500 or 1000 steps, added to the ray's colour. Real brycetitleart's right view has
    /// (30, 22, 4) more on every pixel, sky and black terrain alike, from its four lights 500 away, and
    /// its top view (33, 33, 38) more than that from the night light (real/op_brycetitleart s2, s4; the
    /// writer is 0x5e47c2, real/vr_bta2). REBORN_NOAIR: none, as before.
    fn lit_air(&self, ray: &Ray, depth: u32) -> Vec3 {
        let n = if self.sky.flags & 0x80_0000 != 0 { 500.0f64 } else { 1000.0 };
        let step = 64.0 / n * depth.max(1) as f64;
        // A straight continuation goes on along its parent's path: distance and origin are the first ray's.
        let (t0, from) = HAZE_FROM.with(|h| h.get());
        let o = from.unwrap_or(ray.o).as_dvec3();
        let d = ray.d.as_dvec3();
        // Finding the hit must not leave its traces for the ray itself.
        let end = self.intersect(ray).map_or(f64::INFINITY, |h| h.t as f64 + t0 as f64).min(64.0);
        crate::scene::HIT64.with(|h| h.take());
        let k_sun = 287.0f32 / 255.0;
        let mut acc = glam::DVec3::ZERO;
        let mut i = 0u32;
        loop {
            let t = t0 as f64 + step * i as f64;
            if t > end {
                break;
            }
            i += 1;
            let p = (o + d * t).as_vec3();
            let w = (1.0 - t / 64.0) * (2.0 * self.sky.air_density as f64 * 1.2);
            for l in self.lights.iter().filter(|l| !l.dark()) {
                let (ld, d2, far) = match l.far_dir() {
                    Some(dir) => (-dir, 1.0, true),
                    None => {
                        let to = l.position - p;
                        let d2 = to.length_squared().max(1e-6);
                        (to / d2.sqrt(), d2, false)
                    }
                };
                let mut b = (l.intensity * l.beam_at(p, -ld)) as f64;
                if b.abs() < 1e-4 {
                    continue;
                }
                if !far {
                    b /= l.falloff(d2) as f64;
                }
                let (tr, tcol) = if l.no_shadow { (1.0, Vec3::ONE) } else { self.transmit(p, ld, if far { f32::INFINITY } else { d2.sqrt() }) };
                acc += (l.color * l.gel_tint(-ld) * l.mat_tint(p) * tcol).as_dvec3() * (b * 2.4 * tr as f64 * w);
            }
            if self.sky.sun_in_loop && self.sky.sun_color != Vec3::ZERO {
                let (vis, scol) = self.sun_visibility_col(p, Vec3::ZERO, None);
                let vis = match (&self.sky.exact_clouds, &self.sky.bryce) {
                    (Some(cl), Some(b)) if vis > 0.0 => vis * cl.shadow(p, self.sky.sun_dir, b.flags),
                    _ => vis,
                };
                acc += (self.sky.sun_color / k_sun * scol).as_dvec3() * (k_sun as f64 * vis as f64 * w);
            }
        }
        (acc / (2.0 * n)).min(glam::DVec3::ONE).as_vec3()
    }

    /// Visible lights: light scattered toward the eye by the air around each visible light,
    /// shadowed by opaque objects (beams through holes). Inside the light object the glow is
    /// flat; outside it falls off with the light's own falloff.
    pub fn light_glow(&self, ray: &Ray, tmax: f32) -> Vec3 {
        let envk = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        let gk = envk("REBORN_GLOWK", 0.08);
        let steps = envk("REBORN_GLOWN", 48.0) as usize;
        let reach = envk("REBORN_GLOWR", 30.0);
        let mut sum = Vec3::ZERO;
        for l in self.lights.iter().filter(|l| !l.dark()) {
            let Some(r) = l.visible else { continue };
            let r = r.max(1e-3);
            // Segment of the ray within `reach` light radii of the light.
            let big = r * reach;
            let oc = ray.o - l.position;
            let b = oc.dot(ray.d);
            let c = oc.length_squared() - big * big;
            let disc = b * b - c;
            if disc <= 0.0 {
                continue;
            }
            let sq = disc.sqrt();
            let (t0, t1) = ((-b - sq).max(0.0), (-b + sq).min(tmax));
            if t1 <= t0 {
                continue;
            }
            let dt = (t1 - t0) / steps as f32;
            let mut acc = 0.0f32;
            let mut tint = Vec3::ZERO;
            for i in 0..steps {
                let t = t0 + dt * (i as f32 + 0.5);
                let p = ray.o + ray.d * t;
                let to = l.position - p;
                let d2 = to.length_squared().max(r * r);
                let d = d2.sqrt();
                let ld = to / to.length().max(1e-6);
                let beam = l.beam_at(p, -ld);
                if beam <= 0.0 {
                    continue;
                }
                let blocked = to.length() > r && self.light_blocked(p, ld, d - r);
                if blocked {
                    continue;
                }
                // The glow keeps the physical inverse-square falloff (fitted on vlx).
                let w = beam * dt / d2;
                acc += w;
                tint += l.gel_tint(-ld) * w;
            }
            if acc > 0.0 {
                sum += l.color * (tint / acc) * (l.intensity * gk * acc);
            }
        }
        sum
    }

    fn trace_surface(&self, ray: &Ray, depth: u32, max_depth: u32) -> Vec3 {
        ray_count(0);
        let lit_pt = LIT_POINT.with(|l| l.borrow_mut().take());
        let hit = match &lit_pt {
            Some(l) => {
                crate::scene::HIT64.with(|h| h.set(None));
                Some(crate::scene::Hit { t: 0.0, n: l.1, obj: l.0, front: None, geo: None, back: false })
            }
            None => self.intersect(ray),
        };
        ray_count(if hit.is_some() { 2 } else { 3 });
        let Some(hit) = hit else {
            // A straight continuation that reaches the sky is a ray from its haze origin (ctx+0x70, carried
            // through flag-2 / flag-8 / volume hits): the dome's ground fog takes that point's height, not
            // the continuation's own start. gdb, b3dboxanim's Render to Disk pixel (235, 329)
            // (workdata/diskhaze.sh): the ray reflected off the water at (0.24465, -0.05680, -4.32611)
            // crosses the cloud sphere and its depth-3 continuation from (-43.320161, 14.385115,
            // 21.265231) calls the dome's haze with +0x70 = (0.24465, -0.05680, -4.32611), +0x68 = 52.54882,
            // and returns (0.77861053, 0.92951155, 1.0); our sky from the water point is (0.77861, 0.92951,
            // 1.00000), from the sphere's far side (0.45717, 0.70533, 0.98172). The origin lies on the same
            // line, so everything else the sky reads is unchanged. REBORN_SKYOWNORIGIN keeps the ray's own.
            let o = HAZE_FROM.with(|h| h.get()).1.filter(|_| !crate::envflag::flag("REBORN_SKYOWNORIGIN")).unwrap_or(ray.o);
            // The star discs are tested with the ray's double direction (0x59387b..0x593897: dot product
            // of ray+0x18 doubles and the star's doubles, 80-bit, compared with cosInner); see stars::DIR64.
            crate::stars::DIR64.with(|c| c.set(crate::scene::ray64_of(ray).map(|r| r.1)));
            let c = self.sky.background_from(o, ray.d, ray.o);
            crate::stars::DIR64.with(|c| c.set(None));
            return c;
        };
        let obj = &self.objects[hit.obj];
        let m = lit_pt.as_ref().map_or(&obj.material, |l| &*l.2);
        crate::material::BUMP_DIST.with(|c| c.set(hit.t));
        // The hit in the precision lane (scene::RAY64), when the ray is in it and a primitive with a double
        // placement was met: hit point, normal and direction in doubles.
        let h64 = crate::scene::HIT64.with(|h| h.take()).filter(|h| h.0 == hit.obj && h.1 == hit.t);
        LANE_MESH.with(|c| c.set(matches!(obj.shape, crate::scene::Shape::Mesh(_))));
        let p = h64.map_or(ray.o + ray.d * hit.t, |h| h.2.as_vec3());
        crate::material::MAP_NORMAL.with(|c| c.set(if lit_pt.is_some() { -ray.d } else { hit.n }));
        // The haze origin handed down by a straight continuation (flag-2 / flag-8 children are hazed from
        // the eye) belongs to this hit only: the rays this hit spawns by reflection or refraction are hazed
        // over their own length again. gdb ray tree on citydesertdusklanding's Render to Disk
        // (workdata/disktree.sh citydesertdusklanding 259 312): under two continuations through a pad and a
        // dome, the depth-6 reflected ray from (31.041, 1.674, 18.916) returns the terrain as (0.2833,
        // 0.1122, 0.0586) and the depth-5 one from (33.446, 1.435, 29.244) the ground as (0.1240, 0.0742,
        // 0.0552): our values for those rays traced on their own, (0.2835, 0.1143, 0.0589) over 69.6 and
        // (0.1241, 0.0768, 0.0553) over 19.4, where inside the tree we hazed them over 94.97 and 44.74.
        // REBORN_HAZEINHERIT lets the origin leak into the children as before.
        // The transparent solid this ray travels in, if it is not the hit object itself.
        let medium_in = crate::scene::ENTERED.with(|e| e.get()).filter(|&mo| {
            let mm = &self.objects[mo].material;
            mo != hit.obj && mm.volume.is_none() && !matches!(self.objects[mo].shape, crate::scene::Shape::Plane { .. })
        });
        let hz_own = if crate::envflag::flag("REBORN_HAZEINHERIT") { HAZE_FROM.with(|h| h.get()) } else { HAZE_FROM.with(|h| h.replace((0.0, None))) };
        let _hz_restore = HazeRestore(hz_own);
        if let Some(v) = &m.volume {
            // Normal along the ray: we start inside the volume (camera within a cloud).
            let inside = hit.n.dot(ray.d) > 0.0;
            // What lies behind a volume is hazed from the eye, like a flag-2 continuation (see below), not
            // from the volume's far side. gdb ray tree, skeletondream pixel (251, 238) (workdata/
            // disktreep.sh): through the radial light's sphere the ground 10.9 from the eye returns
            // (0.35196763, 0.87587053, 0.14016025) = its local colour + 0.3101 x reflection + transmission
            // (0.3610, 0.8985, 0.1336) hazed by 2.5 %, the haze of the whole path; ours hazed it over the
            // last 3.05 only (nothing). REBORN_VOLLOCALHAZE keeps that.
            VOL_HAZE.with(|h| h.set(Some((hz_own.0, hz_own.1.unwrap_or(ray.o)))));
            return self.trace_volume(ray, hit.obj, hit.t, inside, v, depth, max_depth);
        }
        STILL_IN.with(|m| m.set(None));
        let mut n = hit.n;
        // Terrains: front/back from the triangle's geometric normal; the smoothed normal is kept as it is
        // on a front hit even when it tilts away from the ray (gdb, arrangingobjectscompleted's blanket rim:
        // Bryce shades the hit at (0.4425, 1.169, 0.632) with n (−0.61, 0.79, −0.10) facing away from the
        // camera ray).
        let inside = hit.front.map_or(n.dot(ray.d) > 0.0, |f| !f);
        if inside {
            n = -n;
        }
        // Material flag 2 (decode: docs/re-notes/flag2.md). The tracer first traces a straight
        // continuation from the hit (0x5e55fb..0x5e5793). Leaving the object (its counter is odd,
        // 0x5e57f8) the hit returns that colour unshaded. Entering it, the surface is shaded with
        // S.T = 0 and then blended toward the continuation B by an opacity a (0x5e669b..0x5e6743:
        // C = B + a·(C − B)); for closed primitives a comes from the chord through the object
        // (0x5e79e0), else a = 1 − T. gdb ray tree on b3dboxanim's cloud sphere (flags 0x1004a): the
        // exit hit equals its child, the entry hit equals B (opacity 0 near the rim).
        // REBORN_NOFLAG2 shades it as an ordinary surface.
        // The material (bump included) is evaluated before the continuation is traced (0x5e4bc0 comes
        // before 0x5e55fb), which matters for the shared bump state (btexture::STALE).
        // A surface seen from behind: the bump is applied to the surface's own normal and the result is
        // turned toward the viewer afterwards (the light loop negates the shading normal ctx+0x168 when the
        // geometric one, ctx+0x150, faces away: 0x5e2725..0x5e27d2), so the tilt is mirrored compared with
        // bumping the turned normal. REBORN_BUMPFLIPFIRST bumps the turned normal as before.
        // The same holds for a mesh triangle seen from behind (its hit counts as a front hit here, the
        // smoothed normal already turned). gdb, duck's Render to Disk pixel (291, 176) (workdata/
        // disknorm.sh): geometric normal (0.268557, 0.120702, -0.955672) along the ray, shading normal
        // (-0.267385, 0.586189, 0.764779), lit; ours bumped the turned normal to (-0.101, -0.551, 0.828),
        // facing away from the sun. REBORN_MESHBACKBUMP bumps the turned normal as before.
        let back = hit.back && !crate::envflag::flag("REBORN_MESHBACKBUMP");
        crate::material::BUMP64.with(|c| c.set(None));
        crate::material::P64.with(|c| c.set(h64.filter(|_| !crate::envflag::flag("REBORN_BUMP32")).map(|h| h.2)));
        let flipped = (inside || back) && !crate::envflag::flag("REBORN_BUMPFLIPFIRST");
        let ns = if flipped { -m.bumped_normal(p, -n) } else { m.bumped_normal(p, n) };
        // The bumped normal in doubles, for a ray in the precision lane: the double normal minus the bump
        // vector worked in doubles. gdb ray tree, discogateway's Render to Disk pixel (274, 304)
        // (real/dtree_any.sh): Sphere 1's bumped normal at (-5.14293064, 3.50490953, -15.22861170) is
        // (-0.17222627771, 0.04001961275, -0.98424414647); ours, normalised in f32, (-0.17222637,
        // 0.04001969, -0.98424411), and over the 221.66 to the water the reflected ray's hit moved by 3e-3,
        // enough for the water's ripples to send its reflection to another part of the sky: (0.2566,
        // 0.2566, 0.2165) where Bryce has (0.9401, 0.6550, 0.5257). REBORN_BUMP32 keeps the f32 normal.
        let ns64 = h64.filter(|_| !crate::envflag::flag("REBORN_BUMP32")).and_then(|h| {
            let b = crate::material::BUMP64.with(|c| c.take())?;
            let g = if h.3.as_vec3().dot(n) < 0.0 { -h.3 } else { h.3 };
            if crate::envflag::flag("REBORN_REFLDEBUG") { eprintln!("ns64 g {g:?} b {b:?}"); }
            Some(if flipped { (g + b).normalize() } else { (g - b).normalize() })
        });
        let mut fuzzy: Option<(f32, Vec3)> = None;
        // The flag-8 lerp toward the unweighted continuation, applied after the haze (see below).
        let mut late_lerp: Option<(Vec3, f32)> = None;
        // The ray depth limit (0x5e59f6) is tested after this section, so continuations are not bounded
        // by it (gdb: discogateway's camera ray goes through flag-2 spheres to depth 8); 64 is a safety cap.
        if m.bflags & 2 != 0 && m.bflags & 0x100 == 0 && depth < 64 && !crate::envflag::flag("REBORN_NOFLAG2") {
            let child = Ray { o: p + ray.d * child_off(p), d: ray.d };
            lane_straight(h64, &child, child_off(p));
            let entered = if inside { None } else { Some(hit.obj) };
            let was = crate::scene::ENTERED.with(|e| e.replace(entered));
            let _media = MediaGuard::new(hit.obj, inside);
            let hz = hz_own;
            if !crate::envflag::flag("REBORN_FLAG2LOCALHAZE") {
                HAZE_FROM.with(|h| h.set((hz.0 + hit.t + 1e-3, Some(hz.1.unwrap_or(ray.o)))));
            }
            // The far end of the chord (0x5e5800..0x5e5846, 0x5e58ea): the exit hit walks up its parents
            // while they share its direction and marks the continuation that started at this object's
            // entry (flag +0x98, point +0xa0); the entry hit then uses that point, and only without a
            // mark the child's own hit point. So fuzzy objects that overlap keep their full chord. gdb
            // ray tree, discogateway pixel (16, 128): Sphere 4's entry at (−67.953, 27.275, 136.637)
            // returns (0.316, 0.228, 0.071) over a child of (0.224, 0.233, 0.234) that enters the next
            // sphere 9.9 further on. REBORN_FUZZYFIRSTHIT measures to the child's first hit as before.
            let chain = !crate::envflag::flag("REBORN_FUZZYFIRSTHIT");
            if chain && !inside {
                FUZZ_EXIT.with(|f| f.borrow_mut().push((hit.obj, ray.d, None)));
                crate::scene::ENTERED_FUZZY.with(|e| e.borrow_mut().push(hit.obj));
            }
            let b = self.trace(&child, depth + 1, max_depth);
            HAZE_FROM.with(|h| h.set(if crate::envflag::flag("REBORN_HAZEINHERIT") { hz } else { (0.0, None) }));
            let marked = if chain && !inside {
                crate::scene::ENTERED_FUZZY.with(|e| e.borrow_mut().pop());
                FUZZ_EXIT.with(|f| f.borrow_mut().pop()).and_then(|e| e.2)
            } else {
                None
            };
            let q = marked.or_else(|| self.intersect(&child).map(|h| child.o + child.d * h.t));
            crate::scene::ENTERED.with(|e| e.set(was));
            if inside {
                if chain {
                    FUZZ_EXIT.with(|f| {
                        // The walk also passes other surfaces' straight continuations (a flag-8 plane inside
                        // the sphere: sulfurplanet pixel (375, 15), a = 0.51985 with the exit found beyond
                        // the cloud plane); our rays through an ior-1 surface keep the direction only to
                        // rounding, hence the tolerance. REBORN_FUZZYEXACTDIR compares exactly.
                        let same = |a: Vec3, b: Vec3| if crate::envflag::flag("REBORN_FUZZYEXACTDIR") { a == b } else { (a - b).length_squared() < 1e-8 };
                        if let Some(e) = f.borrow_mut().iter_mut().rev().find(|e| e.0 == hit.obj && same(e.1, ray.d) && e.2.is_none()) {
                            e.2 = Some(p);
                        }
                    });
                }
                // A plane met from below (the eye inside its half-space) is shaded and laid over the
                // continuation as when it is met from above. gdb ray tree on the original's Render to
                // Disk of the duck with a new Clouds&Fogs "LowSmogg2" cloud plane at y = 4 (real/
                // dtree_cld.sh cldtree 514 58): the camera ray hits the plane from below at (-9.042, 4,
                // 5.412), its straight continuation returns the sky (0.1491, 0.1598, 0.7544) and the hit
                // (0.1649, 0.1720, 0.5641): opacity 0.3405 over a grey 0.1955. Ours returned the sky.
                // REBORN_PLANEFUZZYEXIT: the continuation alone, as before.
                if !matches!(obj.shape, crate::scene::Shape::Plane { .. }) || crate::envflag::flag("REBORN_PLANEFUZZYEXIT") {
                    return b;
                }
            }
            let t_tex = m.trans_at(p, n).unwrap_or(m.transparency);
            let a = self.fuzzy_opacity(hit.obj, p, q, t_tex);
            fuzzy = Some((a, b));
        }
        // Surface materials with flag 0x2000 (0x5e5407..0x5e55f8): a straight continuation ray is traced
        // from the hit in a fresh context and its colour is stored at ctx+0xcc, where the light loop's
        // sum starts (0x5e280f), so the surface's own lighting is added on top of what lies behind. The
        // continuation is hazed from the eye like any ray. gdb ray tree, citydesertdusklanding's pad (Square
        // Light 5, material flags 0x12048) at pixel (20, 200): ground (0.2619, 0.0950, 0.1934) -> exit hit
        // (0.3528, 0.1045, 0.1695) -> entry hit (0.4295, 0.1121, 0.1494), i.e. only haze toward (1, 0.172, 0)
        // by 0.123 over 9.3 units and again by 0.1185 over 36.1. The same tree shape (one straight child
        // per hit) shows on vlx's light sphere (flags 0x12004, T 0.5), so no separate transmitted ray.
        // REBORN_NOPASS2000 shades such surfaces as ordinary ones.
        let mut behind = Vec3::ZERO;
        // With flag 4 as well (a light's body, 0x12004) the glow below is the whole surface: gdb ray tree, vlx
        // grid pixel (120, 95): the light sphere's entry and exit hits are each (0.0665, 0.0982, 0.1482) +
        // 0.85 × one straight child. REBORN_PASS2000GLOW lets the pass-through take such materials as before.
        let pass2000 = m.bflags & 0x2000 != 0 && m.volume.is_none() && fuzzy.is_none() && depth < 64 && !crate::envflag::flag("REBORN_NOPASS2000")
            && (m.bflags & 4 == 0 || crate::envflag::flag("REBORN_PASS2000GLOW") || crate::envflag::flag("REBORN_NOGLOW4"));
        if pass2000 {
            let child = Ray { o: p + ray.d * child_off(p), d: ray.d };
            let was = crate::scene::ENTERED.with(|e| e.replace(if inside { None } else { Some(hit.obj) }));
            let _media = MediaGuard::new(hit.obj, inside);
            // The child's haze runs from the eye, and every level hazes what it returns again: the three
            // steps above are a ≈ 0.14, 0.123, 0.1185 at 45.4, 36.3 and 36.1 from the camera.
            let hz = hz_own;
            HAZE_FROM.with(|h| h.set((hz.0 + hit.t + 1e-3, Some(hz.1.unwrap_or(ray.o)))));
            behind = self.trace(&child, depth + 1, max_depth);
            HAZE_FROM.with(|h| h.set(if crate::envflag::flag("REBORN_HAZEINHERIT") { hz } else { (0.0, None) }));
            crate::scene::ENTERED.with(|e| e.set(was));
        }
        // Textures are evaluated with the hit's own normal: Bryce's material routine builds the bump from
        // the same evaluation that gives colour and values (0x561540), so their slope terms (texture
        // globals) cannot see the bumped normal. REBORN_TEXBUMPN passes the bumped one as before.
        let nt = if crate::envflag::flag("REBORN_TEXBUMPN") { ns } else { n };
        let base = m.color_at(p, nt);
        // A terrain with a gradient of its own has that for its diffuse colour (0x5e4860..0x5e4928,
        // over the material's before the material routine puts its textures' over either).
        // REBORN_NOGRADIENT: the material's.
        let base = match &obj.shape {
            crate::scene::Shape::Terrain(t) if t.gradient.is_some() && m.plain_colour() && !crate::envflag::flag("REBORN_NOGRADIENT") => {
                obj.xform.as_ref().and_then(|x| t.gradient_at((x.to_local * (p - x.origin)).y)).unwrap_or(base)
            }
            _ => base,
        };

        // Material flag 4 (0x5e4c1a..0x5e4d41, right after the material routine): the shading sample is
        // rewritten to a glow: flags = 0xa0, diffusion 0, ambient colour = diffuse colour, ambience =
        // 0.3 − 0.3·T (0x62c9d0), specularity 0, T = 0.7 + 0.3·T (0x62c9d8 / 0x62c9e0), reflection, ior and the
        // Fresnel terms 0. This is the default material of light objects, whose bodies are surfaces when their
        // flag word has 0x200. gdb ray trees: calypsospacebase's cone light (T 0.502, colour (0.949, 0.992,
        // 0.122)) returns (0.1418, 0.1482, 0.0182) + 0.851 × its straight child at both the entry and the
        // exit hit; vlx's light sphere (T 0.5, white, sky ambient (0.44, 0.65, 0.99)) (0.0665, 0.0982,
        // 0.1482) + 0.85 × child. Sample flag 0x20 keeps shadows off it (0x5e2b41) and 0x80 lets shadow rays
        // through (0x5e4db0 -> 0x5e514a). REBORN_NOGLOW4 shades such materials as ordinary ones.
        if m.bflags & 4 != 0 && m.volume.is_none() && fuzzy.is_none() && !pass2000 && !crate::envflag::flag("REBORN_NOGLOW4") {
            let t0 = m.trans_at(p, nt).unwrap_or(m.transparency);
            let mut color = self.sky.ambient * (self.sky.surface_ambient * 0.3 * (1.0 - t0)) * base;
            if depth < max_depth {
                let child = Ray { o: p + ray.d * child_off(p), d: ray.d };
                let was = crate::scene::ENTERED.with(|e| e.replace((!inside).then_some(hit.obj)));
                let _media = MediaGuard::new(hit.obj, inside);
                let t = self.trace(&child, depth + 1, max_depth);
                crate::scene::ENTERED.with(|e| e.set(was));
                color += t * (0.7 + 0.3 * t0) * m.trans_color_at(p, nt);
            }
            let (hz_off, hz_eye) = hz_own;
            let out = self.sky.atmosphere(color, hz_eye.unwrap_or(ray.o), p, hit.t + hz_off, ray.o);
            // A ray that started inside a volume still gets that volume's layer up to this hit (vlx: the
            // camera sits inside the beam volume around the light; grid pixel (120, 95) returns (0.5137,
            // 0.6626, 0.9322), of which the glow chain is only (0.187, 0.260, 0.380)).
            return self.start_inside_volumes(ray, hit.t, hit.obj, out, depth);
        }

        // Local illumination.
        let l = self.sky.sun_dir;
        // Backlit transparent surfaces (0x5e2ac1..0x5e2ae0): with N·L < 0 and S+0x60 > 0 the light loop
        // uses |N·L|, and the highlight uses −L in place of R. gdb ray tree, renderanimate's clear cone
        // (T 1) at pixel (507, 184): its entry hit gains base·0.73 over the transmitted 0.201 although the
        // sun is behind it. The light is also scaled by the transparency (0x5e2adc), which the first
        // port lacked (it then cost materials1 / animatetutor their passes). gdb ray tree, camerascene's
        // beach ball (T 0.3729): its front hit, facing away from the sun, casts the sun's shadow ray.
        // REBORN_NOBACKLIT leaves such hits unlit.
        // A flag-2 entry hit is shaded with S.T = 0 (0x5e58d4), so it is not backlit: gdb (fzprobe.sh),
        // discogateway pixel (16, 128), Sphere 4's entry with N·L = −0.529: local colour (0.3140, 0.1938,
        // 0.0000) = its ambient term alone. REBORN_FUZZYBACKLIT keeps the backlit rule there.
        let transp = m.trans_at(p, nt).unwrap_or(m.transparency) > 0.0
            && (fuzzy.is_none() || crate::envflag::flag("REBORN_FUZZYBACKLIT"))
            && !crate::envflag::flag("REBORN_NOBACKLIT");
        let ndotl = if transp { ns.dot(l).abs() } else { ns.dot(l).max(0.0) };
        let back_sun = transp && ns.dot(l) < 0.0;
        // Experiment (REBORN_SELFSKIP=inside|all): leave the shaded object out of its own sun test.
        let own = match std::env::var("REBORN_SELFSKIP").as_deref() {
            Ok("all") => Some(hit.obj),
            Ok("inside") if inside => Some(hit.obj),
            _ => None,
        };
        // A backlit surface's shadow ray starts on the light's side of it: Bryce's starts at the hit point
        // and does not meet the surface it leaves. gdb ray tree, camerascenecompleted's beach ball (T 0.3729)
        // at pixel (440, 320): the transmitted ray's hit on the far inner face, (1.706, 1.265, 0.713), sends
        // a sun ray that meets nothing (T 1.0000) and its local colour is (0.4199, 0.4199, 0.2141), i.e.
        // diffuse × 0.373 (the backlit scale alone); the front hit, (1.793, 1.292, 0.484), sends one that
        // crosses the ball once, leaving at (1.745, 1.355, 0.512) with T 0.3729. Started on the viewer's
        // side, ours crossed the far face's own skin (local (0.307, 0.307, 0.138)).
        // REBORN_SHADOWSTARTN keeps the viewer-side start.
        let through = !crate::envflag::flag("REBORN_SHADOWSTARTN");
        let sun_n = if back_sun && through { -n } else { n };
        let sun_entered = EnteredGuard(crate::scene::ENTERED.with(|e| e.get()));
        if back_sun && through {
            crate::scene::ENTERED.with(|e| e.set(if inside { None } else { Some(hit.obj) }));
        }
        // The shadow ray starts inside the hit object when the hit was seen from inside and the ray leaves
        // on the viewer's side, or seen from outside and the ray leaves through the surface.
        let closed = m.volume.is_none() && !matches!(obj.shape, crate::scene::Shape::Plane { .. });
        // A surface that lies inside another transparent solid (reached by a ray that entered it) starts its
        // shadow rays inside that solid, which then filters them by its interior colour like any stretch
        // inside (shadow_inside_cost). gdb ray tree on creatingobjectscompleted's Render to Disk
        // (workdata/disktreep.sh, pixels (75, 305), (300, 280), (200, 460)): the seabed under the OCEAN slab
        // (T 0.44068, interior (0, 0.573, 0.973)) returns (0.21265, 0.26506, 0.30167) = ambient 0.1963 + the
        // sun's 0.108 x (0.15 + 0.85 x interior), where ours had the grey 0.3042. REBORN_NOMEDIUMSHADOW
        // leaves such rays unfiltered.
        let medium = sun_entered.0.filter(|&mo| {
            let mm = &self.objects[mo].material;
            mo != hit.obj && mm.volume.is_none() && !matches!(self.objects[mo].shape, crate::scene::Shape::Plane { .. }) && !crate::envflag::flag("REBORN_NOMEDIUMSHADOW")
        });
        // A mesh (an open sheet) inside a transparent solid starts its shadow rays inside that solid, whatever
        // ray reached it. gdb light loop, thelight pixel (170, 233) (workdata/disklight.sh): at the lightning's
        // hit (-30.344981, 40.123655, 57.899811) inside the glass ball, reached by the continuation of
        // another lightning hit, the lamp's shadow call returns T 0.631314 = 0.644068 (one lightning
        // crossing) x 0.98018 (the ball's e^(-2 (ior - 1))) and the filter (.., 0.83485, 0.86667), the
        // ball's interior colour; ours charged nothing (the incoming ray's inside object was the
        // lightning). REBORN_MESHNOENCL leaves it out.
        let medium_from_mesh = medium.is_none() && matches!(obj.shape, crate::scene::Shape::Mesh(_)) && !crate::envflag::flag("REBORN_MESHNOENCL");
        let medium = medium.or_else(|| medium_from_mesh.then(|| self.enclosing_solid(hit.obj, p)).flatten());
        // The inside object of a shadow ray is the incoming ray's: a hit seen from outside whose shadow ray
        // leaves through the surface (the light is inside the object) does not count as starting inside
        // it. gdb light loop on thelight (workdata/lightpx.sh thelight 150 107), the glass ball's outer
        // surface lit by the lamp at its centre: after the shadow call T 1.00000 and filter (1, 1, 1), I
        // 6.4 -> 5.77255; ours charged the inside cost, T 0.982 and filter (0.873, 0.880, 0.859). Rays from
        // the ball's inner face keep the cost (T 0.9802, shadow_inside_cost). REBORN_SHADOWINGEOM restores
        // the geometric rule.
        let geom_in = crate::envflag::flag("REBORN_SHADOWINGEOM");
        // ... also when their shadow ray leaves through the surface: gdb light loop with shadow rays,
        // torusballet's Render to Disk pixel (440, 300) (workdata/disklight.sh, shadowlist.sh): at the exit
        // hits of rays inside the glass tori, (1.549904, 2.199723, 1.098460), (0.050600, 1.514855,
        // 1.868251), (0.643973, 1.672115, 1.479490), the lamp's ray starts 1e-4 outside the surface, meets
        // nothing and comes back with T 0.330382, 0.342026, 0.341203 (direction y 0.9657, 0.9715, 0.9787),
        // the sun's with 0.0561, 0.0552, 0.0560 (y 0.1587): the cloud factor (0.92 x y on the floor
        // nearby) times 0.37 = e^(-2 (ior - 1)), the cost of a ray that started inside. Ours charged
        // nothing there (lamp T 0.969). REBORN_SHADOWOUTFREE keeps those rays free.
        let out_free = crate::envflag::flag("REBORN_SHADOWOUTFREE");
        // A hit seen from inside counts only when the ray is in that object's medium: a shadow ray copies
        // its parent's medium pointer (ctx+0x128, 0x5e737e..0x5e7392; docs/re-notes/shadow-inside.md), set
        // only by entering a surface. gdb ray tree, eteggs' Render to Disk pixel (105, 444)
        // (real/dtree_egn.sh): a ray reflected off the glass shard meets the back of the opaque sand terrain
        // in the same group at (-2.5859333994212523, 0.08613331526869941, -0.23548534126219875) and comes
        // back fully lit, (0.6077, 0.5325, 0.3629); ours charged its shadow ray the inside cost of that
        // terrain (e^(-2 (1.33 - 1)) = 0.517), (0.5298, 0.4649, 0.3314). REBORN_SHADOWINSIDEGEOM keeps the
        // geometric test.
        let inside_med = inside && (crate::envflag::flag("REBORN_SHADOWINSIDEGEOM") || MEDIA.with(|md| md.borrow().contains(&hit.obj)));
        let starts_in = |through_surface: bool| (closed && ((inside_med && !out_free) || ((inside != through_surface) && (inside_med || geom_in)))).then_some(hit.obj).or(medium);
        SHADOW_IN.with(|c| c.set(starts_in(back_sun && through)));
        // On a terrain the shadow ray leaves from the light's side of the hit triangle, P ± 1e-4·G with G
        // the triangle's own normal: sulfurplanet pixel (60, 380), origin − hit = 1.00e-4 × (0.281, −0.894,
        // 0.349) = −G (ours: G (−0.28105, 0.89402, −0.34891), G·L = −0.045) while the smoothed normal has
        // N·L = +0.0285; brycetitleart grid pixel (188, 38), hit (2.91509, 11.98018, −54.00916), origin
        // (2.91514, 11.98017, −54.00907), behind the facet, toward the lamps. So a facet turned from the light
        // can shadow itself, or be lit from behind through the terrain's open base. A cloud plane seen from
        // below (sulfurplanet pixel (370, 290)) starts at y = 20.0001 the same way. With Bryce's vertex
        // normals (TerrainShape::new) brycetitleart then lights 222 of the reference's 222 pixels and one
        // more (0.9993); with the shading-normal side 104. Other shapes keep the shading-normal side.
        // REBORN_TERRSHADOWSIDE=n restores it for terrains.
        let terr_side = std::env::var("REBORN_TERRSHADOWSIDE").as_deref() != Ok("n");
        // Every shape: the shadow ray starts at hit + 1e-4 G on the light's side of the geometric surface,
        // also when the bumped normal faces a light that the surface itself faces away from. gdb ray tree
        // with shadow rays on discorock (workdata/disknorm.sh discorock 306 192): Sphere 1 at (-1.60700343,
        // 5.14283583, 1.97393929), geometric normal (-0.358422, 0.669752, 0.650359), shading (0.320256,
        // 0.676205, 0.663463), G·L = -0.0015 for the lamp: its shadow ray starts at (-1.60696759,
        // 5.14276886, 1.97387425) = hit - 1e-4 G, inside the sphere, and is stopped by the sphere 0.03 on
        // (T 0); pixel (0.7261, 0.7054, 0.8501). Ours started on the viewer's side, grazed past and lit
        // the point: (1.0992, 1.0868, 1.5202). REBORN_SHADOWSIDEN keeps the old side for other shapes.
        // Meshes are surfaces, not solids, and keep the old side (flipping them made duck worse).
        let any_side = !crate::envflag::flag("REBORN_SHADOWSIDEN") && !matches!(obj.shape, crate::scene::Shape::Mesh(_));
        let light_side = |l: Vec3, fallback: Vec3| match hit.geo {
            Some(g) if terr_side => if g.dot(l) >= 0.0 { g } else { -g },
            _ if any_side && fallback.dot(l) < 0.0 && fallback.dot(n).abs() > 0.999 => -fallback,
            _ => fallback,
        };
        // A ray started on the far side of a closed object runs inside it and meets its own far face.
        let far_start = |l: Vec3, fallback: Vec3| any_side && hit.geo.is_none() && fallback.dot(l) < 0.0 && fallback.dot(n).abs() > 0.999 && m.volume.is_none() && !matches!(obj.shape, crate::scene::Shape::Plane { .. });
        // Not for surface materials with flag 0x2000: Bryce's shadow test of those (0x5e4e7b) asks the
        // object's counter parity, which the shaded hit itself leaves at 0 (its continuation is traced and
        // undone before the light loop). gdb, calypsospacebase's Render to Disk pixel (448, 40)
        // (real/lightloop.sh, real/dtree_any.sh): Sphere 2 (flags 0x12040) hit at (33.4724, 47.2643,
        // 233.0661), N.L of the sun 0.3425, geometric N.L −0.0102; its shadow ray starts 1e-4 inside, meets
        // the sphere 1.0 on and returns T 1 (I stays 1.1255); the far-side hit's shadow ray (parity 1) T 0.
        // Ours stopped the first one and left the streaks of that texture unlit. REBORN_FARSTART2000 keeps it.
        let pass_free = obj.material.bflags & 0x2000 != 0 && obj.material.volume.is_none() && !crate::envflag::flag("REBORN_FARSTART2000");
        if far_start(self.sky.sun_dir, sun_n) && !pass_free {
            crate::scene::ENTERED.with(|e| e.set(Some(hit.obj)));
        }
        let sun_n = light_side(self.sky.sun_dir, sun_n);
        // A plane whose bumped normal turns toward a light that is on the far side of the plane (seen from
        // below, the sun above) is lit without a shadow ray. gdb ray tree with shadow rays on sulfurplanet's
        // Render to Disk (ALL=1 workdata/disktreep.sh sulfurplanet 444 157): the cloud plane at y = 20, hit
        // from below at (17.78089857, 20, 56.76671262), returns (1.0343, 0.1013, 0) and spawns no shadow
        // ray: ambient (0.714, ..) plus the full diffuse term of N·L 0.46; ours sent the ray up from 1e-4
        // below, met the plane itself (T 0) and kept only the floor, (0.7320, 0.0557, 0).
        // Not for boolean faces owned by a plane (eteggs's crack walls). REBORN_FARSIDESHADOW traces the
        // ray as before.
        let far_side = matches!(obj.shape, crate::scene::Shape::Plane { .. }) && obj.csg.is_none_or(|(g, _)| g == 0) && m.volume.is_none() && ndotl > 0.0 && n.dot(self.sky.sun_dir) < 0.0 && !crate::envflag::flag("REBORN_FARSIDESHADOW");
        let (vis, sun_tint) = if ndotl <= 0.0 {
            (0.0, Vec3::ONE)
        } else if far_side || receives_none(m) {
            (1.0, Vec3::ONE)
        } else if !crate::envflag::flag("REBORN_SUNTRANSMIT") || own.is_some() {
            // The sun keeps the scalar test for now: with Bryce's transmit rule it gains on some
            // scenes and loses on others (volumes on the shadow ray are not decoded yet).
            self.sun_visibility_col(p, sun_n, own)
        } else {
            self.transmit(shadow_start(p, sun_n, self.sky.sun_dir), self.sky.sun_dir, f32::INFINITY)
        };
        drop(sun_entered);
        SHADOW_IN.with(|c| c.set(None));
        // Cloud shadows: a sun shadow ray that reaches the sky is attenuated by the cloud layers
        // (Bryce 0x594130; beautdesert2's foreground gets T = 0 there). REBORN_NOCLOUDSHADOW skips it.
        let vis = match (&self.sky.exact_clouds, &self.sky.bryce) {
            (Some(cl), Some(b)) if vis > 0.0 && !receives_none(m) && !crate::envflag::flag("REBORN_NOCLOUDSHADOW") => vis * cl.shadow(p, self.sky.sun_dir, b.flags),
            _ => vis,
        };
        // Bryce's shadow lerp I·(T + (1 − T)·X) (0x5e2b82..0x5e2ba4) with X = sky record 416 (stored as
        // 1 − shadow intensity; gdb on booleanwaist: X = 0.54 = its record 416). REBORN_FIXEDSHADOW keeps
        // the old constant 0.85 intensity.
        let shadow_x = if crate::envflag::flag("REBORN_FIXEDSHADOW") { 1.0 - self.sky.shadow_intensity } else { self.sky.diffuse_floor };
        let shadow = vis + (1.0 - vis) * shadow_x;
        // A backlit transparent surface also scales the light by its transparency (0x5e2adc: I·S+0x60).
        let shadow = if back_sun && !crate::envflag::flag("REBORN_BACKLITFULL") { shadow * m.trans_at(p, nt).unwrap_or(m.transparency) } else { shadow };
        // The light colour is lerped toward itself the same way: lc·(f + (1 − f)·X) (0x5e2bd8..0x5e2cd7,
        // X still on the FPU stack); an opaque hit leaves f = 0 (gdb: booleanwaist's shadowed floor).
        let sun_tint = if crate::envflag::flag("REBORN_FIXEDSHADOW") { sun_tint } else { sun_tint + (Vec3::ONE - sun_tint) * shadow_x };
        let amb_k = m.value_ch(1, p, nt).or(m.pict_value(1, p)).unwrap_or(m.ambient);
        let diff_k = m.value_ch(0, p, nt).or(m.pict_value(0, p)).unwrap_or(m.diffuse);
        let spec_k = m.value_ch(2, p, nt).or(m.pict_value(2, p)).unwrap_or(m.specular);
        // A texture-driven reflection channel overwrites the specularity sample with diffusion − value
        // (0x562570..0x5625a9: v + S+0x40 is stored, then max(0, S+0x10 − v) is stored over it). gdb
        // (workdata/chanprobe.sh) on technocity's buildings (diffusion 0.7843, specularity 0.22): S+0x40 =
        // 0.7843, 0.5968, 0.5195 where the texture value is 0, 0.1875, 0.2648. REBORN_NOREFLSPEC keeps the
        // material's specularity.
        let spec_k = match m.value_ch(3, p, nt) {
            Some(v) if !crate::envflag::flag("REBORN_NOREFLSPEC") => (diff_k - v).max(0.0),
            _ => spec_k,
        };
        // The highlight carries the light colour twice: 0x5e3098..0x5e30d2 multiply specular colour, factor and
        // power by the light colour (esp+0x10), and 0x5e313d.. multiplies the sum of that and the diffuse
        // term by colour · intensity / falloff again. REBORN_SPECLC1 keeps it once.
        let spec_lc2 = !crate::envflag::flag("REBORN_SPECLC1");
        let metallic = m.value_ch(4, p, nt).unwrap_or(m.metallic);
        let ambient = self.sky.ambient * (self.sky.surface_ambient * amb_k) * m.ambient_at(p, nt).or(m.ambient_color).unwrap_or(base);
        // Calibrated on a plain sphere rendered by Bryce: diffuse = c·d·(0.93·N·L·sun + 0.096),
        // i.e. (1 - w)·N·L + w with w = 0.1 from the sky record.
        let w = if crate::envflag::flag("REBORN_NOFLOOR") { 0.0 } else { self.sky.diffuse_floor };
        let diffuse = if self.sky.exact_fill {
            // Bryce's light loop (0x5e2680) has no diffuse floor: the sun adds N·L only; the sky fill
            // below is its only light from above.
            base * diff_k * ndotl * self.sky.sun_color * sun_tint * shadow
        } else if !crate::envflag::flag("REBORN_FLOORLIT") {
            base * diff_k * (ndotl * (1.0 - w) + w) * self.sky.sun_color * shadow
        } else {
            base * diff_k * (ndotl * self.sky.sun_color * shadow * (1.0 - w) + Vec3::splat(w))
        };
        let h = (l - ray.d).normalize();
        let spec_c = if m.spec_col_is_diffuse { base } else { m.spec_color_at(p, nt) };
        let spec = if spec_k > 0.0 && ndotl > 0.0 && m.spec_exp.is_some() && !crate::envflag::flag("REBORN_BLINNSUN") {
            // The sun goes through the same light loop as light objects (0x5e2ed3..0x5e3198): Phong
            // x = R·V raised to 255·(1 − e) per channel, weighted like its diffuse term by the light
            // colour and the shadow-lerped intensity (esp+0x20, 0x5e313d..).
            let e = m.spec_exp.unwrap_or(Vec3::ONE);
            let r = if back_sun { -l } else { ns * (2.0 * ndotl) - l };
            let x = r.dot(-ray.d);
            if x > 0.0 {
                let pw = |e: f32| x.powf(255.0 * (1.0 - e));
                let lc2 = if spec_lc2 { self.sky.sun_color * (255.0 / 287.0) * sun_tint } else { Vec3::ONE };
                spec_c * Vec3::ONE.lerp(base, metallic) * spec_k * Vec3::new(pw(e.x), pw(e.y), pw(e.z)) * shadow * self.sky.sun_color * sun_tint * lc2
            } else {
                Vec3::ZERO
            }
        } else if spec_k > 0.0 && ndotl > 0.0 {
            spec_c * Vec3::ONE.lerp(base, if crate::envflag::flag("REBORN_NOMETALSPEC") { 0.0 } else { metallic }) * spec_k * std::env::var("REBORN_SPECK").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0) * ns.dot(h).max(0.0).powf(m.shininess) * vis * self.sky.sun_color * sun_tint
        } else {
            Vec3::ZERO
        };
        let envk = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        // Light objects: colour · intensity · k / d², shadowed (k fitted on reference renders).
        let mut lit = Vec3::ZERO;
        let mut lit_spec = Vec3::ZERO;
        let lk = envk("REBORN_LIGHTK", if crate::envflag::flag("REBORN_OLDFALL") { 0.6 } else { 1.0 });
        for l in self.lights.iter().filter(|l| !l.dark()) {
            let to = l.position - p;
            // Only the sun shines from a direction; a parallel light's rays come from its centre like
            // any light's, its column says where they go (0x5e29c8, 0x5e70f5; real/na7 s3).
            let (d2, ld, far) = match l.far_dir() {
                Some(dir) => (1.0, -dir, true),
                None => {
                    let d2 = to.length_squared().max(1e-4);
                    (d2, to / d2.sqrt(), false)
                }
            };
            let nl_raw = ns.dot(ld);
            let nl = if transp { nl_raw.abs() } else { nl_raw };
            if nl <= 0.0 {
                continue;
            }
            // Backlit: start on the light's side (see the sun's ray above).
            let back_l = transp && nl_raw < 0.0 && through;
            let shadow_ray = Ray { o: shadow_start(p, light_side(ld, if back_l { -n } else { n }), ld), d: ld };
            let _l_entered = EnteredGuard(crate::scene::ENTERED.with(|e| e.get()));
            if back_l {
                crate::scene::ENTERED.with(|e| e.set(if inside { None } else { Some(hit.obj) }));
            } else if far_start(ld, n) {
                crate::scene::ENTERED.with(|e| e.set(Some(hit.obj)));
            }
            SHADOW_IN.with(|c| c.set(starts_in(back_l)));
            SHADOW_IN_MESH.with(|c| c.set(medium_from_mesh));
            let old_shadow = crate::envflag::flag("REBORN_OLDSHADOW");
            let reach = if far && l.kind == crate::scene::LightKind::Parallel && crate::scene::parallel_columns() { l.column_reach(p, ld) } else if far { f32::INFINITY } else { d2.sqrt() };
            let (tr, tcol) = if l.no_shadow || receives_none(m) || crate::envflag::flag("REBORN_NOLIGHTSHADOW") {
                (1.0, Vec3::ONE)
            } else if old_shadow {
                let b = self.light_blocked(shadow_ray.o, shadow_ray.d, reach);
                (if b { 0.0 } else { 1.0 }, Vec3::ONE)
            } else {
                self.transmit(shadow_ray.o, shadow_ray.d, reach)
            };
            // A local light's shadow ray that meets nothing gets the cloud layers' factor like the sun's
            // (the miss branch of the shadow routine, 0x594130). gdb ray tree (ALL=1) and workdata/lightpx.sh,
            // torusballet grid pixel (210, 169): the ground point (5.2246, 0.0010, −0.3965), lamp 10.2 away
            // along (−0.5033, 0.8628, 0.0477), nothing between: T = 0.79016 (examples/cloudshadow gives
            // 0.7386 for that ray, and 0.1587 against Bryce's 0.1478 for the sun's). REBORN_NOLAMPCLOUD
            // leaves lamps out.
            let tr = match (&self.sky.exact_clouds, &self.sky.bryce) {
                (Some(cl), Some(b)) if tr > 0.0 && !l.no_shadow && !receives_none(m) && !crate::envflag::flag("REBORN_NOLAMPCLOUD") && !crate::envflag::flag("REBORN_NOCLOUDSHADOW") => {
                    tr * cl.shadow(p, ld, b.flags)
                }
                _ => tr,
            };
            // Bryce's light loop lerps the light's intensity by the shadow amount (0x5e2b82..0x5e2ba4):
            // I·(T + (1 − T)·X), X a render-wide value (gdb on booleanwaist: X = 0.54 for both its light
            // object and the sun, i.e. 1 − shadow intensity). REBORN_NOSHADOWLERP keeps blocked lights dark.
            let x = if crate::envflag::flag("REBORN_NOSHADOWLERP") { 0.0 } else { shadow_x };
            let tr = tr + (1.0 - tr) * x;
            // A backlit transparent surface scales a lamp's light by its transparency too (0x5e2adc: I x
            // S+0x60), as the sun's. gdb light loop, thelight's Render to Disk pixel (361, 235)
            // (workdata/disklight.sh): the glass ball's outer surface at (-31.648280, 40.065958,
            // 58.283089), lamp inside (N·L = -0.954): I 6.4 -> 5.772549 = x 0.90196 after a shadow call
            // with T 1; highlight 0.99608 x 5.772549 / 1.453639 x 0.032058. Ours kept 6.4: local red 0.141
            // against 0.127, pixel (0.5135, 0.3963, 0.9348) against Bryce's (0.4997, 0.3963, 0.8825).
            // REBORN_LAMPBACKFULL keeps the full intensity.
            let tr = if transp && nl_raw < 0.0 && !crate::envflag::flag("REBORN_LAMPBACKFULL") { tr * m.trans_at(p, nt).unwrap_or(m.transparency) } else { tr };
            let blocked = tr <= 0.0;
            let beam = l.beam_at(p, -ld) * tr;
            if beam <= 0.0 {
                continue;
            }
            let tcol = if crate::envflag::flag("REBORN_NOSHADOWLERP") { tcol } else { tcol + (Vec3::ONE - tcol) * x };
            let tint = l.gel_tint(-ld) * tcol * l.mat_tint(p);
            if SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) {
                eprintln!("  light ld {ld:?} ns {ns:?} p {p:?}"); eprintln!("  light at {:.3}: nl {nl:.4} dist {:.4} tr {tr:.3} beam {beam:.3} fall {:.4} colour {:.4} tint {tint:.4} I {}", l.position, d2.sqrt(), l.falloff(d2), l.color, l.intensity);
            }
            if !blocked {
                // A parallel light (Bryce's C3dCubeLight) still falls off with the distance from its centre:
                // real duck with a new one (intensity 5, linear falloff, centre 3.25 above the water) adds
                // (51, 26, 4) to the lit square, ours without falloff (200, 103, 15), 1/(d + 1) = 0.255.
                let fall = if l.kind == crate::scene::LightKind::Parallel && crate::scene::parallel_columns() { l.falloff(to.length_squared().max(1e-4)) } else if far { 1.0 } else { l.falloff(d2) };
                lit += l.color * tint * (l.intensity * lk * nl * beam / fall);
                if spec_k > 0.0 && !crate::envflag::flag("REBORN_NOLIGHTSPEC") {
                    if let (Some(e), None) = (m.spec_exp, std::env::var_os("REBORN_BLINNLIGHT")) {
                        // Bryce's light loop (0x5e2ed3..0x5e2fa8): R = 2(N·L)N − L, x = R·V, and per
                        // channel x^(255·(1 − e)) with e the specular exponent colour (S+0x48).
                        let r = if transp && nl_raw < 0.0 { -ld } else { ns * (2.0 * nl) - ld };
                        let x = r.dot(-ray.d);
                        if SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) {
                            eprintln!("    highlight x {x:.5} exponent colour {e:.4}");
                        }
                        if x > 0.0 {
                            let pw = |e: f32| x.powf(255.0 * (1.0 - e));
                            let lc2 = if spec_lc2 { l.color * tint } else { Vec3::ONE };
                            lit_spec += l.color * tint * lc2 * Vec3::new(pw(e.x), pw(e.y), pw(e.z)) * (l.intensity * lk * beam / fall);
                        }
                    } else {
                        let h = (ld - ray.d).normalize();
                        lit_spec += l.color * tint * (l.intensity * lk * beam / fall * ns.dot(h).max(0.0).powf(m.shininess));
                    }
                }
            }
        }
        // Sky fill light (Bryce 0x5e3232): from above, no shadow test.
        let fill = if self.sky.fill != Vec3::ZERO && ns.y > 0.0 {
            base * self.sky.fill * ((diff_k + amb_k) * 0.5 * ns.y)
        } else {
            Vec3::ZERO
        };
        let local = fill + ambient * envk("REBORN_AMBK", 1.0) + diffuse * envk("REBORN_DIFFK", 1.0) + base * diff_k * lit
            + spec_c * Vec3::ONE.lerp(base, metallic) * spec_k * envk("REBORN_LSPECK", 1.0) * lit_spec;

        // A textured reflection channel is the texture's value times the channel constant (memory 0x2c4):
        // 0x562544 `fld [esi+0x2c4]; fmul st(1); fstp [edi+0x78]` (only when the constant is > 0).
        // gdb on wetdune2's ground: S+0x78 = 0.353 x our texture value at three hits. REBORN_RAWREFL
        // keeps the raw texture value.
        let mut kr = match m.value_ch(3, p, nt) {
            Some(v) if !crate::envflag::flag("REBORN_RAWREFL") => if m.reflection > 0.0 { v * m.reflection } else { 0.0 },
            Some(v) => v,
            None => m.reflection,
        };
        let mut kt = if fuzzy.is_some() || pass2000 { 0.0 } else { m.trans_at(p, nt).unwrap_or(m.transparency) };
        // The tracer lerps toward the transmitted colour only when the shading sample's flags (the
        // material flag word, 0x5678a0 copies memory 0x324 to S+0) have 8: 0x5e674c `test byte ptr
        // [esp+0x118], 8; je 0x5e69c9`. Every other transparent material goes through the weighted
        // transmission 0x5e3630 (added on top, filtered by the transparent colour); gdb on
        // arrangingobjectscompleted's beach ball: S flags 0x10040, T 0.3729. REBORN_TRANSLERPALL keeps
        // the old lerp for every non-refracting material.
        let flag8_rule = !crate::envflag::flag("REBORN_TRANSLERPALL") && m.bflags != 0;
        // A refracting material with flag 8 is shaded as one without an index: the tracer sets the sample's
        // index to 1 and its weight constant c (S+0xc0, from memory 0x350) to 0 when the material's flags
        // have 8 (0x5e4d4c..0x5e4d98), so the reflection weight is R and the transmission T (0x5e3480), and
        // the flag-8 lerp toward a straight child follows. gdb, channelmarker's Render to Disk pixel (185,
        // 479) (real/rwin.sh, real/dtree_ra.sh): the lamp glass (flags 0x10048, T 0.8305, ior 1.78, memory
        // c 0.9996) has S c = 0 at every hit and weights R = 0.00266, 0.0898, 0.0848 (its textured
        // reflection), and each hit spawns the refraction child (0x5e65d2) and the straight one (0x5e68f9);
        // the reflected ray's colour there is (7.9634, 2.8057, 1.7443). Ours weighted by Fresnel (R 0.271)
        // with no lerp: (3.1864, 1.8492, 1.7050). REBORN_FLAG8FRESNEL keeps the Fresnel weights.
        let f8_plain = m.fresnel && m.bflags & 8 != 0 && !crate::envflag::flag("REBORN_FLAG8FRESNEL");
        let lerp_t = !crate::envflag::flag("REBORN_NOTRANSLERP") && (!m.fresnel || f8_plain) && (!flag8_rule || m.bflags & 8 != 0);
        let weighted = m.fresnel || (flag8_rule && !lerp_t);
        if weighted && !crate::envflag::flag("REBORN_SCHLICK") && (m.fresnel || kt > 0.0) {
            // Bryce's reflection/transmission weights (0x5e3480 / 0x5e3630): with
            // c = 1 − e^(−10·(ior − 1)) and p = (0.98·|cos|)^0.8, transmission T·(1 + c·(p − 1)),
            // and reflection gains what transmission lost: R + T − that.
            let c = if f8_plain { 0.0 } else { 1.0 - (-10.0 * (m.ior - 1.0).max(0.0)).exp() };
            // Where the bumped normal faces away from the viewer ((-d)·N < 0) both weights take the geometric
            // normal's cosine: the tracer has replaced the shading normal by then (ctx+0x168 = G, see the
            // reflection below). gdb ray tree, watertest's far water (workdata/disktreep.sh watertest 115
            // 200): N·d = +0.097, Bryce reflects about (0, 1, 0) (ray (0.96856446, 0.01548132, -0.24828052),
            // the mirrored camera ray) with weight 0.9129 = R + T - T(1 + c((0.98 x 0.01548)^0.8 - 1)); with
            // the bumped normal's cosine ours had 0.805; the pixel (0.92316, 0.74362, 0.50431) is now
            // (0.9232, 0.7436, 0.5043), and an antialiasing sample (workdata/diskaa.sh) (0.912713, 0.709576,
            // 0.529893) is (0.9128, 0.7096, 0.5299). A reflection that merely dips below the surface with a
            // normal still facing the viewer keeps the bumped cosine (taking G there made watertest worse:
            // more than 16 off 0.215 % -> 0.849 %). REBORN_WEIGHTNS keeps the bumped normal's cosine.
            let swap = !crate::envflag::flag("REBORN_BUMPREFL") && !crate::envflag::flag("REBORN_WEIGHTNS") && (-ray.d).dot(ns) < 0.0;
            // On a terrain the geometric normal is the hit triangle's own (Hit::geo), as for the reflected
            // ray below, not the smoothed one. gdb ray tree, eteggs' Render to Disk pixel (105, 444)
            // (real/dtree_egn.sh): a ray inside the glass shard leaves it at (-2.6847200095377532,
            // 0.02974923391032258, -0.4970199716695949), G (0.130546, 0.535926, 0.834111), and its reflected
            // child is the mirror about G; the hit returns (0.3055, 0.3206, 0.2052) from children (0.7036,
            // 0.6460, 0.4676) and (0.1856, 0.3361, 0.1510). Ours weighted them by the smoothed normal's
            // cosine (0.444 against G's 0.237): (0.2338, 0.2747, 0.1592). REBORN_WEIGHTSMOOTH keeps that.
            let g_w = hit.geo.filter(|_| !crate::envflag::flag("REBORN_WEIGHTSMOOTH")).unwrap_or(n);
            let (n_r, n_t) = if swap { (g_w, g_w) } else { (ns, ns) };
            let tm_of = |nn: Vec3| kt * (1.0 + c * ((0.98 * ray.d.dot(nn).abs()).powf(0.8) - 1.0));
            // R is the sample's reflection (S+0x78): the textured value times the channel constant, for
            // every refracting material. gdb, channelmarker pixel (185, 479) (real/rwin.sh): the water's
            // weight at (-0.55857051, 0.80479613, -7.40902857) is 0.1333118 = R 0.0015594 + T 0.2542 x c
            // 0.9631 x (1 - (0.98 x 0.38859)^0.8); ours took the constant (0.0039) for R: 0.1357.
            // REBORN_FRESNELRCONST keeps the constant.
            let textured_r = (f8_plain || !crate::envflag::flag("REBORN_FRESNELRCONST")) && m.value_ch(3, p, nt).is_some();
            let r0 = if m.fresnel && textured_r { kr * m.min_reflect } else if m.fresnel { m.min_reflect } else { kr };
            kr = r0 + kt - tm_of(n_r);
            kt = tm_of(n_t);
        } else if m.fresnel {
            let f = schlick((-ray.d).dot(ns).clamp(0.0, 1.0), m.ior);
            let f = m.min_reflect + (1.0 - m.min_reflect) * f;
            kr *= f;
            if !(lerp_t && !crate::envflag::flag("REBORN_TRANSFRES")) {
                kt *= 1.0 - f;
            }
        }
        // Calibrated: transparency 0.5 leaves Bryce's surface shading at 0.97x (it adds the transmitted
        // light rather than replacing the local term).
        let kl = if crate::envflag::flag("REBORN_OLDTRANS") {
            (1.0 - kr - kt).max(0.0)
        } else if !crate::envflag::flag("REBORN_OLDREFL") && (!m.fresnel || !crate::envflag::flag("REBORN_FRESNELKL")) {
            // Bryce adds reflected light on top of the surface shading (reflection 60 on the striped
            // blanket keeps the stripes; also scores better over the reference set). Refracting
            // materials too: gdb ray tree, skeletondream's ground (ior 1.4237, R weight 0.2778) at
            // (0.078, 0.001, −4.239): the colour before the reflected child returns is the full local
            // (0.1847, 0.7369, 0.2547) and after it (0.3560, 0.8188, 0.3654) = local + 0.2778·(0.6167,
            // 0.2949, 0.3987); ours scaled the local term by 1 − R (0.555 green). REBORN_FRESNELKL
            // keeps that scale.
            1.0
        } else {
            (1.0 - kr).max(0.0)
        };

        if (depth == 0 || crate::envflag::flag("REBORN_PROBEALL")) && SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) {
            match &m.texture {
                crate::material::Texture::Bryce { tex, space, fallback, .. } => eprintln!("  texture: bryce at {:?} fallback {fallback:.3} colour_known {} ncomp {}", space.apply(p), tex.colour_known(), tex.ncomp),
                crate::material::Texture::Solid(c) => eprintln!("  texture: solid {c:.3}"),
                _ => eprintln!("  texture: other"),
            }
            eprintln!("  shade[d{depth} p {p:.3} o {:.3} dir {:.3}]: base {base:.3}", ray.o, ray.d);
            if crate::envflag::flag("REBORN_PROBEFULL") {
                eprintln!("    full: p {p:.8} o {:.8} dir {:.9} lane {:?}", ray.o, ray.d, crate::scene::ray64_of(ray));
            }
            eprintln!("  shade: fill {fill:.4} lit_spec {lit_spec:.4} spec_c {spec_c:.4} spec_k {spec_k:.4} metallic {metallic:.4}");
            eprintln!("  shade: base {base:.3} diff_k {diff_k:.3} amb_k {amb_k:.3} ambient {ambient:.3} diffuse {diffuse:.3} lit {lit:.3} spec {spec:.3} local {local:.3} kl {kl} kr {kr} kt {kt} ndotl {ndotl:.3} shadow {shadow:.3} n {ns:.3} trans_c {:.3} interior {:.3} ior {} bflags {:#x}", m.trans_color, m.interior, m.ior, m.bflags);
        }
        // A ray inside a transparent object adds no surface shading where it leaves it: only what it
        // transmits and reflects (gdb ray tree, renderanimate's cone: the exit hit's colour equals its
        // transmitted child, 0.2010). Opt-in (REBORN_INSIDENOLOCAL, with
        // REBORN_BACKLIT): camerascenecompleted's reference shows a ball's back faces shaded from inside.
        let (local, spec) = if inside && transp && crate::envflag::flag("REBORN_INSIDENOLOCAL") { (Vec3::ZERO, Vec3::ZERO) } else { (local, spec) };
        let mut color = local * kl + spec + behind;
        let mut refl_add = Vec3::ZERO;
        let w_in = RAY_W.with(|w| w.get());
        let wcut = !crate::envflag::flag("REBORN_NOWEIGHTCUT");
        let heavy = |w: Vec3| (w.x + w.y + w.z) * 0.333333 > 0.001;
        if depth < max_depth {
            let w_refl = w_in * kr * if m.fresnel && crate::envflag::flag("REBORN_FRESNELNOTINT") { Vec3::ONE } else { Vec3::ONE.lerp(base, metallic) };
            if if wcut { kr > 0.0 && heavy(w_refl) } else { kr > 0.005 } {
                // The reflection uses the shading normal, but if that sends the ray below the geometric
                // surface the geometric normal replaces it (0x5e5d47 `R·G < 0` -> ctx+0x168 = G, R
                // recomputed; needs render flag 0x10). gdb ray tree, creatingobjectscompleted's water at a
                // grazing angle: Bryce's reflected ray goes up to the sky where ours went under the
                // surface. REBORN_BUMPREFL keeps the bumped normal.
                // G is the hit facet's own normal where the hit has one (terrains, meshes: hit.n is the
                // smoothed normal). gdb ray tree, eteggs' Render to Disk pixel (211, 334) (workdata/
                // treecmp.sh): leaving the glass terrain at (-0.61867312, 0.64289898, 2.13297089) along
                // (0.22057776, -0.28149385, 0.93386651), Bryce's reflected ray is (-0.17516147, -0.95809316,
                // -0.22666264), the mirror in (0.2826, 0.4832, 0.8288) = the facet normal (ours: 0.2826,
                // 0.4831, 0.8287); ours mirrored in the smoothed normal (0.108, -0.797, -0.594) to (0.287,
                // -0.770, 0.570), which lies behind the facet. REBORN_REFLSMOOTHG tests against the smoothed one.
                let g = hit.geo.filter(|_| !crate::envflag::flag("REBORN_REFLSMOOTHG")).map_or(n, |g| if g.dot(ray.d) > 0.0 { -g } else { g });
                let below = reflect(ray.d, ns).dot(g) < 0.0 && !crate::envflag::flag("REBORN_BUMPREFL");
                // A bumped normal that faces away from the viewer is replaced by the geometric one after the
                // light loop (ctx+0x168 = -G at the hit's return), so the reflected ray is the plain mirror
                // ray. gdb, technocity's Render to Disk pixel (18, 111) (workdata/disknorm.sh): at a window
                // edge of cube 37, hit (0.50833424, 0.85834951, -0.98019531), geometric normal (0, 0, 1),
                // shading normal at return (0, 0, -1), reflected ray (-0.28429149, -0.17660469, -0.94233175)
                // = the incoming one mirrored in z, pixel (0.4206, 0.2399, 0.2202); our bump there (vector
                // (-0.2027, 0, 0.4488) x 8.63 on the inward normal) turned the normal to (-0.52, 0, 0.854)
                // and the ray reflected off that went sideways, (0.0614, 0.0412, 0.0265).
                // REBORN_AWAYREFL keeps the away-facing normal.
                let away = ns.dot(ray.d) > 0.0 && !crate::envflag::flag("REBORN_AWAYREFL");
                let rn = if below { g } else if away { n } else { ns };
                let rd = reflect(ray.d, rn).normalize();
                if crate::envflag::flag("REBORN_REFLDEBUG") { eprintln!("refl32 n {n:?} ns {ns:?} g {g:?} rn {rn:?} below {below} away {away} geo {:?}", hit.geo); }
                // In the lane the mirror direction is worked in doubles, from the double normal when the
                // normal used is the geometric one.
                let lane = h64.map(|h| {
                    let g = if h.3.as_vec3().dot(n) < 0.0 { -h.3 } else { h.3 };
                    let nn = if (g.as_vec3() - rn).length() < 1e-4 { g } else if let Some(s64) = ns64.filter(|_| rn == ns) { s64 } else { rn.as_dvec3().normalize() };
                    if crate::envflag::flag("REBORN_REFLDEBUG") { eprintln!("refl nn {nn:?} ns64 {ns64:?} rn {rn:?} p64 {:?}", h.2); }
                    (h.2, (h.4 - nn * (2.0 * h.4.dot(nn))).normalize())
                });
                let rd = lane.map_or(rd, |l| l.1.as_vec3());
                // Secondary rays start at the hit point itself (the tracer's child context copies ctx+0x138,
                // tmin 1e-4): a start moved along the normal shifts the ray sideways. gdb, b3dboxanim's
                // corner pixel: the refracted ray under the water lands at texture z -1.097538; ours, started
                // 1e-3 below the surface, at -1.097856. REBORN_NORMALOFFSET keeps the old start.
                let ro = if crate::envflag::flag("REBORN_NORMALOFFSET") { p + n * 1e-3 } else { p + rd * child_off(p) };
                let was_sp = self.spawn_on_plane(hit.obj, ro, !inside && rd.dot(n) > 0.0);
                if let Some((p64, rd64)) = lane {
                    crate::scene::RAY64.with(|r| r.set(Some((ro, rd, p64 + rd64 * lane_off(child_off(p)) as f64, rd64))));
                }
                RAY_W.with(|w| w.set(w_refl));
                let mut r = self.trace(&Ray { o: ro, d: rd }, depth + 1, max_depth);
                RAY_W.with(|w| w.set(w_in));
                crate::scene::SPAWN_PLANE.with(|s| s.set(was_sp));
                // A ray reflected off the inner face stays inside the object, so what it brings back passes
                // the interior filter like a transmitted ray's (the filter belongs to the ray's inside
                // object, 0x5e4154..0x5e44e1, whatever spawned the ray). gdb ray tree, thelight's glass
                // sphere (R 0.3255, weight 0.3362 at ior 1.01, interior (0.859, 0.867, 0.843)): the inner
                // hit at (−30.350, 40.465, 56.969) adds its reflected child (2.1684, 1.9322, 1.8102) with
                // weights (0.2886, 0.2912, 0.2833) = 0.3362 × interior; the next inner hit, (−31.702,
                // 39.440, 57.027), again (0.2887, 0.2912, 0.2833); the outer hit's reflection has 0.3364.
                // REBORN_NOINSIDEREFL keeps the plain weight.
                if inside && m.volume.is_none() && !self.free_plane(hit.obj) && m.bflags & 0xc000 == 0 && !crate::envflag::flag("REBORN_NOINSIDEREFL") && !crate::envflag::flag("REBORN_NOINTERIOR") {
                    // ... and the absorption over the stretch it travelled inside: x max(1 - u 0.02 d, 1 - u),
                    // u = 1 - e^(-2 (ior - 1)) (0x5e43ea..0x5e44df, the pair shadow rays pay too). gdb ray
                    // tree, torusballet pixel (440, 300) (workdata/disknorm.sh, diskw.sh), glass of ior 1.52:
                    // the inner hit at (0.05059980, 1.51485484, 1.86825104) adds its reflected child
                    // (1.33843958, 0.30337059, 0.07824461), 1.9314 long, as (0.28995353, 0.06572098,
                    // 0.01695083) = 0.222184 x 0.97503; the one at (1.32811680, 0.21106575, 1.14753882) its
                    // child, 1.9627 long, with 0.104235 x 0.97463. REBORN_NOABSORB leaves it out.
                    r *= m.interior * self.absorb(m, &Ray { o: ro, d: rd });
                }
                // The same holds for a reflection off another object met inside a transparent solid: the
                // reflected ray stays in that solid. gdb ray tree, thelight (workdata/disktree.sh thelight 300
                // 215): inside the glass ball a ray reflects off the inner sphere at (-31.181, 39.914, 57.211);
                // its child (0.7703, 0.0202, 0.8509) is added as (0.6601, 0.0172, 0.7156), weights (0.857,
                // 0.851, 0.841) = the ball's interior colour (0.859, 0.867, 0.843) (the inner sphere's own
                // reflection weight is 1). REBORN_NOMEDIUMREFL keeps the plain weight.
                // When the last surface the ray crossed is a mesh (a sheet, not a solid), the solid is the
                // innermost one on the ray's inside list: same scene, pixel (313, 310) (real/dtree_any.sh):
                // the ray in the ball crosses the lightning mesh twice (straight children) and reflects off the
                // inner sphere at (-31.06396064, 39.68555360, 57.58746782); its child (0.9878, 1.3385, 0.7380)
                // comes back as (0.8481, 1.1597, 0.6220) = x the ball's interior. Ours filtered it by the
                // mesh's. REBORN_MEDIUMREFLLAST keeps that.
                let is_mesh = |o: usize| matches!(self.objects[o].shape, crate::scene::Shape::Mesh(_));
                let medium_r = if medium_in.is_some_and(is_mesh) && !crate::envflag::flag("REBORN_MEDIUMREFLLAST") {
                    MEDIA.with(|md| md.borrow().iter().rev().copied().find(|&mo| {
                        let mm = &self.objects[mo].material;
                        mo != hit.obj && !is_mesh(mo) && mm.volume.is_none() && !matches!(self.objects[mo].shape, crate::scene::Shape::Plane { .. })
                    }))
                } else {
                    medium_in
                };
                if !inside && !crate::envflag::flag("REBORN_NOMEDIUMREFL") && !crate::envflag::flag("REBORN_NOINTERIOR") {
                    if let Some(mo) = medium_r {
                        let mm = &self.objects[mo].material;
                        if mm.bflags & 0xc000 == 0 {
                            r *= mm.interior * self.absorb(mm, &Ray { o: ro, d: rd });
                        }
                    }
                }
                // The reflection colour 1 − (1 − diffuse)·metal·|V·N|^S+0xb8 (0x5e3480) applies to refracting
                // materials too. gdb, discogateway's water (ior 1.31, metallicity driven by its texture: S+0xb0
                // = 0.5411 / 0.5871 at two points, S+0xb8 = 0; workdata/plainprobe.sh) at pixel (15, 430): the
                // reflected child (0.6450, 0.6343, 0.5866) is added with weights (0.325, 0.647, 0.621) = 0.647 ×
                // (0.502, 1, 0.96), diffuse (0.027, 1, 0.922). S+0xb8 is 0 in every sample read (statue, this
                // water), so the cosine power is left out. REBORN_FRESNELNOTINT keeps such reflections white.
                let tint = if m.fresnel && crate::envflag::flag("REBORN_FRESNELNOTINT") { Vec3::ONE } else { Vec3::ONE.lerp(base, metallic) };
                if lerp_t && crate::envflag::flag("REBORN_REFLAFTER") {
                    refl_add = r * kr * tint;
                } else {
                    color += r * kr * tint;
                }
            }
            // The transmitted ray's weight: T x the tint the transmission is added with below.
            let w_trans = {
                let tc = if m.trans_col_is_diffuse { base } else { m.trans_color_at(p, ns) };
                let tint = if lerp_t {
                    tc
                } else if weighted && !crate::envflag::flag("REBORN_SCHLICK") {
                    let x = -4.32808512266689 * (m.ior - 1.0).max(0.0);
                    tc * Vec3::ONE.lerp(base, 1.0 - x.exp2())
                } else {
                    tc
                };
                w_in * kt * tint
            };
            if SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) && crate::envflag::flag("REBORN_PROBEALL") {
                eprintln!("  weights[d{depth}]: in {w_in:.6} refl {w_refl:.6} trans {w_trans:.6} kr {kr:.4} kt {kt:.4}");
            }
            if if wcut { kt > 0.0 && heavy(w_trans) } else { kt > 0.005 } {
                // Bryce's transmitted direction (0x5e5ffc..0x5e625d -> 0x5e6f40): ratio = n(current medium) /
                // n(entered medium), each the material's raw memory 0x334 (1 with material flag 4, 1 outside
                // any object); no bend with S flag 8 or ratio 1; k = 1 − ratio²(1 − cos²) < 0 keeps the
                // incoming direction. Raw values below 1 count: gdb ray tree, camerascene's inner tube
                // (0x334 = 0): the entering ray goes straight (ratio ∞), the leaving one comes out along the
                // surface normal (ratio 0): (−0.6905, −0.0561, 0.7211) -> (0.4094, −0.0763, 0.9091).
                // REBORN_OLDIOR keeps the clamped index.
                let eta = if crate::envflag::flag("REBORN_OLDIOR") {
                    if inside { m.ior } else { 1.0 / m.ior }
                } else if m.bflags & 8 != 0 {
                    1.0
                } else if crate::envflag::flag("REBORN_AIRMEDIUM") {
                    if inside { m.ior_raw } else { 1.0 / m.ior_raw }
                } else if inside && crate::envflag::flag("REBORN_LEAVEAIR") {
                    m.ior_raw
                } else if !inside && crate::envflag::flag("REBORN_ENTERAIR") {
                    1.0 / m.ior_raw
                } else if crate::envflag::flag("REBORN_MEDIA") {
                    // From the innermost medium the ray is in to the one it is in after this surface
                    // (MEDIA). gdb ray tree, thelight pixel (250, 329) (workdata/treecmp.sh): the camera ray
                    // crosses the lightning mesh (ior 1.01) at (-31.10440220, 39.61312278, 58.35775158),
                    // bending to (0.49983399, -0.04725755, -0.86483103), and goes on unbent into the glass
                    // ball (ior 1.01) and out of it again at (-30.35478143, 39.54224877, 57.06073033), and a
                    // ray reflected inside the ball leaves it at (-31.73897632, 40.36697082, 58.14068405)
                    // unbent, (-0.29404561, -0.19721060, 0.93522466): it is still in the mesh's medium.
                    // Ours bent it by 1.01 to (-0.2882, -0.2034, 0.9357). Opt-in (REBORN_MEDIA): it makes those nodes
                    // Bryce's, but thelight as a whole moves 95.75 -> 95.73 % within 1 level while its inner
                    // reflections and shadow rays inside the ball are not yet Bryce's (open).
                    let n_of = |o: usize| self.objects[o].material.ior_raw;
                    MEDIA.with(|md| {
                        let md = md.borrow();
                        let top = md.last().copied();
                        if inside {
                            match md.iter().rposition(|&o| o == hit.obj) {
                                Some(i) => {
                                    let after = md[..i].iter().chain(md[i + 1..].iter()).last().copied();
                                    top.map_or(m.ior_raw, n_of) / after.map_or(1.0, n_of)
                                }
                                None => match top {
                                    Some(t) => n_of(t) / n_of(t),
                                    None => m.ior_raw / self.enclosing_ior(hit.obj, p + ray.d * 1e-3),
                                },
                            }
                        } else {
                            top.map_or(1.0, n_of) / m.ior_raw
                        }
                    })
                } else if inside {
                    // Leaving: from the medium the ray entered by (another object's surface when it got in
                    // through that one: a flag-0x2000 pad's continuation inside the dome's group), into the
                    // transparent solid that holds the point, if any. gdb ray tree, citydesertdusklanding
                    // pixel (264, 300): the pad's continuation from (14.34992279, 3.16062876, 30.45384550)
                    // leaves the dome (ior 1.02) at (17.21056654, 1.18595275, 27.82870311) and goes on
                    // unbent, (0.65672617, -0.45333202, -0.60266145): the pad's index (1) over air. Only an
                    // entry through such a continuation surface is taken as the current medium here; a ray
                    // that entered another transparent solid keeps the hit object's index (REBORN_LEAVEANYMEDIUM
                    // takes any: thelight within 1 level 95.75 -> 95.73, unproven). REBORN_LEAVEAIR: the hit
                    // object's index over air; REBORN_ENTERAIR: air over the hit object's on entering;
                    // REBORN_LEAVENOENCL: air outside whatever holds the point.
                    let cur = CUR_IOR.with(|c| c.get()).unwrap_or_else(|| medium_in.filter(|&mo| crate::envflag::flag("REBORN_LEAVEANYMEDIUM") || self.objects[mo].material.bflags & 0x2000 != 0).map_or(m.ior_raw, |mo| self.objects[mo].material.ior_raw));
                    let next = if crate::envflag::flag("REBORN_LEAVENOENCL") { 1.0 } else { self.enclosing_ior(hit.obj, p + ray.d * 1e-3) };
                    cur / next
                } else {
                    // Entering from inside another transparent solid: that solid's index over this one's.
                    // gdb ray tree, citydesertdusklanding pixel (282, 268) (workdata/treecmp.sh): a ray
                    // reflected inside the dome (Sphere 20, ior 1.02) meets the tube (Cylinder 14, ior 1.02)
                    // at (17.35209917, 1.14066124, 25.11242845) and at (17.21597414, 0.93300627,
                    // 24.82071399) going (-0.35534645, -0.54207119, -0.76150359) on both sides: ratio 1, no
                    // bend; ours bent it by 1 / 1.02 to (-0.348, -0.584, -0.733) and missed the floor point
                    // behind. REBORN_AIRMEDIUM takes the outside as air.
                    CUR_IOR.with(|c| c.get()).unwrap_or_else(|| medium_in.map_or(1.0, |mo| self.objects[mo].material.ior_raw)) / m.ior_raw
                };
                // Total internal reflection: Bryce still traces the transmitted ray, straight on in the
                // incoming direction (gdb ray tree, syncrovelo's glass at pixel (330, 10): the ray
                // inside the sphere, dir (-0.7411, 0.3360, 0.5812), meets the far face at cos 0.645 with
                // ior 1.33 and its transmitted child leaves with the same direction, seeing the sky
                // (0.754, 0.762, 0.835)). REBORN_TIRSKIP drops it as before.
                // Likewise the transmitted ray uses the geometric normal when the bumped one faces away
                // from the viewer (0x5e6016..0x5e60ef, render flag 0x20).
                // On a terrain that geometric normal is the hit triangle's own (Hit::geo), as for the
                // reflected ray. gdb ray tree, eteggs' Render to Disk pixel (30, 503) (real/dtree_any.sh):
                // the camera ray (0.00111360, -0.35893650, 0.93336132) enters the egg (ior 1.33) at
                // (-3.52640826, 0.31588827, -2.55221013) and its transmitted child leaves along
                // (-0.06489857, -0.48870785, 0.87003035): bent by 1 / 1.33 about the triangle's normal
                // (0.23166, 0.77119, -0.59296), which mirrors it to the reflected child. Ours bent it about
                // the smoothed normal (-0.249, 0.884, 0.396): (0.1753, -0.8884, 0.4243).
                // REBORN_TRANSSMOOTHG keeps the smoothed normal.
                let g_t = hit.geo.filter(|_| !crate::envflag::flag("REBORN_TRANSSMOOTHG")).map_or(n, |g| if g.dot(n) < 0.0 { -g } else { g });
                let nt = if (-ray.d).dot(ns) < 0.0 && !crate::envflag::flag("REBORN_BUMPREFL") { g_t } else { ns };
                let td = (if eta == 1.0 || !eta.is_finite() { None } else { refract(ray.d, nt, eta).filter(|v| v.is_finite()) }).or_else(|| (eta == 1.0 || !crate::envflag::flag("REBORN_TIRSKIP")).then_some(ray.d));
                // A refracted direction that comes back out on the viewer's side of the geometric surface is
                // refracted again about the geometric normal facing the viewer (0x5e6262..0x5e631b, render flag
                // 0x20: dot([esp+0xc4] refracted, [esp+0xdc]) > 0 -> ctx+0x168 = that normal, 0x5e6f40 again);
                // total internal reflection there keeps the incoming direction (0x5e6fcc). gdb ray tree,
                // renderanimate's Render to Disk pixel (546, 404) (real/dtree_any.sh): the bumped water slab
                // (ratio 1.686) bent the camera ray up to (0.6243, 0.3867, 0.6787); about (0, 1, 0) it is
                // totally reflected, and Bryce's child keeps (0.448839, -0.261746, 0.854419), meeting the
                // terrain 0.015 on: (0.4035, 0.4267, 0.3258). REBORN_NOTRANSREDO keeps the first direction.
                let g_v = if g_t.dot(-ray.d) < 0.0 { -g_t } else { g_t };
                let td = match td {
                    Some(v) if eta != 1.0 && eta.is_finite() && v.dot(g_v) > 0.0 && !crate::envflag::flag("REBORN_NOTRANSREDO") => {
                        refract(ray.d, g_v, eta).filter(|v| v.is_finite()).or_else(|| (!crate::envflag::flag("REBORN_TIRSKIP")).then_some(ray.d))
                    }
                    t => t,
                };
                if SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) && crate::envflag::flag("REBORN_PROBEALL") {
                    eprintln!("  transmit[d{depth}]: inside {inside} eta {eta} nt {nt:.5} n {n:.5} in {:.6} out {td:?} medium_in {medium_in:?}", ray.d);
                }
                if let Some(td) = td {
                    // A ray transmitted into an object sees that object's inner faces (it is on Bryce's
                    // inside list); leaving it, it does not. REBORN_NOENTERED keeps the old culling.
                    let entered = (!inside && !crate::envflag::flag("REBORN_NOENTERED")).then_some(hit.obj);
                    let was = crate::scene::ENTERED.with(|e| e.replace(entered));
                    let _media = MediaGuard::new(hit.obj, inside);
                    let tdn = td.normalize();
                    let to = if crate::envflag::flag("REBORN_NORMALOFFSET") { p - n * 1e-3 } else { p + tdn * child_off(p) };
                    let was_sp = self.spawn_on_plane(hit.obj, to, false);
                    if let Some(h) = h64 {
                        let d64 = if tdn == ray.d { h.4 } else { tdn.as_dvec3().normalize() };
                        crate::scene::RAY64.with(|r| r.set(Some((to, tdn, h.2 + d64 * lane_off(child_off(p)) as f64, d64))));
                    }
                    RAY_W.with(|w| w.set(w_trans));
                    let mut t = self.trace(&Ray { o: to, d: tdn }, depth + 1, max_depth);
                    RAY_W.with(|w| w.set(w_in));
                    crate::scene::SPAWN_PLANE.with(|s| s.set(was_sp));
                    let t_raw = t;
                    crate::scene::ENTERED.with(|e| e.set(was));
                    // Light seen through the inside of the object is filtered by its interior colour
                    // (0x5e44e1 / 0x5e46a9..; renderanimate's water). REBORN_NOINTERIOR skips it.
                    // An infinite plane has no inside: gdb at 0x5e44e1 over animatemat's whole first pass
                    // (workdata/filt44e1.sh) shows only the fire ball's material as the "inside" one, never the
                    // water plane's (record 872 = (0, 0.573, 0.973)), and the ray tree of a water pixel adds
                    // the ground under it unfiltered: (0.0448, 0.1053, 0.1547) + 0.4407·(0.5105, 0.4688,
                    // 0.3795) = Bryce's (0.2711, 0.3133, 0.3245). REBORN_PLANEINTERIOR keeps the filter.
                    let plane = self.free_plane(hit.obj) && !crate::envflag::flag("REBORN_PLANEINTERIOR");
                    if !inside && !plane && !crate::envflag::flag("REBORN_NOINTERIOR") {
                        // Material flag 0x4000 fades the filter in with the distance d the ray travelled inside
                        // (0x5e41fd..0x5e42b9): f = V + (1 − V)·(1 − k), k = min(1, 0.03·d²) (0x62c9b0). Flag
                        // 0x8000 then whitens it by the height of the ray's end in the object's box
                        // (0x5e42be..0x5e43e6): f += (1 − f)·(y + max.y)/(max.y − min.y), y clamped to the box.
                        // gdb ray tree, b3dboxanim's water (flags 0x1c040, V (0.098, 0.278, 0.592)), corner
                        // pixel, 0.135 under water: Bryce (0.3113, 0.3877, 0.4780); with the plain filter ours
                        // was (0.2820, 0.3617, 0.4706). REBORN_PLAININTERIOR keeps the plain filter.
                        let mut f = m.interior;
                        if m.bflags & 0xc000 != 0 && !crate::envflag::flag("REBORN_PLAININTERIOR") {
                            let child = Ray { o: to, d: tdn };
                            let end = self.intersect(&child);
                            if m.bflags & 0x4000 != 0 {
                                let k = end.as_ref().map_or(1.0, |e| (0.03 * e.t * e.t).min(1.0));
                                f = f + (Vec3::ONE - f) * (1.0 - k);
                            }
                            if m.bflags & 0x8000 != 0 {
                                let o = &self.objects[hit.obj];
                                if let (Some(e), Some(x), Some(sc)) = (end.as_ref(), o.xform.as_ref(), fuzzy_closed_scale(&o.shape)) {
                                    let centre = match &o.shape {
                                        crate::scene::Shape::Cube { min, max } => (min.y + max.y) * 0.5,
                                        _ => 0.0,
                                    };
                                    let y = (((x.to_local * (child.o + child.d * e.t - x.origin)).y - centre) * sc).clamp(-1.0, 1.0);
                                    f = f + (Vec3::ONE - f) * ((y + 1.0) * 0.5);
                                }
                            }
                        }
                        // The absorption over the transmitted ray's stretch inside (see the reflection above):
                        // same tree, the outer hit at (1.18508906, 0.15479250, 1.21072369) adds its child
                        // (0.03930096, 0.02457963, 0.02515689), 1.6336 long, weights (0.977624, 0.582741,
                        // 0.632580), as (0.03761016, 0.01402106, 0.01557768): x 0.97887.
                        t *= f * self.absorb(m, &Ray { o: to, d: tdn });
                    }
                    // A mesh inside a transparent solid: its transmitted child travels in that solid and passes
                    // its interior filter and absorption. Same tree (pixel (170, 233)): at (-30.34498133,
                    // 40.12365469, 57.89981132) the weighted transmission adds its child (0.39567852,
                    // 0.46604005, 0.52962863) with (0.5097, 0.5582, 0.5259) = T x transparent colour (0.5936,
                    // 0.6441, 0.6239) x the ball's interior (0.859, 0.867, 0.843) (node (0.74481732,
                    // 0.47506696, 0.81939924) after the lerp). REBORN_MESHNOENCL leaves it out.
                    // Not when the incoming ray already travels in that solid (the same tree's first lightning hit,
                    // (-30.34525035, 40.12362323, 57.90019793), reached through the ball's surface: its child
                    // is added with T x transparent colour alone, (0.5936, 0.6441, 0.6239)).
                    let in_solid = medium_in.is_some_and(|mo| !matches!(self.objects[mo].shape, crate::scene::Shape::Mesh(_)));
                    if !in_solid && matches!(self.objects[hit.obj].shape, crate::scene::Shape::Mesh(_)) && !crate::envflag::flag("REBORN_MESHNOENCL") && !crate::envflag::flag("REBORN_NOINTERIOR") {
                        if let Some(e) = self.enclosing_solid(hit.obj, p) {
                            let em = &self.objects[e].material;
                            t *= em.interior * self.absorb(em, &Ray { o: to, d: tdn });
                        }
                    }
                    if lerp_t && !crate::envflag::flag("REBORN_LERPONLY") {
                        // Flag-8 materials get both steps: the weighted transmission of every transparent
                        // material (T × transparent colour, through the interior filter) is added, and then
                        // the colour is lerped toward a second, identical ray by T (0x5e674c..0x5e694a: colour
                        // + T·(behind − colour), behind unweighted). gdb ray tree, thelight's lightning mesh
                        // (flags 0x10048, T 0.6441, transparent colour (0.9216, 1, 0.9686)): at (−30.873, 39.456,
                        // 57.713) local (1.2632, 0.2962, 1.0990), child (1.0853, 0.7977, 1.1635) twice: after the
                        // first (1.9074, 0.8099, 1.8249) = local + (0.5936, 0.6440, 0.6238) × child; at the next
                        // hit (1.3049, 0.3300, 1.1096) -> (1.6882, 0.7805, 1.5959) with child (0.7522, 0.8072,
                        // 0.9246) (weights × the glass's interior colour) -> (1.0853, 0.7977, 1.1635) = lerp by
                        // 0.6441 toward the child. REBORN_LERPONLY keeps the lerp alone (with the colour on it).
                        // The lerp comes after the haze call (0x5e6696 haze, 0x5e674c lerp), so what lies behind
                        // is not hazed again over this hit's distance: gdb (raytree2.sh / fzprobe.sh),
                        // sulfurplanet pixel (260, 60), cloud plane at 50.9 with T 1: local (0.4173, 0.0470, 0)
                        // hazed to (0.4604, 0.0423, 0), child (0.0924, −0.0002, −0.0003) and the hit returns the
                        // child's colour exactly; ours hazed it to 0.1741. REBORN_FLAG8EARLY lerps before.
                        color += t * kt * (if m.trans_col_is_diffuse { base } else { m.trans_color_at(p, nt) });
                        if crate::envflag::flag("REBORN_FLAG8EARLY") {
                            color = color + (t_raw - color) * kt;
                        } else if crate::envflag::flag("REBORN_FLAG8ONECHILD") {
                            late_lerp = Some((t_raw, kt));
                        } else {
                            // The lerp's ray is a second one: the straight continuation of this ray, hazed
                            // from the eye like a flag-2 continuation, while the weighted one above starts
                            // afresh at the hit. gdb (raytree2p.sh, fzprobe.sh), sulfurplanet pixel (370, 290),
                            // cloud plane at 180.5 with T 0.625: both children meet (41.164, 25.643, 216.404),
                            // local colour (0.0078, 0.0018, 0); the first has ctx+0x70 = the plane hit and
                            // ctx+0x68 = 51.27 and returns (0.1098, 0.0016, 0), the second ctx+0x70 = the eye,
                            // 231.75, (0.3051, 0.0012, 0); the plane returns (0.5264, 0.0546, 0) = hazed
                            // (0.8953, 0.1435, 0) lerped by 0.625 toward the second. REBORN_FLAG8ONECHILD
                            // reuses the first child.
                            let was = crate::scene::ENTERED.with(|e| e.replace((!inside && !crate::envflag::flag("REBORN_NOENTERED")).then_some(hit.obj)));
                            let _media = MediaGuard::new(hit.obj, inside);
                            let hz = hz_own;
                            HAZE_FROM.with(|h| h.set((hz.0 + hit.t + 1e-3, Some(hz.1.unwrap_or(ray.o)))));
                            let child = Ray { o: p + ray.d * child_off(p), d: ray.d };
                            lane_straight(h64, &child, child_off(p));
                            let behind = self.trace(&child, depth + 1, max_depth);
                            HAZE_FROM.with(|h| h.set(if crate::envflag::flag("REBORN_HAZEINHERIT") { hz } else { (0.0, None) }));
                            crate::scene::ENTERED.with(|e| e.set(was));
                            late_lerp = Some((behind, kt));
                        }
                    } else if lerp_t {
                        // Bryce (0x5e694a): colour + T·(behind − colour).
                        color = color + (t * (if m.trans_col_is_diffuse { base } else { m.trans_color_at(p, nt) }) - color) * kt;
                    } else {
                        // Bryce's transmission colour (0x5e3630): transparent colour × lerp(white,
                        // diffuse colour, u), u = 1 − e^(−4.328·(ior − 1)).
                        let tint = if weighted && !crate::envflag::flag("REBORN_SCHLICK") {
                            // The constant feeds Axiom's exp2 (0x5e367b `call [0x63c0a8]`): u = 1 − 2^(−4.328·(ior − 1))
                            // = 1 − e^(−3·(ior − 1)). gdb ray tree, camerascene's water (ior 1.31): Bryce's
                            // transmitted tint red 0.411 gives u 0.6057; 2^ gives 0.6055, e^ 0.739.
                            // REBORN_TINTEXP keeps e^.
                            let x = -4.32808512266689 * (m.ior - 1.0).max(0.0);
                            let u = 1.0 - if crate::envflag::flag("REBORN_TINTEXP") { x.exp() } else { x.exp2() };
                            (if m.trans_col_is_diffuse { base } else { m.trans_color_at(p, nt) }) * Vec3::ONE.lerp(base, u)
                        } else if m.trans_col_is_diffuse {
                            base
                        } else {
                            m.trans_color_at(p, nt)
                        };
                        color += t * kt * if crate::envflag::flag("REBORN_OLDTRANS") { base } else { tint };
                    }
                }
            }
        }
        // At the ray depth limit the reflection and the weighted transmission are skipped (0x5e59f6), but a
        // flag-8 surface still lerps toward its straight continuation (0x5e674c), which is traced whatever
        // the depth. gdb ray tree on sulfurplanet's Render to Disk (workdata/disknorm.sh sulfurplanet 21
        // 127): the cloud plane met at depth 6 behind five fuzzy continuations has local (1.0207, 0.2408, 0)
        // and returns (0.46686, 0.09135, -0.00129) = lerp by its T 0.6164 toward the depth-7 child (0.12215,
        // -0.00164, -0.00209); ours stopped at the limit and returned the local colour.
        // REBORN_NOLIMITLERP keeps that.
        if depth >= max_depth && depth < 64 && lerp_t && kt > 0.0 && late_lerp.is_none() && fuzzy.is_none() && !pass2000 && !crate::envflag::flag("REBORN_LERPONLY") && !crate::envflag::flag("REBORN_FLAG8EARLY") && !crate::envflag::flag("REBORN_NOLIMITLERP") {
            let was = crate::scene::ENTERED.with(|e| e.replace((!inside && !crate::envflag::flag("REBORN_NOENTERED")).then_some(hit.obj)));
            let _media = MediaGuard::new(hit.obj, inside);
            let hz = hz_own;
            HAZE_FROM.with(|h| h.set((hz.0 + hit.t + 1e-3, Some(hz.1.unwrap_or(ray.o)))));
            let child = Ray { o: p + ray.d * child_off(p), d: ray.d };
            lane_straight(h64, &child, child_off(p));
            let behind = self.trace(&child, depth + 1, max_depth);
            HAZE_FROM.with(|h| h.set((0.0, None)));
            crate::scene::ENTERED.with(|e| e.set(was));
            late_lerp = Some((behind, kt));
        }
        color += refl_add;
        if lit_pt.is_some() {
            return color;
        }
        let (hz_off, hz_eye) = hz_own;
        let out = self.sky.atmosphere(color, hz_eye.unwrap_or(ray.o), p, hit.t + hz_off, ray.o);
        let out = match late_lerp {
            Some((behind, k)) => out + (behind - out) * k,
            None => out,
        };
        if (depth == 0 || crate::envflag::flag("REBORN_PROBEALL")) && SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) {
            eprintln!("  shade: hazed {out:.4} over {:.3} fuzzy {:?}", hit.t + hz_off, fuzzy.map(|f| f.0));
        }
        let out = match fuzzy {
            Some((a, b)) if a != 1.0 => b + (out - b) * a,
            _ => out,
        };
        let out = self.start_inside_volumes(ray, hit.t, hit.obj, out, depth);
        if (depth == 0 || crate::envflag::flag("REBORN_PROBEALL")) && SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) {
            eprintln!("  shade: before atmosphere {color:.3} after {out:.3}");
        }
        out
    }

    /// March through a volume object from its entry (t0) to its exit, then continue behind it.
    #[allow(clippy::too_many_arguments)]
    fn trace_volume(&self, ray: &Ray, obj: usize, t0: f32, inside: bool, v: &crate::material::Volume, depth: u32, max_depth: u32) -> Vec3 {
        let o = &self.objects[obj];
        let vol_haze = VOL_HAZE.with(|h| h.take());
        let still_in = STILL_IN.with(|m| m.take());
        if open_shape(o) && v.exact.is_some() && !crate::envflag::flag("REBORN_OTHERVOL_FITTED") {
            // Rough ground seen from the side is crossed many times (real/ve1 s6, the sky at (542, 603)).
            if depth >= max_depth + 60 {
                return Vec3::ZERO;
            }
            let co = ray.o + ray.d * t0;
            let on = Ray { o: co, d: ray.d };
            // Still in the volume it was in, marched on from here (duck's open skull stands in the sea,
            // real/ve2 s6: its chin goes on under the water).
            if let Some((x, xv)) = still_in.and_then(|x| self.objects[x].material.volume.as_ref().map(|xv| (x, xv))) {
                let far = Ray { o: co + ray.d * 1e-4, d: ray.d };
                let end = self.objects[x].intersect(&far, f32::INFINITY).map(|(t, _)| t + 1e-4).or(endless_mesh(&self.objects[x]).then_some(1e6));
                if let Some(end) = end {
                    let was = MARCHED.with(|m| m.replace(None));
                    let c = with_vol_haze(vol_haze, ray.o, co, || self.trace_volume(&on, x, end, true, xv, depth + 1, max_depth));
                    MARCHED.with(|m| m.set(was));
                    return c;
                }
            }
            return with_vol_medium(false, 0.0, || with_vol_haze(vol_haze, ray.o, co, || self.trace(&on, depth + 1, max_depth)));
        }
        let endless = endless_mesh(o);
        let (entry, exit_t) = if inside {
            (ray.o, t0)
        } else {
            let e = ray.o + ray.d * t0;
            let k = if endless { 1e-4 } else { 1e-3 };
            (e, o.intersect(&Ray { o: e + ray.d * k, d: ray.d }, f32::INFINITY).map(|(t, _)| t + k).unwrap_or(if endless { 1e6 } else { 0.0 }))
        };
        // The march ends at the first object inside the volume (Bryce's march takes P1 = the hit point
        // when the ray has a hit object, ctx+0x88/+0x138): stop just short of it so the continuation
        // ray behind the volume shades that object. REBORN_VOLTHROUGH keeps marching to the exit.
        // The march itself runs up to that object's hit point, not 2e-3 short of it: the density of a
        // flame rises steeply there. gdb, materialscompleted (workdata/disktreep.sh pixel (498, 256),
        // volcol.sh): the ray enters the fire ball at (2.62754517, 0.46114871, 0.53883149) and meets log 3
        // at (2.40751073, 0.45405730, 0.51205263), result (0.3055, 0.2376, 0.0406); the samples around the
        // log's hit have densities 0.03 .. 0.16 within 0.003 of each other. Ours stopped 0.002 short and
        // gave opacity 0.350, (0.2001, 0.1612, 0.0523); to the hit point 0.494, (0.3041, 0.2369, 0.0407).
        // REBORN_VOLSHORT keeps the short march.
        let mut march_end = None;
        let mut inner_obj = false;
        // The search starts 1e-4 past the entry, the child ray's own minimum distance: gdb ray tree,
        // materialscompleted pixel (425, 297) (real/dtree_any.sh): the camera ray enters the fire ball at
        // (2.60229066, 0.39634656, 0.42678510) and the straight child meets log 3 at (2.60136408,
        // 0.39626197, 0.42657913), 0.00096 on, (0.1744, 0.1481, 0.1339) with no flame. Ours searched from
        // 1e-3 on, passed the log and marched the flame to the far side (0.5833, 0.2801, 0.0191).
        // Light beams keep the 1e-3 start, as they keep the short march (with 1e-4 lightcompleted got 29 ->
        // 32 pixels more than 16 off; their end is not probed yet). REBORN_VOLINNER1E3 keeps the 1e-3 start.
        let lead = if crate::envflag::flag("REBORN_VOLINNER1E3") || v.exact.is_some_and(|e| e.beam) { 1e-3 } else { 1e-4 };
        let exit_t = if !crate::envflag::flag("REBORN_VOLTHROUGH") {
            match self.intersect(&Ray { o: entry + ray.d * lead, d: ray.d }) {
                Some(h) if h.obj != obj && h.t + lead < exit_t => {
                    inner_obj = true;
                    // Light beams (0x5e9f20) keep the short march: with the long one lightcompleted got
                    // slightly worse (within 1 level 93.63 % -> 93.35 %); their end sample is not probed yet.
                    march_end = Some(h.t + lead).filter(|_| !crate::envflag::flag("REBORN_VOLSHORT") && !v.exact.is_some_and(|e| e.beam));
                    (h.t + lead - 2e-3).max(0.0)
                }
                _ => exit_t,
            }
        } else {
            exit_t
        };
        MARCH_END.with(|m| m.set(march_end));
        INNER_OBJ.with(|m| m.set(inner_obj));
        if let (Some(ex), crate::scene::Shape::Sphere { center, radius }) = (v.exact, &o.shape) {
            VOL_HAZE.with(|h| h.set(vol_haze));
            return self.trace_volume_exact(ray, o, entry, exit_t, v, &ex, Some((*center, *radius)), depth, max_depth);
        }
        // Other primitives march the same way with the base class's depth w = 1 (object vfunc
        // 0x164 = 0x5496d0, `fld 1.0`; gdb in pendulum: the cylinder volume's call returns 1.0 at every
        // sample). Their memory-local frame is twice our local one (Bryce's [-1, 1] primitives).
        if let (Some(ex), true) = (v.exact, plain_volume(o)) {
            if !crate::envflag::flag("REBORN_SPHEREVOLONLY") {
                VOL_HAZE.with(|h| h.set(vol_haze));
                return self.trace_volume_exact(ray, o, entry, exit_t, v, &ex, None, depth, max_depth);
            }
        }
        let len = exit_t * ray.d.length();
        let steps = 48;
        let dt = exit_t / steps as f32;
        let dl = len / steps as f32;
        let envk = |k: &str, d: f32| std::env::var(k).ok().and_then(|x| x.parse().ok()).unwrap_or(d);
        let kd = envk("REBORN_VOLK", 1.0);
        let mut trans = 1.0f32;
        let mut acc = Vec3::ZERO;
        // Volumes with their own colour texture (asteroidcloud) are fitted with a linear density
        // response and full light; plain-colour volumes (clouds) with the fourth power and 0.6.
        let tinted = v.color_tex.is_some() && !crate::envflag::flag("REBORN_VOLSAME");
        let light = (self.sky.ambient + self.sky.sun_color * 0.6) * envk("REBORN_VOLL", if tinted { 1.0 } else { 0.6 });
        let gamma = envk("REBORN_VOLG", if tinted { 1.0 } else { 4.0 });
        if crate::envflag::flag("REBORN_VOLDEBUG") {
            eprintln!("volume base {} colour {:?} light {:?} density tex {} colour tex {}", v.base, v.color, light, v.density_tex.is_some(), v.color_tex.is_some());
        }
        for i in 0..steps {
            let p = entry + ray.d * (dt * (i as f32 + 0.5));
            let tv = v.density_at(p);
            let dens = v.base * kd * tv.powf(gamma);
            if dens <= 0.0 {
                continue;
            }
            let col = match v.color_tex.as_ref().filter(|_| !crate::envflag::flag("REBORN_NOVOLCOL")) {
                Some((tex, perm, space)) => {
                    let (_, c) = { let tp = space.apply(p); tex.eval(perm, tp, &vol_globals(tp)) };
                    Vec3::new(c[2] as f32, c[1] as f32, c[0] as f32) / 255.0
                }
                None => v.color,
            };
            let a = 1.0 - (-dens * dl).exp();
            acc += col * light * a * trans;
            trans *= 1.0 - a;
            if trans < 0.01 {
                break;
            }
        }
        let behind = if trans > 0.01 && depth < max_depth + 8 {
            let co = entry + ray.d * (exit_t + 1e-3);
            with_vol_medium(inner_obj, self.objects[obj].material.ior_raw, || with_vol_haze(vol_haze, ray.o, co, || self.trace(&Ray { o: co, d: ray.d }, depth + 1, max_depth)))
        } else {
            Vec3::ZERO
        };
        acc + behind * trans
    }

    /// Bryce's volume march (0x5e7ce0, sphere volumes): steps of a fixed length in the sphere's
    /// unit space from entry to exit; each sample's density d = max(T − threshold, 0) (T the
    /// density texture's value), its opacity d·(1 − exp(−(e^{6d} + 5)·w)) with w = 1 − |p| the
    /// depth below the surface, raised to the fuzz exponent, then made per-step as
    /// 1 − (1 − α)^(20·step). Colours (the material's unlit diffuse colour) and opacities
    /// accumulate front to back; the result covers what lies behind as behind·(1 − A) + C·A, with C
    /// the accumulated (premultiplied) colour, or adds C·A to it (flag 0x2000).
    #[allow(clippy::too_many_arguments)]
    /// A ray that starts inside volume objects marches them from its origin to its hit (tracer
    /// 0x5e40de: the material path runs when the ray starts inside an object, ctx+0x128) and composites
    /// the result onto the shaded colour (0x5e69c9: lerp, or add with flag 0x2000). vlx: the camera sits
    /// inside the 0x400 beam sphere, whose fog covers the ball and floor in Bryce's render.
    /// REBORN_NOSTARTINSIDE skips it.
    fn start_inside_volumes(&self, ray: &Ray, hit_t: f32, hit_obj: usize, mut out: Vec3, depth: u32) -> Vec3 {
        if crate::envflag::flag("REBORN_NOSTARTINSIDE") {
            return out;
        }
        let marched = MARCHED.with(|m| m.replace(None));
        // A ray inside a closed surface it entered has that object as its medium (0x5e7890), not the volume
        // around it: vlx grid pixel (120, 95), the beam volume around the light is marched up to the light
        // sphere's entry (four samples) and again from its exit (five), with nothing between them.
        // REBORN_MARCHINSOLID marches there as before.
        if let Some(x) = crate::scene::ENTERED.with(|e| e.get()) {
            if self.objects[x].material.volume.is_none() && self.objects[x].contains(ray.o + ray.d * 1e-3) && !crate::envflag::flag("REBORN_MARCHINSOLID") {
                return out;
            }
        }
        for (i, o) in self.objects.iter().enumerate() {
            let (Some(v), true) = (&o.material.volume, i != hit_obj && Some(i) != marched) else { continue };
            let Some(ex) = v.exact else { continue };
            let sphere = match &o.shape {
                crate::scene::Shape::Sphere { center, radius } => Some((*center, *radius)),
                _ if plain_volume(o) => None,
                _ => continue,
            };
            if !o.contains(ray.o) {
                continue;
            }
            let exit = o.intersect(ray, f32::INFINITY).map_or(hit_t, |(t, _)| t);
            let seg = exit.min(hit_t);
            if seg <= 0.0 {
                continue;
            }
            let (acc, a) = self.march_exact(ray, o, ray.o, seg, v, &ex, sphere, depth);
            if SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) {
                eprintln!("  start-inside march of {} over {seg:.3}: acc {acc:.4} a {a:.4} additive {} behind {out:.4}", o.name, ex.additive);
            }
            out = if ex.additive { out + acc * a } else { out * (1.0 - a) + acc * a };
        }
        out
    }

    /// The shared march of 0x5e7ce0 / 0x5e9f20 over entry .. entry + d·exit_t: (premultiplied colour, A).
    #[allow(clippy::too_many_arguments)]
    fn march_exact(&self, ray: &Ray, o: &crate::scene::Object, entry: Vec3, exit_t: f32, v: &crate::material::Volume, ex: &crate::material::VolExact, sphere: Option<(Vec3, f32)>, depth: u32) -> (Vec3, f32) {
        let exit = entry + ray.d * exit_t;
        // The march's first point is 1e-4 along the ray from its origin (P0 = o + d·t_entry, the tracer's
        // minimum distance), so the first sample of a ray that entered a sphere lies just under the surface
        // and has a little density. gdb, animatemat's Render to Disk pixel (240, 335) (workdata/diskvol.sh):
        // the sun's shadow ray enters the fire ball at (2.569885, 0.444542, 0.617598), direction (-0.155716,
        // 0.712193, -0.684496); samples (2.569869, 0.444614, 0.617529) density 0.013128, (2.556589,
        // 0.505354, 0.559151) 0.205335, then 0 up to the exit (2.507806, 0.728471, 0.344711);
        // transmittance 0.16659237 = (1 - 0.013128)^7.374 (1 - 0.205335)^7.374. Ours started on the
        // surface (density 0) and gave 0.181. REBORN_VOLSTART0 keeps that.
        // A ray from the camera that starts inside the volume marches from the camera itself: with the
        // offset there too vlx (camera inside the beam volume), exact before at 99.94 % within 1 level,
        // fell to 99.42 %.
        let from_camera = entry == ray.o && ray.o == self.camera.eye();
        let entry = if exit_t * ray.d.length() > 1e-4 && !from_camera && !crate::envflag::flag("REBORN_VOLSTART0") { entry + ray.d.normalize() * 1e-4 } else { entry };
        // A cube's own frame is ours, and a pyramid's (0x541740, 0x58d970).
        // The slab's faces are its matrix's y = 1 and -1 (renderanimate's Water Slab 3, br3).
        let slab = matches!(o.shape, crate::scene::Shape::Cube { min, .. } if min.x <= -1000.0);
        // Meshes keep their own coordinates, a torus counts twice ours (gdb at 0x5e8034, real/vfc: Mesh 2,
        // Stone 1, Torus 1, Cylinder 1), a terrain counts its cells across and 65535 steps up (its box,
        // vtable +0x184: +-128.01, +-32767.51).
        let frame = match &o.shape {
            crate::scene::Shape::Cylinder | crate::scene::Shape::Cone | crate::scene::Shape::Torus { .. } => Vec3::splat(2.0),
            crate::scene::Shape::Terrain(t) => {
                let n = t.field.res as f32 + 0.02;
                Vec3::new(n, 65535.02, n) / t.size
            }
            _ if slab => Vec3::splat(2.0),
            _ => Vec3::ONE,
        };
        let to_unit = |p: Vec3| {
            let l = match &o.xform {
                Some(x) => x.to_local * (p - x.origin),
                None => p,
            };
            match sphere {
                Some((center, radius)) => (l - center) / radius,
                None => l * frame * ex.unit,
            }
        };
        let (l0, l1) = (to_unit(entry), to_unit(exit));
        let to_world = |l: Vec3| {
            let l = match sphere {
                Some((center, radius)) => center + l * radius,
                None => l / (frame * ex.unit),
            };
            o.xform.as_ref().map_or(l, |x| x.to_local.inverse() * l + x.origin)
        };
        // Per-step exponent: 20, for Full Shading 40 (0x5e86dc).
        let per = if ex.full { 40.0 } else { 20.0 };
        let shadow = SHADOW_MARCH.with(|c| c.get());
        let lit_mat = (ex.full && !shadow).then(|| std::sync::Arc::new(o.material.lit_only()));
        let me = if lit_mat.is_some() { self.objects.iter().position(|x| std::ptr::eq(x, o)) } else { None };
        let dist = (l1 - l0).length() as f64;
        let s = ex.quality as f64;
        let step = if s.abs() < 1e-10 { 0.001 + 0.999 * (2f64).powf(-10.0 * 11.541560327111707) } else { 0.001 + 0.999 * (2f64).powf(s.log2() * 0.3010299956639812 * 11.541560327111707) };
        // Rays deeper than 1 take proportionally longer steps (0x5e868b: `cmp eax, 1; jbe`, step ×= ctx+0xf0).
        // gdb ray tree, vlx grid pixel (120, 95): the beam samples in front of the light sphere (depth 0)
        // are 0.162 apart, those behind it on the depth-2 ray 0.323. REBORN_NODEPTHSTEP keeps one step.
        let step = if depth > 1 && !crate::envflag::flag("REBORN_NODEPTHSTEP") { step * depth as f64 } else { step };
        let (mut acc, mut a_sum) = (glam::DVec3::ZERO, 0.0f64);
        let mut t = 0.0f64;
        let mut cur = step;
        let mut exp20 = step * per;
        while t <= dist && t < 200.0 {
            let f = if dist > 0.0 { (t / dist) as f32 } else { 0.0 };
            let p = entry.lerp(exit, f);
            let lp = l0.lerp(l1, f);
            let old = crate::envflag::flag("REBORN_OLDVOLEXP");
            let opacity = |p: Vec3, lp: Vec3| {
                let tv = v.density_at(p) as f64;
                if crate::envflag::flag("REBORN_VOLTDEBUG") { eprintln!("T {tv:.3}"); }
                // Bryce does not clamp d to 1 (0x5e7ce0); REBORN_OLDVOLEXP keeps the old clamp and e^{6d}.
                let d = if old { (tv - ex.threshold as f64).max(0.0).min(1.0) } else { (tv - ex.threshold as f64).max(0.0) };
                let mut alpha = 0.0;
                if d > 0.0 {
                    let w = if sphere.is_some() {
                        1.0 - lp.length() as f64
                    } else if slab {
                        (1.0 - lp.y.abs() as f64).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    // The inner exponent is HTEdge (S+0x98 = file 888, read at 0x5e8329 `fsub [esp+0x278]`
                    // in the shared skeleton), a per-material constant, not the sample density.
                    let e = if old { 6.0 * d } else { 6.0 * (1.0 - ex.edge as f64) };
                    alpha = d * (1.0 - (-(e.exp() + 5.0) * w).exp());
                    if t > 100.0 {
                        alpha *= 1.0 - (t - 100.0) * 0.01;
                    }
                    if ex.fuzz != 1.0 {
                        alpha = alpha.max(0.0).powf(ex.fuzz as f64).min(1.0);
                    }
                }
                alpha
            };
            let alpha = opacity(p, lp);
            let base_col = || match v.color_tex.as_ref() {
                Some((tex, perm, space)) => {
                    let (_, c) = { let tp = space.apply(p); tex.eval(perm, tp, &vol_globals(tp)) };
                    let t = glam::DVec3::new(c[2] as f64, c[1] as f64, c[0] as f64) / 255.0;
                    let c0 = v.color_before.as_ref().map_or(v.color.as_dvec3(), |(tex, perm, space)| {
                        let (_, c) = { let tp = space.apply(p); tex.eval(perm, tp, &vol_globals(tp)) };
                        glam::DVec3::new(c[2] as f64, c[1] as f64, c[0] as f64) / 255.0
                    });
                    c0.lerp(t, v.color_fade as f64)
                }
                None => v.color.as_dvec3(),
            };
            // Light-scattering volume (0x5e9f20, decode: docs/re-notes/volume-marches.md §5): the sample's
            // opacity is the light it receives, Lsum = min(1, Σ k·I·α) with k = 0.02 for the sun and 0.09
            // for other lights (I with the light's beam shape, falloff and shadow ray), its colour the
            // diffuse colour times the product of the lights' colours (× shadow filter), and
            // a = 1 − (1 − Lsum)^(10·step).
            let (a2, beam_col) = if ex.beam {
                let mut colp = glam::DVec3::ONE;
                let mut ls = 0.0f64;
                if alpha > 0.0 {
                    for l in self.lights.iter().filter(|l| !l.dark()) {
                        let (ld, d2, far) = match l.far_dir() {
                            Some(dir) => (-dir, 1.0, true),
                            None => {
                                let to = l.position - p;
                                let d2 = to.length_squared().max(1e-6);
                                (to / d2.sqrt(), d2, false)
                            }
                        };
                        let mut i = (l.intensity * l.beam_at(p, -ld)) as f64;
                        if i.abs() < 1e-4 {
                            continue;
                        }
                        if !far {
                            i /= l.falloff(d2) as f64;
                        }
                        let (tr, tcol) = self.transmit(p, ld, if far { f32::INFINITY } else { d2.sqrt() });
                        colp *= (l.color * tcol * l.mat_tint(p)).as_dvec3();
                        ls = (ls + 0.09 * i * tr as f64 * alpha).min(1.0);
                        if let Ok(q) = std::env::var("REBORN_BEAMAT") {
                            let q: Vec<f32> = q.split(',').filter_map(|x| x.parse().ok()).collect();
                            if q.len() == 4 && (p - Vec3::new(q[0], q[1], q[2])).length() < q[3] {
                                eprintln!("BEAM p {p:.4} light pos {:.3} int {} beam {:.4} fall {:.4} i {i:.5} tr {tr:.4} tcol {tcol:.3} lc {:.4} alpha {alpha:.4} ls {ls:.5}", l.position, l.intensity, l.beam_at(p, -ld), l.falloff(d2), l.color * l.mat_tint(p));
                            }
                        }
                    }
                    // The sun takes part when its flag 0x100 is set, whatever its colour: gdb on
                    // movingsmoker (sun flags 0x400501): the loop's second light is the sun with
                    // lc (0, 0, 0), I 1.1255, which zeroes the product; vlx's sun (0x400401) is skipped.
                    if self.sky.sun_in_loop {
                        let k_sun = 287.0f32 / 255.0;
                        let (vis, scol) = self.sun_visibility_col(p, Vec3::ZERO, None);
                        colp *= (self.sky.sun_color / k_sun * scol).as_dvec3();
                        ls = (ls + 0.02 * k_sun as f64 * vis as f64 * alpha).min(1.0);
                    }
                }
                if let Ok(q) = std::env::var("REBORN_BEAMAT") {
                    let q: Vec<f32> = q.split(',').filter_map(|x| x.parse().ok()).collect();
                    if q.len() == 4 && (p - Vec3::new(q[0], q[1], q[2])).length() < q[3] {
                        eprintln!("BEAMSUM p {p:.4} ls {ls:.5} colp {colp:.4} col {:.4} exp {:.4} a_sum {a_sum:.5}", base_col() * colp, cur * 10.0);
                    }
                }
                (1.0 - (1.0 - ls).powf(cur * 10.0), Some(colp))
            } else {
                (1.0 - (1.0 - alpha).powf(exp20), None)
            };
            if a2 > 0.0 {
                // Full Shading (0x5e8dfc..0x5e9d0b): the normal is the way the opacity thins out, by three
                // more samples 0.001 back along the object's axes, and the colour what the light loop
                // makes of the material there, its own shadow rays and ambience included.
                let col = if let (Some(mat), Some(me)) = (&lit_mat, me) {
                    let g = [Vec3::X, Vec3::Y, Vec3::Z].map(|x| {
                        let q = lp - x * 0.001;
                        (opacity(to_world(q), q) - alpha) as f32
                    });
                    let g = Vec3::from(g);
                    let n = o.xform.as_ref().map_or(g, |x| x.to_local.transpose() * g).normalize_or_zero();
                    let was = crate::scene::ENTERED.with(|e| e.get());
                    LIT_POINT.with(|l| *l.borrow_mut() = Some((me, n, mat.clone())));
                    let c = self.trace_surface(&Ray { o: p, d: ray.d.normalize() }, depth, 0);
                    crate::scene::ENTERED.with(|e| e.set(was));
                    c.as_dvec3()
                } else {
                    base_col() * beam_col.unwrap_or(glam::DVec3::ONE)
                };
                let k = a2 * (1.0 - a_sum);
                acc += col * k;
                a_sum += k;
                if a_sum > 0.999 {
                    a_sum = 1.0;
                    break;
                }
            }
            if t + cur > dist {
                cur = dist - t;
                if cur == 0.0 {
                    break;
                }
                exp20 = cur * per;
            }
            t += cur;
        }
        if crate::envflag::flag("REBORN_VOLDEBUG") {
            eprintln!("volx l0 {l0:?} l1 {l1:?} dist {dist:.3} step {step:.5} A {a_sum:.3} acc {acc:?} thr {:?} plain {:?}", ex, v.color);
        }
        (acc.min(glam::DVec3::ONE).as_vec3(), a_sum.min(1.0) as f32)
    }

    #[allow(clippy::too_many_arguments)]
    fn trace_volume_exact(&self, ray: &Ray, o: &crate::scene::Object, entry: Vec3, exit_t: f32, v: &crate::material::Volume, ex: &crate::material::VolExact, sphere: Option<(Vec3, f32)>, depth: u32, max_depth: u32) -> Vec3 {
        let vol_haze = VOL_HAZE.with(|h| h.take());
        let exit = entry + ray.d * exit_t;
        // A volume entered from outside is marched on the ray inside it, one level deeper than the ray that
        // met it (Bryce's entry hit only spawns the straight child, whose own shading marches up to its
        // hit), and rays deeper than 1 take proportionally longer steps (see march_exact). gdb ray tree,
        // rendertut pixel (442, 401) (workdata/disktreep.sh): the ray reflected off the tube (depth 1)
        // crosses the fire ball from (1.55276716, 1.36566490, -0.19095431) to (1.15614281, 1.49082205,
        // -0.12144781) on a depth-2 ray and comes back with the sky's colour (0.0913, 0.0896, 0.1110)
        // untouched; ours, marched with the depth-1 step, picked up flame. REBORN_VOLDEPTH0: the old depth.
        let md = if entry != ray.o && !crate::envflag::flag("REBORN_VOLDEPTH0") { depth + 1 } else { depth };
        let march_end = MARCH_END.with(|m| m.take());
        let inner_obj = INNER_OBJ.with(|m| m.replace(false));
        let (acc, a) = self.march_exact(ray, o, entry, march_end.unwrap_or(exit_t), v, ex, sphere, md);
        // An additive volume (flag 0x2000) adds its colour to what lies behind it whatever its opacity: the
        // caller's composition is R = behind + A·C (docs/re-notes/volume-marches.md §1, 0x5e4777). gdb ray
        // tree with the beam march's samples (real/dtree_vol.sh), lightcompleted's Render to Disk pixel
        // (548, 135): the ray reflected off the lantern glass down the spotlight's beam saturates (A 0.999
        // after 508 samples; C (0.0536, 0.0781, 0.2202), ours the same sample for sample) and returns
        // (0.2176, 0.2462, 0.4486), the sky plus C; ours dropped what lay behind a saturated volume and
        // returned C. REBORN_ADDITIVECUT keeps the cut.
        let additive_behind = ex.additive && !crate::envflag::flag("REBORN_ADDITIVECUT");
        let behind = if (a < 0.999 || additive_behind) && depth < max_depth + 8 {
            {
                // The continuation has already been marched through this volume up to `exit`.
                let oi = self.objects.iter().position(|x| std::ptr::eq(x, o));
                let was = MARCHED.with(|m| m.replace(oi));
                // Before an object inside the volume (one closer than 1e-3 included) the continuation
                // starts 1e-4 on, as the child ray does (see the inner search, REBORN_VOLINNER1E3).
                // A light beam's child, when an object inside the beam ended the march, starts at the beam's
                // hit itself (its tmin 1e-4 on), as Bryce's child of that hit does. gdb ray tree,
                // lightcompleted's Render to Disk pixel (556, 132) (real/dtree_any.sh): the spotlight's cone is
                // met at (-1.90737737, 3.36234697, 3.47191503) and its child starts there, meeting the lamp
                // glass's cap (Cylinder 2) at (-1.98368353, 3.40698230, 3.52936636), where Cone 1's base lies in
                // the same plane; from there (0.1702, 0.2421, 0.2965). Ours started 1e-3 short of the cap and
                // met the cone's base first: (0.1195, 0.0494, 0.0494). REBORN_VOLCONTEXIT keeps that start.
                let co = if inner_obj && ex.beam && !crate::envflag::flag("REBORN_VOLCONTEXIT") {
                    entry + ray.d * 1e-4
                } else {
                    exit + ray.d * if inner_obj && !ex.beam && !crate::envflag::flag("REBORN_VOLINNER1E3") { 1e-4 } else { 1e-3 }
                };
                // The ray beyond a volume entered from outside is two levels below the one that met it (the
                // ray inside is one). gdb ray tree, lightcompleted pixel (553, 138) (workdata/disktreep.sh):
                // inside the lantern a depth-4 ray meets the beam cone at (-2.04416401, 3.36611356,
                // 3.55528231), the depth-5 ray crosses it to (-1.97215576, 3.33271885, 3.54217642), the
                // depth-6 one goes on to the glass at (-1.84231307, 3.27250270, 3.51854434), and the
                // depth-7 hit there returns black (no children at the limit). Ours counted one level for the
                // crossing and reflected once more, out to the lit sand. REBORN_VOLDEPTH0 keeps one level.
                // (An object standing inside the volume is met by the inside ray itself: one level.)
                let dn = if entry != ray.o && !inner_obj && !crate::envflag::flag("REBORN_VOLDEPTH0") { depth + 2 } else { depth + 1 };
                if inner_obj && !ex.beam {
                    STILL_IN.with(|m| m.set(oi));
                }
                let c = with_vol_medium(inner_obj, o.material.ior_raw, || with_vol_haze(vol_haze, ray.o, co, || self.trace(&Ray { o: co, d: ray.d }, dn, max_depth)));
                MARCHED.with(|m| m.set(was));
                STILL_IN.with(|m| m.set(None));
                c
            }
        } else {
            Vec3::ZERO
        };
        if SHADE_PROBE.load(std::sync::atomic::Ordering::Relaxed) {
            eprintln!("  volume {} entry {entry:.4} over {exit_t:.3}: acc {acc:.4} a {a:.4} additive {} behind {behind:.4}", o.name, ex.additive);
        }
        if ex.additive { behind + acc * a } else { behind * (1.0 - a) + acc * a }
    }

    /// One pixel: its samples' mean colour as 8-bit RGB.
    fn render_pixel(&self, s: &RenderSettings, x: usize, y: usize, probe: &Option<Vec<usize>>) -> [u8; 3] {
        let aspect = s.width as f32 / s.height as f32;
        let aa = s.aa.max(1);
        if aa == 1 && self.jitter_grid && !crate::envflag::flag("REBORN_NOJITTERGRID") {
            // How many rand() calls precede the Render to Disk depends on whether Bryce's own on-screen
            // render after loading ran: in the gdb-attached run it completed (1382400 calls, see
            // jitter_pixel), but the reference pictures were made with none before (the reference worker
            // presses Escape 30 s after launch, stopping it): examples/randfit, which searches every
            // multiple of 32 from 0 to 1382400 against statue's reference, keeps only 0 after 31 pixels.
            // REBORN_RANDBEFORE=n sets the count (n = 1382400: the completed on-screen render).
            let before = std::env::var("REBORN_RANDBEFORE").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
            return self.jitter_pixel(s, x, y, before);
        }
        let mut acc = Vec3::ZERO;
        // Sample mode 0 (document sample word 1): the pixel's one sample goes through its corner (x, y).
        // gdb on watertest's Render to Disk (workdata/disktree.sh watertest 86 219): first ray of that
        // pixel (0.9803, -0.0582, -0.1885), the corner's; the centre's is (0.980103, -0.059395, -0.189394).
        // The antialiasing offsets stay as they are. REBORN_SAMPLECENTRE keeps the centre.
        let off = if aa == 1 && self.sample_corner && !crate::envflag::flag("REBORN_SAMPLECENTRE") { 0.0 } else { 0.5 };
        for sy in 0..aa {
            for sx in 0..aa {
                let fx = x as f64 + (sx as f64 + off) / aa as f64;
                let fy = y as f64 + (sy as f64 + off) / aa as f64;
                let u = fx / s.width as f64 * 2.0 - 1.0;
                let v = 1.0 - fy / s.height as f64 * 2.0;
                let ray = self.camera.ray64(u, v, aspect as f64);
                let before = crate::btexture::STALE.with(|c| c.get());
                let lane_before = crate::scene::RAY64.with(|r| r.get());
                let c = self.trace(&ray, 0, s.max_depth);
                if let Some(q) = probe {
                    if q.len() == 2 && q[0] == x && q[1] == y && sx == 0 && sy == 0 {
                        let hit = self.intersect(&ray);
                        eprintln!("pixprobe {x},{y}: ray {:?} {:?} lane {:?} colour {c:.6} hit", ray.o, ray.d, crate::scene::ray64_of(&ray)); eprintln!("pixprobe hit {:?}", hit.map(|h| (ray.o + ray.d * h.t, h.obj)));
                        eprintln!("  shifted-point state before {before:?}");
                        let after = crate::btexture::STALE.with(|c| c.replace(before));
                        crate::scene::RAY64.with(|r| r.set(lane_before));
                        SHADE_PROBE.store(true, std::sync::atomic::Ordering::Relaxed);
                        self.trace(&ray, 0, s.max_depth);
                        SHADE_PROBE.store(false, std::sync::atomic::Ordering::Relaxed);
                        crate::btexture::STALE.with(|c| c.set(after));
                    }
                }
                acc += c;
            }
        }
        let c = acc / (aa * aa) as f32;
        // Soft shoulder instead of a hard clip so the sun and highlights don't band.
        let c = Vec3::new(soft(c.x), soft(c.y), soft(c.z));
        // Bryce converts min(c, 1)·255 with msvcrt _ftol (0x61fba0 → IAT 0x63cb88), i.e. truncation
        // (0x5ebe21.., 0x5ed827..). REBORN_ROUNDPX keeps rounding.
        let half = if crate::envflag::flag("REBORN_ROUNDPX") { 0.5 } else { 0.0 };
        [(c.x * 255.0 + half) as u8, (c.y * 255.0 + half) as u8, (c.z * 255.0 + half) as u8]
    }

    /// Sample mode 5 (document sample word 2): 16 samples on a 4 x 4 grid, each jittered by two rand() calls
    /// (0x5d8dfe..0x5d8eb8: with m = 4, i the sample, dx = (i % m + 0.5) / m + (-0.125 + 0.25 r1 / 32767) / m,
    /// dy likewise with i / m and r2, r1 drawn first; constants 0x62c760 1, 0x62c780 -0.5, 0x62c778 1/32767,
    /// 0x62c788 -0.25, 0x62c790 -0.125); each sample clamped to 0..1 in f32, summed in f32, times 255 / 16
    /// (0x5d546c..0x5d54bb), truncated. rand() is msvcrt's (via [0x63cba4]): s = s * 214013 + 2531011,
    /// out = (s >> 16) & 0x7fff, from seed 1. gdb, statue's Render to Disk (workdata/diskrand.sh statue 0
    /// 0): the first x-jitter draws of pixels (0..4, 0) are 9347 32679 1743 21486 .. 1001 1289 .., every
    /// other output of the generator from the state 0x2483bac0 (72 of 72 matched), the state the generator
    /// reaches from 1 after 1382400 = 240 x 180 x 16 x 2 calls: the on-screen render Bryce makes at the
    /// file's saved size (240 x 180) right after loading uses the same mode; nothing else draws (the nano
    /// preview does not). So pixel (x, y) of the W-wide picture starts after (screen w x h + y W + x) x 32
    /// calls. REBORN_NOJITTERGRID traces the pixel centre once, as before.
    /// One pixel of sample mode 5 when `calls_before` rand() calls preceded the Render to Disk (diagnostics).
    pub fn jitter_pixel_at(&self, w: usize, h: usize, x: usize, y: usize, calls_before: u64) -> [u8; 3] {
        self.jitter_pixel(&RenderSettings { width: w, height: h, aa: 1, max_depth: bryce_max_depth() }, x, y, calls_before)
    }

    fn jitter_pixel(&self, s: &RenderSettings, x: usize, y: usize, calls_before: u64) -> [u8; 3] {
        const A: u32 = 214013;
        const C: u32 = 2531011;
        // The generator's state after k calls from seed 1: the affine map raised to k by squaring.
        let jump = |mut k: u64| -> u32 {
            let (mut ma, mut mc) = (A, C);
            let (mut ra, mut rc) = (1u32, 0u32);
            while k > 0 {
                if k & 1 == 1 {
                    ra = ra.wrapping_mul(ma);
                    rc = rc.wrapping_mul(ma).wrapping_add(mc);
                }
                mc = mc.wrapping_mul(ma).wrapping_add(mc);
                ma = ma.wrapping_mul(ma);
                k >>= 1;
            }
            1u32.wrapping_mul(ra).wrapping_add(rc)
        };
        let mut st = jump(calls_before + (y * s.width + x) as u64 * 32);
        let mut rand = || {
            st = st.wrapping_mul(A).wrapping_add(C);
            ((st >> 16) & 0x7fff) as f64
        };
        let (w, h) = (s.width as f64, s.height as f64);
        let aspect = w / h;
        let step = 1.0 / 4.0;
        let mut out = [0f32; 3];
        for i in 0..16u32 {
            let (col, row) = ((i % 4) as f64, (i / 4) as f64);
            let jx = -0.125 - rand() * (1.0 / 32767.0) * -0.25;
            let jy = -0.125 - rand() * (1.0 / 32767.0) * -0.25;
            let dx = (col - -0.5) * step + jx * step;
            let dy = (row - -0.5) * step + jy * step;
            let u = (dx + x as f64) / w * 2.0 - 1.0;
            let v = 1.0 - (dy + y as f64) / h * 2.0;
            let ray = self.camera.ray64(u, v, aspect);
            let c = self.trace(&ray, 0, s.max_depth);
            if std::env::var("REBORN_JITTERDEBUG").ok().is_some_and(|v| v == format!("{x},{y}")) {
                eprintln!("jitter {x},{y} sample {i}: dx {dx:.6} dy {dy:.6} dir {:.8} colour {c:.5}", ray.d);
            }
            for (k, ch) in [c.x, c.y, c.z].into_iter().enumerate() {
                let ch = if ch >= 0.0 { ch.min(1.0) } else { 0.0 };
                out[k] += ch;
            }
        }
        let k = 255.0f64 / 16.0;
        out.map(|o| ((k * o as f64) as f32) as u8)
    }

    /// Bryce's antialiasing of one pixel (0x5d62b0, docs/re-notes/final-stage.md): seven more samples at
    /// (.5, 0) (.25, .25) (.75, .25) (0, .5) (.5, .5) (.25, .75) (.75, .75) of the pixel, each clamped to
    /// 0..1, summed in f32 on top of the pixel's byte / 255; the result is the sum times 31.875 (255/8),
    /// truncated (red from the unrounded product, green and blue after rounding to f32).
    fn aa_pixel(&self, s: &RenderSettings, x: usize, y: usize, old: [u8; 3]) -> [u8; 3] {
        const XO: [f64; 7] = [0.5, 0.25, 0.75, 0.0, 0.5, 0.25, 0.75];
        const YO: [f64; 7] = [0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75];
        let aspect = s.width as f32 / s.height as f32;
        let inv = 1.0f32 / 255.0;
        let mut acc = [old[0] as f32 * inv, old[1] as f32 * inv, old[2] as f32 * inv];
        for i in 0..7 {
            let fx = (x as f64 + XO[i]) / s.width as f64;
            let fy = (y as f64 + YO[i]) / s.height as f64;
            let c = self.trace(&self.camera.ray64(fx * 2.0 - 1.0, 1.0 - fy * 2.0, aspect as f64), 0, s.max_depth);
            for (k, v) in [c.x, c.y, c.z].into_iter().enumerate() {
                acc[k] += if v >= 0.0 { v.min(1.0) } else { 0.0 };
            }
        }
        [(acc[0] as f64 * 31.875) as u8, (acc[1] * 31.875) as u8, (acc[2] * 31.875) as u8]
    }

    /// Pixels of row `y` that Bryce's antialiasing takes (0x5d9920 with 20): those whose bytes differ by
    /// more than `thr` in a channel from the right, lower or lower-right neighbour, or the right one from
    /// the lower-right one. With each pixel's own bytes.
    fn aa_flagged(buf: &[u8], w: usize, y: usize, thr: i32) -> Vec<(usize, [u8; 3])> {
        let px = |x: usize, y: usize| -> [u8; 3] { [buf[(y * w + x) * 3], buf[(y * w + x) * 3 + 1], buf[(y * w + x) * 3 + 2]] };
        let differ = |a: [u8; 3], b: [u8; 3]| (0..3).any(|k| (a[k] as i32 - b[k] as i32).abs() > thr);
        (0..w - 1)
            .filter_map(|x| {
                let (p1, p2, p3, p4) = (px(x, y), px(x + 1, y), px(x, y + 1), px(x + 1, y + 1));
                (differ(p1, p3) || differ(p1, p2) || differ(p1, p4) || differ(p2, p4)).then_some((x, p1))
            })
            .collect()
    }

    /// Bryce's adaptive on-screen renderer (0x5d6f10 / 0x5d7980 / 0x5d7790 / 0x5d76f0, see stale_seed):
    /// the picture's bytes and the shifted-point state its last writing sample left.
    fn adaptive_walk(&self, s: &RenderSettings, centre: bool) -> (Vec<u8>, Option<[[f64; 3]; 3]>) {
        self.adaptive_walk_aspect(s, centre, s.width as f64 / s.height as f64, false)
    }

    /// The control palette's nano preview: 80 x 60 pixels over the whole view of a document of
    /// aspect `aspect` (width / height), by the preview's own walk (docs/re-notes/nano-preview.md).
    /// Capture of the original with calypsospacebase (an 800 x 460 document): the preview box is
    /// filled, top to bottom, with the whole view squeezed into 80 x 60.
    pub fn nano_preview(&self, aspect: f64) -> Vec<u8> {
        if let Some(sc) = self.without_unrendered() {
            return sc.nano_preview(aspect);
        }
        self.adaptive_walk_aspect(&RenderSettings { width: 80, height: 60, aa: 1, max_depth: 3 }, true, aspect, false).0
    }

    /// A picture as Bryce's adaptive renderer draws it (0x5d6f10, docs/re-notes/adaptive-renderer.md):
    /// 4 x 4 cells, each filled from its corners or split, then the antialiasing sweep (0x5d62b0) over
    /// the pixels that differ from their neighbours by more than 20. Each pixel's sample is the one
    /// `render_pixel` takes. The Materials Lab preview is drawn this way: gdb on its render
    /// (labprobe9.sh, lighttut's lighthouse terrain in the lab) meets the terrain at pixel corners on a
    /// four-pixel lattice first, cells split where they differ, and quarter-pixel samples last.
    pub fn adaptive_render(&self, s: &RenderSettings) -> Vec<u8> {
        self.adaptive_aa(s, true)
    }

    /// The same without the sweep.
    pub fn adaptive_plain(&self, s: &RenderSettings) -> Vec<u8> {
        self.adaptive_aa(s, false)
    }

    /// The document's own render with Fast Preview on (render flag 0x4000, 0x42e174): the same,
    /// swept only when the document has its antialiasing (flag 0x2000).
    pub fn fast_preview(&self, s: &RenderSettings) -> Vec<u8> {
        self.adaptive_aa(s, self.screen_render.map_or(true, |r| r.2 & 0x2000 != 0))
    }

    fn adaptive_aa(&self, s: &RenderSettings, sweep: bool) -> Vec<u8> {
        if let Some(sc) = self.without_unrendered() {
            return sc.adaptive_aa(s, sweep);
        }
        let (w, h) = (s.width, s.height);
        let (mut pix, _) = self.adaptive_walk_aspect(s, false, w as f64 / h as f64, true);
        if sweep && w >= 2 && h >= 2 && !crate::envflag::flag("REBORN_ADAPTNOAA") {
            let fixed: Vec<(usize, usize, [u8; 3])> = (0..h - 1)
                .into_par_iter()
                .flat_map_iter(|y| Self::aa_flagged(&pix, w, y, 20).into_iter().map(move |(x, old)| (x, y, old)).collect::<Vec<_>>())
                .map(|(x, y, old)| (x, y, self.aa_pixel(s, x, y, old)))
                .collect();
            for (x, y, v) in fixed {
                pix[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&v);
            }
        }
        pix
    }

    /// `many`: every cell is first walked by itself on all threads, its samples kept, and the walk
    /// proper then takes them from there (the state left by the last sample is not kept).
    fn adaptive_walk_aspect(&self, s: &RenderSettings, centre: bool, aspect: f64, many: bool) -> (Vec<u8>, Option<[[f64; 3]; 3]>) {
        use crate::btexture::STALE;
        struct A<'a> {
            sc: &'a Scene,
            s: &'a RenderSettings,
            centre: bool,
            aspect: f64,
            w: usize,
            h: usize,
            pix: Vec<[u8; 4]>,
            last: Option<[[f64; 3]; 3]>,
            /// Samples taken already, (w + 4) x (h + 4), 0 none.
            kept: &'a [std::sync::atomic::AtomicU32],
        }
        fn differs(p: &[[u8; 4]; 4]) -> bool {
            let d = |a: [u8; 4], b: [u8; 4]| (0..3).any(|k| (a[k] as i32 - b[k] as i32).abs() > 20);
            d(p[0], p[2]) || d(p[0], p[1]) || d(p[0], p[3]) || d(p[1], p[3]) || !(p[0][3] == p[2][3] && p[2][3] == p[1][3] && p[1][3] == p[3][3])
        }
        fn lerp(a: [u8; 4], b: [u8; 4], out: &mut [u8; 4], t: i32) {
            if t <= 0 {
                *out = a;
            } else if t >= 0xff {
                *out = b;
            } else {
                for i in 0..3 {
                    out[i] = ((a[i] as i32 + (((b[i] as i32 - a[i] as i32) * t) >> 8)) & 0xff) as u8;
                }
            }
        }
        impl A<'_> {
            fn fill(&mut self, x0: usize, y0: usize, size: usize, c: &[[u8; 4]; 4]) {
                let nx = (x0 + size).min(self.w) - x0;
                let ny = (y0 + size).min(self.h) - y0;
                let (mut top, mut bot, mut out) = ([0u8; 4], [0u8; 4], c[0]);
                for i in 0..nx {
                    let tx = ((i << 8) / nx) as i32;
                    lerp(c[0], c[1], &mut top, tx);
                    lerp(c[3], c[2], &mut bot, tx);
                    for j in 0..ny {
                        if self.pix[(y0 + j) * self.w + x0 + i][3] != 0 {
                            continue;
                        }
                        lerp(top, bot, &mut out, ((j << 8) / ny) as i32);
                        self.pix[(y0 + j) * self.w + x0 + i] = out;
                    }
                }
            }
            fn cell(&mut self, x: usize, y: usize, size: usize) {
                let (w, h) = (self.w, self.h);
                let pts = [(x, y), (x + size, y), (x + size, y + size), (x, y + size)];
                let mut c = [[0u8; 4]; 4];
                for (k, &(px, py)) in pts.iter().enumerate() {
                    let inside = px <= w - 1 && py <= h - 1;
                    let p = if inside { self.pix[py * w + px] } else { [0; 4] };
                    if p[3] != 0 {
                        c[k] = p;
                        if size == 1 {
                            return;
                        }
                        continue;
                    }
                    let kept = self.kept.get(py * (w + 4) + px);
                    let had = kept.map_or(0, |k| k.load(std::sync::atomic::Ordering::Relaxed));
                    STALE.with(|st| st.set(None));
                    let rgb = if had != 0 {
                        [(had >> 16) as u8, (had >> 8) as u8, had as u8]
                    } else if self.centre {
                        // The nano preview's sample: always the pixel centre (0x5ed110, offset 0.5).
                        let (u, v) = ((px as f64 + 0.5) / w as f64 * 2.0 - 1.0, 1.0 - (py as f64 + 0.5) / h as f64 * 2.0);
                        let c = self.sc.trace(&self.sc.camera.ray64(u, v, self.aspect), 0, self.s.max_depth);
                        [(soft(c.x) * 255.0) as u8, (soft(c.y) * 255.0) as u8, (soft(c.z) * 255.0) as u8]
                    } else {
                        self.sc.render_pixel(self.s, px, py, &None)
                    };
                    if let Some(st) = STALE.with(|st| st.get()) {
                        self.last = Some(st);
                    }
                    if let (0, Some(k)) = (had, kept) {
                        k.store(0x8000_0000 | (rgb[0] as u32) << 16 | (rgb[1] as u32) << 8 | rgb[2] as u32, std::sync::atomic::Ordering::Relaxed);
                    }
                    let p = [rgb[0], rgb[1], rgb[2], 0x80];
                    if inside {
                        self.pix[py * w + px] = p;
                    }
                    if size == 1 {
                        return;
                    }
                    c[k] = p;
                }
                if !differs(&c) {
                    self.fill(x, y, size, &c);
                    return;
                }
                let hh = size >> 1;
                self.cell(x, y, hh);
                let (right, below) = (x + hh <= w - 1, y + hh <= h - 1);
                if right {
                    self.cell(x + hh, y, hh);
                    if !below {
                        return;
                    }
                    self.cell(x + hh, y + hh, hh);
                }
                if below {
                    self.cell(x, y + hh, hh);
                }
            }
        }
        let (w, h) = (s.width, s.height);
        let kept: Vec<std::sync::atomic::AtomicU32> = if many { (0..(w + 4) * (h + 4)).map(|_| Default::default()).collect() } else { Vec::new() };
        if many {
            // A strip four rows high at a time, on a picture of its own: a cell's corners below and
            // to the right are samples like any other, so what a cell needs does not depend on the
            // cells before it.
            (0..h.div_ceil(4)).into_par_iter().for_each_init(
                || A { sc: self, s, centre, aspect, w, h, pix: vec![[0; 4]; w * h], last: None, kept: &kept },
                |a, j| {
                    a.pix.fill([0; 4]);
                    for x in (0..w).step_by(4) {
                        a.cell(x, j * 4, 4);
                    }
                },
            );
        }
        let mut a = A { sc: self, s, centre, aspect, w, h, pix: vec![[0; 4]; w * h], last: None, kept: &kept };
        for y in (0..h).step_by(4) {
            for x in (0..w).step_by(4) {
                a.cell(x, y, 4);
            }
        }
        (a.pix.iter().flat_map(|p| [p[0], p[1], p[2]]).collect(), a.last)
    }

    /// The shifted-point state (btexture::STALE) a Render to Disk starts with: what the on-screen render
    /// Bryce makes by itself after loading the file left there. gdb (workdata/nanolog.sh, b3dboxanim): after
    /// the load come 1104 preview rays (no writes), then the on-screen render at the file's saved size
    /// (320x240: the progressive passes, then the antialiasing sweep) without any click; a Render to Disk
    /// started afterwards (workdata/diskrays.sh) finds (2.600557, -0.034305, -1.188485) at its first ray.
    /// So: the last write of that render in its order (docs/re-notes/final-stage.md): the sweep's last
    /// writing pixel, else the passes' last writing pixel. Files with flag 0x4000 use the 4x4 adaptive
    /// renderer on screen (docs/re-notes/adaptive-renderer.md), whose order is not ported: they are
    /// treated like the others here. Zero when nothing writes. REBORN_SCREENSIZE=w,h overrides the size.
    fn stale_seed(&self) -> [[f64; 3]; 3] {
        use crate::btexture::STALE;
        let zero = [[0.0; 3]; 3];
        // Diagnostic: REBORN_STALESEED="nine numbers" forces the state (as read with workdata/diskseed.sh).
        if let Some(v) = std::env::var("REBORN_STALESEED").ok().map(|v| v.split_whitespace().filter_map(|t| t.parse::<f64>().ok()).collect::<Vec<_>>()).filter(|v| v.len() == 9) {
            return [[v[0], v[1], v[2]], [v[3], v[4], v[5]], [v[6], v[7], v[8]]];
        }
        let over = std::env::var("REBORN_SCREENSIZE").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?, 0x23bfu32))));
        let Some((w, h, flags)) = over.or(self.screen_render).filter(|r| r.0 >= 2 && r.1 >= 2) else { return zero };
        // When the on-screen render is done Bryce redraws the nano preview, and that is the last thing to
        // write the state: the same recursive 4 x 4 cell walk (0x5eb900 / 0x5ed4a0, decoded in
        // docs/re-notes/nano-preview.md), pixel centres, ray depth limit 3 (its render context is built
        // with 0x5d83d0(1, 1, 3, ..)). gdb, b3dboxanim (workdata/nanoprev.sh: tracer calls from 0x5ed714 and
        // every 0x5a5970 call): 1104 preview rays at load (no writes), the on-screen render (71556
        // writes), then 4229 preview rays whose directions lie on a lattice of 80 x 60 pixel centres over
        // the main view's field (first ray at (-0.9935, 0.7424) of the half-width-1 image plane, 0.1006
        // per 4 pixels, corners out to column 80 / row 60); the last write, at its ray 4226 of 4229, has
        // the base point (2.596440245, -0.038087599, -1.192570584), and the Render to Disk that follows
        // starts with the state (workdata/diskseed.sh) (2.600557245, -0.034304592, -1.188485413)
        // (2.599512973, -0.033182458, -1.188483760) (2.599603586, -0.034662608, -1.187667851). The height
        // for other aspects (80 x h / w, rounded) is inferred. REBORN_NONANOSEED skips this.
        if !crate::envflag::flag("REBORN_NONANOSEED") {
            let nh = ((80.0 * h as f64 / w as f64).round() as usize).max(4);
            let (_, last) = self.adaptive_walk(&RenderSettings { width: 80, height: nh, aa: 1, max_depth: 3 }, true);
            if let Some(st) = last {
                if crate::envflag::flag("REBORN_STALEDEBUG") {
                    eprintln!("shifted-point seed from the 80x{nh} nano preview: {st:?}");
                }
                return st;
            }
        }
        let s = RenderSettings { width: w, height: h, aa: 1, max_depth: bryce_max_depth() };
        // Files with render flag 0x4000 are drawn on screen by the adaptive renderer (0x5d6f10,
        // docs/re-notes/adaptive-renderer.md; model workdata/notes/finalstage/adaptive_reference.py): 4 x 4
        // cells in raster order, each making sure its four corners are traced (corners beyond the image's
        // last row / column too, at their real position, every time a cell needs them), then either
        // filled by interpolation or split (TL, TR, BR, BL). gdb, b3dboxanim (workdata/nanowrites.sh: every
        // 0x5a5970 call of the render Bryce makes after loading): the last calls have the base points
        // (2.673603726, -0.038087599, -1.009409594) (2.673034402, .., -1.117504536) (2.635131131, ..,
        // -1.155763695) twice, (2.596440245, -0.038087599, -1.192570584), cell corners met again and again,
        // and the Render to Disk that follows starts with the state (workdata/diskseed.sh) (2.600557245,
        // -0.034304592, -1.188485413) (2.599512973, -0.033182458, -1.188483760) (2.599603586, -0.034662608,
        // -1.187667851): the last corner of the last cell, below and right of the image. With that state
        // forced (REBORN_STALESEED) b3dboxanim's far mountain is Bryce's: within 1 level 97.57 % -> 99.93 %.
        // REBORN_NOADAPTSEED treats these files like the others (every pixel traced).
        if flags & 0x4000 != 0 && !crate::envflag::flag("REBORN_NOADAPTSEED") {
            let (pix, last) = self.adaptive_walk(&s, false);
            if flags & 0x2000 != 0 {
                let found = (0..h - 1).into_par_iter().rev().find_map_first(|y| {
                    Self::aa_flagged(&pix, w, y, 20).into_iter().rev().find_map(|(x, old)| {
                        STALE.with(|c| c.set(None));
                        self.aa_pixel(&s, x, y, old);
                        STALE.with(|c| c.get())
                    })
                });
                if let Some(st) = found {
                    if crate::envflag::flag("REBORN_STALEDEBUG") {
                        eprintln!("shifted-point seed from the {w}x{h} adaptive on-screen render's sweep: {st:?}");
                    }
                    return st;
                }
            }
            if crate::envflag::flag("REBORN_STALEDEBUG") {
                eprintln!("shifted-point seed from the {w}x{h} adaptive on-screen render: {last:?}");
            }
            return last.unwrap_or(zero);
        }
        let mut buf = vec![0u8; w * h * 3];
        ROWS_DONE.store(0, std::sync::atomic::Ordering::Relaxed);
        let wrote: Vec<Vec<(usize, [[f64; 3]; 3])>> = buf
            .par_chunks_mut(w * 3)
            .enumerate()
            .map(|(y, row)| {
                ROWS_DONE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let mut v = Vec::new();
                for x in 0..w {
                    STALE.with(|c| c.set(None));
                    let px = self.render_pixel(&s, x, y, &None);
                    row[x * 3..x * 3 + 3].copy_from_slice(&px);
                    if let Some(st) = STALE.with(|c| c.get()) {
                        v.push((x, st));
                    }
                }
                v
            })
            .collect();
        let debug = crate::envflag::flag("REBORN_STALEDEBUG");
        if let Some(target) = std::env::var("REBORN_STALEFIND").ok().map(|v| v.split_whitespace().filter_map(|t| t.parse::<f64>().ok()).collect::<Vec<_>>()).filter(|v| v.len() == 3) {
            let dist = |st: &[[f64; 3]; 3]| (0..3).map(|i| (st[0][i] - target[i]).powi(2)).sum::<f64>().sqrt();
            let mut near: Vec<(f64, usize, usize, &str)> = Vec::new();
            for (y, row) in wrote.iter().enumerate() {
                for (x, st) in row {
                    near.push((dist(st), *x, y, "centre"));
                }
            }
            let mut aa: Vec<(f64, usize, usize, &str)> = Vec::new();
            for y in 0..h - 1 {
                for (x, old) in Self::aa_flagged(&buf, w, y, 20) {
                    STALE.with(|c| c.set(None));
                    self.aa_pixel(&s, x, y, old);
                    if let Some(st) = STALE.with(|c| c.get()) {
                        aa.push((dist(&st), x, y, "sweep"));
                    }
                }
            }
            eprintln!("last sweep writers: {:?}", aa.iter().rev().take(6).collect::<Vec<_>>());
            near.extend(aa);
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            eprintln!("nearest writers to {target:?}: {:?}", &near[..near.len().min(8)]);
        }
        if flags & 0x2000 != 0 {
            let found = (0..h - 1).into_par_iter().rev().find_map_first(|y| {
                Self::aa_flagged(&buf, w, y, 20).into_iter().rev().find_map(|(x, old)| {
                    STALE.with(|c| c.set(None));
                    self.aa_pixel(&s, x, y, old);
                    STALE.with(|c| c.get())
                })
            });
            if let Some(st) = found {
                if debug {
                    eprintln!("shifted-point seed from the {w}x{h} on-screen sweep: {st:?}");
                }
                return st;
            }
        }
        // The passes: 16, 8, 4, 2, 1 px, each over its grid's pixels that no coarser pass took.
        let mut order: Vec<(usize, usize)> = Vec::new();
        let (mut step, mut first) = (16usize, true);
        while step > 0 {
            for y in (0..h).step_by(step) {
                for x in (0..w).step_by(step) {
                    if first || y % (2 * step) != 0 || x % (2 * step) != 0 {
                        order.push((x, y));
                    }
                }
            }
            step /= 2;
            first = false;
        }
        let st = order.iter().rev().find_map(|&(x, y)| wrote[y].binary_search_by_key(&x, |n| n.0).ok().map(|i| wrote[y][i].1));
        if debug {
            eprintln!("shifted-point seed from the {w}x{h} on-screen passes: {st:?}");
        }
        st.unwrap_or(zero)
    }

    /// Render to 8-bit RGB, the way Bryce's Render to Disk does (the path its reference renders take).
    ///
    /// gdb on that path (workdata/diskrays.sh; tracer called from 0x5d5170 under 0x428311): the pixel
    /// centres of row 0, then for every further row its pixel centres followed by the antialiasing of
    /// the row above. Antialiasing (decoded on the on-screen twin 0x5d62b0 / 0x5d9920,
    /// docs/re-notes/final-stage.md; the disk rays show the same seven offsets): a pixel whose bytes
    /// differ from its right, lower or lower-right neighbour by more than 20 in a channel (or the right
    /// one from the lower-right one) gets seven more rays. The order matters for Bryce's shared
    /// shifted-point state (btexture::STALE): pixels are traced in parallel here, each noting what it
    /// wrote and whether it read the state before writing it, and the readers are redone with the state
    /// that order hands them. `aa` 1 is Bryce's normal antialiasing (REBORN_NOBRYCEAA: none), 0 none,
    /// larger values a plain aa x aa supersampling instead.
    pub fn render(&self, s: &RenderSettings) -> Vec<u8> {
        if let Some(sc) = self.without_unrendered() {
            return sc.render(s);
        }
        use crate::btexture::{STALE, STALE_NEED};
        type St = [[f64; 3]; 3];
        let (w, h) = (s.width, s.height);
        let crop = CROP.with(|c| c.take()).unwrap_or([0, 0, w, h]);
        let mut out = vec![0u8; w * h * 3];
        // REBORN_PIXPROBE=x,y prints that pixel's colour and hit point.
        let probe: Option<Vec<usize>> = std::env::var("REBORN_PIXPROBE").ok().map(|pp| pp.split(',').filter_map(|t| t.parse().ok()).collect());
        // The Render Report's counts: each pixel's rays from its last tracing (a pixel traced
        // again with the state in Bryce's order replaces its first counts).
        if crate::envflag::flag("REBORN_BOXCOUNT") {
        eprintln!("boxcount before: {:?}", crate::scene::BOXCOUNT.iter().map(|c| c.swap(0, std::sync::atomic::Ordering::Relaxed)).collect::<Vec<_>>());
    }
    let want_tests = WANT_COUNTS.load(std::sync::atomic::Ordering::Relaxed) && !crate::envflag::flag("REBORN_REPORT_PERRAY");
    crate::scene::COUNT_TESTS.store(want_tests, std::sync::atomic::Ordering::Relaxed);
    let want = WANT_COUNTS.swap(false, std::sync::atomic::Ordering::Relaxed);
        let mut pix_counts: Vec<[u32; 4]> = Vec::new();
        ROWS_DONE.store(0, std::sync::atomic::Ordering::Relaxed);
        let (notes, rowc): (Vec<Vec<(usize, bool, Option<St>)>>, Vec<Vec<[u32; 4]>>) = out
            .par_chunks_mut(w * 3)
            .enumerate()
            .map(|(y, row)| {
                ROWS_DONE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let mut notes = Vec::new();
                let mut rc = Vec::new();
                // Antialiasing looks at the next pixel and row too.
                let cols = if (crop[1]..=crop[3]).contains(&y) { crop[0]..(crop[2] + 1).min(w) } else { 0..0 };
                for x in cols {
                    STALE.with(|c| c.set(None));
                    STALE_NEED.with(|c| c.set(false));
                    let (px, k) = counted(|| self.render_pixel(s, x, y, &None));
                    if want {
                        rc.push(k);
                    }
                    row[x * 3..x * 3 + 3].copy_from_slice(&px);
                    let (need, st) = (STALE_NEED.with(|c| c.get()), STALE.with(|c| c.get()));
                    if need || st.is_some() {
                        notes.push((x, need, st));
                    }
                }
                (notes, rc)
            })
            .unzip();
        if want {
            pix_counts = rowc.into_iter().flatten().collect();
        }
        // The sweep runs only with render flag 0x2000 (0x5d5f79), the document's antialiasing setting: files
        // without it (creatingobjectscompleted, terrain1: flag word 0x3bf) match their references without
        // the sweep (full-resolution error 2.65 -> 1.18 and 0.17 -> 0.09). REBORN_AAALWAYS ignores the flag.
        let doc_aa = self.screen_render.map_or(true, |r| r.2 & 0x2000 != 0) || crate::envflag::flag("REBORN_AAALWAYS");
        let bryce_aa = s.aa == 1 && doc_aa && w >= 2 && h >= 2 && !crate::envflag::flag("REBORN_NOBRYCEAA");
        let thr: i32 = std::env::var("REBORN_AATHRESH").ok().and_then(|v| v.parse().ok()).unwrap_or(20);
        let flagged = |buf: &[u8], y: usize| {
            let mut v = if (crop[1]..crop[3]).contains(&y) { Self::aa_flagged(buf, w, y, thr) } else { Vec::new() };
            v.retain(|p| (crop[0]..crop[2]).contains(&p.0));
            v
        };
        // First antialiasing pass on the bytes as they are; every pixel on its own again.
        type Aa = (usize, [u8; 3], [u8; 3], bool, Option<St>, [u32; 4]);
        let aa0: Vec<Vec<Aa>> = if bryce_aa {
            (0..h - 1)
                .into_par_iter()
                .map(|y| {
                    flagged(&out, y)
                        .into_iter()
                        .map(|(x, old)| {
                            STALE.with(|c| c.set(None));
                            STALE_NEED.with(|c| c.set(false));
                            let (v, k) = counted(|| self.aa_pixel(s, x, y, old));
                            (x, old, v, STALE_NEED.with(|c| c.get()), STALE.with(|c| c.get()), k)
                        })
                        .collect()
                })
                .collect()
        } else {
            Vec::new()
        };
        // The state in Bryce's order.
        let any_notes = notes.iter().any(|r| !r.is_empty()) || aa0.iter().any(|r| r.iter().any(|a| a.3 || a.4.is_some()));
        let mut redo_b: Vec<(usize, usize, St)> = Vec::new();
        let mut redo_a: std::collections::HashMap<(usize, usize), St> = Default::default();
        let mut aa_row_state: Vec<St> = Vec::new();
        if any_notes {
            let mut state = self.stale_seed();
            for y in 0..h {
                for &(x, need, st) in &notes[y] {
                    if need {
                        redo_b.push((x, y, state));
                    }
                    if let Some(st) = st {
                        state = st;
                    }
                }
                if bryce_aa && y >= 1 {
                    aa_row_state.push(state);
                    for &(x, _, _, need, st, _) in &aa0[y - 1] {
                        if need {
                            redo_a.insert((x, y - 1), state);
                        }
                        if let Some(st) = st {
                            state = st;
                        }
                    }
                }
            }
            let fixed: Vec<(usize, usize, [u8; 3], [u32; 4])> = redo_b
                .par_iter()
                .map(|&(x, y, st)| {
                    STALE.with(|c| c.set(Some(st)));
                    let (px, k) = counted(|| self.render_pixel(s, x, y, &None));
                    (x, y, px, k)
                })
                .collect();
            for (x, y, px, k) in fixed {
                out[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&px);
                if let Some(c) = pix_counts.get_mut(y * w + x) {
                    *c = k;
                }
            }
        }
        if let Some(q) = probe.as_ref().filter(|q| q.len() == 2 && q[0] < w && q[1] < h) {
            STALE.with(|c| c.set(redo_b.iter().find(|r| r.0 == q[0] && r.1 == q[1]).map(|r| r.2)));
            self.render_pixel(s, q[0], q[1], &probe);
        }
        let finish = |pix: &[[u32; 4]], aa: &[[u32; 4]]| {
            if crate::envflag::flag("REBORN_BOXCOUNT") {
                eprintln!("boxcount: rays, own box, world box {:?}", crate::scene::BOXCOUNT.iter().map(|c| c.load(std::sync::atomic::Ordering::Relaxed)).collect::<Vec<_>>());
            }
            if want {
                let mut c = RayCounts { pixels: (w * h) as u64, antialiased: aa.len() as u64, ..Default::default() };
                for k in pix.iter().chain(aa.iter()) {
                    c.primary += k[0] as u64;
                    c.shadow += k[1] as u64;
                    c.hits += k[2] as u64;
                    c.misses += k[3] as u64;
                }
                *LAST_COUNTS.lock().unwrap() = Some(c);
                crate::scene::COUNT_TESTS.store(false, std::sync::atomic::Ordering::Relaxed);
            }
        };
        if !bryce_aa {
            finish(&pix_counts, &[]);
            return out;
        }
        // The antialiased values: those of the first pass where nothing changed under them, the rest
        // traced again with the state the order gives them.
        let rows: Vec<Vec<(usize, [u8; 3], [u32; 4])>> = (0..h - 1)
            .into_par_iter()
            .map(|y| {
                let first: std::collections::HashMap<usize, &Aa> = aa0[y].iter().map(|a| (a.0, a)).collect();
                flagged(&out, y)
                    .into_iter()
                    .map(|(x, old)| {
                        let st = redo_a.get(&(x, y)).copied();
                        match first.get(&x) {
                            Some(a) if a.1 == old && st.is_none() => (x, a.2, a.5),
                            _ => {
                                STALE.with(|c| c.set(st.or_else(|| aa_row_state.get(y).copied())));
                                let (v, k) = counted(|| self.aa_pixel(s, x, y, old));
                                (x, v, k)
                            }
                        }
                    })
                    .collect()
            })
            .collect();
        for (y, row) in rows.iter().enumerate() {
            for &(x, v, _) in row {
                out[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&v);
            }
        }
        let aa_counts: Vec<[u32; 4]> = if want { rows.iter().flatten().map(|r| r.2).collect() } else { Vec::new() };
        finish(&pix_counts, &aa_counts);
        out
    }
}

fn soft(v: f32) -> f32 {
    let v = v.max(0.0);
    // Bryce clips each channel at 1 (bouncingbal's sky blue is 255 where the shoulder gave 238);
    // REBORN_SOFT keeps the old soft shoulder above 0.8.
    if !crate::envflag::flag("REBORN_SOFT") {
        return v.min(1.0);
    }
    if v < 0.8 { v } else { (0.8 + 0.2 * (1.0 - (-(v - 0.8) / 0.2).exp())).min(1.0) }
}

/// How many surfaces a shadow ray may cross. Bryce's shadow rays continue through transparent surfaces
/// while their depth is under 100 (0x5e50fc `mov eax,[esi+0xf0]; cmp eax,0x64` .. 0x5e5144 `jae`). gdb,
/// eteggs' Render to Disk pixel (61, 479) (workdata/disklight.sh with ALL=1): the sun's ray from the sand at
/// (-3.219424, 0.001077, -1.263241) crosses the glass terrain at depths 0..8 and at depth 9 meets an opaque
/// object at (-2.77028, 0.54600, -2.38315): T 0, pixel (0.5384, 0.4813, 0.3712). Ours walked 8 surfaces,
/// never met the opaque one and kept the shadow's filter colour: (0.6007, 0.5375, 0.3961); walking on gives
/// (0.5384, 0.4813, 0.3712). REBORN_SHADOWWALK=8 restores the short walk.
fn shadow_walk_max() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("REBORN_SHADOWWALK").ok().and_then(|v| v.parse().ok()).unwrap_or(100))
}
