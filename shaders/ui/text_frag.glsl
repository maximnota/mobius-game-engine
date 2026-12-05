#version 330 core
in vec2 tex_coord;

out vec4 final_color;

uniform sampler2D the_texture;
uniform vec4 color;

void main() {
    final_color = vec4(color.rgb, texture(the_texture, tex_coord).a * color.a);
}
