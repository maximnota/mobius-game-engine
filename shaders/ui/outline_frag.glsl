#version 330 core
//Fills what a mask has, and draws a line round it.
in vec2 uv;
out vec4 result;

uniform sampler2D mask;
uniform vec2 pixel;
uniform float width;
uniform vec4 fill;
uniform vec4 outline;

void main() {
    float inside = texture(mask, uv).r;
    float most = inside;
    for (int i = 0; i < 16; i++) {
        float turn = float(i) * 0.39269908;
        most = max(most, texture(mask, uv + vec2(cos(turn), sin(turn)) * pixel * (i % 2 == 0 ? width : width * 0.6)).r);
    }
    vec4 color = mix(outline, fill, inside);
    result = vec4(color.rgb, color.a * most);
}
