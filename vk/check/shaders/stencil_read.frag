#version 450
layout(set = 0, binding = 0) uniform usampler2D stencil;
layout(location = 0) out vec4 out_color;
void main() {
    // The stencil texel under the pixel, as a fraction of 255.
    uint s = texelFetch(stencil, ivec2(gl_FragCoord.xy), 0).r;
    out_color = vec4(float(s) / 255.0, 0.0, 0.0, 1.0);
}
