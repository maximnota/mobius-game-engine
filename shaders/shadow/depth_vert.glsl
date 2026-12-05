#version 330 core
//Shadow pass: draw the scene from the light's point of view, depth only.
layout (location = 0) in vec3 pos;
layout (location = 2) in vec2 tex;

uniform mat4 model;
uniform mat4 light_space;

out vec2 tex_coord;
out vec3 world_pos;

void main() {
    vec4 world = model * vec4(pos, 1.0);
    world_pos = world.xyz;
    tex_coord = tex;
    gl_Position = light_space * world;
}
