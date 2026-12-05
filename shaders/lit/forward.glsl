//Forward rendering: work out the surface and light it, one object at a time.
out vec4 final_color;

void main() {
    Surface s = get_surface();
    if (s.alpha < 0.5) {
        discard;
    }
    final_color = vec4(shade(s), s.alpha);
}
