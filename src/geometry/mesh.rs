use ogl33::*;

use crate::gl::*;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tex_coord: [f32; 2],
    /// xyz points along +u of the texture on the surface, w is +1 or -1 for mirrored UVs
    /// (bitangent = cross(normal, tangent) * w). Mesh::new fills this in, for normal mapping.
    pub tangent: [f32; 4],
    /// Multiplied into the object's colour (white by default), for meshes whose parts differ.
    pub color: [u8; 4],
}

impl Vertex {
    pub const fn new(position: [f32; 3], normal: [f32; 3], tex_coord: [f32; 2]) -> Self {
        Self { position, normal, tex_coord, tangent: [0.0; 4], color: [255; 4] }
    }
}

/// Works out each vertex's tangent from how the texture coordinates run across its triangles
/// (LearnOpenGL: Normal Mapping, "Manual calculation of tangents and bitangents").
pub fn compute_tangents(vertices: &mut [Vertex], indices: &[u32]) {
    use glam::{Vec2, Vec3};
    let mut tangents = vec![Vec3::ZERO; vertices.len()];
    let mut bitangents = vec![Vec3::ZERO; vertices.len()];

    for triangle in indices.chunks_exact(3) {
        let [a, b, c] = [triangle[0] as usize, triangle[1] as usize, triangle[2] as usize];
        if a >= vertices.len() || b >= vertices.len() || c >= vertices.len() {
            continue;
        }
        let p = |i: usize| Vec3::from(vertices[i].position);
        let uv = |i: usize| Vec2::from(vertices[i].tex_coord);
        let (edge1, edge2) = (p(b) - p(a), p(c) - p(a));
        let (duv1, duv2) = (uv(b) - uv(a), uv(c) - uv(a));
        let det = duv1.x * duv2.y - duv2.x * duv1.y;
        if det.abs() < 1.0e-12 {
            continue;
        }
        let f = 1.0 / det;
        let tangent = (edge1 * duv2.y - edge2 * duv1.y) * f;
        let bitangent = (edge2 * duv1.x - edge1 * duv2.x) * f;
        for i in [a, b, c] {
            tangents[i] += tangent;
            bitangents[i] += bitangent;
        }
    }

    for (i, vertex) in vertices.iter_mut().enumerate() {
        let normal = Vec3::from(vertex.normal).normalize_or(Vec3::Y);
        //Gram-Schmidt: make the tangent exactly perpendicular to the normal
        let mut tangent = tangents[i] - normal * normal.dot(tangents[i]);
        if tangent.length_squared() < 1.0e-12 {
            tangent = normal.any_orthonormal_vector();
        }
        let tangent = tangent.normalize();
        let handedness = if normal.cross(tangent).dot(bitangents[i]) < 0.0 { -1.0 } else { 1.0 };
        vertex.tangent = [tangent.x, tangent.y, tangent.z, handedness];
    }
}

/// Whether the tangents hold a terrain's layer weights: every w is 1 (tangents are only
/// filled in by Mesh::new, so other meshes arrive with all zeros) and the weights are 0..1.
fn is_terrain(vertices: &[Vertex]) -> bool {
    !vertices.is_empty()
        && vertices.iter().all(|v| v.tangent[3] == 1.0 && v.tangent[..3].iter().all(|w| (0.0..=1.0).contains(w)))
}

/// What an instanced draw needs for each copy.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Instance {
    pub model: [f32; 16],
    pub color: [f32; 4],
}

pub struct Mesh {
    vao: VertexArray,
    _vbo: Buffer,
    _ebo: Buffer,
    index_count: i32,
    /// The box around every vertex: (min, max).
    bounds: (glam::Vec3, glam::Vec3),
    /// A surface with no thickness, all facing roughly one way: road markings, posters, panes.
    sheet: bool,
}

/// Whether triangles make a sheet: none of them faces far from the way they face on average.
/// Anything with sides or a back (a box, a road with kerbs) isn't one.
fn is_sheet(vertices: &[Vertex], indices: &[u32]) -> bool {
    use glam::Vec3;
    let faces: Vec<Vec3> = indices.chunks_exact(3).filter_map(|t| {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| vertices.get(i as usize).map(|v| Vec3::from(v.position)));
        let (a, b, c) = (a?, b?, c?);
        Some((b - a).cross(c - a))
    }).collect();
    let total: f32 = faces.iter().map(|n| n.length()).sum();
    let facing = faces.iter().copied().sum::<Vec3>().normalize_or_zero();
    //(slivers, whose direction is only rounding, don't count)
    total > 0.0 && facing != Vec3::ZERO
        && faces.iter().filter(|n| n.length() > total * 1e-6).all(|n| n.normalize().dot(facing) > 0.5)
}

impl Mesh {
    pub fn new(vertices: &[Vertex], indices: &[u32]) -> Result<Self, String> {
        let mut vertices = vertices.to_vec();
        //a terrain brings its layer weights in the tangent slot (see model::load_obj)
        let terrain = is_terrain(&vertices);
        if !terrain {
            compute_tangents(&mut vertices, indices);
        }
        let vertices = &vertices[..];
        //(the ground is what other things lie on)
        let sheet = !terrain && is_sheet(vertices, indices);
        let bounds = vertices.iter().fold((glam::Vec3::splat(f32::MAX), glam::Vec3::splat(f32::MIN)), |(lo, hi), v| {
            let p = glam::Vec3::from(v.position);
            (lo.min(p), hi.max(p))
        });
        let bounds = if vertices.is_empty() { (glam::Vec3::ZERO, glam::Vec3::ZERO) } else { bounds };

        let vao = VertexArray::new().ok_or_else(|| "Couldn't make a VAO".to_string())?;
        vao.bind();

        let vbo = Buffer::new().ok_or_else(|| "Couldn't make the vertex buffer".to_string())?;
        vbo.bind(BufferType::Array);
        buffer_data(BufferType::Array, bytemuck::cast_slice(vertices), GL_STATIC_DRAW);

        let ebo = Buffer::new().ok_or_else(|| "Couldn't make the element buffer".to_string())?;
        ebo.bind(BufferType::ElementArray);
        buffer_data(BufferType::ElementArray, bytemuck::cast_slice(indices), GL_STATIC_DRAW);

        let stride = size_of::<Vertex>();
        vertex_attrib(0, 3, stride, std::mem::offset_of!(Vertex, position));  //position
        vertex_attrib(1, 3, stride, std::mem::offset_of!(Vertex, normal));    //normal
        vertex_attrib(2, 2, stride, std::mem::offset_of!(Vertex, tex_coord)); //texture coordinate
        vertex_attrib(3, 4, stride, std::mem::offset_of!(Vertex, tangent));   //tangent + handedness
        unsafe {
            //colour, 0..255 read as 0..1 (locations 4-8 are the instances': see draw_instanced)
            glVertexAttribPointer(9, 4, GL_UNSIGNED_BYTE, GL_TRUE, stride as GLsizei, std::mem::offset_of!(Vertex, color) as *const _);
            glEnableVertexAttribArray(9);
        }

        VertexArray::clear_binding();

        Ok(Self {
            vao,
            _vbo: vbo,
            _ebo: ebo,
            index_count: indices.len().try_into().unwrap(),
            bounds,
            sheet,
        })
    }

    /// Whether it's a surface with no thickness, which may be lying on another: it's drawn a
    /// hair nearer the camera so it wins there, however far away it is.
    pub fn is_sheet(&self) -> bool {
        self.sheet
    }

    /// The box around every vertex, before any transform: (min, max).
    pub fn bounds(&self) -> (glam::Vec3, glam::Vec3) {
        self.bounds
    }

    pub fn is_empty(&self) -> bool {
        self.index_count == 0
    }

    /// Draws `count` copies, each with its own model matrix and colour read from `instances`
    /// (an `Instance` per copy, starting at `first`).
    pub(crate) fn draw_instanced(&self, instances: &Buffer, first: usize, count: usize) {
        self.vao.bind();
        instances.bind(BufferType::Array);
        let stride = size_of::<Instance>() as GLsizei;
        let base = first * size_of::<Instance>();
        unsafe {
            //locations 4-7: the model matrix's columns, 8: the colour; one per copy, not per vertex
            for i in 0..5u32 {
                glEnableVertexAttribArray(4 + i);
                glVertexAttribPointer(4 + i, 4, GL_FLOAT, GL_FALSE, stride, (base + i as usize * 16) as *const _);
                glVertexAttribDivisor(4 + i, 1);
            }
            glDrawElementsInstanced(GL_TRIANGLES, self.index_count, GL_UNSIGNED_INT, 0 as *const _, count as GLsizei);
            //off again, so ordinary draws of this mesh never read the buffer
            for i in 0..5u32 {
                glDisableVertexAttribArray(4 + i);
            }
        }
    }

    pub fn draw(&self) {
        self.vao.bind();
        unsafe { glDrawElements(GL_TRIANGLES, self.index_count, GL_UNSIGNED_INT, 0 as *const _); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_sheets_from_solids() {
        let v = |p: [f32; 3]| Vertex::new(p, [0.0, 1.0, 0.0], [0.0; 2]);
        //a strip of road marking that banks up at one side
        let strip = [v([0.0, 0.0, 0.0]), v([0.0, 0.0, 1.0]), v([1.0, 0.0, 0.0]), v([1.0, 0.0, 1.0]), v([2.0, 0.7, 0.0]), v([2.0, 0.7, 1.0])];
        let faces = [0, 1, 2, 2, 1, 3, 2, 3, 4, 4, 3, 5];
        assert!(is_sheet(&strip, &faces));
        //the same with a side going straight down
        let mut kerb = strip.to_vec();
        kerb.extend([v([2.0, -1.0, 0.0]), v([2.0, -1.0, 1.0])]);
        let mut sides = faces.to_vec();
        sides.extend([4, 5, 6, 6, 5, 7]);
        assert!(!is_sheet(&kerb, &sides));
        let (cube, indices) = crate::Primitive::Cube.geometry();
        assert!(!is_sheet(&cube, &indices));
    }
}
