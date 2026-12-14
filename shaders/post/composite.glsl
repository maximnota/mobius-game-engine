#version 330 core
//Final pass: add bloom, tone map the HDR image down to 0..1, colour grade, gamma correct,
//then smooth jagged edges (FXAA) using the finished colours of the pixels around.
in vec2 uv;
out vec4 final_color;

uniform sampler2D scene;   //unit 0
uniform sampler2D bloom;   //unit 1
uniform bool use_bloom;
uniform float bloom_strength;

uniform bool hdr;
uniform int tone_mapping;  //0 Reinhard, 1 exposure, 2 ACES
uniform float exposure;
uniform bool gamma_correction;
uniform float gamma;

uniform bool antialiasing;
uniform float contrast;
uniform float saturation;
uniform float brightness;
uniform vec3 tint;
uniform float vignette;
uniform vec4 view_rect;   //where the camera's picture is: left, bottom, right, top in 0..1

uniform sampler2D depth;   //unit 2: the scene's depth
uniform float sun_rays;    //0: none
uniform float sun_rays_spread;
uniform vec2 sun_screen;   //where the sun is, in 0..1
uniform bool depth_of_field;
uniform float near_plane;
uniform float far_plane;
uniform float focus_distance;
uniform float in_focus_radius;
uniform float far_blur;
uniform float near_blur;

//how far away what's drawn at `p` is
float distance_at(vec2 p) {
    float z = texture(depth, p).r * 2.0 - 1.0;
    return 2.0 * near_plane * far_plane / (far_plane + near_plane - z * (far_plane - near_plane));
}

//light from the sun streaming between what's in front of it: march from the pixel toward
//the sun, counting the open sky on the way (GPU Gems 3, "Volumetric Light Scattering")
vec3 rays() {
    //only pixels near the sun get any: skip the march for the rest
    float aspect = float(textureSize(scene, 0).x) / float(textureSize(scene, 0).y);
    float near_sun = 1.0 - smoothstep(0.0, 0.9, length((uv - sun_screen) * vec2(aspect, 1.0)));
    if (near_sun <= 0.0) return vec3(0.0);
    //fewer steps, each started at a different offset per pixel (interleaved gradient noise),
    //so the banding of few steps turns into fine noise the eye doesn't see
    const int STEPS = 16;
    vec2 step = (sun_screen - uv) * sun_rays_spread / float(STEPS);
    float jitter = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    vec2 p = uv + step * jitter;
    float light = 0.0;
    float weight = 1.0;
    for (int i = 0; i < STEPS; i++) {
        p += step;
        if (p.x < 0.0 || p.y < 0.0 || p.x > 1.0 || p.y > 1.0) break;
        float sky = texture(depth, p).r >= 0.99999 ? 1.0 : 0.0;
        light += sky * weight;
        weight *= 0.9;
    }
    //the same total as 32 steps decaying by 0.95 each
    return vec3(1.0, 0.95, 0.85) * light / float(STEPS) * 1.1 * sun_rays * near_sun;
}

//how blurred (0..1) the pixel at `p` is, out of focus
float blurriness(vec2 p) {
    float d = distance_at(p);
    float off = abs(d - focus_distance) - in_focus_radius;
    if (off <= 0.0) return 0.0;
    float amount = d > focus_distance ? far_blur : near_blur;
    return amount * clamp(off / max(in_focus_radius, 1.0), 0.0, 1.0);
}

vec3 aces(vec3 x) {
    //Krzysztof Narkowicz's fit of the ACES filmic curve
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

float luma(vec3 c) {
    return dot(c, vec3(0.299, 0.587, 0.114));
}

//the scene's light at `p`, bloom included, before tone mapping
vec3 light_at(vec2 p) {
    vec3 color = texture(scene, p).rgb;
    if (use_bloom) {
        color += texture(bloom, p).rgb * bloom_strength;
    }
    return color;
}

//light turned into the colour shown: tone mapping, grading, gamma
vec3 grade(vec3 color) {
    //LearnOpenGL: HDR
    if (hdr) {
        color *= exposure;
        if (tone_mapping == 0) {
            color = color / (color + 1.0);
        } else if (tone_mapping == 1) {
            color = 1.0 - exp(-color);
        } else {
            color = aces(color);
        }
    }
    if (gamma_correction) {
        color = pow(color, vec3(1.0 / gamma));
    }
    //grading the finished picture, as Roblox's ColorCorrection does: contrast about middle grey
    //(in linear light it would crush every shadow to black)
    color = (color + brightness - 0.5) * contrast + 0.5;
    color = mix(vec3(luma(color)), color, saturation) * tint;
    return clamp(color, 0.0, 1.0);
}

//the finished colour at `p`: everything but the vignette
vec3 finished(vec2 p) {
    return grade(light_at(p));
}

//Timothy Lottes' FXAA (the small "console" version): find the edge direction from the
//brightness of the 4 diagonal neighbours and blur a little along it, never across it.
//how bright `p` will end up, cheaply (no grading): enough to find edges
float quick_luma(vec2 p) {
    float l = luma(texture(scene, p).rgb);
    if (hdr) {
        l *= exposure;
        l = l / (l + 1.0);
    }
    return l;
}

vec3 fxaa() {
    vec2 px = 1.0 / vec2(textureSize(scene, 0));
    //edges are found from the brightness of the neighbours alone; only the few pixels on an
    //edge pay for finishing the extra samples
    float l_m = quick_luma(uv);
    float l_nw = quick_luma(uv + vec2(-1.0, -1.0) * px);
    float l_ne = quick_luma(uv + vec2( 1.0, -1.0) * px);
    float l_sw = quick_luma(uv + vec2(-1.0,  1.0) * px);
    float l_se = quick_luma(uv + vec2( 1.0,  1.0) * px);
    float l_min = min(l_m, min(min(l_nw, l_ne), min(l_sw, l_se)));
    float l_max = max(l_m, max(max(l_nw, l_ne), max(l_sw, l_se)));
    if (l_max - l_min < max(0.0312, l_max * 0.125)) {
        return finished(uv); //no edge here
    }
    vec2 dir = vec2(-((l_nw + l_ne) - (l_sw + l_se)), (l_nw + l_sw) - (l_ne + l_se));
    float reduce = max((l_nw + l_ne + l_sw + l_se) * 0.25 * 0.125, 1.0 / 128.0);
    dir = clamp(dir / (min(abs(dir.x), abs(dir.y)) + reduce), -8.0, 8.0) * px;
    vec2 p1 = uv + dir * (1.0 / 3.0 - 0.5), p2 = uv + dir * (2.0 / 3.0 - 0.5);
    vec2 p3 = uv - dir * 0.5, p4 = uv + dir * 0.5;
    //the wider blend overshoots when its brightness leaves the neighbourhood's (measured the
    //same cheap way as the neighbours); then the narrow one is used
    float l_b = 0.25 * (quick_luma(p1) + quick_luma(p2) + quick_luma(p3) + quick_luma(p4));
    vec3 a = 0.5 * (finished(p1) + finished(p2));
    if (l_b < l_min || l_b > l_max) return a;
    return a * 0.5 + 0.25 * (finished(p3) + finished(p4));
}

void main() {
    vec3 color;
    //out of focus: a disc of samples, as wide as the blur (up to 12 pixels), averaged as light
    //(as a lens does) and graded once; blurred pixels need no edge smoothing
    float blur = depth_of_field ? blurriness(uv) : 0.0;
    if (blur > 0.01) {
        vec2 px = 1.0 / vec2(textureSize(scene, 0));
        vec3 sum = light_at(uv);
        float count = 1.0;
        for (int i = 0; i < 12; i++) {
            float a = float(i) * 2.39996;
            float r = sqrt((float(i) + 0.5) / 12.0) * blur * 12.0;
            vec2 q = uv + vec2(cos(a), sin(a)) * r * px;
            //nearer, sharp things don't bleed onto what's behind them
            float w = blurriness(q) >= blur * 0.5 ? 1.0 : 0.0;
            sum += light_at(q) * w;
            count += w;
        }
        color = grade(sum / count);
    } else {
        color = antialiasing ? fxaa() : finished(uv);
    }
    if (sun_rays > 0.0) {
        color = clamp(color + rays(), 0.0, 1.0);
    }
    if (vignette > 0.0) {
        vec2 d = (uv - view_rect.xy) / max(view_rect.zw - view_rect.xy, vec2(0.001)) - 0.5;
        color *= 1.0 - vignette * smoothstep(0.2, 0.8, dot(d, d) * 2.0);
    }
    final_color = vec4(color, 1.0);
}
