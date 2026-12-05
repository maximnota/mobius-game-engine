//! Wrath: a small OpenGL game engine, built while following LearnOpenGL.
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
mod engine;
mod geometry;
mod gl;
mod render;
mod scene;
mod sound;

pub use assets::{decode_hdr, find_asset};
pub use engine::*;
pub use geometry::*;
pub use gl::*;
pub use render::uniforms::MAX_LIGHTS;
pub use render::{RenderSettings, Sky, ToneMapping};
pub use scene::*;
pub use sound::*;
