//Forward rendering: work out the surface and light it, one object at a time.
out vec4 final_color;

uniform bool blended;  //the see-through pass: blended over what's behind, not cut out

void main() {
    Surface s = get_surface();
    if (s.alpha < (blended ? 0.004 : 0.5)) {
        discard;
    }
    final_color = vec4(shade(s), s.alpha);
}
