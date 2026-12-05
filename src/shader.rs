use ogl33::*;

use glam::*;

use std::ffi::CStr;

pub enum ShaderType {
    Vertex = GL_VERTEX_SHADER as isize,
    Fragment = GL_FRAGMENT_SHADER as isize,
}

pub struct Shader(pub GLuint);
impl Shader {
    pub fn new(st: ShaderType) -> Option<Self> {
        let shader = unsafe { glCreateShader(st as GLenum)};
        if shader != 0{
            Some(Self(shader))
        } else {
            None
        }
    }

    pub fn set_source(&self, src:&str) {
        unsafe {
            glShaderSource(
                self.0, 
                1, 
                &(src.as_bytes().as_ptr().cast()), 
                &(src.len().try_into().unwrap())
            );
        }
    }

    pub fn compile(&self) {
        unsafe { glCompileShader(self.0); }
    }

    pub fn compilation_success(&self) -> bool {
        let mut compiled = 0;
        unsafe { glGetShaderiv(self.0, GL_COMPILE_STATUS, &mut compiled); }
        compiled == i32::from(GL_TRUE)
    }

    pub fn info_log(&self) -> String {
        let mut needed_len = 0;
        unsafe { glGetShaderiv(self.0, GL_INFO_LOG_LENGTH, &mut needed_len) }
        let mut v: Vec<u8> = Vec::with_capacity(needed_len.try_into().unwrap());
        let mut len_written = 0_i32;
        unsafe {
            glGetShaderInfoLog(
                self.0, 
                v.capacity().try_into().unwrap(), 
                &mut len_written, 
                v.as_mut_ptr().cast()
            );
            v.set_len(len_written.try_into().unwrap());
        }
        String::from_utf8_lossy(&v).into_owned()
    }

    pub fn delete(self) {
        unsafe { glDeleteShader(self.0);};
    }

    pub fn from_source(st: ShaderType, source: &str) -> Result<Self, String> {
        let id = Self::new(st)
            .ok_or_else(|| "Couldn't allocate new shader".to_string())?;

        id.set_source(source);
        id.compile();

        if id.compilation_success() {
            Ok(id)
        } else {
            let out = id.info_log();
            id.delete();
            Err(out)
        }
    }
}

pub struct ShaderProgram(pub GLuint);
impl ShaderProgram {
    pub fn new() -> Option<Self> {
        let prog = unsafe { glCreateProgram() };
        if prog != 0 {
            Some(Self(prog))
        } else {
            None
        }
    }

    pub fn attach_shader(&self, shader:&Shader) {
        unsafe {
            glAttachShader(self.0, shader.0);
        }
    }

    pub fn link_program(&self) {
        unsafe { glLinkProgram(self.0);};
    }

    pub fn link_success(&self) -> bool {
        let mut success = 0;
        unsafe { glGetProgramiv(
            self.0, 
            GL_LINK_STATUS, 
            &mut success
        );};
        success == i32::from(GL_TRUE)
    }

    pub fn use_program(&self) {
        unsafe { glUseProgram(self.0) };
    }


    ///Get the uniform variable location for changing the variable throughout the runtime.
    pub fn uniform_location(&self, name:&std::ffi::CStr) -> Option<GLint> {
        let location = unsafe {
            glGetUniformLocation(
                self.0, 
                name.as_ptr().cast()
            )
        };
        if location != -1 { Some(location) } else {None}
    }

    ///Set Mat4 uniform
    pub fn set_mat4(&self, name: &'static CStr, val: Mat4) {
        if let Some(uniform_location) = self.uniform_location(name) {
            unsafe {glUniformMatrix4fv(uniform_location, 1, GL_FALSE, val.to_cols_array().as_ptr());}
        }
    }

    ///Set Vec4 uniform
    pub fn set_vec4(&self, name: &'static CStr, val: Vec4) {
        if let Some(uniform_location) = self.uniform_location(name) {
            unsafe {glUniform4fv(uniform_location, 1, val.to_array().as_ptr());}
        }
    }

    pub fn set_i32(&self, name: &'static CStr, val: i32) {
        if let Some(uniform_location) = self.uniform_location(name) {
            unsafe { glUniform1i(uniform_location, val); }
        }
    }

    pub fn set_vec3_array(&self, name: &'static CStr, values: &[Vec3]) {
        if let Some(uniform_location) = self.uniform_location(name) {
            let flat: Vec<f32> = values.iter().flat_map(|value| value.to_array()).collect();
            unsafe { glUniform3fv(uniform_location, values.len() as GLsizei, flat.as_ptr()); }
        }
    }

    pub fn set_vec2_array(&self, name: &'static CStr, values: &[Vec2]) {
        if let Some(uniform_location) = self.uniform_location(name) {
            let flat: Vec<f32> = values.iter().flat_map(|value| value.to_array()).collect();
            unsafe { glUniform2fv(uniform_location, values.len() as GLsizei, flat.as_ptr()); }
        }
    }

    pub fn set_i32_array(&self, name: &'static CStr, values: &[i32]) {
        if let Some(uniform_location) = self.uniform_location(name) {
            unsafe { glUniform1iv(uniform_location, values.len() as GLsizei, values.as_ptr()); }
        }
    }

    pub fn set_vec2(&self, name: &'static CStr, val: Vec2) {
        if let Some(uniform_location) = self.uniform_location(name) {
            unsafe { glUniform2f(uniform_location, val.x, val.y); }
        }
    }

    pub fn set_mat4_array(&self, name: &'static CStr, values: &[Mat4]) {
        if let Some(uniform_location) = self.uniform_location(name) {
            let flat: Vec<f32> = values.iter().flat_map(|value| value.to_cols_array()).collect();
            unsafe { glUniformMatrix4fv(uniform_location, values.len() as GLsizei, GL_FALSE, flat.as_ptr()); }
        }
    }

    pub fn set_f32_array(&self, name: &'static CStr, values: &[f32]) {
        if let Some(uniform_location) = self.uniform_location(name) {
            unsafe { glUniform1fv(uniform_location, values.len() as GLsizei, values.as_ptr()); }
        }
    }

    pub fn set_f32(&self, name: &'static CStr, val: f32) {
        if let Some(uniform_location) = self.uniform_location(name) {
            unsafe { glUniform1f(uniform_location, val); }
        }
    }

    ///Set Vec3 uniform
    pub fn set_vec3(&self, name: &'static CStr, val: Vec3) {
        if let Some(uniform_location) = self.uniform_location(name) {
            unsafe {glUniform3fv(uniform_location, 1, val.to_array().as_ptr());}
        }

    }

    pub fn info_log(&self) -> String {
        let mut needed_len = 0;
        unsafe { glGetProgramiv(
            self.0, 
            GL_INFO_LOG_LENGTH, 
            &mut needed_len
        );};

        let mut v: Vec<u8> = Vec::with_capacity(needed_len.try_into().unwrap());
        let mut len_written = 0_i32;

        unsafe {
            glGetProgramInfoLog(
                self.0, 
                v.capacity().try_into().unwrap(), 
                &mut len_written, 
                v.as_mut_ptr().cast()
            );
            v.set_len(len_written.try_into().unwrap());
        };

        String::from_utf8_lossy(&v).into_owned()
    }

    pub fn delete(self) {
        unsafe { glDeleteProgram(self.0);}
    }

    pub fn from_vert_frag(vert: &str, frag: &str) -> Result<Self, String> {
        let p = Self::new()
            .ok_or_else(|| "Couldn't allocate a program".to_string())?;
        let v = Shader::from_source(ShaderType::Vertex, vert)
            .map_err(|e| format!("Vertex Compile Error: {}", e))?;
        let f = Shader::from_source(ShaderType::Fragment, frag)
            .map_err(|e| format!("Fragment Compile Error: {}", e))?;

        p.attach_shader(&v);
        p.attach_shader(&f);

        p.link_program();

        v.delete();
        f.delete();

        if p.link_success() {
            Ok(p)
        } else{
            let out = format!("Program Link Error: {}", p.info_log());
            p.delete();
            Err(out)
        }
    }
}
