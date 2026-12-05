#version 330 core
//LearnOpenGL: SSAO. For each pixel, test points in a hemisphere around it against the depth of the scene:
//the more of them are buried inside other geometry, the less ambient light reaches the pixel.
//Runs at half resolution and rebuilds view-space positions from the depth buffer.
in vec2 uv;
out float occlusion;

uniform sampler2D depth_map;   //unit 0
uniform sampler2D normal_map;  //unit 1, world space normals
uniform sampler2D noise;       //unit 2, small tiled texture of random rotations

uniform vec3 samples[64];
uniform int kernel_size;
uniform float radius;
uniform float bias;
uniform float power;
uniform vec2 noise_scale;
uniform mat4 view;
uniform mat4 projection;
uniform mat4 inverse_projection;

vec3 view_position(vec2 at, float depth) {
    vec4 p = inverse_projection * vec4(at * 2.0 - 1.0, depth * 2.0 - 1.0, 1.0);
    return p.xyz / p.w;
}

void main() {
    float depth = textureLod(depth_map, uv, 0.0).r;
    if (depth >= 1.0) {
        occlusion = 1.0;
        return;
    }
    vec3 position = view_position(uv, depth);
    vec3 normal = normalize(mat3(view) * texture(normal_map, uv).xyz);
    vec3 random = normalize(texture(noise, uv * noise_scale).xyz);

    vec3 tangent = normalize(random - normal * dot(random, normal));
    vec3 bitangent = cross(normal, tangent);
    mat3 tbn = mat3(tangent, bitangent, normal);

    float occluded = 0.0;
    for (int i = 0; i < kernel_size; i++) {
        vec3 sample_pos = position + tbn * samples[i] * radius;
        vec4 offset = projection * vec4(sample_pos, 1.0);
        vec2 sample_uv = offset.xy / offset.w * 0.5 + 0.5;
        float scene_depth = view_position(sample_uv, textureLod(depth_map, sample_uv, 0.0).r).z;
        //ignore things much further away than the radius (otherwise edges get dark halos)
        float range_check = smoothstep(0.0, 1.0, radius / abs(position.z - scene_depth));
        occluded += (scene_depth >= sample_pos.z + bias ? 1.0 : 0.0) * range_check;
    }
    occlusion = pow(1.0 - occluded / float(kernel_size), power);
}
