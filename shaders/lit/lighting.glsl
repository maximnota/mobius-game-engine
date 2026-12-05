//Turns a Surface into a colour: lights, shadows, ambient / image based lighting, SSAO and fog.
#define MAX_LIGHTS 16
#define MAX_SHADOW_MAPS 4
#define MAX_POINT_SHADOWS 3

#define POINT_LIGHT 0
#define DIRECTIONAL_LIGHT 1
#define SPOT_LIGHT 2

uniform vec4 ambient_color;
uniform vec3 fog_color;
uniform float fog_density;
//LearnOpenGL: Advanced Lighting. Blinn-Phong measures the highlight with the halfway vector,
//which doesn't cut off badly at wide angles like plain Phong does.
uniform bool blinn_phong;

uniform int light_count;
uniform int light_types[MAX_LIGHTS];
uniform vec3 light_positions[MAX_LIGHTS];
uniform vec3 light_directions[MAX_LIGHTS];  //directional and spot lights
uniform vec2 light_cutoffs[MAX_LIGHTS];     //spot lights: cos(inner angle), cos(outer angle)
uniform vec3 light_colors[MAX_LIGHTS];
uniform float light_ranges[MAX_LIGHTS];
uniform int light_shadows[MAX_LIGHTS];      //-1: no shadow. otherwise the shadow map (dir/spot) or point shadow slot

//LearnOpenGL: Shadow Mapping. Directional and spot lights share one stack of depth maps.
//They're "shadow samplers": the GPU does the depth comparison itself and, with linear filtering,
//blends the results of the 4 nearest texels, so a few lookups give soft edges (hardware PCF).
uniform sampler2DArrayShadow shadow_maps;        //unit 8
uniform mat4 shadow_matrices[MAX_SHADOW_MAPS];   //world -> light clip space
uniform vec2 shadow_offsets[MAX_SHADOW_MAPS];    //normal offset: x fixed, y per unit of distance from the light
//LearnOpenGL: Point Shadows. One depth cubemap per light, storing distance / far plane.
uniform samplerCubeShadow point_shadow_0;        //unit 9
uniform samplerCubeShadow point_shadow_1;        //unit 10
uniform samplerCubeShadow point_shadow_2;        //unit 11
uniform float point_shadow_far[MAX_POINT_SHADOWS];

//LearnOpenGL: PBR, IBL
uniform bool has_environment;
uniform samplerCube irradiance_map;   //unit 12: diffuse light arriving from every direction
uniform samplerCube prefilter_map;    //unit 13: blurrier reflections in higher mip levels
uniform sampler2D brdf_lut;           //unit 14: scale and bias for the fresnel term
uniform float prefilter_max_lod;
uniform float environment_intensity;

//LearnOpenGL: SSAO
uniform bool has_ssao;
uniform sampler2D ssao_map;           //unit 15
uniform vec2 screen_size;

//smooth falloff that reaches exactly zero at `range` (an infinite range means no falloff)
float attenuation(float distance, float range) {
    if (range > 1.0e8) {
        return 1.0;
    }
    float ratio = distance / range;
    float window = clamp(1.0 - ratio * ratio * ratio * ratio, 0.0, 1.0);
    return window * window / (1.0 + 4.0 * ratio * ratio);
}

// ---------- shadows ----------

float map_shadow(int index, vec3 position, vec3 normal, float distance_to_light) {
    //push the point out along the normal before looking it up: stops "shadow acne"
    vec2 offset = shadow_offsets[index];
    vec3 offset_position = position + normal * (offset.x + offset.y * distance_to_light);

    vec4 light_space = shadow_matrices[index] * vec4(offset_position, 1.0);
    vec3 p = light_space.xyz / light_space.w * 0.5 + 0.5;
    if (p.z > 1.0 || any(lessThan(p.xy, vec2(0.0))) || any(greaterThan(p.xy, vec2(1.0)))) {
        return 0.0; //outside the shadow map: lit
    }

    //4 filtered lookups half a texel apart: each one already blends 2x2 texels,
    //together they make a smooth 3x3 "tent" filter (LearnOpenGL's PCF did 9 plain lookups)
    float reference = p.z - 0.0005;
    vec2 texel = 0.5 / vec2(textureSize(shadow_maps, 0).xy);
    float layer = float(index);
    float lit = texture(shadow_maps, vec4(p.xy + vec2(-texel.x, -texel.y), layer, reference))
              + texture(shadow_maps, vec4(p.xy + vec2( texel.x, -texel.y), layer, reference))
              + texture(shadow_maps, vec4(p.xy + vec2(-texel.x,  texel.y), layer, reference))
              + texture(shadow_maps, vec4(p.xy + vec2( texel.x,  texel.y), layer, reference));
    return 1.0 - lit * 0.25;
}

//returns 1 where lit
float sample_point_shadow(int slot, vec3 direction, float reference) {
    //sampler arrays can't be indexed by a variable in GLSL 3.30, so pick by hand
    if (slot == 0) return texture(point_shadow_0, vec4(direction, reference));
    if (slot == 1) return texture(point_shadow_1, vec4(direction, reference));
    return texture(point_shadow_2, vec4(direction, reference));
}

//4 directions spread evenly (the corners of a tetrahedron); LearnOpenGL used 20 unfiltered ones
const vec3 POINT_SHADOW_SAMPLES[4] = vec3[](
    vec3(1, 1, 1), vec3(1, -1, -1), vec3(-1, 1, -1), vec3(-1, -1, 1)
);

float point_shadow(int slot, vec3 position, vec3 normal, vec3 light_position) {
    float far_plane = point_shadow_far[slot];
    vec3 from_light = position + normal * 0.02 - light_position;
    float current = length(from_light);
    if (current > far_plane) {
        return 0.0;
    }
    float bias = 0.03 + current * 0.004;
    float reference = (current - bias) / far_plane;  //the cubemap stores distance / far_plane
    float disk_radius = (1.0 + length(view_pos - position) / far_plane) / 50.0;
    float lit = 0.0;
    for (int i = 0; i < 4; i++) {
        lit += sample_point_shadow(slot, from_light + POINT_SHADOW_SAMPLES[i] * disk_radius, reference);
    }
    return 1.0 - lit * 0.25;
}

// ---------- PBR (LearnOpenGL: PBR Theory / Lighting) ----------

//how many microfacets line up with the halfway vector
float distribution_ggx(vec3 n, vec3 h, float roughness) {
    float a = roughness * roughness;
    float a2 = a * a;
    float n_dot_h = max(dot(n, h), 0.0);
    float denom = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / (PI * denom * denom);
}

//how much the microfacets shadow each other
float geometry_schlick_ggx(float n_dot_v, float roughness) {
    float r = roughness + 1.0;
    float k = r * r / 8.0;
    return n_dot_v / (n_dot_v * (1.0 - k) + k);
}

float geometry_smith(vec3 n, vec3 v, vec3 l, float roughness) {
    return geometry_schlick_ggx(max(dot(n, v), 0.0), roughness) * geometry_schlick_ggx(max(dot(n, l), 0.0), roughness);
}

//how much light reflects instead of refracting, more at grazing angles
vec3 fresnel_schlick(float cos_theta, vec3 f0) {
    return f0 + (1.0 - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

vec3 fresnel_schlick_roughness(float cos_theta, vec3 f0, float roughness) {
    return f0 + (max(vec3(1.0 - roughness), f0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

// ---------- putting it together ----------

vec3 shade(Surface s) {
    vec3 rgb;
    if (s.shading == SHADING_UNLIT) {
        rgb = s.albedo + s.emission;
    } else {
        vec3 n = normalize(s.normal);
        vec3 v = normalize(view_pos - s.position);
        float roughness = clamp(s.roughness, 0.04, 1.0);
        vec3 f0 = mix(vec3(0.04), s.albedo, s.metallic); //base reflectivity: 4% for non-metals, tinted for metals

        vec3 lit = vec3(0.0);
        for (int i = 0; i < light_count; i++) {
            vec3 l;
            float intensity = 1.0;
            float distance = 0.0;
            if (light_types[i] == DIRECTIONAL_LIGHT) {
                l = normalize(-light_directions[i]);
            } else {
                vec3 to_light = light_positions[i] - s.position;
                distance = length(to_light);
                l = to_light / max(distance, 0.0001);
                intensity = attenuation(distance, light_ranges[i]);
                if (light_types[i] == SPOT_LIGHT) {
                    float theta = dot(l, normalize(-light_directions[i]));
                    float epsilon = light_cutoffs[i].x - light_cutoffs[i].y;
                    intensity *= clamp((theta - light_cutoffs[i].y) / max(epsilon, 0.0001), 0.0, 1.0);
                }
            }
            float n_dot_l = max(dot(n, l), 0.0);
            if (intensity <= 0.0 || n_dot_l <= 0.0) {
                continue;
            }

            int shadow_index = light_shadows[i];
            if (shadow_index >= 0) {
                float shadow = light_types[i] == POINT_LIGHT
                    ? point_shadow(shadow_index, s.position, n, light_positions[i])
                    : map_shadow(shadow_index, s.position, n, distance);
                intensity *= 1.0 - shadow;
            }
            vec3 radiance = light_colors[i] * intensity;

            if (s.shading == SHADING_PBR) {
                //Cook-Torrance BRDF
                vec3 h = normalize(v + l);
                float ndf = distribution_ggx(n, h, roughness);
                float g = geometry_smith(n, v, l, roughness);
                vec3 f = fresnel_schlick(max(dot(h, v), 0.0), f0);
                vec3 specular = ndf * g * f / (4.0 * max(dot(n, v), 0.0) * n_dot_l + 0.0001);
                vec3 k_diffuse = (1.0 - f) * (1.0 - s.metallic); //metals have no diffuse light
                lit += (k_diffuse * s.albedo / PI + specular) * radiance * n_dot_l;
            } else {
                float spec;
                if (blinn_phong) {
                    vec3 h = normalize(l + v);
                    spec = pow(max(dot(n, h), 0.0), s.shininess);
                } else {
                    vec3 r = reflect(-l, n);
                    spec = pow(max(dot(v, r), 0.0), s.shininess);
                }
                lit += (n_dot_l * s.albedo + spec * s.specular) * radiance;
            }
        }

        vec3 ambient;
        if (s.shading == SHADING_PBR) {
            ambient = ambient_color.rgb * s.albedo;
            if (has_environment) {
                //LearnOpenGL: Diffuse irradiance + Specular IBL
                float n_dot_v = max(dot(n, v), 0.0);
                vec3 f = fresnel_schlick_roughness(n_dot_v, f0, roughness);
                vec3 k_diffuse = (1.0 - f) * (1.0 - s.metallic);
                vec3 diffuse = texture(irradiance_map, n).rgb * s.albedo;
                vec3 prefiltered = textureLod(prefilter_map, reflect(-v, n), roughness * prefilter_max_lod).rgb;
                vec2 brdf = texture(brdf_lut, vec2(n_dot_v, roughness)).rg;
                vec3 specular = prefiltered * (f * brdf.x + brdf.y);
                ambient += (k_diffuse * diffuse + specular) * environment_intensity;
            }
            ambient *= s.ao;
        } else {
            ambient = ambient_color.rgb * s.ambient;
        }

        float occlusion = has_ssao ? texture(ssao_map, gl_FragCoord.xy / screen_size).r : 1.0;
        rgb = ambient * occlusion + lit + s.emission;
    }

    float fog_amount = fog_density * length(view_pos - s.position);
    return mix(to_linear(fog_color), rgb, exp(-fog_amount * fog_amount));
}
