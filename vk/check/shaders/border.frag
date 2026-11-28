#version 450
layout(set = 0, binding = 0) uniform sampler2D tex;
layout(location = 0) out vec4 out_color;
void main() {
    // The middle half of a 64-pixel target is the texture; around it, its border.
    out_color = texture(tex, (gl_FragCoord.xy - 16.0) / 32.0);
}
