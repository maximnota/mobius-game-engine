#version 330 core
//Particles, beams and trails: see effect_vert.glsl
in vec4 tex_coords;
in vec4 tint;
in vec2 blending;
in float eroded;
in vec4 air;

uniform sampler2D the_texture;
uniform bool gamma_correction;

out vec4 final_color;

void main() {
    vec4 base = texture(the_texture, tex_coords.xy);
    if (blending.x > 0.0) {
        base = mix(base, texture(the_texture, tex_coords.zw), blending.x);
    }
    //erosion eats the picture away from its faintest parts inwards
    float alpha = eroded > 0.0 ? clamp((base.a - eroded) / max(1.0 - eroded, 1e-3), 0.0, 1.0) : base.a;
    alpha *= tint.a;
    if (alpha < 0.002) {
        discard;
    }
    vec3 rgb = tint.rgb * (gamma_correction ? pow(base.rgb, vec3(2.2)) : base.rgb);
    //blended with GL_ONE, GL_ONE_MINUS_SRC_ALPHA: the light is added, and the alpha says how much
    //of what's behind is hidden. Emission 0 hides like paint, 1 hides nothing and only adds light
    float emission = clamp(blending.y, 0.0, 1.0);
    vec3 light = rgb * air.a + air.rgb * (1.0 - air.a) * (1.0 - emission);
    final_color = vec4(light * alpha, alpha * (1.0 - emission));
}
