//! The renderer's own passes and the textures they draw into (LearnOpenGL: Advanced Lighting):
//! G-buffer (deferred shading), SSAO, HDR, bloom, tone mapping and gamma correction.
//! Engine::draw in app.rs decides which of them run each frame.
use glam::*;
use ogl33::*;

use super::environment::Environment;
use super::gpu::*;
use super::shader::ShaderProgram;
use super::shadows::Shadows;

pub(crate) const LIT_COMMON: &str = include_str!("../shaders/lit/common.glsl");
pub(crate) const LIT_SURFACE: &str = include_str!("../shaders/lit/surface.glsl");
pub(crate) const LIT_LIGHTING: &str = include_str!("../shaders/lit/lighting.glsl");
pub(crate) const LIT_FORWARD: &str = include_str!("../shaders/lit/forward.glsl");
pub(crate) const LIT_GBUFFER: &str = include_str!("../shaders/lit/gbuffer.glsl");
pub(crate) const LIT_DEFERRED: &str = include_str!("../shaders/lit/deferred.glsl");
const LIT_PREPASS: &str = include_str!("../shaders/lit/prepass.glsl");
pub(crate) const FULLSCREEN_VERT: &str = include_str!("../shaders/post/fullscreen_vert.glsl");
const BRIGHT_FRAG: &str = include_str!("../shaders/post/bright.glsl");
const BLUR_FRAG: &str = include_str!("../shaders/post/blur.glsl");
const COMPOSITE_FRAG: &str = include_str!("../shaders/post/composite.glsl");
const SSAO_FRAG: &str = include_str!("../shaders/post/ssao.glsl");
const SSAO_BLUR_FRAG: &str = include_str!("../shaders/post/ssao_blur.glsl");

/// The texture unit every sampler in the lit shaders reads from. Units never change, so they're
/// set once when a program is made, and the right texture is bound to each unit before drawing.
pub(crate) const LIGHTING_UNITS: [(&std::ffi::CStr, i32); 16] = [
    (c"the_texture", 0),
    (c"material.specular_map", 1),
    (c"material.emission_map", 2),
    (c"material.normal_map", 3),
    (c"material.depth_map", 4),
    (c"material.metallic_map", 5),
    (c"material.roughness_map", 6),
    (c"material.ao_map", 7),
    (c"shadow_maps", 8),
    (c"point_shadow_0", 9),
    (c"point_shadow_1", 10),
    (c"point_shadow_2", 11),
    (c"irradiance_map", 12),
    (c"prefilter_map", 13),
    (c"brdf_lut", 14),
    (c"ssao_map", 15),
];
const GBUFFER_UNITS: [(&std::ffi::CStr, i32); 6] = [
    (c"g_normal", 0),
    (c"g_albedo", 1),
    (c"g_material", 2),
    (c"g_emission", 3),
    (c"g_ambient", 4),
    (c"g_depth", 5),
];
/// Format of each G-buffer texture: only the ones that need to hold big or precise values are floats.
const GBUFFER_FORMATS: [(GLenum, GLenum); 5] = [
    (GL_RGBA16F, GL_FLOAT),               //normal + shininess/roughness
    (GL_SRGB8_ALPHA8, GL_UNSIGNED_BYTE),  //albedo: sRGB keeps dark colours from banding in 8 bits
    (GL_RGBA8, GL_UNSIGNED_BYTE),         //specular/metallic + shading model
    (GL_RGBA16F, GL_FLOAT),               //emission can be brighter than 1
    (GL_RGBA8, GL_UNSIGNED_BYTE),         //Phong ambient reflectance
];

/// GLSL has no #include, so the lit shaders are glued together from parts.
pub(crate) fn glue(parts: &[&str]) -> String {
    let mut source = String::from("#version 330 core\n");
    for part in parts {
        source.push_str(part);
        source.push('\n');
    }
    source
}

pub(crate) fn forward_frag_source() -> String {
    glue(&[LIT_COMMON, LIT_SURFACE, LIT_LIGHTING, LIT_FORWARD])
}

pub(crate) fn assign_units(shader: &ShaderProgram, units: &[(&'static std::ffi::CStr, i32)]) {
    shader.use_program();
    for &(name, unit) in units {
        shader.set_i32(name, unit);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToneMapping {
    /// color / (color + 1): simple, a bit flat.
    Reinhard,
    /// 1 - exp(-color * exposure): LearnOpenGL's exposure tone mapping.
    Exposure,
    /// Filmic curve with more contrast.
    Aces,
}

/// Switches for the renderer's features. All the expensive ones start off, so older scenes look
/// the same as before. Change them any time, e.g. `engine.render.bloom = true`.
#[derive(Clone, Debug)]
pub struct RenderSettings {
    /// Blinn-Phong highlights instead of plain Phong (for Shading::Phong materials).
    pub blinn_phong: bool,

    /// Deferred shading: draw every object's surface into a G-buffer first, then light each pixel once.
    /// Objects with your own shaders are still drawn forward afterwards.
    pub deferred: bool,

    /// Forward rendering only: draw the depth of every object first, so the expensive lighting
    /// shader runs once per pixel instead of once for every surface overlapping it.
    pub depth_prepass: bool,

    /// Render into a floating point buffer so colours can go above 1, then tone map them back.
    pub hdr: bool,
    pub tone_mapping: ToneMapping,
    pub exposure: f32,

    /// Light in linear space and convert to sRGB at the end. Textures and colours count as sRGB.
    pub gamma_correction: bool,
    pub gamma: f32,

    /// Glow around anything brighter than `bloom_threshold` (most useful with hdr on).
    pub bloom: bool,
    pub bloom_threshold: f32,
    pub bloom_strength: f32,
    /// Number of blur passes (each is one direction), more = wider glow.
    pub bloom_blur_passes: u32,

    /// Screen-space ambient occlusion: darkens ambient light in creases and corners.
    pub ssao: bool,
    pub ssao_radius: f32,
    pub ssao_bias: f32,
    pub ssao_power: f32,
    /// 1 - 64
    pub ssao_samples: u32,

    /// Lets lights with `light_shadows` cast shadows.
    pub shadows: bool,
    pub shadow_map_size: u32,
    /// Directional light shadows cover this far around the camera.
    pub shadow_distance: f32,
    pub point_shadow_size: u32,
    /// Spot/point shadows stop at this distance (or the light's range if it's shorter).
    pub shadow_far: f32,

    /// Draw the environment (set with set_environment_sky / load_environment_hdr) as the background.
    pub skybox: bool,
    /// Mip level of the environment to show as background, 0 = sharp.
    pub skybox_blur: f32,
    /// How strongly the environment lights PBR materials.
    pub environment_intensity: f32,

    /// Print how many milliseconds each render pass takes on the GPU, once a second.
    pub gpu_timings: bool,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            blinn_phong: true,
            deferred: false,
            depth_prepass: true,
            hdr: false,
            tone_mapping: ToneMapping::Aces,
            exposure: 1.0,
            gamma_correction: false,
            gamma: 2.2,
            bloom: false,
            bloom_threshold: 1.0,
            bloom_strength: 0.5,
            bloom_blur_passes: 6,
            ssao: false,
            ssao_radius: 0.5,
            ssao_bias: 0.025,
            ssao_power: 1.5,
            ssao_samples: 16,
            shadows: true,
            shadow_map_size: 2048,
            shadow_distance: 20.0,
            point_shadow_size: 1024,
            shadow_far: 30.0,
            skybox: true,
            skybox_blur: 0.0,
            environment_intensity: 1.0,
            gpu_timings: false,
        }
    }
}

impl RenderSettings {
    /// Whether the scene goes through an offscreen buffer and a final pass.
    /// Always: on macOS, OpenGL draws into the window's own framebuffer about 3x slower per pixel
    /// than into a texture (measured with render.gpu_timings), so the copy at the end pays for itself.
    pub(crate) fn uses_post(&self) -> bool {
        true
    }
}

pub(crate) struct SceneTarget {
    pub fbo: Framebuffer,
    pub color: GlTexture,
    pub depth: GlTexture,
    size: (i32, i32),
}

pub(crate) struct GBuffer {
    pub fbo: Framebuffer,
    pub textures: Vec<GlTexture>,
    pub depth: GlTexture,
    size: (i32, i32),
}

/// Forward + SSAO: normals drawn in the depth prepass. Shares the scene's depth texture,
/// so the prepass fills the depth the lit pass tests against.
pub(crate) struct PrepassTarget {
    pub fbo: Framebuffer,
    pub normal: GlTexture,
    depth_id: GLuint,
    size: (i32, i32),
}

impl PrepassTarget {
    fn new(width: i32, height: i32, depth: &GlTexture) -> Result<Self, String> {
        let fbo = Framebuffer::new();
        let normal = GlTexture::new_2d(GL_RGBA16F, width, height, GL_RGBA, GL_FLOAT, GL_NEAREST);
        fbo.attach(GL_COLOR_ATTACHMENT0, &normal);
        fbo.attach(GL_DEPTH_ATTACHMENT, depth);
        fbo.set_draw_buffers(1);
        fbo.check("prepass")?;
        Ok(Self { fbo, normal, depth_id: depth.id, size: (width, height) })
    }
}

pub(crate) struct SsaoTarget {
    fbo: Framebuffer,
    texture: GlTexture,
    blur_fbo: Framebuffer,
    pub blurred: GlTexture,
    size: (i32, i32),
}

pub(crate) struct BloomTarget {
    fbos: [Framebuffer; 2],
    textures: [GlTexture; 2],
    size: (i32, i32),
}

fn depth_texture(width: i32, height: i32) -> GlTexture {
    GlTexture::new_2d(GL_DEPTH_COMPONENT24, width, height, GL_DEPTH_COMPONENT, GL_FLOAT, GL_NEAREST)
}

impl SceneTarget {
    fn new(width: i32, height: i32) -> Result<Self, String> {
        let fbo = Framebuffer::new();
        let color = GlTexture::new_2d(GL_RGBA16F, width, height, GL_RGBA, GL_FLOAT, GL_LINEAR);
        let depth = depth_texture(width, height);
        fbo.attach(GL_COLOR_ATTACHMENT0, &color);
        fbo.attach(GL_DEPTH_ATTACHMENT, &depth);
        fbo.set_draw_buffers(1);
        fbo.check("HDR")?;
        Ok(Self { fbo, color, depth, size: (width, height) })
    }
}

impl GBuffer {
    fn new(width: i32, height: i32) -> Result<Self, String> {
        let fbo = Framebuffer::new();
        let textures: Vec<GlTexture> = GBUFFER_FORMATS.iter()
            .map(|&(internal, kind)| GlTexture::new_2d(internal, width, height, GL_RGBA, kind, GL_NEAREST))
            .collect();
        for (i, texture) in textures.iter().enumerate() {
            fbo.attach(GL_COLOR_ATTACHMENT0 + i as GLenum, texture);
        }
        let depth = depth_texture(width, height);
        fbo.attach(GL_DEPTH_ATTACHMENT, &depth);
        fbo.set_draw_buffers(textures.len() as u32);
        fbo.check("G-buffer")?;
        Ok(Self { fbo, textures, depth, size: (width, height) })
    }

    /// Clears every texture; a depth of 1 (the far plane) marks "nothing drawn here".
    pub fn clear(&self) {
        self.fbo.bind();
        let zero = [0.0f32; 4];
        unsafe {
            for i in 0..self.textures.len() as GLint {
                glClearBufferfv(GL_COLOR, i, zero.as_ptr());
            }
            glClear(GL_DEPTH_BUFFER_BIT);
        }
    }
}

impl SsaoTarget {
    fn new(width: i32, height: i32) -> Result<Self, String> {
        let fbo = Framebuffer::new();
        let texture = GlTexture::new_2d(GL_R8, width, height, GL_RED, GL_UNSIGNED_BYTE, GL_NEAREST);
        fbo.attach(GL_COLOR_ATTACHMENT0, &texture);
        fbo.set_draw_buffers(1);
        fbo.check("SSAO")?;
        let blur_fbo = Framebuffer::new();
        let blurred = GlTexture::new_2d(GL_R8, width, height, GL_RED, GL_UNSIGNED_BYTE, GL_LINEAR);
        blur_fbo.attach(GL_COLOR_ATTACHMENT0, &blurred);
        blur_fbo.set_draw_buffers(1);
        blur_fbo.check("SSAO blur")?;
        Ok(Self { fbo, texture, blur_fbo, blurred, size: (width, height) })
    }
}

impl BloomTarget {
    fn new(width: i32, height: i32) -> Result<Self, String> {
        let make = || -> Result<(Framebuffer, GlTexture), String> {
            let fbo = Framebuffer::new();
            let texture = GlTexture::new_2d(GL_RGBA16F, width, height, GL_RGBA, GL_FLOAT, GL_LINEAR);
            fbo.attach(GL_COLOR_ATTACHMENT0, &texture);
            fbo.set_draw_buffers(1);
            fbo.check("bloom")?;
            Ok((fbo, texture))
        };
        let (fbo_a, texture_a) = make()?;
        let (fbo_b, texture_b) = make()?;
        Ok(Self { fbos: [fbo_a, fbo_b], textures: [texture_a, texture_b], size: (width, height) })
    }
}

/// Makes or remakes a target when it's missing or the window changed size.
fn ensure<T>(slot: &mut Option<T>, wanted: bool, size: (i32, i32), current: impl Fn(&T) -> (i32, i32), make: impl Fn(i32, i32) -> Result<T, String>) -> Result<(), String> {
    if !wanted {
        *slot = None;
        return Ok(());
    }
    if slot.as_ref().map(|target| current(target)) != Some(size) {
        *slot = None; //free the old one first
        *slot = Some(make(size.0, size.1)?);
    }
    Ok(())
}

fn blank(target: GLenum) -> GlTexture {
    let white = [255u8; 4];
    let texture = GlTexture::new(target);
    unsafe {
        match target {
            GL_TEXTURE_CUBE_MAP => {
                for face in 0..6 {
                    glTexImage2D(GL_TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, GL_RGBA8 as GLint, 1, 1, 0, GL_RGBA, GL_UNSIGNED_BYTE, white.as_ptr().cast());
                }
            }
            GL_TEXTURE_2D_ARRAY => {
                glTexImage3D(GL_TEXTURE_2D_ARRAY, 0, GL_RGBA8 as GLint, 1, 1, 1, 0, GL_RGBA, GL_UNSIGNED_BYTE, white.as_ptr().cast());
            }
            _ => {
                glTexImage2D(target, 0, GL_RGBA8 as GLint, 1, 1, 0, GL_RGBA, GL_UNSIGNED_BYTE, white.as_ptr().cast());
            }
        }
    }
    texture.set_filter(GL_NEAREST, GL_NEAREST);
    texture
}

/// A 1x1 depth texture at the far plane, set up for a shadow sampler (compares always pass = lit).
fn blank_shadow(target: GLenum) -> GlTexture {
    let far = [1.0f32];
    let texture = GlTexture::new(target);
    unsafe {
        match target {
            GL_TEXTURE_CUBE_MAP => {
                for face in 0..6 {
                    glTexImage2D(GL_TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, GL_DEPTH_COMPONENT24 as GLint, 1, 1, 0, GL_DEPTH_COMPONENT, GL_FLOAT, far.as_ptr().cast());
                }
            }
            _ => {
                glTexImage3D(GL_TEXTURE_2D_ARRAY, 0, GL_DEPTH_COMPONENT24 as GLint, 1, 1, 1, 0, GL_DEPTH_COMPONENT, GL_FLOAT, far.as_ptr().cast());
            }
        }
    }
    texture.set_filter(GL_NEAREST, GL_NEAREST);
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
    pub fullscreen: FullscreenTriangle,

    pub scene: Option<SceneTarget>,
    pub gbuffer: Option<GBuffer>,
    pub prepass: Option<PrepassTarget>,
    pub ssao: Option<SsaoTarget>,
    bloom: Option<BloomTarget>,

    ssao_kernel: Vec<Vec3>,
    ssao_noise: GlTexture,

    blank_2d: GlTexture,
    blank_cube: GlTexture,
    blank_shadow_array: GlTexture,
    blank_shadow_cube: GlTexture,

    pub shadows: Shadows,
    pub environment: Option<Environment>,
}

impl Renderer {
    pub fn new(vert_source: &str) -> Result<Self, String> {
        let gbuffer_program = ShaderProgram::from_vert_frag(vert_source, &glue(&[LIT_COMMON, LIT_SURFACE, LIT_GBUFFER]))
            .map_err(|e| format!("G-buffer shader: {e}"))?;
        assign_units(&gbuffer_program, &LIGHTING_UNITS);
        let deferred_program = ShaderProgram::from_vert_frag(FULLSCREEN_VERT, &glue(&[LIT_COMMON, LIT_LIGHTING, LIT_DEFERRED]))
            .map_err(|e| format!("Deferred lighting shader: {e}"))?;
        assign_units(&deferred_program, &LIGHTING_UNITS[8..]);
        assign_units(&deferred_program, &GBUFFER_UNITS);
        let prepass_program = ShaderProgram::from_vert_frag(vert_source, &glue(&[LIT_PREPASS]))
            .map_err(|e| format!("Prepass shader: {e}"))?;
        assign_units(&prepass_program, &[(c"the_texture", 0)]);

        let post = |frag: &str, name: &str| ShaderProgram::from_vert_frag(FULLSCREEN_VERT, frag).map_err(|e| format!("{name} shader: {e}"));
        let bright_program = post(BRIGHT_FRAG, "Bloom bright pass")?;
        let blur_program = post(BLUR_FRAG, "Blur")?;
        let composite_program = post(COMPOSITE_FRAG, "Composite")?;
        assign_units(&composite_program, &[(c"scene", 0), (c"bloom", 1)]);
        let ssao_program = post(SSAO_FRAG, "SSAO")?;
        assign_units(&ssao_program, &[(c"depth_map", 0), (c"normal_map", 1), (c"noise", 2)]);
        let ssao_blur_program = post(SSAO_BLUR_FRAG, "SSAO blur")?;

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
        let ssao_noise = GlTexture::new_2d_f32(GL_RGB16F, 4, 4, GL_RGB, &noise, GL_NEAREST);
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
            blank_2d: blank(GL_TEXTURE_2D),
            blank_cube: blank(GL_TEXTURE_CUBE_MAP),
            blank_shadow_array: blank_shadow(GL_TEXTURE_2D_ARRAY),
            blank_shadow_cube: blank_shadow(GL_TEXTURE_CUBE_MAP),
            shadows: Shadows::new()?,
            environment: None,
        })
    }

    pub fn prepare_targets(&mut self, settings: &RenderSettings, width: i32, height: i32) -> Result<(), String> {
        let size = (width.max(1), height.max(1));
        let half = ((size.0 / 2).max(1), (size.1 / 2).max(1));
        let quarter = ((size.0 / 4).max(1), (size.1 / 4).max(1));
        ensure(&mut self.scene, settings.uses_post(), size, |t| t.size, SceneTarget::new)?;
        ensure(&mut self.gbuffer, settings.deferred, size, |t| t.size, GBuffer::new)?;
        //SSAO and bloom are blurry anyway, so they run at lower resolution
        ensure(&mut self.ssao, settings.ssao, half, |t| t.size, SsaoTarget::new)?;
        ensure(&mut self.bloom, settings.bloom, quarter, |t| t.size, BloomTarget::new)?;

        //the prepass target borrows the scene's depth texture, so remake it if that changed too
        let wanted = settings.ssao && !settings.deferred;
        match (&self.scene, wanted) {
            (Some(scene), true) => {
                let stale = self.prepass.as_ref().is_none_or(|p| p.size != size || p.depth_id != scene.depth.id);
                if stale {
                    self.prepass = None;
                    self.prepass = Some(PrepassTarget::new(size.0, size.1, &scene.depth)?);
                }
            }
            _ => self.prepass = None,
        }
        Ok(())
    }

    /// The depth and normal textures SSAO reads: the G-buffer's when deferred, else the prepass's.
    pub fn ssao_inputs(&self) -> Option<(&GlTexture, &GlTexture)> {
        if let Some(gbuffer) = &self.gbuffer {
            return Some((&gbuffer.depth, &gbuffer.textures[0]));
        }
        match (&self.scene, &self.prepass) {
            (Some(scene), Some(prepass)) => Some((&scene.depth, &prepass.normal)),
            _ => None,
        }
    }

    /// Binds shadow maps, environment maps and SSAO to units 8-15, or blank textures where
    /// there's nothing, so no sampler ever reads an empty unit.
    pub fn bind_lighting_textures(&self, use_ssao: bool) {
        match &self.shadows.maps {
            Some(maps) => maps.bind_to(8),
            None => self.blank_shadow_array.bind_to(8),
        }
        for slot in 0..super::shadows::MAX_POINT_SHADOWS {
            match self.shadows.cubes.get(slot) {
                Some(cube) => cube.bind_to(9 + slot as u32),
                None => self.blank_shadow_cube.bind_to(9 + slot as u32),
            }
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
            (Some(ssao), true) => ssao.blurred.bind_to(15),
            _ => self.blank_2d.bind_to(15),
        }
        unsafe { glActiveTexture(GL_TEXTURE0); }
    }

    /// Fills the SSAO texture from the depth buffer and normals.
    pub fn run_ssao(&self, settings: &RenderSettings, view: Mat4, projection: Mat4) {
        let (Some((depth, normal)), Some(ssao)) = (self.ssao_inputs(), &self.ssao) else { return };
        unsafe {
            glViewport(0, 0, ssao.size.0, ssao.size.1);
            glDisable(GL_DEPTH_TEST);
        }
        ssao.fbo.bind();
        let program = &self.ssao_program;
        program.use_program();
        program.set_vec3_array(c"samples", &self.ssao_kernel);
        program.set_i32(c"kernel_size", settings.ssao_samples.clamp(1, 64) as i32);
        program.set_f32(c"radius", settings.ssao_radius);
        program.set_f32(c"bias", settings.ssao_bias);
        program.set_f32(c"power", settings.ssao_power);
        program.set_vec2(c"noise_scale", Vec2::new(ssao.size.0 as f32, ssao.size.1 as f32) / 4.0);
        program.set_mat4(c"view", view);
        program.set_mat4(c"projection", projection);
        program.set_mat4(c"inverse_projection", projection.inverse());
        depth.bind_to(0);
        normal.bind_to(1);
        self.ssao_noise.bind_to(2);
        self.fullscreen.draw();

        ssao.blur_fbo.bind();
        self.ssao_blur_program.use_program();
        ssao.texture.bind_to(0);
        self.fullscreen.draw();
        unsafe { glEnable(GL_DEPTH_TEST); }
    }

    /// Lights the G-buffer into whatever framebuffer is bound, then copies the G-buffer's depth
    /// over so forward objects, the skybox and text are hidden behind it properly.
    pub fn run_deferred_lighting(&self, target: &Framebuffer, width: i32, height: i32) {
        let Some(gbuffer) = &self.gbuffer else { return };
        target.bind();
        unsafe { glDisable(GL_DEPTH_TEST); }
        self.deferred_program.use_program();
        for (i, texture) in gbuffer.textures.iter().enumerate() {
            texture.bind_to(i as u32);
        }
        gbuffer.depth.bind_to(5);
        self.fullscreen.draw();
        unsafe {
            glEnable(GL_DEPTH_TEST);
            glBindFramebuffer(GL_READ_FRAMEBUFFER, gbuffer.fbo.0);
            glBindFramebuffer(GL_DRAW_FRAMEBUFFER, target.0);
            glBlitFramebuffer(0, 0, width, height, 0, 0, width, height, GL_DEPTH_BUFFER_BIT, GL_NEAREST);
            glActiveTexture(GL_TEXTURE0);
        }
        target.bind();
    }

    /// Bloom: blur the bright parts of the HDR scene. Returns the blurred texture.
    pub fn run_bloom(&self, settings: &RenderSettings) -> Option<&GlTexture> {
        let Some(scene) = &self.scene else { return None };
        let mut bloom_texture = None;
        if let (true, Some(bloom)) = (settings.bloom, &self.bloom) {
            unsafe { glDisable(GL_DEPTH_TEST); }
            unsafe { glViewport(0, 0, bloom.size.0, bloom.size.1); }
            bloom.fbos[0].bind();
            self.bright_program.use_program();
            self.bright_program.set_i32(c"scene", 0);
            self.bright_program.set_f32(c"threshold", settings.bloom_threshold);
            scene.color.bind_to(0);
            self.fullscreen.draw();

            //ping-pong: blur from one texture into the other, switching direction each time
            self.blur_program.use_program();
            self.blur_program.set_i32(c"image", 0);
            let passes = settings.bloom_blur_passes.max(2) as usize;
            for pass in 0..passes {
                bloom.fbos[(pass + 1) % 2].bind();
                self.blur_program.set_i32(c"horizontal", (pass % 2 == 0) as i32);
                bloom.textures[pass % 2].bind_to(0);
                self.fullscreen.draw();
            }
            bloom_texture = Some(&bloom.textures[passes % 2]);
            unsafe { glEnable(GL_DEPTH_TEST); }
        }
        bloom_texture
    }

    /// Tone mapping and gamma: from the HDR scene target (plus bloom) to the window.
    pub fn composite(&self, settings: &RenderSettings, width: i32, height: i32, bloom_texture: Option<&GlTexture>) {
        let Some(scene) = &self.scene else { return };
        unsafe { glDisable(GL_DEPTH_TEST); }
        Framebuffer::bind_default();
        unsafe { glViewport(0, 0, width, height); }
        let program = &self.composite_program;
        program.use_program();
        program.set_i32(c"use_bloom", bloom_texture.is_some() as i32);
        program.set_f32(c"bloom_strength", settings.bloom_strength);
        program.set_i32(c"hdr", settings.hdr as i32);
        program.set_i32(c"tone_mapping", match settings.tone_mapping {
            ToneMapping::Reinhard => 0,
            ToneMapping::Exposure => 1,
            ToneMapping::Aces => 2,
        });
        program.set_f32(c"exposure", settings.exposure);
        program.set_i32(c"gamma_correction", settings.gamma_correction as i32);
        program.set_f32(c"gamma", settings.gamma);
        scene.color.bind_to(0);
        bloom_texture.unwrap_or(&self.blank_2d).bind_to(1);
        self.fullscreen.draw();
        unsafe {
            glActiveTexture(GL_TEXTURE0);
            glEnable(GL_DEPTH_TEST);
        }
    }
}
