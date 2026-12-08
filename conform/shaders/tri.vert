#version 450
layout(push_constant) uniform PC {
    vec4 color;
    vec4 v01;
    vec4 v2z;
} pc;

void main() {
    vec2 p;
    if (gl_VertexIndex == 0) {
        p = pc.v01.xy;
    } else if (gl_VertexIndex == 1) {
        p = pc.v01.zw;
    } else {
        p = pc.v2z.xy;
    }
    gl_Position = vec4(p, pc.v2z.z, 1.0);
}
