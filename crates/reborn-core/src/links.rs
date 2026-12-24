//! The Linking and Animation options of an object, as Bryce 3D keeps them: bits of the record word
//! 0x10c (the object's +0x878 in memory). Object Attributes reads them at 0x4911ee..0x491449.
//! Checked against files the original saved: real/oa2 (Show Always, no handles: 0x48000080),
//! real/oa3 (Align: 0x08000441) and a new object's 0x08000040.

use glam::{Mat3, Vec3};

pub const SHOW_SELECTED: u32 = 0x40;
pub const SHOW_ALWAYS: u32 = 0x80;
pub const RIBBON: u32 = 0x100;
pub const TANGENTS: u32 = 0x200;
pub const ALIGN: u32 = 0x400;
/// Constrain to Path.
pub const CONSTRAIN: u32 = 0x800;
/// What the parent does not pass on (set: off).
pub const NO_DISTANCE: u32 = 0x0008_0000;
pub const NO_SIZE: u32 = 0x0010_0000;
pub const NO_ROTATION: u32 = 0x0020_0000;
pub const NO_OFFSET: u32 = 0x0040_0000;
/// The axis turned to the track object, and its sign.
pub const AXIS_X: u32 = 0x0200_0000;
pub const AXIS_Y: u32 = 0x0400_0000;
pub const AXIS_Z: u32 = 0x0800_0000;
pub const AXIS_NEG: u32 = 0x1000_0000;
/// Handles are shown unless this is set.
pub const NO_HANDLES: u32 = 0x4000_0000;

/// Every bit the Linking and Animation tabs own.
pub const ALL: u32 = SHOW_SELECTED | SHOW_ALWAYS | RIBBON | TANGENTS | ALIGN | CONSTRAIN | NO_DISTANCE | NO_SIZE | NO_ROTATION | NO_OFFSET | AXIS_X | AXIS_Y | AXIS_Z | AXIS_NEG | NO_HANDLES;

/// What an object, light or camera is linked to or tracks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Link {
    #[default]
    None,
    /// The scene's camera.
    Camera,
    /// A scene object, by index.
    Obj(usize),
    /// A light, by index.
    Light(usize),
    /// Something else of the file (a group, a path, another camera), by its pointer there.
    File(u32),
}

/// The Linking and Animation options of a file's object, light or camera.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjLink {
    pub word: u32,
    pub parent: Link,
    pub track: Link,
    /// What its tracks do past the last key (`br3::play_time`).
    pub play: u32,
}

impl Default for ObjLink {
    fn default() -> Self {
        ObjLink { word: SHOW_SELECTED | AXIS_Z, parent: Link::None, track: Link::None, play: 0 }
    }
}

/// Word 0x10c of the record at `r`.
pub fn word(out: &[u8], r: usize, le: bool) -> Option<u32> {
    let b: [u8; 4] = out.get(r + 0x10c..r + 0x110)?.try_into().ok()?;
    Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
}

/// Put the options of `w` into the record at `r`, the word's other bits as they are.
pub fn put_word(out: &mut [u8], r: usize, le: bool, w: u32) {
    let Some(v) = word(out, r, le) else { return };
    let v = (v & !ALL) | (w & ALL);
    out[r + 0x10c..r + 0x110].copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
}

/// The part of its parent's place (m, t) that a child with options `w` gets (Bryce 3D.exe
/// 0x604db0): Size off gives a scale of 1, Rotation off no turn, Offset off no shift, Distance off
/// neither shift nor scale. The parent's shear stays.
pub fn passed_on(w: u32, m: Mat3, t: Vec3) -> (Mat3, Vec3) {
    if w & (NO_DISTANCE | NO_SIZE | NO_ROTATION | NO_OFFSET) == 0 {
        return (m, t);
    }
    // Rows are diag(S) [1 0 0; a 1 0; b c 1] R (`br3`'s shear); a glam column is a record row.
    let (r0, r1, r2) = (m.x_axis, m.y_axis, m.z_axis);
    let x = r0.normalize_or_zero();
    let y1 = r1 - x * r1.dot(x);
    let y = y1.normalize_or_zero();
    let z1 = r2 - x * r2.dot(x) - y * r2.dot(y);
    let z = z1.normalize_or_zero();
    let s = Vec3::new(r0.length(), y1.length(), z1.length());
    if x == Vec3::ZERO || y == Vec3::ZERO || z == Vec3::ZERO {
        return (m, t);
    }
    let (a, b, c) = (r1.dot(x) / s.y, r2.dot(x) / s.z, r2.dot(y) / s.z);
    let (x, y, z) = if w & NO_ROTATION != 0 { (Vec3::X, Vec3::Y, Vec3::Z) } else { (x, y, z) };
    let s = if w & (NO_SIZE | NO_DISTANCE) != 0 { Vec3::ONE } else { s };
    let t = if w & (NO_OFFSET | NO_DISTANCE) != 0 { Vec3::ZERO } else { t };
    (Mat3::from_cols(x * s.x, (x * a + y) * s.y, (x * b + y * c + z) * s.z), t)
}

/// The turn that points an object's chosen axis at its track object, `d` away (0x572c96..0x573445):
/// the axis along ±d, the next one level (or, straight up and down, from the other two parts of d).
/// None when the two are in one place, or no axis is chosen.
pub fn track_turn(w: u32, d: Vec3) -> Option<Mat3> {
    let d = d.as_dvec3();
    let l = d.length();
    if l < 1e-4 {
        return None;
    }
    let d = d / l;
    let one = |v: f64| (v.abs() - 1.0).abs() < 1e-4;
    let sign = if w & AXIS_NEG != 0 { -1.0 } else { 1.0 };
    let v = glam::DVec3::new;
    let (x, y, z);
    if w & AXIS_Z != 0 {
        z = d * sign;
        x = if one(d.y) { v(d.y, d.x, 0.0) } else { v(d.z, 0.0, -d.x) } * sign;
        y = z.cross(x);
    } else if w & AXIS_X != 0 {
        x = d * sign;
        z = if one(d.y) { v(0.0, -d.z, d.y) } else { v(-d.z, 0.0, d.x) } * sign;
        y = z.cross(x);
    } else if w & AXIS_Y != 0 {
        y = d * sign;
        x = if one(d.z) { v(d.z, 0.0, -d.x) } else { v(d.y, -d.x, 0.0) } * sign;
        z = x.cross(y);
    } else {
        return None;
    }
    Some(Mat3::from_cols(x.normalize().as_vec3(), y.normalize().as_vec3(), z.normalize().as_vec3()))
}

/// Align: the turn `r` with its z axis laid along the path (0x5182f0): y level with the old x, x
/// from the two; along the x axis the other way round.
pub fn align_turn(r: Mat3, along: Vec3) -> Mat3 {
    let t = along.normalize_or_zero();
    if t == Vec3::ZERO {
        return r;
    }
    let (x, y);
    if (t.x.abs() - 1.0).abs() < 1e-5 {
        x = r.y_axis.cross(t).normalize_or_zero();
        y = t.cross(x).normalize_or_zero();
    } else {
        y = t.cross(r.x_axis).normalize_or_zero();
        x = y.cross(t).normalize_or_zero();
    }
    if x == Vec3::ZERO || y == Vec3::ZERO { r } else { Mat3::from_cols(x, y, t) }
}

/// How a motion path is drawn besides its plain curve and key squares.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MotionLook {
    /// The curve in the object's own colour instead of the grey.
    pub colour: Option<[u8; 3]>,
    /// Show Handles is off: no key squares.
    pub no_keys: bool,
    /// The curve's control arms at each key (Show Tangents).
    pub tangents: Vec<(Vec3, Vec3)>,
    /// The ribbon's rails and bars, instead of the curve (Show As Ribbon).
    pub ribbon: Vec<(Vec3, Vec3)>,
}

/// What `w` adds to a path of `curve` points, `n` steps from key to key (0x5701e4..0x57087f).
/// The curve between two keys is a cubic: its control points come from the points at a quarter and
/// three quarters. A ribbon is 0.15 to each side, with a bar at every second step and at the end.
pub fn motion_look(w: u32, curve: &[Vec3], n: usize) -> MotionLook {
    let mut look = MotionLook { no_keys: w & NO_HANDLES != 0, ..Default::default() };
    if curve.len() < n + 1 || n < 4 || n % 4 != 0 || (curve.len() - 1) % n != 0 {
        return look;
    }
    // The side vector (0x518730) starts level, without roll, and is carried along: every step
    // turns the frame of the step before by the shortest turn onto the new direction.
    let mut frame: Option<(Vec3, Vec3)> = None;
    let mut side = |d: Vec3| {
        let d = d.try_normalize().or(frame.map(|f| f.0)).unwrap_or(Vec3::Z);
        let x = match frame {
            Some((was, x)) => glam::Quat::from_rotation_arc(was, d) * x,
            None => Vec3::Y.cross(d).try_normalize().unwrap_or(Vec3::X),
        };
        frame = Some((d, x));
        x * 0.15
    };
    let segs = (curve.len() - 1) / n;
    let mut bar = 0;
    for s in 0..segs {
        let p = &curve[s * n..=(s + 1) * n];
        let (a, b) = (p[n / 4] - p[0] * 0.421875 - p[n] * 0.015625, p[3 * n / 4] - p[0] * 0.015625 - p[n] * 0.421875);
        // [27 9; 9 27] / 64 (c1, c2) = (a, b)
        let k = 64.0 / (27.0 * 27.0 - 9.0 * 9.0);
        let (c1, c2) = ((a * 27.0 - b * 9.0) * k, (b * 27.0 - a * 9.0) * k);
        if w & TANGENTS != 0 {
            look.tangents.push((p[0], c1));
            look.tangents.push((p[n], c2));
        }
        if w & RIBBON != 0 {
            let slope = |u: f32| {
                let v = 1.0 - u;
                (c1 - p[0]) * (v * v) + (c2 - c1) * (2.0 * u * v) + (p[n] - c2) * (u * u)
            };
            let mut q = side(slope(0.0));
            for i in 0..n {
                let r = side(slope((i + 1) as f32 / n as f32));
                look.ribbon.push((p[i] + q, p[i + 1] + r));
                look.ribbon.push((p[i] - q, p[i + 1] - r));
                if bar % 2 == 0 {
                    look.ribbon.push((p[i] + q, p[i] - q));
                }
                bar += 1;
                q = r;
            }
            if s + 1 == segs {
                look.ribbon.push((p[n] + q, p[n] - q));
            }
        }
    }
    look
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parent_passes_on_what_is_ticked() {
        let m = Mat3::from_rotation_y(0.7) * Mat3::from_diagonal(Vec3::new(2.0, 3.0, 4.0));
        let t = Vec3::new(1.0, 2.0, 3.0);
        assert_eq!(passed_on(0, m, t), (m, t));
        let (a, b) = passed_on(NO_SIZE, m, t);
        assert!(a.abs_diff_eq(Mat3::from_rotation_y(0.7), 1e-5) && b == t);
        let (a, b) = passed_on(NO_ROTATION | NO_OFFSET, m, t);
        assert!(a.abs_diff_eq(Mat3::from_diagonal(Vec3::new(2.0, 3.0, 4.0)), 1e-5) && b == Vec3::ZERO);
        let (a, b) = passed_on(NO_DISTANCE, m, t);
        assert!(a.abs_diff_eq(Mat3::from_rotation_y(0.7), 1e-5) && b == Vec3::ZERO);
    }

    #[test]
    fn the_chosen_axis_faces_the_target() {
        for d in [Vec3::new(1.0, 2.0, -3.0), Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::X] {
            for (w, axis) in [(AXIS_X, Vec3::X), (AXIS_Y, Vec3::Y), (AXIS_Z, Vec3::Z)] {
                for (neg, s) in [(0, 1.0), (AXIS_NEG, -1.0)] {
                    let r = track_turn(w | neg, d).unwrap();
                    assert!((r * axis - d.normalize() * s).length() < 1e-5, "{d} {w:x}");
                    assert!((r.determinant() - 1.0).abs() < 1e-5, "{d} {w:x} {neg:x}");
                }
            }
        }
    }

    #[test]
    fn control_points_come_back() {
        let (a, b, c, d) = (Vec3::ZERO, Vec3::new(1.0, 2.0, 0.0), Vec3::new(3.0, 2.0, 1.0), Vec3::new(4.0, 0.0, 0.0));
        let curve: Vec<Vec3> = (0..=20).map(|i| { let u = i as f32 / 20.0; let v = 1.0 - u; a * (v * v * v) + b * (3.0 * u * v * v) + c * (3.0 * u * u * v) + d * (u * u * u) }).collect();
        let l = motion_look(TANGENTS | RIBBON, &curve, 20);
        assert!((l.tangents[0].1 - b).length() < 1e-4 && (l.tangents[1].1 - c).length() < 1e-4);
        assert_eq!(l.ribbon.len(), 40 + 10 + 1);
    }
}
