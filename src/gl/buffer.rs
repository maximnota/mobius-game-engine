use ogl33::*;

/// Remembers which buffers feed which vertex attributes.
pub struct VertexArray(pub GLuint);

impl VertexArray {
    pub fn new() -> Option<Self> {
        let mut vao = 0;
        unsafe { glGenVertexArrays(1, &mut vao) };
        (vao != 0).then_some(Self(vao))
    }

    pub fn bind(&self) {
        unsafe { glBindVertexArray(self.0) };
    }

    pub fn clear_binding() {
        unsafe { glBindVertexArray(0) };
    }
}

impl Drop for VertexArray {
    fn drop(&mut self) {
        unsafe { glDeleteVertexArrays(1, &self.0) };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferType {
    Array = GL_ARRAY_BUFFER as isize,
    ElementArray = GL_ELEMENT_ARRAY_BUFFER as isize,
}

/// A block of GPU memory: vertices (Array) or indices (ElementArray).
pub struct Buffer(pub GLuint);

impl Buffer {
    pub fn new() -> Option<Self> {
        let mut vbo = 0;
        unsafe { glGenBuffers(1, &mut vbo) };
        (vbo != 0).then_some(Self(vbo))
    }

    pub fn bind(&self, kind: BufferType) {
        unsafe { glBindBuffer(kind as GLenum, self.0) };
    }

    pub fn clear_binding(kind: BufferType) {
        unsafe { glBindBuffer(kind as GLenum, 0) };
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe { glDeleteBuffers(1, &self.0) };
    }
}

/// Copies `data` into the buffer bound to `kind`.
pub fn buffer_data(kind: BufferType, data: &[u8], usage: GLenum) {
    unsafe { glBufferData(kind as GLenum, data.len() as GLsizeiptr, data.as_ptr().cast(), usage) };
}

///Describe one f32 attribute of the vertices in the currently bound Array buffer, and turn it on.
///The currently bound VAO remembers it. stride and offset are in bytes.
pub fn vertex_attrib(index: GLuint, count: GLint, stride: usize, offset: usize) {
    unsafe {
        glVertexAttribPointer(
            index,                      //matches "location = index" in the shader
            count,                      //number of values per vertex
            GL_FLOAT,                   //type of each value (f32)
            GL_FALSE,                   //don't normalize (only matters for integer data)
            stride.try_into().unwrap(), //bytes from one vertex to the next
            offset as *const _,         //where the attribute starts within the vertex
        );
        //Attributes are off by default, so without this the shader wouldn't read from the buffer.
        glEnableVertexAttribArray(index);
    }
}
