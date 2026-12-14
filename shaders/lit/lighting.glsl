//Turns a Surface into a colour: lights, shadows, ambient / image based lighting, SSAO and fog.
#define MAX_LIGHTS 32
#define MAX_SHADOW_MAPS 8
#define MAX_POINT_SHADOWS 3

#define POINT_LIGHT 0
#define DIRECTIONAL_LIGHT 1
#define SPOT_LIGHT 2

uniform vec4 ambient_color;
uniform float fog_density;
uniform float fog_start;           //no fog closer than this
uniform float fog_height_falloff;  //0: the same everywhere; more: thinner higher up (fog in valleys)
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
//a light that's a glowing panel: halfway across it, each way (zero for a lamp at one point)
uniform vec3 light_across[MAX_LIGHTS];
uniform vec3 light_along[MAX_LIGHTS];
uniform int light_shadows[MAX_LIGHTS];      //-1: no shadow. otherwise the shadow map (dir/spot) or point shadow slot

//LearnOpenGL: Shadow Mapping. Directional and spot lights share one stack of depth maps.
//They're "shadow samplers": the GPU does the depth comparison itself and, with linear filtering,
//blends the results of the 4 nearest texels, so a few lookups give soft edges (hardware PCF).
uniform sampler2DArrayShadow shadow_maps;        //unit 8
uniform mat4 shadow_matrices[MAX_SHADOW_MAPS];   //world -> light clip space
uniform vec2 shadow_offsets[MAX_SHADOW_MAPS];    //normal offset: x fixed, y per unit of distance from the light
//A sun's shadow is several maps in a row ("cascades"), each covering further from the camera.
uniform int shadow_cascades;
uniform vec4 shadow_cascade_ends;                //distance from the camera where each one stops
uniform float shadow_softness;                   //edge blur in texels
//LearnOpenGL: Point Shadows. One depth cubemap per light, storing distance / far plane.
uniform samplerCubeShadow point_shadow_0;        //unit 9
uniform samplerCubeShadow point_shadow_1;        //unit 10
uniform samplerCubeShadow point_shadow_2;        //unit 11
uniform float point_shadow_far[MAX_POINT_SHADOWS];

uniform samplerCube prefilter_map;    //unit 13: blurrier reflections in higher mip levels
uniform float prefilter_max_lod;
uniform float environment_intensity;

//How much open sky there is around each place (Roblox's voxel skylight, Unity's adaptive probe
//volumes' sky occlusion): under a roof the sky gives way to the indoor light.
uniform bool has_sky_light;
uniform sampler3D sky_light_map;      //unit 12: r: sky seen times g: how open the cell is
uniform vec3 sky_light_origin;
uniform vec3 sky_light_scale;
uniform float sky_light_cell;
uniform vec3 indoor_ambient;

float sky_seen(vec3 position, vec3 normal) {
    if (!has_sky_light) {
        return 1.0;
    }
    //read from the open air in front of the surface, not the wall it's on
    vec3 at = (position + normal * sky_light_cell * 0.9 - sky_light_origin) * sky_light_scale;
    vec3 inside = min(at, 1.0 - at);
    float edge = min(inside.x, min(inside.y, inside.z));
    if (edge <= 0.0) {
        return 1.0;
    }
    vec2 cell = textureLod(sky_light_map, at, 0.0).rg;
    return mix(1.0, clamp(cell.r / max(cell.g, 0.02), 0.0, 1.0), min(edge * 25.0, 1.0));
}

//LearnOpenGL: SSAO
//The split-sum BRDF's scale and bias for the fresnel term, worked out by a fit (Karis, "Physically
//Based Shading on Mobile", as Unreal does on mobile) instead of read from a lookup texture: close
//enough to the texture, and it leaves that texture unit for the decal buffer.
vec2 environment_brdf(float n_dot_v, float roughness) {
    const vec4 c0 = vec4(-1.0, -0.0275, -0.572, 0.022);
    const vec4 c1 = vec4(1.0, 0.0425, 1.04, -0.04);
    vec4 r = roughness * c0 + c1;
    float a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    return vec2(-1.04, 1.04) * a004 + r.zw;
}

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

    float reference = p.z - 0.0005;
    float layer = float(index);
    vec2 texel = 1.0 / vec2(textureSize(shadow_maps, 0).xy);
    if (shadow_softness <= 0.01) {
        return 1.0 - texture(shadow_maps, vec4(p.xy, layer, reference));
    }
    //3x3 filtered lookups (each already blends 2x2 texels): a smooth tent filter as wide as asked
    vec2 step = texel * max(shadow_softness, 0.5);
    float lit = 0.0;
    for (int x = -1; x <= 1; x++) {
        for (int y = -1; y <= 1; y++) {
            lit += texture(shadow_maps, vec4(p.xy + vec2(x, y) * step, layer, reference));
        }
    }
    return 1.0 - lit / 9.0;
}

//a sun's shadow: the cascade for this distance, blended into the next near its edge, fading out at the end
float sun_shadow(int first, vec3 position, vec3 normal) {
    float d = length(view_pos - position);
    float last_end = shadow_cascade_ends[shadow_cascades - 1];
    if (d >= last_end) {
        return 0.0;
    }
    int c = 0;
    while (c < shadow_cascades - 1 && d > shadow_cascade_ends[c]) {
        c++;
    }
    float shadow = map_shadow(first + c, position, normal, 0.0);
    float end = shadow_cascade_ends[c];
    float start = c == 0 ? 0.0 : shadow_cascade_ends[c - 1];
    float band = (end - start) * 0.1;
    if (d > end - band) {
        float t = (d - (end - band)) / band;
        float next = c + 1 < shadow_cascades ? map_shadow(first + c + 1, position, normal, 0.0) : 0.0;
        shadow = mix(shadow, next, t);
    }
    return shadow;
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

// ---------- fog ----------

//the fog between the camera and a point: its light, and how much of what's behind it gets through
vec4 fog_at(vec3 position) {
    if (fog_density <= 0.0) {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    vec3 to_point = position - view_pos;
    float fog_amount = fog_density * max(length(to_point) - fog_start, 0.0);
    if (haze > 0.0) {
        return vec4(haze_light(to_point), exp(-fog_amount));
    }
    float fog = 1.0 - exp(-fog_amount * fog_amount);
    if (fog_height_falloff > 0.0) {
        fog *= exp(-fog_height_falloff * max(position.y, 0.0));
    }
    vec3 fog_light = to_linear(fog_color);
    if (fog_sun_scatter > 0.0) {
        //the first sun brightens the fog around where it is in the sky
        for (int i = 0; i < light_count; i++) {
            if (light_types[i] == DIRECTIONAL_LIGHT) {
                float towards = max(dot(normalize(to_point), normalize(-light_directions[i])), 0.0);
                fog_light += light_colors[i] * fog_sun_scatter * pow(towards, 8.0);
                break;
            }
        }
    }
    return vec4(fog_light, 1.0 - fog);
}

//(the rest is for pixels; effect_vert.glsl uses what's above at the corners of particles)
#ifndef AT_CORNERS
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
                //a panel lights from its nearest point
                vec3 across = light_across[i], along = light_along[i];
                float w2 = dot(across, across);
                if (w2 > 0.0) {
                    to_light -= across * clamp(dot(to_light, across) / w2, -1.0, 1.0);
                    to_light -= along * clamp(dot(to_light, along) / max(dot(along, along), 1e-6), -1.0, 1.0);
                }
                float d2 = dot(to_light, to_light);
                if (d2 >= light_ranges[i] * light_ranges[i]) {
                    continue;
                }
                distance = sqrt(d2);
                l = to_light / max(distance, 0.0001);
                intensity = attenuation(distance, light_ranges[i]);
                if (light_types[i] == SPOT_LIGHT) {
                    float theta = dot(l, normalize(-light_directions[i]));
                    float epsilon = light_cutoffs[i].x - light_cutoffs[i].y;
                    float cone = clamp((theta - light_cutoffs[i].y) / max(epsilon, 0.0001), 0.0, 1.0);
                    intensity *= cone * cone * (3.0 - 2.0 * cone);
                }
            }
            float n_dot_l = max(dot(n, l), 0.0);
            if (intensity <= 0.0 || n_dot_l <= 0.0) {
                continue;
            }

            int shadow_index = light_shadows[i];
            if (shadow_index >= 0) {
                float shadow = light_types[i] == POINT_LIGHT ? point_shadow(shadow_index, s.position, n, light_positions[i])
                    : light_types[i] == DIRECTIONAL_LIGHT ? sun_shadow(shadow_index, s.position, n)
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
        float sky = sky_seen(s.position, n);
        vec3 flat_light = mix(indoor_ambient, ambient_color.rgb, sky);
        if (s.shading == SHADING_PBR) {
            ambient = flat_light * s.albedo;
            if (has_environment) {
                //LearnOpenGL: Diffuse irradiance + Specular IBL
                float n_dot_v = max(dot(n, v), 0.0);
                vec3 f = fresnel_schlick_roughness(n_dot_v, f0, roughness);
                vec3 k_diffuse = (1.0 - f) * (1.0 - s.metallic);
                vec3 diffuse = sky_irradiance(n) * s.albedo * sky;
                vec3 prefiltered = textureLod(prefilter_map, reflect(-v, n), roughness * prefilter_max_lod).rgb;
                if (haze > 0.0) {
                    //haze lies over the sky that's reflected too, and dulls its bright horizon
                    prefiltered *= 1.0 - 0.5 * haze_over_sky(reflect(-v, n).y);
                }
                prefiltered = mix(indoor_ambient, prefiltered, sky);
                vec2 brdf = environment_brdf(n_dot_v, roughness);
                //(f0, as environment_brdf has the glancing-angle boost in it already; and a rough surface's bumps hide some of the sky from each other)
                vec3 specular = prefiltered * (f0 * brdf.x + brdf.y) * (1.0 - 0.5 * roughness);
                ambient += (k_diffuse * diffuse + specular) * environment_intensity;
            }
            ambient *= s.ao;
        } else {
            ambient = flat_light * s.ambient;
        }

        float occlusion = has_ssao ? texture(ssao_map, gl_FragCoord.xy / screen_size).r : 1.0;
        rgb = ambient * occlusion + lit + s.emission;
    }

    vec4 fog = fog_at(s.position);
    return mix(fog.rgb, rgb, fog.a);
}
#endif
