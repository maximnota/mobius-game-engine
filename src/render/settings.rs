//! The switches for the renderer's features.
use glam::Vec3;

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
    /// Sun (directional light) shadows reach this far from the camera, then fade out.
    pub shadow_distance: f32,
    /// The sun's shadow is split into this many maps (1-4), each further one covering more
    /// ground: sharp shadows close up and long range without a huge map.
    pub shadow_cascades: u32,
    /// 0 = even cascade sizes, 1 = each much bigger than the last (more detail close up).
    pub shadow_cascade_split: f32,
    /// Blur of shadow edges, in shadow-map texels (0 = hard).
    pub shadow_softness: f32,
    /// Multiplies the offset that stops "shadow acne" (stripes on lit surfaces). Raise it if you
    /// see stripes, lower it if shadows look detached from their objects.
    pub shadow_bias: f32,
    pub point_shadow_size: u32,
    /// Spot/point shadows stop at this distance (or the light's range if it's shorter).
    pub shadow_far: f32,

    /// Draw the environment (set with set_environment_sky / load_environment_hdr) as the background.
    pub skybox: bool,
    /// Mip level of the environment to show as background, 0 = sharp.
    pub skybox_blur: f32,
    /// Show the environment picture in its own colours rather than through the tone mapping, for
    /// pictures made to be looked at (painted skies), not photographs of real light.
    pub skybox_as_is: bool,
    /// The light where no sky is seen (under a roof), in place of the sky's and the ambient
    /// colour. None: the sky lights everything. Needs `Engine::set_sky_light`.
    pub indoor_ambient: Option<Vec3>,
    /// A sun in the sky this many degrees across, where `sun_rays_direction` points. 0 = none.
    pub sun_disc: f32,
    /// How much of the sky clouds cover (0..1), how solid they are (0..1), and their colour.
    pub cloud_cover: f32,
    pub cloud_density: f32,
    pub cloud_color: Vec3,
    /// How strongly the environment lights PBR materials.
    pub environment_intensity: f32,

    /// Fog (its colour and density are `engine.fog_color` / `fog_density`) starts this far from the camera.
    pub fog_start: f32,
    /// 0: fog is the same at every height. More: it thins out going up, pooling low down.
    pub fog_height_falloff: f32,
    /// How much the sun lights up fog when looking towards it.
    pub fog_sun_scatter: f32,
    /// Over 0, the fog is haze: lit by the sky (tinted `fog_color`) instead of one flat colour,
    /// and lying over the sky along the horizon too, higher up the bigger this is.
    pub haze: f32,
    /// The colour of the haze around the sun (as much as `fog_sun_scatter` says).
    pub haze_glow: Vec3,

    /// Smooths jagged edges (FXAA) in the final pass.
    pub antialiasing: bool,

    /// Colour grading, applied after tone mapping. 1 / 1 / 0 / white change nothing.
    pub contrast: f32,
    pub saturation: f32,
    pub brightness: f32,
    pub tint: Vec3,
    /// Darkens the corners of the screen, 0 = none.
    pub vignette: f32,

    /// Light streaming from the sun past what stands in front of it, 0 = none.
    pub sun_rays: f32,
    /// How far across the screen the rays reach (0..1).
    pub sun_rays_spread: f32,
    /// Toward the sun, in the world.
    pub sun_rays_direction: Vec3,

    /// Blurs what's nearer or further than `focus_distance` (plus or minus `in_focus_radius`)
    /// by `far_blur` and `near_blur` (0..1), as a camera lens does.
    pub depth_of_field: bool,
    pub focus_distance: f32,
    pub in_focus_radius: f32,
    pub far_blur: f32,
    pub near_blur: f32,

    /// The 3D picture's resolution as a fraction of the screen's pixels (0.25-1), scaled up to
    /// fit. Below 1 trades sharpness for speed, most of all on high-DPI screens.
    pub resolution_scale: f32,
    /// Lower `resolution_scale` by up to a third while frames take longer than the screen's
    /// refresh (Unreal's and Unity's dynamic resolution); only with `temporal_aa`, which fills
    /// the picture back in, and only while the engine paces frames itself (see Engine::pace).
    pub dynamic_resolution: bool,

    /// Print how many milliseconds each render pass takes on the GPU, once a second.
    pub gpu_timings: bool,

    /// Leave out groups of objects hidden behind others (see `render::occlusion`). Forward
    /// rendering only.
    pub occlusion_culling: bool,

    /// Temporal antialiasing (see shaders/post/taa.glsl): smoother edges than FXAA, and with
    /// `resolution_scale` under 1 it fills the picture back in to full resolution (temporal
    /// upscaling). FXAA is skipped while it's on.
    pub temporal_aa: bool,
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
            shadow_distance: 250.0,
            shadow_cascades: 4,
            shadow_cascade_split: 0.85,
            shadow_softness: 1.0,
            shadow_bias: 1.0,
            point_shadow_size: 1024,
            shadow_far: 30.0,
            skybox: true,
            skybox_blur: 0.0,
            skybox_as_is: false,
            indoor_ambient: None,
            sun_disc: 0.0,
            cloud_cover: 0.0,
            cloud_density: 0.5,
            cloud_color: Vec3::ONE,
            environment_intensity: 1.0,
            fog_start: 0.0,
            fog_height_falloff: 0.0,
            fog_sun_scatter: 0.0,
            haze: 0.0,
            haze_glow: Vec3::new(0.6, 0.4, 0.1),
            antialiasing: true,
            contrast: 1.0,
            saturation: 1.0,
            brightness: 0.0,
            tint: Vec3::ONE,
            vignette: 0.0,
            sun_rays: 0.0,
            sun_rays_spread: 0.5,
            sun_rays_direction: Vec3::new(0.4, 0.6, 0.5),
            depth_of_field: false,
            focus_distance: 50.0,
            in_focus_radius: 25.0,
            far_blur: 0.5,
            near_blur: 0.0,
            resolution_scale: 1.0,
            dynamic_resolution: true,
            gpu_timings: false,
            occlusion_culling: true,
            temporal_aa: true,
        }
    }
}
