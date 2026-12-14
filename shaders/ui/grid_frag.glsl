#version 330 core
//An endless grid on the ground (XZ) or the XY plane, for editors. Drawn over a fullscreen
//triangle: each pixel's ray is followed to the plane, then lines are found from the hit point.
//Lines too dense to read fade out, so finer levels give way to coarser ones as you zoom out.
in vec2 uv;
out vec4 frag;

uniform mat4 inverse_view_projection;
uniform mat4 view_projection;
uniform vec3 camera_position;
uniform int plane;             //0: XZ, 1: XY
uniform float cell;
uniform vec4 color;
uniform vec4 axis_a;           //the X axis
uniform vec4 axis_b;           //Z (on XZ) or Y (on XY)
uniform float fade_distance;   //0: no fade
uniform bool behind;           //draw behind everything (2D, where sprites sit on the plane)

vec3 unproject(vec2 ndc, float z) {
    vec4 p = inverse_view_projection * vec4(ndc, z, 1.0);
    return p.xyz / p.w;
}

//how much of a line of `size` spacing covers this pixel
float lines(vec2 coord, float size, float width) {
    vec2 c = coord / size;
    vec2 d = max(fwidth(c), vec2(1e-6));
    vec2 g = abs(fract(c - 0.5) - 0.5) / d;
    float a = 1.0 - clamp(min(g.x, g.y) - (width - 1.0) * 0.5, 0.0, 1.0);
    return a * (1.0 - smoothstep(0.08, 0.35, max(d.x, d.y)));
}

void main() {
    vec2 ndc = uv * 2.0 - 1.0;
    vec3 near = unproject(ndc, -1.0);
    vec3 far = unproject(ndc, 1.0);
    vec3 dir = far - near;
    float along = plane == 0 ? dir.y : dir.z;
    if (abs(along) < 1e-7) discard;
    float t = -(plane == 0 ? near.y : near.z) / along;
    if (t < 0.0 || t > 1.0) discard;
    vec3 p = near + dir * t;
    vec2 coord = plane == 0 ? p.xz : p.xy;

    float minor = lines(coord, cell, 1.0);
    float major = lines(coord, cell * 10.0, 1.5);
    float huge = lines(coord, cell * 100.0, 1.5);
    vec4 c = vec4(color.rgb, color.a * max(minor * 0.45, max(major, huge * 0.9)));

    //the axes through the origin
    vec2 w = max(fwidth(coord), vec2(1e-6));
    if (abs(coord.y) / w.y < 1.5) c = axis_a;
    if (abs(coord.x) / w.x < 1.5) c = axis_b;

    if (fade_distance > 0.0) {
        float distance = length(p - camera_position);
        c.a *= 1.0 - smoothstep(fade_distance * 0.25, fade_distance, distance);
    }
    if (c.a < 0.004) discard;

    //nudged toward the camera so it shows on a floor that sits exactly on the plane
    vec3 nudged = p - normalize(dir) * max(length(p - camera_position) * 0.002, 0.002);
    vec4 clip = view_projection * vec4(nudged, 1.0);
    gl_FragDepth = behind ? 0.99999 : (clip.z / clip.w) * 0.5 + 0.5;
    frag = c;
}
