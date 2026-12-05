//LearnOpenGL: Specular IBL, pre-filtered environment map.
//Each mip level holds the environment blurred for a rougher surface.
in vec3 local_pos;
out vec4 final_color;

uniform samplerCube environment;
uniform float roughness;
uniform float resolution;  //of the source environment cubemap's faces

float distribution_ggx(float n_dot_h, float roughness) {
    float a = roughness * roughness;
    float a2 = a * a;
    float denom = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / (PI * denom * denom);
}

void main() {
    vec3 n = normalize(local_pos);
    vec3 v = n; //assume we look straight at the surface

    const uint SAMPLE_COUNT = 1024u;
    vec3 color = vec3(0.0);
    float total_weight = 0.0;
    for (uint i = 0u; i < SAMPLE_COUNT; i++) {
        vec3 h = importance_sample_ggx(hammersley(i, SAMPLE_COUNT), n, roughness);
        vec3 l = normalize(2.0 * dot(v, h) * h - v);
        float n_dot_l = max(dot(n, l), 0.0);
        if (n_dot_l > 0.0) {
            //read from a blurrier mip when a sample covers lots of the environment (fewer bright dots)
            float n_dot_h = max(dot(n, h), 0.0);
            float h_dot_v = max(dot(h, v), 0.0);
            float pdf = distribution_ggx(n_dot_h, roughness) * n_dot_h / (4.0 * h_dot_v) + 0.0001;
            float texel_solid_angle = 4.0 * PI / (6.0 * resolution * resolution);
            float sample_solid_angle = 1.0 / (float(SAMPLE_COUNT) * pdf + 0.0001);
            float mip = roughness == 0.0 ? 0.0 : 0.5 * log2(sample_solid_angle / texel_solid_angle);

            color += textureLod(environment, l, mip).rgb * n_dot_l;
            total_weight += n_dot_l;
        }
    }
    final_color = vec4(color / max(total_weight, 0.0001), 1.0);
}
