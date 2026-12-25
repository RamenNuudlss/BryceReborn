//! Built-in demo scenes until the .br3 reader exists.

use crate::material::{Material, Texture};
use crate::scene::{Camera, Object, Scene, Shape, TerrainShape};
use crate::sky::Sky;
use crate::terrain::HeightField;
use glam::Vec3;

fn mountain(seed: u64, res: usize, min: Vec3, size: Vec3) -> Object {
    let mut f = HeightField::fractal(res, seed, 0.7, 3.0);
    f.erode(res * res / 3, seed + 1);
    f.smooth(1);
    f.edge_falloff(0.22);
    f.normalize();
    Object {
        csg: None, name: format!("Terrain {seed}"),
        shape: Shape::Terrain(TerrainShape::new(f, min, size)),
        material: Material::mountain(min.y, min.y + size.y),
        xform: None,
        light_box: false, unrendered: false, wire: None,
    }
}

/// Mountains rising out of the sea, a chrome sphere and a cloudy sky: the Bryce look.
pub fn classic() -> Scene {
    let objects = vec![
        Object { csg: None, name: "Water".into(), shape: Shape::Plane { y: 0.0 }, material: Material::water(), xform: None, light_box: false, unrendered: false, wire: None },
        mountain(42, 256, Vec3::new(-40.0, -4.0, 70.0), Vec3::new(140.0, 52.0, 120.0)),
        mountain(7, 192, Vec3::new(-150.0, -4.0, 30.0), Vec3::new(110.0, 34.0, 100.0)),
        mountain(99, 192, Vec3::new(60.0, -4.0, 180.0), Vec3::new(160.0, 70.0, 140.0)),
        Object {
            csg: None, name: "Sphere".into(),
            shape: Shape::Sphere { center: Vec3::new(-14.0, 14.0, 30.0), radius: 7.0 },
            material: Material::chrome(), xform: None,
        light_box: false, unrendered: false, wire: None,
        },
    ];
    Scene {
        wire_only: Vec::new(),
        group_boxes: 0,
        group_ticks: Vec::new(),
        light_volumes: Vec::new(),
        light_fit: Vec::new(),
        wire_order: Vec::new(),
        light_slots: Vec::new(),
        light_made: Vec::new(),
        saved_time: None,
        kind: Default::default(),
        render_poses: Vec::new(), box_poses: Vec::new(),
        origin_lines: Vec::new(),
        screen_render: None,
        sample_corner: false,
        render_opts: None,
        jitter_grid: false,
        csg_sub: Vec::new(),
        lights: Vec::new(),
        objects,
        sky: Sky::default(),
        camera: Camera::look(Vec3::new(0.0, 9.0, -45.0), Vec3::new(-5.0, 14.0, 60.0), 50.0),
    }
}

/// The other Bryce cliché: an endless checkerboard with chrome and glass.
pub fn checker() -> Scene {
    let mut sky = Sky::default();
    sky.zenith = Vec3::new(0.05, 0.02, 0.20);
    sky.horizon = Vec3::new(0.95, 0.55, 0.35);
    sky.sun_dir = Vec3::new(0.4, 0.18, 0.9).normalize();
    sky.sun_color = Vec3::new(1.0, 0.8, 0.6) * 1.2;
    sky.ambient = Vec3::new(0.5, 0.4, 0.5);
    sky.haze_color = Vec3::new(0.9, 0.6, 0.45);
    sky.haze_density = 0.004;
    sky.cloud_cover = 0.25;
    let mut stone = Material::matte(Vec3::ONE);
    stone.texture = Texture::Mottle { a: Vec3::new(0.55, 0.2, 0.15), b: Vec3::new(0.9, 0.75, 0.5), scale: 1.5 };
    let objects = vec![
        Object {
            csg: None, name: "Ground".into(),
            shape: Shape::Plane { y: 0.0 },
            material: Material {
                reflection: 0.25,
                ..Material::checker(Vec3::splat(0.92), Vec3::splat(0.08), 6.0)
            },
            xform: None,
        light_box: false, unrendered: false, wire: None,
        },
        Object {
            csg: None, name: "Chrome".into(),
            shape: Shape::Sphere { center: Vec3::new(-8.0, 6.0, 20.0), radius: 6.0 },
            material: Material::chrome(), xform: None,
        light_box: false, unrendered: false, wire: None,
        },
        Object {
            csg: None, name: "Glass".into(),
            shape: Shape::Sphere { center: Vec3::new(7.0, 4.5, 12.0), radius: 4.5 },
            material: Material::glass(), xform: None,
        light_box: false, unrendered: false, wire: None,
        },
        Object {
            csg: None, name: "Cube".into(),
            shape: Shape::Cube { min: Vec3::new(10.0, 0.0, 34.0), max: Vec3::new(20.0, 10.0, 44.0) },
            material: stone,
            xform: None,
        light_box: false, unrendered: false, wire: None,
        },
    ];
    Scene {
        wire_only: Vec::new(),
        group_boxes: 0,
        group_ticks: Vec::new(),
        light_volumes: Vec::new(),
        light_fit: Vec::new(),
        wire_order: Vec::new(),
        light_slots: Vec::new(),
        light_made: Vec::new(),
        saved_time: None,
        kind: Default::default(),
        render_poses: Vec::new(), box_poses: Vec::new(),
        origin_lines: Vec::new(),
        screen_render: None,
        sample_corner: false,
        render_opts: None,
        jitter_grid: false,
        csg_sub: Vec::new(),
        lights: Vec::new(),
        objects,
        sky,
        camera: Camera::look(Vec3::new(0.0, 7.0, -14.0), Vec3::new(0.0, 4.0, 25.0), 55.0),
    }
}
