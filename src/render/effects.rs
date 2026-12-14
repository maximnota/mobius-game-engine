//! Particles, beams and trails: flat pictures made anew each frame, blended over the scene from
//! plain (like paint on glass) to glowing (only adding light), as each corner says.
//!
//! Whoever animates them fills `Engine::effects` before each frame: `clear`, then for each group
//! (an emitter's particles, a beam) `begin` and its `quad`s. A group is one draw call.
use glam::Vec3;
use ogl33::*;

use super::shaders::{assign_units, glue, program, EFFECT_FRAG, FIRST_SCENE_UNIT, LIGHTING_UNITS, LIT_ATMOSPHERE, LIT_COMMON, LIT_EFFECT_VERT, LIT_LIGHTING};
use crate::gl::*;
use crate::scene::TextureId;

/// One corner of a picture.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct EffectVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    /// The same corner of the next picture in a flipbook (`blend` says how far it has come in).
    pub next_uv: [f32; 2],
    /// sRGB (over 1 is brighter still) and opacity.
    pub color: [f32; 4],
    pub blend: f32,
    /// 0 covers what's behind, 1 only adds its light to it.
    pub emission: f32,
    /// How much the scene's light matters: 0 shows its own colour even in the dark.
    pub influence: f32,
    /// Hidden by other things as if it were this much nearer to the camera.
    pub nearer: f32,
    /// How much of the picture is eaten away, faintest parts first: 0 to 1.
    pub erosion: f32,
}

unsafe impl bytemuck::Zeroable for EffectVertex {}
unsafe impl bytemuck::Pod for EffectVertex {}

#[derive(Clone, Copy, Debug)]
pub(crate) struct EffectDraw {
    pub texture: TextureId,
    middle: Vec3,
    /// From the camera, squared.
    pub distance: f32,
    first: usize,
    count: usize,
}

#[derive(Default)]
pub struct Effects {
    vertices: Vec<EffectVertex>,
    draws: Vec<EffectDraw>,
}

impl Effects {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.draws.clear();
    }

    /// Starts a group with one texture. It's drawn in its place among see-through things, by how
    /// far `middle` is.
    pub fn begin(&mut self, texture: TextureId, middle: Vec3) {
        let first = self.vertices.len() / 4;
        self.draws.push(EffectDraw { texture, middle, distance: 0.0, first, count: 0 });
    }

    /// A picture's corners, in order around it.
    pub fn quad(&mut self, corners: [EffectVertex; 4]) {
        let Some(draw) = self.draws.last_mut() else { return };
        draw.count += 1;
        self.vertices.extend(corners);
    }

    /// How many pictures there are.
    pub fn len(&self) -> usize {
        self.vertices.len() / 4
    }

    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }

    /// Every corner of every picture, four for each.
    pub fn vertices(&self) -> &[EffectVertex] {
        &self.vertices
    }

    /// What to draw, farthest first.
    pub(crate) fn ready(&self, eye: Vec3) -> Vec<EffectDraw> {
        let mut draws: Vec<EffectDraw> = self.draws.iter().filter(|d| d.count > 0)
            .map(|d| EffectDraw { distance: d.middle.distance_squared(eye), ..*d }).collect();
        draws.sort_by(|a, b| b.distance.total_cmp(&a.distance));
        draws
    }
}

pub(crate) struct EffectRenderer {
    pub program: ShaderProgram,
    vao: VertexArray,
    vertices: Buffer,
    indices: Buffer,
    /// How many quads the index buffer has numbers for.
    indexed: std::cell::Cell<usize>,
}

impl EffectRenderer {
    pub fn new() -> Result<Self, String> {
        let vert = glue(&["#define AT_CORNERS", LIT_COMMON, LIT_ATMOSPHERE, LIT_LIGHTING, LIT_EFFECT_VERT]);
        let program = program(&vert, EFFECT_FRAG, "Effects")?;
        assign_units(&program, &LIGHTING_UNITS[FIRST_SCENE_UNIT..]);
        assign_units(&program, &[(c"the_texture", 0)]);
        let missing = "Couldn't make the effects' buffers";
        let vao = VertexArray::new().ok_or(missing)?;
        let (vertices, indices) = (Buffer::new().ok_or(missing)?, Buffer::new().ok_or(missing)?);
        vao.bind();
        vertices.bind(BufferType::Array);
        indices.bind(BufferType::ElementArray);
        let stride = size_of::<EffectVertex>();
        let mut offset = 0;
        for (index, count) in [3, 4, 4, 4, 1].into_iter().enumerate() {
            vertex_attrib(index as GLuint, count, stride, offset * 4);
            offset += count as usize;
        }
        VertexArray::clear_binding();
        Ok(Self { program, vao, vertices, indices, indexed: 0.into() })
    }

    pub fn upload(&self, effects: &Effects) {
        self.vao.bind();
        self.vertices.bind(BufferType::Array);
        buffer_data(BufferType::Array, bytemuck::cast_slice(&effects.vertices), GL_STREAM_DRAW);
        if effects.len() > self.indexed.get() {
            let quads = effects.len().next_power_of_two().max(1024);
            let indices: Vec<u32> = (0..quads as u32).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| q * 4 + i)).collect();
            self.indices.bind(BufferType::ElementArray);
            buffer_data(BufferType::ElementArray, bytemuck::cast_slice(&indices), GL_STATIC_DRAW);
            self.indexed.set(quads);
        }
        VertexArray::clear_binding();
    }

    /// Draws a group (blending is on already, for see-through objects; and stays as it was).
    pub fn draw(&self, draw: &EffectDraw, texture: &Texture) {
        self.program.use_program();
        texture.bind_to(0);
        self.vao.bind();
        unsafe {
            glDisable(GL_CULL_FACE);
            glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
            glDrawElements(GL_TRIANGLES, draw.count as i32 * 6, GL_UNSIGNED_INT, (draw.first * 24) as *const _);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
        }
        VertexArray::clear_binding();
    }
}
