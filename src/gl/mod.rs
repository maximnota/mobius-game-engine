//! Thin, owned wrappers around OpenGL objects. Each one deletes its GL object when dropped
//! (the Engine drops them before the GL context goes away).
mod buffer;
mod framebuffer;
mod shader;
mod texture;

pub use buffer::*;
pub use framebuffer::*;
pub use shader::*;
pub use texture::*;
