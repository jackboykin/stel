#version 450
void main() {
    // A strip's order: the first three are a triangle, all four a quad.
    vec2 pos[4] = vec2[4](
        vec2(-0.75, -0.75),
        vec2(0.75, -0.75),
        vec2(-0.75, 0.75),
        vec2(0.75, 0.75)
    );
    gl_Position = vec4(pos[gl_VertexIndex], 0.5, 1.0);
}
