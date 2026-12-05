//LearnOpenGL: Deferred Shading, geometry pass.
//Instead of lighting the surface, write everything the lighting needs into several textures at once.
//Position isn't stored: the lighting pass rebuilds it from the depth buffer, which saves a whole texture.
layout (location = 0) out vec4 g_normal;    //RGBA16F: xyz normal, w shininess (Phong) or roughness (PBR)
layout (location = 1) out vec4 g_albedo;    //SRGB8_A8: rgb albedo, a ambient occlusion
layout (location = 2) out vec4 g_material;  //RGBA8: rgb specular (Phong) or r metallic (PBR), a shading model / 2
layout (location = 3) out vec4 g_emission;  //RGBA16F: rgb emission (and the colour of unlit objects)
layout (location = 4) out vec4 g_ambient;   //RGBA8: rgb Phong ambient reflectance

void main() {
    Surface s = get_surface();
    if (s.alpha < 0.5) {
        discard;
    }
    bool pbr = s.shading == SHADING_PBR;
    bool unlit = s.shading == SHADING_UNLIT;
    g_normal = vec4(normalize(s.normal), pbr ? s.roughness : s.shininess);
    g_albedo = vec4(unlit ? vec3(0.0) : s.albedo, s.ao);
    g_material = vec4(pbr ? vec3(s.metallic, 0.0, 0.0) : s.specular, float(s.shading) / 2.0);
    g_emission = vec4(unlit ? s.albedo + s.emission : s.emission, 1.0);
    g_ambient = vec4(s.ambient, 1.0);
}
