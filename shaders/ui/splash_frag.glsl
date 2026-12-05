#version 330 core
//The engine's start-up logo: soft pastel colours picked by which way each face points.
in vec3 frag_normal;

out vec4 final_color;

uniform vec4 color;
uniform mat4 view;

void main() {
    vec3 normal = normalize(frag_normal);
    if (!gl_FrontFacing) {
        normal = -normal;
    }
    vec3 v = mat3(view) * normal;

    vec3 facing = vec3(0.25, 0.4, 1.0);
    vec3 side = vec3(1.0, 0.72, 0.88);
    vec3 up = vec3(0.45, 1.0, 0.7);
    vec3 down = vec3(0.75, 0.2, 1.0);

    float side_weight = v.x * v.x;
    float facing_weight = pow(max(v.z, 0.0), 2.0) + 0.35 * pow(max(-v.z, 0.0), 2.0);
    float up_weight = pow(max(v.y, 0.0), 2.0);
    float down_weight = pow(max(-v.y, 0.0), 2.0);
    float total = max(side_weight + facing_weight + up_weight + down_weight, 0.0001);
    vec3 base = (side * side_weight + facing * facing_weight + up * up_weight + down * down_weight) / total;

    float light = 0.75 + 0.35 * max(dot(normal, normalize(vec3(0.3, 0.7, 0.8))), 0.0);
    final_color = vec4(base * light * color.rgb, 1.0);
}
