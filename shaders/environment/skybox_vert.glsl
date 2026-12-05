#version 330 core
layout (location = 0) in vec3 pos;

uniform mat4 projection;
uniform mat4 view;

out vec3 local_pos;

void main() {
    local_pos = pos;
    //drop the camera's position so the sky never gets closer, and put it at the far plane (z = w)
    vec4 clip = projection * mat4(mat3(view)) * vec4(pos, 1.0);
    gl_Position = clip.xyww;
}
