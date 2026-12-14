//Particles, beams and trails (render/effects.rs). Their light and fog are worked out at the
//corners: smoke has no surface to light pixel by pixel, and there can be thousands of them.
layout (location = 0) in vec3 pos;
layout (location = 1) in vec4 uvs;      //this picture's, and the next one's in a flipbook
layout (location = 2) in vec4 color;    //sRGB (and may be over 1), opacity
layout (location = 3) in vec4 look;     //how far to the next picture, emission, influence, nearer by
layout (location = 4) in float erosion;

uniform mat4 view;
uniform mat4 projection;

out vec4 tex_coords;
out vec4 tint;         //linear, opacity
out vec2 blending;     //how far to the next picture, emission
out float eroded;
out vec4 air;          //the fog's light, how much gets through it

//the light at a point in the air, from every side
vec3 light_in_air(vec3 position) {
    const vec3 up = vec3(0.0, 1.0, 0.0);
    float sky = sky_seen(position, up);
    vec3 light = mix(indoor_ambient, ambient_color.rgb, sky);
    if (has_environment) {
        light += sky_irradiance(up) * sky * environment_intensity;
    }
    for (int i = 0; i < light_count; i++) {
        float intensity = 1.0, distance = 0.0;
        if (light_types[i] != DIRECTIONAL_LIGHT) {
            vec3 to_light = light_positions[i] - position;
            distance = length(to_light);
            if (distance >= light_ranges[i]) {
                continue;
            }
            intensity = attenuation(distance, light_ranges[i]);
            if (light_types[i] == SPOT_LIGHT) {
                float theta = dot(to_light / max(distance, 1e-4), normalize(-light_directions[i]));
                intensity *= smoothstep(light_cutoffs[i].y, max(light_cutoffs[i].x, light_cutoffs[i].y + 1e-4), theta);
            }
        }
        int shadow = light_shadows[i];
        if (shadow >= 0 && intensity > 0.0) {
            intensity *= 1.0 - (light_types[i] == POINT_LIGHT ? point_shadow(shadow, position, up, light_positions[i])
                : light_types[i] == DIRECTIONAL_LIGHT ? sun_shadow(shadow, position, up)
                : map_shadow(shadow, position, up, distance));
        }
        light += light_colors[i] * intensity * 0.6 / PI;
    }
    return light;
}

void main() {
    gl_Position = projection * view * vec4(pos, 1.0);
    vec3 to_eye = view_pos - pos;
    float away = length(to_eye);
    if (look.w != 0.0 && away > 0.01) {
        //hidden as if it were nearer (or farther), but drawn where it is
        vec3 moved = pos + to_eye / away * min(look.w, away * 0.95);
        vec4 clip = projection * view * vec4(moved, 1.0);
        if (clip.w > 1e-4) {
            gl_Position.z = clip.z / clip.w * gl_Position.w;
        }
    }
    tex_coords = uvs;
    blending = look.xy;
    eroded = erosion;
    vec3 rgb = to_linear(color.rgb);
    if (look.z > 0.0) {
        rgb *= mix(vec3(1.0), light_in_air(pos), min(look.z, 1.0));
    }
    tint = vec4(rgb, color.a);
    air = fog_at(pos);
}
