//! Bryce Reborn core: a from-scratch reimplementation of the Bryce 3D scene model and renderer.
//!
//! This crate contains no code or assets from the original program. Original UI art and
//! presets are meant to be loaded at runtime from the user's own Bryce 3D install.

pub mod axiom_rng;
pub mod br3;
pub mod envflag;
pub mod br3write;
pub mod camsave;
pub mod newdoc_table;
pub mod material;
pub mod matrec;
pub mod lightsave;
pub mod matsave;
pub mod mesh;
pub mod import;
pub mod bnoise;
pub mod font;
pub mod btexture;
pub mod labthumbs;
pub mod picfile;
pub mod picture;
pub mod noise;
pub mod links;
pub mod objkeys;
pub mod render;
pub mod scene;
pub mod sky;
pub mod skyrec;
pub mod skywidgets;
pub mod stars;
pub mod hfops;
pub mod terrain;
pub mod terrsave;
pub mod tracks;
pub mod ui;
pub mod winfont;
pub mod wire;

pub mod presets;
pub mod presetfile;
pub mod propkeys;
pub use glam;

pub use rayon;
