#version 450
layout(location = 0) out vec4 out_color;
void main() {
    // Where the fragment is, as a colour: its centre over a 64-pixel target.
    out_color = vec4(gl_FragCoord.xy / 64.0, 0.25, 1.0);
}
