#version 330 core
in vec2 tex_coord;
in vec3 world_pos;

uniform sampler2D the_texture;
uniform vec4 color;
//point lights store straight-line distance to the light (0..1 of far_plane) instead of normal depth
uniform bool linear_depth;
uniform vec3 light_pos;
uniform float far_plane;

void main() {
    if (color.a * texture(the_texture, tex_coord).a < 0.5) {
        discard; //see-through parts don't cast shadows
    }
    if (linear_depth) {
        gl_FragDepth = length(world_pos - light_pos) / far_plane;
    } else {
        gl_FragDepth = gl_FragCoord.z;
    }
}
