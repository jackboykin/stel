#version 450
layout(location = 0) in vec2 in_pos;
layout(location = 1) in vec4 in_color;
layout(location = 0) out vec4 v_color;
void main() {
    // A quarter the size, each instance a quarter of the width further right.
    vec2 at = vec2(0.5 * float(gl_InstanceIndex) - 0.75, 0.0);
    gl_Position = vec4(in_pos * 0.25 + at, 0.5, 1.0);
    v_color = in_color;
}
