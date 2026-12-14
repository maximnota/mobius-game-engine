#version 330 core
//The 2D overlay: positions are window points, the colour comes in the tangent slot.
//z is the window depth of things that stand in the world (a sign's text), or -1.
layout (location = 0) in vec3 pos;
layout (location = 2) in vec2 tex;
layout (location = 3) in vec4 color;
layout (location = 4) in vec4 clip;      //window points: x, y, width, height
layout (location = 5) in float textured; //1: times the texture, 0: the colour alone

uniform mat4 projection;

out vec2 tex_coord;
out vec4 vertex_color;
out float world_depth;
flat out vec4 clip_rect;
out float uses_texture;

void main() {
    gl_Position = projection * vec4(pos.xy, 0.0, 1.0);
    tex_coord = tex;
    vertex_color = color;
    world_depth = pos.z;
    clip_rect = clip;
    uses_texture = textured;
}
