//! Mobius: a small OpenGL game engine, built while following LearnOpenGL.
//!
//! - engine/: the Engine, its game loop, input and how a frame is drawn
//! - scene/: objects, materials, lights, camera, text, particles
//! - geometry/: vertices, meshes, primitives, .obj models
//! - render/: render settings and passes (shadows, PBR environment, SSAO, bloom...)
//! - gl/: thin wrappers around OpenGL objects
//! - assets/: finding and decoding files
//! - sound.rs: audio
//!
//! The GLSL shaders live in the `shaders/` folder next to `src/`.

mod assets;
pub mod color;
mod engine;
mod geometry;
mod gl;
mod render;
mod scene;
mod sound;

pub use assets::{decode_hdr, find_asset};
pub use color::{hex, rgb, rgba};
pub use engine::*;
pub use geometry::*;
pub use gl::*;
pub use render::uniforms::MAX_LIGHTS;
pub use render::overlay::Rect;
pub use sound::{decode_sound_file, DecodedSound, PlaySettings, PlayingId, SoundId};
pub use render::effects::{Effects, EffectVertex};
pub use render::grid::{Grid, GridPlane};
pub use render::{RenderSettings, Sky, SkyLight, ToneMapping};
pub use scene::*;
pub use sound::*;
