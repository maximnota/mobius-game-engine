//Shared by every lit shader. The engine glues the lit/*.glsl files together after a
//"#version 330 core" line (see render.rs), a bit like #include in C.

#define SHADING_PHONG 0
#define SHADING_PBR 1
#define SHADING_UNLIT 2

const float PI = 3.14159265359;

uniform vec3 view_pos;
//LearnOpenGL: Gamma Correction. When it's on, colours from textures and `color` are treated as
//sRGB and turned into linear values before lighting; the final pass turns the result back.
uniform bool gamma_correction;

//Everything the lighting needs to know about one point on a surface.
//The forward shader fills it straight from the material, the deferred shader reads it from the G-buffer.
struct Surface {
    int shading;
    vec3 position;
    vec3 normal;
    vec3 albedo;      //diffuse colour (texture * color)
    float alpha;
    vec3 ambient;     //Phong: how much ambient light it reflects
    vec3 specular;    //Phong: highlight colour
    float shininess;  //Phong
    float metallic;   //PBR
    float roughness;  //PBR
    float ao;         //PBR: baked ambient occlusion from the material
    vec3 emission;    //light the surface gives off by itself
};

vec3 to_linear(vec3 c) {
    return gamma_correction ? pow(max(c, vec3(0.0)), vec3(2.2)) : c;
}
