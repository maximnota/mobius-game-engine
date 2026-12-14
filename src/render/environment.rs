//! LearnOpenGL: PBR / IBL (image based lighting).
//! An environment is a cubemap of the light around the scene (from an .hdr photo or a made-up sky),
//! baked into the maps the PBR shader reads: irradiance (diffuse), and pre-filtered (specular); the BRDF part is a
//! formula in the lit shader (see `environment_brdf` in lighting.glsl).
use glam::*;
use ogl33::*;

use crate::geometry::{Mesh, Primitive};
use crate::gl::*;
use super::shaders::*;
use super::shadows::CUBE_FACES;
use super::uniforms::FrameUniforms;

const ENVIRONMENT_SIZE: i32 = 512;
const IRRADIANCE_SIZE: i32 = 32;
const PREFILTER_SIZE: i32 = 128;
const PREFILTER_MIPS: i32 = 5;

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
    /// The diffuse light arriving from every direction, as spherical harmonics (see `harmonics`).
    pub irradiance: [Vec3; 9],
    pub prefilter: Texture,
    clouds: Texture,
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

/// Noise the clouds are shaped from: layers of smooth random blobs, each twice as fine and half
/// as strong, that repeats at its edges. Stretched to use the whole range.
fn cloud_noise() -> Texture {
    const SIZE: usize = 512;
    let mut random = 1u32;
    let mut sums = vec![0f32; SIZE * SIZE];
    for octave in 0..6 {
        let cells = 4usize << octave;
        let grid: Vec<f32> = (0..cells * cells).map(|_| {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            random as f32 / u32::MAX as f32
        }).collect();
        let at = |x: usize, y: usize| grid[y % cells * cells + x % cells];
        let smooth = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        for (i, sum) in sums.iter_mut().enumerate() {
            let scale = cells as f32 / SIZE as f32;
            let (x, y) = ((i % SIZE) as f32 * scale, (i / SIZE) as f32 * scale);
            let (x0, y0) = (x as usize, y as usize);
            let (fx, fy) = (smooth(x.fract()), smooth(y.fract()));
            let top = at(x0, y0) + (at(x0 + 1, y0) - at(x0, y0)) * fx;
            let bottom = at(x0, y0 + 1) + (at(x0 + 1, y0 + 1) - at(x0, y0 + 1)) * fx;
            *sum += (top + (bottom - top) * fy) * 0.5f32.powi(octave);
        }
    }
    let (low, high) = sums.iter().fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    let bytes: Vec<u8> = sums.iter().map(|v| ((v - low) / (high - low) * 255.0) as u8).collect();
    let texture = Texture::new_2d(GL_R8, SIZE as i32, SIZE as i32, GL_RED, GL_UNSIGNED_BYTE, Some(&bytes));
    texture.generate_mipmaps();
    texture.set_filter(GL_LINEAR_MIPMAP_LINEAR, GL_LINEAR);
    texture.set_wrap(GL_REPEAT);
    texture
}

/// The first nine spherical harmonics' worth of a cubemap: for something as smooth as diffuse
/// light that's all there is to it, and it saves the lit shaders a texture (they can have 16).
/// (Ramamoorthi and Hanrahan, "An Efficient Representation for Irradiance Environment Maps".)
fn harmonics(fbo: &Framebuffer, cube: &Texture, size: i32) -> [Vec3; 9] {
    let mut sums = [Vec3::ZERO; 9];
    let mut pixels = vec![0f32; (size * size * 4) as usize];
    fbo.bind();
    for (face, view) in capture_views().into_iter().enumerate() {
        unsafe {
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_CUBE_MAP_POSITIVE_X + face as GLenum, cube.id, 0);
            glReadPixels(0, 0, size, size, GL_RGBA, GL_FLOAT, pixels.as_mut_ptr().cast());
        }
        let to_world = view.transpose(); //(it only turns, so this undoes it)
        for (i, texel) in pixels.chunks_exact(4).enumerate() {
            let at = |k: i32| (k as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let out = Vec3::new(at(i as i32 % size), at(i as i32 / size), -1.0);
            //how much of the sphere the texel covers
            let solid = 4.0 / (size * size) as f32 / out.length_squared().powf(1.5);
            let d = to_world.transform_vector3(out.normalize());
            for (sum, y) in sums.iter_mut().zip(basis(d)) {
                *sum += Vec3::new(texel[0], texel[1], texel[2]) * y * solid;
            }
        }
    }
    sums
}

/// The harmonics in a direction, as sky_irradiance() in lit/atmosphere.glsl has them.
fn basis(d: Vec3) -> [f32; 9] {
    [
        0.282095,
        0.488603 * d.y, 0.488603 * d.z, 0.488603 * d.x,
        1.092548 * d.x * d.y, 1.092548 * d.y * d.z, 0.315392 * (3.0 * d.z * d.z - 1.0), 1.092548 * d.x * d.z, 0.546274 * (d.x * d.x - d.y * d.y),
    ]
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
            //filter across cube face edges (always on in WebGL2, which has no switch for it)
            #[cfg(not(target_os = "emscripten"))]
            glEnable(GL_TEXTURE_CUBE_MAP_SEAMLESS);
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
        let irradiance = harmonics(&fbo, &irradiance, IRRADIANCE_SIZE);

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

        Framebuffer::bind_default();
        unsafe {
            glEnable(GL_DEPTH_TEST);
            glActiveTexture(GL_TEXTURE0);
        }

        let skybox_program = program(SKYBOX_VERT, &glue(&[LIT_ATMOSPHERE, SKYBOX_FRAG]), "Skybox")?;
        skybox_program.use_program();
        assign_units(&skybox_program, &[(c"environment", 0), (c"cloud_noise", 1)]);
        Ok(Self { cubemap, irradiance, prefilter, clouds: cloud_noise(), skybox_program, cube })
    }

    /// Draws the environment behind everything already drawn.
    pub fn draw_skybox(&self, frame: &FrameUniforms, time: f32) {
        let settings = frame.settings;
        self.skybox_program.use_program();
        self.skybox_program.set(c"view", frame.view);
        self.skybox_program.set(c"projection", frame.projection);
        self.skybox_program.set(c"blur", settings.skybox_blur);
        self.skybox_program.set(c"as_is", settings.skybox_as_is);
        let disc = if settings.sun_disc > 0.0 { (settings.sun_disc * 0.5).to_radians().cos() } else { 2.0 };
        self.skybox_program.set(c"sun_disc", disc);
        self.skybox_program.set(c"cloud_cover", settings.cloud_cover.clamp(0.0, 1.0));
        self.skybox_program.set(c"cloud_density", settings.cloud_density.max(0.0));
        self.skybox_program.set(c"cloud_color", settings.cloud_color);
        self.skybox_program.set(c"time", time);
        frame.upload_atmosphere(&self.skybox_program);
        self.cubemap.bind_to(0);
        self.clouds.bind_to(1);
        unsafe { glDepthFunc(GL_LEQUAL); } //the sky sits exactly on the far plane
        self.cube.draw();
        unsafe { glDepthFunc(GL_LESS); }
    }
}
