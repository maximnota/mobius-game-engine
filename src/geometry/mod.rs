//! Shapes: the vertex format, meshes on the GPU, built-in primitives and .obj loading.
mod mesh;
pub(crate) mod model;
mod primitives;

pub use mesh::*;
pub use primitives::*;
