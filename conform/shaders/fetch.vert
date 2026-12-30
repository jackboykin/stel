#version 460
layout(location = 0) in T a;
layout(location = 1) in uint beside;
layout(location = 0, xfb_buffer = 0, xfb_stride = 32, xfb_offset = 0) flat out uvec4 o;
layout(location = 1, xfb_buffer = 0, xfb_offset = 16) flat out uvec4 p;
void main() {
    o = BITS(a);
    p = uvec4(beside, gl_VertexIndex, 0, 0);
    gl_Position = vec4(0, 0, 0, 1);
    gl_PointSize = 1;
}
