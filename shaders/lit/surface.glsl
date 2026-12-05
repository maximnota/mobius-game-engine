//Reads the object's material: textures, normal map, parallax (depth) map.
in vec2 tex_coord;
in vec3 frag_normal;
in vec3 frag_pos;
in vec4 frag_tangent;

uniform sampler2D the_texture;   //unit 0: diffuse / albedo map
uniform vec4 color;              //tint

struct Material {
    int shading;
    vec3 ambient;
    vec3 specular;
    float shininess;
    float metallic;
    float roughness;
    float ao;
    float emission_strength;
    float parallax_scale;
    bool has_specular_map;  sampler2D specular_map;   //unit 1
    bool has_emission_map;  sampler2D emission_map;   //unit 2
    bool has_normal_map;    sampler2D normal_map;     //unit 3
    bool has_depth_map;     sampler2D depth_map;      //unit 4
    bool has_metallic_map;  sampler2D metallic_map;   //unit 5
    bool has_roughness_map; sampler2D roughness_map;  //unit 6
    bool has_ao_map;        sampler2D ao_map;         //unit 7
};
uniform Material material;

//LearnOpenGL: Parallax Mapping (parallax occlusion mapping).
//view_dir is in tangent space. The depth map is white where the surface is deepest.
//Steps along the view ray in layers until it goes below the surface, then blends the last two steps.
vec2 parallax_uv(vec2 uv, vec3 view_dir, float scale) {
    //pick the mip level once, outside the loop (derivatives aren't reliable inside it), and use
    //plain textureLod lookups: anisotropic filtering on all of them would cost a lot for no visible gain
    vec2 size = vec2(textureSize(material.depth_map, 0));
    vec2 dx = dFdx(uv) * size;
    vec2 dy = dFdy(uv) * size;
    float lod = max(0.5 * log2(max(dot(dx, dx), dot(dy, dy))), 0.0);

    float layers = mix(24.0, 6.0, abs(view_dir.z)); //more layers when looking at a steep angle
    float layer_depth = 1.0 / layers;
    //dividing by z makes the shift huge when looking along the surface, which smears the texture
    //into long streaks; capping it ("offset limiting") keeps the depth without the smearing
    vec2 step_uv = view_dir.xy / max(view_dir.z, 0.3) * scale / layers;

    vec2 current_uv = uv;
    float current_depth = 0.0;
    float map_depth = textureLod(material.depth_map, current_uv, lod).r;
    for (int i = 0; i < 32 && current_depth < map_depth; i++) {
        current_uv -= step_uv;
        map_depth = textureLod(material.depth_map, current_uv, lod).r;
        current_depth += layer_depth;
    }

    vec2 previous_uv = current_uv + step_uv;
    float after = map_depth - current_depth;
    float before = textureLod(material.depth_map, previous_uv, lod).r - current_depth + layer_depth;
    float weight = after / (after - before);
    return mix(current_uv, previous_uv, weight);
}

Surface get_surface() {
    //TBN matrix (LearnOpenGL: Normal Mapping): turns tangent-space vectors into world space
    vec3 normal = normalize(frag_normal);
    vec3 tangent = frag_tangent.xyz - normal * dot(normal, frag_tangent.xyz);
    tangent = dot(tangent, tangent) > 1.0e-10 ? normalize(tangent) : vec3(1.0, 0.0, 0.0);
    vec3 bitangent = cross(normal, tangent) * (frag_tangent.w < 0.0 ? -1.0 : 1.0);
    if (!gl_FrontFacing) {
        normal = -normal;
    }
    mat3 tbn = mat3(tangent, bitangent, normal);

    vec2 uv = tex_coord;
    if (material.has_depth_map) {
        //fade parallax out in the distance, where it's too small to see but still costs the most
        float fade = clamp(1.0 - (length(view_pos - frag_pos) - 12.0) / 6.0, 0.0, 1.0);
        if (fade > 0.0) {
            vec3 view_tangent_space = normalize(transpose(tbn) * (view_pos - frag_pos));
            uv = parallax_uv(uv, view_tangent_space, material.parallax_scale * fade);
        }
    }

    vec4 base = texture(the_texture, uv);

    Surface s;
    s.shading = material.shading;
    s.position = frag_pos;
    s.alpha = color.a * base.a;
    s.albedo = to_linear(color.rgb) * to_linear(base.rgb);
    s.ambient = to_linear(material.ambient) * to_linear(base.rgb);

    s.normal = normal;
    if (material.has_normal_map) {
        vec3 tangent_normal = texture(material.normal_map, uv).rgb * 2.0 - 1.0;
        s.normal = normalize(tbn * tangent_normal);
    }

    s.specular = material.specular;
    if (material.has_specular_map) {
        s.specular *= texture(material.specular_map, uv).rgb;
    }
    s.shininess = material.shininess;

    s.metallic = material.has_metallic_map ? texture(material.metallic_map, uv).r : material.metallic;
    s.roughness = material.has_roughness_map ? texture(material.roughness_map, uv).r : material.roughness;
    s.ao = material.has_ao_map ? texture(material.ao_map, uv).r : material.ao;

    s.emission = vec3(0.0);
    if (material.has_emission_map) {
        s.emission = to_linear(texture(material.emission_map, uv).rgb) * material.emission_strength;
    }
    return s;
}
