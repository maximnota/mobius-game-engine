#version 330 core
//Temporal antialiasing and upscaling (Karis, "High Quality Temporal Supersampling", as in Unreal;
//Godot's TAA and FSR 2 work the same way). Each frame the camera is moved by a fraction of a
//pixel; this pass keeps a full-resolution picture ("history") that every new frame is mixed into,
//so edges and fine detail are averaged over many slightly different samples. Drawn at a lower
//resolution scale, the samples also fill in the missing pixels.
//
//- where each pixel was last frame comes from its depth and how the camera moved;
//- the history is read with a sharp (Catmull-Rom) filter so it doesn't blur over time;
//- it's held to the range of colours around the pixel in the new frame, so what moved or was
//  uncovered doesn't leave trails ("ghosting");
//- colours are mixed squashed (as if tone mapped), so one very bright sample doesn't flicker.
in vec2 uv;
out vec4 result;

uniform sampler2D current;  //unit 0: this frame, at the drawing resolution, moved by `jitter`
uniform sampler2D history;  //unit 1: last frame's result, at the output resolution
uniform sampler2D depth;    //unit 2: this frame's depth
uniform mat4 reproject;     //this frame's clip space (without the jitter) -> last frame's
uniform vec2 jitter;        //how far this frame's picture is moved, in 0..1 units
uniform bool has_history;

vec3 squash(vec3 c) { return c / (1.0 + max(c.r, max(c.g, c.b))); }
vec3 unsquash(vec3 c) { return c / max(1.0 - max(c.r, max(c.g, c.b)), 1.0e-4); }
vec3 to_ycocg(vec3 c) { return vec3(0.25 * c.r + 0.5 * c.g + 0.25 * c.b, 0.5 * c.r - 0.5 * c.b, -0.25 * c.r + 0.5 * c.g - 0.25 * c.b); }
vec3 from_ycocg(vec3 c) { return vec3(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z); }

//Catmull-Rom from five bilinear reads (the four corner ones barely matter and are left out)
vec3 sharp_history(vec2 p) {
    vec2 size = vec2(textureSize(history, 0));
    vec2 at = p * size;
    vec2 t1 = floor(at - 0.5) + 0.5;
    vec2 f = at - t1;
    vec2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    vec2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    vec2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    vec2 w3 = f * f * (-0.5 + 0.5 * f);
    vec2 w12 = w1 + w2;
    vec2 t0 = (t1 - 1.0) / size;
    vec2 t3 = (t1 + 2.0) / size;
    vec2 t12 = (t1 + w2 / w12) / size;
    vec3 sum = texture(history, vec2(t12.x, t0.y)).rgb * (w12.x * w0.y)
             + texture(history, vec2(t0.x, t12.y)).rgb * (w0.x * w12.y)
             + texture(history, t12).rgb * (w12.x * w12.y)
             + texture(history, vec2(t3.x, t12.y)).rgb * (w3.x * w12.y)
             + texture(history, vec2(t12.x, t3.y)).rgb * (w12.x * w3.y);
    float weight = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(sum / weight, vec3(0.0));
}

void main() {
    vec2 texel = 1.0 / vec2(textureSize(current, 0));
    //this frame's sample for this pixel, taken back to where it would be without the jitter
    vec2 here = uv + jitter;

    //the colours around it (and the nearest depth, so edges of things move with them)
    vec3 sum = vec3(0.0);
    vec3 sum2 = vec3(0.0);
    float nearest = 1.0;
    for (int x = -1; x <= 1; x++) {
        for (int y = -1; y <= 1; y++) {
            vec2 q = here + vec2(x, y) * texel;
            vec3 c = to_ycocg(squash(texture(current, q).rgb));
            sum += c;
            sum2 += c * c;
            nearest = min(nearest, texture(depth, q).r);
        }
    }
    vec3 now = squash(texture(current, here).rgb);
    if (!has_history) {
        result = vec4(unsquash(now), 1.0);
        return;
    }

    //where this point was on screen last frame
    vec4 before = reproject * vec4(uv * 2.0 - 1.0, nearest * 2.0 - 1.0, 1.0);
    vec2 then = before.xy / before.w * 0.5 + 0.5;
    if (before.w <= 0.0 || any(lessThan(then, vec2(0.0))) || any(greaterThan(then, vec2(1.0)))) {
        result = vec4(unsquash(now), 1.0); //it wasn't on screen
        return;
    }

    //held to what's around it now: a box a little wider than the spread of colours there
    vec3 mean = sum / 9.0;
    vec3 spread = sqrt(max(sum2 / 9.0 - mean * mean, vec3(0.0)));
    vec3 old = to_ycocg(squash(sharp_history(then)));
    old = clamp(old, mean - spread * 1.25, mean + spread * 1.25);

    //more of the new frame when things move fast (less to gain from the past, more to smear)
    float moved = length((uv - then) * vec2(textureSize(history, 0)));
    float weight = mix(0.08, 0.25, clamp(moved / 12.0, 0.0, 1.0));
    vec3 mixed = mix(from_ycocg(old), now, weight);
    result = vec4(unsquash(mixed), 1.0);
}
