//! LearnOpenGL: Shadow Mapping + Point Shadows.
//! Before the scene is drawn, each shadow-casting light draws the scene's depth from its own
//! point of view. When lighting a pixel, the shader checks if something closer to the light was there.
use glam::*;
use ogl33::*;

use crate::gl::*;
use crate::scene::{Camera, Frustum, LightKind, Object};
use super::shaders::{program, SHADOW_FRAG, SHADOW_VERT};
use super::RenderSettings;
use super::batch::Instancer;

/// Layers in the shadow map stack, shared by sun cascades and spot lights.
pub const MAX_SHADOW_MAPS: usize = 8;
pub const MAX_CASCADES: usize = 4;
pub const MAX_POINT_SHADOWS: usize = 3;

/// What the lit shaders need to know about this frame's shadows.
#[derive(Default)]
pub(crate) struct ShadowFrame {
    /// One per light: -1 for none, else the index into the maps (dir/spot) or cubes (point).
    pub light_shadows: Vec<i32>,
    pub matrices: Vec<Mat4>,
    pub offsets: Vec<Vec2>,
    pub point_far: Vec<f32>,
    /// How many layers each sun's shadow is split into, and where (distance from the camera)
    /// each one ends.
    pub cascades: i32,
    pub cascade_ends: Vec4,
    pub softness: f32,
}

pub(crate) struct Shadows {
    program: ShaderProgram,
    fbo: Framebuffer,
    pub maps: Option<Texture>,
    map_size: i32,
    pub cubes: Vec<Texture>,
    cube_size: i32,
    frame: u64,
    instancer: Instancer,
    /// What each layer of `maps` and each cube holds now, so a shadow map is only redrawn when
    /// its view moved or something in it changed (cached shadows, the way Unity's HDRP, Godot's
    /// shadow atlas and Unreal's virtual shadow maps keep still shadows from frame to frame).
    layers: [Option<Cached>; MAX_SHADOW_MAPS],
    cube_cache: Vec<Option<CachedCube>>,
    /// Every object as shadows last saw it, to find what changed since.
    seen: Vec<Caster>,
}

/// A shadow map as drawn: the light's direction (for a sun), the matrix it was drawn with, and
/// whether something it shows has changed since.
#[derive(Clone, Copy)]
struct Cached {
    direction: Vec3,
    matrix: Mat4,
    stale: bool,
}

#[derive(Clone, Copy)]
struct CachedCube {
    position: Vec3,
    far: f32,
    stale: bool,
}

/// What of an object can change its shadow.
#[derive(Clone, Copy, PartialEq)]
struct Caster {
    casts: bool,
    mesh: usize,
    texture: usize,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
}

impl Caster {
    fn of(o: &Object) -> Self {
        let casts = o.visible && o.cast_shadows && !o.light && o.has_mesh();
        let mesh = if o.has_mesh() { std::rc::Rc::as_ptr(o.mesh()) as usize } else { 0 };
        Self { casts, mesh, texture: o.texture.0, position: o.transform.position, rotation: o.transform.rotation, scale: o.transform.scale }
    }

    /// Where it was or is, as a sphere, if it casts a shadow.
    fn sphere(&self) -> Option<(Vec3, f32)> {
        //the mesh fits the unit box, so this sphere holds it however it's turned
        self.casts.then(|| (self.position, self.scale.abs().max_element() * 0.87))
    }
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
        let program = program(SHADOW_VERT, SHADOW_FRAG, "Shadow")?;
        program.use_program();
        program.set(c"the_texture", 0);
        Ok(Self { program, fbo: Framebuffer::new(), maps: None, map_size: 0, cubes: Vec::new(), cube_size: 0, frame: 0, instancer: Instancer::new()?, layers: [None; MAX_SHADOW_MAPS], cube_cache: Vec::new(), seen: Vec::new() })
    }

    fn ensure_textures(&mut self, settings: &RenderSettings, map_count: usize, cube_count: usize) {
        let map_size = settings.shadow_map_size.clamp(64, 8192) as i32;
        if map_count > 0 && (self.maps.is_none() || self.map_size != map_size) {
            self.maps = None;
            let maps = Texture::new_2d_array(GL_DEPTH_COMPONENT24, map_size, MAX_SHADOW_MAPS as i32, GL_DEPTH_COMPONENT, GL_FLOAT);
            maps.set_filter(GL_LINEAR, GL_LINEAR);
            maps.set_shadow_compare();
            self.maps = Some(maps);
            self.map_size = map_size;
            self.layers = [None; MAX_SHADOW_MAPS];
        }

        let cube_size = settings.point_shadow_size.clamp(64, 4096) as i32;
        if self.cube_size != cube_size {
            self.cubes.clear();
            self.cube_cache.clear();
            self.cube_size = cube_size;
        }
        while self.cubes.len() < cube_count {
            let cube = Texture::new_cube(GL_DEPTH_COMPONENT24, cube_size, GL_DEPTH_COMPONENT, GL_FLOAT);
            cube.set_filter(GL_LINEAR, GL_LINEAR);
            cube.set_shadow_compare();
            self.cubes.push(cube);
            self.cube_cache.push(None);
        }
    }

    /// Finds the objects whose shadow changed since last frame and marks every cached map that
    /// shows where they were or are as needing a redraw.
    fn mark_changes(&mut self, objects: &[Object]) {
        let mut moved: Vec<(Vec3, f32)> = Vec::new();
        let everything = self.seen.len() != objects.len();
        if everything {
            self.seen = objects.iter().map(Caster::of).collect();
        } else {
            for (seen, o) in self.seen.iter_mut().zip(objects) {
                let now = Caster::of(o);
                if *seen != now {
                    moved.extend(seen.sphere());
                    moved.extend(now.sphere());
                    *seen = now;
                }
            }
        }
        if !everything && moved.is_empty() {
            return;
        }
        for cache in self.layers.iter_mut().flatten() {
            let view = Frustum::from_matrix(cache.matrix);
            cache.stale |= everything || moved.iter().any(|&(c, r)| view.sees_sphere_ignoring_near(c, r));
        }
        for cache in self.cube_cache.iter_mut().flatten() {
            cache.stale |= everything || moved.iter().any(|&(c, r)| c.distance(cache.position) < cache.far + r);
        }
    }

    /// Draws the objects that cast shadows and are inside the light's view (`matrix`). With
    /// `toward_light`, things between the light and the view still count (a sun's view box
    /// doesn't reach up to the sun, but tall things above it still shade what's in it).
    fn draw_casters(program: &ShaderProgram, instancer: &mut Instancer, objects: &[Object], textures: &[Texture], matrix: Mat4, toward_light: bool, min_radius: f32) {
        let view = Frustum::from_matrix(matrix);
        let casters = objects.iter().enumerate()
            .filter(|(_, o)| o.visible && o.cast_shadows && !o.light && o.has_mesh())
            .filter(|(_, o)| {
                let (centre, radius) = o.bounding_sphere();
                //too small to make a shadow this map can show?
                radius >= min_radius && if toward_light { view.sees_sphere_ignoring_near(centre, radius) } else { view.sees_sphere(centre, radius) }
            })
            .map(|(i, _)| i);
        //every caster with the same mesh and texture in one draw
        let batches = instancer.build(objects, casters, false);
        for batch in &batches {
            instancer.draw(objects, batch, program, &textures[objects[batch.object].texture.0]);
        }
    }

    /// Draws every shadow map this frame needs and says which light uses which.
    pub fn render(&mut self, settings: &RenderSettings, camera: &Camera, aspect: f32, lights: &[&Object], objects: &[Object], textures: &[Texture]) -> ShadowFrame {
        let mut frame = ShadowFrame { light_shadows: vec![-1; lights.len()], ..Default::default() };
        let cascades = settings.shadow_cascades.clamp(1, MAX_CASCADES as u32) as usize;
        let ends = cascade_ends(camera.near.clamp(0.01, 0.5), settings.shadow_distance.max(1.0), cascades, settings.shadow_cascade_split.clamp(0.0, 1.0));
        frame.cascades = cascades as i32;
        frame.cascade_ends = Vec4::from_array(std::array::from_fn(|i| ends.get(i).copied().unwrap_or(f32::MAX)));
        frame.softness = settings.shadow_softness.clamp(0.0, 8.0);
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
                LightKind::Directional { .. } if maps_used + cascades <= MAX_SHADOW_MAPS => {
                    frame.light_shadows[i] = maps_used as i32;
                    maps_used += cascades;
                }
                LightKind::Spot { .. } if maps_used < MAX_SHADOW_MAPS => {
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
        self.mark_changes(objects);

        self.program.use_program();
        self.fbo.bind();
        self.fbo.set_draw_buffers(0);
        unsafe {
            glEnable(GL_DEPTH_TEST);
            //nudge depths away from the light a little: less shadow acne
            glEnable(GL_POLYGON_OFFSET_FILL);
            glPolygonOffset(1.5, 2.0);
            //things between the sun and a cascade's box are squashed onto its near side instead of cut off
            #[cfg(not(target_os = "emscripten"))]
            glEnable(GL_DEPTH_CLAMP);
        }

        self.frame += 1;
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
                    //(steady however far out the camera's near side is, so shadows don't shift with it)
                    let mut start = camera.near.clamp(0.01, 0.5);
                    for (c, &end) in ends.iter().enumerate() {
                        let layer = slot + c;
                        let (mut matrix, texel) = cascade_matrix(direction, camera, aspect, start, end, self.map_size);
                        //the far cascades (lots of objects, little detail) take turns: each is
                        //redrawn every other frame, the one skipped keeps last frame's picture
                        let skip = c >= 2 && (self.frame + c as u64) % 2 == 0;
                        match self.layers[layer] {
                            //nothing changed: last frame's map is still right
                            Some(old) if !old.stale && old.matrix == matrix => {}
                            Some(old) if skip && old.direction == direction => matrix = old.matrix,
                            _ => {
                                //anything under ~2 texels across can't cast a shadow worth seeing here
                                let min_radius = if c == 0 { 0.0 } else { texel };
                                self.render_map(layer, matrix, objects, textures, min_radius);
                                self.layers[layer] = Some(Cached { direction, matrix, stale: false });
                            }
                        }
                        frame.matrices[layer] = matrix;
                        frame.offsets[layer] = Vec2::new(texel * 1.5 * settings.shadow_bias, 0.0);
                        start = end;
                    }
                }
                LightKind::Spot { direction, outer_angle, inner_angle } => {
                    let position = light.transform.position;
                    let fov = (outer_angle.max(inner_angle) * 2.0 + 4.0).clamp(1.0, 170.0);
                    let far = light.light_range.min(settings.shadow_far).max(0.2);
                    let projection = glam::camera::rh::proj::opengl::perspective(fov.to_radians(), 1.0, 0.05, far);
                    let view = look_at(position, position + direction, up_for(direction));
                    let matrix = projection * view;
                    if !self.layers[slot].is_some_and(|old| !old.stale && old.matrix == matrix) {
                        self.render_map(slot, matrix, objects, textures, 0.0);
                        self.layers[slot] = Some(Cached { direction, matrix, stale: false });
                    }
                    frame.matrices[slot] = matrix;
                    //a texel gets bigger the further it is from the light
                    let texel_per_distance = 2.0 * (fov.to_radians() / 2.0).tan() / self.map_size as f32;
                    frame.offsets[slot] = Vec2::new(0.0, texel_per_distance * 1.5 * settings.shadow_bias);
                }
                LightKind::Point => {
                    let far = light.light_range.min(settings.shadow_far).max(0.2);
                    let position = light.transform.position;
                    let kept = self.cube_cache[slot].is_some_and(|old| !old.stale && old.position == position && old.far == far);
                    if !kept {
                        self.render_cube(slot, position, far, objects, textures);
                        self.cube_cache[slot] = Some(CachedCube { position, far, stale: false });
                    }
                    frame.point_far[slot] = far;
                }
            }
        }

        unsafe {
            glDisable(GL_POLYGON_OFFSET_FILL);
            #[cfg(not(target_os = "emscripten"))]
            glDisable(GL_DEPTH_CLAMP);
        }
        Framebuffer::bind_default();
        frame
    }

    fn render_map(&mut self, layer: usize, matrix: Mat4, objects: &[Object], textures: &[Texture], min_radius: f32) {
        let Some(maps) = &self.maps else { return };
        unsafe {
            glFramebufferTextureLayer(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, maps.id, 0, layer as GLint);
            glViewport(0, 0, self.map_size, self.map_size);
            glClear(GL_DEPTH_BUFFER_BIT);
        }
        self.program.set(c"light_space", matrix);
        self.program.set(c"linear_depth", false);
        Self::draw_casters(&self.program, &mut self.instancer, objects, textures, matrix, true, min_radius);
    }

    fn render_cube(&mut self, slot: usize, position: Vec3, far: f32, objects: &[Object], textures: &[Texture]) {
        let cube = self.cubes[slot].id;
        let projection = glam::camera::rh::proj::opengl::perspective(90f32.to_radians(), 1.0, 0.05, far);
        self.program.set(c"linear_depth", true);
        self.program.set(c"light_pos", position);
        self.program.set(c"far_plane", far);
        unsafe { glViewport(0, 0, self.cube_size, self.cube_size); }
        //six ordinary 90 degree shadow maps, one per face (LearnOpenGL does this with a geometry shader)
        for (face, (direction, up)) in CUBE_FACES.into_iter().enumerate() {
            unsafe {
                glFramebufferTexture2D(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, GL_TEXTURE_CUBE_MAP_POSITIVE_X + face as GLenum, cube, 0);
                glClear(GL_DEPTH_BUFFER_BIT);
            }
            let matrix = projection * look_at(position, position + direction, up);
            self.program.set(c"light_space", matrix);
            Self::draw_casters(&self.program, &mut self.instancer, objects, textures, matrix, false, 0.0);
        }
    }
}

/// Where each cascade ends. Each one covers more than the last: a mix of even steps and
/// steps growing by the same ratio (`split` 0 = even, 1 = ratio), so nearby shadows get most detail.
fn cascade_ends(near: f32, far: f32, count: usize, split: f32) -> Vec<f32> {
    (1..=count)
        .map(|i| {
            let t = i as f32 / count as f32;
            let even = near + (far - near) * t;
            let ratio = near * (far / near).powf(t);
            even + (ratio - even) * split
        })
        .collect()
}

/// An orthographic box around the part of the camera's view between `start` and `end`, looking
/// along the light. The box is a sphere's size, so it doesn't change as the camera turns, and its
/// centre snaps to whole shadow-map texels: shadow edges don't shimmer when the camera moves.
fn cascade_matrix(direction: Vec3, camera: &Camera, aspect: f32, start: f32, end: f32, size: i32) -> (Mat4, f32) {
    let direction = direction.normalize_or(Vec3::NEG_Y);
    let front = camera.front.normalize_or(Vec3::NEG_Z);
    let right = front.cross(camera.up).normalize_or(Vec3::X);
    let up = right.cross(front);
    let half = |d: f32| match camera.orthographic {
        Some(height) => Vec2::new(height * 0.5 * aspect, height * 0.5),
        None => {
            let y = (camera.fov.to_radians() * 0.5).tan() * d;
            Vec2::new(y * aspect, y)
        }
    };
    let mut corners = Vec::with_capacity(8);
    for d in [start, end] {
        let h = half(d);
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            corners.push(camera.position + front * d + right * (h.x * sx) + up * (h.y * sy));
        }
    }
    let centre = corners.iter().copied().sum::<Vec3>() / 8.0;
    let radius = corners.iter().map(|c| c.distance(centre)).fold(0.0, f32::max);
    let radius = (radius * 16.0).ceil() / 16.0; //steady size, no flicker from rounding

    let view = look_at(Vec3::ZERO, direction, up_for(direction));
    let mut c = view.transform_point3(centre);
    let texel = 2.0 * radius / size as f32;
    c.x = (c.x / texel).floor() * texel;
    c.y = (c.y / texel).floor() * texel;
    //depth too, in coarser steps: moving the camera a little then leaves the box exactly where
    //it was, and the cached map can be used again
    c.z = (c.z / (texel * 16.0)).floor() * (texel * 16.0);
    //reach back towards the light for tall casters (desktop also squashes anything beyond onto it)
    let back = radius * 2.0 + 100.0;
    let projection = glam::camera::rh::proj::opengl::orthographic(
        c.x - radius, c.x + radius,
        c.y - radius, c.y + radius,
        -(c.z + radius + back), -(c.z - radius),
    );
    (projection * view, texel)
}
