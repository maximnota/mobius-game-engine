use glam::Vec3;

use super::TextureId;

/// Which lighting model a surface uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shading {
    //the numbers are what the lit shaders' material.shading expects (SHADING_* in lit/common.glsl)
    /// The classic ambient + diffuse + specular model (Blinn-Phong unless `render.blinn_phong` is off).
    /// Uses `ambient`, `specular`, `shininess` and `specular_map`.
    Phong = 0,
    /// Physically based (metallic/roughness, Cook-Torrance). Uses `metallic`, `roughness`, `ao`
    /// and their maps, and the environment for ambient light if one is set.
    /// Looks right with `render.hdr` and `render.gamma_correction` turned on.
    Pbr = 1,
    /// Just its colour, no lighting (light objects are drawn this way automatically).
    Unlit = 2,
}

/// How a surface reacts to light (LearnOpenGL: Materials, Lighting maps, Normal/Parallax mapping, PBR).
/// The diffuse/albedo part is the object's `texture` tinted by its `color`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub shading: Shading,
    /// How much of the scene's ambient light the surface reflects. `None` uses the object's color.
    pub ambient: Option<Vec3>,
    /// Colour and strength of the specular highlight.
    pub specular: Vec3,
    /// Higher means a smaller, sharper highlight (LearnOpenGL uses 32).
    pub shininess: f32,
    /// Texture whose rgb scales `specular` per texel, so parts of a surface can be shiny and others dull.
    pub specular_map: Option<TextureId>,
    /// Texture that glows by itself, ignoring lights.
    pub emission_map: Option<TextureId>,
    pub emission_strength: f32,

    /// Tangent-space normal map (the usual blue-ish texture) for bumpy detail without extra triangles.
    pub normal_map: Option<TextureId>,
    /// Depth map for parallax occlusion mapping: white = deepest. Makes flat surfaces look carved in.
    pub depth_map: Option<TextureId>,
    /// How deep the depth map goes, in texture units (0.05 - 0.1 is typical).
    pub parallax_scale: f32,

    /// PBR: 0 = non-metal, 1 = metal.
    pub metallic: f32,
    /// PBR: 0 = mirror smooth, 1 = completely rough.
    pub roughness: f32,
    /// PBR: how much ambient light reaches the surface (1 = all of it).
    pub ao: f32,
    /// PBR maps; when set they replace the plain number (the red channel is read).
    pub metallic_map: Option<TextureId>,
    pub roughness_map: Option<TextureId>,
    pub ao_map: Option<TextureId>,
}

impl Material {
    /// A physically based material with the given metallic and roughness.
    pub fn pbr(metallic: f32, roughness: f32) -> Self {
        Self { shading: Shading::Pbr, metallic, roughness, ..Self::default() }
    }
}

impl Default for Material {
    fn default() -> Self {
        Self {
            shading: Shading::Phong,
            ambient: None,
            specular: Vec3::splat(0.5),
            shininess: 32.0,
            specular_map: None,
            emission_map: None,
            emission_strength: 1.0,
            normal_map: None,
            depth_map: None,
            parallax_scale: 0.08,
            metallic: 0.0,
            roughness: 0.5,
            ao: 1.0,
            metallic_map: None,
            roughness_map: None,
            ao_map: None,
        }
    }
}

/// The classic OpenGL material table that LearnOpenGL's Materials chapter uses.
/// They're tuned for a white light and a white ambient_color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MaterialPreset {
    Emerald, Jade, Obsidian, Pearl, Ruby, Turquoise,
    Brass, Bronze, Chrome, Copper, Gold, Silver,
    BlackPlastic, CyanPlastic, GreenPlastic, RedPlastic, WhitePlastic, YellowPlastic,
    BlackRubber, CyanRubber, GreenRubber, RedRubber, WhiteRubber, YellowRubber,
}

impl MaterialPreset {
    pub const ALL: [MaterialPreset; 24] = {
        use MaterialPreset::*;
        [
            Emerald, Jade, Obsidian, Pearl, Ruby, Turquoise,
            Brass, Bronze, Chrome, Copper, Gold, Silver,
            BlackPlastic, CyanPlastic, GreenPlastic, RedPlastic, WhitePlastic, YellowPlastic,
            BlackRubber, CyanRubber, GreenRubber, RedRubber, WhiteRubber, YellowRubber,
        ]
    };

    /// (ambient, diffuse, specular, shininess)
    pub(crate) fn values(self) -> ([f32; 3], [f32; 3], [f32; 3], f32) {
        use MaterialPreset::*;
        match self {
            Emerald => ([0.0215, 0.1745, 0.0215], [0.07568, 0.61424, 0.07568], [0.633, 0.727811, 0.633], 0.6),
            Jade => ([0.135, 0.2225, 0.1575], [0.54, 0.89, 0.63], [0.316228, 0.316228, 0.316228], 0.1),
            Obsidian => ([0.05375, 0.05, 0.06625], [0.18275, 0.17, 0.22525], [0.332741, 0.328634, 0.346435], 0.3),
            Pearl => ([0.25, 0.20725, 0.20725], [1.0, 0.829, 0.829], [0.296648, 0.296648, 0.296648], 0.088),
            Ruby => ([0.1745, 0.01175, 0.01175], [0.61424, 0.04136, 0.04136], [0.727811, 0.626959, 0.626959], 0.6),
            Turquoise => ([0.1, 0.18725, 0.1745], [0.396, 0.74151, 0.69102], [0.297254, 0.30829, 0.306678], 0.1),
            Brass => ([0.329412, 0.223529, 0.027451], [0.780392, 0.568627, 0.113725], [0.992157, 0.941176, 0.807843], 0.21794872),
            Bronze => ([0.2125, 0.1275, 0.054], [0.714, 0.4284, 0.18144], [0.393548, 0.271906, 0.166721], 0.2),
            Chrome => ([0.25, 0.25, 0.25], [0.4, 0.4, 0.4], [0.774597, 0.774597, 0.774597], 0.6),
            Copper => ([0.19125, 0.0735, 0.0225], [0.7038, 0.27048, 0.0828], [0.256777, 0.137622, 0.086014], 0.1),
            Gold => ([0.24725, 0.1995, 0.0745], [0.75164, 0.60648, 0.22648], [0.628281, 0.555802, 0.366065], 0.4),
            Silver => ([0.19225, 0.19225, 0.19225], [0.50754, 0.50754, 0.50754], [0.508273, 0.508273, 0.508273], 0.4),
            BlackPlastic => ([0.0, 0.0, 0.0], [0.01, 0.01, 0.01], [0.5, 0.5, 0.5], 0.25),
            CyanPlastic => ([0.0, 0.1, 0.06], [0.0, 0.50980392, 0.50980392], [0.50196078, 0.50196078, 0.50196078], 0.25),
            GreenPlastic => ([0.0, 0.0, 0.0], [0.1, 0.35, 0.1], [0.45, 0.55, 0.45], 0.25),
            RedPlastic => ([0.0, 0.0, 0.0], [0.5, 0.0, 0.0], [0.7, 0.6, 0.6], 0.25),
            WhitePlastic => ([0.0, 0.0, 0.0], [0.55, 0.55, 0.55], [0.7, 0.7, 0.7], 0.25),
            YellowPlastic => ([0.0, 0.0, 0.0], [0.5, 0.5, 0.0], [0.6, 0.6, 0.5], 0.25),
            BlackRubber => ([0.02, 0.02, 0.02], [0.01, 0.01, 0.01], [0.4, 0.4, 0.4], 0.078125),
            CyanRubber => ([0.0, 0.05, 0.05], [0.4, 0.5, 0.5], [0.04, 0.7, 0.7], 0.078125),
            GreenRubber => ([0.0, 0.05, 0.0], [0.4, 0.5, 0.4], [0.04, 0.7, 0.04], 0.078125),
            RedRubber => ([0.05, 0.0, 0.0], [0.5, 0.4, 0.4], [0.7, 0.04, 0.04], 0.078125),
            WhiteRubber => ([0.05, 0.05, 0.05], [0.5, 0.5, 0.5], [0.7, 0.7, 0.7], 0.078125),
            YellowRubber => ([0.05, 0.05, 0.0], [0.5, 0.5, 0.4], [0.7, 0.7, 0.04], 0.078125),
        }
    }
}
