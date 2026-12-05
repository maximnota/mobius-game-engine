#version 330 core
//LearnOpenGL: Diffuse irradiance. For each direction, add up the light arriving
//over the whole hemisphere around it (weighted by the cosine), i.e. a very blurry environment.
in vec3 local_pos;
out vec4 final_color;

uniform samplerCube environment;

const float PI = 3.14159265359;

void main() {
    vec3 normal = normalize(local_pos);
    vec3 up = abs(normal.y) < 0.999 ? vec3(0.0, 1.0, 0.0) : vec3(0.0, 0.0, 1.0);
    vec3 right = normalize(cross(up, normal));
    up = normalize(cross(normal, right));

    vec3 irradiance = vec3(0.0);
    float samples = 0.0;
    const float delta = 0.025;
    for (float phi = 0.0; phi < 2.0 * PI; phi += delta) {
        for (float theta = 0.0; theta < 0.5 * PI; theta += delta) {
            vec3 tangent_sample = vec3(sin(theta) * cos(phi), sin(theta) * sin(phi), cos(theta));
            vec3 direction = tangent_sample.x * right + tangent_sample.y * up + tangent_sample.z * normal;
            //a blurrier mip keeps tiny bright spots like the sun from making speckles
            irradiance += textureLod(environment, direction, 3.0).rgb * cos(theta) * sin(theta);
            samples++;
        }
    }
    final_color = vec4(PI * irradiance / samples, 1.0);
}
