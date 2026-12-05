//! LearnOpenGL: PBR / IBL (image based lighting).
//! An environment is a cubemap of the light around the scene (from an .hdr photo or a made-up sky),
//! baked into the maps the PBR shader reads: irradiance (diffuse), pre-filtered (specular) and the BRDF table.
use glam::*;
use ogl33::*;

use crate::geometry::{Mesh, Primitive};
use crate::gl::*;
use super::shaders::*;
use super::shadows::CUBE_FACES;

const ENVIRONMENT_SIZE: i32 = 512;
const IRRADIANCE_SIZE: i32 = 32;
const PREFILTER_SIZE: i32 = 128;
const PREFILTER_MIPS: i32 = 5;
const BRDF_SIZE: i32 = 512;

/// A made-up sky to light a scene with when you don't have an .hdr image.
/// Colours can go above 1 (it's HDR); the sun usually should.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    pub zenith: Vec3,
    pub horizon: Vec3,
    pub ground: Vec3,
    /// The way sunlight travels, same as LightKind::Directional's direction, so you can share it.
    pub sun_direction: Vec3,
    pub sun_color: Vec3,
    /// Angular radius in degrees.
    pub sun_size: f32,
}

impl Default for Sky {
    fn default() -> Self {
        Self {
            zenith: Vec3::new(0.15, 0.35, 0.85),
            horizon: Vec3::new(0.75, 0.8, 0.9),
            ground: Vec3::new(0.18, 0.16, 0.14),
            sun_direction: Vec3::new(-0.4, -0.6, -0.5),
            sun_color: Vec3::new(40.0, 36.0, 30.0),
            sun_size: 1.5,
        }
    }
}

pub(crate) struct Environment {
    pub cubemap: Texture,
    pub irradiance: Texture,
    pub prefilter: Texture,
    pub brdf: Texture,
    skybox_program: ShaderProgram,
    cube: Mesh,
}

pub(crate) const PREFILTER_MAX_LOD: f32 = (PREFILTER_MIPS - 1) as f32;

fn capture_projection() -> Mat4 {
    glam::camera::rh::proj::opengl::perspective(90f32.to_radians(), 1.0, 0.1, 10.0)
}

fn capture_views() -> [Mat4; 6] {
    CUBE_FACES.map(|(direction, up)| glam::camera::rh::view::look_at_mat4(Vec3::ZERO, direction, up))
}

fn cube_mesh() -> Result<Mesh, String> {
    let (vertices, indices) = Primitive::Cube.geometry();
    Mesh::new(&vertices, &indices)
}

/// Renders `program` on the inside of a cube into each face of `target` at `mip`.
fn render_to_cube(program: &ShaderProgram, cube: &Mesh, fbo: &Framebuffer, target: &Texture, size: i32, mip: i32) {
    program.use_program();
    program.set(c"projection", capture_projection());
    fbo.bind();
    unsafe { glViewport(0, 0, size, size); }
    for (face, view) in capture_views().into_iter().enumerate() {
        program.set(c"view", view);
        unsafe {
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_CUBE_MAP_POSITIVE_X + face as GLenum, target.id, mip);
            glClear(GL_COLOR_BUFFER_BIT);
        }
        cube.draw();
    }
}

impl Environment {
    /// From an equirectangular HDR image (the usual "photo sphere" layout).
    pub fn from_equirect(width: u32, height: u32, rgb: &[f32]) -> Result<Self, String> {
        let equirect = Texture::new_2d(GL_RGB32F, width as i32, height as i32, GL_RGB, GL_FLOAT, Some(bytemuck::cast_slice(rgb)));
        equirect.set_filter(GL_LINEAR, GL_LINEAR);
        let convert = program(CUBE_VERT, EQUIRECT_FRAG, "Equirectangular")?;
        convert.use_program();
        convert.set(c"equirect", 0);
        equirect.bind_to(0);
        Self::bake(|cube, fbo, target| render_to_cube(&convert, cube, fbo, target, ENVIRONMENT_SIZE, 0))
    }

    pub fn from_sky(sky: &Sky) -> Result<Self, String> {
        let draw = program(CUBE_VERT, SKY_FRAG, "Sky")?;
        draw.use_program();
        draw.set(c"zenith_color", sky.zenith);
        draw.set(c"horizon_color", sky.horizon);
        draw.set(c"ground_color", sky.ground);
        draw.set(c"sun_direction", sky.sun_direction);
        draw.set(c"sun_color", sky.sun_color);
        draw.set(c"sun_size", sky.sun_size);
        Self::bake(|cube, fbo, target| render_to_cube(&draw, cube, fbo, target, ENVIRONMENT_SIZE, 0))
    }

    /// `fill` draws the environment into the cubemap; this then makes the lighting maps from it.
    /// The caller has to reset the viewport afterwards.
    fn bake(fill: impl FnOnce(&Mesh, &Framebuffer, &Texture)) -> Result<Self, String> {
        let cube = cube_mesh()?;
        let fbo = Framebuffer::new();
        unsafe {
            glDisable(GL_DEPTH_TEST);
            glEnable(GL_TEXTURE_CUBE_MAP_SEAMLESS); //filter across cube face edges
        }

        //1. the environment itself, with mipmaps (used to cut down noise in the next steps)
        let cubemap = Texture::new_cube(GL_RGB16F, ENVIRONMENT_SIZE, GL_RGB, GL_FLOAT);
        fill(&cube, &fbo, &cubemap);
        cubemap.set_filter(GL_LINEAR_MIPMAP_LINEAR, GL_LINEAR);
        cubemap.generate_mipmaps();

        //2. irradiance: the diffuse light arriving from each direction
        let irradiance = Texture::new_cube(GL_RGB16F, IRRADIANCE_SIZE, GL_RGB, GL_FLOAT);
        let irradiance_program = program(CUBE_VERT, IRRADIANCE_FRAG, "Irradiance")?;
        irradiance_program.use_program();
        irradiance_program.set(c"environment", 0);
        cubemap.bind_to(0);
        render_to_cube(&irradiance_program, &cube, &fbo, &irradiance, IRRADIANCE_SIZE, 0);

        //3. pre-filtered environment: one mip level per roughness step
        let prefilter = Texture::new_cube(GL_RGB16F, PREFILTER_SIZE, GL_RGB, GL_FLOAT);
        prefilter.set_filter(GL_LINEAR_MIPMAP_LINEAR, GL_LINEAR);
        unsafe { glTexParameteri(GL_TEXTURE_CUBE_MAP, GL_TEXTURE_MAX_LEVEL, PREFILTER_MIPS - 1); }
        prefilter.generate_mipmaps(); //just to allocate the smaller levels
        let prefilter_program = program(CUBE_VERT, &glue(&[IBL_COMMON, PREFILTER_FRAG]), "Prefilter")?;
        prefilter_program.use_program();
        prefilter_program.set(c"environment", 0);
        prefilter_program.set(c"resolution", ENVIRONMENT_SIZE as f32);
        cubemap.bind_to(0);
        for mip in 0..PREFILTER_MIPS {
            let size = (PREFILTER_SIZE >> mip).max(1);
            prefilter_program.use_program();
            prefilter_program.set(c"roughness", mip as f32 / (PREFILTER_MIPS - 1) as f32);
            render_to_cube(&prefilter_program, &cube, &fbo, &prefilter, size, mip);
        }

        //4. BRDF lookup table (doesn't depend on the environment, but it's cheap)
        let brdf = Texture::render_target(GL_RG16F, BRDF_SIZE, BRDF_SIZE, GL_RG, GL_FLOAT, GL_LINEAR);
        let brdf_program = program(FULLSCREEN_VERT, &glue(&[IBL_COMMON, BRDF_FRAG]), "BRDF")?;
        fbo.bind();
        unsafe {
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, brdf.id, 0);
            glViewport(0, 0, BRDF_SIZE, BRDF_SIZE);
        }
        brdf_program.use_program();
        FullscreenTriangle::new().draw();

        Framebuffer::bind_default();
        unsafe {
            glEnable(GL_DEPTH_TEST);
            glActiveTexture(GL_TEXTURE0);
        }

        let skybox_program = program(SKYBOX_VERT, SKYBOX_FRAG, "Skybox")?;
        skybox_program.use_program();
        skybox_program.set(c"environment", 0);
        Ok(Self { cubemap, irradiance, prefilter, brdf, skybox_program, cube })
    }

    /// Draws the environment behind everything already drawn.
    pub fn draw_skybox(&self, view: Mat4, projection: Mat4, blur: f32, intensity: f32) {
        self.skybox_program.use_program();
        self.skybox_program.set(c"view", view);
        self.skybox_program.set(c"projection", projection);
        self.skybox_program.set(c"blur", blur);
        self.skybox_program.set(c"intensity", intensity);
        self.cubemap.bind_to(0);
        unsafe { glDepthFunc(GL_LEQUAL); } //the sky sits exactly on the far plane
        self.cube.draw();
        unsafe { glDepthFunc(GL_LESS); }
    }
}
