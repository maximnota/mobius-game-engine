//! Offscreen images the renderer draws into: a framebuffer with its colour (and depth) textures.
use ogl33::*;

use crate::gl::{Framebuffer, Texture};

/// How one colour texture of a target is stored and filtered.
#[derive(Clone, Copy)]
pub(crate) struct ColorFormat {
    pub internal: GLenum,
    pub format: GLenum,
    pub kind: GLenum,
    pub filter: GLenum,
}

const fn color(internal: GLenum, format: GLenum, kind: GLenum, filter: GLenum) -> ColorFormat {
    ColorFormat { internal, format, kind, filter }
}

/// The lit scene, before bloom and tone mapping. Floats, so colours can go above 1.
pub(crate) const SCENE: ColorFormat = color(GL_RGBA16F, GL_RGBA, GL_FLOAT, GL_LINEAR);
/// The depth prepass's normals, for SSAO.
pub(crate) const NORMALS: ColorFormat = color(GL_RGBA16F, GL_RGBA, GL_FLOAT, GL_NEAREST);
/// The G-buffer: only the ones that need to hold big or precise values are floats.
pub(crate) const GBUFFER: [ColorFormat; 5] = [
    color(GL_RGBA16F, GL_RGBA, GL_FLOAT, GL_NEAREST),               //normal + shininess/roughness
    color(GL_SRGB8_ALPHA8, GL_RGBA, GL_UNSIGNED_BYTE, GL_NEAREST),  //albedo: sRGB keeps dark colours from banding in 8 bits
    color(GL_RGBA8, GL_RGBA, GL_UNSIGNED_BYTE, GL_NEAREST),         //specular/metallic + shading model
    color(GL_RGBA16F, GL_RGBA, GL_FLOAT, GL_NEAREST),               //emission can be brighter than 1
    color(GL_RGBA8, GL_RGBA, GL_UNSIGNED_BYTE, GL_NEAREST),         //Phong ambient reflectance
];
/// SSAO: one number per pixel; the raw result is read texel by texel, the blurred one smoothly.
pub(crate) const OCCLUSION: ColorFormat = color(GL_R8, GL_RED, GL_UNSIGNED_BYTE, GL_NEAREST);
pub(crate) const OCCLUSION_BLURRED: ColorFormat = color(GL_R8, GL_RED, GL_UNSIGNED_BYTE, GL_LINEAR);
pub(crate) const BLOOM: ColorFormat = SCENE;
/// Decals before lighting: premultiplied linear colour and coverage.
pub(crate) const DECALS: ColorFormat = color(GL_RGBA16F, GL_RGBA, GL_FLOAT, GL_NEAREST);

/// Where a target's depth comes from.
pub(crate) enum Depth<'a> {
    None,
    /// Its own depth texture.
    Own,
    /// Another target's depth texture, so both draw against the same depth.
    Shared(&'a Texture),
}

pub(crate) struct RenderTarget {
    pub fbo: Framebuffer,
    pub colors: Vec<Texture>,
    pub depth: Option<Texture>,
    /// The depth texture attached, owned or shared (0 for none).
    pub depth_id: GLuint,
    pub size: (i32, i32),
}

impl RenderTarget {
    pub fn new(name: &str, size: (i32, i32), colors: &[ColorFormat], depth: Depth) -> Result<Self, String> {
        let (width, height) = size;
        let fbo = Framebuffer::new();
        let colors: Vec<Texture> = colors.iter()
            .map(|c| Texture::render_target(c.internal, width, height, c.format, c.kind, c.filter))
            .collect();
        for (i, texture) in colors.iter().enumerate() {
            fbo.attach(GL_COLOR_ATTACHMENT0 + i as GLenum, texture);
        }
        let own_depth = matches!(depth, Depth::Own).then(|| Texture::depth(width, height));
        let depth_texture = match depth {
            Depth::None => None,
            Depth::Own => own_depth.as_ref(),
            Depth::Shared(texture) => Some(texture),
        };
        if let Some(texture) = depth_texture {
            fbo.attach(GL_DEPTH_ATTACHMENT, texture);
        }
        let depth_id = depth_texture.map_or(0, |texture| texture.id);
        fbo.set_draw_buffers(colors.len() as u32);
        fbo.check(name)?;
        Ok(Self { fbo, colors, depth: own_depth, depth_id, size })
    }

    /// Two targets of the same kind, to blur back and forth between ("ping-pong").
    pub fn pair(name: &str, size: (i32, i32), first: ColorFormat, second: ColorFormat) -> Result<[Self; 2], String> {
        Ok([
            Self::new(name, size, &[first], Depth::None)?,
            Self::new(name, size, &[second], Depth::None)?,
        ])
    }

    /// The first (often only) colour texture.
    pub fn color(&self) -> &Texture {
        &self.colors[0]
    }

    /// Binds the target and sets the viewport to its size.
    pub fn bind(&self) {
        self.fbo.bind();
        unsafe { glViewport(0, 0, self.size.0, self.size.1) };
    }

    /// Clears every colour texture to zero, and the depth too if `depth`.
    pub fn clear(&self, depth: bool) {
        self.fbo.bind();
        let zero = [0.0f32; 4];
        unsafe {
            for i in 0..self.colors.len() as GLint {
                glClearBufferfv(GL_COLOR, i, zero.as_ptr());
            }
            if depth {
                glClear(GL_DEPTH_BUFFER_BIT);
            }
        }
    }
}

/// Makes or remakes a target when it's missing or the window changed size, and drops it when unused.
pub(crate) fn ensure<T>(
    slot: &mut Option<T>,
    wanted: bool,
    size: (i32, i32),
    current_size: impl Fn(&T) -> (i32, i32),
    make: impl FnOnce() -> Result<T, String>,
) -> Result<(), String> {
    if !wanted {
        *slot = None;
    } else if slot.as_ref().map(current_size) != Some(size) {
        *slot = None; //free the old one first
        *slot = Some(make()?);
    }
    Ok(())
}
