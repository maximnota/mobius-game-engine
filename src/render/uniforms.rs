//! The uniforms that are the same for every object in a frame: camera, lights, shadows, fog...
use glam::*;

use crate::gl::ShaderProgram;
use crate::scene::{LightKind, Object};
use super::settings::RenderSettings;
use super::sky_light::SkyLightMap;
use super::shadows::ShadowFrame;

/// How many lights the lit shaders take (MAX_LIGHTS in lit/lighting.glsl).
pub const MAX_LIGHTS: usize = 32;

/// Every light's numbers, laid out as the arrays the lit shaders read.
#[derive(Default)]
pub(crate) struct LightData {
    types: Vec<i32>,
    positions: Vec<Vec3>,
    directions: Vec<Vec3>,
    cutoffs: Vec<Vec2>,
    colors: Vec<Vec3>,
    ranges: Vec<f32>,
    across: Vec<Vec3>,
    along: Vec<Vec3>,
}

impl LightData {
    pub fn gather(lights: &[&Object]) -> Self {
        let mut data = Self::default();
        for light in lights {
            //0 = point, 1 = directional, 2 = spot (matches the #defines in lit/lighting.glsl)
            let (kind, direction, cutoff) = match light.light_kind {
                LightKind::Point => (0, Vec3::ZERO, Vec2::ZERO),
                LightKind::Directional { direction } => (1, direction.normalize_or_zero(), Vec2::ZERO),
                LightKind::Spot { direction, inner_angle, outer_angle } => {
                    //the shader compares cosines, so send cos(angle) instead of the angle itself
                    let outer = outer_angle.max(inner_angle);
                    let cutoff = Vec2::new(inner_angle.to_radians().cos(), outer.to_radians().cos());
                    (2, direction.normalize_or_zero(), cutoff)
                }
            };
            data.types.push(kind);
            data.positions.push(light.transform.position);
            data.directions.push(direction);
            data.cutoffs.push(cutoff);
            data.colors.push(light.color.truncate());
            let (across, along) = light.light_panel.unwrap_or_default();
            data.across.push(across);
            data.along.push(along);
            data.ranges.push(light.light_range.min(1.0e9));
        }
        data
    }

    pub fn count(&self) -> usize {
        self.types.len()
    }
}

/// Everything a lit shader needs to know about this frame.
pub(crate) struct FrameUniforms<'a> {
    pub view: Mat4,
    pub projection: Mat4,
    pub camera_position: Vec3,
    pub ambient_color: Vec4,
    pub fog_color: Vec3,
    pub fog_density: f32,
    pub screen_size: Vec2,
    /// The environment's diffuse light, if there's one (see `environment::harmonics`).
    pub irradiance: Option<&'a [Vec3; 9]>,
    pub sky_light: Option<&'a SkyLightMap>,
    pub prefilter_max_lod: f32,
    pub settings: &'a RenderSettings,
    pub lights: &'a LightData,
    pub shadows: &'a ShadowFrame,
}

impl FrameUniforms<'_> {
    pub fn upload(&self, shader: &ShaderProgram) {
        let settings = self.settings;
        shader.use_program();
        shader.set(c"view", self.view);
        shader.set(c"projection", self.projection);
        shader.set(c"inverse_view_projection", (self.projection * self.view).inverse());
        shader.set(c"view_pos", self.camera_position);
        shader.set(c"fog_density", self.fog_density);
        shader.set(c"fog_start", settings.fog_start);
        shader.set(c"fog_height_falloff", settings.fog_height_falloff);
        self.upload_atmosphere(shader);
        shader.set(c"ambient_color", self.ambient_color);
        shader.set(c"gamma_correction", settings.gamma_correction);
        shader.set(c"blinn_phong", settings.blinn_phong);

        let lights = self.lights;
        shader.set(c"light_count", lights.count() as i32);
        shader.set(c"light_types", &lights.types);
        shader.set(c"light_positions", &lights.positions);
        shader.set(c"light_directions", &lights.directions);
        shader.set(c"light_cutoffs", &lights.cutoffs);
        shader.set(c"light_colors", &lights.colors);
        shader.set(c"light_ranges", &lights.ranges);
        shader.set(c"light_across", &lights.across);
        shader.set(c"light_along", &lights.along);

        let shadows = self.shadows;
        shader.set(c"light_shadows", &shadows.light_shadows);
        shader.set(c"shadow_matrices", &shadows.matrices);
        shader.set(c"shadow_offsets", &shadows.offsets);
        shader.set(c"point_shadow_far", &shadows.point_far);
        shader.set(c"shadow_cascades", shadows.cascades);
        shader.set(c"shadow_cascade_ends", shadows.cascade_ends);
        shader.set(c"shadow_softness", shadows.softness);

        shader.set(c"prefilter_max_lod", self.prefilter_max_lod);
        shader.set(c"environment_intensity", settings.environment_intensity);
        let sky_light = self.sky_light.zip(settings.indoor_ambient);
        shader.set(c"has_sky_light", sky_light.is_some());
        if let Some((map, indoor)) = sky_light {
            shader.set(c"sky_light_origin", map.origin);
            shader.set(c"sky_light_scale", map.scale);
            shader.set(c"sky_light_cell", map.cell);
            shader.set(c"indoor_ambient", indoor);
        }
        shader.set(c"has_ssao", settings.ssao);
        shader.set(c"screen_size", self.screen_size);
    }

    /// What lit/atmosphere.glsl reads; `shader` is in use already.
    pub fn upload_atmosphere(&self, shader: &ShaderProgram) {
        let settings = self.settings;
        shader.set(c"fog_color", self.fog_color);
        shader.set(c"fog_sun_scatter", settings.fog_sun_scatter);
        shader.set(c"haze", if self.fog_density > 0.0 { settings.haze } else { 0.0 });
        shader.set(c"haze_glow", settings.haze_glow);
        shader.set(c"to_sun", settings.sun_rays_direction.normalize_or(Vec3::Y));
        shader.set(c"hdr", settings.hdr);
        shader.set(c"tone_mapping", settings.tone_mapping as i32);
        shader.set(c"has_environment", self.irradiance.is_some());
        if let Some(irradiance) = self.irradiance {
            shader.set(c"irradiance", &irradiance[..]);
        }
    }
}
