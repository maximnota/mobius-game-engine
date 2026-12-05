#version 330 core
layout (location = 0) in vec3 pos;
layout (location = 1) in vec3 normal;
layout (location = 2) in vec2 tex;
layout (location = 3) in vec4 tangent;

uniform mat4 model;
uniform mat4 view;
uniform mat4 projection;

out vec2 tex_coord;
out vec3 frag_normal;
out vec3 frag_pos;
out vec4 frag_tangent;

//the depth prepass and the lit pass run this same shader in different programs;
//"invariant" promises both get exactly the same depth, so the lit pass can test with LEQUAL
invariant gl_Position;

void main() {
    vec4 world_pos = model * vec4(pos, 1.0);
    gl_Position = projection * view * world_pos;
    frag_pos = vec3(world_pos);
    frag_normal = mat3(transpose(inverse(model))) * normal;
    //tangents lie along the surface, so they move with the model matrix itself
    frag_tangent = vec4(mat3(model) * tangent.xyz, tangent.w);
    tex_coord = tex;
}
