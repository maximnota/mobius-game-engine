#version 330 core
in vec3 local_pos;
out vec4 final_color;

uniform samplerCube environment;
uniform float blur;       //mip level to read, 0 = sharp
uniform float intensity;

void main() {
    final_color = vec4(textureLod(environment, normalize(local_pos), blur).rgb * intensity, 1.0);
}
