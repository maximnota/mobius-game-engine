//! Simple drawing beside the main picture: little scenes into pictures of their own (a pet turning
//! in a shop's window), and outlines round things.
use std::collections::HashMap;

use glam::*;
use ogl33::*;

use super::Engine;
use crate::gl::*;
use crate::render::shaders::{program, FULLSCREEN_VERT, MESH_VERT, OUTLINE_FRAG, PLAIN_FRAG};

use crate::scene::{MeshId, ObjectId, TextureId};

/// One thing in a little scene.
pub struct Piece {
    pub mesh: MeshId,
    pub texture: TextureId,
    pub color: Vec4,
    pub world: Mat4,
    /// World units a picture covers (0: where the mesh says).
    pub uv_tile: f32,
}

/// Where a little scene is seen from, and its light.
pub struct LittleScene {
    pub view: Mat4,
    /// Up and down, in radians.
    pub fov: f32,
    pub ambient: Vec3,
    pub light: Vec3,
    pub light_direction: Vec3,
}

/// An outline round some objects, and a colour over them, for one frame.
pub struct Highlight {
    pub objects: Vec<ObjectId>,
    pub fill: Vec4,
    pub outline: Vec4,
    /// Seen through what's in front.
    pub through: bool,
}

/// What little scenes and outlines are drawn with.
pub(super) struct Plain {
    program: ShaderProgram,
    outline: ShaderProgram,
    triangle: FullscreenTriangle,
    frame: Framebuffer,
    /// What a highlight covers, over the view.
    mask: Option<(Texture, (i32, i32))>,
    /// The depth of the little scene last drawn, and how big it was.
    depth: Option<(Texture, (i32, i32))>,
    /// How big each little scene's picture is: one drawn again at the same size is drawn into.
    sizes: HashMap<usize, (i32, i32)>,
}

impl Plain {
    fn new() -> Result<Self, String> {
        let this = Plain {
            program: program(MESH_VERT, PLAIN_FRAG, "Plain")?,
            outline: program(FULLSCREEN_VERT, OUTLINE_FRAG, "Outline")?,
            triangle: FullscreenTriangle::new(),
            frame: Framebuffer::new(),
            mask: None,
            depth: None,
            sizes: HashMap::new(),
        };
        this.program.use_program();
        this.program.set(c"the_texture", 0);
        this.program.set(c"scene_depth", 1);
        this.program.set(c"instanced", false);
        this.program.set(c"terrain", false);
        this.outline.use_program();
        this.outline.set(c"mask", 0);
        Ok(this)
    }
}

impl Engine {
    /// How many of the screen's dots there are to one of the window's units, each way.
    pub fn pixels_per_point(&self) -> f32 {
        (self.drawable_size.0 as f32 / self.window_size().x.max(1.0)).max(0.1)
    }

    fn plain(&mut self) -> Result<(), String> {
        if self.plain.is_none() {
            self.plain = Some(Plain::new()?);
        }
        Ok(())
    }

    /// Draws a few things into a picture `size` pixels big, clear where there's nothing: into
    /// `into` again if it's given, or a new one.
    pub fn draw_little_scene(&mut self, into: Option<TextureId>, size: (u32, u32), pieces: &[Piece], scene: &LittleScene) -> Result<TextureId, String> {
        self.plain()?;
        let (width, height) = (size.0.clamp(1, 2048) as i32, size.1.clamp(1, 2048) as i32);
        //twice as big, then halved by the filter, so edges are smooth
        let (wide, high) = (width * 2, height * 2);
        let plain = self.plain.as_mut().unwrap();
        if into.is_none_or(|id| plain.sizes.get(&id.0) != Some(&(wide, high))) {
            let picture = Texture::render_target(GL_RGBA8, wide, high, GL_RGBA, GL_UNSIGNED_BYTE, GL_LINEAR);
            match into {
                Some(id) => self.textures[id.0] = picture,
                None => self.textures.push(picture),
            }
        }
        let into = into.unwrap_or(TextureId(self.textures.len() - 1));
        plain.sizes.insert(into.0, (wide, high));
        if plain.depth.as_ref().is_none_or(|(_, size)| *size != (wide, high)) {
            plain.depth = Some((Texture::depth(wide, high), (wide, high)));
        }
        let plain = self.plain.as_ref().unwrap();
        let picture = &self.textures[into.0];
        let Some((depth, _)) = &plain.depth else { return Ok(into) };
        plain.frame.attach(GL_COLOR_ATTACHMENT0, picture);
        plain.frame.attach(GL_DEPTH_ATTACHMENT, depth);
        plain.frame.set_draw_buffers(1);
        //(clear, but of about the colour of what's in it, or edges would have a dark rim)
        let around = pieces.iter().map(|p| p.color.truncate()).sum::<Vec3>() / pieces.len().max(1) as f32;
        let shader = &plain.program;
        shader.use_program();
        shader.set(c"mask", false);
        shader.set(c"view", scene.view);
        let (near, far) = (0.1, 2000.0);
        shader.set(c"projection", glam::camera::rh::proj::opengl::perspective(scene.fov.clamp(0.02, 3.0), wide as f32 / high as f32, near, far));
        shader.set(c"ambient", scene.ambient);
        shader.set(c"light", scene.light);
        shader.set(c"light_direction", scene.light_direction.normalize_or(Vec3::NEG_Y));
        let eye = scene.view.inverse().w_axis.truncate();
        let mut see_through: Vec<&Piece> = pieces.iter().filter(|p| p.color.w < 1.0).collect();
        see_through.sort_by(|a, b| b.world.w_axis.truncate().distance(eye).total_cmp(&a.world.w_axis.truncate().distance(eye)));
        unsafe {
            glViewport(0, 0, wide, high);
            glClearColor(around.x, around.y, around.z, 0.0);
            glEnable(GL_DEPTH_TEST);
            glDepthMask(GL_TRUE);
            glDepthFunc(GL_LESS);
            glDisable(GL_CULL_FACE);
            glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
            glEnable(GL_BLEND);
            glBlendFuncSeparate(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA, GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
        }
        for piece in pieces.iter().filter(|p| p.color.w >= 1.0).chain(see_through) {
            shader.set(c"model", piece.world);
            shader.set(c"color", piece.color);
            shader.set(c"uv_tile", piece.uv_tile);
            self.textures[piece.texture.0].bind_to(0);
            self.meshes[piece.mesh.0].draw();
        }
        unsafe { glDisable(GL_BLEND) };
        picture.generate_mipmaps();
        picture.set_filter(GL_LINEAR_MIPMAP_LINEAR, GL_LINEAR);
        Framebuffer::bind_default();
        Ok(into)
    }

    /// Outlines things in this frame's picture.
    pub fn highlight(&mut self, highlight: Highlight) {
        self.highlights.push(highlight);
    }

    /// What's outlined this frame, with what that takes ready.
    pub(super) fn take_highlights(&mut self, (_, _, width, height): (i32, i32, i32, i32)) -> Vec<Highlight> {
        let highlights = std::mem::take(&mut self.highlights);
        if highlights.is_empty() || self.plain().is_err() {
            return Vec::new();
        }
        let plain = self.plain.as_mut().unwrap();
        if plain.mask.as_ref().is_none_or(|(_, size)| *size != (width, height)) {
            let mask = Texture::render_target(GL_R8, width, height, GL_RED, GL_UNSIGNED_BYTE, GL_LINEAR);
            plain.mask = Some((mask, (width, height)));
        }
        highlights
    }

    /// Draws outlines over the finished picture.
    pub(super) fn draw_highlights(&self, highlights: &[Highlight], view_projection: Mat4, region: (i32, i32, i32, i32)) {
        let Some(plain) = self.plain.as_ref().filter(|_| !highlights.is_empty()) else { return };
        let Some((mask, _)) = &plain.mask else { return };
        let (left, bottom, width, height) = region;
        let depth = self.renderer.scene.as_ref().and_then(|s| s.depth.as_ref());
        let size = Vec2::new(width as f32, height as f32);
        let thick = (self.pixels_per_point() * 2.5).max(1.0);
        unsafe {
            glDisable(GL_DEPTH_TEST);
            glDisable(GL_CULL_FACE);
            glEnable(GL_SCISSOR_TEST);
        }
        for highlight in highlights {
            let objects = || highlight.objects.iter().map(|id| &self.objects[id.0]).filter(|o| o.visible && o.has_mesh());
            //only the part of the picture it's in is looked at
            let (mut low, mut high) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
            for object in objects() {
                let (a, b) = object.mesh().bounds();
                let m = view_projection * object.transform.to_mat4();
                for i in 0..8 {
                    let corner = Vec3::new(if i & 1 == 0 { a.x } else { b.x }, if i & 2 == 0 { a.y } else { b.y }, if i & 4 == 0 { a.z } else { b.z });
                    let p = m * corner.extend(1.0);
                    let at = if p.w > 0.01 { (p.xy() / p.w).clamp(Vec2::NEG_ONE, Vec2::ONE) } else { p.xy().signum() };
                    (low, high) = (low.min(at), high.max(at));
                }
            }
            let low = ((low * 0.5 + 0.5) * size - thick - 1.0).max(Vec2::ZERO).as_ivec2();
            let high = ((high * 0.5 + 0.5) * size + thick + 2.0).min(size).as_ivec2();
            if high.x <= low.x || high.y <= low.y {
                continue;
            }
            plain.frame.attach(GL_COLOR_ATTACHMENT0, mask);
            plain.frame.set_draw_buffers(1);
            let shader = &plain.program;
            shader.use_program();
            shader.set(c"mask", true);
            shader.set(c"behind_hidden", !highlight.through && depth.is_some());
            shader.set(c"size", size);
            shader.set(c"view", Mat4::IDENTITY);
            shader.set(c"projection", view_projection);
            shader.set(c"uv_tile", 0.0);
            if let Some(depth) = depth {
                depth.bind_to(1);
            }
            unsafe {
                glFramebufferTexture2D(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, GL_TEXTURE_2D, 0, 0);
                glViewport(0, 0, width, height);
                glScissor(low.x, low.y, high.x - low.x, high.y - low.y);
                glClearColor(0.0, 0.0, 0.0, 0.0);
                glClear(GL_COLOR_BUFFER_BIT);
            }
            for object in objects() {
                object.draw(shader, &self.textures[0]);
            }
            Framebuffer::bind_default();
            let shader = &plain.outline;
            shader.use_program();
            shader.set(c"pixel", Vec2::ONE / size);
            shader.set(c"width", thick);
            shader.set(c"fill", highlight.fill);
            shader.set(c"outline", highlight.outline);
            mask.bind_to(0);
            unsafe {
                glViewport(left, bottom, width, height);
                glScissor(left + low.x, bottom + low.y, high.x - low.x, high.y - low.y);
                glEnable(GL_BLEND);
                glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
            }
            plain.triangle.draw();
            unsafe { glDisable(GL_BLEND) };
        }
        unsafe {
            glDisable(GL_SCISSOR_TEST);
            glEnable(GL_DEPTH_TEST);
            glViewport(0, 0, self.drawable_size.0, self.drawable_size.1);
        }
    }
}
