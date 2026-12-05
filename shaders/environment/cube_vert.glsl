#version 330 core
//Draws a cube around the origin; the fragment shaders use local_pos as a direction.
layout (location = 0) in vec3 pos;

uniform mat4 projection;
uniform mat4 view;

out vec3 local_pos;

void main() {
    local_pos = pos;
    gl_Position = projection * view * vec4(pos, 1.0);
}
