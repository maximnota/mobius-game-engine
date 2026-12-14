#version 330 core
//Shadow pass: draw the scene from the light's point of view, depth only.
layout (location = 0) in vec3 pos;
layout (location = 2) in vec2 tex;
layout (location = 4) in vec4 instance_model_0;
layout (location = 5) in vec4 instance_model_1;
layout (location = 6) in vec4 instance_model_2;
layout (location = 7) in vec4 instance_model_3;
layout (location = 8) in vec4 instance_color;

uniform bool instanced;
uniform mat4 model;
uniform vec4 color;
out float alpha;
uniform mat4 light_space;

out vec2 tex_coord;
out vec3 world_pos;

void main() {
    mat4 model = instanced ? mat4(instance_model_0, instance_model_1, instance_model_2, instance_model_3) : model;
    alpha = instanced ? instance_color.a : color.a;
    vec4 world = model * vec4(pos, 1.0);
    world_pos = world.xyz;
    tex_coord = tex;
    gl_Position = light_space * world;
}
