#version 330 core
//A made-up HDR sky (gradient plus a sun) for when there's no HDR image to light the scene with.
in vec3 local_pos;
out vec4 final_color;

uniform vec3 zenith_color;
uniform vec3 horizon_color;
uniform vec3 ground_color;
uniform vec3 sun_direction;  //the way the sunlight travels, like a directional light
uniform vec3 sun_color;
uniform float sun_size;      //degrees

void main() {
    vec3 d = normalize(local_pos);
    vec3 color;
    if (d.y > 0.0) {
        color = mix(horizon_color, zenith_color, pow(d.y, 0.5));
    } else {
        color = mix(horizon_color, ground_color, pow(min(-d.y * 3.0, 1.0), 0.5));
    }
    vec3 to_sun = normalize(-sun_direction);
    float cos_angle = dot(d, to_sun);
    float cos_size = cos(radians(sun_size));
    color += sun_color * smoothstep(cos_size - 0.0004, cos_size, cos_angle);
    color += sun_color * 0.02 * pow(max(cos_angle, 0.0), 32.0); //glow around the sun
    final_color = vec4(color, 1.0);
}
