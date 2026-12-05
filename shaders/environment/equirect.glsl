#version 330 core
//LearnOpenGL: Diffuse irradiance. Turn a wide "equirectangular" HDR photo into a cubemap.
in vec3 local_pos;
out vec4 final_color;

uniform sampler2D equirect;

const vec2 INV_ATAN = vec2(0.1591, 0.3183);

void main() {
    vec3 d = normalize(local_pos);
    vec2 uv = vec2(atan(d.z, d.x), asin(clamp(d.y, -1.0, 1.0))) * INV_ATAN + 0.5;
    final_color = vec4(textureLod(equirect, uv, 0.0).rgb, 1.0);
}
