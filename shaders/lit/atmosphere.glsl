//The air between the camera and what it sees: shared by the lit shaders and the sky, so far-off
//things sink into the same haze that lies along the horizon.
uniform vec3 fog_color;
uniform float fog_sun_scatter;     //how much the sun lights up fog looking towards it
uniform float haze;                //0: plain fog of one colour. more: haze lit by the sky, reaching up into it
uniform vec3 haze_glow;            //the colour of the haze around the sun
uniform vec3 to_sun;
uniform bool hdr;
uniform int tone_mapping;          //as in post/composite.glsl

//LearnOpenGL: PBR, IBL
uniform bool has_environment;
uniform vec3 irradiance[9];         //diffuse light arriving from every direction, as spherical harmonics

vec3 sky_irradiance(vec3 d) {
    vec3 sum = irradiance[0] * 0.282095
        + (irradiance[1] * d.y + irradiance[2] * d.z + irradiance[3] * d.x) * 0.488603
        + (irradiance[4] * d.x * d.y + irradiance[5] * d.y * d.z + irradiance[7] * d.x * d.z) * 1.092548
        + irradiance[6] * 0.315392 * (3.0 * d.z * d.z - 1.0) + irradiance[8] * 0.546274 * (d.x * d.x - d.y * d.y);
    return max(sum, vec3(0.0));
}

//The light that ends up as the colour `shown` (linear, 0..1) on screen once it's tone mapped.
vec3 light_shown_as(vec3 shown) {
    if (!hdr) {
        return shown;
    }
    vec3 y = clamp(shown, 0.0, 0.97);
    if (tone_mapping == 0) return y / (1.0 - y);
    if (tone_mapping == 1) return -log(1.0 - y);
    //the ACES fit solved for its input
    vec3 a = 2.51 - 2.43 * y, b = 0.03 - 0.59 * y;
    return (sqrt(b * b + 0.56 * a * y) - b) / (2.0 * a);
}

//The haze's light looking towards `d`: the sky's, from that side, tinted; and around the sun its
//glow, in which each colour spreads the wider the stronger it is, as light scattered by dust does.
vec3 haze_light(vec3 d) {
    vec3 tint = pow(max(fog_color, vec3(0.0)), vec3(2.2));
    vec2 side = d.xz / max(length(d.xz), 1e-4);
    vec3 shown = has_environment ? sky_irradiance(vec3(side.x, 0.0, side.y)) * tint : tint;
    if (fog_sun_scatter > 0.0) {
        vec3 narrow = 0.48 / max(pow(haze_glow, vec3(1.6)), vec3(0.05));
        float away = 1.0 - dot(vec3(side.x, 0.0, side.y), to_sun);
        shown += exp(-narrow * away) * pow(haze_glow + 0.02, vec3(0.6)) * 1.6 * fog_sun_scatter * smoothstep(-0.1, 0.15, to_sun.y);
    }
    return light_shown_as(shown);
}

//How much of the sky is behind haze this high up (d.y, the sine of the angle).
float haze_over_sky(float height) {
    float x = max(height, 0.0) / max(0.064 * haze, 1e-4);
    return exp(-pow(x, 1.7));
}
