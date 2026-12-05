use ogl33::*;

pub struct VertexArray(pub GLuint);
impl VertexArray {
    pub fn new() -> Option<Self> {
        let mut vao = 0;
        unsafe {glGenVertexArrays(1, &mut vao);}
        if vao != 0 {
            Some(Self(vao))
        } else {
            None
        }
    }

    pub fn bind(&self) {
        unsafe { glBindVertexArray(self.0);}
    }

    pub fn clear_binding() {
        unsafe { glBindVertexArray(0);}
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferType {
  Array = GL_ARRAY_BUFFER as isize,
  ElementArray = GL_ELEMENT_ARRAY_BUFFER as isize,
}

pub struct Buffer(pub GLuint);
impl Buffer {
    pub fn new() -> Option<Self> {
        let mut vbo = 0;
        unsafe { glGenBuffers(1, &mut vbo);};
        if vbo != 0 {
            Some(Self(vbo))
        } else {
            None
        }
    }

    pub fn bind(&self, bt: BufferType) {
        unsafe {glBindBuffer(bt as GLenum, self.0);}
    }

    pub fn clear_binding(bt: BufferType) {
        unsafe { glBindBuffer(bt as GLenum, 0)}
    }
}


pub fn buffer_data(bt: BufferType, data: &[u8], usage: GLenum) {
    unsafe {
        glBufferData(
            bt as GLenum, 
            data.len().try_into().unwrap(), 
            data.as_ptr().cast(), 
            usage
        );
    }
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
