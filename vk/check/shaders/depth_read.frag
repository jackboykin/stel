#version 450
layout(set = 0, binding = 0) uniform sampler2D depth;
layout(location = 0) out vec4 out_color;
void main() {
    // The depth texel under the pixel: its centre, over a 64-texel image.
    out_color = texture(depth, gl_FragCoord.xy / 64.0);
}
