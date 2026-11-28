#version 450
layout(set = 0, binding = 0) uniform sampler2D depth;
layout(location = 0) out vec4 out_color;
void main() {
    // The corner the pixel's texel shares with three others to its upper
    // left, where filtering weighs the four alike.
    out_color = texture(depth, floor(gl_FragCoord.xy) / 64.0);
}
