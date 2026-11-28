#version 450
layout(push_constant) uniform PC {
    vec2 a;
    vec2 b;
} pc;
void main() {
    // A line's two ends, given in pixels of a 64-pixel target.
    vec2 at = gl_VertexIndex == 0 ? pc.a : pc.b;
    gl_Position = vec4(at / 32.0 - 1.0, 0.5, 1.0);
}
