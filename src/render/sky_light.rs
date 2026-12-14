//! How much open sky each place can see, as a coarse 3D grid (the caller works it out): where
//! there's little, under a roof, the sky's light gives way to `RenderSettings::indoor_ambient`.
use glam::Vec3;
use ogl33::*;

use crate::gl::Texture;

/// A grid of cells, x fastest, then y, then z, two bytes each: how much sky it sees (0-255) times
/// the second, how much of the cell is open (so walls don't darken the air beside them).
pub struct SkyLight<'a> {
    /// The corner with the least x, y and z.
    pub origin: Vec3,
    /// World units across a cell.
    pub cell: f32,
    pub size: [i32; 3],
    pub data: &'a [u8],
}

pub(crate) struct SkyLightMap {
    pub texture: Texture,
    pub origin: Vec3,
    pub cell: f32,
    /// World units to texture coordinates.
    pub scale: Vec3,
}

impl SkyLightMap {
    pub fn new(grid: &SkyLight) -> Result<Self, String> {
        let [x, y, z] = grid.size;
        if grid.data.len() != (x * y * z * 2) as usize || grid.cell <= 0.0 {
            return Err("The sky light grid's size doesn't match its data".into());
        }
        Ok(Self {
            texture: texture(grid.size, grid.data),
            origin: grid.origin,
            cell: grid.cell,
            scale: 1.0 / (Vec3::new(x as f32, y as f32, z as f32) * grid.cell),
        })
    }
}

fn texture([x, y, z]: [i32; 3], data: &[u8]) -> Texture {
    let texture = Texture::new(GL_TEXTURE_3D);
    unsafe {
        glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
        glTexImage3D(GL_TEXTURE_3D, 0, GL_RG8 as GLint, x, y, z, 0, GL_RG, GL_UNSIGNED_BYTE, data.as_ptr().cast());
        glPixelStorei(GL_UNPACK_ALIGNMENT, 4);
        glTexParameteri(GL_TEXTURE_3D, GL_TEXTURE_WRAP_R, GL_CLAMP_TO_EDGE as GLint);
    }
    texture.set_filter(GL_LINEAR, GL_LINEAR);
    texture.set_wrap(GL_CLAMP_TO_EDGE);
    texture
}

/// Bound when there's no grid, so the sampler never reads an empty unit.
pub(crate) fn blank() -> Texture {
    texture([1, 1, 1], &[255, 255])
}
