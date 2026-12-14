//! Instanced drawing (LearnOpenGL: Instancing). Objects that share a mesh, texture and material
//! are drawn with one call: their model matrices and colours go into a buffer the vertex shader
//! reads one entry of per copy. A city of thousands of identical parts costs a few draw calls
//! instead of thousands.
use std::collections::HashMap;
use std::rc::Rc;

use crate::geometry::Instance;
use crate::gl::*;
use crate::scene::Object;

/// Copies to draw together: `object` is one of them (for its mesh, texture and material),
/// `first`/`count` say where their entries are in the buffer.
pub(crate) struct Batch {
    pub object: usize,
    pub first: usize,
    pub count: usize,
}

pub(crate) struct Instancer {
    buffer: Buffer,
    data: Vec<Instance>,
    groups: HashMap<(usize, usize), Vec<usize>>,
    members: Vec<Vec<usize>>,
}

impl Instancer {
    pub fn new() -> Result<Self, String> {
        let buffer = Buffer::new().ok_or("Couldn't make the instance buffer")?;
        Ok(Self { buffer, data: Vec::new(), groups: HashMap::new(), members: Vec::new() })
    }

    /// Sorts the objects at `indices` into batches and puts their matrices and colours in the
    /// buffer. With `by_material` only objects with the same material share a batch (the lit
    /// passes); without, mesh and texture are enough (depth-only passes).
    pub fn build(&mut self, objects: &[Object], indices: impl Iterator<Item = usize>, by_material: bool) -> Vec<Batch> {
        self.groups.clear();
        for m in &mut self.members {
            m.clear();
        }
        let mut used = 0;
        for i in indices {
            let object = &objects[i];
            let key = (Rc::as_ptr(object.mesh()) as usize, object.texture.0);
            let candidates = self.groups.entry(key).or_default();
            let found = candidates.iter().copied().find(|&g| {
                !by_material || objects[self.members[g][0]].material == object.material
            });
            let group = match found {
                Some(g) => g,
                None => {
                    if used == self.members.len() {
                        self.members.push(Vec::new());
                    }
                    candidates.push(used);
                    used += 1;
                    used - 1
                }
            };
            self.members[group].push(i);
        }

        self.data.clear();
        let mut batches = Vec::with_capacity(used);
        for members in &self.members[..used] {
            let first = self.data.len();
            for &i in members {
                let object = &objects[i];
                self.data.push(Instance { model: object.transform.to_mat4().to_cols_array(), color: object.color.to_array() });
            }
            batches.push(Batch { object: members[0], first, count: members.len() });
        }
        if !self.data.is_empty() {
            self.buffer.bind(BufferType::Array);
            buffer_data(BufferType::Array, bytemuck::cast_slice(&self.data), ogl33::GL_STREAM_DRAW);
        }
        batches
    }

    /// Like `build`, for see-through objects already sorted farthest first: the order between
    /// distance bands is kept (so nearer glass blends over farther), and only objects in the
    /// same band are grouped into one draw. `band` says which band each object is in.
    pub fn build_sorted(&mut self, objects: &[Object], sorted: &[(usize, f32)], band: impl Fn(f32) -> i32) -> Vec<Batch> {
        let mut batches = Vec::new();
        self.data.clear();
        let mut start = 0;
        while start < sorted.len() {
            let b = band(sorted[start].1);
            let mut end = start;
            while end < sorted.len() && band(sorted[end].1) == b {
                end += 1;
            }
            //group this band's objects by mesh, texture and material, farthest group first
            let mut groups: Vec<(usize, usize, Vec<usize>)> = Vec::new();
            for &(i, _) in &sorted[start..end] {
                let object = &objects[i];
                let key = (Rc::as_ptr(object.mesh()) as usize, object.texture.0);
                match groups.iter_mut().find(|(m, t, members)| (*m, *t) == key && objects[members[0]].material == object.material) {
                    Some(g) => g.2.push(i),
                    None => groups.push((key.0, key.1, vec![i])),
                }
            }
            for (_, _, members) in groups {
                let first = self.data.len();
                for &i in &members {
                    let object = &objects[i];
                    self.data.push(Instance { model: object.transform.to_mat4().to_cols_array(), color: object.color.to_array() });
                }
                batches.push(Batch { object: members[0], first, count: members.len() });
            }
            start = end;
        }
        if !self.data.is_empty() {
            self.buffer.bind(BufferType::Array);
            buffer_data(BufferType::Array, bytemuck::cast_slice(&self.data), ogl33::GL_STREAM_DRAW);
        }
        batches
    }

    /// Draws a batch with `shader` (already in use, with its material set).
    pub fn draw(&self, objects: &[Object], batch: &Batch, shader: &ShaderProgram, texture: &Texture) {
        shader.set(c"instanced", true);
        texture.bind_to(0);
        objects[batch.object].mesh().draw_instanced(&self.buffer, batch.first, batch.count);
        shader.set(c"instanced", false);
    }
}
