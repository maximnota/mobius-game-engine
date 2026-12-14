#version 330 core
//Font atlases are white with the glyph in alpha, so one multiply covers text, images and flat colour.
in vec2 tex_coord;
in vec4 vertex_color;
in float world_depth;
flat in vec4 clip_rect;
in float uses_texture;

out vec4 final_color;

uniform sampler2D the_texture;
//Drawing that stands in the world is hidden where the scene is in front of it.
uniform sampler2D scene_depth;
uniform bool depth_test;
uniform vec4 region;
uniform float near_plane;
uniform float far_plane;
//to turn this pixel back into window points (y down), for clipping
uniform vec2 pixel_scale;
uniform float drawable_height;

float linear(float d) {
    float z = d * 2.0 - 1.0;
    return 2.0 * near_plane * far_plane / (far_plane + near_plane - z * (far_plane - near_plane));
}

void main() {
    vec2 point = vec2(gl_FragCoord.x, drawable_height - gl_FragCoord.y) / pixel_scale;
    if (point.x < clip_rect.x || point.y < clip_rect.y || point.x >= clip_rect.x + clip_rect.z || point.y >= clip_rect.y + clip_rect.w) discard;
    if (depth_test && world_depth >= 0.0) {
        vec2 uv = (gl_FragCoord.xy - region.xy) / region.zw;
        if (uv.x < 0.0 || uv.y < 0.0 || uv.x > 1.0 || uv.y > 1.0) discard;
        float scene = linear(texture(scene_depth, uv).r);
        float here = linear(clamp(world_depth, 0.0, 1.0));
        //a little give, so text on a part's face isn't hidden by that face
        if (here > scene + 0.05 + scene * 0.004) discard;
    }
    vec4 sampled = uses_texture > 0.5 ? texture(the_texture, tex_coord) : vec4(1.0);
    final_color = sampled * vertex_color;
}
