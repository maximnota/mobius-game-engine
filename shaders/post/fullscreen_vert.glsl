#version 330 core
//One triangle big enough to cover the screen, made from gl_VertexID (no vertex buffer needed).
out vec2 uv;

void main() {
    uv = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    gl_Position = vec4(uv * 2.0 - 1.0, 0.0, 1.0);
}
