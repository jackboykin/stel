#version 450
layout(location = 0) out vec4 out_color;
void main() {
    // Which way the triangle faces, as a colour: red its front, blue its back.
    float front = gl_FrontFacing ? 1.0 : 0.0;
    out_color = vec4(front, 0.5, 1.0 - front, 1.0);
}
