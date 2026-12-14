//Depth prepass: draw just the depth (and the normal, for SSAO) of every object first.
//The lit pass then only shades the one surface that ends up visible in each pixel.
in vec2 tex_coord;
in vec3 frag_normal;

uniform sampler2D the_texture;
in vec4 frag_color;

out vec4 g_normal;

void main() {
    if (frag_color.a * texture(the_texture, tex_coord).a < 0.5) {
        discard;
    }
    vec3 normal = normalize(frag_normal);
    g_normal = vec4(gl_FrontFacing ? normal : -normal, 1.0);
}
