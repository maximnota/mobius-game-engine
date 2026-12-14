use std::ffi::CStr;

use glam::*;
use ogl33::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderType {
    Vertex = GL_VERTEX_SHADER as isize,
    Fragment = GL_FRAGMENT_SHADER as isize,
}

/// Reads a shader's or program's error log. Both work the same way, just with different GL functions.
fn info_log(
    id: GLuint,
    get_iv: unsafe fn(GLuint, GLenum, *mut GLint),
    get_log: unsafe fn(GLuint, GLsizei, *mut GLsizei, *mut GLchar),
) -> String {
    let mut needed = 0;
    unsafe { get_iv(id, GL_INFO_LOG_LENGTH, &mut needed) };
    let mut log = vec![0u8; needed.max(1) as usize];
    let mut written = 0;
    unsafe { get_log(id, log.len() as GLsizei, &mut written, log.as_mut_ptr().cast()) };
    log.truncate(written.max(0) as usize);
    String::from_utf8_lossy(&log).into_owned()
}

/// One compiled stage (vertex or fragment). Only lives until it's linked into a program.
pub struct Shader(pub GLuint);

impl Shader {
    pub fn from_source(kind: ShaderType, source: &str) -> Result<Self, String> {
        let id = unsafe { glCreateShader(kind as GLenum) };
        if id == 0 {
            return Err("Couldn't allocate new shader".to_string());
        }
        let shader = Self(id);
        //WebGL2 speaks GLSL ES 3.00, which is close to 330 core but needs precisions
        #[cfg(target_os = "emscripten")]
        let source = &source.replacen(
            "#version 330 core",
            "#version 300 es\nprecision highp float;\nprecision highp int;\nprecision highp sampler2DArray;\nprecision highp sampler2DShadow;\nprecision highp sampler2DArrayShadow;\nprecision highp samplerCube;\nprecision highp samplerCubeShadow;",
            1,
        );
        let mut compiled = 0;
        unsafe {
            glShaderSource(id, 1, &source.as_ptr().cast(), &(source.len() as GLint));
            glCompileShader(id);
            glGetShaderiv(id, GL_COMPILE_STATUS, &mut compiled);
        }
        if compiled == GL_TRUE as GLint {
            Ok(shader)
        } else {
            Err(info_log(id, glGetShaderiv, glGetShaderInfoLog))
        }
    }
}

impl Drop for Shader {
    fn drop(&mut self) {
        unsafe { glDeleteShader(self.0) };
    }
}

/// A linked vertex + fragment shader.
/// A linked program, with the uniform locations it's been asked for so far (asking the driver
/// is slow, and every object sets a dozen uniforms every frame).
pub struct ShaderProgram(pub GLuint, std::cell::RefCell<std::collections::HashMap<Vec<u8>, GLint>>);

impl ShaderProgram {
    pub fn from_vert_frag(vert: &str, frag: &str) -> Result<Self, String> {
        let vert = Shader::from_source(ShaderType::Vertex, vert).map_err(|e| format!("Vertex Compile Error: {e}"))?;
        let frag = Shader::from_source(ShaderType::Fragment, frag).map_err(|e| format!("Fragment Compile Error: {e}"))?;
        let id = unsafe { glCreateProgram() };
        if id == 0 {
            return Err("Couldn't allocate a program".to_string());
        }
        let program = Self(id, Default::default());
        let mut linked = 0;
        unsafe {
            glAttachShader(id, vert.0);
            glAttachShader(id, frag.0);
            glLinkProgram(id);
            glGetProgramiv(id, GL_LINK_STATUS, &mut linked);
        }
        //the stages are deleted when `vert` and `frag` drop; the program keeps what it needs
        if linked == GL_TRUE as GLint {
            Ok(program)
        } else {
            Err(format!("Program Link Error: {}", info_log(id, glGetProgramiv, glGetProgramInfoLog)))
        }
    }

    pub fn use_program(&self) {
        unsafe { glUseProgram(self.0) };
    }

    /// Where a uniform lives, or None if the shader doesn't have it (or never uses it).
    pub fn uniform_location(&self, name: &CStr) -> Option<GLint> {
        let key = name.to_bytes();
        if let Some(&location) = self.1.borrow().get(key) {
            return (location != -1).then_some(location);
        }
        let location = unsafe { glGetUniformLocation(self.0, name.as_ptr().cast()) };
        self.1.borrow_mut().insert(key.to_vec(), location);
        (location != -1).then_some(location)
    }

    /// Sets a uniform of the program that's in use. Takes numbers, bools, glam vectors and
    /// matrices, or slices of them for arrays. Names the shader doesn't have are skipped.
    pub fn set(&self, name: &CStr, value: impl Uniform) {
        if let Some(location) = self.uniform_location(name) {
            value.upload(location);
        }
    }
}

impl Drop for ShaderProgram {
    fn drop(&mut self) {
        unsafe { glDeleteProgram(self.0) };
    }
}

/// Anything that can be sent to a shader uniform.
pub trait Uniform {
    fn upload(&self, location: GLint);
}

impl Uniform for i32 {
    fn upload(&self, location: GLint) {
        unsafe { glUniform1i(location, *self) };
    }
}

impl Uniform for bool {
    fn upload(&self, location: GLint) {
        (*self as i32).upload(location);
    }
}

impl Uniform for f32 {
    fn upload(&self, location: GLint) {
        unsafe { glUniform1f(location, *self) };
    }
}

impl Uniform for Vec2 {
    fn upload(&self, location: GLint) {
        std::slice::from_ref(self).upload(location);
    }
}

impl Uniform for Vec3 {
    fn upload(&self, location: GLint) {
        std::slice::from_ref(self).upload(location);
    }
}

impl Uniform for Vec4 {
    fn upload(&self, location: GLint) {
        unsafe { glUniform4fv(location, 1, self.to_array().as_ptr()) };
    }
}

impl Uniform for Mat4 {
    fn upload(&self, location: GLint) {
        std::slice::from_ref(self).upload(location);
    }
}

impl Uniform for [i32] {
    fn upload(&self, location: GLint) {
        unsafe { glUniform1iv(location, self.len() as GLsizei, self.as_ptr()) };
    }
}

impl Uniform for [f32] {
    fn upload(&self, location: GLint) {
        unsafe { glUniform1fv(location, self.len() as GLsizei, self.as_ptr()) };
    }
}

impl Uniform for [Vec2] {
    fn upload(&self, location: GLint) {
        let flat: Vec<f32> = self.iter().flat_map(|v| v.to_array()).collect();
        unsafe { glUniform2fv(location, self.len() as GLsizei, flat.as_ptr()) };
    }
}

impl Uniform for [Vec3] {
    fn upload(&self, location: GLint) {
        let flat: Vec<f32> = self.iter().flat_map(|v| v.to_array()).collect();
        unsafe { glUniform3fv(location, self.len() as GLsizei, flat.as_ptr()) };
    }
}

impl Uniform for [Mat4] {
    fn upload(&self, location: GLint) {
        let flat: Vec<f32> = self.iter().flat_map(|m| m.to_cols_array()).collect();
        unsafe { glUniformMatrix4fv(location, self.len() as GLsizei, GL_FALSE, flat.as_ptr()) };
    }
}

//so `set(name, &values)` works for slices, arrays and Vecs alike
impl<T: Uniform + ?Sized> Uniform for &T {
    fn upload(&self, location: GLint) {
        (**self).upload(location);
    }
}

impl<T> Uniform for Vec<T> where [T]: Uniform {
    fn upload(&self, location: GLint) {
        self.as_slice().upload(location);
    }
}
