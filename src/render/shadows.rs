//! LearnOpenGL: Shadow Mapping + Point Shadows.
//! Before the scene is drawn, each shadow-casting light draws the scene's depth from its own
//! point of view. When lighting a pixel, the shader checks if something closer to the light was there.
use glam::*;
use ogl33::*;

use super::camera::Camera;
use super::gpu::*;
use super::object::{LightKind, Object};
use super::render::RenderSettings;
use super::shader::ShaderProgram;
use super::texture::Texture;

pub const MAX_SHADOW_MAPS: usize = 4;
pub const MAX_POINT_SHADOWS: usize = 3;

const SHADOW_VERT: &str = include_str!("../shaders/post/shadow_vert.glsl");
const SHADOW_FRAG: &str = include_str!("../shaders/post/shadow_frag.glsl");

/// What the lit shaders need to know about this frame's shadows.
#[derive(Default)]
pub(crate) struct ShadowFrame {
    /// One per light: -1 for none, else the index into the maps (dir/spot) or cubes (point).
    pub light_shadows: Vec<i32>,
    pub matrices: Vec<Mat4>,
    pub offsets: Vec<Vec2>,
    pub point_far: Vec<f32>,
}

pub(crate) struct Shadows {
    program: ShaderProgram,
    fbo: Framebuffer,
    pub maps: Option<GlTexture>,
    map_size: i32,
    pub cubes: Vec<GlTexture>,
    cube_size: i32,
}

/// The direction and "up" for each cubemap face, in the order OpenGL numbers them (+X, -X, +Y, -Y, +Z, -Z).
pub(crate) const CUBE_FACES: [(Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::NEG_Y),
    (Vec3::NEG_X, Vec3::NEG_Y),
    (Vec3::Y, Vec3::Z),
    (Vec3::NEG_Y, Vec3::NEG_Z),
    (Vec3::Z, Vec3::NEG_Y),
    (Vec3::NEG_Z, Vec3::NEG_Y),
];

fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
    glam::camera::rh::view::look_at_mat4(eye, target, up)
}

fn up_for(direction: Vec3) -> Vec3 {
    if direction.normalize_or_zero().y.abs() > 0.99 { Vec3::Z } else { Vec3::Y }
}

impl Shadows {
    pub fn new() -> Result<Self, String> {
        let program = ShaderProgram::from_vert_frag(SHADOW_VERT, SHADOW_FRAG)
            .map_err(|e| format!("Shadow shader: {e}"))?;
        program.use_program();
        program.set_i32(c"the_texture", 0);
        Ok(Self { program, fbo: Framebuffer::new(), maps: None, map_size: 0, cubes: Vec::new(), cube_size: 0 })
    }

    fn ensure_textures(&mut self, settings: &RenderSettings, map_count: usize, cube_count: usize) {
        let map_size = settings.shadow_map_size.clamp(64, 8192) as i32;
        if map_count > 0 && (self.maps.is_none() || self.map_size != map_size) {
            self.maps = None;
            let maps = GlTexture::new_2d_array(GL_DEPTH_COMPONENT24, map_size, MAX_SHADOW_MAPS as i32, GL_DEPTH_COMPONENT, GL_FLOAT);
            maps.set_filter(GL_LINEAR, GL_LINEAR);
            maps.set_shadow_compare();
            self.maps = Some(maps);
            self.map_size = map_size;
        }

        let cube_size = settings.point_shadow_size.clamp(64, 4096) as i32;
        if self.cube_size != cube_size {
            self.cubes.clear();
            self.cube_size = cube_size;
        }
        while self.cubes.len() < cube_count {
            let cube = GlTexture::new_cube(GL_DEPTH_COMPONENT24, cube_size, GL_DEPTH_COMPONENT, GL_FLOAT);
            cube.set_filter(GL_LINEAR, GL_LINEAR);
            cube.set_shadow_compare();
            self.cubes.push(cube);
        }
    }

    fn draw_casters(&self, objects: &[Object], textures: &[Texture]) {
        for object in objects.iter().filter(|o| o.visible && o.cast_shadows && !o.light && o.has_mesh()) {
            object.draw(&self.program, &textures[object.texture.0]);
        }
    }

    /// Draws every shadow map this frame needs and says which light uses which.
    pub fn render(&mut self, settings: &RenderSettings, camera: &Camera, lights: &[&Object], objects: &[Object], textures: &[Texture]) -> ShadowFrame {
        let mut frame = ShadowFrame { light_shadows: vec![-1; lights.len()], ..Default::default() };
        if !settings.shadows {
            return frame;
        }

        //hand out the slots first
        let (mut maps_used, mut cubes_used) = (0, 0);
        for (i, light) in lights.iter().enumerate() {
            if !light.light_shadows {
                continue;
            }
            match light.light_kind {
                LightKind::Point if cubes_used < MAX_POINT_SHADOWS => {
                    frame.light_shadows[i] = cubes_used as i32;
                    cubes_used += 1;
                }
                LightKind::Directional { .. } | LightKind::Spot { .. } if maps_used < MAX_SHADOW_MAPS => {
                    frame.light_shadows[i] = maps_used as i32;
                    maps_used += 1;
                }
                _ => {}
            }
        }
        if maps_used == 0 && cubes_used == 0 {
            return frame;
        }
        self.ensure_textures(settings, maps_used, cubes_used);

        self.program.use_program();
        self.fbo.bind();
        self.fbo.set_draw_buffers(0);
        unsafe {
            glEnable(GL_DEPTH_TEST);
            //nudge depths away from the light a little: less shadow acne
            glEnable(GL_POLYGON_OFFSET_FILL);
            glPolygonOffset(1.5, 2.0);
        }

        frame.matrices = vec![Mat4::IDENTITY; MAX_SHADOW_MAPS];
        frame.offsets = vec![Vec2::ZERO; MAX_SHADOW_MAPS];
        frame.point_far = vec![1.0; MAX_POINT_SHADOWS];

        for (i, light) in lights.iter().enumerate() {
            let slot = frame.light_shadows[i];
            if slot < 0 {
                continue;
            }
            let slot = slot as usize;
            match light.light_kind {
                LightKind::Directional { direction } => {
                    let (matrix, offset) = directional_matrix(direction, camera, settings.shadow_distance, self.map_size);
                    self.render_map(slot, matrix, objects, textures);
                    frame.matrices[slot] = matrix;
                    frame.offsets[slot] = offset;
                }
                LightKind::Spot { direction, outer_angle, inner_angle } => {
                    let position = light.transform.position;
                    let fov = (outer_angle.max(inner_angle) * 2.0 + 4.0).clamp(1.0, 170.0);
                    let far = light.light_range.min(settings.shadow_far).max(0.2);
                    let projection = glam::camera::rh::proj::opengl::perspective(fov.to_radians(), 1.0, 0.05, far);
                    let view = look_at(position, position + direction, up_for(direction));
                    let matrix = projection * view;
                    self.render_map(slot, matrix, objects, textures);
                    frame.matrices[slot] = matrix;
                    //a texel gets bigger the further it is from the light
                    let texel_per_distance = 2.0 * (fov.to_radians() / 2.0).tan() / self.map_size as f32;
                    frame.offsets[slot] = Vec2::new(0.0, texel_per_distance * 1.5);
                }
                LightKind::Point => {
                    let far = light.light_range.min(settings.shadow_far).max(0.2);
                    self.render_cube(slot, light.transform.position, far, objects, textures);
                    frame.point_far[slot] = far;
                }
            }
        }

        unsafe { glDisable(GL_POLYGON_OFFSET_FILL); }
        Framebuffer::bind_default();
        frame
    }

    fn render_map(&self, layer: usize, matrix: Mat4, objects: &[Object], textures: &[Texture]) {
        let Some(maps) = &self.maps else { return };
        unsafe {
            glFramebufferTextureLayer(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, maps.id, 0, layer as GLint);
            glViewport(0, 0, self.map_size, self.map_size);
            glClear(GL_DEPTH_BUFFER_BIT);
        }
        self.program.set_mat4(c"light_space", matrix);
        self.program.set_i32(c"linear_depth", 0);
        self.draw_casters(objects, textures);
    }

    fn render_cube(&self, slot: usize, position: Vec3, far: f32, objects: &[Object], textures: &[Texture]) {
        let cube = &self.cubes[slot];
        let projection = glam::camera::rh::proj::opengl::perspective(90f32.to_radians(), 1.0, 0.05, far);
        self.program.set_i32(c"linear_depth", 1);
        self.program.set_vec3(c"light_pos", position);
        self.program.set_f32(c"far_plane", far);
        unsafe { glViewport(0, 0, self.cube_size, self.cube_size); }
        //six ordinary 90 degree shadow maps, one per face (LearnOpenGL does this with a geometry shader)
        for (face, (direction, up)) in CUBE_FACES.into_iter().enumerate() {
            unsafe {
                glFramebufferTexture2D(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, GL_TEXTURE_CUBE_MAP_POSITIVE_X + face as GLenum, cube.id, 0);
                glClear(GL_DEPTH_BUFFER_BIT);
            }
            self.program.set_mat4(c"light_space", projection * look_at(position, position + direction, up));
            self.draw_casters(objects, textures);
        }
    }
}

/// An orthographic box around the camera, looking along the light. Its centre snaps to whole
/// shadow-map texels so shadow edges don't shimmer when the camera moves.
fn directional_matrix(direction: Vec3, camera: &Camera, distance: f32, size: i32) -> (Mat4, Vec2) {
    let direction = direction.normalize_or(Vec3::NEG_Y);
    let distance = distance.max(0.5);
    let view = look_at(Vec3::ZERO, direction, up_for(direction));
    let center = camera.position + camera.front * distance * 0.5;
    let mut c = view.transform_point3(center);
    let texel = 2.0 * distance / size as f32;
    c.x = (c.x / texel).floor() * texel;
    c.y = (c.y / texel).floor() * texel;
    //depth covers 3x the distance towards the light (for tall casters) and 1x past the centre
    let projection = glam::camera::rh::proj::opengl::orthographic(
        c.x - distance, c.x + distance,
        c.y - distance, c.y + distance,
        -(c.z + distance * 3.0), -(c.z - distance),
    );
    (projection * view, Vec2::new(texel * 1.5, 0.0))
}
