//Decals into the decal buffer: their colour (premultiplied by how much shows) and coverage,
//blended over any decal already there. The lit pass then mixes this into the surface's albedo.
in vec2 tex_coord;
in vec4 frag_color;
uniform sampler2D the_texture;

out vec4 decal;

void main() {
    vec4 base = texture(the_texture, tex_coord);
    float alpha = frag_color.a * base.a;
    if (alpha < 0.004) {
        discard;
    }
    //premultiplied here, so the blend just adds this over what's behind (see draw.rs)
    decal = vec4(to_linear(frag_color.rgb) * to_linear(base.rgb) * alpha, alpha);
}
