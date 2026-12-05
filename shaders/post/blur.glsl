#version 330 core
//LearnOpenGL: Bloom. One direction of a gaussian blur; run it horizontally then vertically, a few times.
//Same 9-tap gaussian as the tutorial, but each lookup lands between two texels so the
//bilinear filter blends them with the right weights: 5 lookups instead of 9.
in vec2 uv;
out vec4 final_color;

uniform sampler2D image;
uniform bool horizontal;

const float OFFSETS[3] = float[](0.0, 1.3846153846, 3.2307692308);
const float WEIGHTS[3] = float[](0.2270270270, 0.3162162162, 0.0702702703);

void main() {
    vec2 texel = 1.0 / vec2(textureSize(image, 0));
    vec2 direction = horizontal ? vec2(texel.x, 0.0) : vec2(0.0, texel.y);
    vec3 result = texture(image, uv).rgb * WEIGHTS[0];
    for (int i = 1; i < 3; i++) {
        result += texture(image, uv + direction * OFFSETS[i]).rgb * WEIGHTS[i];
        result += texture(image, uv - direction * OFFSETS[i]).rgb * WEIGHTS[i];
    }
    final_color = vec4(result, 1.0);
}
