//LearnOpenGL: Specular IBL, BRDF integration map.
//x = angle between normal and view (as a cosine), y = roughness; stores a scale and a bias for F0.
in vec2 uv;
out vec2 final_color;

float geometry_schlick_ggx(float n_dot_v, float roughness) {
    float k = roughness * roughness / 2.0; //IBL uses a different k than direct lighting
    return n_dot_v / (n_dot_v * (1.0 - k) + k);
}

void main() {
    float n_dot_v = max(uv.x, 0.001);
    float roughness = uv.y;
    vec3 v = vec3(sqrt(1.0 - n_dot_v * n_dot_v), 0.0, n_dot_v);
    vec3 n = vec3(0.0, 0.0, 1.0);

    float scale = 0.0;
    float bias = 0.0;
    const uint SAMPLE_COUNT = 1024u;
    for (uint i = 0u; i < SAMPLE_COUNT; i++) {
        vec3 h = importance_sample_ggx(hammersley(i, SAMPLE_COUNT), n, roughness);
        vec3 l = normalize(2.0 * dot(v, h) * h - v);
        float n_dot_l = max(l.z, 0.0);
        float n_dot_h = max(h.z, 0.0);
        float v_dot_h = max(dot(v, h), 0.0);
        if (n_dot_l > 0.0) {
            float g = geometry_schlick_ggx(n_dot_v, roughness) * geometry_schlick_ggx(n_dot_l, roughness);
            float g_vis = g * v_dot_h / (n_dot_h * n_dot_v);
            float fc = pow(1.0 - v_dot_h, 5.0);
            scale += (1.0 - fc) * g_vis;
            bias += fc * g_vis;
        }
    }
    final_color = vec2(scale, bias) / float(SAMPLE_COUNT);
}
