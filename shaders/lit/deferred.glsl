//LearnOpenGL: Deferred Shading, lighting pass.
//Runs once per pixel on a fullscreen triangle and lights whatever the G-buffer says is there.
uniform sampler2D g_normal;    //unit 0
uniform sampler2D g_albedo;    //unit 1
uniform sampler2D g_material;  //unit 2
uniform sampler2D g_emission;  //unit 3
uniform sampler2D g_ambient;   //unit 4
uniform sampler2D g_depth;     //unit 5
uniform mat4 inverse_view_projection;

out vec4 final_color;

void main() {
    ivec2 pixel = ivec2(gl_FragCoord.xy);
    float depth = texelFetch(g_depth, pixel, 0).r;
    if (depth >= 1.0) {
        discard; //background: keep the clear colour
    }
    //undo the projection: screen position + depth -> world position
    vec2 ndc = gl_FragCoord.xy / screen_size * 2.0 - 1.0;
    vec4 world = inverse_view_projection * vec4(ndc, depth * 2.0 - 1.0, 1.0);

    vec4 normal = texelFetch(g_normal, pixel, 0);
    vec4 albedo = texelFetch(g_albedo, pixel, 0);
    vec4 material = texelFetch(g_material, pixel, 0);

    Surface s;
    s.shading = int(material.a * 2.0 + 0.5);
    s.position = world.xyz / world.w;
    s.normal = normal.xyz;
    s.albedo = albedo.rgb;
    s.alpha = 1.0;
    s.ao = albedo.a;
    s.specular = material.rgb;
    s.shininess = normal.w;
    s.metallic = material.r;
    s.roughness = normal.w;
    s.emission = texelFetch(g_emission, pixel, 0).rgb;
    s.ambient = texelFetch(g_ambient, pixel, 0).rgb;
    final_color = vec4(shade(s), 1.0);
}
