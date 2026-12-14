//! Every shader the engine uses, in one place. The GLSL itself lives in the `shaders/` folder
//! and is baked into the program with include_str!, so the game doesn't need the files at runtime.
use std::ffi::CStr;

use crate::gl::ShaderProgram;

macro_rules! shader {
    ($path:literal) => {
        include_str!(concat!("../../shaders/", $path))
    };
}

/// Every mesh drawn by the engine goes through this vertex shader (lit, text, prepass, splash...).
pub(crate) const MESH_VERT: &str = shader!("mesh_vert.glsl");

//lit/: the default material shader, glued together from parts (see `glue`)
pub(crate) const LIT_COMMON: &str = shader!("lit/common.glsl");
pub(crate) const LIT_SURFACE: &str = shader!("lit/surface.glsl");
pub(crate) const LIT_LIGHTING: &str = shader!("lit/lighting.glsl");
pub(crate) const LIT_ATMOSPHERE: &str = shader!("lit/atmosphere.glsl");
pub(crate) const LIT_FORWARD: &str = shader!("lit/forward.glsl");
pub(crate) const LIT_EFFECT_VERT: &str = shader!("lit/effect_vert.glsl");
pub(crate) const EFFECT_FRAG: &str = shader!("lit/effect_frag.glsl");
pub(crate) const LIT_DECAL: &str = shader!("lit/decal.glsl");
pub(crate) const TAA_FRAG: &str = shader!("post/taa.glsl");
pub(crate) const LIT_GBUFFER: &str = shader!("lit/gbuffer.glsl");
pub(crate) const LIT_DEFERRED: &str = shader!("lit/deferred.glsl");
pub(crate) const LIT_PREPASS: &str = shader!("lit/prepass.glsl");

//post/: fullscreen passes
pub(crate) const FULLSCREEN_VERT: &str = shader!("post/fullscreen_vert.glsl");
pub(crate) const BRIGHT_FRAG: &str = shader!("post/bright.glsl");
pub(crate) const BLUR_FRAG: &str = shader!("post/blur.glsl");
pub(crate) const COMPOSITE_FRAG: &str = shader!("post/composite.glsl");
pub(crate) const SSAO_FRAG: &str = shader!("post/ssao.glsl");
pub(crate) const SSAO_BLUR_FRAG: &str = shader!("post/ssao_blur.glsl");

//shadow/: depth from a light's point of view
pub(crate) const SHADOW_VERT: &str = shader!("shadow/depth_vert.glsl");
pub(crate) const SHADOW_FRAG: &str = shader!("shadow/depth_frag.glsl");

//environment/: image based lighting
pub(crate) const CUBE_VERT: &str = shader!("environment/cube_vert.glsl");
pub(crate) const EQUIRECT_FRAG: &str = shader!("environment/equirect.glsl");
pub(crate) const SKY_FRAG: &str = shader!("environment/sky.glsl");

//ui/: the 2D overlay
pub(crate) const OVERLAY_VERT: &str = shader!("ui/overlay_vert.glsl");
pub(crate) const OVERLAY_FRAG: &str = shader!("ui/overlay_frag.glsl");
pub(crate) const GRID_FRAG: &str = shader!("ui/grid_frag.glsl");
pub(crate) const IRRADIANCE_FRAG: &str = shader!("environment/irradiance.glsl");
pub(crate) const IBL_COMMON: &str = shader!("environment/ibl_common.glsl");
pub(crate) const PREFILTER_FRAG: &str = shader!("environment/prefilter.glsl");
pub(crate) const SKYBOX_VERT: &str = shader!("environment/skybox_vert.glsl");
pub(crate) const SKYBOX_FRAG: &str = shader!("environment/skybox_frag.glsl");

//ui/
pub(crate) const TEXT_FRAG: &str = shader!("ui/text_frag.glsl");
pub(crate) const PLAIN_FRAG: &str = shader!("ui/plain_frag.glsl");
pub(crate) const OUTLINE_FRAG: &str = shader!("ui/outline_frag.glsl");
pub(crate) const SPLASH_FRAG: &str = shader!("ui/splash_frag.glsl");

/// GLSL has no #include, so the lit shaders are glued together from parts.
pub(crate) fn glue(parts: &[&str]) -> String {
    let mut source = String::from("#version 330 core\n");
    for part in parts {
        source.push_str(part);
        source.push('\n');
    }
    source
}

/// The default lit shader, drawn forward.
pub(crate) fn forward_frag_source() -> String {
    glue(&[LIT_COMMON, LIT_SURFACE, LIT_ATMOSPHERE, LIT_LIGHTING, LIT_FORWARD])
}

/// Compiles a program and puts `name` in front of any error.
pub(crate) fn program(vert: &str, frag: &str, name: &str) -> Result<ShaderProgram, String> {
    ShaderProgram::from_vert_frag(vert, frag).map_err(|e| format!("{name} shader: {e}"))
}

/// A texture unit for each sampler. Units never change, so they're set once when a program is
/// made, and the right texture is bound to each unit before drawing.
pub(crate) type Units = [(&'static CStr, i32)];

pub(crate) fn assign_units(shader: &ShaderProgram, units: &Units) {
    shader.use_program();
    for &(name, unit) in units {
        shader.set(name, unit);
    }
}

/// The units every sampler in the lit shaders reads from.
pub(crate) const LIGHTING_UNITS: [(&CStr, i32); 16] = [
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
    (c"sky_light_map", 12),
    (c"prefilter_map", 13),
    (c"decal_buffer", 14),
    (c"ssao_map", 15),
];
/// The first unit of the scene-wide textures (shadows, environment, SSAO); below it are the material's.
pub(crate) const FIRST_SCENE_UNIT: usize = 8;

pub(crate) const GBUFFER_UNITS: [(&CStr, i32); 6] = [
    (c"g_normal", 0),
    (c"g_albedo", 1),
    (c"g_material", 2),
    (c"g_emission", 3),
    (c"g_ambient", 4),
    (c"g_depth", 5),
];
