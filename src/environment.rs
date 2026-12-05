//! LearnOpenGL: PBR / IBL (image based lighting).
//! An environment is a cubemap of the light around the scene (from an .hdr photo or a made-up sky),
//! baked into the maps the PBR shader reads: irradiance (diffuse), pre-filtered (specular) and the BRDF table.
use glam::*;
use ogl33::*;

use super::gpu::*;
use super::mesh::Mesh;
use super::primitives::Primitive;
use super::render::{glue, FULLSCREEN_VERT};
use super::shader::ShaderProgram;
use super::shadows::CUBE_FACES;

const CUBE_VERT: &str = include_str!("../shaders/environment/cube_vert.glsl");
const EQUIRECT_FRAG: &str = include_str!("../shaders/environment/equirect.glsl");
const SKY_FRAG: &str = include_str!("../shaders/environment/sky.glsl");
const IRRADIANCE_FRAG: &str = include_str!("../shaders/environment/irradiance.glsl");
const IBL_COMMON: &str = include_str!("../shaders/environment/ibl_common.glsl");
const PREFILTER_FRAG: &str = include_str!("../shaders/environment/prefilter.glsl");
const BRDF_FRAG: &str = include_str!("../shaders/environment/brdf.glsl");
const SKYBOX_VERT: &str = include_str!("../shaders/environment/skybox_vert.glsl");
const SKYBOX_FRAG: &str = include_str!("../shaders/environment/skybox_frag.glsl");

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
    pub cubemap: GlTexture,
    pub irradiance: GlTexture,
    pub prefilter: GlTexture,
    pub brdf: GlTexture,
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
fn render_to_cube(program: &ShaderProgram, cube: &Mesh, fbo: &Framebuffer, target: &GlTexture, size: i32, mip: i32) {
    program.use_program();
    program.set_mat4(c"projection", capture_projection());
    fbo.bind();
    unsafe { glViewport(0, 0, size, size); }
    for (face, view) in capture_views().into_iter().enumerate() {
        program.set_mat4(c"view", view);
        unsafe {
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_CUBE_MAP_POSITIVE_X + face as GLenum, target.id, mip);
            glClear(GL_COLOR_BUFFER_BIT);
        }
        cube.draw();
    }
}

fn program(vert: &str, frag: &str, name: &str) -> Result<ShaderProgram, String> {
    ShaderProgram::from_vert_frag(vert, frag).map_err(|e| format!("{name} shader: {e}"))
}

impl Environment {
    /// From an equirectangular HDR image (the usual "photo sphere" layout).
    pub fn from_equirect(width: u32, height: u32, rgb: &[f32]) -> Result<Self, String> {
        let equirect = GlTexture::new_2d_f32(GL_RGB32F, width as i32, height as i32, GL_RGB, rgb, GL_LINEAR);
        let convert = program(CUBE_VERT, EQUIRECT_FRAG, "Equirectangular")?;
        convert.use_program();
        convert.set_i32(c"equirect", 0);
        equirect.bind_to(0);
        let environment = Self::bake(|cube, fbo, target| render_to_cube(&convert, cube, fbo, target, ENVIRONMENT_SIZE, 0));
        convert.delete();
        environment
    }

    pub fn from_sky(sky: &Sky) -> Result<Self, String> {
        let draw = program(CUBE_VERT, SKY_FRAG, "Sky")?;
        draw.use_program();
        draw.set_vec3(c"zenith_color", sky.zenith);
        draw.set_vec3(c"horizon_color", sky.horizon);
        draw.set_vec3(c"ground_color", sky.ground);
        draw.set_vec3(c"sun_direction", sky.sun_direction);
        draw.set_vec3(c"sun_color", sky.sun_color);
        draw.set_f32(c"sun_size", sky.sun_size);
        let environment = Self::bake(|cube, fbo, target| render_to_cube(&draw, cube, fbo, target, ENVIRONMENT_SIZE, 0));
        draw.delete();
        environment
    }

    /// `fill` draws the environment into the cubemap; this then makes the lighting maps from it.
    /// The caller has to reset the viewport afterwards.
    fn bake(fill: impl FnOnce(&Mesh, &Framebuffer, &GlTexture)) -> Result<Self, String> {
        let cube = cube_mesh()?;
        let fbo = Framebuffer::new();
        unsafe {
            glDisable(GL_DEPTH_TEST);
            glEnable(GL_TEXTURE_CUBE_MAP_SEAMLESS); //filter across cube face edges
        }

        //1. the environment itself, with mipmaps (used to cut down noise in the next steps)
        let cubemap = GlTexture::new_cube(GL_RGB16F, ENVIRONMENT_SIZE, GL_RGB, GL_FLOAT);
        fill(&cube, &fbo, &cubemap);
        cubemap.set_filter(GL_LINEAR_MIPMAP_LINEAR, GL_LINEAR);
        cubemap.generate_mipmaps();

        //2. irradiance: the diffuse light arriving from each direction
        let irradiance = GlTexture::new_cube(GL_RGB16F, IRRADIANCE_SIZE, GL_RGB, GL_FLOAT);
        let irradiance_program = program(CUBE_VERT, IRRADIANCE_FRAG, "Irradiance")?;
        irradiance_program.use_program();
        irradiance_program.set_i32(c"environment", 0);
        cubemap.bind_to(0);
        render_to_cube(&irradiance_program, &cube, &fbo, &irradiance, IRRADIANCE_SIZE, 0);

        //3. pre-filtered environment: one mip level per roughness step
        let prefilter = GlTexture::new_cube(GL_RGB16F, PREFILTER_SIZE, GL_RGB, GL_FLOAT);
        prefilter.set_filter(GL_LINEAR_MIPMAP_LINEAR, GL_LINEAR);
        unsafe { glTexParameteri(GL_TEXTURE_CUBE_MAP, GL_TEXTURE_MAX_LEVEL, PREFILTER_MIPS - 1); }
        prefilter.generate_mipmaps(); //just to allocate the smaller levels
        let prefilter_program = program(CUBE_VERT, &glue(&[IBL_COMMON, PREFILTER_FRAG]), "Prefilter")?;
        prefilter_program.use_program();
        prefilter_program.set_i32(c"environment", 0);
        prefilter_program.set_f32(c"resolution", ENVIRONMENT_SIZE as f32);
        cubemap.bind_to(0);
        for mip in 0..PREFILTER_MIPS {
            let size = (PREFILTER_SIZE >> mip).max(1);
            prefilter_program.use_program();
            prefilter_program.set_f32(c"roughness", mip as f32 / (PREFILTER_MIPS - 1) as f32);
            render_to_cube(&prefilter_program, &cube, &fbo, &prefilter, size, mip);
        }

        //4. BRDF lookup table (doesn't depend on the environment, but it's cheap)
        let brdf = GlTexture::new_2d(GL_RG16F, BRDF_SIZE, BRDF_SIZE, GL_RG, GL_FLOAT, GL_LINEAR);
        let brdf_program = program(FULLSCREEN_VERT, &glue(&[IBL_COMMON, BRDF_FRAG]), "BRDF")?;
        fbo.bind();
        unsafe {
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, brdf.id, 0);
            glViewport(0, 0, BRDF_SIZE, BRDF_SIZE);
        }
        brdf_program.use_program();
        FullscreenTriangle::new().draw();

        for p in [irradiance_program, prefilter_program, brdf_program] {
            p.delete();
        }
        Framebuffer::bind_default();
        unsafe {
            glEnable(GL_DEPTH_TEST);
            glActiveTexture(GL_TEXTURE0);
        }

        let skybox_program = program(SKYBOX_VERT, SKYBOX_FRAG, "Skybox")?;
        skybox_program.use_program();
        skybox_program.set_i32(c"environment", 0);
        Ok(Self { cubemap, irradiance, prefilter, brdf, skybox_program, cube })
    }

    /// Draws the environment behind everything already drawn.
    pub fn draw_skybox(&self, view: Mat4, projection: Mat4, blur: f32, intensity: f32) {
        self.skybox_program.use_program();
        self.skybox_program.set_mat4(c"view", view);
        self.skybox_program.set_mat4(c"projection", projection);
        self.skybox_program.set_f32(c"blur", blur);
        self.skybox_program.set_f32(c"intensity", intensity);
        self.cubemap.bind_to(0);
        unsafe { glDepthFunc(GL_LEQUAL); } //the sky sits exactly on the far plane
        self.cube.draw();
        unsafe { glDepthFunc(GL_LESS); }
    }
}

/// Reads a Radiance .hdr (RGBE) image. Returns width, height and RGB floats, bottom row first
/// (the way OpenGL wants them).
pub fn decode_hdr(bytes: &[u8]) -> Result<(u32, u32, Vec<f32>), String> {
    let mut pos = 0;
    let mut next_line = || -> Option<&[u8]> {
        if pos >= bytes.len() {
            return None;
        }
        let start = pos;
        while pos < bytes.len() && bytes[pos] != b'\n' {
            pos += 1;
        }
        let line = &bytes[start..pos];
        pos += 1;
        Some(line)
    };

    let first = next_line().ok_or("empty file")?;
    if !first.starts_with(b"#?") {
        return Err("not a Radiance .hdr file".into());
    }
    loop {
        let line = next_line().ok_or("header never ends")?;
        if line.is_empty() {
            break;
        }
        if line.starts_with(b"FORMAT=") && line != b"FORMAT=32-bit_rle_rgbe" {
            return Err(format!("unsupported format {}", String::from_utf8_lossy(line)));
        }
    }
    let size_line = String::from_utf8_lossy(next_line().ok_or("missing size")?).into_owned();
    let parts: Vec<&str> = size_line.split_whitespace().collect();
    let (height, width) = match parts.as_slice() {
        ["-Y", h, "+X", w] => (h.parse::<usize>().map_err(|e| e.to_string())?, w.parse::<usize>().map_err(|e| e.to_string())?),
        _ => return Err(format!("unsupported orientation '{size_line}'")),
    };

    let data = &bytes[pos.min(bytes.len())..];
    let mut cursor = 0;
    let mut take = |count: usize| -> Result<&[u8], String> {
        let slice = data.get(cursor..cursor + count).ok_or("file ends early")?;
        cursor += count;
        Ok(slice)
    };

    let mut rgbe = vec![0u8; width * height * 4];
    let mut scanline = vec![0u8; width * 4];
    for y in 0..height {
        let head = take(4)?.to_vec();
        let rle = (8..=0x7fff).contains(&width) && head[0] == 2 && head[1] == 2 && head[2] & 0x80 == 0;
        if rle {
            if ((head[2] as usize) << 8 | head[3] as usize) != width {
                return Err("bad scanline width".into());
            }
            //each channel is stored separately, run-length encoded
            for channel in 0..4 {
                let mut x = 0;
                while x < width {
                    let count = take(1)?[0] as usize;
                    if count > 128 {
                        let run = count - 128;
                        let value = take(1)?[0];
                        if x + run > width {
                            return Err("run too long".into());
                        }
                        for i in 0..run {
                            scanline[(x + i) * 4 + channel] = value;
                        }
                        x += run;
                    } else {
                        if count == 0 || x + count > width {
                            return Err("bad literal run".into());
                        }
                        for (i, &value) in take(count)?.iter().enumerate() {
                            scanline[(x + i) * 4 + channel] = value;
                        }
                        x += count;
                    }
                }
            }
        } else {
            //flat pixels
            scanline[..4].copy_from_slice(&head);
            scanline[4..].copy_from_slice(take(width * 4 - 4)?);
        }
        let row = height - 1 - y; //flip: file is top row first
        rgbe[row * width * 4..(row + 1) * width * 4].copy_from_slice(&scanline);
    }

    let rgb = rgbe
        .chunks_exact(4)
        .flat_map(|p| {
            if p[3] == 0 {
                [0.0; 3]
            } else {
                let scale = 2f32.powi(p[3] as i32 - 136);
                [p[0] as f32 * scale, p[1] as f32 * scale, p[2] as f32 * scale]
            }
        })
        .collect();
    Ok((width as u32, height as u32, rgb))
}

#[cfg(test)]
mod tests {
    use super::decode_hdr;

    fn header(width: usize, height: usize) -> Vec<u8> {
        format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {height} +X {width}\n").into_bytes()
    }

    #[test]
    fn flat_pixels() {
        let mut file = header(2, 2);
        //top row: red 1.0, green 1.0 ; bottom row: blue 0.5, black
        file.extend([128, 0, 0, 129, 0, 128, 0, 129, 0, 0, 128, 128, 0, 0, 0, 0]);
        let (w, h, rgb) = decode_hdr(&file).unwrap();
        assert_eq!((w, h), (2, 2));
        //bottom row first after flipping
        assert_eq!(&rgb[0..3], &[0.0, 0.0, 0.5]);
        assert_eq!(&rgb[3..6], &[0.0, 0.0, 0.0]);
        assert_eq!(&rgb[6..9], &[1.0, 0.0, 0.0]);
        assert_eq!(&rgb[9..12], &[0.0, 1.0, 0.0]);
    }

    #[test]
    fn run_length_encoded() {
        let width = 10;
        let mut file = header(width, 1);
        file.extend([2, 2, 0, width as u8]);
        //r: run of 10 x 128
        file.extend([128 + 10, 128]);
        //g: literal 3 values then run of 7 x 0
        file.extend([3, 64, 64, 64, 128 + 7, 0]);
        //b: run of 10 x 0
        file.extend([128 + 10, 0]);
        //e: run of 10 x 129 (scale 2^-7, so 128 -> 1.0)
        file.extend([128 + 10, 129]);
        let (w, h, rgb) = decode_hdr(&file).unwrap();
        assert_eq!((w, h), (10, 1));
        assert_eq!(&rgb[0..3], &[1.0, 0.5, 0.0]);
        assert_eq!(&rgb[27..30], &[1.0, 0.0, 0.0]);
    }
}
