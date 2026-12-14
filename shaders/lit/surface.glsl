//Reads the object's material: textures, normal map, parallax (depth) map.
in vec2 tex_coord;
in vec3 frag_normal;
in vec3 frag_pos;
in vec4 frag_tangent;

uniform sampler2D the_texture;   //unit 0: diffuse / albedo map
in vec4 frag_color;              //tint (per object, or per copy when instanced)

struct Material {
    int shading;
    vec3 ambient;
    bool ambient_from_color; //no ambient of its own: use the colour
    vec3 specular;
    float shininess;
    float metallic;
    float roughness;
    float ao;
    float emission_strength;
    float parallax_scale;
    bool has_specular_map;  sampler2D specular_map;   //unit 1
    bool has_emission_map;  sampler2D emission_map;   //unit 2
    bool has_normal_map;    sampler2D normal_map;     //unit 3
    bool has_depth_map;     sampler2D depth_map;      //unit 4
    bool has_metallic_map;  sampler2D metallic_map;   //unit 5
    bool has_roughness_map; sampler2D roughness_map;  //unit 6
    bool has_ao_map;        sampler2D ao_map;         //unit 7
};
uniform Material material;

//Decals (pictures lying on surfaces), drawn into a screen-sized buffer before the surfaces are lit
//(Unreal's "DBuffer"): premultiplied colour and how much they cover, mixed into the albedo here
//so each pixel is lit once with its decals already on it.
uniform bool has_decals;
uniform sampler2D decal_buffer;  //unit 14

//LearnOpenGL: Parallax Mapping (parallax occlusion mapping).
//view_dir is in tangent space. The depth map is white where the surface is deepest.
//Steps along the view ray in layers until it goes below the surface, then blends the last two steps.
vec2 parallax_uv(vec2 uv, vec3 view_dir, float scale) {
    //pick the mip level once, outside the loop (derivatives aren't reliable inside it), and use
    //plain textureLod lookups: anisotropic filtering on all of them would cost a lot for no visible gain
    vec2 size = vec2(textureSize(material.depth_map, 0));
    vec2 dx = dFdx(uv) * size;
    vec2 dy = dFdy(uv) * size;
    float lod = max(0.5 * log2(max(dot(dx, dx), dot(dy, dy))), 0.0);

    float layers = mix(24.0, 6.0, abs(view_dir.z)); //more layers when looking at a steep angle
    float layer_depth = 1.0 / layers;
    //dividing by z makes the shift huge when looking along the surface, which smears the texture
    //into long streaks; capping it ("offset limiting") keeps the depth without the smearing
    vec2 step_uv = view_dir.xy / max(view_dir.z, 0.3) * scale / layers;

    vec2 current_uv = uv;
    float current_depth = 0.0;
    float map_depth = textureLod(material.depth_map, current_uv, lod).r;
    for (int i = 0; i < 32 && current_depth < map_depth; i++) {
        current_uv -= step_uv;
        map_depth = textureLod(material.depth_map, current_uv, lod).r;
        current_depth += layer_depth;
    }

    vec2 previous_uv = current_uv + step_uv;
    float after = map_depth - current_depth;
    float before = textureLod(material.depth_map, previous_uv, lod).r - current_depth + layer_depth;
    float weight = after / (after - before);
    return mix(current_uv, previous_uv, weight);
}

//Terrain (Unity's terrain layers, Unreal's landscape): up to four ground layers, how much of
//each coming from the vertices, laid on from three sides so steep slopes don't stretch, mixed by
//height so the ground breaks up naturally, and varied over large distances so it doesn't tile.
//The object's texture and normal map are atlases of grounds (see Terrain in material.rs), each
//layer using one of their cells.
in vec4 frag_weights;
uniform bool terrain;
uniform bool foliage;            //leaves: lit the same on both sides
uniform vec4 terrain_tiles;      //world units per repeat of each layer
uniform vec4 terrain_roughness;
uniform vec4 terrain_cells;      //the atlas cell of each layer
uniform vec4 terrain_side_cells; //the same for what's laid on from the sides: a cliff's own look
uniform vec4 terrain_side_tiles;
uniform float terrain_grid;      //cells across the atlas

//each cell's border (copied from the opposite edge, so it repeats), as a part of the cell
const float TERRAIN_BORDER = 0.1;
//how big (in world units) a layer's repeats get far away
const float TERRAIN_FAR_TILE = 20.0;

//A layer's texel at uv (in repeats of it). The gradients come from the unwrapped uv, so mip
//levels and anisotropic filtering don't jump where it repeats; they're capped so the filter never
//reaches past the cell's border into its neighbour.
vec4 terrain_fetch(sampler2D atlas, float cell, vec2 uv, vec2 dx, vec2 dy) {
    float size = 1.0 / terrain_grid;
    float inner = size * (1.0 - 2.0 * TERRAIN_BORDER);
    vec2 corner = vec2(mod(cell, terrain_grid), floor(cell / terrain_grid)) * size + size * TERRAIN_BORDER;
    float limit = size * TERRAIN_BORDER / inner;
    dx *= min(1.0, limit / max(length(dx), 1e-8));
    dy *= min(1.0, limit / max(length(dy), 1e-8));
    return textureGrad(atlas, corner + fract(uv) * inner, dx * inner, dy * inner);
}

float terrain_hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

//smooth value noise, 0..1
float terrain_noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = terrain_hash(i), b = terrain_hash(i + vec2(1.0, 0.0));
    float c = terrain_hash(i + vec2(0.0, 1.0)), d = terrain_hash(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

//One layer at one scale, from three sides: albedo (rgb) and height (a), and its world normal.
vec4 terrain_layer(int layer, float scale, vec3 blend, vec3 normal, vec3 dpdx, vec3 dpdy, out vec3 bumped) {
    float cell = terrain_cells[layer], side = terrain_side_cells[layer];
    float size = terrain_tiles[layer] * scale, side_size = terrain_side_tiles[layer] * scale;
    vec3 p = frag_pos / side_size;
    vec3 dx = dpdx / side_size, dy = dpdy / side_size;
    vec4 albedo = vec4(0.0);
    vec3 n = vec3(0.0);
    //Ben Golus's "whiteout" blend: each side's bumps added to the surface's own normal
    if (blend.x > 0.02) {
        vec2 uv = p.zy;
        vec4 nm = terrain_fetch(material.normal_map, side, uv, dx.zy, dy.zy);
        vec3 t = nm.rgb * 2.0 - 1.0;
        t = vec3(t.xy + normal.zy, abs(t.z) * normal.x);
        albedo += vec4(terrain_fetch(the_texture, side, uv, dx.zy, dy.zy).rgb, nm.a) * blend.x;
        n += t.zyx * blend.x;
    }
    if (blend.y > 0.02) {
        vec2 uv = frag_pos.xz / size;
        vec2 ux = dpdx.xz / size, uy = dpdy.xz / size;
        vec4 nm = terrain_fetch(material.normal_map, cell, uv, ux, uy);
        vec3 t = nm.rgb * 2.0 - 1.0;
        t = vec3(t.xy + normal.xz, abs(t.z) * normal.y);
        albedo += vec4(terrain_fetch(the_texture, cell, uv, ux, uy).rgb, nm.a) * blend.y;
        n += t.xzy * blend.y;
    }
    if (blend.z > 0.02) {
        vec2 uv = p.xy;
        vec4 nm = terrain_fetch(material.normal_map, side, uv, dx.xy, dy.xy);
        vec3 t = nm.rgb * 2.0 - 1.0;
        t = vec3(t.xy + normal.xy, abs(t.z) * normal.z);
        albedo += vec4(terrain_fetch(the_texture, side, uv, dx.xy, dy.xy).rgb, nm.a) * blend.z;
        n += t * blend.z;
    }
    bumped = n;
    return albedo;
}

Surface terrain_surface(vec3 normal) {
    //how much each side's projection counts: mostly the one the surface faces
    vec3 blend = pow(abs(normal), vec3(8.0));
    blend /= max(blend.x + blend.y + blend.z, 1e-5);
    vec3 w3 = clamp(frag_weights.xyz, 0.0, 1.0);
    vec4 weights = vec4(w3, max(1.0 - w3.x - w3.y - w3.z, 0.0));
    //derivatives here, where every pixel runs: inside the branches below they'd be undefined
    vec3 dpdx = dFdx(frag_pos), dpdy = dFdy(frag_pos);

    //close up each layer repeats every tile; far away a bigger copy takes over, so the repeats
    //don't show as a grid across the landscape. Only for layers that repeat often: one that's big
    //already (a cliff's) would just be blurred
    float distance_to = length(view_pos - frag_pos);
    float fade = smoothstep(160.0, 400.0, distance_to);

    vec4 albedo[4];
    vec3 normals[4];
    float strength[4];
    float top = -1.0;
    for (int i = 0; i < 4; i++) {
        albedo[i] = vec4(0.0);
        normals[i] = normal;
        strength[i] = -1.0;
        if (weights[i] < 0.004) {
            continue;
        }
        float bigger = clamp(TERRAIN_FAR_TILE / max(terrain_tiles[i], 0.01), 1.0, 4.0);
        float far = bigger > 1.2 ? fade : 0.0;
        vec3 n_near = vec3(0.0), n_far = vec3(0.0);
        vec4 a = vec4(0.0);
        if (far < 1.0) {
            a += terrain_layer(i, 1.0, blend, normal, dpdx, dpdy, n_near) * (1.0 - far);
        }
        if (far > 0.0) {
            a += terrain_layer(i, bigger, blend, normal, dpdx, dpdy, n_far) * far;
        }
        albedo[i] = a;
        normals[i] = n_near * (1.0 - far) + n_far * far;
        //height blending: where two layers meet, the higher texels of each win
        strength[i] = weights[i] + a.a * 0.4;
        top = max(top, strength[i]);
    }

    vec3 colour = vec3(0.0);
    vec3 bumped = vec3(0.0);
    float roughness = 0.0, height = 0.0, total = 0.0;
    for (int i = 0; i < 4; i++) {
        float b = max(strength[i] - (top - 0.2), 0.0);
        colour += albedo[i].rgb * b;
        bumped += normals[i] * b;
        roughness += terrain_roughness[i] * b;
        height += albedo[i].a * b;
        total += b;
    }
    total = max(total, 1e-5);
    colour /= total;
    roughness /= total;
    height /= total;

    //large, gentle patches of lighter and darker ground, as real ground varies
    vec2 q = frag_pos.xz;
    float patches = terrain_noise(q / 61.0) * 0.65 + terrain_noise(q / 17.0) * 0.35;
    colour *= mix(0.86, 1.12, patches);

    Surface s;
    s.shading = material.shading;
    s.position = frag_pos;
    s.alpha = 1.0;
    s.albedo = to_linear(frag_color.rgb) * to_linear(colour);
    s.ambient = s.albedo;
    if (has_decals) {
        vec4 decal = texelFetch(decal_buffer, ivec2(gl_FragCoord.xy), 0);
        s.albedo = s.albedo * (1.0 - decal.a) + decal.rgb;
        s.ambient = s.ambient * (1.0 - decal.a) + decal.rgb;
    }
    s.normal = normalize(dot(bumped, bumped) > 1e-8 ? bumped : normal);
    s.specular = vec3(0.04);
    s.shininess = 16.0;
    s.metallic = 0.0;
    s.roughness = roughness;
    //the low parts of each layer (cracks, gaps between stones) get less light
    s.ao = mix(0.55, 1.0, height);
    s.emission = vec3(0.0);
    return s;
}

Surface get_surface() {
    //TBN matrix (LearnOpenGL: Normal Mapping): turns tangent-space vectors into world space
    vec3 normal = normalize(frag_normal);
    vec3 tangent = frag_tangent.xyz - normal * dot(normal, frag_tangent.xyz);
    tangent = dot(tangent, tangent) > 1.0e-10 ? normalize(tangent) : vec3(1.0, 0.0, 0.0);
    vec3 bitangent = cross(normal, tangent) * (frag_tangent.w < 0.0 ? -1.0 : 1.0);
    if (!gl_FrontFacing && !foliage) {
        normal = -normal;
    }
    if (terrain) {
        return terrain_surface(normal);
    }
    mat3 tbn = mat3(tangent, bitangent, normal);

    vec2 uv = tex_coord;
    if (material.has_depth_map) {
        //fade parallax out in the distance, where it's too small to see but still costs the most
        float fade = clamp(1.0 - (length(view_pos - frag_pos) - 12.0) / 6.0, 0.0, 1.0);
        if (fade > 0.0) {
            vec3 view_tangent_space = normalize(transpose(tbn) * (view_pos - frag_pos));
            uv = parallax_uv(uv, view_tangent_space, material.parallax_scale * fade);
        }
    }

    vec4 base = texture(the_texture, uv);

    Surface s;
    s.shading = material.shading;
    s.position = frag_pos;
    s.alpha = frag_color.a * base.a;
    s.albedo = to_linear(frag_color.rgb) * to_linear(base.rgb);
    s.ambient = to_linear(material.ambient_from_color ? frag_color.rgb : material.ambient) * to_linear(base.rgb);
    if (has_decals) {
        vec4 decal = texelFetch(decal_buffer, ivec2(gl_FragCoord.xy), 0);
        s.albedo = s.albedo * (1.0 - decal.a) + decal.rgb;
        s.ambient = s.ambient * (1.0 - decal.a) + decal.rgb;
    }

    s.normal = normal;
    if (material.has_normal_map) {
        vec3 tangent_normal = texture(material.normal_map, uv).rgb * 2.0 - 1.0;
        s.normal = normalize(tbn * tangent_normal);
    }

    s.specular = material.specular;
    if (material.has_specular_map) {
        s.specular *= texture(material.specular_map, uv).rgb;
    }
    s.shininess = material.shininess;

    s.metallic = material.has_metallic_map ? texture(material.metallic_map, uv).r : material.metallic;
    s.roughness = material.has_roughness_map ? texture(material.roughness_map, uv).r : material.roughness;
    if (material.has_normal_map) {
        //far off, bumps average out to a flat normal that's shorter the bumpier it was: without
        //making up for it here, a rough road shines like a polished one (Toksvig)
        float smooth_part = clamp(length(texture(material.normal_map, uv).rgb * 2.0 - 1.0) + 0.005, 0.3, 1.0);
        float a = s.roughness * s.roughness;
        s.roughness = sqrt(sqrt(min(a * a + 2.0 * (1.0 - smooth_part) / smooth_part, 1.0)));
    }
    s.ao = material.has_ao_map ? texture(material.ao_map, uv).r : material.ao;

    s.emission = vec3(0.0);
    if (material.has_emission_map) {
        s.emission = to_linear(texture(material.emission_map, uv).rgb) * material.emission_strength;
    }
    return s;
}
