#version 330 core
//LearnOpenGL: Bloom. Keep only the parts of the HDR image brighter than `threshold`.
//This also shrinks the image to a quarter size: 4 bilinear lookups average a 4x4 block of pixels.
in vec2 uv;
out vec4 final_color;

uniform sampler2D scene;
uniform float threshold;

void main() {
    vec2 texel = 1.0 / vec2(textureSize(scene, 0));
    vec3 color = (texture(scene, uv + texel * vec2(-1.0, -1.0)).rgb
                + texture(scene, uv + texel * vec2( 1.0, -1.0)).rgb
                + texture(scene, uv + texel * vec2(-1.0,  1.0)).rgb
                + texture(scene, uv + texel * vec2( 1.0,  1.0)).rgb) * 0.25;
    float brightness = dot(color, vec3(0.2126, 0.7152, 0.0722));
    //a soft knee instead of a hard cut, so things don't pop in and out of bloom
    float knee = threshold * 0.5 + 0.0001;
    float soft = clamp(brightness - threshold + knee, 0.0, 2.0 * knee);
    soft = soft * soft / (4.0 * knee);
    float contribution = max(soft, brightness - threshold) / max(brightness, 0.0001);
    final_color = vec4(color * contribution, 1.0);
}
