use ogl33::*;

use super::Texture;

/// Something to draw into other than the window: textures attached as colour and depth.
pub struct Framebuffer(pub GLuint);

impl Framebuffer {
    pub fn new() -> Self {
        let mut id = 0;
        unsafe { glGenFramebuffers(1, &mut id) };
        Self(id)
    }

    pub fn bind(&self) {
        unsafe { glBindFramebuffer(GL_FRAMEBUFFER, self.0) };
    }

    /// Back to drawing into the window.
    pub fn bind_default() {
        unsafe { glBindFramebuffer(GL_FRAMEBUFFER, 0) };
    }

    pub fn attach(&self, attachment: GLenum, texture: &Texture) {
        self.bind();
        unsafe { glFramebufferTexture2D(GL_FRAMEBUFFER, attachment, GL_TEXTURE_2D, texture.id, 0) };
    }

    /// Which color attachments the fragment shader's outputs go to, in order of `location`.
    pub fn set_draw_buffers(&self, count: u32) {
        self.bind();
        let buffers: Vec<GLenum> = (0..count).map(|i| GL_COLOR_ATTACHMENT0 + i).collect();
        unsafe {
            if count == 0 {
                //WebGL2 only has the plural glDrawBuffers
                glDrawBuffers(1, &GL_NONE);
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
        unsafe { glDeleteFramebuffers(1, &self.0) };
    }
}

/// Draws one triangle that covers the whole screen. The vertex shader makes the corners
/// from gl_VertexID, so there's no vertex buffer, but core profile still wants a VAO bound.
pub struct FullscreenTriangle(super::VertexArray);

impl FullscreenTriangle {
    pub fn new() -> Self {
        Self(super::VertexArray::new().expect("Couldn't make a VAO"))
    }

    pub fn draw(&self) {
        self.0.bind();
        unsafe { glDrawArrays(GL_TRIANGLES, 0, 3) };
    }
}
