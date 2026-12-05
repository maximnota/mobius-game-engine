//! Small owned wrappers for the GPU objects the renderer makes itself:
//! textures it renders into, framebuffers, and the empty VAO used to draw a fullscreen triangle.
//! They delete themselves when dropped (the Engine drops them before the GL context).
use ogl33::*;

pub struct GlTexture {
    pub id: GLuint,
    pub target: GLenum,
}

impl GlTexture {
    pub fn new(target: GLenum) -> Self {
        let mut id = 0;
        unsafe {
            glGenTextures(1, &mut id);
            glBindTexture(target, id);
        }
        Self { id, target }
    }

    /// An empty 2D texture to render into. `internal` is e.g. GL_RGBA16F or GL_DEPTH_COMPONENT24.
    pub fn new_2d(internal: GLenum, width: i32, height: i32, format: GLenum, kind: GLenum, filter: GLenum) -> Self {
        let texture = Self::new(GL_TEXTURE_2D);
        unsafe {
            glTexImage2D(GL_TEXTURE_2D, 0, internal as GLint, width, height, 0, format, kind, std::ptr::null());
        }
        texture.set_filter(filter, filter);
        texture.set_wrap(GL_CLAMP_TO_EDGE);
        texture
    }

    /// A 2D texture filled with `data` (tightly packed floats).
    pub fn new_2d_f32(internal: GLenum, width: i32, height: i32, format: GLenum, data: &[f32], filter: GLenum) -> Self {
        let texture = Self::new(GL_TEXTURE_2D);
        unsafe {
            glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
            glTexImage2D(GL_TEXTURE_2D, 0, internal as GLint, width, height, 0, format, GL_FLOAT, data.as_ptr().cast());
            glPixelStorei(GL_UNPACK_ALIGNMENT, 4);
        }
        texture.set_filter(filter, filter);
        texture.set_wrap(GL_CLAMP_TO_EDGE);
        texture
    }

    /// An empty cubemap with six square faces.
    pub fn new_cube(internal: GLenum, size: i32, format: GLenum, kind: GLenum) -> Self {
        let texture = Self::new(GL_TEXTURE_CUBE_MAP);
        unsafe {
            for face in 0..6 {
                glTexImage2D(GL_TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, internal as GLint, size, size, 0, format, kind, std::ptr::null());
            }
            glTexParameteri(GL_TEXTURE_CUBE_MAP, GL_TEXTURE_WRAP_R, GL_CLAMP_TO_EDGE as GLint);
        }
        texture.set_filter(GL_LINEAR, GL_LINEAR);
        texture.set_wrap(GL_CLAMP_TO_EDGE);
        texture
    }

    /// An empty stack of 2D layers (used for all the directional/spot shadow maps at once).
    pub fn new_2d_array(internal: GLenum, size: i32, layers: i32, format: GLenum, kind: GLenum) -> Self {
        let texture = Self::new(GL_TEXTURE_2D_ARRAY);
        unsafe {
            glTexImage3D(GL_TEXTURE_2D_ARRAY, 0, internal as GLint, size, size, layers, 0, format, kind, std::ptr::null());
        }
        texture.set_filter(GL_NEAREST, GL_NEAREST);
        texture.set_wrap(GL_CLAMP_TO_EDGE);
        texture
    }

    pub fn bind(&self) {
        unsafe { glBindTexture(self.target, self.id); }
    }

    pub fn bind_to(&self, unit: u32) {
        unsafe {
            glActiveTexture(GL_TEXTURE0 + unit);
            glBindTexture(self.target, self.id);
        }
    }

    pub fn set_filter(&self, min: GLenum, mag: GLenum) {
        self.bind();
        unsafe {
            glTexParameteri(self.target, GL_TEXTURE_MIN_FILTER, min as GLint);
            glTexParameteri(self.target, GL_TEXTURE_MAG_FILTER, mag as GLint);
        }
    }

    pub fn set_wrap(&self, wrap: GLenum) {
        self.bind();
        unsafe {
            glTexParameteri(self.target, GL_TEXTURE_WRAP_S, wrap as GLint);
            glTexParameteri(self.target, GL_TEXTURE_WRAP_T, wrap as GLint);
        }
    }

    /// Makes a depth texture work with shadow samplers: sampling compares against a reference depth
    /// and returns how much passed, blended across neighbouring texels with linear filtering.
    pub fn set_shadow_compare(&self) {
        self.bind();
        unsafe {
            glTexParameteri(self.target, GL_TEXTURE_COMPARE_MODE, GL_COMPARE_REF_TO_TEXTURE as GLint);
            glTexParameteri(self.target, GL_TEXTURE_COMPARE_FUNC, GL_LEQUAL as GLint);
        }
    }

    pub fn generate_mipmaps(&self) {
        self.bind();
        unsafe { glGenerateMipmap(self.target); }
    }
}

impl Drop for GlTexture {
    fn drop(&mut self) {
        unsafe { glDeleteTextures(1, &self.id); }
    }
}

pub struct Framebuffer(pub GLuint);

impl Framebuffer {
    pub fn new() -> Self {
        let mut id = 0;
        unsafe { glGenFramebuffers(1, &mut id); }
        Self(id)
    }

    pub fn bind(&self) {
        unsafe { glBindFramebuffer(GL_FRAMEBUFFER, self.0); }
    }

    pub fn bind_default() {
        unsafe { glBindFramebuffer(GL_FRAMEBUFFER, 0); }
    }

    pub fn attach(&self, attachment: GLenum, texture: &GlTexture) {
        self.bind();
        unsafe { glFramebufferTexture2D(GL_FRAMEBUFFER, attachment, GL_TEXTURE_2D, texture.id, 0); }
    }

    /// Which color attachments the fragment shader's outputs go to, in order of `location`.
    pub fn set_draw_buffers(&self, count: u32) {
        self.bind();
        let buffers: Vec<GLenum> = (0..count).map(|i| GL_COLOR_ATTACHMENT0 + i).collect();
        unsafe {
            if count == 0 {
                glDrawBuffer(GL_NONE);
                glReadBuffer(GL_NONE);
            } else {
                glDrawBuffers(count as GLsizei, buffers.as_ptr());
            }
        }
    }

    pub fn check(&self, name: &str) -> Result<(), String> {
        self.bind();
        let status = unsafe { glCheckFramebufferStatus(GL_FRAMEBUFFER) };
        Self::bind_default(); //leave the window bound, so nothing else draws in here by accident
        if status == GL_FRAMEBUFFER_COMPLETE {
            Ok(())
        } else {
            Err(format!("The {name} framebuffer isn't complete (status {status:#x})"))
        }
    }
}

impl Drop for Framebuffer {
    fn drop(&mut self) {
        unsafe { glDeleteFramebuffers(1, &self.0); }
    }
}

/// Draws one triangle that covers the whole screen. The vertex shader makes the corners
/// from gl_VertexID, so there's no vertex buffer, but core profile still wants a VAO bound.
pub struct FullscreenTriangle(GLuint);

impl FullscreenTriangle {
    pub fn new() -> Self {
        let mut vao = 0;
        unsafe { glGenVertexArrays(1, &mut vao); }
        Self(vao)
    }

    pub fn draw(&self) {
        unsafe {
            glBindVertexArray(self.0);
            glDrawArrays(GL_TRIANGLES, 0, 3);
        }
    }
}

impl Drop for FullscreenTriangle {
    fn drop(&mut self) {
        unsafe { glDeleteVertexArrays(1, &self.0); }
    }
}
