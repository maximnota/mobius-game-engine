#version 330 core
//Blur away the noise pattern SSAO leaves behind (it repeats every 4x4 pixels).
in vec2 uv;
out float occlusion;

uniform sampler2D ssao;

void main() {
    vec2 texel = 1.0 / vec2(textureSize(ssao, 0));
    float result = 0.0;
    for (int x = -2; x < 2; x++) {
        for (int y = -2; y < 2; y++) {
            result += texture(ssao, uv + vec2(x, y) * texel).r;
        }
    }
    occlusion = result / 16.0;
}
