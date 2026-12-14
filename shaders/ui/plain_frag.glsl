#version 330 core
//A few things drawn simply: a little scene in a picture (lit by one light), or flat white where
//something is seen, for the outline round it.
in vec2 tex_coord;
in vec3 frag_normal;
in vec4 frag_color;
out vec4 result;

uniform sampler2D the_texture;
uniform bool mask;
uniform vec3 ambient;
uniform vec3 light;
uniform vec3 light_direction;
//a mask of only what nothing is in front of: the scene's depth, over this many pixels
uniform bool behind_hidden;
uniform sampler2D scene_depth;
uniform vec2 size;

void main() {
    if (mask) {
        if (behind_hidden && gl_FragCoord.z > texture(scene_depth, gl_FragCoord.xy / size).r + 0.00002 + 3.0 * fwidth(gl_FragCoord.z)) discard;
        result = vec4(1.0);
        return;
    }
    vec4 color = frag_color * texture(the_texture, tex_coord);
    if (color.a < 0.02) discard;
    vec3 n = normalize(gl_FrontFacing ? frag_normal : -frag_normal);
    float lit = max(dot(n, -light_direction), 0.0);
    float sky = 0.85 + 0.15 * n.y;
    result = vec4(color.rgb * min(ambient * sky + light * lit, vec3(1.6)), color.a);
}
