use ogl33::*;

use super::buffer::*;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tex_coord: [f32; 2],
    /// xyz points along +u of the texture on the surface, w is +1 or -1 for mirrored UVs
    /// (bitangent = cross(normal, tangent) * w). Mesh::new fills this in, for normal mapping.
    pub tangent: [f32; 4],
}

impl Vertex {
    pub const fn new(position: [f32; 3], normal: [f32; 3], tex_coord: [f32; 2]) -> Self {
        Self { position, normal, tex_coord, tangent: [0.0; 4] }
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

pub struct Mesh {
    vao: VertexArray,
    _vbo: Buffer,
    _ebo: Buffer,
    index_count: i32,
}

impl Mesh {
    pub fn new(vertices: &[Vertex], indices: &[u32]) -> Result<Self, String> {
        let mut vertices = vertices.to_vec();
        compute_tangents(&mut vertices, indices);
        let vertices = &vertices[..];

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

        VertexArray::clear_binding();

        Ok(Self {
            vao,
            _vbo: vbo,
            _ebo: ebo,
            index_count: indices.len().try_into().unwrap(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.index_count == 0
    }

    pub fn draw(&self) {
        self.vao.bind();
        unsafe { glDrawElements(GL_TRIANGLES, self.index_count, GL_UNSIGNED_INT, 0 as *const _); }
    }
}
