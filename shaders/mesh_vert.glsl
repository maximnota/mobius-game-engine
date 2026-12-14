#version 330 core
layout (location = 0) in vec3 pos;
layout (location = 1) in vec3 normal;
layout (location = 2) in vec2 tex;
layout (location = 3) in vec4 tangent;
//instanced drawing: each copy's model matrix (4 columns) and colour
layout (location = 4) in vec4 instance_model_0;
layout (location = 5) in vec4 instance_model_1;
layout (location = 6) in vec4 instance_model_2;
layout (location = 7) in vec4 instance_model_3;
layout (location = 8) in vec4 instance_color;
layout (location = 9) in vec4 vertex_color;

uniform bool instanced;
uniform mat4 model;
uniform vec4 color;
uniform mat4 view;
uniform mat4 projection;
//world units per texture repeat: box-maps the uvs onto each face; 0 keeps the mesh's uvs
uniform float uv_tile;
//a terrain: the tangent slot holds its layer weights instead (see Terrain in material.rs)
uniform bool terrain;

out vec2 tex_coord;
out vec3 frag_normal;
out vec3 frag_pos;
out vec4 frag_tangent;
out vec4 frag_color;
out vec4 frag_weights;

//the depth prepass and the lit pass run this same shader in different programs;
//"invariant" promises both get exactly the same depth, so the lit pass can test with LEQUAL
invariant gl_Position;

void main() {
    mat4 model = instanced ? mat4(instance_model_0, instance_model_1, instance_model_2, instance_model_3) : model;
    frag_color = (instanced ? instance_color : color) * vertex_color;
    vec4 world_pos = model * vec4(pos, 1.0);
    gl_Position = projection * view * world_pos;
    frag_pos = vec3(world_pos);
    frag_normal = mat3(transpose(inverse(model))) * normal;
    //tangents lie along the surface, so they move with the model matrix itself
    frag_tangent = vec4(mat3(model) * tangent.xyz, tangent.w);
    tex_coord = tex;
    frag_weights = terrain ? tangent : vec4(0.0);
    if (uv_tile > 0.0) {
        //box mapping on the face's main axis, in the object's own space times its size, so the
        //texture keeps its size on stretched objects and moves with them
        vec3 size = vec3(length(model[0].xyz), length(model[1].xyz), length(model[2].xyz));
        vec3 p = pos * size / uv_tile;
        vec3 n = abs(normal);
        vec3 t;
        if (n.x >= n.y && n.x >= n.z) {
            float s = sign(normal.x);
            tex_coord = vec2(-p.z * s, p.y);
            t = vec3(0.0, 0.0, -s);
        } else if (n.y >= n.z) {
            tex_coord = vec2(p.x, -p.z * sign(normal.y));
            t = vec3(1.0, 0.0, 0.0);
        } else {
            float s = sign(normal.z);
            tex_coord = vec2(p.x * s, p.y);
            t = vec3(s, 0.0, 0.0);
        }
        frag_tangent = vec4(mat3(model) * t, 1.0);
    }
}
