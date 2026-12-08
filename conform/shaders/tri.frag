#version 450
layout(push_constant) uniform PC {
    vec4 color;
    vec4 v01;
    vec4 v2z;
} pc;
layout(location = 0) out vec4 out_color;

void main() {
    out_color = pc.color;
}
