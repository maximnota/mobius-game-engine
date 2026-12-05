//! The renderer (LearnOpenGL: Advanced Lighting, PBR): its own shader passes and the textures
//! they draw into. Engine::draw (engine/draw.rs) decides which passes run each frame.
//!
//! - settings.rs: the switches (RenderSettings)
//! - shaders.rs: every shader's source and texture units
//! - targets.rs: offscreen framebuffers
//! - uniforms.rs: per-frame camera/light/shadow uniforms
//! - shadows.rs, environment.rs: shadow maps and image based lighting
//! - profiler.rs: GPU timings
pub(crate) mod environment;
pub(crate) mod profiler;
mod settings;
pub(crate) mod shaders;
pub(crate) mod shadows;
mod targets;
pub(crate) mod uniforms;

use glam::*;
use ogl33::*;

use crate::gl::*;
use environment::Environment;
use shaders::*;
use shadows::{Shadows, MAX_POINT_SHADOWS};
use targets::*;

pub use environment::Sky;
pub use settings::{RenderSettings, ToneMapping};

/// A 1x1 depth texture at the far plane, set up for a shadow sampler (compares always pass = lit).
fn blank_shadow(target: GLenum) -> Texture {
    let texture = Texture::single_pixel(target, GL_DEPTH_COMPONENT24, GL_DEPTH_COMPONENT, GL_FLOAT, &1.0f32.to_ne_bytes());
    texture.set_shadow_compare();
    texture
}

pub(crate) struct Renderer {
    pub gbuffer_program: ShaderProgram,
    pub deferred_program: ShaderProgram,
    pub prepass_program: ShaderProgram,
    bright_program: ShaderProgram,
    blur_program: ShaderProgram,
    composite_program: ShaderProgram,
    ssao_program: ShaderProgram,
    ssao_blur_program: ShaderProgram,
    fullscreen: FullscreenTriangle,

    /// The lit scene in HDR, before bloom and tone mapping. Always used: on macOS, OpenGL draws
    /// into the window's own framebuffer about 3x slower per pixel than into a texture (measured
    /// with render.gpu_timings), so the copy at the end pays for itself.
    pub scene: Option<RenderTarget>,
    pub gbuffer: Option<RenderTarget>,
    /// Forward + SSAO: normals drawn in the depth prepass. Shares the scene's depth texture,
    /// so the prepass fills the depth the lit pass tests against.
    pub prepass: Option<RenderTarget>,
    /// Raw occlusion, then blurred.
    ssao: Option<[RenderTarget; 2]>,
    bloom: Option<[RenderTarget; 2]>,

    ssao_kernel: Vec<Vec3>,
    ssao_noise: Texture,

    //bound in place of textures that don't exist, so no sampler ever reads an empty unit
    blank_2d: Texture,
    blank_cube: Texture,
    blank_shadow_array: Texture,
    blank_shadow_cube: Texture,

    pub shadows: Shadows,
    pub environment: Option<Environment>,
}

impl Renderer {
    pub fn new() -> Result<Self, String> {
        let gbuffer_program = program(MESH_VERT, &glue(&[LIT_COMMON, LIT_SURFACE, LIT_GBUFFER]), "G-buffer")?;
        assign_units(&gbuffer_program, &LIGHTING_UNITS);
        let deferred_program = program(FULLSCREEN_VERT, &glue(&[LIT_COMMON, LIT_LIGHTING, LIT_DEFERRED]), "Deferred lighting")?;
        assign_units(&deferred_program, &LIGHTING_UNITS[FIRST_SCENE_UNIT..]);
        assign_units(&deferred_program, &GBUFFER_UNITS);
        let prepass_program = program(MESH_VERT, &glue(&[LIT_PREPASS]), "Prepass")?;
        assign_units(&prepass_program, &[(c"the_texture", 0)]);

        let bright_program = program(FULLSCREEN_VERT, BRIGHT_FRAG, "Bloom bright pass")?;
        assign_units(&bright_program, &[(c"scene", 0)]);
        let blur_program = program(FULLSCREEN_VERT, BLUR_FRAG, "Blur")?;
        assign_units(&blur_program, &[(c"image", 0)]);
        let composite_program = program(FULLSCREEN_VERT, COMPOSITE_FRAG, "Composite")?;
        assign_units(&composite_program, &[(c"scene", 0), (c"bloom", 1)]);
        let ssao_program = program(FULLSCREEN_VERT, SSAO_FRAG, "SSAO")?;
        assign_units(&ssao_program, &[(c"depth_map", 0), (c"normal_map", 1), (c"noise", 2)]);
        let ssao_blur_program = program(FULLSCREEN_VERT, SSAO_BLUR_FRAG, "SSAO blur")?;

        //LearnOpenGL: SSAO. Sample points in a hemisphere, packed closer to the middle.
        let ssao_kernel = (0..64)
            .map(|i| {
                let sample = Vec3::new(fastrand::f32() * 2.0 - 1.0, fastrand::f32() * 2.0 - 1.0, fastrand::f32())
                    .normalize_or(Vec3::Z) * fastrand::f32();
                let scale = i as f32 / 64.0;
                sample * (0.1 + 0.9 * scale * scale)
            })
            .collect();
        //random rotations around the normal, tiled over the screen
        let noise: Vec<f32> = (0..16)
            .flat_map(|_| [fastrand::f32() * 2.0 - 1.0, fastrand::f32() * 2.0 - 1.0, 0.0])
            .collect();
        let ssao_noise = Texture::new_2d(GL_RGB16F, 4, 4, GL_RGB, GL_FLOAT, Some(bytemuck::cast_slice(&noise)));
        ssao_noise.set_filter(GL_NEAREST, GL_NEAREST);
        ssao_noise.set_wrap(GL_REPEAT);

        Ok(Self {
            gbuffer_program,
            deferred_program,
            prepass_program,
            bright_program,
            blur_program,
            composite_program,
            ssao_program,
            ssao_blur_program,
            fullscreen: FullscreenTriangle::new(),
            scene: None,
            gbuffer: None,
            prepass: None,
            ssao: None,
            bloom: None,
            ssao_kernel,
            ssao_noise,
            blank_2d: Texture::white(),
            blank_cube: Texture::single_pixel(GL_TEXTURE_CUBE_MAP, GL_RGBA8, GL_RGBA, GL_UNSIGNED_BYTE, &[255; 4]),
            blank_shadow_array: blank_shadow(GL_TEXTURE_2D_ARRAY),
            blank_shadow_cube: blank_shadow(GL_TEXTURE_CUBE_MAP),
            shadows: Shadows::new()?,
            environment: None,
        })
    }

    /// Makes the targets this frame's settings need (at the window's size) and frees the rest.
    pub fn prepare_targets(&mut self, settings: &RenderSettings, width: i32, height: i32) -> Result<(), String> {
        let size = (width.max(1), height.max(1));
        let half = ((size.0 / 2).max(1), (size.1 / 2).max(1));
        let quarter = ((size.0 / 4).max(1), (size.1 / 4).max(1));
        let one = |t: &RenderTarget| t.size;
        let pair = |t: &[RenderTarget; 2]| t[0].size;
        ensure(&mut self.scene, true, size, one, || RenderTarget::new("HDR", size, &[SCENE], Depth::Own))?;
        ensure(&mut self.gbuffer, settings.deferred, size, one, || RenderTarget::new("G-buffer", size, &GBUFFER, Depth::Own))?;
        //SSAO and bloom are blurry anyway, so they run at lower resolution
        ensure(&mut self.ssao, settings.ssao, half, pair, || RenderTarget::pair("SSAO", half, OCCLUSION, OCCLUSION_BLURRED))?;
        ensure(&mut self.bloom, settings.bloom, quarter, pair, || RenderTarget::pair("bloom", quarter, BLOOM, BLOOM))?;

        //the prepass target borrows the scene's depth texture, so remake it if that changed too
        match (&self.scene, settings.ssao && !settings.deferred) {
            (Some(scene), true) => {
                let scene_depth = scene.depth.as_ref().expect("the scene target has its own depth");
                if self.prepass.as_ref().is_none_or(|p| p.size != size || p.depth_id != scene_depth.id) {
                    self.prepass = None;
                    self.prepass = Some(RenderTarget::new("prepass", size, &[NORMALS], Depth::Shared(scene_depth))?);
                }
            }
            _ => self.prepass = None,
        }
        Ok(())
    }

    /// The depth and normal textures SSAO reads: the G-buffer's when deferred, else the prepass's.
    fn ssao_inputs(&self) -> Option<(&Texture, &Texture)> {
        if let Some(gbuffer) = &self.gbuffer {
            return Some((gbuffer.depth.as_ref()?, gbuffer.color()));
        }
        match (&self.scene, &self.prepass) {
            (Some(scene), Some(prepass)) => Some((scene.depth.as_ref()?, prepass.color())),
            _ => None,
        }
    }

    /// Binds shadow maps, environment maps and SSAO to units 8-15, or blank textures where
    /// there's nothing, so no sampler ever reads an empty unit.
    pub fn bind_lighting_textures(&self, use_ssao: bool) {
        self.shadows.maps.as_ref().unwrap_or(&self.blank_shadow_array).bind_to(8);
        for slot in 0..MAX_POINT_SHADOWS {
            self.shadows.cubes.get(slot).unwrap_or(&self.blank_shadow_cube).bind_to(9 + slot as u32);
        }
        match &self.environment {
            Some(environment) => {
                environment.irradiance.bind_to(12);
                environment.prefilter.bind_to(13);
                environment.brdf.bind_to(14);
            }
            None => {
                self.blank_cube.bind_to(12);
                self.blank_cube.bind_to(13);
                self.blank_2d.bind_to(14);
            }
        }
        match (&self.ssao, use_ssao) {
            (Some([_, blurred]), true) => blurred.color().bind_to(15),
            _ => self.blank_2d.bind_to(15),
        }
        unsafe { glActiveTexture(GL_TEXTURE0) };
    }

    /// Fills the SSAO texture from the depth buffer and normals.
    pub fn run_ssao(&self, settings: &RenderSettings, view: Mat4, projection: Mat4) {
        let (Some((depth, normal)), Some([raw, blurred])) = (self.ssao_inputs(), &self.ssao) else { return };
        unsafe { glDisable(GL_DEPTH_TEST) };
        raw.bind();
        let program = &self.ssao_program;
        program.use_program();
        program.set(c"samples", &self.ssao_kernel);
        program.set(c"kernel_size", settings.ssao_samples.clamp(1, 64) as i32);
        program.set(c"radius", settings.ssao_radius);
        program.set(c"bias", settings.ssao_bias);
        program.set(c"power", settings.ssao_power);
        program.set(c"noise_scale", Vec2::new(raw.size.0 as f32, raw.size.1 as f32) / 4.0);
        program.set(c"view", view);
        program.set(c"projection", projection);
        program.set(c"inverse_projection", projection.inverse());
        depth.bind_to(0);
        normal.bind_to(1);
        self.ssao_noise.bind_to(2);
        self.fullscreen.draw();

        blurred.bind();
        self.ssao_blur_program.use_program();
        raw.color().bind_to(0);
        self.fullscreen.draw();
        unsafe { glEnable(GL_DEPTH_TEST) };
    }

    /// Lights the G-buffer into the scene target, then copies the G-buffer's depth over so
    /// forward objects, the skybox and text are hidden behind it properly.
    pub fn run_deferred_lighting(&self) {
        let (Some(gbuffer), Some(scene)) = (&self.gbuffer, &self.scene) else { return };
        scene.bind();
        unsafe { glDisable(GL_DEPTH_TEST) };
        self.deferred_program.use_program();
        for (i, texture) in gbuffer.colors.iter().chain(&gbuffer.depth).enumerate() {
            texture.bind_to(i as u32);
        }
        self.fullscreen.draw();
        let (width, height) = scene.size;
        unsafe {
            glEnable(GL_DEPTH_TEST);
            glBindFramebuffer(GL_READ_FRAMEBUFFER, gbuffer.fbo.0);
            glBindFramebuffer(GL_DRAW_FRAMEBUFFER, scene.fbo.0);
            glBlitFramebuffer(0, 0, width, height, 0, 0, width, height, GL_DEPTH_BUFFER_BIT, GL_NEAREST);
            glActiveTexture(GL_TEXTURE0);
        }
        scene.fbo.bind();
    }

    /// Bloom: blur the bright parts of the HDR scene. Returns the blurred texture.
    pub fn run_bloom(&self, settings: &RenderSettings) -> Option<&Texture> {
        let (Some(scene), Some(bloom), true) = (&self.scene, &self.bloom, settings.bloom) else { return None };
        unsafe { glDisable(GL_DEPTH_TEST) };
        bloom[0].bind();
        self.bright_program.use_program();
        self.bright_program.set(c"threshold", settings.bloom_threshold);
        scene.color().bind_to(0);
        self.fullscreen.draw();

        //ping-pong: blur from one texture into the other, switching direction each time
        self.blur_program.use_program();
        let passes = settings.bloom_blur_passes.max(2) as usize;
        for pass in 0..passes {
            bloom[(pass + 1) % 2].bind();
            self.blur_program.set(c"horizontal", pass % 2 == 0);
            bloom[pass % 2].color().bind_to(0);
            self.fullscreen.draw();
        }
        unsafe { glEnable(GL_DEPTH_TEST) };
        Some(bloom[passes % 2].color())
    }

    /// Tone mapping and gamma: from the HDR scene target (plus bloom) to the window.
    pub fn composite(&self, settings: &RenderSettings, width: i32, height: i32, bloom: Option<&Texture>) {
        let Some(scene) = &self.scene else { return };
        unsafe { glDisable(GL_DEPTH_TEST) };
        Framebuffer::bind_default();
        unsafe { glViewport(0, 0, width, height) };
        let program = &self.composite_program;
        program.use_program();
        program.set(c"use_bloom", bloom.is_some());
        program.set(c"bloom_strength", settings.bloom_strength);
        program.set(c"hdr", settings.hdr);
        program.set(c"tone_mapping", settings.tone_mapping as i32);
        program.set(c"exposure", settings.exposure);
        program.set(c"gamma_correction", settings.gamma_correction);
        program.set(c"gamma", settings.gamma);
        scene.color().bind_to(0);
        bloom.unwrap_or(&self.blank_2d).bind_to(1);
        self.fullscreen.draw();
        unsafe {
            glActiveTexture(GL_TEXTURE0);
            glEnable(GL_DEPTH_TEST);
        }
    }
}
