#version 330 core
//Final pass: add bloom, tone map the HDR image down to 0..1 and gamma correct it.
in vec2 uv;
out vec4 final_color;

uniform sampler2D scene;   //unit 0
uniform sampler2D bloom;   //unit 1
uniform bool use_bloom;
uniform float bloom_strength;

uniform bool hdr;
uniform int tone_mapping;  //0 Reinhard, 1 exposure, 2 ACES
uniform float exposure;
uniform bool gamma_correction;
uniform float gamma;

vec3 aces(vec3 x) {
    //Krzysztof Narkowicz's fit of the ACES filmic curve
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

void main() {
    vec3 color = texture(scene, uv).rgb;
    if (use_bloom) {
        color += texture(bloom, uv).rgb * bloom_strength;
    }
    //LearnOpenGL: HDR
    if (hdr) {
        color *= exposure;
        if (tone_mapping == 0) {
            color = color / (color + 1.0);
        } else if (tone_mapping == 1) {
            color = 1.0 - exp(-color);
        } else {
            color = aces(color);
        }
    }
    if (gamma_correction) {
        color = pow(max(color, vec3(0.0)), vec3(1.0 / gamma));
    }
    final_color = vec4(color, 1.0);
}
