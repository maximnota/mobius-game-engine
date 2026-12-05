//! The switches for the renderer's features.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToneMapping {
    //the numbers are what post/composite.glsl's tone_mapping uniform expects
    /// color / (color + 1): simple, a bit flat.
    Reinhard = 0,
    /// 1 - exp(-color * exposure): LearnOpenGL's exposure tone mapping.
    Exposure = 1,
    /// Filmic curve with more contrast.
    Aces = 2,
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
