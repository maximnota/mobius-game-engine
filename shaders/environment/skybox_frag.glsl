//The environment as the background, with a sun, clouds and haze over it if they're asked for.
in vec3 local_pos;
out vec4 final_color;

uniform samplerCube environment;
uniform float blur;       //mip level to read, 0 = sharp
uniform bool as_is;       //show the picture in its own colours, tone mapping or not
uniform float sun_disc;   //cosine of its radius, over 1 = none
uniform sampler2D cloud_noise;
uniform float cloud_cover;    //how much of the sky, 0..1
uniform float cloud_density;  //how solid, 0..1
uniform vec3 cloud_color;
uniform float time;

//how much cloud there is above a spot: big shapes broken up by smaller ones
float clouds_at(vec2 p) {
    float big = texture(cloud_noise, p * 0.17).r;
    float small = texture(cloud_noise, p * 0.61 + 0.37).r;
    return big * 0.65 + small * 0.35;
}

void main() {
    vec3 d = normalize(local_pos);
    vec3 sky = textureLod(environment, d, blur).rgb;
    if (as_is) {
        //the brightest parts held back a little, as Roblox does, so clouds and sun stand out
        vec3 shown = pow(sky, vec3(1.0 / 2.2));
        sky = light_shown_as(pow(shown - max(shown - 0.75, 0.0) * 0.5, vec3(2.2)));
    }
    if (sun_disc < 1.0) {
        //(wide enough to have a soft edge, and bright enough to glow)
        float edge = (1.0 - sun_disc) * 0.06;
        sky = mix(sky, vec3(5.0, 4.9, 4.6), smoothstep(sun_disc - edge, sun_disc + edge, dot(d, to_sun)));
    }
    if (cloud_cover > 0.0 && d.y > 0.0) {
        //a flat layer overhead, its far parts nearer than they would be so they don't crowd
        vec2 p = d.xz / (d.y + 0.09) + vec2(time * 0.0035, time * 0.0012);
        float low = mix(0.84, 0.37, cloud_cover);
        float here = clouds_at(p);
        float amount = smoothstep(low, low + 0.2, here);
        if (amount > 0.0) {
            //shaded where there's more cloud between it and the sun
            float towards = clouds_at(p + to_sun.xz * 0.07);
            float thick = smoothstep(low, low + 0.45, here);
            float shade = clamp(0.5 + (here - towards) * 2.5 - thick * 0.25, 0.0, 1.0);
            float facing = max(dot(d, to_sun), 0.0);
            vec3 lit = mix(vec3(0.56, 0.60, 0.65), vec3(0.88, 0.88, 0.86), shade) + 0.16 * pow(facing, 3.0);
            //at night only what the sky gives
            float day = smoothstep(-0.12, 0.2, to_sun.y);
            lit = light_shown_as(lit * pow(cloud_color, vec3(2.2)) * mix(0.05, 1.0, day));
            float solid = 1.0 - exp(-cloud_density * 8.0 * amount);
            sky = mix(sky, lit, solid * smoothstep(0.02, 0.10, d.y));
        }
    }
    if (haze > 0.0) {
        sky = mix(sky, haze_light(d), haze_over_sky(d.y));
    }
    final_color = vec4(sky, 1.0);
}
